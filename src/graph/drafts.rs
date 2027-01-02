//! Create or resume a version-checked text draft. No send or deletion API.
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
    let body = visible_body(item).replace('\n', "\r\n");
    Ok(json!({
        "subject":item.mail.subject,
        "body":{"contentType":"Text","content":body},
        "toRecipients":recipients(to),"ccRecipients":recipients(cc),"bccRecipients":recipients(bcc)
    }))
}

pub(crate) fn visible_body(item: &Item) -> String {
    // The editor's read-only quote was reconstructed from inspected visible text.
    let mut body = item.body.clone();
    if !item.quote.is_empty() {
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(&item.quote);
    }
    body.replace("\r\n", "\n").replace('\r', "\n")
}

// A text preference alone would silently flatten HTML. Require the store's
// native format too (MS-OXCMSG PidTagNativeBody) and inspect inline attachments.
const NATIVE: &str = "Integer 0x1016";

pub struct Resume {
    version: Version,
    subject: String,
    body: String,
    recipients: [String; 3],
}

impl Resume {
    pub(crate) fn apply(&self, item: &mut Item) -> Option<Version> {
        item.mail.subject.clone_from(&self.subject);
        item.body.clone_from(&self.body);
        [item.to, item.cc, item.bcc] = self.recipients.clone();
        content(item).ok()?;
        Some(self.version.clone())
    }
}

fn decode(data: &Value, id: &str, owner: &str) -> Option<Resume> {
    let version:Version=serde_json::from_value(json!({
        "id":data["id"],"isDraft":data["isDraft"],"changeKey":data["changeKey"],"@odata.etag":data["@odata.etag"]
    })).ok()?;
    version.condition(&version).ok()?;
    let native = data["singleValueExtendedProperties"].as_array()?;
    if version.id != id
        || native.len() != 1
        || !native[0]["id"].as_str()?.eq_ignore_ascii_case(NATIVE)
        || native[0]["value"] != "1"
        || !data["body"]["contentType"]
            .as_str()?
            .eq_ignore_ascii_case("text")
        || data["hasAttachments"] != false
        || data["isReadReceiptRequested"] != false
        || data["isDeliveryReceiptRequested"] != false
        || !data["replyTo"].as_array()?.is_empty()
    {
        return None;
    }
    for key in ["from", "sender"] {
        if !data[key].is_null()
            && !data[key]["emailAddress"]["address"]
                .as_str()?
                .eq_ignore_ascii_case(owner)
        {
            return None;
        }
    }
    let subject = data["subject"].as_str()?;
    let body = data["body"]["content"].as_str()?;
    if crate::inspection::mark(subject) != subject
        || crate::inspection::mark(body) != body
        || body
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return None;
    }
    let group = |name: &str| -> Option<String> {
        let mut result = Vec::new();
        for r in data[name].as_array()? {
            let address = r["emailAddress"]["address"].as_str()?;
            if address.is_empty()
                || address.trim() != address
                || address.contains([',', ';'])
                || crate::inspection::mark_identifier(address) != address
            {
                return None;
            }
            result.push(address);
        }
        Some(result.join("; "))
    };
    Some(Resume {
        version,
        subject: subject.into(),
        body: body.replace("\r\n", "\n").replace('\r', "\n"),
        recipients: [
            group("toRecipients")?,
            group("ccRecipients")?,
            group("bccRecipients")?,
        ],
    })
}

pub(crate) fn resume(token: &str, id: &str, owner: &str) -> Result<Resume, GraphError> {
    validate_id(id)?;
    let http = client()?;
    let mut url = endpoint(
        &["mailFolders", "drafts", "messages", id],
        "id,isDraft,changeKey,subject,body,from,sender,toRecipients,ccRecipients,bccRecipients,replyTo,hasAttachments,isReadReceiptRequested,isDeliveryReceiptRequested",
    )?;
    url.query_pairs_mut().append_pair(
        "$expand",
        &format!("singleValueExtendedProperties($filter=id eq '{NATIVE}')"),
    );
    let data: Value = get(&http, token, url, Some(super::TEXT_BODY), 5 * super::MIB)?;
    let draft = decode(&data, id, owner).ok_or(GraphError::InvalidData)?;
    let attachments: Value = get(
        &http,
        token,
        endpoint(&["messages", id, "attachments"], "id")?,
        Some(IMMUTABLE),
        65536,
    )?;
    if attachments["value"] != json!([]) || attachments.get("@odata.nextLink").is_some() {
        return Err(GraphError::InvalidData);
    }
    Ok(draft)
}

