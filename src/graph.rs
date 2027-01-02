//! Graph v1.0. Call on a worker thread. Data and tokens stay in memory.
//! Untrusted strings are display text only. Never pass them to an HTML/RTF parser,
//! shell, auto-linker or URL loader.

pub mod attachments;
pub(crate) mod delivery;
#[cfg(windows)]
pub mod drafts;
pub mod folders;
#[cfg(any(test, windows))]
pub(crate) mod images;
#[cfg(windows)]
pub mod reporting;

use crate::mailbox::Folder;
use std::io::Read;
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use reqwest::{StatusCode, blocking::Client, header, redirect, retry, tls};
use serde::{Deserialize, de::DeserializeOwned};
use url::Url;
use zeroize::Zeroizing;

pub use crate::model::{Event, Message, Snapshot};

/// Never propagate request URLs, tokens, response bodies or server error text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphError {
    MailboxUnavailable,
    WrongAccount,
    Unauthorized,
    Access,
    Network,
    Throttled,
    InvalidData,
    Service,
}

use GraphError::InvalidData;

const MIB: usize = 1024 * 1024;
const INBOX_SIZE: usize = 50;
const EVENT_PAGE_SIZE: usize = 1000;
const MAX_WEEK_ROWS: usize = 4096;
const MAX_WEEK_PAGES: usize = 16;
const IMMUTABLE: &str = r#"IdType="ImmutableId""#;
const TEXT_BODY: &str = r#"IdType="ImmutableId", outlook.body-content-type="text""#;
const UTC_EVENTS: &str = r#"IdType="ImmutableId", outlook.timezone="UTC""#;

/// The first inbox page and the current seven local dates in the primary calendar.
/// Require an explicit account match before any mailbox requests. A calendar
/// failure is not an empty calendar. Access failures invalidate the session.
pub fn fetch_for(
    token: &str,
    expected: &str,
) -> Result<(Snapshot, Option<GraphError>), GraphError> {
    fetch_folder(token, Identity::Login(expected), "inbox", None).map(|p| (p.snapshot, p.issue))
}

pub(crate) enum Identity<'a> {
    Login(&'a str),
    Primary(&'a str, Option<&'a str>),
}

pub(crate) struct FolderData {
    pub snapshot: Snapshot,
    pub issue: Option<GraphError>,
    pub next: Option<Url>,
}
#[cfg(windows)]
pub(crate) fn verify_renewed(token: &str, address: &str, id: &str) -> Result<(), GraphError> {
    let profile: Profile = get(
        &client()?,
        token,
        endpoint(&[], "id,mail,userPrincipalName")?,
        None,
        64 * 1024,
    )?;
    profile.verify(Identity::Primary(address, Some(id)))?;
    Ok(())
}
pub(crate) fn fetch_folder(
    token: &str,
    expected: Identity<'_>,
    folder: &str,
    search: Option<&str>,
) -> Result<FolderData, GraphError> {
    let client = client()?;
    let profile: Profile = get(
        &client,
        token,
        endpoint(&[], "id,mail,userPrincipalName,proxyAddresses")?,
        None,
        256 * 1024,
    )?;
    let address = profile.verify(expected)?;
    let reply_aliases = profile.reply_aliases(&address);

    let today = Local::now().date_naive();
    let inbox: Page<MailRow> = get(
        &client,
        token,
        list_url(folder, search)?,
        Some(IMMUTABLE),
        2 * MIB,
    )?;
    if inbox.value.len() > INBOX_SIZE {
        return Err(InvalidData);
    }
    let messages = inbox
        .value
        .into_iter()
        .map(|row| row.message(today))
        .collect::<Result<_, _>>()?;

    let (events, issue) = match calendar_week(today, |url| {
        get(&client, token, url, Some(UTC_EVENTS), 4 * MIB)
    }) {
        Ok(events) => (events, None),
        Err(e @ (GraphError::Access | GraphError::Unauthorized)) => return Err(e),
        Err(error) => (Vec::new(), Some(error)),
    };
    let snapshot = Snapshot {
        id: profile.id,
        address,
        reply_aliases,
        messages,
        events,
    };
    Ok(FolderData {
        snapshot,
        issue,
        next: continuation(inbox.next_link, folder, search)?,
    })
}

#[cfg(windows)]
pub(crate) fn read_period(token: &str, first: NaiveDate) -> Result<Vec<Event>, GraphError> {
    let client = client()?;
    calendar_week(first, |url| {
        get(&client, token, url, Some(UTC_EVENTS), 4 * MIB)
    })
}

// Publish only a complete week. Pagination can overlap while an occurrence
// is moving. Keep one row per immutable ID and never revive a cancellation.
fn calendar_week(
    today: NaiveDate,
    mut fetch: impl FnMut(Url) -> Result<Page<EventRow>, GraphError>,
) -> Result<Vec<Event>, GraphError> {
    use std::collections::{HashMap, HashSet};
    let base = calendar_url(today)?;
    let mut next = base.clone();
    let mut visited = HashSet::new();
    let mut remaining = MAX_WEEK_ROWS;
    let mut events = HashMap::new();
    let mut cancelled = HashSet::new();
    for _ in 0..MAX_WEEK_PAGES {
        if !visited.insert(next.clone()) {
            return Err(InvalidData);
        }
        let page = fetch(next)?;
        if page.value.len() > EVENT_PAGE_SIZE {
            return Err(InvalidData);
        }
        remaining = remaining.checked_sub(page.value.len()).ok_or(InvalidData)?;
        for row in page.value {
            if row.is_cancelled {
                validate_id(&row.id)?;
                events.remove(&row.id);
                cancelled.insert(row.id);
            } else if !cancelled.contains(&row.id) {
                let event = row.event()?;
                events.insert(event.id.clone(), event);
            }
        }
        let Some(link) = page.next_link else {
            let mut week: Vec<_> = events.into_values().collect();
            week.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.id.cmp(&b.id)));
            return Ok(week);
        };
        // Use the entire opaque query supplied by Graph, on the same endpoint.
        next = checked_continuation(&base, &link)?;
    }
    Err(InvalidData)
}

