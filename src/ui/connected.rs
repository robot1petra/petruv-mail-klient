//! Interactive sign-in and the read-only controls used with the same inbox and reader.
use super::*;
use crate::auth::AuthError;
use crate::connection::{Account, Failure};
use crate::graph::GraphError;
use crate::graph::folders::Directory;
use std::sync::Arc;
mod alerts;
mod search;

#[derive(Default)]
pub(super) struct Pictures {
    pub task: Option<ComponentTask>,
    pub data: crate::graph::images::Pictures,
    pub opened: std::collections::BTreeSet<String>,
    pub failed: bool,
}

pub(super) struct WorkingDraft {
    pub sync: saving::State,
    pub item: Item,
    // Keep the original headers bound to this draft across list refreshes.
    pub original: Option<Rc<Item>>,
    pub visible: bool,
    pub confirming: Option<unsaved::Intent>,
    pub guard: Rc<unsaved::Guard>,
}

#[derive(Default)]
pub(super) struct Connection {
    pub writer: Option<Arc<crate::graph::drafts::Writer>>,
    watch: Option<alerts::Watch>,
    pub writing: Option<WorkingDraft>,
    pub edit_version: u64,
    pub period_task: Option<ComponentTask>,
    period_request: u64,
    pub directories: Vec<Arc<Directory>>,
    pub event_request: u64,
    pub event_task: Option<ComponentTask>,
    pub event_notes: Option<Result<crate::graph::EventNotes, GraphError>>,
    pub pictures: Pictures,
    pub address: String,
    pub search: search::Search,
    pub account: Option<Account>,
    #[cfg(feature = "phishing-cache")]
    pub reader: Option<Arc<crate::phishing::reader::Reader>>,
    #[cfg(feature = "phishing-cache")]
    remember_test: bool,
    #[cfg(feature = "phishing-cache")]
    analysis_task: Option<ComponentTask>,
    pub task: Option<ComponentTask>,
    pub attachment_task: Option<ComponentTask>,
    pub body_task: Option<ComponentTask>,
    pub body_request: u64,
    pub resume_task: Option<ComponentTask>,
    pub resume_failed: bool,
    // A failed folder fetch must not replace the current document with
    // a reader error, or turn a failed body request into an empty message.
    pub body_error: Option<Failure>,
    pub error: Option<Failure>,
    pub refreshed: bool,
    pub restoring: bool,
}

#[derive(Clone)]
pub enum Browse {
    Root,
    Children(String),
    Next,
    Open(String),
    Back,
    Close,
}

#[derive(Clone)]
pub enum Request {
    ToggleAlerts(u64),
    PollInbox(u64),
    Arrivals(u64, Result<Vec<crate::graph::Arrival>, GraphError>),
    OpenAlert(u64),
    PeriodLoaded(
        u64,
        u64,
        chrono::NaiveDate,
        Result<Vec<crate::model::Event>, GraphError>,
    ),
    BrowseFolders(u64, Browse),
    Listed(u64, Result<Arc<Directory>, Failure>),
    Address(String),
    Connect(bool),
    Restored(Result<Option<Account>, Failure>),
    Disconnect,
    #[cfg(feature = "phishing-cache")]
    Cleared(u64, Option<Failure>),
    Refresh,
    Query(u64, String),
    SubmitSearch,
    ClearSearch,
    More,
    OpenFolder(Folder),
    Connected(Result<Account, Failure>, bool),
    Attachments(
        u64,
        u64,
        usize,
        Result<crate::graph::attachments::List, GraphError>,
    ),
    ShowInline(u64, u64, usize),
    InlineReady(
        u64,
        u64,
        usize,
        Result<crate::graph::images::Pictures, GraphError>,
    ),
    InlineDisplay(u64, u64, usize, String, bool),
    Body(u64, u64, usize, Result<crate::graph::Reading, GraphError>),
    EventNotes(
        u64,
        u64,
        String,
        Result<crate::graph::EventNotes, GraphError>,
    ),
}

