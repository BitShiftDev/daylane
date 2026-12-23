//! Verschlüsselung der lokalen Datenbank mit SQLCipher.
//!
//! Der Schlüssel besteht aus 32 Zufallsbytes und liegt im Schlüsselbund
//! (Secret Service), nie auf der Festplatte. SQLCipher nutzt ihn direkt als
//! Rohschlüssel (`x'…'`), ohne Ableitung aus einem Passwort; verschlüsselt
//! werden Datenbank, WAL-Datei und temporäre Dateien mit AES-256.
//!
//! Eine unverschlüsselte Datenbank aus früheren Versionen wird beim Start
//! einmalig in eine verschlüsselte übernommen. Fehlt der Schlüssel zu einer
//! verschlüsselten Datenbank, lässt sie sich nicht mehr lesen; dann legt die App
//! sie unter anderem Namen beiseite und beginnt mit einer leeren. Mails, Termine
//! und Kontakte kommen neu von Microsoft, nicht Gesendetes und Regeln stehen nur
//! in der alten Datei.

use std::fmt;
use std::path::{Path, PathBuf};

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};

use crate::auth::SecretStore;

/// Eintrag im Schlüsselbund neben den Refresh-Tokens der Konten.
pub const KEY_ENTRY: &str = "database-key";

/// Erste 16 Bytes jeder unverschlüsselten SQLite-Datei.
const PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// Schlüssel der Datenbank. `Debug` zeigt ihn nicht an.
#[derive(Clone, PartialEq, Eq)]
pub struct DbKey([u8; 32]);

impl fmt::Debug for DbKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DbKey(…)")
    }
}

impl DbKey {
    pub fn random() -> Self {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("Zufallsquelle des Betriebssystems");
        Self(bytes)
    }

    fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() != 64 || !text.is_ascii() {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
        }
        Some(Self(bytes))
    }

    /// Wert für `PRAGMA key` bzw. `ATTACH … KEY`: Rohschlüssel ohne Ableitung.
    pub(super) fn pragma_value(&self) -> String {
        format!("\"x'{}'\"", self.to_hex())
    }
}

/// Holt den Schlüssel aus dem Schlüsselbund oder legt einen neuen an.
/// `created` sagt, ob er neu ist.
pub fn load_or_create_key(store: &dyn SecretStore) -> Result<(DbKey, bool), String> {
    if let Some(key) = store
        .load(KEY_ENTRY)
        .map_err(|e| e.to_string())?
        .and_then(|saved| DbKey::from_hex(&saved))
    {
        return Ok((key, false));
    }
    let key = DbKey::random();
    store
        .save(KEY_ENTRY, &key.to_hex())
        .map_err(|e| e.to_string())?;
    Ok((key, true))
}

/// Ist die Datei eine unverschlüsselte SQLite-Datenbank?
pub(super) fn is_plaintext(path: &Path) -> bool {
    use std::io::Read;
    let mut header = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok_and(|()| &header == PLAIN_HEADER)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Löscht die Datenbank samt WAL- und SHM-Datei.
pub(super) fn remove_files(path: &Path) -> std::io::Result<()> {
    for file in [
        path.to_path_buf(),
        sibling(path, "-wal"),
        sibling(path, "-shm"),
    ] {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Benennt die Datenbank samt WAL- und SHM-Datei um, etwa in
/// `daylane-alt-20261223-091500.sqlite`, und gibt den neuen Pfad zurück.
pub(super) fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let stamp = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%Y%m%d-%H%M%S");
    let target = (0..)
        .map(|n| match n {
            0 => path.with_file_name(format!("{stem}-alt-{stamp}.sqlite")),
            n => path.with_file_name(format!("{stem}-alt-{stamp}-{n}.sqlite")),
        })
        .find(|candidate| !candidate.exists())
        .expect("endlose Folge von Namen");
    // Die Hauptdatei zuletzt: Bricht es vorher ab, versucht es der nächste Start erneut.
    for suffix in ["-wal", "-shm", ""] {
        match std::fs::rename(sibling(path, suffix), sibling(&target, suffix)) {
            Err(e) if suffix.is_empty() || e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e);
            }
            _ => {}
        }
    }
    Ok(target)
}