fn sample_data(id: &str) -> Value {
    json!({"id":id,"changeKey":"1","isDraft":true,"@odata.etag":"W/\"1\"",
        "singleValueExtendedProperties":[{"id":NATIVE,"value":"1"}],
        "subject":"SAMPLE","body":{"contentType":"text","content":"RESUME-TEXT"},
        "hasAttachments":false,"isReadReceiptRequested":false,"isDeliveryReceiptRequested":false,
        "toRecipients":[],"ccRecipients":[],"bccRecipients":[{"emailAddress":{"address":"test@example.test"}}],"replyTo":[]})
}

pub(crate) fn sample(id: &str) -> Option<Resume> {
    decode(&sample_data(id), id, "fixture@example.test")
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
            let grant = crate::auth::mail_write_sign_in().map_err(|_| Failure::Permission)?;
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

    // Fetch only the exact, still-editable draft. Never turn a later
    // changeKey into the next write target without a new editor.
    pub(crate) fn conflict_copy(&self, before: &Version) -> Option<Resume> {
        let copy = if let Some(token) = self.access.as_deref() {
            resume(token, &before.id, &self.address).ok()?
        } else {
            let mut value = sample_data(&before.id);
            value["changeKey"] = json!("3");
            value["@odata.etag"] = json!("W/\"3\"");
            value["subject"] = json!("REMOTE-SUBJECT");
            value["body"]["content"] = json!("REMOTE-TEXT");
            value["ccRecipients"] = json!([{"emailAddress":{"address":"remote@example.test"}}]);
            decode(&value, &before.id, &self.address)?
        };
        (copy.version.id == before.id && copy.version.change_key != before.change_key)
            .then_some(copy)
    }

    pub(crate) fn save(
        &self,
        previous: Option<Version>,
        payload: Value,
    ) -> Result<Version, Failure> {
        let Some(token) = self.access.as_deref() else {
            let id = previous
                .as_ref()
                .map_or("fixture", |v| v.id.as_str())
                .to_owned();
            if let Some(old) = previous
                .as_ref()
                .filter(|v| v.id == "fixture-resumed" && v.change_key == "2")
            {
                let remote = self.conflict_copy(old).ok_or(Failure::Unavailable)?;
                old.condition(&remote.version)?;
            }
            let number =
                previous.map_or(0, |v| v.change_key.parse::<u64>().unwrap_or_default()) + 1;
            return Ok(Version {
                id,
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
    fn concurrent_draft_never_becomes_a_write_target() {
        let writer = Writer::connect("local".into(), "pilot@example.test".into(), true).unwrap();
        let initial = sample("fixture-resumed").unwrap();
        let old = writer.save(Some(initial.version), Value::Null).unwrap();
        assert!(matches!(
            writer.save(Some(old.clone()), Value::Null),
            Err(Failure::Conflict)
        ));
        let copy = writer.conflict_copy(&old).unwrap();
        assert_eq!(copy.version.id, old.id);
        assert!(matches!(
            old.condition(&copy.version),
            Err(Failure::Conflict)
        ));
        assert_eq!(copy.body, "REMOTE-TEXT");
        assert!(writer.conflict_copy(&copy.version).is_none());
        let separate = writer.save(None, Value::Null).unwrap();
        assert_ne!(separate.id, old.id);
    }

    #[test]
    fn resume_refuses_flattened_html_other_senders_and_incomplete_metadata() {
        let owner = "fixture@example.test";
        let data = sample_data("A");
        assert!(decode(&data, "A", owner).is_some());
        assert!(decode(&data, "B", owner).is_none());
        for (path, value) in [
            ("/isDraft", json!(false)),
            ("/hasAttachments", json!(true)),
            ("/isReadReceiptRequested", json!(true)),
            ("/body/contentType", json!("html")),
            ("/body/content", json!("a\u{202e}b")),
            ("/singleValueExtendedProperties/0/value", json!("3")),
            ("/singleValueExtendedProperties", Value::Null),
            (
                "/bccRecipients/0/emailAddress/address",
                json!("x@example.test;y@example.test"),
            ),
            ("/@odata.etag", Value::Null),
        ] {
            let mut changed = data.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(decode(&changed, "A", owner).is_none(), "{path}");
        }
        let mut changed = data;
        changed["from"] = json!({"emailAddress":{"address":"other@example.test"}});
        assert!(decode(&changed, "A", owner).is_none());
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
