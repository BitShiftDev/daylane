//! Text und Anhänge einer einzelnen Mail. Geholt wird nur, was gebraucht wird: Der
//! Text einer Mail mit großen Anhängen ist so schnell da wie jeder andere.

use super::ImapError;
use super::fetch;
use super::line::Talk;
use crate::mail_header as header;
use crate::mail_structure::Part;
use crate::model::{MessageBody, RemoteAttachment};
use crate::texts;

/// Eine Mail im geöffneten Ordner.
pub(super) struct Mail {
    uid: u32,
    root: Part,
    /// Die ganze Mail, wenn Daylane ihren Aufbau selbst lesen musste.
    whole: Option<Vec<u8>>,
}

impl Mail {
    /// `None`, wenn es die Mail nicht gibt.
    pub async fn find(talk: &mut Talk<'_>, uid: u32) -> Result<Option<Self>, ImapError> {
        let exists = match fetch::fetch(talk, &[uid], "(UID BODYSTRUCTURE)").await {
            Ok(mut batch) => {
                let mail = batch.mails.remove(&uid);
                let exists = mail.is_some() || batch.has_unreadable;
                if let Some(root) = mail.and_then(|mail| mail.structure) {
                    return Ok(Some(Self {
                        uid,
                        root,
                        whole: None,
                    }));
                }
                exists
            }
            // An mancher Mail scheitert der Server selbst.
            Err(e) if e.is_about_a_mail() => true,
            Err(e) => return Err(e),
        };
        if !exists {
            return Ok(None);
        }
        let mut batch = fetch::fetch(talk, &[uid], "(UID BODY.PEEK[])").await?;
        match batch.mails.remove(&uid) {
            Some(mut mail) => {
                let whole = mail.contents.remove("").ok_or_else(unreadable)?;
                Self::of_whole(uid, whole).map(Some)
            }
            // Fehlt sie nur in der Antwort, darf sie nicht als gelöscht gelten.
            None if batch.has_unreadable => Err(unreadable()),
            None => Ok(None),
        }
    }

    /// Eine Mail, die Daylane schon ganz geholt hat.
    pub fn of_whole(uid: u32, whole: Vec<u8>) -> Result<Self, ImapError> {
        let root = Part::of_mail(&whole).ok_or_else(unreadable)?;
        Ok(Self {
            uid,
            root,
            whole: Some(whole),
        })
    }

    /// Nur wer den Schlüssel hat, kann sie lesen (OpenPGP oder S/MIME).
    pub fn is_encrypted(&self) -> bool {
        self.root.is_encrypted()
    }

    pub async fn body(&self, talk: &mut Talk<'_>) -> Result<MessageBody, ImapError> {
        let layout = self.root.layout();
        let mut contents = Vec::with_capacity(layout.text.len());
        for part in &layout.text {
            contents.push(self.content(talk, part).await?);
        }
        let mut contents = contents.iter();
        Ok(layout.body(|_| contents.next().map(Vec::as_slice).unwrap_or_default()))
    }

    pub fn attachments(&self) -> Vec<RemoteAttachment> {
        let layout = self.root.layout();
        layout
            .attachments
            .iter()
            .map(|part| part.attachment())
            .collect()
    }

    /// Eigene Message-ID und die Verweise der Mail, siehe [`header::conversation`].
    pub async fn conversation(
        &self,
        talk: &mut Talk<'_>,
    ) -> Result<(Option<String>, Vec<String>), ImapError> {
        if let Some(whole) = &self.whole {
            return Ok(header::conversation(whole));
        }
        let items = format!(
            "(UID BODY.PEEK[HEADER.FIELDS ({})])",
            header::CONVERSATION_FIELDS
        );
        let mut batch = fetch::fetch(talk, &[self.uid], &items).await?;
        let header = batch.mails.remove(&self.uid).and_then(|mail| mail.header);
        Ok(header::conversation(&header.unwrap_or_default()))
    }

    /// Inhalt eines Anhangs; `None`, wenn die Mail ihn nicht hat.
    pub async fn attachment(
        &self,
        talk: &mut Talk<'_>,
        section: &str,
    ) -> Result<Option<Vec<u8>>, ImapError> {
        let Some(part) = self.root.find(section) else {
            return Ok(None);
        };
        let content = self.content(talk, part).await?;
        Ok(Some(part.decode(&content).into_owned()))
    }

    /// Der noch kodierte Inhalt eines Teils.
    async fn content(&self, talk: &mut Talk<'_>, part: &Part) -> Result<Vec<u8>, ImapError> {
        if let Some(whole) = &self.whole {
            return Ok(part.cut(whole).to_vec());
        }
        let section = &part.section;
        let items = format!("(UID BODY.PEEK[{section}])");
        let mut batch = fetch::fetch(talk, &[self.uid], &items).await?;
        let content = batch.mails.remove(&self.uid);
        content
            .and_then(|mut mail| mail.contents.remove(section))
            .ok_or_else(unreadable)
    }
}

fn unreadable() -> ImapError {
    ImapError::Unexpected(texts::imap::unreadable_mail().to_owned())
}