pub(super) fn explain(error: Failure, l: Language) -> &'static str {
    use Failure::{Address, Login, Read};
    match error {
        Failure::Storage => l.pick(
            "Správce pověření Windows není dostupný nebo nelze uložit přihlášení. Zkuste jednorázový přístup.",
            "Could not access saved sign-in in Windows Credential Manager. Try signing in just once.",
        ),
        Address => l.pick(
            "Zadejte platnou e-mailovou adresu nebo přihlašovací jméno Microsoft 365.",
            "Enter a valid email address or Microsoft 365 sign-in name.",
        ),
        Read(GraphError::WrongAccount) => l.pick(
            "Jiný účet. Vyberte účet odpovídající zadané adrese. Pošta se nenačetla.",
            "Account mismatch. Select the account matching the address. No mail was loaded.",
        ),
        Login(AuthError::Cancelled) => l.pick("Přihlášení bylo zrušeno.", "Sign-in cancelled."),
        Login(AuthError::AdminApproval) => l.pick("Je potřeba schválení IT. Obraťte se na správce organizace.", "IT approval is required. Contact your organization’s administrator."),
        Login(AuthError::DeviceCompliance) => l.pick("Zařízení nesplňuje požadavky organizace. Obraťte se na IT.", "This device does not meet your organization’s requirements. Contact IT."),
        Login(AuthError::OrganizationPolicy) => l.pick("Přístup blokují zásady organizace. Obraťte se na IT.", "Your organization’s policy blocks access. Contact IT."),
        Login(AuthError::Reauthenticate) => l.pick("Přihlaste se znovu a dokončete ověření.", "Sign in again and complete verification."),
        Read(GraphError::MailboxUnavailable) => l.pick("Schránka není dostupná. Ověřte s IT přístup k Exchange Online.", "Mailbox unavailable. Check your Exchange Online access with IT."),
        Login(AuthError::Timeout) => l.pick(
            "Čas vypršel. Zkuste to znovu.",
            "Sign-in timed out. Try again.",
        ),
        Login(AuthError::Browser | AuthError::Local) => l.pick(
            "Ověřte výchozí prohlížeč a dostupnost localhost.",
            "Check your default browser and localhost.",
        ),
        Login(AuthError::Network) | Read(GraphError::Network) => l.pick(
            "Nelze se připojit k Microsoftu. Zkontrolujte připojení.",
            "Cannot reach Microsoft. Check your connection.",
        ),
        Login(AuthError::Exchange)=>l.pick("Microsoft nepřijal výměnu přihlašovacího kódu.","Microsoft declined the authorization code exchange."),
Login(AuthError::DeliveryScope)=>l.pick("Microsoft nepotvrdil všechna oprávnění testu. Nic nebylo odesláno.","Microsoft did not confirm all test permissions. Nothing was sent."),
Login(AuthError::DeliveryPermissions)=>l.pick("Klient odmítl neočekávaná oprávnění testu. Nic nebylo odesláno.","Client rejected unexpected test permissions. Nothing was sent."),
Login(_) => l.pick(
            "Přihlášení nebylo přijato. Ověřte registraci a oprávnění aplikace.",
            "Sign-in rejected. Check registration and permissions.",
        ),
        Read(GraphError::Access | GraphError::Unauthorized) => l.pick(
            "Přístup vypršel nebo byl zamítnut. Přihlaste se znovu.",
            "Access expired or was denied. Sign in again.",
        ),
        Read(GraphError::Throttled) => {
            l.pick("Zkuste to později.", "Rate limit reached. Try later.")
        }
        Read(GraphError::InvalidData) => l.pick(
            "Neúplná, příliš velká nebo nepodporovaná data.",
            "Incomplete, oversized or unsupported data.",
        ),
        Read(GraphError::Service) => l.pick(
            "Chyba služby Microsoft Graph.",
            "Microsoft Graph service error.",
        ),
    }
}

#[cfg(feature = "phishing-cache")]
impl Connection {
    fn inspect_ready(&mut self, session: &Session, index: usize, cx: &ComponentContext<Client>) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        if self.body_task.is_some()
            || self.attachment_task.is_some()
            || self.body_error.is_some()
            || !self.account.as_ref().is_some_and(|a| !a.is_live())
            || session.active().selected != Some(index)
        {
            return;
        }
        let Some(item) = session.active().items.get(index) else {
            return;
        };
        let (id, input) = crate::phishing::reader::Reader::project(item);
        self.analysis_task = Some(cx.spawn_background(move |_| {
            let _ = reader.inspect(&id, input);
            Command::Ignore
        }));
    }
}

impl Client {
    fn disconnect(&mut self, issue: Option<Failure>) {
        self.clock = None;
        self.period = calendar::Period::new(chrono::Local::now().date_naive(), false);
        self.spiral = false;
        self.connection = Connection {
            error: issue,
            ..Default::default()
        };
        self.session = Session {
            epoch: self.session.epoch + 1,
            ..Default::default()
        };
        self.calendar = false;
        self.selected_event = None;
        self.clear_spiral_mark();
    }

