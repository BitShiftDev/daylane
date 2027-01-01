//! Eigene Mails erzeugen ([`crate::compose`]), mit der Bezugsmail von Gmail.
//!
//! Eine Weiterleitung braucht jeden Anhang genau so, wie er verschickt wurde, also holt Daylane
//! die ganze Mail am Stück. Eine Antwort zeigt nur die Bilder im Zitat. Dafür genügt der Aufbau,
//! und große Anhänge bleiben bei Gmail.

use std::sync::Arc;

use super::{GoogleClient, content};
use crate::compose::{Form, ReadyMail, SourceMail, Sources, WholeMail, compose};
use crate::mail_header as header;
use crate::model::{MessageBody, RemoteAttachment};
use crate::provider::{DeliveryError, OutgoingMail, ProviderError};
use crate::texts;

impl GoogleClient {
    /// Erzeugt die Mail aus der Outbox, mit `sent_at` (Sekunden seit 1970) als Datum. An Gmail
    /// geht sie mit ihren Blindkopien ([`ReadyMail::own_copy`]).
    pub async fn compose(
        &self,
        mail: &OutgoingMail<'_>,
        sent_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        compose(self, mail, Form::Outgoing, sent_at).await
    }

    /// Der Stand des Entwurfs, mit `written_at` (Sekunden seit 1970) als Datum.
    pub(super) async fn compose_draft(
        &self,
        mail: &OutgoingMail<'_>,
        written_at: i64,
    ) -> Result<ReadyMail, DeliveryError> {
        let form = Form::Draft(mail.entry.revision);
        compose(self, mail, form, written_at).await
    }
}

enum Found<'a> {
    Whole(WholeMail),
    Structure(&'a GoogleClient, Arc<content::Mail>),
}

impl Sources for GoogleClient {
    async fn source(
        &self,
        id: &str,
        is_forward: bool,
    ) -> Result<Option<impl SourceMail>, ProviderError> {
        if !is_forward {
            let mail = content::open(self, id).await?;
            return Ok(mail.map(|mail| Found::Structure(self, mail)));
        }
        match content::whole(self, id).await {
            Ok(content) => {
                let mail = WholeMail::read(content).ok_or_else(content::unreadable)?;
                Ok(Some(Found::Whole(mail)))
            }
            Err(ProviderError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl SourceMail for Found<'_> {
    async fn conversation(&mut self) -> Result<(Option<String>, Vec<String>), ProviderError> {
        match self {
            Self::Whole(mail) => mail.conversation().await,
            Self::Structure(_, mail) => Ok(header::conversation(mail.header.as_bytes())),
        }
    }

    async fn body(&mut self) -> Result<MessageBody, ProviderError> {
        match self {
            Self::Whole(mail) => mail.body().await,
            Self::Structure(client, mail) => {
                let body = content::body(client, &mail.id).await?;
                body.ok_or_else(|| ProviderError::NotFound(texts::mail::gone().to_owned()))
            }
        }
    }

    fn attachments(&self) -> Vec<RemoteAttachment> {
        match self {
            Self::Whole(mail) => mail.attachments(),
            Self::Structure(_, mail) => mail.attachments(),
        }
    }

    async fn attachment(&mut self, id: &str) -> Result<Option<Vec<u8>>, ProviderError> {
        match self {
            Self::Whole(mail) => mail.attachment(id).await,
            Self::Structure(client, mail) => content::part_content(client, &mail.id, id).await,
        }
    }
}
