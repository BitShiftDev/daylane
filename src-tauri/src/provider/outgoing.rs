//! Übergabe einer Mail aus der Outbox an den Anbieter.
//!
//! Die Outbox weiß, welche Mail wann an der Reihe ist und wann sie es erneut
//! versucht. Wie die Mail hinausgeht, weiß der Anbieter. Was er sich dabei für
//! den nächsten Versuch merken muss, speichert er am Eintrag der Outbox.

use std::collections::HashSet;

use super::ProviderError;
use crate::db::{Db, OutboxAttachment, OutboxEntry};
use crate::inline::referenced_ids;
use crate::model::{BodyType, MessageBody};

/// Eine vollständige Mail: Inhalt und Bezugsmail in `entry`, die Anhänge in der
/// Datenbank. Dateien können groß sein und werden erst beim Senden gelesen.
#[derive(Clone, Copy)]
pub struct OutgoingMail<'a> {
    pub db: &'a Db,
    pub account_id: &'a str,
    pub entry: &'a OutboxEntry,
}

impl OutgoingMail<'_> {
    /// Welche Anhänge mitgehen: alle außer entfernten und Bildern, die der
    /// eigene Text nicht (mehr) zeigt.
    pub fn goes_along(&self) -> impl Fn(&OutboxAttachment) -> bool + use<> {
        let shown: HashSet<String> = referenced_ids(&MessageBody {
            content_type: BodyType::Html,
            content: self.entry.content.body_html.clone(),
        });
        move |a| {
            !a.removed
                && a.content_id
                    .as_ref()
                    .is_none_or(|id| shown.contains(&id.to_ascii_lowercase()))
        }
    }
}

/// Warum eine Mail nicht hinausging oder ein Entwurf nicht gespeichert ist.
#[derive(Debug)]
pub enum DeliveryError {
    Provider(ProviderError),
    Db(sqlx::Error),
    /// Der Entwurf wurde beim Anbieter gelöscht; der nächste Lauf legt ihn neu an.
    DraftVanished,
    /// Der Entwurf wird gerade gesendet, verworfen oder geändert; dieser Stand ist überholt.
    Overtaken,
    /// Ob die Mail hinausging, lässt sich nicht klären; das entscheidet der Nutzer.
    Unclear,
}

impl From<ProviderError> for DeliveryError {
    fn from(e: ProviderError) -> Self {
        DeliveryError::Provider(e)
    }
}

impl From<sqlx::Error> for DeliveryError {
    fn from(e: sqlx::Error) -> Self {
        DeliveryError::Db(e)
    }
}