    pub(super) fn handle_request(&mut self, req: Request, cx: &ComponentContext<Self>) {
        use Request::*;
        let options = *cx.input();
        let link = &mut self.connection;
        let req = match req {
            Restored(result) if link.restoring => {
                link.restoring = false;
                #[cfg(feature = "phishing-cache")]
                {
                    link.remember_test = result.as_ref().is_ok_and(Option::is_some);
                }
                match result {
                    Ok(None) => {
                        link.task = None;
                        return;
                    }
                    Ok(Some(account)) => Connected(Ok(account), false),
                    Err(error) => Connected(Err(error), false),
                }
            }
            other => other,
        };
        match req {
            #[cfg(feature = "phishing-cache")]
            Cleared(epoch, error) if self.session.epoch == epoch && link.task.is_some() => {
                self.disconnect(error);
            }
            PollInbox(id) => {
                if let Some(watch) = link.watch.as_mut().filter(|w| w.id == id)
                    && let Some(account) = link.account.clone()
                {
                    watch.poll(cx, account);
                }
            }
            Arrivals(id, result) => {
                if let Some(watch) = link.watch.as_mut().filter(|w| w.id == id) {
                    watch.finish(cx, result, self.lang);
                }
            }
            PeriodLoaded(epoch, request, first, result)
                if self.calendar
                    && self.session.epoch == epoch
                    && link.period_request == request
                    && link.period_task.is_some()
                    && self.period.first == first =>
            {
                link.period_task = None;
                let Some(account) = link.account.as_mut() else {
                    return;
                };
                match result {
                    Ok(events) => {
                        account.calendar_issue = None;
                        Arc::make_mut(&mut account.data).events = events.clone();
                        self.session.accounts[self.session.current].events = events;
                    }
                    Err(error @ (GraphError::Access | GraphError::WrongAccount)) => {
                        self.disconnect(Some(Failure::Read(error)))
                    }
                    Err(error) => account.calendar_issue = Some(error),
                }
            }
            Connected(result, refreshed) if link.task.is_some() => {
                link.task = None;
                if let Some(w) = link.watch.as_mut()
                    && std::mem::take(&mut w.opening)
                    && result.is_ok()
                {
                    w.pending = false;
                }
                match result {
                    Ok(account) => {
                        if !link.account.as_ref().is_some_and(|prior| {
                            prior.data.id == account.data.id
                                && prior
                                    .data
                                    .address
                                    .eq_ignore_ascii_case(&account.data.address)
                        }) {
                            link.writing = None;
                            link.writer = None;
                            link.watch = None;
                            #[cfg(feature = "phishing-cache")]
                            {
                                link.reader = crate::phishing::reader::Reader::bind(
                                    &account,
                                    options,
                                    link.remember_test,
                                );
                            }
                        }
                        link.body_task = None;
                        link.body_error = None;
                        link.attachment_task = None;
                        link.pictures = Pictures::default();
                        link.directories.clear();
                        let reload = if refreshed
                            && link
                                .account
                                .as_ref()
                                .is_some_and(|prior| prior.data.id == account.data.id)
                        {
                            self.session.refresh_loaded(
                                (*account.data).clone(),
                                account.folder,
                                self.lang,
                            )
                        } else {
                            self.session
                                .replace_inbox((*account.data).clone(), self.lang);
                            self.session.select_loaded_folder(account.folder);
                            None
                        };
                        link.search.loaded(account.search.as_deref(), refreshed);
                        link.account = Some(account);
                        link.refreshed = refreshed;
                        link.error = None;
                        self.selected_event = None;
                        self.spiral_mark = None;
                        self.spiral_preview = None;
                        link.event_task = None;
                        link.event_notes = None;
                        if !refreshed {
                            self.calendar = false;
                            link.period_task = None;
                        } else if self.calendar {
                            self.load_period(cx);
                        }
                        if let Some(i) = reload {
                            self.load_body(i, cx);
                            self.connection.refreshed = true;
                        }
                    }
                    Err(error)
                        if link.account.is_some()
                            && !matches!(
                                error,
                                Failure::Read(GraphError::Access | GraphError::WrongAccount)
                            ) =>
                    {
                        if !link.search.failed(error) {
                            link.error = Some(error);
                        }
                    }
                    Err(error) => self.disconnect(Some(error)),
                }
            }
            Attachments(epoch, request, index, result)
                if link.body_request == request
                    && link.attachment_task.is_some()
                    && self.session.epoch == epoch =>
            {
                link.attachment_task = None;
                self.session.set_attachments(epoch, index, result);
                #[cfg(feature = "phishing-cache")]
                link.inspect_ready(&self.session, index, cx);
            }
            EventNotes(epoch, request, id, result)
                if self.session.epoch == epoch
                    && link.event_request == request
                    && link.event_task.is_some()
                    && self.calendar
                    && self.selected_event.as_deref() == Some(id.as_str()) =>
            {
                link.event_task = None;
                if matches!(result, Err(GraphError::Access)) {
                    self.disconnect(Some(Failure::Read(GraphError::Access)));
                } else {
                    link.event_notes = Some(result);
                }
            }
            Body(epoch, request, index, result)
                if self.session.epoch == epoch
                    && link.body_request == request
                    && link.body_task.is_some() =>
            {
                link.body_task = None;
                if self.session.active().selected != Some(index) {
                    return;
                }
                match result {
                    Ok(crate::graph::Reading::UnverifiedText(body)) => {
                        self.session.set_body(index, body);
                        #[cfg(feature = "phishing-cache")]
                        link.inspect_ready(&self.session, index, cx);
                    }
                    Ok(crate::graph::Reading::Document(doc)) => {
                        self.session.set_document(index, doc);
                        #[cfg(feature = "phishing-cache")]
                        link.inspect_ready(&self.session, index, cx);
                    }
                    Err(error @ (GraphError::Access | GraphError::WrongAccount)) => {
                        self.disconnect(Some(Failure::Read(error)))
                    }
                    Err(error) => link.body_error = Some(Failure::Read(error)),
                }
            }
            Listed(epoch, result) if epoch == self.session.epoch && link.task.is_some() => {
                link.task = None;
                match result {
                    Ok(page) => link.directories.push(page),
                    Err(error @ Failure::Read(GraphError::Access | GraphError::WrongAccount)) => {
                        self.disconnect(Some(error))
                    }
                    Err(error) => link.error = Some(error),
                }
            }
            Query(epoch, s)
                if epoch == self.session.epoch
                    && link.account.as_ref().is_some_and(Account::is_live) =>
            {
                link.search.edit(s);
            }
            _ if link.task.is_some() => {}
            ToggleAlerts(epoch) if epoch == self.session.epoch && !options.delivery => {
                if link.watch.take().is_none()
                    && let Some(account) = link.account.clone()
                {
                    link.watch = Some(alerts::Watch::start(cx, account));
                }
            }
            OpenAlert(id) => {
                if let Some(w) = link.watch.as_mut().filter(|w| w.id == id && w.pending)
                    && !link.writing.as_ref().is_some_and(|d| d.visible)
                {
                    w.opening = true;
                    self.handle_request(OpenFolder(Folder::Inbox), cx);
                }
            }
            BrowseFolders(epoch, action) if epoch == self.session.epoch && !self.calendar => {
                let Some(account) = link.account.clone() else {
                    return;
                };
                link.error = None;
                link.refreshed = false;
                let current = link.directories.last();
                let entry = |id: &str| current?.entries.iter().find(|f| f.id == id).cloned();
                let (parent, next) = match action {
                    Browse::Root if current.is_none() => (None, None),
                    Browse::Children(id) => {
                        let Some(child) = entry(&id).filter(|e| e.child_folder_count > 0) else {
                            return;
                        };
                        (Some(child), None)
                    }
                    Browse::Next => {
                        let Some(page) = current.filter(|p| p.next.is_some()) else {
                            return;
                        };
                        (page.parent.clone(), page.next.clone())
                    }
                    Browse::Open(id) => {
                        let Some(selected) = entry(&id) else { return };
                        link.task = Some(cx.spawn_background(move |_| {
                            Command::Network(Connected(account.open_other(selected), false))
                        }));
                        return;
                    }
                    Browse::Back => {
                        link.directories.pop();
                        return;
                    }
                    Browse::Close => {
                        link.directories.clear();
                        return;
                    }
                    _ => return,
                };
                link.task = Some(cx.spawn_background(move |_| {
                    Command::Network(Listed(
                        epoch,
                        account.browse(parent, next.as_ref()).map(Arc::new),
                    ))
                }));
            }
            _ if !link.directories.is_empty() => {}
            ShowInline(epoch, request, index)
                if epoch == self.session.epoch
                    && request == link.body_request
                    && link.body_task.is_none()
                    && link.pictures.task.is_none()
                    && link.pictures.data.is_empty()
                    && link.error.is_none()
                    && link.body_error.is_none()
                    && !self.calendar
                    && !self.session.accounts.is_empty()
                    && self.session.active().selected == Some(index) =>
            {
                let Some(account) = link.account.clone() else {
                    return;
                };
                let Some(doc) = self
                    .session
                    .active()
                    .items
                    .get(index)
                    .and_then(|i| i.html.as_ref())
                else {
                    return;
                };
                let ids = crate::graph::images::ids(doc);
                if ids.is_empty() || ids.len() > 10 {
                    link.pictures.failed = true;
                    return;
                }
                link.pictures.failed = false;
                link.pictures.task = Some(cx.spawn_background(move |_| {
                    Command::Network(InlineReady(
                        epoch,
                        request,
                        index,
                        account.pictures(index, &ids),
                    ))
                }));
            }
            InlineReady(epoch, request, index, result)
                if epoch == self.session.epoch
                    && request == link.body_request
                    && link.pictures.task.is_some()
                    && self.session.active().selected == Some(index) =>
            {
                link.pictures.task = None;
                match result {
                    Ok(data) => link.pictures.data = data,
                    Err(GraphError::Access) => {
                        self.disconnect(Some(Failure::Read(GraphError::Access)))
                    }
                    Err(_) => link.pictures.failed = true,
                }
            }
            InlineDisplay(epoch, request, index, id, ok)
                if epoch == self.session.epoch
                    && request == link.body_request
                    && link.pictures.data.contains_key(&id)
                    && self.session.active().selected == Some(index) =>
            {
                if ok {
                    link.pictures.opened.insert(id);
                } else {
                    link.pictures = Pictures {
                        failed: true,
                        ..Default::default()
                    };
                }
            }
            Address(address) if link.account.is_none() && address != link.address => {
                link.address = address;
                link.error = None;
            }
            Connect(remember) if link.account.is_none() => {
                #[cfg(feature = "phishing-cache")]
                {
                    link.remember_test = remember;
                }
                let address = link.address.trim().to_owned();
                if !options.offline_test
                    && !(if options.delivery {
                        crate::connection::valid_delivery_address(&address)
                    } else {
                        crate::connection::valid_address(&address)
                    })
                {
                    link.error = Some(Failure::Address);
                    return;
                }
                link.task = Some(cx.spawn_background(move |_| {
                    Command::Network(Connected(
                        Account::connect(options, &address, remember),
                        false,
                    ))
                }));
            }
            OpenFolder(folder) => {
                if let Some(account) = link.account.clone() {
                    link.refreshed = false;
                    // Retire reader tasks and inline grants only when the
                    // replacement snapshot commits (Connected), or on logout.
                    link.error = None;
                    link.task = Some(cx.spawn_background(move |_| {
                        Command::Network(Connected(account.open_folder(folder), false))
                    }));
                }
            }
            SubmitSearch | ClearSearch | More => {
                if let Some(account) = link.account.clone().filter(Account::is_live) {
                    if matches!(req, ClearSearch) {
                        link.search = Default::default();
                        if account.search.is_none() {
                            return;
                        }
                    }
                    let more = matches!(req, More);
                    if more && link.search.changed(account.search.as_deref()) {
                        return;
                    }
                    link.refreshed = false;
                    link.error = None;
                    let query = if more {
                        None
                    } else {
                        let Some(value) = link.search.start() else {
                            return;
                        };
                        Some(value)
                    };
                    link.task = Some(cx.spawn_background(move |_| {
                        Command::Network(Connected(
                            if let Some(query) = query {
                                account.search_mail(query)
                            } else {
                                account.more()
                            },
                            more,
                        ))
                    }));
                }
            }
            Refresh if self.calendar => {
                self.select_event(None, cx);
                self.load_period(cx);
            }
            Refresh => {
                if let Some(account) = link.account.clone() {
                    link.refreshed = false;
                    link.error = None;
                    link.task = Some(cx.spawn_background(move |_| {
                        Command::Network(Connected(account.refresh(), true))
                    }));
                }
            }
            Disconnect => {
                #[cfg(feature = "phishing-cache")]
                if let Some(reader) = link.reader.take() {
                    let epoch = self.session.epoch;
                    link.analysis_task = None;
                    link.task = Some(cx.spawn_background(move |_| {
                        let cleanup = reader.forget();
                        let sign_out = if options.session_test.is_some() {
                            crate::credentials::forget(options)
                        } else {
                            Ok(())
                        };
                        let error = sign_out
                            .err()
                            .or_else(|| cleanup.err().map(|_| Failure::Storage));
                        Command::Network(Cleared(epoch, error))
                    }));
                    return;
                }
                let error = if options.delivery
                    || (options.offline_test && options.session_test.is_none())
                {
                    None
                } else {
                    crate::credentials::forget(options).err()
                };
                self.disconnect(error);
            }
            _ => {}
        }
    }

