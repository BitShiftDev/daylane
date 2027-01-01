//! Mail: Ordner, Mails, Anhänge, Entwürfe und Senden.

use std::future::Future;

use tokio::sync::OwnedMutexGuard;

use super::{DeliveryError, Halt, OutgoingMail, ProviderError};
use crate::db::{self, OutboxEntry};
use crate::model::{
    LabelOp, MailFolder, MailboxChanges, Message, MessageBody, MessageFlags, Page,
    RemoteAttachment, RemoteDraftContent,
};

/// Zugang zu einem Postfach.
///
/// `cursor` der Delta-Abgleiche ist beim ersten Lauf `None`, danach unverändert
/// der `Next`-Wert der vorigen Seite bzw. des vorigen Laufs. Der Aufrufer
/// interpretiert ihn nicht.
pub trait MailProvider: Sync {
    /// Ob sich das Postfach lesen lässt; sonst `NoAccess`.
    fn check_access(&self) -> impl Future<Output = Result<(), ProviderError>> + Send;

    fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<MailFolder>, ProviderError>> + Send;

    /// Übernimmt, was sich seit dem vorigen Mal am ganzen Postfach geändert hat, und speichert
    /// es selbst. Läuft vor dem Abgleich der Mails eines Ordners. Meldet ein Anbieter
    /// Änderungen je Ordner, ist hier nichts zu tun.
    fn follow_changes(&self) -> impl Future<Output = Result<MailboxChanges, ProviderError>> + Send {
        async { Ok(MailboxChanges::default()) }
    }

    /// Reichten die Änderungen in [`Self::follow_changes`] nicht weit genug zurück, vergleicht
    /// das hier das ganze Postfach, bei jedem Aufruf ein Stück weiter, und speichert, was sich
    /// dabei zeigt. Dazwischen kann anderes geschehen. `None`, wenn nichts zu vergleichen ist.
    fn compare_mailbox(
        &self,
    ) -> impl Future<Output = Result<Option<MailboxChanges>, ProviderError>> + Send {
        async { Ok(None) }
    }

    fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Message>, ProviderError>> + Send;

    /// Ob ein vollständiger Lauf alle Mails eines Ordners liefert. Sonst heißt es nichts, wenn
    /// eine fehlt, und der Abgleich löscht sie deshalb nicht.
    fn lists_every_message(&self) -> bool {
        true
    }

    /// Wartet, bis der Anbieter den nächsten Abschnitt älterer Mails (`Next::Later`) oder des
    /// Vergleichs hergibt, ohne dass alles andere warten muss.
    fn ready_for_older_messages(&self) -> impl Future<Output = ()> + Send {
        async {}
    }

    /// Wartet, bis der Anbieter den Text der nächsten Mail vorab hergibt, ohne dass ein Klick
    /// darauf warten muss.
    fn ready_to_prefetch(&self) -> impl Future<Output = ()> + Send {
        async {}
    }

    /// Ob vorab auch Texte älterer Mails kommen dürfen. Nein, wenn sonst eine Grenze des
    /// Anbieters für den ganzen Tag näher rückte; dann bleibt es vorerst bei den neuesten.
    fn has_room_for_older_texts(&self) -> impl Future<Output = bool> + Send {
        async { true }
    }

