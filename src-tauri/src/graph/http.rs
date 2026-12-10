//! Graph-Client über HTTPS für den echten Betrieb.
//!
//! - Alle Anfragen mit `Prefer: IdType="ImmutableId"`, damit Mail-IDs beim
//!   Verschieben gleich bleiben. Das setzt die Sync-Engine voraus.
//! - Fortsetzungs- und Delta-Links kommen vom Server. Das Token geht nur an
//!   Adressen unterhalb der eingestellten Graph-Basis.
//! - Lehnt der Server ein Token ab (401), wird es einmal erneuert und die Anfrage wiederholt.

use reqwest::Method;
use reqwest::header::CONTENT_LENGTH;
use serde::Deserialize;
use serde_json::json;
use url::Url;

use super::{Provider, ProviderError, classify_error, json};
use crate::auth::AccessTokens;
use crate::model::{
    Account, ComposeKind, DraftContent, MailFolder, Message, MessageBody, Page, RemoteDraft,
};

const PREFER_IMMUTABLE_ID: &str = r#"IdType="ImmutableId""#;
const PREFER_PAGE_SIZE: &str = "odata.maxpagesize=50";

const FOLDER_FIELDS: &str =
    "displayName,parentFolderId,childFolderCount,totalItemCount,unreadItemCount,isHidden";
const MESSAGE_FIELDS: &str = "conversationId,internetMessageId,subject,bodyPreview,from,\
    toRecipients,ccRecipients,receivedDateTime,sentDateTime,isRead,isDraft,hasAttachments,\
    importance,flag,categories";

pub struct GraphClient<T> {
    http: reqwest::Client,
    /// Basisadresse mit abschließendem `/`, z. B. `https://graph.microsoft.com/v1.0/`.
    base: Url,
    tokens: T,
}

impl<T: AccessTokens> GraphClient<T> {
    pub fn new(http: reqwest::Client, base: Url, tokens: T) -> Self {
        Self { http, base, tokens }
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
        if !is_below(&url, &self.base) {
            return Err(ProviderError::InvalidResponse(format!(
                "Link zeigt auf fremde Adresse: {}",
                url.origin().ascii_serialization()
            )));
        }
        let mut retried = false;
        loop {
            let token = self.tokens.access_token().await?;
            let mut request = self
                .http
                .request(method.clone(), url.clone())
                .bearer_auth(&token)
                .header("Prefer", PREFER_IMMUTABLE_ID);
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
            return read_body(response).await;
        }
    }
}

impl<T: AccessTokens> Provider for GraphClient<T> {
    async fn mail_folders_delta(
        &self,
        cursor: Option<&str>,
    ) -> Result<Page<MailFolder>, ProviderError> {
        let url = match cursor {
            Some(link) => parse_link(link)?,
            None => {
                let mut url = api_url(&self.base, &["me", "mailFolders", "delta"]);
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
                let mut url = api_url(
                    &self.base,
                    &["me", "mailFolders", folder_id, "messages", "delta"],
                );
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
        let mut url = api_url(&self.base, &["me", "mailFolders", name]);
        url.query_pairs_mut().append_pair("$select", "id");
        let body = match self.get(url).await {
            Ok(body) => body,
            Err(ProviderError::Http { status: 404, .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        serde_json::from_str::<Folder>(&body)
            .map(|f| Some(f.id))
            .map_err(|e| ProviderError::InvalidResponse(e.to_string()))
    }

    /// Der Text kommt im Originalformat (HTML oder reiner Text), damit nichts
    /// verloren geht; bereinigt wird erst bei der Anzeige.
    async fn message_body(&self, message_id: &str) -> Result<Option<MessageBody>, ProviderError> {
        let mut url = api_url(&self.base, &["me", "messages", message_id]);
        url.query_pairs_mut().append_pair("$select", "body");
        match self.get(url).await {
            Ok(body) => json::parse_message_body(&body).map(Some),
            Err(ProviderError::Http { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn create_draft(
        &self,
        kind: ComposeKind,
        source_id: Option<&str>,
        marker: &str,
    ) -> Result<String, ProviderError> {
        let (url, payload) = match (kind, source_id) {
            (ComposeKind::New, _) => (
                api_url(&self.base, &["me", "messages"]),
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
                (
                    api_url(&self.base, &["me", "messages", source, action]),
                    json!({}),
                )
            }
            (_, None) => {
                return Err(ProviderError::InvalidResponse(
                    "Antwort ohne Bezugsmail".into(),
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
        let mut url = api_url(&self.base, &["me", "messages"]);
        url.query_pairs_mut()
            .append_pair(
                "$filter",
                &format!(
                    "singleValueExtendedProperties/Any(ep: ep/id eq '{MARKER_PROPERTY}' and ep/value eq '{}')",
                    marker.replace('\'', "''")
                ),
            )
            .append_pair("$select", "id,isDraft");
        json::parse_remote_drafts(&self.get(url).await?)
    }

    async fn update_draft(
        &self,
        draft_id: &str,
        content: &DraftContent,
        marker: &str,
    ) -> Result<bool, ProviderError> {
        let url = api_url(&self.base, &["me", "messages", draft_id]);
        let payload = json::draft_payload(content, &marker_property(marker));
        match self.request(Method::PATCH, url, Some(&payload)).await {
            Ok(_) => Ok(true),
            Err(ProviderError::Http { status: 404, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn send_draft(&self, draft_id: &str) -> Result<bool, ProviderError> {
        let url = api_url(&self.base, &["me", "messages", draft_id, "send"]);
        match self.request(Method::POST, url, None).await {
            Ok(_) => Ok(true),
            Err(ProviderError::Http { status: 404, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn delete_message(&self, message_id: &str) -> Result<(), ProviderError> {
        let url = api_url(&self.base, &["me", "messages", message_id]);
        match self.request(Method::DELETE, url, None).await {
            Ok(_) | Err(ProviderError::Http { status: 404, .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Eigene MAPI-Eigenschaft, mit der die Outbox ihre Entwürfe kennzeichnet.
/// Die GUID ist fest und nur für Daylane erzeugt.
const MARKER_PROPERTY: &str = "String {5d2f8a61-3c47-4b9e-a0d8-7e1b6c94f2a3} Name DaylaneOutboxId";

fn marker_property(marker: &str) -> serde_json::Value {
    json!({ "id": MARKER_PROPERTY, "value": marker })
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
        .ok_or_else(|| ProviderError::InvalidResponse("Profil ohne Mailadresse".into()))?;
    Ok(Account {
        id: me.id,
        email,
        display_name: me.display_name.filter(|n| !n.is_empty()),
    })
}

async fn read_body(response: reqwest::Response) -> Result<String, ProviderError> {
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = response.text().await.map_err(network)?;
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err(classify_error(status, retry_after.as_deref(), &body))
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
    Url::parse(link).map_err(|e| ProviderError::InvalidResponse(format!("Link ungültig: {e}")))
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
