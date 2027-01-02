//! Read-only read access. Only the explicit self-test uses local data.
use crate::auth::{self, AuthError};
use crate::graph::{self, Event, GraphError, Message, Snapshot};
use crate::mailbox::Folder;
use crate::options::Options;
use chrono::{Duration, Local};
use std::sync::Arc;
use zeroize::Zeroizing;

// Public Entra application identifier. No client secret, tenant credentials or mailbox.
pub const CLIENT_ID: &str = "b976f5ff-c9c8-4516-90a4-c5c8f542fd56";

pub fn valid_address(value: &str) -> bool {
    let Some((name, domain)) = value.split_once('@') else {
        return false;
    };
    value.len() <= 254
        && !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-'".contains(&b))
        && domain.contains('.')
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

pub fn valid_delivery_address(value: &str) -> bool {
    valid_address(value)
        && value
            .split_once('@')
            .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case("outlook.com"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Login(AuthError),
    Read(GraphError),
    Address,
    Bridge(crate::bridge::Error),
    Storage,
}

#[derive(Clone)]
enum Source {
    Local,
    Proton(Arc<crate::bridge::Bridge>, crate::bridge::Page),
    Graph(Arc<ReadSession>),
}

struct ReadSession {
    current: std::sync::Mutex<Arc<Zeroizing<String>>>,
    remembered: Option<Options>,
}

impl ReadSession {
    fn get<T>(
        &self,
        account: &Snapshot,
        request: impl Fn(&str) -> Result<T, GraphError>,
    ) -> Result<T, GraphError> {
        self.with_renewal(request, |options| {
            #[cfg(not(windows))]
            {
                let _ = (options, account);
                Err(GraphError::Access)
            }
            #[cfg(windows)]
            {
                let (address, id, saved) = crate::credentials::load(options)
                    .map_err(|_| GraphError::Access)?
                    .ok_or(GraphError::Access)?;
                if !address.eq_ignore_ascii_case(&account.address)
                    || id.as_ref().is_some_and(|id| id != &account.id)
                {
                    return Err(GraphError::Access);
                }
                let grant = auth::renew(&saved).map_err(|e| match e {
                    AuthError::Network => GraphError::Network,
                    _ => GraphError::Access,
                })?;
                graph::verify_renewed(&grant.access, &address, &account.id)?;
                crate::credentials::rotate(
                    options,
                    &address,
                    &account.id,
                    &saved,
                    grant.refresh.as_ref().map(|r| r.as_str()),
                )
                .map_err(|_| GraphError::Access)?;
                Ok(grant.access)
            }
        })
    }

    // Only used for idempotent reads. Concurrent workers that observed the
    // same rejected grant share one renewal and each retry at most once.
    fn with_renewal<T>(
        &self,
        request: impl Fn(&str) -> Result<T, GraphError>,
        renew: impl FnOnce(Options) -> Result<Zeroizing<String>, GraphError>,
    ) -> Result<T, GraphError> {
        let current = || self.current.lock().map_err(|_| GraphError::Access);
        let used = current()?.clone();
        match request(&used) {
            Err(GraphError::Unauthorized) => {}
            result => return result,
        }
        let options = self
            .remembered
            .filter(|o| !o.delivery && !o.offline_test && o.fixture.is_none())
            .ok_or(GraphError::Access)?;
        let renewed = {
            let mut active = current()?;
            if Arc::ptr_eq(&active, &used) {
                *active = Arc::new(renew(options).map_err(Self::denied)?);
            }
            active.clone()
        };
        request(&renewed).map_err(Self::denied)
    }
    fn denied(error: GraphError) -> GraphError {
        match error {
            GraphError::Unauthorized | GraphError::WrongAccount => GraphError::Access,
            other => other,
        }
    }
}

#[derive(Clone)]
pub struct Account {
    source: Source,
    pub folder: Folder,
    pub other: Option<graph::folders::Entry>,
    pub(crate) next: Option<url::Url>,
    pub(crate) search: Option<String>,
    pub data: Arc<Snapshot>,
    pub calendar_issue: Option<GraphError>,
    pub(crate) report: Option<graph::delivery::Report>,
    #[cfg(windows)]
    pub(crate) verdicts: Option<Arc<crate::verdict::Store>>,
}

#[cfg(windows)]
const TEST_ADDRESS: &str = "petr-mail-fixture@outlook.com";

impl Account {
    #[cfg(windows)]
    pub(crate) fn with_verdicts(mut self, current: impl FnOnce() -> bool) -> Self {
        if self.is_live() && crate::ui::minilm::enabled() {
            use crate::verdict::{Provider, Store};
            let provider = if self.is_proton() {
                Provider::Proton
            } else {
                Provider::Microsoft
            };
            self.verdicts = Store::open(provider, &self.data.id, current).map(Arc::new);
        }
        self
    }

    #[cfg(windows)]
    fn with_graph_verdicts(self, options: Options) -> Self {
        let identity = self.data.clone();
        self.with_verdicts(|| {
            crate::credentials::load(options).is_ok_and(|record| {
                record.is_some_and(|(_, id, _)| id.as_deref() == Some(&identity.id))
            })
        })
    }

    #[cfg(windows)]
    pub(crate) fn arrivals(&self, baseline: bool) -> Result<Vec<graph::Arrival>, GraphError> {
        match &self.source {
            Source::Proton(..) => Err(GraphError::MailboxUnavailable),
            Source::Graph(session) => session.get(&self.data, graph::arrivals),
            Source::Local => Ok(vec![graph::Arrival {
                id: if baseline { "A" } else { "B" }.into(),
                received: chrono::DateTime::from_timestamp(if baseline { 1 } else { 2 }, 0)
                    .ok_or(GraphError::InvalidData)?,
            }]),
        }
    }

    #[cfg(windows)]
    pub(crate) fn resume_draft(&self, index: usize) -> Result<graph::drafts::Resume, GraphError> {
        if self.folder != Folder::Drafts || self.search.is_some() || self.other.is_some() {
            return Err(GraphError::InvalidData);
        }
        let id = &self
            .data
            .messages
            .get(index)
            .ok_or(GraphError::InvalidData)?
            .id;
        match &self.source {
            Source::Graph(session) => session.get(&self.data, |token| {
                graph::drafts::resume(token, id, &self.data.address)
            }),
            Source::Proton(..) => Err(GraphError::MailboxUnavailable),
            Source::Local => graph::drafts::sample(id).ok_or(GraphError::InvalidData),
        }
    }

    pub fn is_live(&self) -> bool {
        !matches!(self.source, Source::Local)
    }

    pub fn send_bridge(
        &self,
        message: &crate::bridge::Outgoing,
    ) -> Result<(), crate::bridge::Error> {
        let Source::Proton(bridge, _) = &self.source else {
            return Err(crate::bridge::Error::Configuration);
        };
        bridge.send(message)
    }
    pub(crate) fn bridge_senders(&self) -> Option<impl Iterator<Item = &str>> {
        let Source::Proton(bridge, _) = &self.source else {
            return None;
        };
        Some(bridge.config.senders())
    }
    pub(crate) fn bridge_reply_sender(&self, original: &crate::model::Message) -> Option<&str> {
        let Source::Proton(bridge, _) = &self.source else {
            return None;
        };
        if self.folder == Folder::Sent && !bridge.config.aliases.is_empty() {
            return bridge
                .config
                .senders()
                .find(|s| s.eq_ignore_ascii_case(&original.from));
        }
        bridge
            .config
            .reply_sender(&original.to_recipients, &original.cc_recipients)
    }

    #[cfg(windows)]
    pub(crate) fn bridge_profile(&self) -> Option<&crate::bridge::Profile> {
        match &self.source {
            Source::Proton(bridge, _) => Some(&bridge.config.profile),
            _ => None,
        }
    }

    pub fn is_proton(&self) -> bool {
        matches!(self.source, Source::Proton(..))
    }
    pub fn has_more(&self) -> bool {
        match &self.source {
            Source::Proton(_, page) => page.has_more(),
            _ => self.next.is_some(),
        }
    }

    pub fn proton(bridge: crate::bridge::Bridge, id: String) -> Result<Self, Failure> {
        let (page, messages) = bridge
            .page(Folder::Inbox, None, None, None)
            .map_err(Failure::Bridge)?;
        let data = Snapshot {
            id: format!("proton-{id}"),
            address: bridge.address().to_owned(),
            reply_aliases: bridge.config.aliases.clone(),
            messages,
            events: vec![],
        };
        Ok(Self {
            folder: Folder::Inbox,
            other: None,
            source: Source::Proton(Arc::new(bridge), page),
            next: None,
            search: None,
            data: Arc::new(data),
            calendar_issue: None,
            report: None,
            #[cfg(windows)]
            verdicts: None,
        })
    }
    pub fn connect(options: Options, address: &str, remember: bool) -> Result<Self, Failure> {
        if options.delivery {
            if options.offline_test
                || options.fixture.is_some()
                || remember
                || !valid_delivery_address(address)
            {
                return Err(Failure::Address);
            }
            let grant = auth::delivery_sign_in().map_err(Failure::Login)?;
            let token = Arc::new(grant.access);
            let mut account =
                Self::read(token.clone(), graph::Identity::Primary(address, None), None)
                    .map_err(Failure::Read)?;
            let report = graph::delivery::send(&token, address).map_err(Failure::Read)?;
            // Never repeat writes if a subsequent read fails.
            for delay in [2, 4, 6] {
                std::thread::sleep(std::time::Duration::from_secs(delay));
                let Ok(updated) = account.refresh() else {
                    break;
                };
                account = updated;
                if account
                    .data
                    .messages
                    .iter()
                    .filter(|m| m.subject.contains(&report.tag))
                    .count()
                    >= 2
                    && account
                        .data
                        .events
                        .iter()
                        .any(|e| e.subject.contains(&report.tag))
                {
                    break;
                }
            }
            account.report = Some(report);
            return Ok(account);
        }
        let (account, refresh) = if options.offline_test {
            if options.session_test.is_none() {
                return Ok(Self::fixture());
            }
            (
                Self::fixture(),
                Some(Zeroizing::new("synthetic-v1".to_owned())),
            )
        } else {
            if !valid_address(address) {
                return Err(Failure::Address);
            }
            let grant = auth::sign_in(CLIENT_ID, remember).map_err(Failure::Login)?;
            let account = Self::read(
                Arc::new(grant.access),
                graph::Identity::Login(address),
                remember.then_some(options),
            )
            .map_err(Failure::Read)?;
            (account, grant.refresh)
        };
        #[cfg(not(windows))]
        let _ = refresh;
        #[cfg(windows)]
        if remember {
            let refresh = refresh.ok_or(Failure::Storage)?;
            let owner = if options.offline_test {
                TEST_ADDRESS
            } else {
                &account.data.address
            };
            crate::credentials::save(options, owner, &account.data.id, &refresh)?;
            return Ok(account.with_graph_verdicts(options));
        }
        Ok(account)
    }

    #[cfg(windows)]
    pub(crate) fn restore(options: Options) -> Result<Option<Self>, Failure> {
        let Some((address, id, saved)) = crate::credentials::load(options)? else {
            return Ok(None);
        };
        let (account, rotated) = if options.offline_test {
            if address != TEST_ADDRESS || !matches!(saved.as_str(), "synthetic-v1" | "synthetic-v2")
            {
                return Err(Failure::Storage);
            }
            (
                Self::fixture(),
                Some(Zeroizing::new("synthetic-v2".to_owned())),
            )
        } else {
            let grant = auth::renew(&saved).map_err(Failure::Login)?;
            // Graph verifies the stored address before fetching mail or calendar data.
            let account = Self::read(
                Arc::new(grant.access),
                graph::Identity::Primary(&address, id.as_deref()),
                Some(options),
            )
            .map_err(Failure::Read)?;
            (account, grant.refresh)
        };
        crate::credentials::rotate(
            options,
            &address,
            &account.data.id,
            &saved,
            rotated.as_ref().map(|r| r.as_str()),
        )?;
        Ok(Some(account.with_graph_verdicts(options)))
    }

    fn read(
        token: Arc<Zeroizing<String>>,
        expected: graph::Identity<'_>,
        remembered: Option<Options>,
    ) -> Result<Self, GraphError> {
        let graph::FolderData {
            snapshot: data,
            issue: calendar_issue,
            next,
        } = graph::fetch_folder(&token, expected, "inbox", None)?;
        Ok(Self {
            folder: Folder::Inbox,
            other: None,
            source: Source::Graph(Arc::new(ReadSession {
                current: std::sync::Mutex::new(token),
                remembered,
            })),
            next,
            search: None,
            data: Arc::new(data),
            calendar_issue,
            report: None,
            #[cfg(windows)]
            verdicts: None,
        })
    }

    pub fn refresh(&self) -> Result<Self, Failure> {
        self.load_list(self.folder, self.search.clone())
    }

    pub fn open_folder(&self, folder: Folder) -> Result<Self, Failure> {
        // The isolated --self-test mailbox has one deliberately unavailable
        // folder so the UI can exercise a failed navigation without a server.
        if matches!(self.source, Source::Local) && folder == Folder::Junk {
            return Err(Failure::Read(GraphError::Network));
        }
        self.load_list(folder, None)
    }
    pub fn browse(
        &self,
        parent: Option<graph::folders::Entry>,
        next: Option<&url::Url>,
    ) -> Result<graph::folders::Directory, Failure> {
        match &self.source {
            Source::Graph(session) => session.get(&self.data, |token| {
                graph::folders::read(token, parent.clone(), next)
            }),
            Source::Local => {
                let nested = parent.is_some();
                let entry = graph::folders::Entry {
                    id: if nested { "fixture2" } else { "fixture1" }.into(),
                    display_name: if nested { "2026" } else { "Studio" }.into(),
                    child_folder_count: usize::from(!nested),
                    unread_item_count: 0,
                };
                graph::folders::directory(parent, vec![entry], None)
            }
            Source::Proton(bridge, _) => {
                let entries = bridge.folders().map_err(Failure::Bridge)?;
                return Ok(graph::folders::Directory {
                    entries,
                    parent: None,
                    next: None,
                });
            }
        }
        .map_err(Failure::Read)
    }
    pub fn open_other(&self, entry: graph::folders::Entry) -> Result<Self, Failure> {
        let mut selected = self.clone();
        selected.other = Some(entry);
        selected.load_list(Folder::Other, None)
    }
    pub fn search_mail(&self, term: String) -> Result<Self, Failure> {
        let term = term.trim();
        self.load_list(self.folder, (!term.is_empty()).then(|| term.to_owned()))
    }
    #[cfg(windows)]
    pub(crate) fn discard_bridge_page(&mut self) {
        if let Source::Proton(_, page) = &mut self.source {
            page.invalidate();
            Arc::make_mut(&mut self.data).messages.clear();
        }
    }

    pub fn more(&self) -> Result<Self, Failure> {
        if let Source::Proton(bridge, page) = &self.source {
            let (page, rows) = bridge
                .page(
                    self.folder,
                    self.other.as_ref(),
                    self.search.as_deref(),
                    Some(page),
                )
                .map_err(Failure::Bridge)?;
            let mut result = self.clone();
            result.source = Source::Proton(bridge.clone(), page);
            Arc::make_mut(&mut result.data).messages.extend(rows);
            return Ok(result);
        }
        let (Source::Graph(token), Some(next)) = (&self.source, &self.next) else {
            return Err(Failure::Read(GraphError::InvalidData));
        };
        let key = graph::folder_key(self.folder, self.other.as_ref().map(|f| f.id.as_str()))
            .map_err(Failure::Read)?;
        let (rows, next) = token
            .get(&self.data, |token| {
                graph::more_messages(token, next, key, self.search.as_deref())
            })
            .map_err(Failure::Read)?;
        let mut result = self.clone();
        let data = Arc::make_mut(&mut result.data);
        let mut ids = data
            .messages
            .iter()
            .map(|m| m.id.clone())
            .collect::<std::collections::HashSet<_>>();
        data.messages
            .extend(rows.into_iter().filter(|row| ids.insert(row.id.clone())));
        result.next = if self.search.is_some() && data.messages.len() >= 1000 {
            data.messages.truncate(1000);
            None
        } else {
            next
        };
        Ok(result)
    }
    fn load_list(&self, folder: Folder, search: Option<String>) -> Result<Self, Failure> {
        if let Source::Proton(bridge, _) = &self.source {
            let other = if folder == Folder::Other {
                self.other.clone()
            } else {
                None
            };
            let (page, messages) = bridge
                .page(folder, other.as_ref(), search.as_deref(), None)
                .map_err(Failure::Bridge)?;
            let mut data = self.data.clone();
            Arc::make_mut(&mut data).messages = messages;
            return Ok(Self {
                source: Source::Proton(bridge.clone(), page),
                folder,
                other,
                data,
                search,
                ..self.clone()
            });
        }
        let other = if folder == Folder::Other {
            self.other.clone()
        } else {
            None
        };
        let key = graph::folder_key(folder, other.as_ref().map(|f| f.id.as_str()))
            .map_err(Failure::Read)?;
        match &self.source {
            Source::Local => {
                let mut a = Self::fixture();
                if folder == Folder::Drafts {
                    let messages = &mut Arc::make_mut(&mut a.data).messages;
                    messages.truncate(1);
                    if let Some(first) = messages.first_mut() {
                        first.id = "fixture-resumed".into();
                        first.subject = "SAMPLE".into();
                        first.attachment = false;
                    }
                } else if folder != Folder::Inbox {
                    Arc::make_mut(&mut a.data).messages.clear();
                }
                a.folder = folder;
                a.other = other;
                Ok(a)
            }
            Source::Proton(..) => unreachable!(),
            Source::Graph(token) => {
                let graph::FolderData {
                    snapshot: data,
                    issue: calendar_issue,
                    next,
                } = token
                    .get(&self.data, |token| {
                        graph::fetch_folder(
                            token,
                            graph::Identity::Primary(&self.data.address, Some(&self.data.id)),
                            key,
                            search.as_deref(),
                        )
                    })
                    .map_err(Failure::Read)?;
                let updated = Self {
                    data: Arc::new(data),
                    folder,
                    other,
                    calendar_issue,
                    next,
                    search,
                    ..self.clone()
                };
                if updated.data.id != self.data.id {
                    return Err(Failure::Read(GraphError::WrongAccount));
                }

                Ok(updated)
            }
        }
    }

    #[cfg(windows)]
    pub(crate) fn read_period(&self, first: chrono::NaiveDate) -> Result<Vec<Event>, GraphError> {
        match &self.source {
            Source::Graph(session) => {
                session.get(&self.data, |token| graph::read_period(token, first))
            }
            Source::Proton(..) => Err(GraphError::MailboxUnavailable),
            Source::Local => Ok(self.data.events.clone()),
        }
    }
    #[cfg(windows)]
    pub(crate) fn event_notes(
        &self,
        id: &str,
        lang: crate::language::Language,
    ) -> Result<graph::EventNotes, GraphError> {
        if !self.data.events.iter().any(|e| e.id == id) {
            return Err(GraphError::InvalidData);
        }
        match &self.source {
            Source::Proton(..)=>Err(GraphError::MailboxUnavailable),
            Source::Graph(session) => session.get(&self.data,|token|graph::event_notes(token,id,lang)),
            Source::Local => crate::isolated::read(
                "<h2>Program</h2><p>AGENDA-START <b>10:15</b></p><p style='color:white;background-color:white'>PRIVATE-EVENT</p><p><a href='https://example.org/details'>Agenda</a></p><img src='https://example.org/banner.png' alt='Banner'><p>AGENDA-END</p>".into(),lang)
                .map(graph::Reading::Document).map(graph::EventNotes::Body).ok_or(GraphError::InvalidData),
        }
    }

    #[cfg(windows)]
    pub(crate) fn reading(
        &self,
        index: usize,
        lang: crate::language::Language,
    ) -> Result<graph::Reading, Failure> {
        let row = self
            .data
            .messages
            .get(index)
            .ok_or(Failure::Read(GraphError::InvalidData))?;
        match &self.source{
            Source::Proton(bridge,page)=>{
                let html=bridge.html(page,&row.id).map_err(Failure::Bridge)?;
                crate::isolated::read(html,lang).map(graph::Reading::Document).ok_or(GraphError::InvalidData)
            }
            Source::Graph(session)=>session.get(&self.data,|token|graph::reading(token,&row.id,lang)),
            Source::Local if index==1=>self.body(index).map(|body|graph::Reading::UnverifiedText(body.as_str().into())),
            Source::Local=>crate::isolated::read(concat!("<table role='presentation'><tr><td align='center' style='font-size:28px'>Pilot · 123</td></tr></table><p>Čtení <b>HTML</b> · This is an isolated reader test.</p><p>SECOND-PARAGRAPH <i>příliš žluťoučký</i> END-PASSAGE</p><p hidden>PRIVATE-A&#x202e;X</p><p style='opacity:0'>PRIVATE-B</p>",include_str!("../fixtures/white-links.html"),"<form><input type='password'><input autocomplete='one-time-code'></form><blockquote><p>QUOTE-A</p><p>QUOTE-B</p></blockquote><table><tr><th>Plan</th><th>Count</th></tr><tr><td>June</td><td>12</td></tr></table><p>KONEC-HTML</p><img src='cid:sample@local' alt='Pilot CID'>" ).into(),lang).map(graph::Reading::Document).map_or_else(||self.body(index).map(|body|graph::Reading::UnverifiedText(body.as_str().into())),Ok),
        }.map_err(Failure::Read)
    }

    #[cfg(windows)]
    pub(crate) fn pictures(
        &self,
        index: usize,
        ids: &[String],
    ) -> Result<graph::images::Pictures, GraphError> {
        let row = self
            .data
            .messages
            .get(index)
            .ok_or(GraphError::InvalidData)?;
        match &self.source {
            Source::Graph(session) => session.get(&self.data, |token| {
                graph::images::fetch(token, &row.id, ids)
            }),
            Source::Local if index == 0 && ids == ["sample@local"] => {
                let image = crate::isolated::picture(
                    crate::inline::PNG,
                    crate::inline::sample(),
                    crate::inline::TOTAL,
                )
                .ok_or(GraphError::InvalidData)?;
                Ok([(ids[0].clone(), image)].into())
            }
            _ => Err(GraphError::InvalidData),
        }
    }
    pub fn attachments(&self, index: usize) -> Result<graph::attachments::List, GraphError> {
        let row = self
            .data
            .messages
            .get(index)
            .filter(|m| m.attachment)
            .ok_or(GraphError::InvalidData)?;
        match &self.source {
            Source::Graph(session) => {
                session.get(&self.data, |token| graph::attachments::list(token, &row.id))
            }
            Source::Proton(_, page) => page
                .attachments(&row.id)
                .map_err(|_| GraphError::InvalidData),
            Source::Local => graph::attachments::sample(false),
        }
    }

    pub fn body(&self, index: usize) -> Result<String, GraphError> {
        let row = self
            .data
            .messages
            .get(index)
            .ok_or(GraphError::InvalidData)?;
        match &self.source {
            Source::Proton(..) => Err(GraphError::MailboxUnavailable),
            Source::Local if index == 1 => Ok("PLAIN-FALLBACK a\u{200b}b END-PLAIN".into()),
            Source::Local => Ok("Pilot · 123\nPlain text only. <b>Test</b>".into()),
            Source::Graph(session) => session.get(&self.data, |token| graph::body(token, &row.id)),
        }
    }

    fn fixture() -> Self {
        let day = Local::now().date_naive();
        let address = "pilot@example.test".to_owned();
        let mut data = Snapshot {
            id: "local".into(),
            address: address.clone(),
            reply_aliases: vec!["alias@example.test".into(), "login@example.test".into()],
            messages: vec![Message {
                id: "A".into(),
                subject: "Pilot · 123".into(),
                name: "Alex".into(),
                from: address.clone(),
                sender: String::new(),
                reply_to: Vec::new(),
                to_recipients: vec![address.clone()],
                cc_recipients: Vec::new(),
                time: "09:15".into(),
                preview: "Plain text only.".into(),
                unread: true,
                read_receipt_requested: Some(false),
                attachment: true,
            }],
            events: [
                (540, 30, "Demo · 09"),
                (690, 60, "Demo · 11:30"),
                (735, 30, "Demo · 12:15"),
                (1260, 30, "Demo · 21"),
                (1320, 120, "Demo · Midnight"),
                (1410, 60, "Demo · Overnight"),
            ]
            .into_iter()
            .filter_map(|(minute, length, title)| {
                let start = day
                    .and_hms_opt(minute / 60, minute % 60, 0)?
                    .and_local_timezone(Local)
                    .earliest()?;
                Some(Event {
                    id: format!("demo-{minute}"),
                    subject: title.to_owned(),
                    start,
                    end: start + Duration::minutes(length),
                    all_day: false,
                    location: "Room 1".into(),
                    organizer: address.clone(),
                    attendance: if minute == 540 || minute == 735 {
                        crate::model::Attendance::Accepted
                    } else {
                        crate::model::Attendance::Tentative
                    },
                    original_start_zone: Some("Pacific Standard Time".into()),
                    original_end_zone: Some("Eastern Standard Time".into()),
                })
            })
            .collect(),
        };
        let mut fallback = data.messages[0].clone();
        fallback.id = "B".into();
        fallback.subject = "Pilot · 456".into();
        fallback.from = "writer@outside.test".into();
        fallback.to_recipients = vec![
            data.address.clone(),
            "ALIAS@example.test".into(),
            "guest@outside.test".into(),
        ];
        fallback.cc_recipients = vec![
            "Login@example.test".into(),
            "GUEST@outside.test".into(),
            "team@outside.test".into(),
        ];
        fallback.preview.clear();
        fallback.attachment = false;
        data.messages.push(fallback);
        Self {
            folder: Folder::Inbox,
            other: None,
            source: Source::Local,
            next: None,
            search: None,
            data: Arc::new(data),
            calendar_issue: None,
            report: None,
            #[cfg(windows)]
            verdicts: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;

    fn synthetic(remembered: Option<Options>) -> ReadSession {
        ReadSession {
            current: std::sync::Mutex::new(Arc::new(Zeroizing::new("first".into()))),
            remembered,
        }
    }

    #[test]
    fn concurrent_unauthorized_reads_share_one_rotation() {
        use std::sync::{
            Barrier,
            atomic::{AtomicUsize, Ordering},
        };
        let session = synthetic(Some(Options::parse(&[], Language::Cs).unwrap()));
        let barrier = Barrier::new(2);
        let rotations = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    let result = session.with_renewal(
                        |access| {
                            if access == "first" {
                                barrier.wait();
                                Err(GraphError::Unauthorized)
                            } else {
                                Ok(access == "second")
                            }
                        },
                        |_| {
                            rotations.fetch_add(1, Ordering::SeqCst);
                            Ok(Zeroizing::new("second".into()))
                        },
                    );
                    assert_eq!(result, Ok(true));
                });
            }
        });
        assert_eq!(rotations.load(Ordering::SeqCst), 1);
        assert_eq!(
            session.with_renewal(|s| Ok(s == "second"), |_| panic!()),
            Ok(true)
        );
    }
    #[test]
    fn never_renew_temporary_delivery_or_forbidden_requests() {
        let o = Options::parse(&[], Language::En).unwrap();
        for mode in [
            None,
            Some(Options {
                delivery: true,
                ..o
            }),
            Some(Options {
                offline_test: true,
                ..o
            }),
            Some(Options {
                fixture: Some(0),
                ..o
            }),
        ] {
            assert_eq!(
                synthetic(mode).with_renewal::<()>(|_| Err(GraphError::Unauthorized), |_| panic!()),
                Err(GraphError::Access)
            );
        }
        for error in [
            GraphError::Access,
            GraphError::Throttled,
            GraphError::Network,
            GraphError::Service,
        ] {
            assert_eq!(
                synthetic(Some(o)).with_renewal::<()>(|_| Err(error), |_| panic!()),
                Err(error)
            );
        }
    }
    #[test]
    fn identity_mismatch_prevents_replay_and_second_401_stops() {
        let session = synthetic(Some(Options::parse(&[], Language::En).unwrap()));
        let calls = std::cell::Cell::new(0);
        let request = |_: &str| {
            calls.set(calls.get() + 1);
            Err::<(), _>(GraphError::Unauthorized)
        };
        assert_eq!(
            session.with_renewal(request, |_| Err(GraphError::WrongAccount)),
            Err(GraphError::Access)
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(
            session.with_renewal(request, |_| Ok(Zeroizing::new("second".into()))),
            Err(GraphError::Access)
        );
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn nested_folder_refresh_and_standard_navigation_keep_the_right_scope() {
        let account = Account::fixture();
        let root = account.browse(None, None).unwrap();
        let children = account.browse(Some(root.entries[0].clone()), None).unwrap();
        let folder = account.open_other(children.entries[0].clone()).unwrap();
        let refreshed = folder.refresh().unwrap();
        assert_eq!(refreshed.folder, Folder::Other);
        assert_eq!(refreshed.other.as_ref().unwrap().display_name, "2026");
        assert!(refreshed.data.messages.is_empty());
        let inbox = refreshed.open_folder(Folder::Inbox).unwrap();
        assert!(inbox.other.is_none());
        assert!(!inbox.data.messages.is_empty());
    }

    #[test]
    fn offline_test_never_needs_credentials() {
        assert!(auth::valid_client_id(CLIENT_ID));
        let args = ["--self-test".into(), "--lang=cs".into()];
        let options = Options::parse(&args, Language::En).unwrap();
        assert_eq!(options.lang, Language::Cs);
        let account = Account::connect(options, "", true).unwrap();
        let refreshed = account.refresh().unwrap();
        assert!(refreshed.calendar_issue.is_none());
        let events = &refreshed.data.events;
        assert_eq!(events.len(), 6);
        assert_eq!(events[0].start.format("%H:%M").to_string(), "09:00");
        assert_eq!(events[3].start.format("%H:%M").to_string(), "21:00");
        assert_eq!(events[1].end - events[2].start, Duration::minutes(15));
        assert_eq!(
            events.iter().map(|e| &e.id).collect::<Vec<_>>(),
            account
                .data
                .events
                .iter()
                .map(|e| &e.id)
                .collect::<Vec<_>>()
        );
        assert!(refreshed.body(0).unwrap().contains("<b>Test</b>"));
        assert!(refreshed.data.messages[0].unread);
        assert_eq!(
            refreshed.attachments(0).unwrap().entries[0].name,
            "Program porady.pdf"
        );
        assert_eq!(refreshed.attachments(1), Err(GraphError::InvalidData));
        assert!(refreshed.body(1).unwrap().contains("PLAIN-FALLBACK"));
        assert_eq!(refreshed.body(2), Err(GraphError::InvalidData));
    }

    #[test]
    fn work_sign_in_and_delivery_have_separate_address_rules() {
        let args = ["--self-test".into(), "--self-test".into()];
        assert!(Options::parse(&args, Language::Cs).is_none());
        assert!(valid_address("EXAMPLE@Outlook.com"));
        let options = Options::parse(&[], Language::En).unwrap();
        let delivery = Options::parse(&["--test-delivery".into()], Language::En).unwrap();
        for a in [
            "o'brien@firma.example",
            "a@outlook.com.invalid",
            "a+b@team-2.school.example",
        ] {
            assert!(valid_address(a));
            assert_eq!(
                Account::connect(delivery, a, false).err(),
                Some(Failure::Address)
            );
        }
        assert!(valid_delivery_address("EXAMPLE@Outlook.com"));
        for a in [
            "",
            "a@b",
            "a@b@outlook.com",
            "a@bad..example",
            "a@-abc.example",
            "a@abc-.example",
            "a b@x.test",
            "a@a.test\n",
            "a..b@x.test",
        ] {
            assert_eq!(
                Account::connect(options, a, false).err(),
                Some(Failure::Address)
            );
        }
    }
}