    /// ID eines Standardordners wie `inbox` oder `sentitems`; `None`, wenn es
    /// ihn im Postfach nicht gibt (z. B. kein Archiv).
    fn well_known_folder_id(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, ProviderError>> + Send;

    /// Text einer Mail; `None`, wenn es die Mail beim Anbieter nicht mehr gibt.
    fn message_body(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<MessageBody>, ProviderError>> + Send;

    /// Verschickt eine Mail aus der Outbox. Blieb ein Versuch ohne Ausgang, kommt
    /// dieselbe Mail wieder: Der Anbieter macht weiter, wo er war, und darf sie
    /// nicht doppelt verschicken.
    fn send_mail(
        &self,
        mail: &OutgoingMail<'_>,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send;

    /// Speichert einen Entwurf aus der Outbox beim Anbieter, beim zweiten Mal
    /// über den vorigen Stand. Mit `halt` kann ein langer Upload enden.
    fn save_draft(
        &self,
        mail: &OutgoingMail<'_>,
        halt: &Halt,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send;

    /// Ob Entwürfe neben allem anderen hochgeladen werden: Mails warten dann nicht darauf, und
    /// [`Self::save_draft`] beachtet `halt`.
    fn uploads_drafts_aside(&self) -> bool {
        false
    }

    /// Ob eine gesendete Mail erst mit dem nächsten Abgleich unter den Gesendeten liegt und er
    /// deshalb gleich folgen soll.
    fn sent_mail_needs_sync(&self) -> bool {
        false
    }

    /// Ob am Entwurf beim Anbieter Dateien hängen können, die Daylane nicht hat. Sonst
    /// bringt [`Self::draft_content`] sie alle mit.
    fn keeps_draft_files(&self) -> bool {
        true
    }

    /// ID des Entwurfs beim Anbieter, der mit dieser Mail der Outbox verschwinden soll. Wird
    /// er beim Senden selbst zur gesendeten Mail, bleibt er ab dann liegen.
    fn draft_to_discard<'a>(&self, entry: &'a OutboxEntry) -> Option<&'a str> {
        let id = entry.remote_draft_id.as_deref();
        id.filter(|_| !entry.send_attempted)
    }

    /// Löscht beim Anbieter den Entwurf zu einer Mail der Outbox, die Daylane verwirft.
    fn discard_draft(
        &self,
        mail: &OutgoingMail<'_>,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send {
        async move {
            if let Some(id) = self.draft_to_discard(mail.entry) {
                self.delete_message(id).await?;
                db::delete_message(mail.db, mail.account_id, id).await?;
            }
            Ok(())
        }
    }

    /// Löscht eine Mail oder einen Entwurf; fehlt sie schon, ist das kein Fehler.
    fn delete_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Hält den Abgleich davon ab, Mails zu speichern, solange das Ergebnis lebt. Gehört um
    /// jede eigene Änderung und ihre Antwort, sonst überschriebe die ältere Auskunft die
    /// neuere. `None`, wo ein späterer Abgleich jede Mail wieder nennt.
    fn lock_mail_state(&self) -> impl Future<Output = Option<OwnedMutexGuard<()>>> + Send {
        async { None }
    }

    /// Eine Mail samt dem Ordner, in dem sie liegt. `None`, wenn es sie nicht
    /// mehr gibt. Wie bei jeder eigenen Änderung kann die Antwort nur Labels nennen.
    fn get_message(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Setzt „gelesen“ bzw. die Kennzeichnung einer Mail und gibt sie danach
    /// samt Ordner zurück. `None`, wenn es die Mail nicht mehr gibt.
    fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Verschiebt eine Mail in den Ordner `destination_id` und gibt sie dort
    /// zurück; ihre ID kann sich dabei ändern. `None`, wenn der Anbieter die
    /// Mail oder den Zielordner nicht (mehr) kennt.
    fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send;

    /// Gibt und nimmt einer Mail eigene Labels, vielleicht samt neuem Platz, und gibt sie danach
    /// zurück. Labels, die es nicht mehr gibt, zählen nicht. `None`, wenn es die Mail nicht mehr
    /// gibt.
    fn label_message(
        &self,
        _message_id: &str,
        _change: &LabelOp,
    ) -> impl Future<Output = Result<Option<Message>, ProviderError>> + Send {
        async { Err(ProviderError::Unsupported) }
    }

    /// Legt einen Mailordner an, unter `parent_id` oder ohne auf oberster
    /// Ebene, und gibt ihn zurück. `None`, wenn es den Elternordner nicht
    /// mehr gibt. Gleichnamige Geschwister lehnt der Anbieter mit `Conflict` ab.
    fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Benennt einen Mailordner um und gibt ihn zurück. `None`, wenn es ihn
    /// nicht mehr gibt.
    fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Verschiebt einen Mailordner samt Inhalt; seine ID bleibt. `destination_id`
    /// darf auch ein Standardname wie `msgfolderroot` sein. `None`, wenn es
    /// einen der beiden nicht mehr gibt.
    fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<MailFolder>, ProviderError>> + Send;

    /// Löscht einen Mailordner samt Inhalt; fehlt er schon, ist das kein Fehler.
    fn delete_mail_folder(
        &self,
        folder_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Inhalt eines Entwurfs, um einen in einem anderen Programm angefangenen
    /// weiterzubearbeiten. `None`, wenn es ihn nicht mehr gibt.
    fn draft_content(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<RemoteDraftContent>, ProviderError>> + Send;

    /// Anhänge einer Mail ohne Inhalt. `None`, wenn es die Mail nicht mehr gibt.
    fn list_attachments(
        &self,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<RemoteAttachment>>, ProviderError>> + Send;

    /// Inhalt eines Anhangs; bei angehängten Mails im MIME-Format.
    /// `None`, wenn es Mail oder Anhang nicht mehr gibt.
    fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, ProviderError>> + Send;

    /// Sucht im ganzen Postfach. Die Mails tragen den Ordner, in dem sie liegen.
    fn search_messages(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<SearchHits, ProviderError>> + Send;

    /// Ob eine neue Suche die vorige beendet, weil jede viel vom Limit des Anbieters braucht.
    fn search_ends_previous(&self) -> bool {
        false
    }

    /// Bringt Treffer auf den Stand, bis zu dem das Postfach inzwischen abgeglichen ist; siehe
    /// [`SearchHits::as_of`].
    fn catch_up(
        &self,
        hits: SearchHits,
    ) -> impl Future<Output = Result<SearchHits, ProviderError>> + Send {
        async { Ok(hits) }
    }
}

/// Was eine Suche im ganzen Postfach fand.
#[derive(Debug, Default)]
pub struct SearchHits {
    pub messages: Vec<Message>,
    /// IDs weiterer Treffer. Diese Mails gab es lokal schon; es gilt, was dort steht.
    pub known: Vec<String>,
    /// Bis zu diesem Stand des Postfachs stimmen `messages` mindestens. Gespeichert werden sie
    /// nur, wenn auch der Abgleich nicht weiter ist: Was er inzwischen an ihnen geändert hätte,
    /// fehlte sonst für immer. `None`, wo ein späterer Abgleich jede Mail wieder nennt.
    pub as_of: Option<String>,
    /// Daran scheiterte die Suche mittendrin. Was sie bis dahin fand, gilt trotzdem.
    pub failure: Option<ProviderError>,
}

impl From<Vec<Message>> for SearchHits {
    fn from(messages: Vec<Message>) -> Self {
        Self {
            messages,
            ..Self::default()
        }
    }
}