#[derive(Clone)]
pub enum Reading {
    UnverifiedText(crate::inspection::PlainText),
    Document(Vec<crate::html::Block>),
}

#[derive(Clone)]
pub enum EventNotes {
    Empty,
    Cancelled,
    Body(Reading),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventBodyRow {
    id: String,
    is_cancelled: bool,
    body: Option<ItemBody>,
}

fn event_body_url(id: &str) -> Result<Url, GraphError> {
    validate_id(id)?;
    endpoint(&["events", id], "id,isCancelled,body")
}

impl EventBodyRow {
    fn notes(
        self,
        expected: &str,
        convert: impl FnOnce(String) -> Option<Vec<crate::html::Block>>,
    ) -> Result<EventNotes, GraphError> {
        if self.id != expected {
            return Err(InvalidData);
        }
        if self.is_cancelled {
            return Ok(EventNotes::Cancelled);
        }
        let body = self.body.ok_or(InvalidData)?;
        if body.content.trim().is_empty() {
            return Ok(EventNotes::Empty);
        }
        if body.content_type.eq_ignore_ascii_case("text") {
            return BodyRow { id: self.id, body }
                .plain_text(expected)
                .map(Reading::UnverifiedText)
                .map(EventNotes::Body);
        }
        if !body.content_type.eq_ignore_ascii_case("html") {
            return Err(InvalidData);
        }
        let doc = convert(body.content).ok_or(InvalidData)?;
        if doc.is_empty() {
            return Ok(EventNotes::Empty);
        }
        Ok(EventNotes::Body(Reading::Document(doc)))
    }
}

#[cfg(windows)]
pub(crate) fn event_notes(
    token: &str,
    id: &str,
    lang: crate::language::Language,
) -> Result<EventNotes, GraphError> {
    let url = event_body_url(id)?;
    let http = client()?;
    let row: EventBodyRow = get(&http, token, url.clone(), Some(IMMUTABLE), 5 * MIB)?;
    if row.id != id {
        return Err(InvalidData);
    }
    match row.notes(id, |html| crate::isolated::read(html, lang)) {
        Err(InvalidData) => {
            let fallback: EventBodyRow = get(&http, token, url, Some(TEXT_BODY), 5 * MIB)?;
            fallback.notes(id, |_| None)
        }
        other => other,
    }
}

#[cfg(windows)]
pub fn reading(
    token: &str,
    id: &str,
    lang: crate::language::Language,
) -> Result<Reading, GraphError> {
    let url = body_url(id)?;
    let result: Result<BodyRow, _> = get(&client()?, token, url, Some(IMMUTABLE), 5 * MIB);
    match result {
        Ok(row) if row.id != id => return Err(InvalidData),
        Ok(row) if row.body.content_type.eq_ignore_ascii_case("text") => {
            return row.plain_text(id).map(Reading::UnverifiedText);
        }
        Ok(row) if row.body.content_type.eq_ignore_ascii_case("html") => {
            if let Some(blocks) = crate::isolated::read(row.body.content, lang) {
                return Ok(Reading::Document(blocks));
            }
        }
        Err(e) if e != InvalidData => return Err(e),
        _ => {}
    }
    inspected_body(token, id).map(Reading::UnverifiedText)
}

/// Request the selected message only. This never changes isRead.
pub fn body(token: &str, message_id: &str) -> Result<String, GraphError> {
    inspected_body(token, message_id).map(|p| p.text)
}
fn inspected_body(
    token: &str,
    message_id: &str,
) -> Result<crate::inspection::PlainText, GraphError> {
    let url = body_url(message_id)?;
    let result: BodyRow = get(&client()?, token, url, Some(TEXT_BODY), 5 * MIB)?;
    result.plain_text(message_id)
}

fn endpoint(segments: &[&str], select: &str) -> Result<Url, GraphError> {
    let mut url = Url::parse("https://graph.microsoft.com/v1.0/me").map_err(|_| InvalidData)?;
    url.path_segments_mut()
        .map_err(|_| InvalidData)?
        .extend(segments);
    url.query_pairs_mut().append_pair("$select", select);
    Ok(url)
}

pub(crate) fn folder_key(folder: Folder, other: Option<&str>) -> Result<&str, GraphError> {
    Ok(match folder {
        Folder::Inbox => "inbox",
        Folder::Drafts => "drafts",
        Folder::Sent => "sentitems",
        Folder::Archive => "archive",
        Folder::Junk => "junkemail",
        Folder::Deleted => "deleteditems",
        Folder::Other => other.ok_or(InvalidData)?,
    })
}

const MESSAGE_FIELDS: &str = "id,subject,from,sender,replyTo,toRecipients,ccRecipients,receivedDateTime,isRead,isReadReceiptRequested,hasAttachments";

#[cfg(windows)]
#[derive(Clone, Deserialize)]
pub struct Arrival {
    pub id: String,
    #[serde(rename = "receivedDateTime")]
    pub received: DateTime<chrono::Utc>,
}

#[cfg(windows)]
pub(crate) fn arrivals(token: &str) -> Result<Vec<Arrival>, GraphError> {
    let mut url = endpoint(&["mailFolders", "inbox", "messages"], "id,receivedDateTime")?;
    url.query_pairs_mut()
        .append_pair("$orderby", "receivedDateTime desc")
        .append_pair("$top", &INBOX_SIZE.to_string());
    let page: Page<Arrival> = get(&client()?, token, url, Some(IMMUTABLE), 256 * 1024)?;
    if page.value.len() > INBOX_SIZE {
        return Err(InvalidData);
    }
    for row in &page.value {
        validate_id(&row.id)?;
    }
    Ok(page.value)
}

fn folder_url(key: &str) -> Result<Url, GraphError> {
    validate_id(key)?;
    let mut url = endpoint(&["mailFolders", key, "messages"], MESSAGE_FIELDS)?;
    url.query_pairs_mut()
        .append_pair("$orderby", "receivedDateTime desc")
        .append_pair("$top", &INBOX_SIZE.to_string());
    Ok(url)
}

pub(crate) fn valid_search(raw: &str) -> bool {
    let term = raw.trim();
    !term.is_empty()
        && term.chars().count() <= 256
        && !term
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\'))
}

fn list_url(folder: &str, search: Option<&str>) -> Result<Url, GraphError> {
    let Some(raw) = search else {
        return folder_url(folder);
    };
    let term = raw.trim();
    if !valid_search(term) {
        return Err(InvalidData);
    }
    let mut url = endpoint(&["messages"], MESSAGE_FIELDS)?;
    url.query_pairs_mut()
        .append_pair("$search", &format!(r#""{term}""#))
        .append_pair("$top", &INBOX_SIZE.to_string());
    Ok(url)
}
fn continuation(
    link: Option<String>,
    folder: &str,
    search: Option<&str>,
) -> Result<Option<Url>, GraphError> {
    let Some(raw) = link else { return Ok(None) };
    let base = list_url(folder, search)?;
    let url = checked_continuation(&base, &raw)?;
    if search.is_none() && url.path() != base.path() {
        return Err(InvalidData);
    }
    Ok(Some(url))
}

fn checked_continuation(base: &Url, raw: &str) -> Result<Url, GraphError> {
    if raw.len() > 16 * 1024 || raw.chars().any(char::is_control) {
        return Err(InvalidData);
    }
    let url = Url::parse(raw).map_err(|_| InvalidData)?;
    if url.origin() != base.origin()
        || !url.path().eq_ignore_ascii_case(base.path())
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_none_or(str::is_empty)
    {
        return Err(InvalidData);
    }
    Ok(url)
}
pub(crate) fn more_messages(
    token: &str,
    next: &Url,
    folder: &str,
    search: Option<&str>,
) -> Result<(Vec<Message>, Option<Url>), GraphError> {
    let url = continuation(Some(next.to_string()), folder, search)?.ok_or(InvalidData)?;
    let page: Page<MailRow> = get(&client()?, token, url, Some(IMMUTABLE), 2 * MIB)?;
    let after = continuation(page.next_link, folder, search)?;
    if after.as_ref() == Some(next) || page.value.len() > INBOX_SIZE {
        return Err(InvalidData);
    }
    let today = Local::now().date_naive();
    Ok((
        page.value
            .into_iter()
            .map(|r| r.message(today))
            .collect::<Result<Vec<_>, _>>()?,
        after,
    ))
}
fn calendar_url(date: NaiveDate) -> Result<Url, GraphError> {
    let mut url = endpoint(
        &["calendar", "calendarView"],
        "id,subject,start,end,isAllDay,isCancelled,location,organizer,isOrganizer,responseStatus,originalStartTimeZone,originalEndTimeZone",
    )?;
    // Resolve each boundary independently. A week spanning a DST change
    // may contain 167 or 169 hours.
    let until = date.checked_add_days(Days::new(7)).ok_or(InvalidData)?;
    url.query_pairs_mut()
        .append_pair("startDateTime", &midnight(date)?.to_rfc3339())
        .append_pair("endDateTime", &midnight(until)?.to_rfc3339())
        .append_pair("$top", &EVENT_PAGE_SIZE.to_string());
    Ok(url)
}

fn body_url(id: &str) -> Result<Url, GraphError> {
    validate_id(id)?;
    endpoint(&["messages", id], "id,body")
}

pub(crate) fn validate_id(id: &str) -> Result<(), GraphError> {
    // Outlook IDs are opaque and case-sensitive. The URL builder also encodes
    // any slash in base64 as part of this single path segment.
    if id.is_empty()
        || id.len() > 2048
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=_-".contains(&b))
    {
        return Err(InvalidData);
    }
    Ok(())
}

fn client() -> Result<Client, GraphError> {
    Client::builder()
        .https_only(true)
        .min_tls_version(tls::Version::TLS_1_2)
        .redirect(redirect::Policy::none())
        .referer(false)
        .retry(retry::never())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| GraphError::Network)
}

fn get<T: DeserializeOwned>(
    client: &Client,
    token: &str,
    url: Url,
    prefer: Option<&str>,
    limit: usize,
) -> Result<T, GraphError> {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(GraphError::Access);
    }
    let mut request = client
        .get(url)
        .bearer_auth(token)
        .header(header::ACCEPT, "application/json");
    if let Some(value) = prefer {
        request = request.header("Prefer", value);
    }
    let response = request.send().map_err(|_| GraphError::Network)?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(missing_resource(response));
    }
    check_status(response.status())?;
    let json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"));
    if !json
        || response
            .content_length()
            .is_some_and(|size| size > limit as u64)
    {
        return Err(InvalidData);
    }
    read_json(response, limit)
}