    pub(super) fn load_period(&mut self, cx: &ComponentContext<Self>) {
        let link = &mut self.connection;
        link.period_task = None;
        link.period_request += 1;
        let Some(account) = link.account.clone().filter(Account::is_live) else {
            return;
        };
        let epoch = self.session.epoch;
        let request = link.period_request;
        let first = self.period.first;
        link.period_task = Some(cx.spawn_background(move |_| {
            Command::Network(Request::PeriodLoaded(
                epoch,
                request,
                first,
                account.read_period(first),
            ))
        }));
    }

    pub(super) fn select_event(&mut self, id: Option<String>, cx: &ComponentContext<Self>) {
        let link = &mut self.connection;
        link.event_request += 1;
        link.event_task = None;
        link.event_notes = None;
        self.selected_event = id.filter(|key| {
            self.calendar
                && link.period_task.is_none()
                && self.session.active().events.iter().any(|e| e.id == *key)
        });
        if let (Some(account), Some(id)) = (link.account.clone(), self.selected_event.clone()) {
            let epoch = self.session.epoch;
            let request = link.event_request;
            let lang = self.lang;
            link.event_task = Some(cx.spawn_background(move |_| {
                let result = account.event_notes(&id, lang);
                Command::Network(Request::EventNotes(epoch, request, id, result))
            }));
        }
    }

