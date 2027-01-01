//! Das ganze Postfach mit Gmail vergleichen.
//!
//! Nötig ist das, wenn das Buch über die Änderungen nicht weit genug zurückreicht (siehe
//! [`super::changes`]). Niemand weiß dann, was inzwischen gelesen, verschoben oder gelöscht
//! wurde. Alle Mails neu zu holen dauerte bei großen Postfächern Stunden. Listen von IDs
//! genügen, denn eine Seite nennt 500 Mails und kostet so viel wie eine Viertelmail:
//!
//! 1. Die Liste aller Mails sagt, welche es noch gibt.
//! 2. Die Liste je Label sagt, welche es tragen. Daraus folgen Platz, gelesen und markiert.
//!    Nennt sie weniger Mails, als Gmail für das Label zählt, gilt sie nicht allein.
//! 3. Darüber kommt, was seit Beginn geschah (`history.list`). So stimmt auch, was sich
//!    zwischen zwei Listen änderte.
//! 4. Was in keiner Liste steht oder nach einer zu kurzen ein Label verlöre, fragt Daylane
//!    einzeln nach. Nur wenn Gmail die Mail dann nicht kennt, verschwindet sie. Eine Liste,
//!    die sich beim Blättern ändert, könnte sonst eine auslassen.
//!
//! Der Vergleich gilt den Mails, die es zu Beginn lokal gab. Was fehlt, bringen die Listen der
//! Ordner ([`super::messages`]), die dafür von vorn beginnen.
//!
//! Er läuft in Abschnitten, zwischen denen die Sperre des Kontos frei ist. Wie weit er ist,
//! weiß nur der Speicher: Nach einem Neustart beginnt er von vorn. Dass er aussteht, steht in
//! der Datenbank, bis er zu Ende ist (`db::comparison_is_due`).

use std::collections::{BTreeSet, HashMap};

use serde::Deserialize;
use tokio::task::JoinSet;

use super::changes;
use super::http::cost;
use super::messages::{PARALLEL, SECTION, list_page};
use super::places::{self, Place, relabeled};
use super::{GoogleClient, stored};
use crate::db;
use crate::model::{MailboxChanges, Message};
use crate::provider::ProviderError;
use crate::texts;

/// So viele Mails ändert ein Abschnitt etwa, bevor er die Sperre freigibt.
const CHANGES: usize = 500;
/// So viele Mails vergleicht er auf einmal mit der Datenbank.
const BATCH: usize = 1_000;

/// Ohne diese Labels wüsste niemand, wo eine Mail liegt und ob sie gelesen ist.
const ESSENTIAL: [&str; 7] = [
    "TRASH", "SPAM", "DRAFT", "INBOX", "SENT", "UNREAD", "STARRED",
];

/// Ein angefangener Vergleich.
pub(super) struct Comparison {
    /// Stand des Postfachs vor der ersten Liste.
    start: String,
    /// Laut Profil gibt es Mails.
    expects_mail: bool,
    labels: Vec<Label>,
    /// Die Mails, die es zu Beginn lokal gab.
    mails: HashMap<String, Found>,
    /// Liste, die gerade an der Reihe ist: erst die aller Mails, dann die der Labels.
    list: usize,
    /// Marke der nächsten Seite; `None`: die erste.
    next: Option<String>,
    /// So viele Mails nannte die Liste bisher.
    seen: usize,
    /// So viele trugen das Label laut Gmail vor der ersten Seite.
    expected: Option<usize>,
    /// Bei Gmail gefunden; ihre Labels sind noch zu übertragen.
    listed: Vec<String>,
    /// Was die Listen über diese sagen, genügt nicht; sie sind noch nachzufragen.
    unclear: Vec<String>,
}

struct Label {
    id: String,
    /// Sonst bleibt es an den Mails, wie es ist.
    has_list: bool,
    /// Die Liste nannte weniger Mails, als Gmail zählt.
    is_short: bool,
}

/// Was die Listen bisher über eine Mail sagen.
#[derive(Default)]
struct Found {
    is_listed: bool,
    /// Stellen in [`Comparison::labels`].
    labels: Vec<usize>,
}