fn missing_resource(reader: impl Read) -> GraphError {
    #[derive(Deserialize)]
    struct Envelope {
        error: Detail,
    }
    #[derive(Deserialize)]
    struct Detail {
        code: String,
    }
    match read_json::<Envelope>(reader, 16 * 1024) {
        Ok(body)
            if matches!(
                body.error.code.as_str(),
                "MailboxNotEnabledForRESTAPI"
                    | "ErrorMailboxNotEnabledForRESTAPI"
                    | "MailboxNotFound"
            ) =>
        {
            GraphError::MailboxUnavailable
        }
        _ => GraphError::Service,
    }
}

#[test]
fn missing_message_does_not_imply_missing_mailbox() {
    assert_eq!(
        missing_resource(
            br#"{"error":{"code":"MailboxNotEnabledForRESTAPI","message":"ignored"}}"#.as_slice()
        ),
        GraphError::MailboxUnavailable
    );
    assert_eq!(
        missing_resource(br#"{"error":{"code":"ErrorItemNotFound"}}"#.as_slice()),
        GraphError::Service
    );
    assert_eq!(missing_resource(&vec![0u8; 17000][..]), GraphError::Service);
}

fn check_status(status: StatusCode) -> Result<(), GraphError> {
    match status {
        StatusCode::OK => Ok(()),
        StatusCode::UNAUTHORIZED => Err(GraphError::Unauthorized),
        StatusCode::FORBIDDEN => Err(GraphError::Access),
        StatusCode::TOO_MANY_REQUESTS => Err(GraphError::Throttled),
        _ => Err(GraphError::Service),
    }
}

fn read_json<T: DeserializeOwned>(reader: impl Read, limit: usize) -> Result<T, GraphError> {
    // Also bound chunked responses where Content-Length is missing.
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| GraphError::Network)?;
    if bytes.len() > limit {
        return Err(InvalidData);
    }
    serde_json::from_slice(&bytes).map_err(|_| InvalidData)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: String,
    mail: Option<String>,
    user_principal_name: Option<String>,
    proxy_addresses: Option<Vec<String>>,
}

