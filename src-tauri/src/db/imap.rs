//! Der Server eines IMAP-Kontos, wo Ordner und Mails darauf liegen, und welche
//! Mails dort zu einer Unterhaltung gehören. Ordner und Mails liest und schreibt
//! hier nur `imap/`; alle anderen kennen die IDs, die hier vergeben werden, aber
//! nicht die Nummern dahinter.

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::{Row, SqliteConnection};

use crate::model::{Encryption, MailServer, OutgoingServer};
use crate::provider::ProviderKind;

use super::{Db, begin_write, delete_message_anywhere, retarget_ops};

// ---------- Konto ----------

/// `None` bei Konten ohne IMAP.
pub(super) fn stored_server(row: &sqlx::sqlite::SqliteRow) -> sqlx::Result<Option<MailServer>> {
    let host: Option<String> = row.try_get("host")?;
    let Some(host) = host else {
        return Ok(None);
    };
    Ok(Some(MailServer {
        host,
        port: row.try_get("port")?,
        user: row.try_get("user_name")?,
    }))
}

/// `None` ohne IMAP und bei Konten, zu denen noch keiner gespeichert ist.
pub(super) fn stored_outgoing_server(
    row: &sqlx::sqlite::SqliteRow,
) -> sqlx::Result<Option<OutgoingServer>> {
    let host: Option<String> = row.try_get("smtp_host")?;
    let Some(host) = host else {
        return Ok(None);
    };
    let encryption: String = row.try_get("smtp_encryption")?;
    Ok(Some(OutgoingServer {
        host,
        port: row.try_get("smtp_port")?,
        encryption: match encryption.as_str() {
            "tls" => Encryption::Tls,
            "starttls" => Encryption::StartTls,
            other => return Err(sqlx::Error::Decode(format!("Encryption {other}").into())),
        },
        user: row.try_get("smtp_user_name")?,
    }))
}

/// Wie `upsert_account` für ein Konto über IMAP, samt seinen Servern. `name` steht
/// bei Empfängern als Absender.
pub async fn upsert_imap_account(
    db: &Db,
    id: &str,
    email: &str,
    name: Option<&str>,
    server: &MailServer,
    outgoing: &OutgoingServer,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    sqlx::query(
        "INSERT INTO account (id, email, display_name, provider, signed_in_at)
         VALUES (?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT (id) DO UPDATE SET
             email = excluded.email, display_name = excluded.display_name",
    )
    .bind(id)
    .bind(email)
    .bind(name)
    .bind(ProviderKind::Imap.name())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO imap_account (account_id, host, port, user_name,
             smtp_host, smtp_port, smtp_encryption, smtp_user_name)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (account_id) DO UPDATE SET
             host = excluded.host, port = excluded.port, user_name = excluded.user_name,
             smtp_host = excluded.smtp_host, smtp_port = excluded.smtp_port,
             smtp_encryption = excluded.smtp_encryption,
             smtp_user_name = excluded.smtp_user_name",
    )
    .bind(id)
    .bind(&server.host)
    .bind(server.port)
    .bind(&server.user)
    .bind(&outgoing.host)
    .bind(outgoing.port)
    .bind(match outgoing.encryption {
        Encryption::Tls => "tls",
        Encryption::StartTls => "starttls",
    })
    .bind(&outgoing.user)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

// ---------- Ordner ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImapFolder {
    pub id: String,
    /// Voller Name, geschrieben wie auf dem Server.
    pub name: String,
    pub role: Option<String>,
    pub uid_validity: Option<u32>,
}

fn folder_from_row(r: &sqlx::sqlite::SqliteRow) -> sqlx::Result<ImapFolder> {
    Ok(ImapFolder {
        id: r.try_get("id")?,
        name: r.try_get("name")?,
        role: r.try_get("role")?,
        uid_validity: r.try_get("uid_validity")?,
    })
}

pub async fn imap_folders(db: &Db, account_id: &str) -> sqlx::Result<Vec<ImapFolder>> {
    let rows =
        sqlx::query("SELECT id, name, role, uid_validity FROM imap_folder WHERE account_id = ?")
            .bind(account_id)
            .fetch_all(db)
            .await?;
    rows.iter().map(folder_from_row).collect()
}

