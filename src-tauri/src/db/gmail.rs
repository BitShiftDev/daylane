//! Was Daylane sich zu einem Gmail-Postfach merkt: die Labels, welche Mail welche
//! trägt, und die Mails, die noch zu holen sind.
//!
//! `message_label` nennt die Labels, wie Gmail sie zuletzt nannte. Darüber liegen die eigenen
//! Änderungen, die in `pending_op` warten oder abgelehnt sind. Aus beidem zusammen folgen
//! Platz, gelesen und markiert einer Mail in `message`. Welche eigenen Labels zu sehen sind,
//! errechnet jede Abfrage aus beidem (`waiting_labels`).

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::json;
use sqlx::{SqliteConnection, SqliteExecutor};

use super::{
    Db, adjust_folder_counts, begin_write, claim_gmail_draft, clear_delta_link, delete_op,
    delta_link, discarded_folders, drop_unstarted_ops_of_kind, find_message, forget_ungiven_label,
    mark_missed_for_rules, message_exists, messages_resource, pending_mail_ops, set_op_content,
    set_partial_delta_link, unstarted_mail_op, upsert_message, upsert_synced_message,
    visible_from_folder,
};
use crate::google::{Place, UNREAD, show_labels, with_changes};
use crate::model::{LabelOp, LabelVisibility, MailOp, Message};
use crate::provider::ProviderKind;

/// Was die eigenen Änderungen im Konto `?1`, die noch ausstehen, über Labels sagen: je Mail
/// (`message_id`) und Label (`label_id`) das Letzte, `has` 1 oder 0. Meist sind es wenige.
macro_rules! waiting_labels {
    () => {
        "(SELECT message_id, label_id, has, MAX(seq) FROM (
              SELECT p.target_id AS message_id, l.value AS label_id, 1 AS has, p.seq
              FROM pending_op p CROSS JOIN json_each(p.payload, '$.add') l
              WHERE p.account_id = ?1 AND p.entity = 'mail' AND p.kind = 'label'
              UNION ALL
              SELECT p.target_id, l.value, 0, p.seq
              FROM pending_op p CROSS JOIN json_each(p.payload, '$.remove') l
              WHERE p.account_id = ?1 AND p.entity = 'mail' AND p.kind = 'label')
          GROUP BY message_id, label_id)"
    };
}
pub(super) use waiting_labels;

/// Ob die Mail `id` im Konto `?1` das Label `?2` trägt, samt den eigenen Änderungen.
macro_rules! carries_label {
    () => {
        concat!(
            "id IN (SELECT message_id FROM message_label WHERE account_id = ?1 AND label_id = ?2
                    EXCEPT
                    SELECT message_id FROM ",
            waiting_labels!(),
            " WHERE label_id = ?2 AND NOT has
                    UNION
                    SELECT message_id FROM ",
            waiting_labels!(),
            " WHERE label_id = ?2 AND has)"
        )
    };
}
pub(super) use carries_label;

/// Ordner für Entwürfe. Erwartet das Konto als `?1`.
macro_rules! drafts_folders {
    () => {
        "(SELECT id FROM mail_folder WHERE account_id = ?1 AND well_known_name = 'drafts')"
    };
}
pub(super) use drafts_folders;

/// Ob die Mail `id` in der Ansicht des Labels `?2` steht: Sie trägt es und ist kein Entwurf. Der
/// steht unter „Entwürfe“ und in der geöffneten Unterhaltung. Ohne Blick auf Papierkorb und Spam.
macro_rules! listed_under_label {
    () => {
        concat!(
            carries_label!(),
            " AND folder_id NOT IN ",
            drafts_folders!()
        )
    };
}
pub(super) use listed_under_label;

/// Ein Label, wie Gmail es liefert.
#[derive(Debug, Clone, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct GmailLabel {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub list_visibility: Option<String>,
    pub message_visibility: Option<String>,
    pub text_color: Option<String>,
    pub background_color: Option<String>,
}

impl GmailLabel {
    /// Jemand hat es selbst angelegt; die übrigen gehören Gmail.
    pub fn is_own(&self) -> bool {
        self.kind.as_deref() == Some("user")
    }

    // Gmail lässt beides weg, solange niemand etwas eingestellt hat.

    pub fn sidebar(&self) -> LabelVisibility {
        match self.list_visibility.as_deref() {
            Some("labelHide") => LabelVisibility::Hide,
            Some("labelShowIfUnread") => LabelVisibility::ShowIfUnread,
            _ => LabelVisibility::Show,
        }
    }

    /// Steht auch in Listen an den Mails.
    pub fn in_lists(&self) -> bool {
        self.message_visibility.as_deref() != Some("hide")
    }
}

/// Alle Labels eines Kontos, nach ID.
pub async fn gmail_labels(db: &Db, account_id: &str) -> sqlx::Result<Vec<GmailLabel>> {
    sqlx::query_as(
        "SELECT id, name, kind, list_visibility, message_visibility, text_color, background_color
         FROM gmail_label WHERE account_id = ? ORDER BY id",
    )
    .bind(account_id)
    .fetch_all(db)
    .await
}

/// Ein eigenes Label und was lokal über seine Mails bekannt ist.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct OwnLabel {
    #[sqlx(flatten)]
    pub label: GmailLabel,
    /// Ungelesene Mails, die es lokal gibt, ohne Gelöschte, Junk und Entwürfe.
    pub unread_count: i64,
    /// Vielleicht fehlen noch Mails: Niemand hat das Label bisher geöffnet, seine Liste ist noch
    /// nicht ganz da, oder es sind noch Mails zu holen, deren Labels niemand kennt.
    pub older_missing: bool,
}