/// Vergleicht einen Abschnitt weit und speichert, was sich dabei zeigt. `None`, wenn kein
/// Vergleich aussteht.
pub(super) async fn compare(
    client: &GoogleClient,
) -> Result<Option<MailboxChanges>, ProviderError> {
    let (db, account_id) = (&client.db, client.account_id.as_str());
    let is_due = db::comparison_is_due(db, account_id)
        .await
        .map_err(stored)?;
    if !is_due {
        return Ok(None);
    }
    let known = client.progress().comparison.take();
    let mut comparison = match known {
        Some(comparison) => comparison,
        None => Comparison::begin(client).await?,
    };
    let result = comparison.advance(client).await;
    match &result {
        Ok(_) if comparison.is_done() => {
            client.progress().empty_lists.clear();
            db::finish_comparison(db, account_id)
                .await
                .map_err(stored)?;
        }
        // Eine Marke, die nicht mehr gilt, oder eine Antwort, die nicht stimmen kann: von vorn.
        Err(
            ProviderError::Rejected(_)
            | ProviderError::NotFound(_)
            | ProviderError::InvalidResponse(_),
        ) => {}
        _ => client.progress().comparison = Some(comparison),
    }
    result.map(Some)
}

impl Comparison {
    async fn begin(client: &GoogleClient) -> Result<Self, ProviderError> {
        let (db, account_id) = (&client.db, client.account_id.as_str());
        // Der Stand vor allem anderen; was danach geschieht, kommt am Ende darüber.
        let profile = changes::profile(client).await?;
        let mut labels: Vec<String> = ESSENTIAL.map(str::to_owned).into();
        for label in places::fetch_labels(client).await? {
            if !labels.contains(&label.id) {
                labels.push(label.id);
            }
        }
        let mails = db::message_ids(db, account_id).await.map_err(stored)?;
        let mails = mails.into_iter().map(|id| (id, Found::default()));
        Ok(Self {
            start: profile.history_id,
            expects_mail: profile.messages_total > 0,
            labels: labels
                .into_iter()
                .map(|id| Label {
                    id,
                    has_list: true,
                    is_short: false,
                })
                .collect(),
            mails: mails.collect(),
            list: 0,
            next: None,
            seen: 0,
            expected: None,
            listed: Vec::new(),
            unclear: Vec::new(),
        })
    }

    fn has_every_list(&self) -> bool {
        self.list > self.labels.len()
    }

    fn is_done(&self) -> bool {
        self.mails.is_empty()
            || (self.has_every_list() && self.listed.is_empty() && self.unclear.is_empty())
    }

    /// Scheitert ein Abschnitt, kann derselbe noch einmal beginnen.
    async fn advance(&mut self, client: &GoogleClient) -> Result<MailboxChanges, ProviderError> {
        let changed = if self.is_done() {
            0
        } else if !self.has_every_list() {
            self.read_page(client).await?;
            0
        } else if !self.listed.is_empty() {
            self.relabel(client).await?
        } else {
            self.check(client).await?
        };
        Ok(MailboxChanges {
            changed,
            // Neu war davon nichts; das entscheiden die Änderungen.
            new_in_inbox: Vec::new(),
        })
    }

    // ---------- Listen ----------

