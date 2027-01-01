//! Graph-Client über HTTPS für den echten Betrieb.
//!
//! - Alle Anfragen mit `Prefer: IdType="ImmutableId"`, damit Mail-IDs beim
//!   Verschieben gleich bleiben. Das setzt die Sync-Engine voraus.
//! - Fortsetzungs- und Delta-Links kommen vom Server. Das Token geht nur an
//!   Adressen unterhalb der eingestellten Graph-Basis.
//! - Lehnt der Server ein Token ab (401), wird es einmal erneuert und die Anfrage wiederholt.

use std::time::Duration;

use reqwest::Method;
use reqwest::header::CONTENT_LENGTH;
use serde::Deserialize;
use serde_json::json;
use url::Url;

use super::drafts::{self, DraftCalls};
use super::{classify_error, json};
use crate::auth::AccessTokens;
use crate::civil::is_time_zone_name;
use crate::model::{
    Account, AutoReply, Calendar, ComposeKind, Contact, ContactFields, ContactFolder, DraftContent,
    Event, EventBody, EventFields, EventResponse, FileInfo, MailFolder, Message, MessageBody,
    MessageFlags, Next, Page, Recipient, Recurrence, RemoteAttachment, RemoteDraft,
    RemoteDraftContent, Schedule, TimeWindow, UploadProgress, ZonedTime,
};
use crate::provider::{
    AutoReplyProvider, CalendarProvider, ContactsProvider, DeliveryError, Halt, MailProvider,
    OutgoingMail, Provider, ProviderError, SearchHits,
};
use crate::texts;

const PREFER_IMMUTABLE_ID: &str = r#"IdType="ImmutableId""#;
const PREFER_PAGE_SIZE: &str = "odata.maxpagesize=50";
/// Termine kommen in UTC; ganztägige als Mitternacht UTC.
const PREFER_UTC: &str = r#"outlook.timezone="UTC""#;

const FOLDER_FIELDS: &str =
    "displayName,parentFolderId,childFolderCount,totalItemCount,unreadItemCount,isHidden";
const MESSAGE_FIELDS: &str = "conversationId,internetMessageId,subject,bodyPreview,from,\
    toRecipients,ccRecipients,receivedDateTime,sentDateTime,isRead,isDraft,hasAttachments,\
    importance,flag,categories";
/// Wie `MESSAGE_FIELDS`, dazu der Ordner, weil Suchtreffer aus allen Ordnern kommen.
const SEARCH_FIELDS: &str = "parentFolderId,conversationId,internetMessageId,subject,bodyPreview,\
    from,toRecipients,ccRecipients,receivedDateTime,sentDateTime,isRead,isDraft,hasAttachments,\
    importance,flag,categories";
/// `contentId` gibt es nur an Dateien; Graph verlangt dafür den Typ davor.
const ATTACHMENT_FIELDS: &str = "id,name,contentType,size,isInline,\
    microsoft.graph.fileAttachment/contentId";
const CALENDAR_FIELDS: &str = "id,name,color,hexColor,isDefaultCalendar,canEdit,\
    allowedOnlineMeetingProviders,owner";
/// Felder für `calendarView` ohne Delta; die Delta-Abfrage kennt kein `$select`.
const EVENT_FIELDS: &str = "type,seriesMasterId,subject,bodyPreview,body,start,end,isAllDay,\
    location,organizer,attendees,responseStatus,responseRequested,isOrganizer,isCancelled,\
    showAs,sensitivity,isOnlineMeeting,onlineMeeting,categories,isReminderOn,\
    reminderMinutesBeforeStart,hasAttachments";
const CONTACT_FOLDER_FIELDS: &str = "id,displayName,parentFolderId";
/// Felder für `contacts/delta`; Graph nimmt `$select` nur in der ersten
/// Anfrage und trägt es in die Links ein.
const CONTACT_FIELDS: &str = "parentFolderId,displayName,givenName,middleName,surname,nickName,\
    title,generation,fileAs,emailAddresses,imAddresses,businessPhones,homePhones,mobilePhone,\
    companyName,department,jobTitle,officeLocation,profession,manager,assistantName,spouseName,\
    businessHomePage,businessAddress,homeAddress,otherAddress,birthday,personalNotes,categories,\
    changeKey,lastModifiedDateTime";
/// So viele Treffer holt eine Suche beim Anbieter.
const SEARCH_LIMIT: &str = "50";
/// So viele Personen liefert `/me/people` je Anfrage höchstens.
const PEOPLE_LIMIT: &str = "10";
/// So viele Adressen beantwortet `getSchedule` je Anfrage höchstens.
const SCHEDULE_LIMIT: usize = 20;
/// Frist für den Inhalt eines Anhangs, statt der kurzen für gewöhnliche
/// Aufrufe: 150 MB brauchen auf einer langsamen Leitung lange. Kommt gar
/// nichts mehr an, bricht der Client schon früher ab (`auth::http_client`).
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