/// Die Labels, die jemand selbst angelegt hat, nach Name. Die übrigen gehören Gmail und sagen
/// etwa, ob eine Mail gelesen ist.
pub async fn own_labels(db: &Db, account_id: &str) -> sqlx::Result<Vec<OwnLabel>> {
    sqlx::query_as(concat!(
        // `CROSS JOIN`: Ungelesene gibt es wenige, beschriftete Mails vielleicht sehr viele.
        "WITH waiting AS MATERIALIZED (SELECT message_id, label_id, has FROM ",
        waiting_labels!(),
        "), carried AS (
             SELECT m.folder_id, l.label_id FROM message m
             CROSS JOIN message_label l ON l.account_id = ?1 AND l.message_id = m.id
             WHERE m.account_id = ?1 AND m.is_read = 0
               AND (m.id, l.label_id) NOT IN (SELECT message_id, label_id FROM waiting)
             UNION ALL
             SELECT m.folder_id, w.label_id FROM waiting w
             CROSS JOIN message m ON m.account_id = ?1 AND m.id = w.message_id
             WHERE w.has AND m.is_read = 0
         ), unread AS MATERIALIZED (
             SELECT label_id, COUNT(*) AS mails FROM carried WHERE folder_id NOT IN ",
        discarded_folders!(),
        "      AND folder_id NOT IN ",
        drafts_folders!(),
        "    GROUP BY label_id
         )
         SELECT g.id, g.name, g.kind, g.list_visibility, g.message_visibility, g.text_color,
                g.background_color, COALESCE(u.mails, 0) AS unread_count,
                COALESCE(s.is_partial, 1)
                    OR EXISTS (SELECT 1 FROM gmail_missing
                               WHERE account_id = ?1 AND folder_id = ?2 AND is_unreadable = 0)
                    AS older_missing
         FROM gmail_label g
         LEFT JOIN unread u ON u.label_id = g.id
         LEFT JOIN sync_state s ON s.account_id = ?1 AND s.resource = 'messages:' || g.id
         WHERE g.account_id = ?1 AND g.kind = 'user'
         ORDER BY g.name COLLATE NOCASE, g.id",
    ))
    .bind(account_id)
    .bind(CHANGED_MAIL)
    .fetch_all(db)
    .await
}

/// IDs der Labels, die jemand selbst angelegt hat.
pub async fn own_label_ids(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM gmail_label WHERE account_id = ? AND kind = 'user'")
            .bind(account_id)
            .fetch_all(db)
            .await?;
    Ok(ids.into_iter().collect())
}

/// Ob es dieses eigene Label gibt.
pub async fn own_label_exists(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
    id: &str,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM gmail_label
                        WHERE account_id = ? AND id = ? AND kind = 'user')",
    )
    .bind(account_id)
    .bind(id)
    .fetch_one(db)
    .await
}

/// Jemand will die Mails dieses Labels sehen. Scheitert das Holen, etwa ohne Verbindung, geht es
/// dank dieses Vermerks im Hintergrund weiter.
pub async fn want_label_mail(db: &Db, account_id: &str, label_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO sync_state (account_id, resource, delta_link, is_partial)
         VALUES (?, ?, '', 1)",
    )
    .bind(account_id)
    .bind(messages_resource(label_id))
    .execute(db)
    .await?;
    Ok(())
}

/// IDs der Ordner und Labels, deren Liste schon gelesen ist oder gerade gelesen wird.
pub async fn listed_mail(db: &Db, account_id: &str) -> sqlx::Result<HashSet<String>> {
    let resources: Vec<String> = sqlx::query_scalar(
        "SELECT resource FROM sync_state
         WHERE account_id = ? AND resource GLOB ? AND delta_link <> ''",
    )
    .bind(account_id)
    .bind(messages_resource("*"))
    .fetch_all(db)
    .await?;
    let prefix = messages_resource("");
    let ids = resources.iter().filter_map(|r| r.strip_prefix(&prefix));
    Ok(ids.map(str::to_owned).collect())
}

/// IDs eigener Labels je Mail oder je Konversation; wer keine trägt, fehlt.
pub type OwnLabelIds = HashMap<String, BTreeSet<String>>;

/// Die eigenen Labels der Mails unter `ids`, in einer Abfrage. Ein Label, das `gmail_label`
/// nicht kennt, fehlt. `CROSS JOIN` hält die Reihenfolge fest: Finge SQLite bei den Labels an,
/// ginge es für eine kurze Liste alle beschrifteten Mails des Kontos durch.
pub async fn own_labels_of_messages(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
    ids: &[&str],
) -> sqlx::Result<OwnLabelIds> {
    let rows = sqlx::query_as(concat!(
        "WITH waiting AS MATERIALIZED (SELECT message_id, label_id, has FROM ",
        waiting_labels!(),
        ")
         SELECT l.message_id, l.label_id FROM json_each(?2) j
         CROSS JOIN message_label l ON l.account_id = ?1 AND l.message_id = j.value
         CROSS JOIN gmail_label g ON g.account_id = ?1 AND g.id = l.label_id
         WHERE g.kind = 'user'
           AND (l.message_id, l.label_id) NOT IN (SELECT message_id, label_id FROM waiting)
         UNION ALL
         SELECT w.message_id, w.label_id FROM waiting w
         CROSS JOIN gmail_label g ON g.account_id = ?1 AND g.id = w.label_id
         WHERE w.has AND g.kind = 'user' AND w.message_id IN (SELECT value FROM json_each(?2))",
    ))
    .bind(account_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    Ok(grouped(rows))
}

/// Die eigenen Labels der Konversationen unter `ids`: alles, was eine ihrer Mails trägt. Bei
/// Gmail gilt ein Label nur für die einzelne Mail, und eine Antwort bekommt es nicht. Welche
/// Mails aus Sicht des Ordners oder Labels zählen, sagt `visible_from_folder`.
pub async fn own_labels_of_conversations(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    ids: &[&str],
) -> sqlx::Result<OwnLabelIds> {
    let rows = sqlx::query_as(concat!(
        "WITH waiting AS MATERIALIZED (SELECT message_id, label_id, has FROM ",
        waiting_labels!(),
        ")
         SELECT m.conversation_id, l.label_id FROM json_each(?3) j
         CROSS JOIN message m ON m.account_id = ?1 AND m.conversation_id = j.value
         CROSS JOIN message_label l ON l.account_id = ?1 AND l.message_id = m.id
         CROSS JOIN gmail_label g ON g.account_id = ?1 AND g.id = l.label_id
         WHERE g.kind = 'user'
           AND (m.id, l.label_id) NOT IN (SELECT message_id, label_id FROM waiting) AND ",
        visible_from_folder!(),
        "UNION ALL
         SELECT m.conversation_id, w.label_id FROM waiting w
         CROSS JOIN message m ON m.account_id = ?1 AND m.id = w.message_id
         CROSS JOIN gmail_label g ON g.account_id = ?1 AND g.id = w.label_id
         WHERE w.has AND g.kind = 'user'
           AND m.conversation_id IN (SELECT value FROM json_each(?3)) AND ",
        visible_from_folder!(),
    ))
    .bind(account_id)
    .bind(folder_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    Ok(grouped(rows))
}

fn grouped(rows: Vec<(String, String)>) -> OwnLabelIds {
    let mut labels = OwnLabelIds::new();
    for (id, label) in rows {
        labels.entry(id).or_default().insert(label);
    }
    labels
}

/// Alle Labels, die eine Mail des Kontos trägt. Jeder Schritt springt im Index zum nächsten
/// Label; ein `DISTINCT` läse ihn ganz, und er hat mehrere Einträge je Mail.
async fn used_labels(db: &Db, account_id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "WITH RECURSIVE used (id) AS (
             SELECT MIN(label_id) FROM message_label WHERE account_id = ?1
             UNION ALL
             SELECT (SELECT MIN(label_id) FROM message_label
                     WHERE account_id = ?1 AND label_id > used.id)
             FROM used WHERE used.id IS NOT NULL
         )
         SELECT id FROM used WHERE id IS NOT NULL",
    )
    .bind(account_id)
    .fetch_all(db)
    .await
}

