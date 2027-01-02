use super::*;
use crate::{graph::folders::Entry, mailbox::Folder, model::Message};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as ID};
use mail_parser::MessageParser;
use std::{collections::HashMap, sync::Arc};

type Plans = HashMap<u32, Arc<Result<mime::Plan>>>;

#[derive(Clone)]
pub struct Page {
    scope: u128,
    term: Option<String>,
    folder: String,
    validity: u32,
    older: Option<u32>,
    plans: Arc<Plans>,
}

impl Page {
    pub fn attachments(&self, key: &str) -> Result<crate::graph::attachments::List> {
        let uid = self.uid(key, Some(self.validity))?;
        Ok(self.plan(uid)?.files.clone())
    }
    fn plan(&self, uid: u32) -> Result<&mime::Plan> {
        self.plans
            .get(&uid)
            .ok_or(Error::Changed)?
            .as_ref()
            .as_ref()
            .map_err(|e| *e)
    }

    pub fn has_more(&self) -> bool {
        self.older.is_some()
    }

    fn continuation(&self, scope: u128, folder: &str, term: Option<&str>) -> Result<u32> {
        if self.scope != scope || self.folder != folder || self.term.as_deref() != term {
            return Err(Error::Changed);
        }
        self.older.ok_or(Error::Changed)
    }

    pub(crate) fn invalidate(&mut self) {
        self.older = None;
        self.validity = 0;
        self.plans = Arc::default();
    }

    fn key(&self, uid: u32) -> String {
        format!(
            "{}_{}_{:032x}_{}",
            self.validity,
            uid,
            self.scope,
            ID.encode(self.folder.as_bytes())
        )
    }

    fn uid(&self, key: &str, validity: Option<u32>) -> Result<u32> {
        if self.validity == 0 || validity != Some(self.validity) {
            return Err(Error::Changed);
        }
        key.split('_')
            .nth(1)
            .and_then(|n| n.parse().ok())
            .filter(|&uid| uid != 0 && self.key(uid) == key)
            .ok_or(Error::Changed)
    }
}

fn query(term: Option<&str>, older: Option<u32>) -> Result<String> {
    let mut query = String::new();
    if let Some(text) = term {
        if text.is_empty() || text.len() > 512 || text.chars().any(char::is_control) {
            return Err(Error::Configuration);
        }
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        query = format!("CHARSET UTF-8 TEXT \"{text}\" ");
    }
    query.push_str(&older.map_or("ALL".into(), |uid| format!("UID 1:{uid}")));
    Ok(query)
}

fn header(raw: &[u8], id: String, unread: bool) -> Result<Message> {
    if raw.len() > 256 * 1024 {
        return Err(Error::Size);
    }
    let parsed = MessageParser::default()
        .parse_headers(raw)
        .ok_or(Error::Protocol)?;
    let first = parsed.from().and_then(|a| a.first());
    let recipients = |list: Option<mail_parser::AddressList<'_>>| {
        list.into_iter()
            .flat_map(|a| a.mailboxes())
            .take(256)
            .filter_map(|m| m.address())
            .map(crate::inspection::mark_identifier)
            .collect()
    };
    let time = parsed
        .date()
        .and_then(|d| chrono::DateTime::from_timestamp(d.to_timestamp(), 0))
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%d.%m.%Y %H:%M")
                .to_string()
        })
        .unwrap_or_default();
    Ok(Message {
        id,
        unread,
        time,
        subject: crate::graph::display_text(parsed.subject().unwrap_or_default()),
        name: crate::graph::display_text(first.as_ref().and_then(|m| m.name()).unwrap_or_default()),
        from: crate::inspection::mark_identifier(
            first.and_then(|m| m.address()).unwrap_or_default(),
        ),
        sender: crate::inspection::mark_identifier(
            parsed
                .sender()
                .and_then(|a| a.first())
                .and_then(|m| m.address())
                .unwrap_or_default(),
        ),
        reply_to: recipients(parsed.reply_to()),
        to_recipients: recipients(parsed.to()),
        cc_recipients: recipients(parsed.cc()),
        preview: String::new(),
        read_receipt_requested: None,
        attachment: false,
    })
}

fn folder_name(folder: Folder, other: Option<&Entry>) -> Result<String> {
    Ok(match folder {
        Folder::Inbox => "INBOX",
        Folder::Sent => "Sent",
        Folder::Drafts => "Drafts",
        Folder::Deleted => "Trash",
        Folder::Archive => "Archive",
        Folder::Junk => "Spam",
        Folder::Other => {
            let bytes = ID
                .decode(&other.ok_or(Error::Configuration)?.id)
                .map_err(|_| Error::Configuration)?;
            return String::from_utf8(bytes).map_err(|_| Error::Configuration);
        }
    }
    .to_owned())
}

impl Bridge {
    pub fn address(&self) -> &str {
        &self.config.username
    }

    pub fn folders(&self) -> Result<Vec<Entry>> {
        let mut session = self.session()?;
        let names = session
            .list(Some(""), Some("*"))
            .map_err(|_| Error::Protocol)?;
        let mut entries = Vec::new();
        for name in names.iter() {
            if name
                .attributes()
                .contains(&imap_proto::types::NameAttribute::NoSelect)
            {
                continue;
            }
            let raw = name.name();
            if raw.is_empty() || raw.len() > 1500 || raw.chars().any(char::is_control) {
                continue;
            }
            entries.push(Entry {
                id: ID.encode(raw),
                display_name: crate::graph::display_text(raw),
                child_folder_count: 0,
                unread_item_count: 0,
            });
        }
        Ok(entries)
    }