    pub(super) fn load_body(&mut self, index: usize, cx: &ComponentContext<Self>) {
        if let Some(account) = self.connection.account.clone() {
            self.connection.error = None;
            self.connection.body_error = None;
            self.connection.refreshed = false;
            let epoch = self.session.epoch;
            self.connection.pictures = Pictures::default();
            self.connection.body_request += 1;
            self.connection.resume_task = None;
            self.connection.resume_failed = false;
            let request = self.connection.body_request;
            let lang = self.lang;
            let offline = cx.input().offline_test;
            // Metadata follows the same snapshot as inspected HTML. Never
            // reuse image grants, failed requests or incomplete pages.
            self.connection.attachment_task = self.session.needs_attachments(index).then(|| {
                let account = account.clone();
                cx.spawn_background(move |_| {
                    Command::Network(Request::Attachments(
                        epoch,
                        request,
                        index,
                        account.attachments(index),
                    ))
                })
            });
            // Reuse only inspected HTML in this mailbox snapshot. The new
            // request number still invalidates replies for the previous row.
            if self.session.has_document(index) {
                self.connection.body_task = None;
                #[cfg(feature = "phishing-cache")]
                self.connection.inspect_ready(&self.session, index, cx);
                return;
            }
            self.connection.body_task = Some(cx.spawn_background(move |_| {
                // Keep the in-flight state observable for the offline UI regression test.
                if offline {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                }
                Command::Network(Request::Body(
                    epoch,
                    request,
                    index,
                    account.reading(index, lang),
                ))
            }));
        }
    }

    pub(super) fn landing(
        &self,
        cx: &Ctx,
        offline: bool,
        session_test: bool,
        delivery: bool,
    ) -> View {
        let l = self.lang;
        let mut items: Vec<View> = vec![
            icon(Symbol::Mail).into(),
            title(l.pick("Pošta a kalendář", "Mail and Calendar"))
                .font_size(24.)
                .into(),
        ];
        if self.connection.task.is_some() {
            let status = if self.connection.restoring {
                l.pick("Obnovuji přihlášení…", "Restoring sign-in…")
            } else if self.connection.account.is_some() || offline {
                l.pick("Načítám…", "Loading…")
            } else {
                l.pick(
                    "Dokončete přihlášení v prohlížeči. Pokud žádá o schválení správcem, obraťte se na IT.",
                    "Finish sign-in in your browser. If admin approval is required, contact your IT team.",
                )
            };
            items.push(text(status).automation_id("PilotBusy").into());
        } else {
            let label = if offline {
                l.pick("Spustit místní test", "Run local test")
            } else {
                if delivery {
                    items.push(text(l.pick(
                        "Živý test. Po ověření adresy odešle jen sobě text s testovací přílohou TXT (41 B) a zprávu HTML. Na zítřek v 10:15 vytvoří událost bez hostů. Přihlášení neuloží.",
                        "Live test. After address verification, send only yourself a text message with a sample TXT file (41 B) and an HTML message. Create an event tomorrow at 10:15 without guests. Sign-in will not be saved.",
                    )).into());
                } else {
                    items.push(text(l.pick(
                    "Pouze pro čtení · Zadejte adresu Outlook.com nebo adresu či přihlašovací jméno pracovního nebo školního účtu Microsoft 365. Heslo zadávejte jen na stránce Microsoftu.",
                    "Read only · Enter your Outlook.com address or your Microsoft 365 work or school email or sign-in name. Enter your password only on Microsoft's site.",
                )).into());
                }
                let name = if delivery {
                    l.pick("Testovací e-mail", "Test email")
                } else {
                    l.pick("E-mail nebo přihlašovací jméno", "Email or sign-in name")
                };
                items.push(
                    TextBox::new()
                        .automation_id("TestAddress")
                        .automation_name(name)
                        .placeholder_text(if delivery {
                            "…@outlook.com"
                        } else {
                            l.pick("jmeno@firma.example", "name@company.example")
                        })
                        .text(&self.connection.address)
                        .on_text_changed(cx.callback(|s: Rc<str>| {
                            Command::Network(Request::Address(s.to_string()))
                        }))
                        .into(),
                );
                if delivery {
                    l.pick(
                        "Přihlásit a spustit test odeslání",
                        "Sign in and run delivery test",
                    )
                } else {
                    items.push(
                        text(l.pick(
                            "Uložené přihlášení platí pro tento účet Windows. Odpojit ho odstraní.",
                            "Saved sign-in applies to this Windows user. Disconnect removes it.",
                        ))
                        .into(),
                    );
                    l.pick("Přihlásit a zapamatovat", "Sign in and remember me")
                }
            };
            if let Some(error) = self.connection.error {
                let message = if delivery && matches!(error, Failure::Address) {
                    l.pick(
                        "Pro test odeslání použijte primární adresu @outlook.com.",
                        "Use the primary @outlook.com address for the delivery test.",
                    )
                } else {
                    explain(error, l)
                };
                items.push(text(message).automation_id("PilotError").into());
            }
            items.push(
                Button::new()
                    .content(label)
                    .automation_id("PilotSignIn")
                    .style(ButtonStyle::Accent)
                    .on_click(cx.message(Command::Network(Request::Connect(
                        !delivery && (!offline || session_test),
                    ))))
                    .into(),
            );
            if !delivery && (!offline || session_test) {
                items.push(
                    Button::new()
                        .automation_id("PilotSignInOnce")
                        .content(l.pick("Přihlásit jen jednou", "Sign in just once"))
                        .on_click(cx.message(Command::Network(Request::Connect(false))))
                        .into(),
                );
                if self.connection.error.is_some() {
                    items.push(
                        Button::new()
                            .content(l.pick("Zapomenout přihlášení", "Forget saved sign-in"))
                            .on_click(cx.message(Command::Network(Request::Disconnect)))
                            .into(),
                    );
                }
            }
        }
        let card = Border::new()
            .max_width(500.)
            .corner_radius(10.)
            .margin(20.)
            .background(ThemeBrush::CardBackground)
            .content(StackPanel::new().margin(24.).spacing(16.).children(items));
        ScrollViewer::new()
            .vertical_alignment(VerticalAlignment::Center)
            .content(card)
            .into()
    }