/// Übernimmt die vollständige Liste der Labels. Was darin fehlt, gibt es bei Gmail
/// nicht mehr; es verschwindet auch an den Mails, selbst wenn es in keiner Liste stand:
/// Die Änderungen am Postfach nennen auch Labels, die gleich wieder gelöscht wurden.
pub async fn set_gmail_labels(
    db: &Db,
    account_id: &str,
    labels: &[GmailLabel],
) -> sqlx::Result<()> {
    let known = gmail_labels(db, account_id).await?;
    let changed: Vec<_> = labels.iter().filter(|l| !known.contains(l)).collect();
    let mut gone: BTreeSet<String> = known.iter().map(|l| l.id.clone()).collect();
    gone.extend(used_labels(db, account_id).await?);
    for label in labels {
        gone.remove(&label.id);
    }
    if gone.is_empty() && changed.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(db).await?;
    forget_labels(&mut tx, account_id, &gone).await?;
    for label in changed {
        sqlx::query(
            "INSERT INTO gmail_label
                 (account_id, id, name, kind, list_visibility, message_visibility,
                  text_color, background_color)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (account_id, id) DO UPDATE SET
                 name = excluded.name, kind = excluded.kind,
                 list_visibility = excluded.list_visibility,
                 message_visibility = excluded.message_visibility,
                 text_color = excluded.text_color, background_color = excluded.background_color",
        )
        .bind(account_id)
        .bind(&label.id)
        .bind(&label.name)
        .bind(&label.kind)
        .bind(&label.list_visibility)
        .bind(&label.message_visibility)
        .bind(&label.text_color)
        .bind(&label.background_color)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Diese Labels gibt es bei Gmail nicht mehr.
pub async fn forget_gmail_labels(
    db: &Db,
    account_id: &str,
    gone: &BTreeSet<String>,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    forget_labels(&mut tx, account_id, gone).await?;
    tx.commit().await
}

/// Mit einem Label geht, was über seine Liste vermerkt ist und was eigene Änderungen über es
/// sagen. Bleibt von einer nichts übrig, hat sie sich erledigt.
async fn forget_labels(
    conn: &mut SqliteConnection,
    account_id: &str,
    gone: &BTreeSet<String>,
) -> sqlx::Result<()> {
    if gone.is_empty() {
        return Ok(());
    }
    for id in gone {
        for sql in [
            "DELETE FROM message_label WHERE account_id = ? AND label_id = ?",
            "DELETE FROM gmail_label WHERE account_id = ? AND id = ?",
            "DELETE FROM sync_state WHERE account_id = ? AND resource = 'messages:' || ?",
            "DELETE FROM gmail_missing WHERE account_id = ? AND folder_id = ?",
        ] {
            sqlx::query(sql)
                .bind(account_id)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
    }
    let waiting: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, target_id, payload FROM pending_op
         WHERE account_id = ? AND entity = 'mail' AND kind = 'label'",
    )
    .bind(account_id)
    .fetch_all(&mut *conn)
    .await?;
    for (id, message_id, payload) in waiting {
        let op: MailOp =
            serde_json::from_str(&payload).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        if let MailOp::Label(op) = op {
            let rest = op.clone().without(gone);
            for label in op.add.iter().filter(|id| gone.contains(*id)) {
                forget_ungiven_label(conn, account_id, &message_id, label).await?;
            }
            if rest != op {
                change_label_op(conn, account_id, &id, rest).await?;
            }
        }
    }
    Ok(())
}

/// Ersetzt eine ausstehende Änderung an Labels; eine leere verschwindet.
async fn change_label_op(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
    op: LabelOp,
) -> sqlx::Result<()> {
    if op.is_empty() {
        delete_op(conn, account_id, id).await
    } else {
        set_op_content(conn, account_id, id, &MailOp::Label(op)).await
    }
}

/// Gibt einer Mail genau diese Labels.
pub(super) async fn set_message_labels(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    labels: &[String],
) -> sqlx::Result<()> {
    let labels = json!(labels).to_string();
    for sql in [
        "DELETE FROM message_label WHERE account_id = ?1 AND message_id = ?2
           AND label_id NOT IN (SELECT value FROM json_each(?3))",
        "INSERT OR IGNORE INTO message_label (account_id, message_id, label_id)
         SELECT ?1, ?2, value FROM json_each(?3)",
    ] {
        sqlx::query(sql)
            .bind(account_id)
            .bind(message_id)
            .bind(&labels)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
pub async fn message_labels(db: &Db, account_id: &str, id: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT label_id FROM message_label WHERE account_id = ? AND message_id = ? ORDER BY 1",
    )
    .bind(account_id)
    .bind(id)
    .fetch_all(db)
    .await
    .unwrap()
}

pub async fn gmail_history_id(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
) -> sqlx::Result<Option<String>> {
    let id = sqlx::query_scalar("SELECT gmail_history_id FROM account WHERE id = ?")
        .bind(account_id)
        .fetch_optional(db)
        .await?;
    Ok(id.flatten())
}

/// Merkt sich, bis wohin die Änderungen am Postfach übernommen sind.
pub async fn set_gmail_history_id(
    conn: &mut SqliteConnection,
    account_id: &str,
    history_id: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE account SET gmail_history_id = ? WHERE id = ?")
        .bind(history_id)
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Unter diesem Namen steht in `sync_state`, dass ein Vergleich des ganzen Postfachs aussteht.
const COMPARISON: &str = "gmail_comparison";
/// Unter diesem Namen steht in `sync_state`, dass Mails fehlen können, die ankamen, als Gmail
/// die Änderungen nicht mehr kannte. Erst wenn der Posteingang wieder ganz da ist, hört das auf.
pub(super) const MISSED_MAIL: &str = "gmail_missed_mail";

/// Der gemerkte Stand gilt nicht mehr. Ab jetzt gilt `history_id`, und jeder schon einmal
/// abgeglichene Ordner liest seine Liste noch einmal; `state` steht dort für „noch nicht zu
/// Ende gelesen“. Mails bleiben, wie sie sind, bis ein Vergleich zeigt, was mit ihnen geschah.
pub async fn restart_gmail_lists(
    db: &Db,
    account_id: &str,
    history_id: &str,
    state: &str,
) -> sqlx::Result<()> {
    let mut tx = begin_write(db).await?;
    set_gmail_history_id(&mut tx, account_id, history_id).await?;
    sqlx::query(
        "UPDATE sync_state SET delta_link = ?, is_partial = 1
         WHERE account_id = ? AND resource GLOB ?",
    )
    .bind(state)
    .bind(account_id)
    .bind(messages_resource("*"))
    .execute(&mut *tx)
    .await?;
    set_partial_delta_link(&mut tx, account_id, COMPARISON, "").await?;
    // Ohne Regeln bisher gehört alles zum Bestand.
    sqlx::query(
        "INSERT OR IGNORE INTO sync_state (account_id, resource, delta_link, is_partial)
         SELECT id, ?, '', 1 FROM account WHERE id = ? AND rules_since IS NOT NULL",
    )
    .bind(MISSED_MAIL)
    .bind(account_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Ob noch ein Vergleich des ganzen Postfachs aussteht.
pub async fn comparison_is_due(db: &Db, account_id: &str) -> sqlx::Result<bool> {
    Ok(delta_link(db, account_id, COMPARISON).await?.is_some())
}

pub async fn finish_comparison(db: &Db, account_id: &str) -> sqlx::Result<()> {
    clear_delta_link(db, account_id, COMPARISON).await
}

/// Speichert eine Mail mit ihren Labels, wie Gmail sie nennt, außer es ist ein Entwurf, der
/// inzwischen verworfen oder ersetzt ist. Ein eigener, auf den die Outbox noch wartet, gehört
/// danach zu seinem Eintrag.
pub(super) async fn upsert_labeled_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    let id = message.id.as_str();
    let waiting = pending_mail_ops(conn, account_id, id).await?;
    if waiting.contains(&MailOp::Delete) {
        return forget_missing_mail(conn, account_id, id).await;
    }
    let mut labels = message.labels.iter().flatten();
    if labels.any(|label| label == Place::Drafts.id()) && message.sent_at.is_some() {
        // Wer eine Mail holt, hat sie vermerkt, und der Vermerk ging mit dem Entwurf.
        if !message_exists(conn, account_id, id).await?
            && noted_mail(&mut *conn, account_id, &[id]).await?.is_empty()
        {
            return Ok(());
        }
        claim_gmail_draft(conn, account_id, message).await?;
    }
    store_labeled(conn, account_id, message).await
}

/// Speichert eine Mail samt dem, was aus ihren Labels und den eigenen Änderungen folgt, die
/// noch ausstehen.
pub(super) async fn store_labeled(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<()> {
    let labels = message.labels.iter().flatten().cloned().collect();
    let waiting = pending_mail_ops(conn, account_id, &message.id).await?;
    let mut message = message.clone();
    show_labels(&mut message, &with_changes(&labels, &waiting));
    upsert_message(conn, account_id, &message).await
}

/// Ob die Mails dieses Kontos ihren Platz aus Labels haben.
pub async fn is_gmail(conn: &mut SqliteConnection, account_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM account WHERE id = ? AND provider = ?)")
        .bind(account_id)
        .bind(ProviderKind::Google.name())
        .fetch_one(&mut *conn)
        .await
}

/// Was eine eigene Änderung an einer Mail von Gmail bewirkt.
#[derive(Debug)]
pub struct Relabeling {
    /// Die Labels davor, samt den eigenen Änderungen, die noch ausstehen.
    before: BTreeSet<String>,
    after: BTreeSet<String>,
}

impl Relabeling {
    /// Was `op` an der Mail wirklich ändert. Trägt sie ein Label schon, gehört es nicht dazu: Nimmt
    /// es ihr inzwischen jemand im Browser, soll es dabei bleiben.
    pub fn narrowed(&self, op: MailOp) -> MailOp {
        let MailOp::Label(mut op) = op else {
            return op;
        };
        op.add.retain(|id| !self.before.contains(id));
        op.remove.retain(|id| self.before.contains(id));
        let changes = self.before.symmetric_difference(&self.after);
        if changes.into_iter().all(|id| Place::of_folder(id).is_none()) {
            op = op.in_place();
        }
        MailOp::Label(op)
    }
}

/// Was `op` an der Mail änderte; `None`, wenn nichts oder wenn es die Mail lokal nicht gibt.
pub async fn relabeling(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    op: &MailOp,
) -> sqlx::Result<Option<Relabeling>> {
    if !message_exists(conn, account_id, message_id).await? {
        return Ok(None);
    }
    let labels = stored_labels(conn, account_id, message_id).await?;
    let waiting = pending_mail_ops(conn, account_id, message_id).await?;
    let before = with_changes(&labels, &waiting);
    let after = with_changes(&before, [op]);
    Ok((before != after).then_some(Relabeling { before, after }))
}

/// Zeigt eine Mail schon so, wie sie nach einer eigenen Änderung bei Gmail steht. In
/// `message_label` bleibt, was Gmail bisher sagt.
pub async fn show_relabeling(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    Relabeling { before, after }: &Relabeling,
) -> sqlx::Result<()> {
    let mut shown = Message::default();
    show_labels(&mut shown, after);
    sqlx::query(
        "UPDATE message SET folder_id = ?, is_read = ?, flag_status = ?
         WHERE account_id = ? AND id = ?",
    )
    .bind(shown.folder_id)
    .bind(shown.is_read)
    .bind(shown.flag_status)
    .bind(account_id)
    .bind(message_id)
    .execute(&mut *conn)
    .await?;
    // Gmail zählt je Label: Eine Mail an sich selbst zählt in beiden Ordnern.
    for place in Place::ALL {
        let count = |labels: &BTreeSet<String>| {
            let is_there = labels.contains(place.id());
            let is_unread = is_there && labels.contains(UNREAD);
            (i64::from(is_there), i64::from(is_unread))
        };
        let (then, now) = (count(before), count(after));
        if then != now {
            let (total, unread) = (now.0 - then.0, now.1 - then.1);
            adjust_folder_counts(conn, account_id, place.id(), total, unread).await?;
        }
    }
    Ok(())
}

/// Macht `op` zur letzten von den Änderungen an einer Mail, die noch nicht unterwegs sind, und
/// gibt zurück, was danach zu senden ist. Je Art gibt es davon nur eine, und keine zwei sagen
/// etwas über dasselbe Label oder den Platz; deshalb ist gleich, in welcher Reihenfolge sie
/// hinausgehen.
pub async fn supersede_unstarted(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    op: MailOp,
) -> sqlx::Result<MailOp> {
    let earlier = match &op {
        MailOp::Label(_) | MailOp::Move { .. } => {
            unstarted_mail_op(conn, account_id, message_id, "label").await?
        }
        _ => None,
    };
    let earlier = earlier.and_then(|(id, op)| match op {
        MailOp::Label(op) => Some((id, op)),
        _ => None,
    });
    match (op, earlier) {
        (MailOp::Label(mut op), earlier) => {
            if op.destination_id.is_some() {
                let moved = unstarted_mail_op(conn, account_id, message_id, "move").await?;
                // Die überholte Änderung holte sie vielleicht erst aus dem Papierkorb.
                op.only_from_inbox &= moved.is_none();
                drop_unstarted_ops_of_kind(conn, account_id, message_id, "move").await?;
            }
            Ok(MailOp::Label(match earlier {
                Some((_, earlier)) => earlier.followed_by(op),
                None => op,
            }))
        }
        (op @ MailOp::Move { .. }, Some((id, earlier))) => {
            change_label_op(conn, account_id, &id, earlier.in_place()).await?;
            Ok(op)
        }
        (op, _) => Ok(op),
    }
}

/// IDs der Mails in der Ansicht eines Labels: alle, die es tragen, samt den eigenen Änderungen,
/// außer in Papierkorb, Spam und „Entwürfe“.
pub async fn labeled_ids(
    db: &Db,
    account_id: &str,
    label_id: &str,
) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar(concat!(
        "SELECT id FROM message WHERE account_id = ?1 AND folder_id NOT IN ",
        discarded_folders!(),
        " AND ",
        listed_under_label!()
    ))
    .bind(account_id)
    .bind(label_id)
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Ob Gmail zuletzt sagte, dass die Mail dieses Label trägt.
pub async fn has_label(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
    label: &str,
) -> sqlx::Result<bool> {
    let labels = stored_labels(conn, account_id, message_id).await?;
    Ok(labels.contains(label))
}

async fn stored_labels(
    conn: &mut SqliteConnection,
    account_id: &str,
    message_id: &str,
) -> sqlx::Result<BTreeSet<String>> {
    let labels: Vec<String> = sqlx::query_scalar(
        "SELECT label_id FROM message_label WHERE account_id = ? AND message_id = ?",
    )
    .bind(account_id)
    .bind(message_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(labels.into_iter().collect())
}

/// Überträgt neue Labels samt dem, was aus ihnen folgt, auf eine Mail, die es lokal gibt. Fehlt
/// sie, legt es keine an: Vielleicht hat sie jemand gerade geöffnet, und Gmail kannte sie nicht
/// mehr. Gibt zurück, ob es sie gab.
pub async fn relabel_message(
    conn: &mut SqliteConnection,
    account_id: &str,
    message: &Message,
) -> sqlx::Result<bool> {
    let is_known = message_exists(conn, account_id, &message.id).await?;
    if is_known {
        upsert_synced_message(conn, account_id, message).await?;
    }
    Ok(is_known)
}

/// Alle Mails eines Kontos.
pub async fn message_ids(db: &Db, account_id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT id FROM message WHERE account_id = ?")
        .bind(account_id)
        .fetch_all(db)
        .await
}

/// Die Labels der Mails unter `ids`, die es lokal gibt.
pub async fn labels_of_messages(
    db: &Db,
    account_id: &str,
    ids: &[&str],
) -> sqlx::Result<HashMap<String, BTreeSet<String>>> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT m.id, l.label_id FROM json_each(?2) j
         JOIN message m ON m.account_id = ?1 AND m.id = j.value
         LEFT JOIN message_label l ON l.account_id = m.account_id AND l.message_id = m.id",
    )
    .bind(account_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (id, label) in rows {
        found.entry(id).or_default().extend(label);
    }
    Ok(found)
}

/// Welche der Mails unter `ids` es lokal gibt oder an welchen noch eine eigene Änderung aussteht,
/// etwa das Löschen.
pub async fn known_or_changing_mails(
    db: &Db,
    account_id: &str,
    ids: &[&str],
) -> sqlx::Result<HashSet<String>> {
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT value FROM json_each(?2)
         WHERE EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = value)
            OR EXISTS (SELECT 1 FROM pending_op
                       WHERE account_id = ?1 AND entity = 'mail' AND target_id = value)",
    )
    .bind(account_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    Ok(known.into_iter().collect())
}

/// Speichert von den Suchtreffern `found` die, die es lokal noch nicht gibt, und nennt alle, wie
/// sie jetzt lokal stehen. `None`, und nichts ist gespeichert, wenn der Abgleich inzwischen an
/// einem anderen Stand ist als `as_of`, bis zu dem die Treffer stimmen. Nur mit der Sperre des
/// Abgleichs aufrufen, sonst übersieht er sie vielleicht gerade.
///
/// Ob eine davon neu ist, zeigen erst die Änderungen. Ein Vermerk sorgt dafür, dass sie sich
/// dann noch meldet.
pub async fn store_found_gmail(
    db: &Db,
    account_id: &str,
    found: &[Message],
    as_of: &str,
) -> sqlx::Result<Option<Vec<Message>>> {
    let mut tx = begin_write(db).await?;
    match gmail_history_id(&mut *tx, account_id).await? {
        Some(state) if state != as_of => return Ok(None),
        Some(_) => {}
        // Vor dem ersten Abgleich: Er beginnt dann hier.
        None => set_gmail_history_id(&mut tx, account_id, as_of).await?,
    }
    let mut stored = Vec::with_capacity(found.len());
    for message in found {
        let id = message.id.as_str();
        if !message_exists(&mut tx, account_id, id).await? {
            if noted_mail(&mut *tx, account_id, &[id]).await?.is_empty() {
                let mail = MissingMail {
                    id: id.to_owned(),
                    has_attachments: message.has_attachments,
                    is_new: false,
                };
                note_changed_mail(&mut tx, account_id, &mail).await?;
            }
            upsert_synced_message(&mut tx, account_id, message).await?;
            // Hat schon eine Liste sie vermerkt, kommt sie darüber nicht noch einmal.
            mark_missed_for_rules(&mut tx, account_id, id).await?;
        }
        stored.extend(find_message(&mut tx, account_id, id).await?);
    }
    tx.commit().await?;
    Ok(Some(stored))
}

// ---------- Fehlende Mails ----------

/// Steht in `gmail_missing` an der Stelle des Ordners oder Labels, wenn eine Mail nicht über dessen Liste
/// bekannt wurde, sondern über die Änderungen am Postfach. Wo sie liegt, zeigt sich erst beim
/// Holen. So kann kein Ordner heißen, siehe `google::places`.
pub const CHANGED_MAIL: &str = "#changed";

/// Eine Mail, die noch zu holen ist.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct MissingMail {
    #[sqlx(rename = "message_id")]
    pub id: String,
    /// `None`, wenn das erst an der ganzen Mail zu sehen ist.
    pub has_attachments: Option<bool>,
    /// Sie kam an, seit Daylane die Änderungen am Postfach verfolgt; geht vor.
    pub is_new: bool,
}

/// Was zu einer Mail vermerkt ist, vielleicht in mehreren Ordnern und Labels.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct NotedMail {
    pub has_attachments: Option<bool>,
    pub is_new: bool,
    pub is_unreadable: bool,
}

/// Die Vermerke zu den Mails unter `ids`.
pub async fn noted_mail(
    db: impl SqliteExecutor<'_>,
    account_id: &str,
    ids: &[&str],
) -> sqlx::Result<HashMap<String, NotedMail>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        message_id: String,
        #[sqlx(flatten)]
        noted: NotedMail,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT message_id,
                MAX(CASE attachments_unknown WHEN 0 THEN has_attachments END) AS has_attachments,
                MAX(is_new) AS is_new, MAX(is_unreadable) AS is_unreadable
         FROM gmail_missing
         WHERE account_id = ?1 AND message_id IN (SELECT value FROM json_each(?2))
         GROUP BY message_id",
    )
    .bind(account_id)
    .bind(json!(ids).to_string())
    .fetch_all(db)
    .await?;
    let noted = rows.into_iter().map(|row| (row.message_id, row.noted));
    Ok(noted.collect())
}

