//! Eigene Mails erzeugen ([`crate::compose`]), mit der Bezugsmail vom Mailserver.

use super::ImapMailbox;
use super::content::Mail;
use super::line::Talk;
use crate::compose::{Form, ReadyMail, SourceMail, Sources, compose};
use crate::model::{MessageBody, RemoteAttachment};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};

impl ImapMailbox {
    /// Erzeugt die Mail aus der Outbox, mit `sent_at` (Sekunden seit 1970) als Datum.
    pub async fn compose(
        &self,
        mail: &OutgoingMail<'_>,
        sent_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        compose(self, mail, Form::Outgoing, sent_at).await
    }

    /// Wie [`Self::compose`], aber für „Entwürfe“ statt zum Senden.
    pub(super) async fn compose_draft(
        &self,
        mail: &OutgoingMail<'_>,
        written_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        let form = Form::Draft(mail.entry.revision);
        compose(self, mail, form, written_at).await
    }
}

/// Eine Mail im geöffneten Ordner. Solange jemand aus ihr liest, gehört ihm die Verbindung.
struct Opened<'a> {
    talk: Talk<'a>,
    mail: Mail,
}

impl Sources for ImapMailbox {
    async fn source(
        &self,
        id: &str,
        _is_forward: bool,
    ) -> Result<Option<impl SourceMail>, ProviderError> {
        let mut talk = self.talk().await;
        let mail = self.mail(&mut talk, id).await?;
        Ok(mail.map(|mail| Opened { talk, mail }))
    }
}

impl SourceMail for Opened<'_> {
    async fn conversation(&mut self) -> Result<(Option<String>, Vec<String>), ProviderError> {
        match self.mail.conversation(&mut self.talk).await {
            // Ohne Verweise geht es auch, und die eigene ID liegt meist lokal.
            Err(e) if e.is_about_a_mail() => Ok(Default::default()),
            result => Ok(result?),
        }
    }

    async fn body(&mut self) -> Result<MessageBody, ProviderError> {
        Ok(self.mail.body(&mut self.talk).await?)
    }

    fn attachments(&self) -> Vec<RemoteAttachment> {
        self.mail.attachments()
    }

    async fn attachment(&mut self, id: &str) -> Result<Option<Vec<u8>>, ProviderError> {
        Ok(self.mail.attachment(&mut self.talk, id).await?)
    }
}