pub struct GraphClient<T> {
    http: reqwest::Client,
    /// Basisadresse mit abschließendem `/`, z. B. `https://graph.microsoft.com/v1.0/`.
    base: Url,
    tokens: T,
    /// Adresse des geteilten Postfachs; `None` für das eigene (`/me`).
    mailbox: Option<String>,
}

impl<T: AccessTokens> GraphClient<T> {
    pub fn new(http: reqwest::Client, base: Url, tokens: T) -> Self {
        Self {
            http,
            base,
            tokens,
            mailbox: None,
        }
    }

    /// Zugang zum geteilten Postfach `address` statt zum eigenen. Dafür müssen
    /// die Tokens für `auth::Extra::SharedMailboxes` gelten.
    pub fn for_mailbox(self, address: &str) -> Self {
        Self {
            mailbox: Some(address.to_owned()),
            ..self
        }
    }

    /// Den Posteingang hat jedes Postfach; fehlt er, fehlt der Zugriff.
    fn access_url(&self) -> Url {
        let mut url = self.url(&["mailFolders", "inbox"]);
        url.query_pairs_mut().append_pair("$select", "id");
        url
    }

    /// Adresse im Postfach, um das es geht.
    fn url(&self, segments: &[&str]) -> Url {
        let mut url = match &self.mailbox {
            Some(address) => api_url(&self.base, &["users", address]),
            None => api_url(&self.base, &["me"]),
        };
        url.path_segments_mut()
            .expect("Graph-Basis ist eine http(s)-Adresse")
            .extend(segments);
        url
    }

    /// Kontakte eines Ordners; ohne Ordner die des Standardordners (`/me/contacts`).
    fn contacts_url(&self, folder_id: Option<&str>) -> Url {
        match folder_id {
            Some(folder) => self.url(&["contactFolders", folder, "contacts"]),
            None => self.url(&["contacts"]),
        }
    }

    async fn get(&self, url: Url) -> Result<String, ProviderError> {
        self.request(Method::GET, url, None).await
    }

    /// Schickt eine Anfrage mit optionalem JSON-Inhalt und liefert den Antworttext.
    async fn request(
        &self,
        method: Method,
        url: Url,
        json: Option<&serde_json::Value>,
    ) -> Result<String, ProviderError> {
        read_body(self.send(method, url, json).await?).await
    }

    /// Wie `request`, liefert aber die Bytes der Antwort, etwa einen Anhang.
    async fn request_bytes(&self, url: Url) -> Result<Vec<u8>, ProviderError> {
        let response = self
            .send_within(Some(DOWNLOAD_TIMEOUT), Method::GET, url, None, &[])
            .await?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            Ok(response.bytes().await.map_err(network)?.to_vec())
        } else {
            Err(error_from(response).await)
        }
    }

    /// Schickt eine Anfrage mit Token; bei 401 einmal mit erneuertem Token.
    async fn send(
        &self,
        method: Method,
        url: Url,
        json: Option<&serde_json::Value>,
    ) -> Result<reqwest::Response, ProviderError> {
        self.send_with(method, url, json, &[]).await
    }

    /// Termine in UTC abfragen.
    async fn get_events(&self, url: Url) -> Result<String, ProviderError> {
        read_body(
            self.send_with(Method::GET, url, None, &[PREFER_UTC])
                .await?,
        )
        .await
    }

    /// Wie `send`, mit weiteren `Prefer`-Angaben.
    async fn send_with(
        &self,
        method: Method,
        url: Url,
        json: Option<&serde_json::Value>,
        extra_prefer: &[&str],
    ) -> Result<reqwest::Response, ProviderError> {
        self.send_within(None, method, url, json, extra_prefer)
            .await
    }

    /// Wie `send_with`, auf Wunsch mit eigener Frist statt der des Clients.
    async fn send_within(
        &self,
        timeout: Option<Duration>,
        method: Method,
        url: Url,
        json: Option<&serde_json::Value>,
        extra_prefer: &[&str],
    ) -> Result<reqwest::Response, ProviderError> {
        if !is_below(&url, &self.base) {
            return Err(ProviderError::InvalidResponse(
                texts::provider::foreign_link(&url.origin().ascii_serialization()),
            ));
        }
        let mut retried = false;
        loop {
            let token = self.tokens.access_token().await?;
            let mut request = self
                .http
                .request(method.clone(), url.clone())
                .bearer_auth(&token)
                .header("Prefer", PREFER_IMMUTABLE_ID);
            if let Some(timeout) = timeout {
                request = request.timeout(timeout);
            }
            for prefer in extra_prefer {
                request = request.header("Prefer", *prefer);
            }
            if method == Method::GET {
                request = request.header("Prefer", PREFER_PAGE_SIZE);
            }
            request = match json {
                Some(json) => request.json(json),
                // Graph verlangt bei POST ohne Inhalt eine Längenangabe.
                None if method != Method::GET => request.header(CONTENT_LENGTH, "0"),
                None => request,
            };
            let response = request.send().await.map_err(network)?;
            let status = response.status().as_u16();
            if status == 401 && !retried {
                self.tokens.invalidate(&token).await;
                retried = true;
                continue;
            }
            if matches!(status, 403 | 404) && self.lost_access(&token, &url).await? {
                return Err(ProviderError::NoAccess);
            }
            return Ok(response);
        }
    }

    /// Ob ein 403 oder 404 auf `url` das ganze Postfach meint. Ohne Zugriff
    /// auf ein geteiltes Postfach meldet Graph beides auch für Mails und
    /// Ordner, die es noch gibt; sie dürfen dann nicht als gelöscht gelten.
    async fn lost_access(&self, token: &str, url: &Url) -> Result<bool, ProviderError> {
        if self.mailbox.is_none() {
            return Ok(false);
        }
        let inbox = self.access_url();
        if *url == inbox {
            return Ok(true);
        }
        let response = self
            .http
            .get(inbox)
            .bearer_auth(token)
            .header("Prefer", PREFER_IMMUTABLE_ID)
            .send()
            .await
            .map_err(network)?;
        match response.status().as_u16() {
            403 | 404 => Ok(true),
            200..300 => Ok(false),
            // Ungewiss, etwa gedrosselt: später noch einmal, statt falsch zu raten.
            _ => Err(error_from(response).await),
        }
    }
}