    /// Liest die nächste Seite der Liste, die an der Reihe ist.
    async fn read_page(&mut self, client: &GoogleClient) -> Result<(), ProviderError> {
        let label = self.list.checked_sub(1);
        let mut query = vec![("includeSpamTrash", "true")];
        if let Some(label) = label {
            query.push(("labelIds", &self.labels[label].id));
        }
        let essential = label
            .map(|label| self.labels[label].id.clone())
            .filter(|id| ESSENTIAL.contains(&id.as_str()));
        if self.next.is_none() {
            self.seen = 0;
            self.expected = match &essential {
                Some(id) => places::count(client, id).await?,
                None => None,
            };
        }
        let page = match list_page(client, &query, false, self.next.as_deref()).await {
            Ok(page) => page,
            Err(ProviderError::Rejected(_) | ProviderError::NotFound(_))
                if self.next.is_none()
                    && let Some(label) = label
                    && !ESSENTIAL.contains(&self.labels[label].id.as_str()) =>
            {
                // Vielleicht inzwischen gelöscht. Dann verschwindet es mit dem nächsten Abruf.
                self.labels[label].has_list = false;
                self.finish_list();
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let seen = self.seen + page.messages.len();
        let mut is_short = false;
        if let Some(id) = &essential
            && page.next_page_token.is_none()
            && self.expected.is_some_and(|expected| seen < expected)
        {
            // Vielleicht hat inzwischen jemand Mails das Label genommen.
            is_short = places::count(client, id)
                .await?
                .is_some_and(|now| seen < now);
        }
        if seen == 0
            && page.next_page_token.is_none()
            && match &essential {
                // Beim zweiten Mal hilft es nicht, von vorn zu beginnen. Dann fragt Daylane die
                // Mails einzeln nach.
                Some(id) => is_short && client.progress().empty_lists.insert(id.clone()),
                None => label.is_none() && self.expects_mail,
            }
        {
            let reason = texts::provider::no_mail_listed();
            return Err(ProviderError::InvalidResponse(reason.to_owned()));
        }
        self.seen = seen;
        if let Some(label) = label {
            self.labels[label].is_short = is_short;
        }
        for listed in page.messages {
            if let Some(found) = self.mails.get_mut(&listed.id) {
                found.is_listed = true;
                found.labels.extend(label);
            }
        }
        self.next = page.next_page_token;
        if self.next.is_none() {
            self.finish_list();
        }
        Ok(())
    }

    fn finish_list(&mut self) {
        self.list += 1;
        if self.has_every_list() {
            for (id, found) in &self.mails {
                if found.is_listed {
                    self.listed.push(id.clone());
                } else {
                    self.unclear.push(id.clone());
                }
            }
        }
    }

    // ---------- Labels ----------

    /// Überträgt auf die gefundenen Mails, was die Listen über sie sagen.
    async fn relabel(&mut self, client: &GoogleClient) -> Result<usize, ProviderError> {
        let (db, account_id) = (&client.db, client.account_id.as_str());
        let _labels = client.lock_labels().await;
        // In jedem Abschnitt neu: Seit dem vorigen kann ein Abruf weiter sein als die Listen.
        let since = changes::read(client, &self.start).await?;
        let mut changed = 0;
        while changed < CHANGES && !self.listed.is_empty() {
            let rest = self.listed.len().saturating_sub(BATCH);
            let ids: Vec<&str> = self.listed[rest..].iter().map(String::as_str).collect();
            let known = db::labels_of_messages(db, account_id, &ids)
                .await
                .map_err(stored)?;
            let mut mails = Vec::new();
            for (id, before) in known {
                let mut labels = self.labels_of(&id, &before);
                if let Some(change) = since.of(&id) {
                    labels = change.applied_to(&labels);
                }
                let is_unclear = self.loses_label_wrongly(&before, &labels, |label| {
                    since.of(&id).is_some_and(|change| change.mentions(label))
                });
                if is_unclear {
                    self.unclear.push(id);
                } else if labels != before {
                    mails.push(relabeled(id, labels));
                }
            }
            changed += save(client, &mails, &[]).await.map_err(stored)?;
            self.listed.truncate(rest);
        }
        Ok(changed)
    }

    /// Die Labels einer Mail nach den Listen; `before` sind die bisherigen.
    fn labels_of(&self, id: &str, before: &BTreeSet<String>) -> BTreeSet<String> {
        let found = &self.mails[id];
        let listed = found.labels.iter().map(|at| &self.labels[*at].id);
        let kept = self.labels.iter().filter(|label| !label.has_list);
        let kept = kept
            .map(|label| &label.id)
            .filter(|id| before.contains(*id));
        listed.chain(kept).cloned().collect()
    }

    /// Ob eine Mail vielleicht nur deshalb ein wesentliches Label verlöre, weil eine zu kurze
    /// Liste sie ausließ: die dieses Labels oder, wenn sie im Archiv landete, die ihres neuen
    /// Platzes. Was die Änderungen sagen (`is_told`), stimmt immer.
    fn loses_label_wrongly(
        &self,
        before: &BTreeSet<String>,
        after: &BTreeSet<String>,
        is_told: impl Fn(&str) -> bool,
    ) -> bool {
        let is_place = |id: &str| Place::of_folder(id).is_some();
        let short = self.labels.iter().filter(|label| label.is_short);
        let short: Vec<&str> = short.map(|label| label.id.as_str()).collect();
        let has_no_place = !after.iter().any(|id| is_place(id));
        let some_place_is_short = short.iter().any(|id| is_place(id));
        before.difference(after).any(|lost| {
            let through_its_list = short.contains(&lost.as_str());
            let through_another = is_place(lost) && has_no_place && some_place_is_short;
            (through_its_list || through_another) && !is_told(lost)
        })
    }

    // ---------- Nachfragen ----------

    /// Fragt die nächsten Mails nach, über die die Listen nicht genug sagen, und entfernt, was
    /// Gmail nicht mehr kennt.
    async fn check(&mut self, client: &GoogleClient) -> Result<usize, ProviderError> {
        let (db, account_id) = (&client.db, client.account_id.as_str());
        let _labels = client.lock_labels().await;
        let rest = self.unclear.len().saturating_sub(SECTION as usize);
        let ids: Vec<&str> = self.unclear[rest..].iter().map(String::as_str).collect();
        // Manche hat inzwischen schon ein Abruf entfernt.
        let known = db::labels_of_messages(db, account_id, &ids)
            .await
            .map_err(stored)?;

        let mut answers = ask(client, known.keys().cloned().collect()).await;
        let changed = answers.labels.into_iter();
        let changed = changed.filter(|(id, labels)| *labels != known[id]);
        let mails: Vec<_> = changed.map(|(id, labels)| relabeled(id, labels)).collect();
        let changed = save(client, &mails, &answers.gone).await.map_err(stored)?;
        self.unclear.truncate(rest);
        self.unclear.append(&mut answers.open);
        match answers.failure {
            Some(e) if changed == 0 => Err(e),
            // Der nächste Abschnitt trifft wieder auf den Fehler, falls es ihn noch gibt.
            _ => Ok(changed),
        }
    }
}

/// Was Gmail auf Nachfrage über einzelne Mails sagt. Eine, deren Antwort nicht lesbar ist, gibt
/// es noch; mehr ist über sie nicht zu erfahren, und sie fehlt hier.
#[derive(Default)]
pub(super) struct Answers {
    pub labels: HashMap<String, BTreeSet<String>>,
    /// Diese kennt Gmail nicht mehr.
    pub gone: Vec<String>,
    /// Nach diesen ist noch zu fragen, denn es kam `failure` dazwischen.
    open: Vec<String>,
    pub failure: Option<ProviderError>,
}

/// Fragt Mails einzeln nach.
pub(super) async fn ask(client: &GoogleClient, ids: Vec<String>) -> Answers {
    let mut answers = Answers {
        open: ids,
        ..Answers::default()
    };
    while answers.failure.is_none() && !answers.open.is_empty() {
        let rest = answers.open.len().saturating_sub(PARALLEL);
        let mut running = JoinSet::new();
        for id in answers.open.split_off(rest) {
            let client = client.clone();
            running.spawn(async move { (current_labels(&client, &id).await, id) });
        }
        for (answer, id) in running.join_all().await {
            match answer {
                Ok(labels) => {
                    answers.labels.insert(id, labels);
                }
                Err(ProviderError::NotFound(_)) => answers.gone.push(id),
                Err(ProviderError::InvalidResponse(e)) => {
                    eprintln!("Daylane: Mail bei Gmail nicht lesbar: {e}");
                }
                Err(e) => {
                    answers.open.push(id);
                    answers.failure = Some(e);
                }
            }
        }
    }
    answers
}

/// Die Labels einer Mail, wie sie jetzt bei Gmail stehen.
pub(super) async fn current_labels(
    client: &GoogleClient,
    id: &str,
) -> Result<BTreeSet<String>, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Minimal {
        #[serde(default)]
        label_ids: BTreeSet<String>,
    }
    let query = [("format", "minimal")];
    let mail: Minimal = client.get(cost::MINIMAL, &["messages", id], &query).await?;
    Ok(mail.label_ids)
}

/// Speichert neue Labels und entfernt, was es nicht mehr gibt. Gibt zurück, an wie vielen Mails
/// sich etwas änderte.
async fn save(client: &GoogleClient, mails: &[Message], gone: &[String]) -> sqlx::Result<usize> {
    if mails.is_empty() && gone.is_empty() {
        return Ok(0);
    }
    let account_id = client.account_id.as_str();
    let mut changed = gone.len();
    let mut tx = db::begin_write(&client.db).await?;
    for message in mails {
        changed += usize::from(db::relabel_message(&mut tx, account_id, message).await?);
    }
    for id in gone {
        db::delete_message_anywhere(&mut tx, account_id, id).await?;
        db::forget_missing_mail(&mut tx, account_id, id).await?;
    }
    tx.commit().await?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_an_essential_label() {
        for place in Place::ALL {
            let is_label = place != Place::Archive;
            assert_eq!(ESSENTIAL.contains(&place.id()), is_label, "{place:?}");
        }
    }
}