/// Vermerkt eine Mail unter [`CHANGED_MAIL`] und nur noch dort, vor allen bisherigen.
pub async fn note_changed_mail(
    conn: &mut SqliteConnection,
    account_id: &str,
    mail: &MissingMail,
) -> sqlx::Result<()> {
    forget_missing_mail(conn, account_id, &mail.id).await?;
    sqlx::query(
        "INSERT INTO gmail_missing
             (position, account_id, folder_id, message_id, has_attachments,
              attachments_unknown, is_new)
         SELECT MIN(0, COALESCE(MIN(position), 0)) - 1, ?, ?, ?, ?, ?, ? FROM gmail_missing",
    )
    .bind(account_id)
    .bind(CHANGED_MAIL)
    .bind(&mail.id)
    .bind(mail.has_attachments.unwrap_or_default())
    .bind(mail.has_attachments.is_none())
    .bind(mail.is_new)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Welche von `ids` schon gespeichert sind, gleich an welchem Platz, oder im Ordner oder Label
/// `folder_id` oder unter [`CHANGED_MAIL`] als fehlend vermerkt.
pub async fn known_gmail_messages(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    ids: &[String],
) -> sqlx::Result<HashSet<String>> {
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT j.value FROM json_each(?3) j
         WHERE EXISTS (SELECT 1 FROM message WHERE account_id = ?1 AND id = j.value)
            OR EXISTS (SELECT 1 FROM gmail_missing
                       WHERE account_id = ?1 AND folder_id IN (?2, ?4)
                         AND message_id = j.value)",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(json!(ids).to_string())
    .bind(CHANGED_MAIL)
    .fetch_all(db)
    .await?;
    Ok(known.into_iter().collect())
}

/// Vermerkt fehlende Mails in dieser Reihenfolge, alle oder keine.
pub async fn add_missing_mail(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    mails: &[MissingMail],
) -> sqlx::Result<()> {
    if mails.is_empty() {
        return Ok(());
    }
    let mut tx = begin_write(db).await?;
    for mail in mails {
        sqlx::query(
            "INSERT OR IGNORE INTO gmail_missing
                 (account_id, folder_id, message_id, has_attachments, attachments_unknown,
                  is_new)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(account_id)
        .bind(folder_id)
        .bind(&mail.id)
        .bind(mail.has_attachments.unwrap_or_default())
        .bind(mail.has_attachments.is_none())
        .bind(mail.is_new)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Vergisst die Vermerke zu Mails, die es inzwischen lokal gibt.
pub async fn tidy_missing_mail(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM gmail_missing WHERE account_id = ?1 AND folder_id = ?2
           AND EXISTS (SELECT 1 FROM message
                       WHERE account_id = ?1 AND id = gmail_missing.message_id)",
    )
    .bind(account_id)
    .bind(folder_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Vergisst die Vermerke unter [`CHANGED_MAIL`] zu Mails, die es inzwischen lokal gibt: Die Suche
/// war schneller. Gibt sie zurück und ob sie als neu vermerkt waren.
pub async fn take_found_mail(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> sqlx::Result<Vec<(Message, bool)>> {
    let noted: Vec<(String, bool)> = sqlx::query_as(
        "DELETE FROM gmail_missing WHERE account_id = ?1 AND folder_id = ?2
           AND EXISTS (SELECT 1 FROM message
                       WHERE account_id = ?1 AND id = gmail_missing.message_id)
         RETURNING message_id, is_new",
    )
    .bind(account_id)
    .bind(CHANGED_MAIL)
    .fetch_all(&mut *conn)
    .await?;
    let mut found = Vec::with_capacity(noted.len());
    for (id, is_new) in noted {
        let message = find_message(conn, account_id, &id).await?;
        found.extend(message.map(|message| (message, is_new)));
    }
    Ok(found)
}

/// Die nächsten fehlenden Mails: neue oder, wenn es keine gibt, ältere.
pub async fn next_missing_mail(
    db: &Db,
    account_id: &str,
    folder_id: &str,
    limit: u32,
) -> sqlx::Result<Vec<MissingMail>> {
    sqlx::query_as(
        "SELECT message_id, is_new,
                CASE attachments_unknown WHEN 0 THEN has_attachments END AS has_attachments
         FROM gmail_missing
         WHERE account_id = ?1 AND folder_id = ?2 AND is_unreadable = 0
           AND is_new = (SELECT MAX(is_new) FROM gmail_missing
                         WHERE account_id = ?1 AND folder_id = ?2 AND is_unreadable = 0)
         ORDER BY position LIMIT ?3",
    )
    .bind(account_id)
    .bind(folder_id)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn count_missing_mail(db: &Db, account_id: &str, folder_id: &str) -> sqlx::Result<usize> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM gmail_missing
         WHERE account_id = ? AND folder_id = ? AND is_unreadable = 0",
    )
    .bind(account_id)
    .bind(folder_id)
    .fetch_one(db)
    .await?;
    Ok(usize::try_from(count).unwrap_or_default())
}

/// Vergisst jeden Vermerk zu einer Mail: Es gibt sie lokal oder bei Gmail nicht mehr.
pub async fn forget_missing_mail(
    conn: &mut SqliteConnection,
    account_id: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM gmail_missing WHERE account_id = ? AND message_id = ?")
        .bind(account_id)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Mit der Antwort zu dieser Mail lässt sich nichts anfangen; sie bleibt weg.
pub async fn skip_missing_mail(db: &Db, account_id: &str, id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE gmail_missing SET is_unreadable = 1 WHERE account_id = ? AND message_id = ?",
    )
    .bind(account_id)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        delete_message, open_in_memory, remove_account, upsert_account, upsert_messages,
    };
    use super::*;

    const ACCOUNT: &str = "google-1";

    async fn db() -> Db {
        let db = open_in_memory().await;
        for id in [ACCOUNT, "google-2"] {
            let email = format!("{id}@example.org");
            upsert_account(&db, id, &email, None).await.unwrap();
        }
        db
    }

    fn label(id: &str, name: &str) -> GmailLabel {
        GmailLabel {
            id: id.into(),
            name: name.into(),
            ..GmailLabel::default()
        }
    }

    fn mail(id: &str, labels: &[&str]) -> Message {
        Message {
            id: id.into(),
            folder_id: "INBOX".into(),
            labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
            ..Message::default()
        }
    }

    async fn count(db: &Db, table: &'static str) -> i64 {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
        query.fetch_one(db).await.unwrap()
    }

    #[tokio::test]
    async fn labels_follow_gmail_and_leave_with_mail_and_account() {
        let db = db().await;
        let first = [label("INBOX", "INBOX"), label("Label_1", "Verein")];
        set_gmail_labels(&db, ACCOUNT, &first).await.unwrap();
        set_gmail_labels(&db, "google-2", &first).await.unwrap();
        // `Label_9` stand noch in keiner Liste.
        let mails = [
            mail("m-1", &["INBOX", "Label_1", "Label_9"]),
            mail("m-2", &["Label_1"]),
        ];
        for account in [ACCOUNT, "google-2"] {
            upsert_messages(&db, account, &mails).await.unwrap();
        }
        assert_eq!(
            message_labels(&db, ACCOUNT, "m-1").await,
            ["INBOX", "Label_1", "Label_9"]
        );

        let renamed = [label("INBOX", "INBOX"), label("Label_1", "Chor")];
        set_gmail_labels(&db, ACCOUNT, &renamed).await.unwrap();
        assert_eq!(gmail_labels(&db, ACCOUNT).await.unwrap(), renamed);
        // Auch in dieser nicht, also gibt es das Label nicht mehr.
        assert_eq!(
            message_labels(&db, ACCOUNT, "m-1").await,
            ["INBOX", "Label_1"]
        );
        assert_eq!(message_labels(&db, ACCOUNT, "m-2").await, ["Label_1"]);

        set_gmail_labels(&db, ACCOUNT, &renamed[..1]).await.unwrap();
        assert_eq!(message_labels(&db, ACCOUNT, "m-1").await, ["INBOX"]);
        assert_eq!(gmail_labels(&db, "google-2").await.unwrap(), first);
        assert_eq!(message_labels(&db, "google-2", "m-2").await, ["Label_1"]);

        let changed = [mail("m-1", &["UNREAD"])];
        upsert_messages(&db, ACCOUNT, &changed).await.unwrap();
        assert_eq!(message_labels(&db, ACCOUNT, "m-1").await, ["UNREAD"]);
        // Ohne Angabe bleiben sie.
        let unknown = Message {
            labels: None,
            ..mail("m-1", &[])
        };
        upsert_messages(&db, ACCOUNT, &[unknown]).await.unwrap();
        assert_eq!(message_labels(&db, ACCOUNT, "m-1").await, ["UNREAD"]);

        delete_message(&db, ACCOUNT, "m-1").await.unwrap();
        assert!(message_labels(&db, ACCOUNT, "m-1").await.is_empty());
        remove_account(&db, "google-2").await.unwrap();
        assert_eq!(count(&db, "message_label").await, 0);
        assert_eq!(count(&db, "gmail_label").await, 1);
    }

    #[tokio::test]
    async fn new_mail_goes_before_older() {
        let db = db().await;
        let missing = |id: &str, is_new| MissingMail {
            id: id.into(),
            has_attachments: Some(false),
            is_new,
        };
        let older = [
            missing("a-3", false),
            missing("a-2", false),
            missing("a-1", false),
        ];
        add_missing_mail(&db, ACCOUNT, "INBOX", &older)
            .await
            .unwrap();
        add_missing_mail(&db, ACCOUNT, "SENT", &older[..1])
            .await
            .unwrap();
        let next = async || {
            let next = next_missing_mail(&db, ACCOUNT, "INBOX", 2).await.unwrap();
            next.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(next().await, ["a-3", "a-2"]);
        add_missing_mail(
            &db,
            ACCOUNT,
            "INBOX",
            &[missing("b-1", true), older[0].clone()],
        )
        .await
        .unwrap();
        assert_eq!(next().await, ["b-1"]);
        skip_missing_mail(&db, ACCOUNT, "b-1").await.unwrap();
        assert_eq!(next().await, ["a-3", "a-2"]);

        upsert_messages(&db, ACCOUNT, &[mail("a-3", &[])])
            .await
            .unwrap();
        tidy_missing_mail(&db, ACCOUNT, "INBOX").await.unwrap();
        let mut conn = db.acquire().await.unwrap();
        forget_missing_mail(&mut conn, ACCOUNT, "a-2")
            .await
            .unwrap();
        drop(conn);
        assert_eq!(next().await, ["a-1"]);
        assert_eq!(count_missing_mail(&db, ACCOUNT, "INBOX").await.unwrap(), 1);

        let ids: Vec<String> = ["a-3", "b-1", "a-1", "c-1"].map(str::to_owned).into();
        let known = known_gmail_messages(&db, ACCOUNT, "INBOX", &ids)
            .await
            .unwrap();
        assert_eq!(known.len(), 3, "{known:?}");
        assert!(!known.contains("c-1"));
    }

    #[tokio::test]
    async fn changed_mail_waits_in_one_place_the_newest_first() {
        let db = db().await;
        let missing = |id: &str, is_new| MissingMail {
            id: id.into(),
            has_attachments: Some(false),
            is_new,
        };
        let listed = [missing("a-2", false), missing("a-1", false)];
        for folder in ["INBOX", "SENT"] {
            add_missing_mail(&db, ACCOUNT, folder, &listed)
                .await
                .unwrap();
        }
        let mut conn = db.acquire().await.unwrap();
        for mail in [
            missing("alt", false),
            missing("a-2", true),
            missing("neu", true),
        ] {
            note_changed_mail(&mut conn, ACCOUNT, &mail).await.unwrap();
        }
        drop(conn);
        let of = async |folder: &str| {
            let next = next_missing_mail(&db, ACCOUNT, folder, 9).await.unwrap();
            next.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(of(CHANGED_MAIL).await, ["neu", "a-2"]);
        assert_eq!(of("INBOX").await, ["a-1"]);
        assert_eq!(of("SENT").await, ["a-1"]);
        // Keine Liste vermerkt sie noch einmal.
        let ids = ["a-2".to_owned(), "alt".to_owned()];
        let known = known_gmail_messages(&db, ACCOUNT, "INBOX", &ids)
            .await
            .unwrap();
        assert_eq!(known.len(), 2);
        assert!(
            known_gmail_messages(&db, "google-2", "INBOX", &ids)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
