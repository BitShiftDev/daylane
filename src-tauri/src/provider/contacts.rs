//! Kontakte und Personen.

use std::future::Future;

use super::ProviderError;
use crate::model::{Contact, ContactFields, ContactFolder, Page, Recipient};

/// Zugang zu den Kontakten eines Kontos. `cursor` wie bei
/// [`MailProvider`](super::MailProvider).
pub trait ContactsProvider: Sync {
    /// Alle Kontaktordner des Kontos, vollständig. Der Standardordner trägt
    /// `is_default`; lässt er sich nicht ermitteln (keine Unterordner, keine
    /// Kontakte), fehlt er.
    fn contact_folders(
        &self,
    ) -> impl Future<Output = Result<Vec<ContactFolder>, ProviderError>> + Send;

    /// Delta-Abgleich der Kontakte im Ordner `folder_id`.
    fn contacts_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<Page<Contact>, ProviderError>> + Send;

    /// Legt einen Kontakt an, im Ordner `folder_id` oder ohne im
    /// Standardordner, und gibt ihn zurück. `marker` kennzeichnet ihn, damit
    /// `find_contact_by_marker` ihn nach verlorener Antwort wiederfindet.
    fn create_contact(
        &self,
        folder_id: Option<&str>,
        fields: &ContactFields,
        marker: &str,
    ) -> impl Future<Output = Result<Contact, ProviderError>> + Send;

    /// Der Kontakt mit der Markierung `marker` im Ordner `folder_id` (ohne:
    /// im Standardordner), falls ein früherer Versuch ihn schon angelegt hat.
    fn find_contact_by_marker(
        &self,
        folder_id: Option<&str>,
        marker: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Ändert die gesetzten Felder eines Kontakts und gibt ihn danach zurück.
    /// `None`, wenn es ihn nicht mehr gibt.
    fn update_contact(
        &self,
        contact_id: &str,
        fields: &ContactFields,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Löscht einen Kontakt (er landet in „Gelöschte Elemente“). Fehlt er
    /// schon, ist das kein Fehler.
    fn delete_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Ein Kontakt, wie er beim Anbieter steht; `None`, wenn es ihn nicht gibt.
    fn get_contact(
        &self,
        contact_id: &str,
    ) -> impl Future<Output = Result<Option<Contact>, ProviderError>> + Send;

    /// Personen, mit denen das Konto zu tun hat (Graph: `/me/people`), die
    /// zu `query` passen; je Mailadresse ein Empfänger, relevanteste zuerst.
    fn search_people(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Recipient>, ProviderError>> + Send;
}