    pub(super) fn read_header(&self, cx: &Ctx, offline: bool) -> View {
        let l = self.lang;
        let caption = if self
            .connection
            .account
            .as_ref()
            .is_some_and(|a| a.report.is_some())
        {
            l.pick("Test odeslání", "Delivery test")
        } else if offline {
            l.pick("Místní test", "Local test")
        } else {
            l.pick("Pouze čtení", "Read only")
        };
        let status = inline(format!("{} · {}", caption, self.session.active().address))
            .automation_id(if offline { "PilotLocal" } else { "PilotLive" });
        let mut bar = TitleBar::new().right_header(status).min_height(50.);
        if self.width >= 680. {
            bar = bar
                .icon(Icon::symbol(Symbol::Mail))
                .title(l.pick("Pošta a kalendář", "Mail and Calendar"));
        }
        if self.width > 840. && !self.calendar && self.connection.directories.is_empty() {
            bar = bar.content(self.search(cx).width((self.width - 650.).clamp(124., 365.)));
        }
        bar.into()
    }

    pub(super) fn browse(&self, cx: &Ctx, action: Browse) -> Callback<()> {
        cx.message(Command::Network(Request::BrowseFolders(
            self.session.epoch,
            action,
        )))
    }

    pub(super) fn folder_page(&self, cx: &Ctx, page: &Directory) -> View {
        let l = self.lang;
        let mut rows = Vec::<View>::new();
        if page.entries.is_empty() {
            rows.push(
                text(l.pick("Žádné složky.", "No folders."))
                    .automation_id("FoldersEmpty")
                    .into(),
            );
        }
        for (i, entry) in page.entries.iter().enumerate() {
            let name = &entry.display_name;
            let label = if entry.unread_item_count == 0 {
                name.clone()
            } else {
                format!(
                    "{name} · {} {}",
                    l.pick("nepřečtené", "unread"),
                    entry.unread_item_count
                )
            };
            let mut cells = vec![
                Button::new()
                    .automation_id(format!("OpenDirectory{i}"))
                    .automation_name(&label)
                    .style(ButtonStyle::Subtle)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .content(
                        Grid::new().columns([G::Pixel(32.), G::STAR]).children((
                            icon(Symbol::Folder),
                            TextBlock::new()
                                .grid_column(1)
                                .text(&label)
                                .text_wrapping(TextWrapping::Wrap),
                        )),
                    )
                    .on_click(self.browse(cx, Browse::Open(entry.id.clone())))
                    .into(),
            ];
            if entry.child_folder_count > 0 {
                let children = format!(
                    "{} ({})",
                    l.pick("Podsložky", "Subfolders"),
                    entry.child_folder_count
                );
                cells.push(
                    Button::new()
                        .grid_column(1)
                        .automation_id(format!("ChildDirectory{i}"))
                        .automation_name(format!("{children} · {name}"))
                        .content(children)
                        .on_click(self.browse(cx, Browse::Children(entry.id.clone())))
                        .into(),
                );
            }
            rows.push(
                Grid::new()
                    .columns([G::STAR, G::Auto])
                    .children(cells)
                    .into(),
            );
        }
        if page.next.is_some() {
            rows.push(
                Button::new()
                    .automation_id("NextDirectories")
                    .content(l.pick("Dalších 50 složek", "Next 50 folders"))
                    .on_click(self.browse(cx, Browse::Next))
                    .into(),
            );
        }
        ScrollViewer::new()
            .automation_id("DirectoryList")
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(StackPanel::new().spacing(4.).margin(12.).children(rows))
            .into()
    }