/// Übernimmt eine unverschlüsselte Datenbank in eine verschlüsselte Datei
/// (`sqlcipher_export`) und ersetzt die alte. Bricht die App dabei ab, bleibt
/// die alte Datei unverändert und der nächste Start versucht es erneut.
pub(super) async fn encrypt_plaintext(path: &Path, key: &DbKey) -> Result<(), sqlx::Error> {
    let target = sibling(path, ".encrypting");
    remove_files(&target).map_err(sqlx::Error::Io)?;
    // Mit CREATE geöffnet, sonst kann ATTACH die neue Datei nicht anlegen.
    let mut conn = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .connect()
        .await?;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut conn)
        .await?;
    // Geprüft: Der Pfad liegt im Datenordner der App und ist maskiert, der
    // Schlüssel ist Hex, die Version eine Zahl. ATTACH nimmt keine Parameter.
    let target_sql = target.to_string_lossy().replace('\'', "''");
    sqlx::query(AssertSqlSafe(format!(
        "ATTACH DATABASE '{target_sql}' AS encrypted KEY {}",
        key.pragma_value()
    )))
    .execute(&mut conn)
    .await?;
    sqlx::query("SELECT sqlcipher_export('encrypted')")
        .execute(&mut conn)
        .await?;
    sqlx::query(AssertSqlSafe(format!(
        "PRAGMA encrypted.user_version = {version}"
    )))
    .execute(&mut conn)
    .await?;
    sqlx::query("DETACH DATABASE encrypted")
        .execute(&mut conn)
        .await?;
    conn.close().await?;
    remove_files(path).map_err(sqlx::Error::Io)?;
    std::fs::rename(&target, path).map_err(sqlx::Error::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::store::MemoryStore;

    #[test]
    fn key_round_trip_and_debug_hides_it() {
        let key = DbKey::random();
        assert_eq!(DbKey::from_hex(&key.to_hex()), Some(key.clone()));
        assert_eq!(format!("{key:?}"), "DbKey(…)");
        assert!(DbKey::from_hex("zz").is_none());
    }

    #[test]
    fn key_is_created_once() {
        let store = MemoryStore::default();
        let (first, created) = load_or_create_key(&store).unwrap();
        assert!(created);
        let (second, created) = load_or_create_key(&store).unwrap();
        assert!(!created);
        assert_eq!(first, second);
    }

    fn temp_db(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "daylane-crypt-{name}-{}",
            crate::auth::pkce::random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("daylane.sqlite")
    }

    async fn account_count(db: &crate::db::Db) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM account")
            .fetch_one(db)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn database_file_is_encrypted_and_needs_the_key() {
        let path = temp_db("enc");
        let key = DbKey::random();
        let db = crate::db::open(&path, &key, true).await.unwrap().db;
        crate::db::upsert_account(&db, "id-1", "anna@example.org", Some("Anna"))
            .await
            .unwrap();
        db.close().await;

        let bytes = std::fs::read(&path).unwrap();
        assert!(!is_plaintext(&path));
        assert!(!bytes.windows(16).any(|w| w == b"anna@example.org"));

        let db = crate::db::open(&path, &key, false).await.unwrap().db;
        assert_eq!(account_count(&db).await, 1);
        db.close().await;

        // Ein anderer Schlüssel liest nichts und beginnt leer; die alte Datei bleibt.
        let opened = crate::db::open(&path, &DbKey::random(), false)
            .await
            .unwrap();
        assert_eq!(account_count(&opened.db).await, 0);
        opened.db.close().await;
        let old = opened.set_aside.expect("alte Datei beiseitegelegt");
        let db = crate::db::open(&old, &key, false).await.unwrap().db;
        assert_eq!(account_count(&db).await, 1);
        db.close().await;
    }

    #[tokio::test]
    async fn lost_key_sets_the_database_aside() {
        let path = temp_db("lost");
        let old_key = DbKey::random();
        let opened = crate::db::open(&path, &old_key, true).await.unwrap();
        assert_eq!(opened.set_aside, None);
        opened.db.close().await;
        let before = std::fs::read(&path).unwrap();

        let opened = crate::db::open(&path, &DbKey::random(), true)
            .await
            .unwrap();
        opened.db.close().await;
        let first = opened.set_aside.expect("alte Datei beiseitegelegt");
        assert_eq!(std::fs::read(&first).unwrap(), before);

        // Gleich noch einmal: Die erste Kopie wird nicht überschrieben.
        let opened = crate::db::open(&path, &DbKey::random(), true)
            .await
            .unwrap();
        opened.db.close().await;
        assert_ne!(opened.set_aside.unwrap(), first);
        assert_eq!(std::fs::read(&first).unwrap(), before);
    }

    #[tokio::test]
    async fn plaintext_database_is_taken_over() {
        let path = temp_db("plain");
        {
            let mut conn = SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true)
                .connect()
                .await
                .unwrap();
            sqlx::migrate!("./migrations").run(&mut conn).await.unwrap();
            sqlx::query("INSERT INTO account (id, email) VALUES ('id-1', 'anna@example.org')")
                .execute(&mut conn)
                .await
                .unwrap();
            conn.close().await.unwrap();
        }
        assert!(is_plaintext(&path));

        let key = DbKey::random();
        let db = crate::db::open(&path, &key, true).await.unwrap().db;
        assert_eq!(account_count(&db).await, 1);
        db.close().await;
        assert!(!is_plaintext(&path));
    }
}