pub async fn imap_folder(
    db: &Db,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<Option<ImapFolder>> {
    let row = sqlx::query(
        "SELECT id, name, role, uid_validity FROM imap_folder WHERE account_id = ? AND id = ?",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(folder_from_row).transpose()
}

pub async fn imap_folder_with_role(
    db: &Db,
    account_id: &str,
    role: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT id FROM imap_folder WHERE account_id = ? AND role = ?")
        .bind(account_id)
        .bind(role)
        .fetch_optional(db)
        .await
}

/// Speichert, wie die Ordner jetzt heißen, und vergisst die aus `gone`, die der
/// Abgleich noch gar nicht gespeichert hatte. Die übrigen gehen mit ihrem Ordner.
/// Eine schon bekannte `uid_validity` bleibt: Ändert sie sich, ist das Sache von
/// [`renumber_imap_folder`].
pub async fn store_imap_folders(
    db: &Db,
    account_id: &str,
    folders: &[ImapFolder],
    gone: &[String],
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    for id in gone {
        sqlx::query(
            "DELETE FROM imap_folder WHERE account_id = ?1 AND id = ?2
               AND NOT EXISTS (SELECT 1 FROM mail_folder WHERE account_id = ?1 AND id = ?2)",
        )
        .bind(account_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    for folder in folders {
        sqlx::query(
            "INSERT INTO imap_folder (account_id, id, name, role, uid_validity)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (account_id, id) DO UPDATE SET
                 name         = excluded.name,
                 role         = excluded.role,
                 uid_validity = COALESCE(imap_folder.uid_validity, excluded.uid_validity)",
        )
        .bind(account_id)
        .bind(&folder.id)
        .bind(&folder.name)
        .bind(&folder.role)
        .bind(folder.uid_validity)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Der Server hat den Ordner neu nummeriert: Keine Nummer gilt mehr. Die Mails
/// behalten ihre ID und warten darauf, dass [`number_imap_messages`] sie wiederfindet.
pub async fn renumber_imap_folder(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    uid_validity: u32,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    sqlx::query("UPDATE imap_message SET uid = NULL WHERE account_id = ? AND folder_id = ?")
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE imap_folder SET uid_validity = ? WHERE account_id = ? AND id = ?")
        .bind(uid_validity)
        .bind(account_id)
        .bind(folder_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// Trägt ein, wie Ordner nach dem Umbenennen heißen, als ID und Name. Hieß lokal schon ein
/// anderer so, gibt es ihn auf dem Server nicht mehr; der nächste Abgleich entfernt ihn.
pub async fn rename_imap_folders(
    db: &Db,
    account_id: &str,
    renamed: &[(String, String)],
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    for (id, name) in renamed {
        sqlx::query("DELETE FROM imap_folder WHERE account_id = ? AND name = ? AND id <> ?")
            .bind(account_id)
            .bind(name)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE imap_folder SET name = ? WHERE account_id = ? AND id = ?")
            .bind(name)
            .bind(account_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

// ---------- Mails ----------

/// Wo eine Mail auf dem Server liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImapLocation {
    pub folder: ImapFolder,
    /// `None`, solange die Nummer nicht bekannt ist.
    pub uid: Option<u32>,
    /// Woran die Mail ohne Nummer wiederzuerkennen ist.
    pub match_key: i64,
}

pub async fn imap_location(
    db: &Db,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<Option<ImapLocation>> {
    let row = sqlx::query(
        "SELECT f.id, f.name, f.role, f.uid_validity, m.uid, m.match_key
         FROM imap_message m
         JOIN imap_folder f ON f.account_id = m.account_id AND f.id = m.folder_id
         WHERE m.account_id = ? AND m.id = ?",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_optional(db)
    .await?;
    row.map(|r| {
        Ok(ImapLocation {
            folder: folder_from_row(&r)?,
            uid: r.try_get("uid")?,
            match_key: r.try_get("match_key")?,
        })
    })
    .transpose()
}

/// Die Mail liegt auf dem Server jetzt in `folder_id`, unter der Nummer `uid`; `None`,
/// solange die nicht bekannt ist.
///
/// Führt Daylane unter dieser Nummer schon eine andere, ist es dieselbe Mail: Bei Gmail
/// etwa liegt eine archivierte längst in „Alle Nachrichten“. Dann bleibt die verschobene,
/// denn an ihr hängen Text, Planung und „Rückgängig“.
///
/// `match_key` ist nur anzugeben, wenn dort eine andere Fassung der Mail liegt.
pub async fn place_imap_message(
    db: &Db,
    account_id: &str,
    message_id: &str,
    folder_id: &str,
    uid: Option<u32>,
    match_key: Option<i64>,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    let twin: Option<String> = sqlx::query_scalar(
        "SELECT id FROM imap_message
         WHERE account_id = ? AND folder_id = ? AND uid = ? AND id <> ?",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(uid)
    .bind(message_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(twin) = twin {
        retarget_ops(&mut tx, account_id, &twin, message_id).await?;
        delete_message_anywhere(&mut tx, account_id, &twin).await?;
        sqlx::query("DELETE FROM imap_message WHERE account_id = ? AND id = ?")
            .bind(account_id)
            .bind(&twin)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE imap_message SET folder_id = ?, uid = ?, match_key = COALESCE(?, match_key)
         WHERE account_id = ? AND id = ?",
    )
    .bind(folder_id)
    .bind(uid)
    .bind(match_key)
    .bind(account_id)
    .bind(message_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Die neueste Nummer im Ordner, unter der eine Mail mit diesem `match_key` bekannt ist.
pub async fn imap_message_with_key(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    match_key: i64,
) -> sqlx::Result<Option<u32>> {
    sqlx::query_scalar(
        "SELECT MAX(uid) FROM imap_message
         WHERE account_id = ? AND folder_id = ? AND match_key = ?",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(match_key)
    .fetch_one(db)
    .await
}

/// Vergisst eine Mail, die Daylane auf dem Server gelöscht hat.
pub async fn forget_imap_message(db: &Db, account_id: &str, message_id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM imap_message WHERE account_id = ? AND id = ?")
        .bind(account_id)
        .bind(message_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Gespeicherte Mails im Ordner, deren Nummer noch nicht bekannt ist. Wartet noch eine
/// Änderung an einer, fehlt sie hier: Die Änderung sucht die Mail selbst.
pub async fn unnumbered_imap_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT i.id FROM imap_message i
         JOIN message m ON m.account_id = i.account_id AND m.id = i.id
         WHERE i.account_id = ? AND i.folder_id = ? AND i.uid IS NULL
           AND NOT EXISTS (SELECT 1 FROM pending_op p
                           WHERE p.account_id = i.account_id AND p.entity = 'mail'
                             AND p.target_id = i.id)",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_all(db)
    .await
}

/// Welche der Message-IDs auch eine Mail in einem anderen Ordner als `folder_id` trägt.
pub async fn message_ids_elsewhere(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    internet_message_ids: &[&str],
) -> sqlx::Result<HashSet<String>> {
    let found: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT internet_message_id FROM message
         WHERE account_id = ? AND folder_id <> ?
           AND internet_message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(serde_json::json!(internet_message_ids).to_string())
    .fetch_all(db)
    .await?;
    Ok(found.into_iter().collect())
}

/// Eine Mail, die der Abgleich schon kennt, und ihr lokaler Stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownMail {
    pub id: String,
    pub is_read: bool,
    pub is_flagged: bool,
}

/// Welche der Nummern `uids` im Ordner schon eine gespeicherte Mail haben. Eine, die
/// lokal gelöscht ist und auf dem Server gleich folgt, zählt dazu; eine, die nach
/// einem Abbruch nie gespeichert wurde, nicht. Ohne `uids`: alle im Ordner.
pub async fn known_imap_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    uids: Option<&[u32]>,
) -> sqlx::Result<HashMap<u32, KnownMail>> {
    macro_rules! known {
        ($source:literal, $filter:literal) => {
            concat!(
                "SELECT i.uid, i.id, COALESCE(m.is_read, 1) AS is_read,
                        COALESCE(m.flag_status, '') = 'flagged' AS is_flagged
                 FROM ",
                $source,
                " LEFT JOIN message m ON m.account_id = i.account_id AND m.id = i.id
                 WHERE i.account_id = ?1 AND i.folder_id = ?2 AND ",
                $filter,
                " AND (m.id IS NOT NULL
                       OR EXISTS (SELECT 1 FROM pending_op p
                                  WHERE p.account_id = i.account_id AND p.entity = 'mail'
                                    AND p.target_id = i.id))"
            )
        };
    }
    let query = match uids {
        Some(uids) => sqlx::query(known!(
            "json_each(?3) u CROSS JOIN imap_message i",
            "i.uid = u.value"
        ))
        .bind(account_id)
        .bind(folder_id)
        .bind(serde_json::json!(uids).to_string()),
        None => sqlx::query(known!("imap_message i", "i.uid IS NOT NULL"))
            .bind(account_id)
            .bind(folder_id),
    };
    let rows = query.fetch_all(db).await?;
    rows.iter()
        .map(|r| {
            let mail = KnownMail {
                id: r.try_get("id")?,
                is_read: r.try_get("is_read")?,
                is_flagged: r.try_get("is_flagged")?,
            };
            Ok((r.try_get("uid")?, mail))
        })
        .collect()
}

/// Wie viele Mails unter der Nummer `below` im Ordner der Abgleich kennt, siehe
/// [`known_imap_messages`].
pub async fn count_imap_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    below: u32,
) -> sqlx::Result<u32> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM imap_message i
         WHERE i.account_id = ? AND i.folder_id = ? AND i.uid < ?
           AND (EXISTS (SELECT 1 FROM message m
                        WHERE m.account_id = i.account_id AND m.id = i.id)
                OR EXISTS (SELECT 1 FROM pending_op p
                           WHERE p.account_id = i.account_id AND p.entity = 'mail'
                             AND p.target_id = i.id))",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(below)
    .fetch_one(db)
    .await
}

/// Vergisst Nummern, die es auf dem Server nicht mehr gibt und zu denen auch lokal
/// keine Mail mehr gehört. Die übrigen gehen mit ihrer Mail.
pub async fn forget_imap_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    live: &HashSet<u32>,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    let orphans: Vec<(u32, String)> = sqlx::query_as(
        "SELECT i.uid, i.id FROM imap_message i
         WHERE i.account_id = ? AND i.folder_id = ? AND i.uid IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM message m
                           WHERE m.account_id = i.account_id AND m.id = i.id)
           AND NOT EXISTS (SELECT 1 FROM pending_op p
                           WHERE p.account_id = i.account_id AND p.entity = 'mail'
                             AND p.target_id = i.id)",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_all(&mut *tx)
    .await?;
    for (_, id) in orphans.iter().filter(|(uid, _)| !live.contains(uid)) {
        sqlx::query("DELETE FROM imap_message WHERE account_id = ? AND id = ?")
            .bind(account_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// Eine Mail auf dem Server: ihre Nummer und woran sie sonst zu erkennen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberedMail {
    pub uid: u32,
    pub match_key: i64,
}

/// Gibt den Mails eines Ordners ihre IDs, in derselben Reihenfolge. Wer schon eine
/// hat, behält sie, auch nach neuer Nummerierung und nach eigenem Verschieben: Dann
/// wartet im Ordner ein Eintrag ohne Nummer mit demselben `match_key`.
pub async fn number_imap_messages(
    conn: &mut SqliteConnection,
    account_id: &str,
    folder_id: &str,
    mails: &[NumberedMail],
    mut new_id: impl FnMut() -> String,
) -> sqlx::Result<Vec<String>> {
    let uids: Vec<u32> = mails.iter().map(|m| m.uid).collect();
    let numbered: Vec<(u32, String)> = sqlx::query_as(
        "SELECT i.uid, i.id FROM json_each(?3) u CROSS JOIN imap_message i
         WHERE i.account_id = ?1 AND i.folder_id = ?2 AND i.uid = u.value",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(serde_json::json!(uids).to_string())
    .fetch_all(&mut *conn)
    .await?;
    let numbered: HashMap<u32, String> = numbered.into_iter().collect();

    let keys: HashSet<i64> = mails.iter().map(|m| m.match_key).collect();
    let waiting: Vec<(i64, String)> = sqlx::query_as(
        "SELECT i.match_key, i.id FROM json_each(?3) k CROSS JOIN imap_message i
         WHERE i.account_id = ?1 AND i.folder_id = ?2 AND i.uid IS NULL AND i.match_key = k.value",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(serde_json::json!(keys).to_string())
    .fetch_all(&mut *conn)
    .await?;
    // Mehrere mit demselben Schlüssel sind Kopien derselben Mail; welche welche ist, ist gleich.
    let mut by_key: HashMap<i64, Vec<String>> = HashMap::new();
    for (key, id) in waiting {
        by_key.entry(key).or_default().push(id);
    }

    let mut ids = Vec::with_capacity(mails.len());
    for mail in mails {
        if let Some(id) = numbered.get(&mail.uid) {
            ids.push(id.clone());
            continue;
        }
        let id = by_key
            .get_mut(&mail.match_key)
            .and_then(Vec::pop)
            .unwrap_or_else(&mut new_id);
        sqlx::query(
            "INSERT INTO imap_message (account_id, id, folder_id, uid, match_key)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (account_id, id) DO UPDATE SET uid = excluded.uid",
        )
        .bind(account_id)
        .bind(&id)
        .bind(folder_id)
        .bind(mail.uid)
        .bind(mail.match_key)
        .execute(&mut *conn)
        .await?;
        ids.push(id);
    }
    Ok(ids)
}

/// Die neuesten `limit` Mails unter der Nummer `below`, die noch keine Vorschau
/// haben, als Nummer und ID.
pub async fn imap_messages_without_preview(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    below: u32,
    limit: u32,
) -> sqlx::Result<BTreeMap<u32, String>> {
    let rows: Vec<(u32, String)> = sqlx::query_as(
        "SELECT i.uid, i.id FROM imap_message i
         JOIN message m ON m.account_id = i.account_id AND m.id = i.id
         WHERE i.account_id = ? AND i.folder_id = ? AND i.uid < ? AND m.body_preview IS NULL
         ORDER BY i.uid DESC LIMIT ?",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(below)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().collect())
}

// ---------- Unterhaltungen ----------

/// Ordnet Mails ihren Unterhaltungen zu, in derselben Reihenfolge. Jede nennt die
/// Prüfsummen ihrer eigenen Message-ID und aller, auf die sie sich bezieht, die
/// älteste zuerst; ohne Angaben gehört sie zu keiner.
///
/// Zwei Mails gehören zusammen, wenn sie eine Message-ID gemeinsam haben. Verbindet
/// eine Mail zwei bisher getrennte Unterhaltungen, werden sie eine, auch bei den
/// Mails, die schon gespeichert sind.
pub async fn join_conversations(
    conn: &mut SqliteConnection,
    account_id: &str,
    mails: &[Vec<i64>],
) -> sqlx::Result<Vec<Option<String>>> {
    let references: HashSet<i64> = mails.iter().flatten().copied().collect();
    let stored: Vec<(i64, String)> = sqlx::query_as(
        "SELECT r.reference, r.conversation_id FROM json_each(?2) k CROSS JOIN imap_reference r
         WHERE r.account_id = ?1 AND r.reference = k.value",
    )
    .bind(account_id)
    .bind(serde_json::json!(references).to_string())
    .fetch_all(&mut *conn)
    .await?;
    let stored: HashMap<i64, String> = stored.into_iter().collect();

    // Erst im Speicher verbinden. Jede Unterhaltung ist dabei die Liste ihrer Verweise;
    // schon gespeicherte hängen über ihre ID zusammen.
    let mut groups = Groups::default();
    for mail in mails {
        for reference in mail {
            groups.join(Member::Reference(mail[0]), Member::Reference(*reference));
            if let Some(id) = stored.get(reference) {
                groups.join(Member::Reference(*reference), Member::Conversation(id));
            }
        }
    }
    let mut merged: HashMap<usize, Vec<&str>> = HashMap::new();
    for id in stored.values().map(String::as_str).collect::<HashSet<_>>() {
        let group = groups.of(Member::Conversation(id));
        merged.entry(group).or_default().push(id);
    }
    let mut names: HashMap<usize, String> = HashMap::new();
    for (group, ids) in merged {
        let kept = merge_conversations(conn, account_id, ids).await?;
        names.insert(group, kept);
    }

    let mut result = Vec::with_capacity(mails.len());
    let mut added = Vec::new();
    for mail in mails {
        let Some(first) = mail.first() else {
            result.push(None);
            continue;
        };
        let group = groups.of(Member::Reference(*first));
        // Eindeutig, denn wer so heißt wie dieser Verweis, enthält ihn auch.
        let name = names
            .entry(group)
            .or_insert_with(|| format!("{first:016x}"));
        for reference in mail.iter().filter(|r| !stored.contains_key(r)) {
            added.push(serde_json::json!([reference, name]));
        }
        result.push(Some(name.clone()));
    }
    sqlx::query(
        "INSERT INTO imap_reference (account_id, reference, conversation_id)
         SELECT ?1, value ->> 0, value ->> 1 FROM json_each(?2) WHERE true
         ON CONFLICT DO NOTHING",
    )
    .bind(account_id)
    .bind(serde_json::json!(added).to_string())
    .execute(&mut *conn)
    .await?;
    Ok(result)
}

/// Macht aus mehreren Unterhaltungen eine. Es bleibt die mit den meisten Mails,
/// damit sich möglichst wenig ändert.
async fn merge_conversations(
    conn: &mut SqliteConnection,
    account_id: &str,
    mut ids: Vec<&str>,
) -> sqlx::Result<String> {
    if let [only] = ids[..] {
        return Ok(only.to_owned());
    }
    ids.sort_unstable();
    let mut largest = (-1, "");
    for id in &ids {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM message WHERE account_id = ? AND conversation_id = ?",
        )
        .bind(account_id)
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        if count > largest.0 {
            largest = (count, id);
        }
    }
    let (_, kept) = largest;
    for id in ids.iter().filter(|id| **id != kept) {
        sqlx::query(
            "UPDATE message SET conversation_id = ? WHERE account_id = ? AND conversation_id = ?",
        )
        .bind(kept)
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
        sqlx::query(
            "UPDATE imap_reference SET conversation_id = ?
             WHERE account_id = ? AND conversation_id = ?",
        )
        .bind(kept)
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(kept.to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Member<'a> {
    Reference(i64),
    Conversation(&'a str),
}

/// Was miteinander verbunden wurde, bildet eine Gruppe.
#[derive(Default)]
struct Groups<'a> {
    numbers: HashMap<Member<'a>, usize>,
    /// Zeigt auf ein anderes Mitglied derselben Gruppe oder, an der Spitze, auf sich selbst.
    parents: Vec<usize>,
}

impl<'a> Groups<'a> {
    fn of(&mut self, member: Member<'a>) -> usize {
        let next = self.parents.len();
        let mut at = *self.numbers.entry(member).or_insert(next);
        if at == next {
            self.parents.push(next);
        }
        while self.parents[at] != at {
            self.parents[at] = self.parents[self.parents[at]];
            at = self.parents[at];
        }
        at
    }

    fn join(&mut self, a: Member<'a>, b: Member<'a>) {
        let (a, b) = (self.of(a), self.of(b));
        self.parents[a] = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{
        begin_write, conversation_messages, conversation_messages_with_copies, delete_message,
        get_message, list_conversations, list_pending_ops, message_exists, open_in_memory,
        set_well_known_folder, upsert_account, upsert_folder, upsert_messages,
    };
    use crate::model::{MailAction, MailFolder, Message};
    use crate::sync::mail_ops::queue_action;

    const ACCOUNT: &str = "acc-1";

    /// Zwei Ordner, `inbox` und `other`, die es auch auf dem Server gibt.
    async fn with_folders() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, "anna@example.org", None)
            .await
            .unwrap();
        let folder = |id: &str| ImapFolder {
            id: id.into(),
            name: id.to_uppercase(),
            role: None,
            uid_validity: Some(1),
        };
        store_imap_folders(&db, ACCOUNT, &[folder("inbox"), folder("other")], &[])
            .await
            .unwrap();
        let mut tx = begin_write(&db).await.unwrap();
        for id in ["inbox", "other"] {
            let folder = MailFolder {
                id: id.into(),
                ..MailFolder::default()
            };
            upsert_folder(&mut tx, ACCOUNT, &folder).await.unwrap();
        }
        tx.commit().await.unwrap();
        db
    }

    fn mail(id: &str, folder: &str, internet_id: &str, conversation: &str) -> Message {
        Message {
            id: id.into(),
            folder_id: folder.into(),
            internet_message_id: Some(internet_id.into()),
            conversation_id: Some(conversation.into()),
            received_at: Some("2026-12-25T10:00:00Z".into()),
            is_read: Some(false),
            ..Message::default()
        }
    }

    /// Gibt den Mails ihre IDs: `prefix` und eine Zahl, soweit sie noch keine haben.
    async fn number(db: &Db, prefix: &str, mails: &[(u32, i64)]) -> Vec<String> {
        let mails: Vec<NumberedMail> = mails
            .iter()
            .map(|&(uid, match_key)| NumberedMail { uid, match_key })
            .collect();
        let mut count = 0;
        let new_id = || {
            count += 1;
            format!("{prefix}{count}")
        };
        let mut tx = begin_write(db).await.unwrap();
        let ids = number_imap_messages(&mut tx, ACCOUNT, "inbox", &mails, new_id)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        ids
    }

    #[tokio::test]
    async fn mails_keep_their_ids_when_the_server_counts_anew() {
        let db = with_folders().await;
        assert_eq!(number(&db, "a", &[(1, 10), (2, 20)]).await, ["a1", "a2"]);
        assert_eq!(number(&db, "b", &[(2, 20), (3, 30)]).await, ["a2", "b1"]);

        renumber_imap_folder(&db, ACCOUNT, "inbox", 2)
            .await
            .unwrap();
        let folder = imap_folder(&db, ACCOUNT, "inbox").await.unwrap().unwrap();
        assert_eq!(folder.uid_validity, Some(2));
        // Zwei gleiche Mails, aber nur eine war schon bekannt.
        let ids = number(&db, "c", &[(1, 30), (2, 20), (3, 20)]).await;
        assert_eq!(ids, ["b1", "a2", "c1"]);
        let waiting = imap_location(&db, ACCOUNT, "a1").await.unwrap().unwrap();
        assert_eq!(waiting.uid, None);
    }

    #[tokio::test]
    async fn only_stored_mails_are_known() {
        let db = with_folders().await;
        number(&db, "m", &[(1, 1), (2, 2), (3, 3)]).await;
        let mails = [
            mail("m1", "inbox", "<1@x>", "c"),
            mail("m2", "inbox", "<2@x>", "c"),
        ];
        upsert_messages(&db, ACCOUNT, &mails).await.unwrap();
        // Die dritte kam nie an, etwa weil Daylane beendet wurde.
        let known = known_imap_messages(&db, ACCOUNT, "inbox", None)
            .await
            .unwrap();
        assert_eq!(known.len(), 2);
        assert_eq!(
            count_imap_messages(&db, ACCOUNT, "inbox", 10)
                .await
                .unwrap(),
            2
        );
        assert_eq!(
            count_imap_messages(&db, ACCOUNT, "inbox", 2).await.unwrap(),
            1
        );

        // Mit der Mail geht auch die Nummer.
        delete_message(&db, ACCOUNT, "m2").await.unwrap();
        assert_eq!(imap_location(&db, ACCOUNT, "m2").await.unwrap(), None);

        let live = HashSet::from([1]);
        forget_imap_messages(&db, ACCOUNT, "inbox", &live)
            .await
            .unwrap();
        assert_eq!(imap_location(&db, ACCOUNT, "m3").await.unwrap(), None);
        assert!(imap_location(&db, ACCOUNT, "m1").await.unwrap().is_some());
    }

    #[tokio::test]
    async fn an_outstanding_deletion_still_knows_where_the_mail_is() {
        let db = with_folders().await;
        number(&db, "m", &[(1, 1)]).await;
        let mails = [mail("m1", "inbox", "<1@x>", "c")];
        upsert_messages(&db, ACCOUNT, &mails).await.unwrap();
        set_well_known_folder(&db, ACCOUNT, "deleteditems", "inbox")
            .await
            .unwrap();
        queue_action(&db, ACCOUNT, &mails, &MailAction::Delete, || "op".into())
            .await
            .unwrap();
        assert!(
            !message_exists(&mut db.acquire().await.unwrap(), ACCOUNT, "m1")
                .await
                .unwrap()
        );
        let location = imap_location(&db, ACCOUNT, "m1").await.unwrap().unwrap();
        assert_eq!(location.uid, Some(1));
        let known = known_imap_messages(&db, ACCOUNT, "inbox", None)
            .await
            .unwrap();
        assert_eq!(known.len(), 1);
    }

    /// Wie bei Gmail, wo eine archivierte Mail schon vorher in „Alle Nachrichten“ lag.
    #[tokio::test]
    async fn a_moved_mail_takes_the_place_of_its_copy() {
        let db = with_folders().await;
        number(&db, "m", &[(1, 1), (2, 2)]).await;
        let mails = [
            mail("m1", "inbox", "<1@x>", "c"),
            mail("m2", "other", "<1@x>", "c"),
        ];
        upsert_messages(&db, ACCOUNT, &mails).await.unwrap();
        place_imap_message(&db, ACCOUNT, "m2", "other", Some(7), None)
            .await
            .unwrap();
        queue_action(&db, ACCOUNT, &mails[1..], &MailAction::Flag, || "op".into())
            .await
            .unwrap();

        place_imap_message(&db, ACCOUNT, "m1", "other", Some(7), None)
            .await
            .unwrap();
        assert_eq!(imap_location(&db, ACCOUNT, "m2").await.unwrap(), None);
        let location = imap_location(&db, ACCOUNT, "m1").await.unwrap().unwrap();
        assert_eq!(
            (location.folder.id.as_str(), location.uid),
            ("other", Some(7))
        );
        assert_eq!(get_message(&db, ACCOUNT, "m2").await.unwrap(), None);
        // Was an der Kopie noch ausstand, gilt der Mail, die bleibt.
        let ops = list_pending_ops(&db, ACCOUNT).await.unwrap();
        assert_eq!(ops[0].target_id, "m1");
    }

    async fn join(db: &Db, mails: &[&[i64]]) -> Vec<Option<String>> {
        let mails: Vec<Vec<i64>> = mails.iter().map(|m| m.to_vec()).collect();
        let mut tx = begin_write(db).await.unwrap();
        let ids = join_conversations(&mut tx, ACCOUNT, &mails).await.unwrap();
        tx.commit().await.unwrap();
        ids
    }

    #[tokio::test]
    async fn mails_that_mention_each_other_are_one_conversation() {
        let db = with_folders().await;
        // Die Antwort kommt vor der Mail, auf die sie antwortet.
        let ids = join(&db, &[&[1, 2], &[], &[1], &[7]]).await;
        assert_eq!(ids[0], ids[2]);
        assert_eq!(ids[1], None);
        assert_ne!(ids[0], ids[3]);
        assert_eq!(join(&db, &[&[2, 3]]).await[0], ids[0]);
        assert_eq!(join(&db, &[&[3]]).await[0], ids[0]);
    }

    #[tokio::test]
    async fn a_late_link_joins_the_smaller_conversation_to_the_larger() {
        let db = with_folders().await;
        let ids = join(&db, &[&[1], &[1, 2], &[5]]).await;
        let (large, small) = (ids[0].clone().unwrap(), ids[2].clone().unwrap());
        let mails = [
            mail("m1", "inbox", "<1@x>", &large),
            mail("m2", "inbox", "<2@x>", &large),
            mail("m5", "inbox", "<5@x>", &small),
        ];
        upsert_messages(&db, ACCOUNT, &mails).await.unwrap();

        assert_eq!(join(&db, &[&[2, 5, 6]]).await, [Some(large.clone())]);
        let together = conversation_messages(&db, ACCOUNT, "inbox", "m5")
            .await
            .unwrap();
        assert_eq!(together.len(), 3);
        assert_eq!(join(&db, &[&[5]]).await, [Some(large)]);
    }

    #[tokio::test]
    async fn copies_in_other_folders_count_once() {
        let db = with_folders().await;
        let mut read = mail("copy", "other", "<1@x>", "c");
        read.is_read = Some(true);
        let mails = [
            read,
            mail("own", "inbox", "<1@x>", "c"),
            mail("answer", "other", "<2@x>", "c"),
        ];
        upsert_messages(&db, ACCOUNT, &mails).await.unwrap();

        let ids = async |folder: &str, message: &str| -> Vec<String> {
            let mails = conversation_messages(&db, ACCOUNT, folder, message).await;
            mails.unwrap().into_iter().map(|m| m.id).collect()
        };
        assert_eq!(ids("inbox", "own").await, ["answer", "own"]);
        assert_eq!(ids("other", "answer").await, ["answer", "copy"]);
        // Die geöffnete Mail ist immer dabei.
        assert_eq!(ids("inbox", "copy").await, ["answer", "copy"]);
        let all = conversation_messages_with_copies(&db, ACCOUNT, "inbox", "own").await;
        assert_eq!(all.unwrap().len(), 3);
        let list = async |folder: &str| {
            let list = list_conversations(&db, ACCOUNT, folder, 10).await.unwrap();
            let first = &list[0];
            (list.len(), first.message_count, first.unread_count)
        };
        assert_eq!(list("inbox").await, (1, 2, 2));
        // Ungelesen ist sie, solange es eine der Kopien ist.
        assert_eq!(list("other").await, (1, 2, 2));
    }
}
