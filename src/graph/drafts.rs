//! Write only a draft created by this editor. No send, attachment, or deletion API.
use super::{GraphError, IMMUTABLE, client, endpoint, get, read_json, validate_id, verify_renewed};
use crate::mailbox::{Item, draft_recipients};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

const FIELDS: &str = "id,isDraft,changeKey";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Permission,
    Account,
    Invalid,
    Conflict,
    Unavailable,
    Unknown,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    id: String,
    is_draft: bool,
    change_key: String,
    #[serde(rename = "@odata.etag")]
    etag: Option<String>,
}

impl Version {
    fn valid(&self) -> bool {
        self.is_draft
            && validate_id(&self.id).is_ok()
            && !self.change_key.is_empty()
            && self.change_key.len() <= 2048
    }

    fn condition(&self, current: &Self) -> Result<header::HeaderValue, Failure> {
        if !current.valid() || self.id != current.id || self.change_key != current.change_key {
            return Err(Failure::Conflict);
        }
        let tag = current.etag.as_deref().ok_or(Failure::Unavailable)?;
        let opaque = tag.strip_prefix("W/").unwrap_or(tag);
        if opaque.len() < 3
            || opaque.len() > 4096
            || !opaque.starts_with('"')
            || !opaque.ends_with('"')
            || opaque[1..opaque.len() - 1].contains('"')
        {
            return Err(Failure::Unavailable);
        }
        header::HeaderValue::from_str(tag).map_err(|_| Failure::Unavailable)
    }
}

pub(crate) fn content(item: &Item) -> Result<Value, Failure> {
    let [to, cc, bcc] = draft_recipients(item).ok_or(Failure::Invalid)?;
    if item.mail.subject.chars().any(char::is_control)
        || item.mail.subject.encode_utf16().count() > 255
        || item.body.len().saturating_add(item.quote.len()) > 1024 * 1024
        || item.body.contains('\0')
        || item.mail.attachment
    {
        return Err(Failure::Invalid);
    }
    let recipients = |addresses: Vec<String>| {
        addresses
            .into_iter()
            .map(|address| json!({"emailAddress":{"address":address}}))
            .collect::<Vec<_>>()
    };
    // The editor's read-only quote was reconstructed from inspected visible text.
    let mut body = item.body.clone();
    if !item.quote.is_empty() {
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(&item.quote);
    }
    let body = body
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    Ok(json!({
        "subject":item.mail.subject,
        "body":{"contentType":"Text","content":body},
        "toRecipients":recipients(to),"ccRecipients":recipients(cc),"bccRecipients":recipients(bcc)
    }))
}

pub struct Writer {
    access: Option<Zeroizing<String>>,
    owner: String,
    address: String,
}

fn read_error(error: GraphError) -> Failure {
    match error {
        GraphError::WrongAccount => Failure::Account,
        GraphError::Unauthorized | GraphError::Access => Failure::Permission,
        _ => Failure::Unavailable,
    }
}

impl Writer {
    pub(crate) fn connect(owner: String, address: String, local: bool) -> Result<Self, Failure> {
        let access = if local {
            None
        } else {
            let grant = crate::auth::draft_sign_in().map_err(|_| Failure::Permission)?;
            verify_renewed(&grant.access, &address, &owner).map_err(read_error)?;
            Some(grant.access)
        };
        Ok(Self {
            access,
            owner,
            address,
        })
    }

    pub(crate) fn matches(&self, id: &str, address: &str) -> bool {
        self.owner == id && self.address.eq_ignore_ascii_case(address)
    }

    pub(crate) fn save(
        &self,
        previous: Option<Version>,
        payload: Value,
    ) -> Result<Version, Failure> {
        let Some(token) = self.access.as_deref() else {
            let number =
                previous.map_or(0, |v| v.change_key.parse::<u64>().unwrap_or_default()) + 1;
            return Ok(Version {
                id: "fixture".into(),
                is_draft: true,
                change_key: number.to_string(),
                etag: None,
            });
        };
        let http = client().map_err(read_error)?;
        let (request, expected) = if let Some(old) = &previous {
            let url = endpoint(&["messages", &old.id], FIELDS).map_err(read_error)?;
            let current: Version =
                get(&http, token, url.clone(), Some(IMMUTABLE), 64 * 1024).map_err(read_error)?;
            let condition = old.condition(&current)?;
            (
                http.patch(url).header(header::IF_MATCH, condition),
                StatusCode::OK,
            )
        } else {
            (
                http.post(endpoint(&["messages"], FIELDS).map_err(read_error)?),
                StatusCode::CREATED,
            )
        };
        // A lost response might mean the write succeeded. Never retry a write.
        let response = request
            .bearer_auth(token)
            .header("Prefer", IMMUTABLE)
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload.to_string())
            .send()
            .map_err(|_| Failure::Unknown)?;
        match response.status() {
            StatusCode::CONFLICT | StatusCode::PRECONDITION_FAILED => {
                return Err(Failure::Conflict);
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Failure::Permission),
            status if status != expected => return Err(Failure::Unknown),
            _ => {}
        }
        let saved: Version = read_json(response, 256 * 1024).map_err(|_| Failure::Unknown)?;
        if !saved.valid() || previous.is_some_and(|old| old.id != saved.id) {
            return Err(Failure::Unknown);
        }
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_replaced_and_sent_drafts_cannot_be_updated() {
        let old: Version = serde_json::from_value(
            json!({"id":"A","isDraft":true,"changeKey":"v1","@odata.etag":"W/\"v1\""}),
        )
        .unwrap();
        assert_eq!(old.condition(&old).unwrap(), "W/\"v1\"");
        for current in [
            Version {
                id: "B".into(),
                ..old.clone()
            },
            Version {
                change_key: "v2".into(),
                ..old.clone()
            },
            Version {
                is_draft: false,
                ..old.clone()
            },
            Version {
                etag: Some("*".into()),
                ..old.clone()
            },
            Version {
                etag: None,
                ..old.clone()
            },
        ] {
            assert!(old.condition(&current).is_err());
        }
    }

    #[test]
    fn draft_payload_only_contains_edited_fields_and_the_visible_quote() {
        use crate::{
            demo,
            language::Language,
            mailbox::{Action, Session},
        };
        let mut session = Session::default();
        session.replace_inbox(demo::accounts().remove(0), Language::En);
        let mut item = session.active().prepare(&Action::Write).unwrap();
        item.body = "line\rsecond".into();
        item.quote = "> visible".into();
        item.mail.preview = "PRIVATE".into();
        let data = content(&item).unwrap();
        assert_eq!(
            data["body"],
            json!({"contentType":"Text","content":"line\r\nsecond\r\n\r\n> visible"})
        );
        assert_eq!(data["toRecipients"], json!([]));
        assert_eq!(data.as_object().unwrap().len(), 5);
        assert!(!data.to_string().contains("PRIVATE"));
        item.bcc = "hidden@example.test".into();
        assert_eq!(
            content(&item).unwrap()["bccRecipients"][0]["emailAddress"]["address"],
            item.bcc
        );
        item.cc = "Hidden@example.test".into();
        assert!(content(&item).is_err());
    }
}