impl Profile {
    // Only for excluding self from Reply All. Never use aliases for authentication.
    fn reply_aliases(&self, primary: &str) -> Vec<String> {
        let login = self
            .user_principal_name
            .as_deref()
            .filter(|s| crate::connection::valid_address(s));
        self.proxy_addresses
            .iter()
            .flatten()
            .filter_map(|entry| {
                let (kind, address) = entry.split_once(':')?;
                kind.eq_ignore_ascii_case("smtp").then(|| address.trim())
            })
            .chain(login)
            .filter(|a| crate::mailbox::address_ok(a) && !a.eq_ignore_ascii_case(primary))
            .map(str::to_ascii_lowercase)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn verify(&self, expected: Identity<'_>) -> Result<String, GraphError> {
        validate_id(&self.id)?;
        let address = self.address()?;
        let matches = match expected {
            Identity::Login(input) => {
                crate::connection::valid_address(input)
                    && (address.eq_ignore_ascii_case(input)
                        || self
                            .user_principal_name
                            .as_deref()
                            .is_some_and(|upn| upn.eq_ignore_ascii_case(input)))
            }
            Identity::Primary(input, id) => {
                address.eq_ignore_ascii_case(input) && id.is_none_or(|value| value == self.id)
            }
        };
        if matches && crate::connection::valid_address(&address) {
            Ok(address)
        } else {
            Err(GraphError::WrongAccount)
        }
    }

    fn address(&self) -> Result<String, GraphError> {
        [self.mail.as_deref(), self.user_principal_name.as_deref()]
            .into_iter()
            .flatten()
            .find(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or(InvalidData)
    }
}

#[derive(Deserialize)]
struct Page<T> {
    value: Vec<T>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
}

#[derive(Deserialize, Default)]
struct Recipient {
    #[serde(rename = "emailAddress")]
    email_address: Option<Address>,
}

#[derive(Deserialize)]
struct Address {
    name: Option<String>,
    address: Option<String>,
}

impl Recipient {
    fn address(&self) -> String {
        let value = self
            .email_address
            .as_ref()
            .and_then(|a| a.address.as_deref())
            .unwrap_or_default();
        display_text(&crate::inspection::mark_identifier(value))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MailRow {
    id: String,
    subject: Option<String>,
    from: Option<Recipient>,
    sender: Option<Recipient>,
    reply_to: Option<Vec<Recipient>>,
    to_recipients: Option<Vec<Recipient>>,
    cc_recipients: Option<Vec<Recipient>>,
    received_date_time: String,

    is_read: bool,
    is_read_receipt_requested: Option<bool>,
    has_attachments: bool,
}

impl MailRow {
    fn message(self, today: NaiveDate) -> Result<Message, GraphError> {
        validate_id(&self.id)?;
        let received = DateTime::parse_from_rfc3339(&self.received_date_time)
            .map_err(|_| InvalidData)?
            .with_timezone(&Local);
        let format = if received.date_naive() == today {
            "%H:%M"
        } else if received.year() == today.year() {
            "%d.%m."
        } else {
            "%d.%m.%y"
        };
        let sender = self.from.unwrap_or_default();
        let from = sender.address();
        let name = sender
            .email_address
            .and_then(|a| a.name)
            .unwrap_or_default();
        let addresses = |list: Option<Vec<Recipient>>| {
            list.unwrap_or_default()
                .into_iter()
                .map(|r| r.address())
                .collect::<Vec<_>>()
        };
        Ok(Message {
            id: self.id,
            subject: display_text(self.subject.as_deref().unwrap_or_default()),
            name: if name.trim().is_empty() {
                from.clone()
            } else {
                display_text(&name)
            },
            from,
            sender: self.sender.unwrap_or_default().address(),
            reply_to: addresses(self.reply_to),
            to_recipients: addresses(self.to_recipients),
            cc_recipients: addresses(self.cc_recipients),
            time: received.format(format).to_string(),
            preview: String::new(),
            unread: !self.is_read,
            read_receipt_requested: self.is_read_receipt_requested,
            attachment: self.has_attachments,
        })
    }
}

#[derive(Deserialize)]
struct BodyRow {
    id: String,
    body: ItemBody,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemBody {
    content_type: String,
    content: String,
}

impl BodyRow {
    fn plain_text(self, expected: &str) -> Result<crate::inspection::PlainText, GraphError> {
        if self.id != expected
            || !self.body.content_type.eq_ignore_ascii_case("text")
            || self.body.content.len() > MIB
        {
            return Err(InvalidData);
        }
        Ok(self.body.content.as_str().into())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventRow {
    id: String,
    subject: Option<String>,
    start: CalendarTime,
    end: CalendarTime,
    is_all_day: bool,
    is_cancelled: bool,
    location: Option<Location>,
    organizer: Option<Recipient>,
    is_organizer: Option<bool>,
    response_status: Option<ResponseStatus>,
    original_start_time_zone: Option<String>,
    original_end_time_zone: Option<String>,
}

#[derive(Deserialize)]
struct ResponseStatus {
    response: Option<String>,
}

fn original_zone(raw: Option<String>) -> Option<String> {
    let value = raw.as_deref()?.trim();
    if value.is_empty() || value.len() > 128 {
        return None;
    }
    Some(display_text(value))
}

#[derive(Deserialize)]
struct Location {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalendarTime {
    date_time: String,
    time_zone: String,
}

impl CalendarTime {
    fn local(&self, all_day: bool) -> Result<DateTime<Local>, GraphError> {
        if !self.time_zone.eq_ignore_ascii_case("UTC") {
            return Err(InvalidData);
        }
        let value = self.date_time.strip_suffix('Z').unwrap_or(&self.date_time);
        let t = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
            .map_err(|_| InvalidData)?;
        if all_day && t.time() == NaiveTime::MIN {
            // All-day dates are floating calendar dates, not instants that
            // should drift into the previous day west of the UTC meridian.
            return midnight(t.date());
        }
        Ok(t.and_utc().with_timezone(&Local))
    }
}

fn midnight(date: NaiveDate) -> Result<DateTime<Local>, GraphError> {
    Local
        .from_local_datetime(&date.and_time(NaiveTime::MIN))
        .earliest()
        .ok_or(InvalidData)
}

impl EventRow {
    fn event(self) -> Result<Event, GraphError> {
        use crate::model::Attendance;
        let response = self.response_status.and_then(|s| s.response);
        let attendance = if self.is_organizer == Some(true) {
            Attendance::Organizer
        } else {
            match response.as_deref() {
                Some("organizer") => Attendance::Organizer,
                Some("accepted") => Attendance::Accepted,
                Some("tentativelyAccepted") => Attendance::Tentative,
                Some("declined") => Attendance::Declined,
                Some("notResponded") => Attendance::Pending,
                _ => Attendance::Unknown,
            }
        };
        validate_id(&self.id)?;
        let start = self.start.local(self.is_all_day)?;
        let end = self.end.local(self.is_all_day)?;
        if end < start {
            return Err(InvalidData);
        }
        let place = self
            .location
            .and_then(|loc| loc.display_name)
            .unwrap_or_default();
        Ok(Event {
            id: self.id,
            subject: display_text(self.subject.as_deref().unwrap_or_default()),
            start,
            end,
            all_day: self.is_all_day,
            location: display_text(&place),
            organizer: self.organizer.unwrap_or_default().address(),
            attendance,
            original_start_zone: original_zone(self.original_start_time_zone),
            original_end_zone: original_zone(self.original_end_time_zone),
        })
    }
}

// Keep headers on one line and make direction overrides and invisible
// separators conspicuous.
pub(crate) fn display_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let marked = crate::inspection::mark(raw);
    let mut chars = marked.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' | '\n' | '\u{2028}' | '\u{2029}' => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                text.push(' ');
            }

            _ if c.is_control() => text.push('�'),
            _ => text.push(c),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn selected_event_is_bound_to_its_identity_and_never_renders_raw_html() {
        let url = event_body_url("a/b").unwrap();
        assert_eq!(url.path(), "/v1.0/me/events/a%2Fb");
        assert!(event_body_url("..").is_err());
        let row = |cancelled: bool, kind: &str, value: &str| EventBodyRow {
            id: "A".into(),
            is_cancelled: cancelled,
            body: Some(ItemBody {
                content_type: kind.into(),
                content: value.into(),
            }),
        };
        assert!(matches!(
            row(false, "html", "x").notes("B", |_| panic!()),
            Err(InvalidData)
        ));
        assert!(matches!(
            row(true, "html", "x").notes("A", |_| panic!()),
            Ok(EventNotes::Cancelled)
        ));
        assert!(matches!(
            row(false, "html", " ").notes("A", |_| panic!()),
            Ok(EventNotes::Empty)
        ));
        assert!(matches!(
            row(false, "html", "<p>unparsed</p>").notes("A", |_| None),
            Err(InvalidData)
        ));
        assert!(
            matches!(row(false,"text","a\u{202e}b").notes("A", |_| panic!()),Ok(EventNotes::Body(Reading::UnverifiedText(t))) if t.text.contains("[U+202E]") && t.locations.entries==[(1,2,0x202e)])
        );
    }
    use super::*;
    use serde_json::json;

    #[test]
    fn account_search_and_paging_stay_scoped() {
        assert!(valid_search(&"ř".repeat(256)));
        for invalid in [" ", "a\nb", "a\\b", "a\"b", &"ř".repeat(257)] {
            assert!(!valid_search(invalid));
            assert!(list_url("inbox", Some(invalid)).is_err());
        }
        let url = list_url("inbox", Some("škola & text")).unwrap();
        assert_eq!(url.path(), "/v1.0/me/messages");
        assert!(
            url.query_pairs()
                .any(|(k, v)| k == "$search" && v == r#""škola & text""#)
        );
        assert!(continuation(Some(url.to_string()), "inbox", Some("a")).is_ok());
        for bad in [
            "https://example.test/v1.0/me/messages?next=1",
            "https://graph.microsoft.com/v1.0/users/other/messages?next=1",
            "http://graph.microsoft.com/v1.0/me/messages?skip=1",
        ] {
            assert!(continuation(Some(bad.into()), "inbox", Some("a")).is_err());
        }
    }
    #[test]
    fn inbox_is_metadata_only_and_message_ids_stay_in_one_segment() {
        let url = folder_url("inbox").unwrap();
        assert_eq!(url.path(), "/v1.0/me/mailFolders/inbox/messages");
        let query = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(query["$top"], "50");
        assert_eq!(query["$orderby"], "receivedDateTime desc");
        assert!(
            !query["$select"]
                .split(',')
                .any(|s| matches!(s, "body" | "attachments" | "webLink"))
        );
        let url = body_url("aA/b+c-d_==").unwrap();
        assert_eq!(
            url.origin().ascii_serialization(),
            "https://graph.microsoft.com"
        );
        assert_eq!(url.path(), "/v1.0/me/messages/aA%2Fb+c-d_==");
        for id in [
            "",
            "..",
            "../sendMail",
            "a?foo",
            "a#frag",
            "%2e%2e",
            "x\r\n",
        ] {
            assert_eq!(body_url(id), Err(InvalidData));
        }
    }

    #[test]
    fn enforce_wire_limit_and_map_errors_without_error_bodies() {
        assert_eq!(read_json::<u32>(&b"123"[..], 3), Ok(123));
        assert_eq!(read_json::<u32>(&b"1234"[..], 3), Err(InvalidData));
        assert_eq!(read_json::<u32>(&b"xx"[..], 3), Err(InvalidData));
        assert_eq!(
            check_status(StatusCode::UNAUTHORIZED),
            Err(GraphError::Unauthorized)
        );
        assert_eq!(check_status(StatusCode::FORBIDDEN), Err(GraphError::Access));
        assert_eq!(
            check_status(StatusCode::TOO_MANY_REQUESTS),
            Err(GraphError::Throttled)
        );
        assert_eq!(check_status(StatusCode::FOUND), Err(GraphError::Service));
    }

    #[test]
    fn only_valid_login_and_smtp_aliases_are_used_for_reply_all() {
        let mut profile: Profile = serde_json::from_value(json!({
            "id":"123", "mail":"box@example.test", "userPrincipalName":"Login@example.test",
            "proxyAddresses":["SMTP:BOX@example.test","smtp:alias@example.test","SmTp:ALIAS@example.test",
                "sip:chat@example.test","X500:old@example.test","smtp:bad;two@example.test","smtp:", "broken"],
            "otherMails":["external@example.test"]
        })).unwrap();
        let primary = profile
            .verify(Identity::Login("login@example.test"))
            .unwrap();
        assert_eq!(
            profile.reply_aliases(&primary),
            ["alias@example.test", "login@example.test"]
        );
        assert_eq!(
            profile.verify(Identity::Login("alias@example.test")),
            Err(GraphError::WrongAccount)
        );
        profile.proxy_addresses = None;
        profile.user_principal_name = Some("guest#EXT#@example.test".into());
        assert!(profile.reply_aliases(&primary).is_empty());
    }

    #[test]
    fn profile_comes_from_graph_and_missing_mail_uses_upn() {
        let profile: Profile = serde_json::from_value(json!({
            "id": "123", "mail": null, "userPrincipalName": "box@example.test"
        }))
        .unwrap();
        assert_eq!(
            profile.verify(Identity::Login("BOX@example.test")).unwrap(),
            "box@example.test"
        );
        assert_eq!(
            profile.verify(Identity::Login("other@example.test")),
            Err(GraphError::WrongAccount)
        );
        let other = Profile {
            mail: Some("other@example.test".into()),
            ..profile
        };
        assert_eq!(
            other.verify(Identity::Login("BOX@example.test")).unwrap(),
            "other@example.test"
        );
        assert_eq!(
            other.verify(Identity::Login("other@example.test")).unwrap(),
            "other@example.test"
        );
        assert!(
            other
                .verify(Identity::Primary("box@example.test", None))
                .is_err()
        );
        assert!(
            other
                .verify(Identity::Primary("other@example.test", Some("456")))
                .is_err()
        );
        assert!(
            other
                .verify(Identity::Primary("other@example.test", Some("123")))
                .is_ok()
        );
    }

    #[test]
    fn address_keeps_identifier_markers_even_for_ordinary_joined_text() {
        let recipient: Recipient =
            serde_json::from_value(json!({"emailAddress":{"address":"👩‍💻@example.test"}})).unwrap();
        assert_eq!(recipient.address(), "👩[U+200D]💻@example.test");
        assert_eq!(display_text("👩‍💻"), "👩‍💻");
    }

    #[test]
    fn message_keeps_all_reply_addresses_and_exposes_direction_controls() {
        let row: MailRow = serde_json::from_value(json!({
            "id": "AAa", "subject": null,
            "from": {"emailAddress": {"name": "Jana\r\nOd", "address": "a\u{202e}@example.test"}},
            "sender":{"emailAddress":{"address":"agent@example.test"}},
            "toRecipients":[{"emailAddress":{"address":"to@example.test"}}],
            "ccRecipients":[{"emailAddress":{"address":"cc\u{200b}@example.test"}}],
            "replyTo": [
                {"emailAddress": {"address": "b@example.test"}},
                {"emailAddress": {"address": "c@example.test"}}
            ],
            "receivedDateTime": "2026-11-02T03:04:05.1234567Z",
            "bodyPreview": "první\r\ndruhý", "isRead": false, "isReadReceiptRequested": true, "hasAttachments": true
        }))
        .unwrap();
        let m = row.message(Local::now().date_naive()).unwrap();
        assert_eq!(m.name, "Jana Od");
        assert_eq!(m.read_receipt_requested, Some(true));
        assert_eq!(m.from, "a[U+202E]@example.test");
        assert_eq!(m.reply_to, ["b@example.test", "c@example.test"]);
        assert_eq!(m.sender, "agent@example.test");
        assert_eq!(m.to_recipients, ["to@example.test"]);
        assert_eq!(m.cc_recipients, ["cc[U+200B]@example.test"]);
        for url in [
            folder_url("inbox").unwrap(),
            list_url("inbox", Some("find")).unwrap(),
        ] {
            let fields = url.query_pairs().find(|(k, _)| k == "$select").unwrap().1;
            for name in [
                "toRecipients",
                "ccRecipients",
                "sender",
                "replyTo",
                "isReadReceiptRequested",
            ] {
                assert!(fields.split(',').any(|f| f == name));
            }
            assert!(!fields.contains("bccRecipients"));
        }
        assert!(m.subject.is_empty());
        assert!(m.preview.is_empty());
        assert!(m.unread && m.attachment);
    }

    #[test]
    fn read_receipt_is_independent_of_delivery_and_read_status() {
        let mut data = serde_json::json!({"id":"a","receivedDateTime":"2026-11-02T03:04:05Z",
            "isRead":true,"isDeliveryReceiptRequested":true,"hasAttachments":false});
        for expected in [None, Some(false), Some(true)] {
            if let Some(value) = expected {
                data["isReadReceiptRequested"] = value.into();
            }
            let m = serde_json::from_value::<MailRow>(data.clone())
                .unwrap()
                .message(Local::now().date_naive())
                .unwrap();
            assert!(!m.unread);
            assert_eq!(m.read_receipt_requested, expected);
        }
    }

    #[test]
    fn strict_plain_text_and_case_sensitive_body_id() {
        let accept = |kind: &str, id: &str, text: &str| {
            let row = BodyRow {
                id: id.into(),
                body: ItemBody {
                    content_type: kind.into(),
                    content: text.into(),
                },
            };
            row.plain_text("Aa").map(|p| p.text)
        };
        assert_eq!(accept("Text", "Aa", "a\r\nb\tc"), Ok("a\nb\tc".into()));
        assert_eq!(
            accept(
                "Text",
                "Aa",
                "po\u{200b}sta@example.test doklad\u{202e}.pdf A\u{e0041}\u{e0042}\u{e007f}B"
            ),
            Ok(
                "po[U+200B]sta@example.test doklad[U+202E].pdf A[U+E0041][U+E0042][U+E007F]B"
                    .into()
            )
        );
        let legitimate = "Čeština سلام می‌روم 👨‍👩‍👧‍👦";
        assert_eq!(accept("Text", "Aa", legitimate), Ok(legitimate.into()));
        assert_eq!(accept("html", "Aa", "<img>"), Err(InvalidData));
        assert_eq!(accept("text", "aa", "data"), Err(InvalidData));
        assert_eq!(accept("text", "Aa", &"X".repeat(MIB + 1)), Err(InvalidData));
    }

    #[test]
    fn calendar_uses_seven_local_dates_across_dst() {
        let start = NaiveDate::from_ymd_opt(2026, 3, 26).unwrap();
        let url = calendar_url(start).unwrap();
        let query = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            query["startDateTime"],
            midnight(start).unwrap().to_rfc3339()
        );
        let until = NaiveDate::from_ymd_opt(2026, 4, 2).unwrap();
        assert_eq!(query["endDateTime"], midnight(until).unwrap().to_rfc3339());
        let timed = CalendarTime {
            date_time: "2026-03-29T04:30:00.0000000".into(),
            time_zone: "UTC".into(),
        };
        assert_eq!(
            timed.local(false).unwrap().naive_utc().to_string(),
            "2026-03-29 04:30:00"
        );
    }

    #[test]
    fn calendar_preserves_response_and_zone_metadata_without_changing_instants() {
        use crate::model::Attendance;
        let url = calendar_url(NaiveDate::from_ymd_opt(2026, 10, 25).unwrap()).unwrap();
        let select = url.query_pairs().find(|(k, _)| k == "$select").unwrap().1;
        for field in [
            "responseStatus",
            "isOrganizer",
            "originalStartTimeZone",
            "originalEndTimeZone",
        ] {
            assert!(select.split(',').any(|name| name == field));
        }
        for (response, organizer, expected) in [
            ("accepted", false, Attendance::Accepted),
            ("tentativelyAccepted", false, Attendance::Tentative),
            ("declined", false, Attendance::Declined),
            ("notResponded", false, Attendance::Pending),
            ("organizer", false, Attendance::Organizer),
            ("none", true, Attendance::Organizer),
            ("none", false, Attendance::Unknown),
            ("newValue", false, Attendance::Unknown),
        ] {
            let row: EventRow = serde_json::from_value(json!({
                "id":"a","subject":"Update","isCancelled":false,"isAllDay":false,
                "start":{"dateTime":"2026-10-25T00:30:00","timeZone":"UTC"},
                "end":{"dateTime":"2026-10-25T01:30:00","timeZone":"UTC"},
                "responseStatus":{"response":response},"isOrganizer":organizer,
                "originalStartTimeZone":"Pacific Standard Time",
                "originalEndTimeZone":"Eastern\u{202e} Standard Time"
            }))
            .unwrap();
            let event = row.event().unwrap();
            assert_eq!(event.attendance, expected);
            assert_eq!(
                event.original_start_zone.as_deref(),
                Some("Pacific Standard Time")
            );
            assert_eq!(
                event.original_end_zone.as_deref(),
                Some("Eastern[U+202E] Standard Time")
            );
            assert_eq!((event.end - event.start).num_minutes(), 60);
        }
        assert!(original_zone(Some(" ".into())).is_none());
        assert!(original_zone(Some("x".repeat(129))).is_none());
    }

    fn week_row(id: &str, hour: u8, cancelled: bool) -> EventRow {
        serde_json::from_value(json!({
            "id": id, "isCancelled": cancelled, "isAllDay": false,
            "start": {"dateTime":format!("2026-03-30T{hour:02}:00:00"),"timeZone":"UTC"},
            "end": {"dateTime":format!("2026-03-30T{hour:02}:30:00"),"timeZone":"UTC"}
        }))
        .unwrap()
    }

    #[test]
    fn week_follows_opaque_pages_and_merges_occurrences_by_id() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 26).unwrap();
        let base = calendar_url(day).unwrap();
        let second = base.join("?$skiptoken=a%2Bb%2Fc%3D&$top=25").unwrap();
        let last = base.join("?$skiptoken=last").unwrap();
        let mut pages = [
            (
                base,
                Page {
                    value: vec![
                        week_row("A", 9, false),
                        week_row("a", 10, false),
                        week_row("B", 8, false),
                        week_row("C", 11, true),
                    ],
                    next_link: Some(second.to_string()),
                },
            ),
            (
                second,
                Page {
                    value: vec![],
                    next_link: Some(last.to_string()),
                },
            ),
            (
                last,
                Page {
                    value: vec![
                        week_row("A", 12, false),
                        week_row("B", 8, true),
                        week_row("C", 11, false),
                        week_row("D", 10, false),
                    ],
                    next_link: None,
                },
            ),
        ]
        .into_iter();
        let result = calendar_week(day, |url| {
            let (expected, page) = pages.next().unwrap();
            assert_eq!(url.as_str(), expected.as_str());
            Ok(page)
        })
        .unwrap();
        assert!(pages.next().is_none());
        assert_eq!(
            result.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["D", "a", "A"]
        );
        assert_eq!((result[2].start - result[1].start).num_hours(), 2);
    }

    #[test]
    fn week_rejects_untrusted_or_repeated_links_before_request() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 26).unwrap();
        let base = calendar_url(day).unwrap();
        for link in [
            "http://graph.microsoft.com/v1.0/me/calendar/calendarView?x",
            "https://graph.microsoft.com/v1.0/me/messages?x",
            "https://graph.microsoft.com/v1.0/users/another/calendar/calendarView?x",
            "https://user@graph.microsoft.com/v1.0/me/calendar/calendarView?x",
            "https://graph.microsoft.com/v1.0/me/calendar/calendarView?x#other",
            "https://graph.microsoft.com/v1.0/me/calendar/calendarView?",
            base.as_str(),
        ] {
            let mut calls = 0;
            let result = calendar_week(day, |_| {
                calls += 1;
                Ok(Page {
                    value: vec![week_row("A", 8, false)],
                    next_link: Some(link.into()),
                })
            });
            assert!(matches!(result, Err(InvalidData)));
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn week_does_not_publish_partial_results_or_follow_unbounded_pages() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 26).unwrap();
        let base = calendar_url(day).unwrap();
        for error in [
            GraphError::Access,
            GraphError::Throttled,
            GraphError::Network,
        ] {
            let result = calendar_week(day, |url| {
                if url != base {
                    return Err(error);
                }
                Ok(Page {
                    value: vec![week_row("A", 8, false)],
                    next_link: Some(base.join("?p=2").unwrap().into()),
                })
            });
            assert_eq!(result.err(), Some(error));
        }
        for size in [0, EVENT_PAGE_SIZE, EVENT_PAGE_SIZE + 1] {
            let mut calls = 0;
            let result = calendar_week(day, |_| {
                calls += 1;
                Ok(Page {
                    value: (0..size).map(|_| week_row("A", 8, true)).collect(),
                    next_link: Some(base.join(&format!("?p={calls}")).unwrap().into()),
                })
            });
            assert!(matches!(result, Err(InvalidData)));
            assert_eq!(
                calls,
                match size {
                    0 => MAX_WEEK_PAGES,
                    EVENT_PAGE_SIZE => MAX_WEEK_ROWS / EVENT_PAGE_SIZE + 1,
                    _ => 1,
                }
            );
        }
    }

    #[test]
    fn week_can_include_more_than_one_thousand_occurrences() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 26).unwrap();
        let base = calendar_url(day).unwrap();
        let events = calendar_week(day, |url| {
            if url == base {
                Ok(Page {
                    value: (0..EVENT_PAGE_SIZE)
                        .map(|i| week_row(&i.to_string(), 9, false))
                        .collect(),
                    next_link: Some(base.join("?p=2").unwrap().into()),
                })
            } else {
                Ok(Page {
                    value: vec![week_row("early", 8, false)],
                    next_link: None,
                })
            }
        })
        .unwrap();
        assert_eq!(events.len(), EVENT_PAGE_SIZE + 1);
        assert_eq!(events[0].id, "early");
    }

