//! Adressen aus Mails für Adressvorschläge: an wen das Konto geschrieben hat
//! und wer ihm geschrieben hat. Nichts davon wird eigens gespeichert; die
//! Abfrage liest die Mails, die der Volltextindex zu den getippten Buchstaben
//! findet.

use sqlx::Row;

use super::Db;

/// Eine Adresse, wie sie in einer Mail vorkommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressUse {
    pub address: String,
    pub name: Option<String>,
    /// Gesendet bzw. empfangen am, UTC.
    pub at: Option<String>,
    /// `true`: Empfänger einer eigenen Mail (An, Cc); `false`: Absender einer
    /// empfangenen Mail.
    pub sent: bool,
}

/// Adressen aus den neuesten `message_limit` Mails, deren Absender oder
/// Empfänger zu `query` (siehe `super::fts_query`) passen, neueste zuerst.
/// Eine Mail gilt als eigene, wenn `own_address` sie geschickt hat; dann
/// zählen ihre Empfänger, sonst ihr Absender. Entwürfe zählen nicht. Welche
/// Adresse einer Mail wirklich passt, entscheidet der Aufrufer.
pub async fn address_uses(
    db: &Db,
    account_id: &str,
    own_address: &str,
    query: &str,
    message_limit: i64,
) -> sqlx::Result<Vec<AddressUse>> {
    let rows = sqlx::query(
        "WITH hit AS (
             SELECT from_address, from_name, to_recipients, cc_recipients,
                    COALESCE(sent_at, received_at) AS at,
                    lower(COALESCE(from_address, '')) = lower(?2) AS mine
             FROM message
             WHERE account_id = ?1 AND COALESCE(is_draft, 0) = 0
               AND rowid IN (SELECT rowid FROM message_search WHERE message_search MATCH ?3)
             ORDER BY received_at DESC
             LIMIT ?4
         )
         SELECT json_extract(r.value, '$.address') AS address,
                json_extract(r.value, '$.name') AS name, hit.at AS at, 1 AS sent
         FROM hit,
              json_each(json_array(json(COALESCE(NULLIF(hit.to_recipients, ''), '[]')),
                                   json(COALESCE(NULLIF(hit.cc_recipients, ''), '[]')))) l,
              json_each(l.value) r
         WHERE hit.mine
         UNION ALL
         SELECT from_address, from_name, at, 0
         FROM hit
         WHERE NOT hit.mine AND from_address IS NOT NULL
         ORDER BY at DESC",
    )
    .bind(account_id)
    .bind(own_address)
    .bind(format!("{{sender recipients}} : ({query})"))
    .bind(message_limit)
    .fetch_all(db)
    .await?;
    rows.iter()
        .filter_map(|r| {
            let address: Option<String> = r.try_get("address").ok()?;
            let address = address?.trim().to_owned();
            (!address.is_empty()).then(|| -> sqlx::Result<AddressUse> {
                Ok(AddressUse {
                    address,
                    name: r
                        .try_get::<Option<String>, _>("name")?
                        .map(|n| n.trim().to_owned())
                        .filter(|n| !n.is_empty()),
                    at: r.try_get("at")?,
                    sent: r.try_get("sent")?,
                })
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{
        fts_query, open_in_memory, person_messages, upsert_account, upsert_message,
    };
    use super::*;
    use crate::model::{Message, Recipient};

    const ACCOUNT: &str = "acc-1";
    const ME: &str = "alex@example.org";

    fn who(name: &str, address: &str) -> Recipient {
        Recipient {
            name: Some(name.into()),
            address: Some(address.into()),
        }
    }

    async fn mailbox() -> Db {
        let db = open_in_memory().await;
        upsert_account(&db, ACCOUNT, ME, Some("Alex"))
            .await
            .unwrap();
        let mails = [
            Message {
                id: "in-1".into(),
                folder_id: "inbox".into(),
                from: Some(who("Jörg Krämer", "joerg@moebel.example")),
                to_recipients: Some(vec![
                    who("Alex", ME),
                    who("Anna Berger", "anna@firma.example"),
                ]),
                received_at: Some("2026-12-01T08:00:00Z".into()),
                ..Message::default()
            },
            Message {
                id: "out-1".into(),
                folder_id: "sentitems".into(),
                from: Some(who("Alex", "Alex@Example.org")),
                to_recipients: Some(vec![who("Anna Berger", "anna@firma.example")]),
                cc_recipients: Some(vec![who("Ben Kraus", "ben@firma.example")]),
                sent_at: Some("2026-12-02T09:00:00Z".into()),
                received_at: Some("2026-12-02T09:00:01Z".into()),
                ..Message::default()
            },
            Message {
                id: "draft-1".into(),
                folder_id: "drafts".into(),
                from: Some(who("Alex", ME)),
                to_recipients: Some(vec![who("Annika", "annika@example.net")]),
                is_draft: Some(true),
                received_at: Some("2026-12-03T09:00:00Z".into()),
                ..Message::default()
            },
        ];
        let mut conn = db.acquire().await.unwrap();
        for mail in &mails {
            upsert_message(&mut conn, ACCOUNT, mail).await.unwrap();
        }
        db
    }

    #[tokio::test]
    async fn own_mails_give_recipients_others_give_senders() {
        let db = mailbox().await;
        let uses = address_uses(&db, ACCOUNT, ME, &fts_query("an").unwrap(), 100)
            .await
            .unwrap();
        // Die eigene Mail passt über Anna; ihre Empfänger zählen, auch Ben.
        // Die empfangene Mail passt über Anna (Empfängerin); es zählt nur
        // der Absender. Der Entwurf zählt nicht.
        let found: Vec<_> = uses.iter().map(|u| (u.address.as_str(), u.sent)).collect();
        assert_eq!(
            found,
            [
                ("anna@firma.example", true),
                ("ben@firma.example", true),
                ("joerg@moebel.example", false),
            ]
        );
        assert_eq!(uses[0].name.as_deref(), Some("Anna Berger"));
        assert_eq!(uses[0].at.as_deref(), Some("2026-12-02T09:00:00Z"));
    }

    #[tokio::test]
    async fn person_messages_match_the_whole_address() {
        let db = mailbox().await;
        let find = async |address: &str| {
            person_messages(&db, ACCOUNT, &[address.to_owned()], 10)
                .await
                .unwrap()
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(find("anna@firma.example").await, ["out-1", "in-1"]);
        // Groß- und Kleinschreibung in der Mail zählt nicht, der Entwurf fehlt.
        assert_eq!(find("alex@example.org").await, ["out-1", "in-1"]);
        assert!(find("annika@example.net").await.is_empty());
        // Ein Teil einer Adresse ist keine Adresse.
        assert!(find("firma.example").await.is_empty());
        assert!(find("\"").await.is_empty());
    }

    #[tokio::test]
    async fn matches_only_sender_and_recipients_without_accents() {
        let db = mailbox().await;
        let uses = address_uses(&db, ACCOUNT, ME, &fts_query("kram").unwrap(), 100)
            .await
            .unwrap();
        assert_eq!(uses.len(), 1);
        assert_eq!(uses[0].address, "joerg@moebel.example");
        let none = address_uses(&db, ACCOUNT, ME, &fts_query("angebot").unwrap(), 100)
            .await
            .unwrap();
        assert!(none.is_empty());
    }
}