    pub fn page(
        &self,
        folder: Folder,
        other: Option<&Entry>,
        term: Option<&str>,
        previous: Option<&Page>,
    ) -> Result<(Page, Vec<Message>)> {
        let folder = folder_name(folder, other)?;
        let older = previous
            .map(|p| p.continuation(self.scope, &folder, term))
            .transpose()?;
        let request = query(term, older)?;
        let mut session = self.session()?;
        let info = session.examine(&folder).map_err(|_| Error::Protocol)?;
        let validity = info
            .uid_validity
            .filter(|&n| n > 0)
            .ok_or(Error::Protocol)?;
        if previous.is_some_and(|p| p.validity != validity) {
            return Err(Error::Changed);
        }
        let mut ids: Vec<_> = session
            .uid_search(request)
            .map_err(|_| Error::Protocol)?
            .into_iter()
            .filter(|&id| id > 0 && older.is_none_or(|limit| id <= limit))
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        let mut page = Page {
            plans: previous.map(|p| p.plans.clone()).unwrap_or_default(),
            scope: self.scope,
            term: term.map(str::to_owned),
            folder,
            validity,
            older: ids.get(50).copied(),
        };
        ids.truncate(50);
        if ids.is_empty() {
            return Ok((page, vec![]));
        }
        let selected = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let response = session
            .uid_fetch(selected, "(UID FLAGS BODYSTRUCTURE BODY.PEEK[HEADER])")
            .map_err(|_| Error::Protocol)?;
        let mut messages = Vec::new();
        for id in ids {
            let Some(row) = response
                .iter()
                .find(|f| f.uid == Some(id) && f.header().is_some())
            else {
                continue;
            };
            let plan = row
                .bodystructure()
                .ok_or(Error::BodyUnavailable)
                .and_then(mime::Plan::build);
            let mut message = header(
                row.header().ok_or(Error::Protocol)?,
                page.key(id),
                !row.flags().contains(&imap::types::Flag::Seen),
            )?;
            message.attachment = plan.as_ref().is_ok_and(|p| !p.files.entries.is_empty());
            Arc::make_mut(&mut page.plans).insert(id, Arc::new(plan));
            messages.push(message);
        }
        Ok((page, messages))
    }

    pub fn html(&self, page: &Page, key: &str) -> Result<String> {
        if page.scope != self.scope {
            return Err(Error::Changed);
        }
        // Reject foreign or invalidated keys before opening a socket.
        page.uid(key, Some(page.validity))?;
        let mut session = self.session()?;
        let info = session.examine(&page.folder).map_err(|_| Error::Protocol)?;
        let uid = page.uid(key, info.uid_validity)?;
        let plan = page.plan(uid)?;
        let Some(body) = &plan.body else {
            return Err(Error::BodyUnavailable);
        };
        if body.octets == 0 {
            return Err(Error::BodyUnavailable);
        }
        if body.octets > 8 * 1024 * 1024 {
            return Err(Error::Size);
        }
        let section = body
            .path
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(".");
        let path = imap_proto::SectionPath::Part(body.path.clone(), None);
        let response = session
            .uid_fetch(
                uid.to_string(),
                format!("(UID BODY.PEEK[{section}]<0.8388609>)"),
            )
            .map_err(|_| Error::Protocol)?;
        let raw = response
            .iter()
            .filter(|f| f.uid == Some(uid))
            .find_map(|f| f.section(&path))
            .ok_or(Error::Changed)?;
        body.decode(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_includes_folder_and_generation() {
        let page = Page {
            scope: 1,
            term: None,
            folder: "Work".into(),
            validity: 7,
            older: None,
            plans: Arc::default(),
        };
        let id = page.key(9);
        assert_eq!(page.uid(&id, Some(7)), Ok(9));
        assert_eq!(page.uid(&id, Some(8)), Err(Error::Changed));
        let other = Page {
            folder: "INBOX".into(),
            ..page
        };
        assert_eq!(other.uid(&id, Some(7)), Err(Error::Changed));
    }
    #[test]
    fn cursor_cannot_cross_accounts_queries_or_generations() {
        let mut page = Page {
            scope: 12,
            term: Some("alpha".into()),
            folder: "INBOX".into(),
            validity: 7,
            older: Some(42),
            plans: Arc::default(),
        };
        assert_eq!(page.continuation(12, "INBOX", Some("alpha")), Ok(42));
        assert_eq!(
            page.continuation(12, "INBOX", Some("beta")),
            Err(Error::Changed)
        );
        assert_eq!(page.continuation(12, "INBOX", None), Err(Error::Changed));
        assert_eq!(
            page.continuation(13, "INBOX", Some("alpha")),
            Err(Error::Changed)
        );
        assert_eq!(
            page.continuation(12, "Other", Some("alpha")),
            Err(Error::Changed)
        );
        let other = Page {
            scope: 13,
            ..page.clone()
        };
        assert_eq!(page.uid(&other.key(42), Some(7)), Err(Error::Changed));
        let id = page.key(42);
        page.invalidate();
        assert!(!page.has_more());
        assert_eq!(page.uid(&id, Some(7)), Err(Error::Changed));
    }
    #[test]
    fn query_is_one_quoted_argument() {
        assert!(query(Some("test\r\n"), None).is_err());
        assert_eq!(
            query(Some("ž\"x"), Some(9)).unwrap(),
            "CHARSET UTF-8 TEXT \"ž\\\"x\" UID 1:9"
        );
    }
    #[test]
    fn decode_only_headers() {
        let m = header(
            b"From: Test <a@example.org>\r\nSubject: =?UTF-8?B?xIxhcw==?=\r\n\r\nprivate",
            "9".into(),
            true,
        )
        .unwrap();
        assert_eq!(m.from, "a@example.org");
        assert_eq!(m.subject, "Čas");
        assert!(m.preview.is_empty() && m.unread);
    }
}