    #[test]
    fn agenda_preserves_all_day_dates_and_omits_cancellations() {
        let event = |id: &str, cancelled: bool| {
            json!({
                "id": id, "subject": "Událost", "isCancelled": cancelled, "isAllDay": true,
                "start": {"dateTime":"2026-03-29T00:00:00.0000000","timeZone":"UTC"},
                "end": {"dateTime":"2026-03-30T00:00:00.0000000","timeZone":"UTC"}
            })
        };
        let page: Page<EventRow> = serde_json::from_value(json!({
            "value":[event("a",true),event("b",false)]
        }))
        .unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 3, 29).unwrap();
        let mut pages = [page].into_iter();
        let events = calendar_week(day, |_| Ok(pages.next().unwrap())).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, "b");
        assert_eq!(events[0].attendance, crate::model::Attendance::Unknown);
        assert!(events[0].original_start_zone.is_none());
        assert_eq!(events[0].start.date_naive().to_string(), "2026-03-29");
        assert_eq!(events[0].end.date_naive().to_string(), "2026-03-30");
        let partial: Page<EventRow> = serde_json::from_value(json!({
            "@odata.nextLink": "https://example.test/", "value": []
        }))
        .unwrap();
        let mut pages = [partial].into_iter();
        assert!(matches!(
            calendar_week(day, |_| Ok(pages.next().unwrap())),
            Err(InvalidData)
        ));
    }
}