    pub(super) fn read_commands(&self, cx: &Ctx) -> View {
        let l = self.lang;
        if let Some(page) = self.connection.directories.last() {
            let label = page
                .parent
                .as_ref()
                .map_or(l.pick("Všechny složky", "All folders"), |f| {
                    f.display_name.as_str()
                });
            return Grid::new()
                .grid_row(1)
                .min_height(46.)
                .columns([G::Auto, G::STAR, G::Auto])
                .children((
                    tool(Symbol::Back, l.pick("Zpět", "Back"), false)
                        .automation_id("DirectoryBack")
                        .on_click(self.browse(cx, Browse::Back)),
                    title(label).grid_column(1).automation_id("DirectoryTitle"),
                    tool(
                        Symbol::Cancel,
                        l.pick("Zavřít složky", "Close folders"),
                        false,
                    )
                    .grid_column(2)
                    .automation_id("DirectoryClose")
                    .on_click(self.browse(cx, Browse::Close)),
                ))
                .into();
        }
        let refresh = l.pick("Obnovit", "Refresh");
        let leave = l.pick("Odpojit", "Disconnect");
        let labels = self.width >= 650.;
        let epoch = self.session.epoch;
        let mut tabs = Vec::<View>::new();
        if !self.calendar {
            let label = l.pick("Složky", "Folders");
            let menu =
                tool(Symbol::GlobalNavigationButton, label, false).automation_id("FolderMenu");
            tabs.push(if self.width >= 780. {
                menu.on_click(cx.message(Command::Fold)).tooltip(label)
            } else {
                menu.menu(Menu::new(
                    Folder::ALL
                        .into_iter()
                        .map(|f| MenuItem::item((f as usize).to_string(), f.label(l)))
                        .chain([MenuItem::item(
                            "all",
                            l.pick("Všechny složky", "All folders"),
                        )]),
                    cx.callback(move |key: Key| {
                        if key.as_str() == Some("all") {
                            return Command::Network(Request::BrowseFolders(epoch, Browse::Root));
                        }
                        key.as_str()
                            .and_then(|s| s.parse::<usize>().ok())
                            .and_then(|i| Folder::ALL.get(i))
                            .map_or(Command::Ignore, |f| {
                                Command::Mail(epoch, Action::Folder(*f))
                            })
                    }),
                ))
                .tooltip(label)
            });
        }

        for (icon, label, id, cal) in [
            (Symbol::Mail, l.pick("Pošta", "Mail"), "PilotMail", false),
            (
                Symbol::Calendar,
                l.pick("Kalendář", "Calendar"),
                "PilotCalendar",
                true,
            ),
        ] {
            let b = Border::new().content(
                tool(icon, label, self.width >= 470.)
                    .automation_id(id)
                    .on_click(cx.message(Command::Calendar(cal)))
                    .tooltip(label),
            );
            tabs.push(
                if self.calendar == cal {
                    b.border_thickness(Thickness::new(0., 0., 0., 3.))
                        .border_brush(ThemeBrush::Accent)
                } else {
                    b.padding(Thickness::new(0., 0., 0., 3.))
                }
                .into(),
            );
        }
        if !self.calendar && self.connection.directories.is_empty() {
            let resume = self.connection.writing.is_some();
            let label = if resume {
                l.pick("Pokračovat v psaní", "Resume writing")
            } else {
                l.pick("Nová zpráva", "New message")
            };
            tabs.push(
                tool(
                    if resume { Symbol::Edit } else { Symbol::Add },
                    label,
                    self.width >= 1170.,
                )
                .automation_id(if resume {
                    "ResumeLocalDraft"
                } else {
                    "NewLocalDraft"
                })
                .is_enabled(self.connection.task.is_none())
                .on_click(cx.message(Command::Prepare(epoch, Action::Write)))
                .tooltip(label),
            );
        }
        if !self.calendar
            && self
                .connection
                .account
                .as_ref()
                .is_some_and(|a| a.is_live())
        {
            let label = l.pick("Hledat v celé schránce", "Search entire mailbox");
            tabs.push(
                tool(Symbol::Find, label, self.width >= 860.)
                    .automation_id("SearchServer")
                    .is_enabled(
                        self.connection.task.is_none()
                            && (self.width > 680. || self.session.active().selected.is_none()),
                    )
                    .on_click(cx.message(Command::Network(Request::SubmitSearch)))
                    .tooltip(label),
            );
            if self
                .connection
                .account
                .as_ref()
                .is_some_and(|a| a.next.is_some())
            {
                let label = l.pick("Načíst dalších 50", "Load next 50");
                tabs.push(
                    tool(Symbol::Download, label, self.width >= 1050.)
                        .automation_id("LoadMore")
                        .is_enabled(
                            self.connection.task.is_none()
                                && self.connection.account.as_ref().is_some_and(|a| {
                                    !self.connection.search.changed(a.search.as_deref())
                                }),
                        )
                        .on_click(cx.message(Command::Network(Request::More)))
                        .tooltip(label),
                );
            }
        }
        Grid::new()
            .grid_row(1)
            .min_height(46.)
            .columns([G::STAR, G::Auto])
            .margin(Thickness::xy(8., 0.))
            .children((
                hbox(3.).children(tabs),
                hbox(4.).grid_column(1).children((
                    tool(Symbol::Refresh, refresh, labels)
                        .automation_id("PilotRefresh")
                        .on_click(cx.message(Command::Network(Request::Refresh)))
                        .tooltip(refresh),
                    tool(Symbol::Cancel, leave, labels)
                        .automation_id("PilotDisconnect")
                        .on_click(cx.message(Command::Network(Request::Disconnect)))
                        .tooltip(leave),
                )),
            ))
            .into()
    }