/// Ergebnis mit `None` statt Fehler, wenn der Anbieter 404 meldet.
fn unless_missing<V>(result: Result<V, ProviderError>) -> Result<Option<V>, ProviderError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(ProviderError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

impl<T: AccessTokens> Provider for GraphClient<T> {
    type Calendar = Self;
    type Contacts = Self;

    fn calendar(&self) -> Option<&Self> {
        Some(self)
    }

    fn contacts(&self) -> Option<&Self> {
        Some(self)
    }
}

impl<T: AccessTokens> MailProvider for GraphClient<T> {
    async fn check_access(&self) -> Result<(), ProviderError> {
        self.get(self.access_url()).await.map(|_| ())
    }

    async fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = self.url(&["mailFolders", "delta"]);
                url.query_pairs_mut().append_pair("$select", FOLDER_FIELDS);
                url
            }
        };
        json::parse_mail_folders_page(&self.get(url).await?)
    }

    async fn messages_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Message>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = self.url(&["mailFolders", folder_id, "messages", "delta"]);
                url.query_pairs_mut().append_pair("$select", MESSAGE_FIELDS);
                url
            }
        };
        json::parse_messages_page(&self.get(url).await?, folder_id)
    }

    async fn well_known_folder_id(&self, name: &str) -> Result<Option<String>, ProviderError> {
        #[derive(Deserialize)]
        struct Folder {
            id: String,
        }
        let mut url = self.url(&["mailFolders", name]);
        url.query_pairs_mut().append_pair("$select", "id");
        let body = match self.get(url).await {
            Ok(body) => body,
            Err(ProviderError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        serde_json::from_str::<Folder>(&body)
            .map(|f| Some(f.id))
            .map_err(|e| ProviderError::InvalidResponse(e.to_string()))
    }

    /// Der Text kommt im Originalformat (HTML oder reiner Text), damit nichts
    /// verloren geht; bereinigt wird erst bei der Anzeige.
    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        let mut url = self.url(&["messages", message_id]);
        url.query_pairs_mut().append_pair("$select", "body");
        match self.get(url).await {
            Ok(body) => json::parse_message_body(&body).map(Some),
            Err(ProviderError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn send_mail(&self, mail: &OutgoingMail<'_>) -> Result<(), DeliveryError> {
        drafts::send(self, mail).await
    }

    async fn save_draft(&self, mail: &OutgoingMail<'_>, _: &Halt) -> Result<(), DeliveryError> {
        drafts::save(self, mail).await
    }

    async fn delete_message(&self, message_id: &str) -> Result<(), ProviderError> {
        let url = self.url(&["messages", message_id]);
        match self.request(Method::DELETE, url, None).await {
            Ok(_) | Err(ProviderError::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn get_message(&self, message_id: &str) -> Result<Option<Message>, ProviderError> {
        let mut url = self.url(&["messages", message_id]);
        url.query_pairs_mut().append_pair("$select", SEARCH_FIELDS);
        unless_missing(self.get(url).await)?
            .map(|body| json::parse_message(&body))
            .transpose()
    }

    async fn update_message(
        &self,
        message_id: &str,
        flags: &MessageFlags,
    ) -> Result<Option<Message>, ProviderError> {
        let url = self.url(&["messages", message_id]);
        let payload = json::message_flags_payload(flags);
        unless_missing(self.request(Method::PATCH, url, Some(&payload)).await)?
            .map(|body| json::parse_message(&body))
            .transpose()
    }

    /// Zielordner dürfen auch Standardnamen wie `deleteditems` sein.
    async fn move_message(
        &self,
        message_id: &str,
        destination_id: &str,
    ) -> Result<Option<Message>, ProviderError> {
        let url = self.url(&["messages", message_id, "move"]);
        let payload = json!({ "destinationId": destination_id });
        unless_missing(self.request(Method::POST, url, Some(&payload)).await)?
            .map(|body| json::parse_message(&body))
            .transpose()
    }

    async fn create_mail_folder(
        &self,
        parent_id: Option<&str>,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let url = match parent_id {
            Some(id) => self.url(&["mailFolders", id, "childFolders"]),
            None => self.url(&["mailFolders"]),
        };
        let payload = json!({ "displayName": name });
        unless_missing(self.request(Method::POST, url, Some(&payload)).await)?
            .map(|body| json::parse_mail_folder(&body))
            .transpose()
    }

    async fn rename_mail_folder(
        &self,
        folder_id: &str,
        name: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let url = self.url(&["mailFolders", folder_id]);
        let payload = json!({ "displayName": name });
        unless_missing(self.request(Method::PATCH, url, Some(&payload)).await)?
            .map(|body| json::parse_mail_folder(&body))
            .transpose()
    }

    async fn move_mail_folder(
        &self,
        folder_id: &str,
        destination_id: &str,
    ) -> Result<Option<MailFolder>, ProviderError> {
        let url = self.url(&["mailFolders", folder_id, "move"]);
        let payload = json!({ "destinationId": destination_id });
        unless_missing(self.request(Method::POST, url, Some(&payload)).await)?
            .map(|body| json::parse_mail_folder(&body))
            .transpose()
    }

    async fn delete_mail_folder(&self, folder_id: &str) -> Result<(), ProviderError> {
        let url = self.url(&["mailFolders", folder_id]);
        unless_missing(self.request(Method::DELETE, url, None).await).map(|_| ())
    }

    async fn draft_content(
        &self,
        message_id: &str,
    ) -> Result<Option<RemoteDraftContent>, ProviderError> {
        let mut url = self.url(&["messages", message_id]);
        url.query_pairs_mut().append_pair(
            "$select",
            "subject,toRecipients,ccRecipients,bccRecipients,body,isDraft",
        );
        unless_missing(self.get(url).await)?
            .map(|body: String| json::parse_draft_content(&body))
            .transpose()
    }

    async fn list_attachments(
        &self,
        message_id: &str,
    ) -> Result<Option<Vec<RemoteAttachment>>, ProviderError> {
        let mut url = self.url(&["messages", message_id, "attachments"]);
        url.query_pairs_mut()
            .append_pair("$select", ATTACHMENT_FIELDS);
        let mut attachments = Vec::new();
        loop {
            let Some(body) = unless_missing(self.get(url).await)? else {
                return Ok(None);
            };
            let (page, next) = json::parse_attachments(&body)?;
            attachments.extend(page);
            match next {
                Some(next) => url = parse_link(&next)?,
                None => return Ok(Some(attachments)),
            }
        }
    }

    async fn attachment_content(
        &self,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Option<Vec<u8>>, ProviderError> {
        let url = self.url(&[
            "messages",
            message_id,
            "attachments",
            attachment_id,
            "$value",
        ]);
        unless_missing(self.request_bytes(url).await)
    }

    async fn search_messages(&self, query: &str) -> Result<SearchHits, ProviderError> {
        let mut url = self.url(&["messages"]);
        url.query_pairs_mut()
            .append_pair("$search", &search_term(query))
            .append_pair("$select", SEARCH_FIELDS)
            .append_pair("$top", SEARCH_LIMIT);
        Ok(json::parse_search_results(&self.get(url).await?)?.into())
    }
}

impl<T: AccessTokens> DraftCalls for GraphClient<T> {
    async fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> Result<String, ProviderError> {
        let (url, payload) = match (kind, source_id) {
            (ComposeKind::New, _) => (
                self.url(&["messages"]),
                json!({ "singleValueExtendedProperties": [marker_property(marker)] }),
            ),
            (kind, Some(source)) => {
                let action = match kind {
                    ComposeKind::Reply => "createReply",
                    ComposeKind::ReplyAll => "createReplyAll",
                    _ => "createForward",
                };
                // Die Markierung folgt mit `update_draft`; hier bleibt der
                // Entwurf so, wie ihn der Anbieter samt Zitat anlegt.
                (self.url(&["messages", source, action]), json!({}))
            }
            (_, None) => {
                return Err(ProviderError::InvalidResponse(
                    texts::provider::reply_without_source().into(),
                ));
            }
        };
        #[derive(Deserialize)]
        struct Created {
            id: String,
        }
        let body = self.request(Method::POST, url, Some(&payload)).await?;
        serde_json::from_str::<Created>(&body)
            .map(|c| c.id)
            .map_err(|e| ProviderError::InvalidResponse(e.to_string()))
    }

    async fn find_by_marker(&self, marker: &str) -> Result<Vec<RemoteDraft>, ProviderError> {
        let mut url = self.url(&["messages"]);
        url.query_pairs_mut()
            .append_pair("$filter", &marker_filter(marker))
            .append_pair("$select", "id,isDraft");
        json::parse_remote_drafts(&self.get(url).await?)
    }

    async fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> Result<bool, ProviderError> {
        let url = self.url(&["messages", draft_id]);
        let mut payload = json::draft_payload(content, &marker_property(marker));
        if let Some(address) = &self.mailbox {
            payload["from"] = json!({ "emailAddress": { "address": address } });
        }
        match self.request(Method::PATCH, url, Some(&payload)).await {
            Ok(_) => Ok(true),
            Err(ProviderError::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn send_draft(&self, draft_id: &str) -> Result<bool, ProviderError> {
        let url = self.url(&["messages", draft_id, "send"]);
        match self.request(Method::POST, url, None).await {
            Ok(_) => Ok(true),
            Err(ProviderError::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn add_attachment(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        content: &[u8],
    ) -> Result<Option<String>, ProviderError> {
        let url = self.url(&["messages", draft_id, "attachments"]);
        let payload = json::small_attachment_payload(file, content);
        let Some(body): Option<String> =
            unless_missing(self.request(Method::POST, url, Some(&payload)).await)?
        else {
            return Ok(None);
        };
        #[derive(Deserialize)]
        struct Created {
            id: String,
        }
        serde_json::from_str::<Created>(&body)
            .map(|c| Some(c.id))
            .map_err(|e| ProviderError::InvalidResponse(e.to_string()))
    }

    async fn create_upload_session(
        &self,
        draft_id: &str,
        file: FileInfo<'_>,
        size: u64,
    ) -> Result<Option<String>, ProviderError> {
        let url = self.url(&["messages", draft_id, "attachments", "createUploadSession"]);
        let payload = json::upload_session_payload(file, size);
        unless_missing(self.request(Method::POST, url, Some(&payload)).await)?
            .map(|body: String| json::parse_upload_url(&body))
            .transpose()
    }

    /// Die Adresse kommt vom Anbieter und liegt außerhalb der Graph-Basis.
    /// Sie enthält ihre eigene Berechtigung; das Token geht deshalb nicht mit.
    async fn upload_chunk(
        &self,
        upload_url: &str,
        offset: u64,
        total: u64,
        chunk: &[u8],
    ) -> Result<UploadProgress, ProviderError> {
        let url = parse_link(upload_url)?;
        if url.scheme() != self.base.scheme() {
            return Err(ProviderError::InvalidResponse(
                texts::provider::upload_not_encrypted().into(),
            ));
        }
        let end = offset + chunk.len() as u64;
        if chunk.is_empty() || end > total {
            return Err(ProviderError::InvalidResponse(
                texts::provider::upload_out_of_range().into(),
            ));
        }
        let response = self
            .http
            .put(url)
            .header(CONTENT_LENGTH, chunk.len())
            .header(
                reqwest::header::CONTENT_RANGE,
                format!("bytes {offset}-{}/{total}", end - 1),
            )
            .body(chunk.to_vec())
            .send()
            .await
            .map_err(network)?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if !(200..300).contains(&status) {
            // Eine abgelaufene Sitzung (404) beginnt der nächste Versuch neu.
            return Err(error_from(response).await);
        }
        let body = response.text().await.map_err(network)?;
        json::upload_progress(status, location.as_deref(), &body)
    }

    async fn delete_attachment(
        &self,
        draft_id: &str,
        attachment_id: &str,
    ) -> Result<(), ProviderError> {
        let url = self.url(&["messages", draft_id, "attachments", attachment_id]);
        match self.request(Method::DELETE, url, None).await {
            Ok(_) | Err(ProviderError::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

impl<T: AccessTokens> CalendarProvider for GraphClient<T> {
    async fn calendars(&self) -> Result<Vec<Calendar>, ProviderError> {
        let mut url = self.url(&["calendars"]);
        url.query_pairs_mut()
            .append_pair("$select", CALENDAR_FIELDS);
        let mut calendars = Vec::new();
        loop {
            let page = json::parse_calendars_page(&self.get(url).await?)?;
            calendars.extend(page.changes.into_iter().filter_map(|c| match c {
                crate::model::Change::Upsert(c) | crate::model::Change::Older(c) => Some(c),
                crate::model::Change::Removed { .. } => None,
            }));
            match page.next {
                Next::More(next) => url = parse_link(&next)?,
                Next::Done(_) | Next::Later(_) => break,
            }
        }
        // Manche Konten kennzeichnen den Standardkalender nicht; dann fragen.
        if !calendars.iter().any(|c| c.is_default) {
            let mut url = self.url(&["calendar"]);
            url.query_pairs_mut().append_pair("$select", "id");
            let id = json::parse_calendar_id(&self.get(url).await?)?;
            for calendar in &mut calendars {
                calendar.is_default = calendar.id == id;
            }
        }
        Ok(calendars)
    }

    async fn events_delta(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> Result<Page<Event>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = self.url(&["calendarView", "delta"]);
                url.query_pairs_mut()
                    .append_pair("startDateTime", &window.start)
                    .append_pair("endDateTime", &window.end);
                url
            }
        };
        json::parse_events_delta_page(&self.get_events(url).await?, calendar_id)
    }

    async fn calendar_view(
        &self,
        calendar_id: &str,
        window: &TimeWindow,
        cursor: Option<&str>,
    ) -> Result<Page<Event>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = self.url(&["calendars", calendar_id, "calendarView"]);
                url.query_pairs_mut()
                    .append_pair("startDateTime", &window.start)
                    .append_pair("endDateTime", &window.end)
                    .append_pair("$select", EVENT_FIELDS);
                url
            }
        };
        json::parse_events_list_page(&self.get_events(url).await?, calendar_id)
    }

    async fn create_event(
        &self,
        calendar_id: &str,
        fields: &EventFields,
        recurrence: Option<&Recurrence>,
        transaction_id: &str,
    ) -> Result<Event, ProviderError> {
        let url = self.url(&["calendars", calendar_id, "events"]);
        let payload = json::event_payload(fields, recurrence, Some(transaction_id));
        let response = self
            .send_with(Method::POST, url, Some(&payload), &[PREFER_UTC])
            .await?;
        json::parse_event(&read_body(response).await?, calendar_id)
    }

    async fn update_event(
        &self,
        event_id: &str,
        calendar_id: &str,
        fields: &EventFields,
    ) -> Result<Option<Event>, ProviderError> {
        let url = self.url(&["events", event_id]);
        let payload = json::event_payload(fields, None, None);
        let response = self
            .send_with(Method::PATCH, url, Some(&payload), &[PREFER_UTC])
            .await?;
        unless_missing(read_body(response).await)?
            .map(|body| json::parse_event(&body, calendar_id))
            .transpose()
    }

    async fn delete_event(&self, event_id: &str) -> Result<(), ProviderError> {
        let url = self.url(&["events", event_id]);
        match self.request(Method::DELETE, url, None).await {
            Ok(_) | Err(ProviderError::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn respond_to_event(
        &self,
        event_id: &str,
        response: EventResponse,
        comment: Option<&str>,
        send_response: bool,
    ) -> Result<bool, ProviderError> {
        let url = self.url(&["events", event_id, response.action()]);
        let payload = json!({
            "comment": comment.unwrap_or_default(),
            "sendResponse": send_response,
        });
        match self.request(Method::POST, url, Some(&payload)).await {
            Ok(_) => Ok(true),
            Err(ProviderError::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn event_times(
        &self,
        event_id: &str,
        time_zone: &str,
    ) -> Result<Option<(ZonedTime, ZonedTime)>, ProviderError> {
        if !is_time_zone_name(time_zone) {
            return Err(ProviderError::InvalidResponse(
                texts::provider::invalid_time_zone(time_zone),
            ));
        }
        let mut url = self.url(&["events", event_id]);
        url.query_pairs_mut().append_pair("$select", "start,end");
        let prefer = format!(r#"outlook.timezone="{time_zone}""#);
        let response = self
            .send_with(Method::GET, url, None, &[prefer.as_str()])
            .await?;
        unless_missing(read_body(response).await)?
            .map(|body| json::parse_event_times(&body))
            .transpose()
    }

    async fn event_body(&self, event_id: &str) -> Result<Option<EventBody>, ProviderError> {
        let mut url = self.url(&["events", event_id]);
        url.query_pairs_mut()
            .append_pair("$select", "isOnlineMeeting,body");
        let response = self.send_with(Method::GET, url, None, &[]).await?;
        unless_missing(read_body(response).await)?
            .map(|body| json::parse_event_body(&body))
            .transpose()
    }

    async fn schedules(
        &self,
        addresses: &[String],
        window: &TimeWindow,
    ) -> Result<Vec<Schedule>, ProviderError> {
        let mut schedules = Vec::new();
        for some in addresses.chunks(SCHEDULE_LIMIT) {
            let url = self.url(&["calendar", "getSchedule"]);
            let payload = json::schedule_payload(some, window);
            let response = self
                .send_with(Method::POST, url, Some(&payload), &[PREFER_UTC])
                .await?;
            // Lehnt Graph die ganze Abfrage ab, liegt das am Konto: Private
            // Microsoft-Konten kennen sie nicht.
            if matches!(response.status().as_u16(), 400 | 403 | 404 | 405) {
                return Err(ProviderError::Unsupported);
            }
            schedules.extend(json::parse_schedules(&read_body(response).await?, window)?);
        }
        Ok(schedules)
    }
}

impl<T: AccessTokens> ContactsProvider for GraphClient<T> {
    /// Graph nennt unter `/me/contactFolders` nur die Ordner im
    /// Standardordner, ohne ihn selbst. Seine ID ergibt sich aus einem
    /// Kontakt darin (`/me/contacts` liest den Standardordner), sonst aus dem
    /// übergeordneten Ordner der genannten.
    async fn contact_folders(&self) -> Result<Vec<ContactFolder>, ProviderError> {
        let mut url = self.url(&["contactFolders"]);
        url.query_pairs_mut()
            .append_pair("$select", CONTACT_FOLDER_FIELDS);
        let mut folders = Vec::new();
        loop {
            let page = json::parse_contact_folders_page(&self.get(url).await?)?;
            folders.extend(page.changes.into_iter().filter_map(|c| match c {
                crate::model::Change::Upsert(f) | crate::model::Change::Older(f) => Some(f),
                crate::model::Change::Removed { .. } => None,
            }));
            match page.next {
                Next::More(next) => url = parse_link(&next)?,
                Next::Done(_) | Next::Later(_) => break,
            }
        }

        let mut url = self.url(&["contacts"]);
        url.query_pairs_mut()
            .append_pair("$top", "1")
            .append_pair("$select", "parentFolderId");
        let from_contact = json::parse_contact_parents(&self.get(url).await?)?
            .into_iter()
            .next();
        let default_id = from_contact.or_else(|| {
            folders
                .iter()
                .filter_map(|f| f.parent_id.clone())
                .find(|parent| !folders.iter().any(|f| &f.id == parent))
        });
        if let Some(id) = default_id {
            match folders.iter_mut().find(|f| f.id == id) {
                Some(folder) => folder.is_default = true,
                None => folders.insert(
                    0,
                    ContactFolder {
                        id,
                        is_default: true,
                        ..ContactFolder::default()
                    },
                ),
            }
        }
        Ok(folders)
    }

    async fn contacts_delta(
        &self,
        folder_id: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Contact>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = self.url(&["contactFolders", folder_id, "contacts", "delta"]);
                url.query_pairs_mut().append_pair("$select", CONTACT_FIELDS);
                url
            }
        };
        json::parse_contacts_page(&self.get(url).await?, folder_id)
    }

    async fn create_contact(
        &self,
        folder_id: Option<&str>,
        fields: &ContactFields,
        marker: &str,
    ) -> Result<Contact, ProviderError> {
        let url = self.contacts_url(folder_id);
        let mut payload = json::contact_payload(fields);
        payload["singleValueExtendedProperties"] = json!([marker_property(marker)]);
        let body = self.request(Method::POST, url, Some(&payload)).await?;
        json::parse_contact(&body, folder_id.unwrap_or_default())
    }

    async fn find_contact_by_marker(
        &self,
        folder_id: Option<&str>,
        marker: &str,
    ) -> Result<Option<Contact>, ProviderError> {
        let mut url = self.contacts_url(folder_id);
        url.query_pairs_mut()
            .append_pair("$filter", &marker_filter(marker))
            .append_pair("$select", CONTACT_FIELDS);
        Ok(
            json::parse_contact_list(&self.get(url).await?, folder_id.unwrap_or_default())?
                .into_iter()
                .next(),
        )
    }

    async fn update_contact(
        &self,
        contact_id: &str,
        fields: &ContactFields,
    ) -> Result<Option<Contact>, ProviderError> {
        let url = self.url(&["contacts", contact_id]);
        let payload = json::contact_payload(fields);
        unless_missing(self.request(Method::PATCH, url, Some(&payload)).await)?
            .map(|body| json::parse_contact(&body, ""))
            .transpose()
    }

    async fn delete_contact(&self, contact_id: &str) -> Result<(), ProviderError> {
        let url = self.url(&["contacts", contact_id]);
        match self.request(Method::DELETE, url, None).await {
            Ok(_) | Err(ProviderError::NotFound(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    async fn get_contact(&self, contact_id: &str) -> Result<Option<Contact>, ProviderError> {
        let mut url = self.url(&["contacts", contact_id]);
        url.query_pairs_mut().append_pair("$select", CONTACT_FIELDS);
        unless_missing(self.get(url).await)?
            .map(|body| json::parse_contact(&body, ""))
            .transpose()
    }

    async fn search_people(&self, query: &str) -> Result<Vec<Recipient>, ProviderError> {
        let mut url = self.url(&["people"]);
        url.query_pairs_mut()
            .append_pair("$search", &search_term(query))
            .append_pair("$select", "displayName,scoredEmailAddresses")
            .append_pair("$top", PEOPLE_LIMIT);
        json::parse_people(&self.get(url).await?)
    }
}

/// Dafür müssen die Tokens auch für `MailboxSettings.ReadWrite` gelten
/// (`auth::Extra::MailboxSettings`).
impl<T: AccessTokens> AutoReplyProvider for GraphClient<T> {
    async fn auto_reply(&self) -> Result<AutoReply, ProviderError> {
        let url = self.url(&["mailboxSettings", "automaticRepliesSetting"]);
        json::parse_auto_reply(&self.get(url).await?)
    }

    async fn set_auto_reply(&self, reply: &AutoReply) -> Result<AutoReply, ProviderError> {
        let url = self.url(&["mailboxSettings"]);
        let payload = json::auto_reply_payload(reply);
        json::parse_mailbox_auto_reply(&self.request(Method::PATCH, url, Some(&payload)).await?)
    }
}

/// Suchbegriff für `$search`: in Anführungszeichen, ohne eigene
/// Anführungszeichen und Backslashes, die die Abfrage beenden würden.
fn search_term(query: &str) -> String {
    let cleaned: String = query
        .chars()
        .map(|c| if c == '"' || c == '\\' { ' ' } else { c })
        .collect();
    format!(
        "\"{}\"",
        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

/// Eigene MAPI-Eigenschaft, mit der die Outbox ihre Entwürfe kennzeichnet.
/// Die GUID ist fest und nur für Daylane erzeugt.
const MARKER_PROPERTY: &str = "String {5d2f8a61-3c47-4b9e-a0d8-7e1b6c94f2a3} Name DaylaneOutboxId";

fn marker_property(marker: &str) -> serde_json::Value {
    json!({ "id": MARKER_PROPERTY, "value": marker })
}

/// `$filter`, das Einträge mit der Markierung `marker` findet.
fn marker_filter(marker: &str) -> String {
    format!(
        "singleValueExtendedProperties/Any(ep: ep/id eq '{MARKER_PROPERTY}' and ep/value eq '{}')",
        marker.replace('\'', "''")
    )
}

/// Profil des angemeldeten Kontos. Bei privaten Konten fehlt `mail` oft,
/// dann ist der Anmeldename die Adresse.
pub async fn me(
    http: &reqwest::Client,
    base: &Url,
    access_token: &str,
) -> Result<Account, ProviderError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Me {
        id: String,
        display_name: Option<String>,
        mail: Option<String>,
        user_principal_name: Option<String>,
    }
    let mut url = api_url(base, &["me"]);
    url.query_pairs_mut()
        .append_pair("$select", "id,displayName,mail,userPrincipalName");
    let response = http
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(network)?;
    let me: Me = serde_json::from_str(&read_body(response).await?)
        .map_err(|e| ProviderError::InvalidResponse(e.to_string()))?;
    let email = me
        .mail
        .filter(|m| !m.is_empty())
        .or(me.user_principal_name)
        .ok_or_else(|| {
            ProviderError::InvalidResponse(texts::provider::profile_without_address().into())
        })?;
    Ok(Account {
        id: me.id,
        email,
        display_name: me.display_name.filter(|n| !n.is_empty()),
    })
}

async fn read_body(response: reqwest::Response) -> Result<String, ProviderError> {
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        response.text().await.map_err(network)
    } else {
        Err(error_from(response).await)
    }
}

/// Fehler aus einer Antwort, die nicht 2xx ist.
async fn error_from(response: reqwest::Response) -> ProviderError {
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    match response.text().await {
        Ok(body) => classify_error(status, retry_after.as_deref(), &body),
        Err(e) => network(e),
    }
}

/// Hängt Pfadsegmente an; Sonderzeichen in IDs werden dabei kodiert.
fn api_url(base: &Url, segments: &[&str]) -> Url {
    let mut url = base.clone();
    url.path_segments_mut()
        .expect("Graph-Basis ist eine http(s)-Adresse")
        .pop_if_empty()
        .extend(segments);
    url
}

fn parse_link(link: &str) -> Result<Url, ProviderError> {
    Url::parse(link)
        .map_err(|e| ProviderError::InvalidResponse(texts::provider::invalid_link(&e.to_string())))
}

fn is_below(url: &Url, base: &Url) -> bool {
    url.origin() == base.origin() && url.path().starts_with(base.path())
}

fn network(e: reqwest::Error) -> ProviderError {
    // Ohne Adresse: Delta-Links enthalten Abgleich-Tokens.
    ProviderError::Network(e.without_url().to_string())
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod e2e;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_ids_as_single_segment() {
        let base = Url::parse("https://graph.microsoft.com/v1.0/").unwrap();
        let url = api_url(&base, &["me", "mailFolders", "AQMk/ab+c=", "messages"]);
        assert_eq!(
            url.as_str(),
            "https://graph.microsoft.com/v1.0/me/mailFolders/AQMk%2Fab+c=/messages"
        );
    }

    #[test]
    fn search_term_cannot_break_out_of_quotes() {
        assert_eq!(search_term("  anna   plan "), "\"anna plan\"");
        assert_eq!(search_term(r#"a" OR "b\"#), "\"a OR b\"");
    }

    #[test]
    fn token_only_goes_below_base() {
        let base = Url::parse("https://graph.microsoft.com/v1.0/").unwrap();
        let ok = Url::parse("https://graph.microsoft.com/v1.0/me/messages/delta?$skiptoken=x");
        assert!(is_below(&ok.unwrap(), &base));
        for bad in [
            "https://evil.example/v1.0/me",
            "http://graph.microsoft.com/v1.0/me",
            "https://graph.microsoft.com.evil.example/v1.0/me",
            "https://graph.microsoft.com/beta/me",
        ] {
            assert!(!is_below(&Url::parse(bad).unwrap(), &base), "{bad}");
        }
    }
}