    pub(super) fn read_status(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let count = self.session.active().items.len();
        let msg = if self.connection.task.is_some() {
            l.pick("Obnovuji…", "Refreshing…")
        } else if let Some(issue) = self.connection.error {
            explain(issue, l)
        } else if self.connection.refreshed {
            l.pick("Obnoveno", "Refreshed")
        } else {
            l.pick("Pouze čtení", "Read only")
        };
        let label = if self.connection.error.is_some() {
            msg.to_string()
        } else if let Some(page) = self.connection.directories.last() {
            format!(
                "{} · {} {}",
                msg,
                l.pick("Složky", "Folders"),
                page.entries.len()
            )
        } else if !self.calendar
            && self
                .connection
                .account
                .as_ref()
                .is_some_and(|a| a.search.is_some())
        {
            format!(
                "{} · {} · {} {count}",
                msg,
                l.pick("Celá schránka", "Entire mailbox"),
                if count >= 1000 {
                    l.pick(
                        "Zpřesněte dotaz, dosažen limit",
                        "Refine search, limit reached",
                    )
                } else {
                    l.pick("Výsledky", "Results")
                }
            )
        } else if let Some(report) = self
            .connection
            .account
            .as_ref()
            .and_then(|a| a.report.as_ref())
        {
            let [plain, html, event] = report.accepted.map(|ok| if ok { "OK" } else { "?" });
            format!(
                "{} · {} · Text {plain} · HTML {html} · {} {event}",
                report.tag,
                l.pick("Přijetí požadavku", "Request accepted"),
                l.pick("Událost", "Event")
            )
        } else if self.calendar {
            format!(
                "{} · {}",
                msg,
                l.pick("7 dní od dneška", "7 days from today")
            )
        } else {
            format!(
                "{} · {} {} · {}",
                msg,
                self.connection
                    .account
                    .as_ref()
                    .and_then(|a| a.other.as_ref())
                    .map_or(self.session.active().folder.label(l), |f| f
                        .display_name
                        .as_str()),
                count,
                l.pick("Vzdálené obrázky blokovány", "Remote images blocked")
            )
        };
        let status = text(label)
            .margin(Thickness::xy(14., 6.))
            .font_size(12.)
            .automation_id(if self.connection.task.is_some() {
                "PilotBusy"
            } else if let Some(issue) = self.connection.error {
                match issue {
                    Failure::Read(GraphError::Network) => "PilotListNetworkError",
                    Failure::Read(GraphError::Throttled) => "PilotListThrottled",
                    Failure::Read(GraphError::Service) => "PilotListServiceError",
                    Failure::Read(GraphError::InvalidData) => "PilotListInvalidData",
                    _ => "PilotListError",
                }
            } else if self.connection.refreshed {
                "PilotRefreshed"
            } else {
                "PilotStatus"
            });
        if self
            .connection
            .account
            .as_ref()
            .is_some_and(|a| a.report.is_some())
        {
            return status.grid_row(4).into();
        }
        let watch = self.connection.watch.as_ref();
        let (caption, hint) = match watch {
            None => (
                l.pick("Upozornění", "Alerts"),
                l.pick(
                    "Zapnout upozornění na novou poštu pro tuto relaci",
                    "Enable new mail alerts for this session",
                ),
            ),
            Some(w) if w.failed => (
                l.pick("Výpadek", "Unavailable"),
                l.pick(
                    "Kontrola pošty selhala. Vypnout upozornění",
                    "Mail check failed. Turn off alerts",
                ),
            ),
            Some(_) => (
                l.pick("Zapnuto", "Alerts on"),
                l.pick(
                    "Vypnout upozornění na novou poštu",
                    "Turn off new mail alerts",
                ),
            ),
        };
        let mut actions = Vec::<View>::new();
        let about = l.pick("O aplikaci", "About");
        actions.push(
            Button::new()
                .automation_id("AboutApp")
                .automation_name(about)
                .style(ButtonStyle::Subtle)
                .content(inline("ⓘ").font_size(14.))
                .min_height(24.)
                .padding(Thickness::xy(6., 2.))
                .on_click(cx.message(Command::About(true)))
                .tooltip(about),
        );
        if let Some(w) = watch.filter(|w| w.pending) {
            let label = l.pick("Nová zpráva", "New message");
            actions.push(
                Button::new()
                    .automation_id("NewMailAlert")
                    .automation_name(label)
                    .style(ButtonStyle::Accent)
                    .content(inline(label).font_size(12.))
                    .min_height(24.)
                    .padding(Thickness::xy(8., 2.))
                    .is_enabled(self.connection.task.is_none())
                    .on_click(cx.message(Command::Network(Request::OpenAlert(w.id))))
                    .into(),
            );
        }
        actions.push(
            Button::new()
                .automation_id(if watch.is_some() {
                    "AlertsOn"
                } else {
                    "AlertsOff"
                })
                .automation_name(hint)
                .style(ButtonStyle::Subtle)
                .content(inline(caption).font_size(12.))
                .min_height(24.)
                .padding(Thickness::xy(8., 2.))
                .is_enabled(self.connection.task.is_none())
                .on_click(cx.message(Command::Network(Request::ToggleAlerts(self.session.epoch))))
                .tooltip(hint),
        );
        Grid::new()
            .grid_row(4)
            .columns([G::STAR, G::Auto])
            .children((status, hbox(3.).grid_column(1).children(actions)))
            .into()
    }

    pub(super) fn read_calendar(&self, cx: &Ctx, account: &Account) -> View {
        let l = self.lang;
        let mut controls: Vec<View> = vec![
            tool(Symbol::CalendarWeek, l.pick("Týden", "Week"), true)
                .automation_id("PilotWeek")
                .style(if self.period.week && !self.spiral {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.message(Command::Week(true)))
                .into(),
            tool(Symbol::List, "Agenda", true)
                .automation_id("PilotAgenda")
                .style(if self.period.week || self.spiral {
                    ButtonStyle::Subtle
                } else {
                    ButtonStyle::Accent
                })
                .on_click(cx.message(Command::Week(false)))
                .into(),
        ];
        controls.push(
            Button::new()
                .content(l.pick("Spirála", "Spiral"))
                .automation_id("PilotSpiral")
                .style(if self.spiral {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.message(Command::Day(self.period.selected)))
                .into(),
        );
        if self.width >= 710.
            && self.connection.period_task.is_none()
            && account.calendar_issue.is_none()
            && !self.spiral
        {
            let first = self.period.first;
            let last = first + chrono::Days::new(6);
            let count = account
                .data
                .events
                .iter()
                .filter(|e| {
                    e.start.date_naive() <= last
                        && (e.end.date_naive() > first
                            || (e.end.date_naive() == first
                                && e.end.time() != chrono::NaiveTime::MIN))
                })
                .count();
            let summary = if count == 0 {
                l.pick("Žádné události v období", "No events in this period")
                    .to_owned()
            } else {
                format!(
                    "{} · {count}",
                    l.pick("Události na 7 dní", "Events over 7 days")
                )
            };
            controls.push(
                inline(summary)
                    .margin(Thickness::xy(12., 0.))
                    .vertical_alignment(VerticalAlignment::Center)
                    .into(),
            );
        }
        Grid::new()
            .rows([G::Auto, G::STAR])
            .children((
                hbox(6.).margin(8.).children(controls),
                Border::new().grid_row(1).content(self.calendar_content(cx)),
            ))
            .into()
    }
}
