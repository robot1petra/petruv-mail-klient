//! Interactive sign-in and the read-only controls used with the same inbox and reader.
use super::*;
use crate::auth::AuthError;
use crate::connection::{Account, Failure};
use crate::graph::GraphError;
use crate::graph::folders::Directory;
use std::sync::Arc;
mod search;
use crate::graph::reporting::{self, Kind};

fn consume_report(
    pending: &mut Option<(u64, usize)>,
    target: (u64, usize),
    choice: Option<Kind>,
) -> Option<Kind> {
    if pending.take() == Some(target) {
        choice
    } else {
        None
    }
}

#[test]
fn report_requires_one_fresh_confirmation_for_the_current_selection() {
    let target = (2, 4);
    let mut pending = Some(target);
    let spam = Some(Kind::Spam);
    assert_eq!(consume_report(&mut pending, target, None), None);
    assert_eq!(consume_report(&mut pending, target, spam), None);
    for other in [(1, 4), (2, 5)] {
        pending = Some(target);
        assert_eq!(consume_report(&mut pending, other, spam), None);
    }
    pending = Some(target);
    assert_eq!(consume_report(&mut pending, target, spam), spam);
    assert_eq!(consume_report(&mut pending, target, spam), None);
}

#[derive(Default)]
pub(super) struct Pictures {
    pub task: Option<ComponentTask>,
    pub data: crate::graph::images::Pictures,
    pub opened: std::collections::BTreeSet<String>,
    pub failed: bool,
}

#[derive(Default)]
pub(super) struct Connection {
    pub confirming: Option<(u64, usize)>,
    pub reporting: bool,
    pub outcome: Option<Result<Kind, GraphError>>,
    pub directories: Vec<Arc<Directory>>,
    pub event_request: u64,
    pub event_task: Option<ComponentTask>,
    pub event_notes: Option<Result<crate::graph::EventNotes, GraphError>>,
    pub pictures: Pictures,
    pub address: String,
    pub search: search::Search,
    pub account: Option<Account>,
    pub task: Option<ComponentTask>,
    pub attachment_task: Option<ComponentTask>,
    pub body_task: Option<ComponentTask>,
    pub body_request: u64,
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
    AskReport(u64, usize),
    ConfirmReport(u64, usize, Option<Kind>),
    Reported(Result<Kind, GraphError>),
    BrowseFolders(u64, Browse),
    Listed(u64, Result<Arc<Directory>, Failure>),
    Address(String),
    Connect(bool),
    Restored(Result<Option<Account>, Failure>),
    Disconnect,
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
            "Zadejte testovací adresu @outlook.com.",
            "Enter the test @outlook.com address.",
        ),
        Read(GraphError::WrongAccount) => l.pick(
            "Jiný účet. Vyberte zadanou primární adresu. Pošta se nenačetla.",
            "Account mismatch. Select the specified primary address. No mail was loaded.",
        ),
        Login(AuthError::Cancelled) => l.pick("Přihlášení bylo zrušeno.", "Sign-in cancelled."),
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

impl Client {
    fn disconnect(&mut self, issue: Option<Failure>) {
        self.clock = None;
        self.day = 0;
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
        self.week = true;
        self.selected_event = None;
    }

    pub(super) fn handle_request(&mut self, req: Request, cx: &ComponentContext<Self>) {
        use Request::*;
        let options = *cx.input();
        let link = &mut self.connection;
        let req = match req {
            Restored(result) if link.restoring => {
                link.restoring = false;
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
            Reported(result) if link.reporting => {
                link.task = None;
                link.reporting = false;
                link.outcome = Some(result);
            }
            Connected(result, refreshed) if link.task.is_some() => {
                link.outcome = None;
                link.confirming = None;
                link.task = None;
                match result {
                    Ok(account) => {
                        link.body_task = None;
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
                        link.event_task = None;
                        link.event_notes = None;
                        if !refreshed {
                            self.calendar = false;
                            self.week = true;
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
                        self.session.set_body(index, body)
                    }
                    Ok(crate::graph::Reading::Document(doc)) => {
                        self.session.set_document(index, doc)
                    }
                    Err(GraphError::Access) => {
                        self.disconnect(Some(Failure::Read(GraphError::Access)))
                    }
                    Err(error) => link.error = Some(Failure::Read(error)),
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
            AskReport(epoch, index) | ConfirmReport(epoch, index, _)
                if !options.delivery
                    && !options.offline_test
                    && options.fixture.is_none()
                    && epoch == self.session.epoch
                    && !self.calendar =>
            {
                let Some(account) = link.account.as_ref().filter(|a| a.is_live()) else {
                    return;
                };
                let active = self.session.active();
                if active.selected != Some(index) || active.items[index].folder == Folder::Drafts {
                    link.confirming = None;
                    return;
                }
                let id = active.items[index].mail.id.clone();
                if account.data.messages.get(index).is_none_or(|m| m.id != id) {
                    return;
                }
                if matches!(req, AskReport(..)) {
                    link.confirming = Some((epoch, index));
                    link.outcome = None;
                    return;
                }
                let ConfirmReport(_, _, choice) = req else {
                    return;
                };
                let Some(kind) = consume_report(&mut link.confirming, (epoch, index), choice)
                else {
                    return;
                };
                let data = account.data.clone();
                link.reporting = true;
                link.task = Some(cx.spawn_background(move |_| {
                    Command::Network(Reported(reporting::report(&data, &id, kind).map(|()| kind)))
                }));
            }
            ShowInline(epoch, request, index)
                if epoch == self.session.epoch
                    && request == link.body_request
                    && link.body_task.is_none()
                    && link.pictures.task.is_none()
                    && link.pictures.data.is_empty()
                    && link.error.is_none()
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
                let address = link.address.trim().to_owned();
                if !options.offline_test && !crate::connection::valid_address(&address) {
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
                    link.body_task = None;
                    link.attachment_task = None;
                    link.pictures = Pictures::default();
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
            Refresh => {
                if let Some(account) = link.account.clone() {
                    link.refreshed = false;
                    link.body_task = None;
                    link.attachment_task = None;
                    link.pictures = Pictures::default();
                    link.task = Some(cx.spawn_background(move |_| {
                        Command::Network(Connected(account.refresh(), true))
                    }));
                }
            }
            Disconnect => {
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

    pub(super) fn select_event(&mut self, id: Option<String>, cx: &ComponentContext<Self>) {
        let link = &mut self.connection;
        link.event_request += 1;
        link.event_task = None;
        link.event_notes = None;
        self.selected_event = id.filter(|key| {
            self.calendar && self.session.active().events.iter().any(|e| e.id == *key)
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
        self.connection.outcome = None;
        self.connection.confirming = None;
        if let Some(account) = self.connection.account.clone() {
            self.connection.error = None;
            self.connection.refreshed = false;
            let epoch = self.session.epoch;
            self.connection.pictures = Pictures::default();
            self.connection.body_request += 1;
            let request = self.connection.body_request;
            let lang = self.lang;
            let offline = cx.input().offline_test;
            self.connection.attachment_task = account
                .data
                .messages
                .get(index)
                .is_some_and(|m| m.attachment)
                .then(|| {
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
                    "Dokončete přihlášení v prohlížeči. Čekám na návrat a načtení dat…",
                    "Finish sign-in in your browser. Waiting for sign-in and data…",
                )
            };
            items.push(text(status).automation_id("PilotBusy").into());
        } else {
            let label = if offline {
                l.pick("Spustit místní test", "Run local test")
            } else {
                if delivery {
                    items.push(text(l.pick(
                        "Živý test. Po ověření primární adresy odešle dvě zprávy pouze sobě a vytvoří zítra v 10:15 událost bez hostů. Neuloží přihlášení.",
                        "Live test. After address verification, send two messages only to yourself and create an event tomorrow at 10:15 without guests. Sign-in will not be saved.",
                    )).into());
                } else {
                    items.push(text(l.pick(
                    "Pouze pro čtení · Zadejte primární adresu testovací schránky Outlook.com. Heslo zadávejte jen na stránce Microsoftu.",
                    "Read only · Enter the primary test Outlook.com address. Enter your password only on Microsoft's site.",
                )).into());
                }
                let name = l.pick("Testovací e-mail", "Test email");
                items.push(
                    TextBox::new()
                        .automation_id("TestAddress")
                        .automation_name(name)
                        .placeholder_text("…@outlook.com")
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
                items.push(text(explain(error, l)).automation_id("PilotError").into());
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

    pub(super) fn read_status(&self) -> View {
        let l = self.lang;
        let count = self.session.active().items.len();
        let msg = if self.connection.reporting {
            l.pick(
                "Potvrďte účet v prohlížeči. Čekám na hlášení…",
                "Confirm the account in your browser. Waiting for report…",
            )
        } else if let Some(result) = self.connection.outcome {
            match result {
                Ok(Kind::Spam) => l.pick("Spam nahlášen Microsoftu", "Spam reported to Microsoft"),
                Ok(Kind::Phishing) => l.pick(
                    "Phishing nahlášen Microsoftu",
                    "Phishing reported to Microsoft",
                ),
                Err(GraphError::WrongAccount) => l.pick(
                    "Jiný účet. Hlášení neodesláno.",
                    "Account mismatch. Report not sent.",
                ),
                Err(GraphError::Unauthorized | GraphError::Access) => {
                    l.pick("Hlášení nebylo povoleno.", "Report not authorized.")
                }
                Err(_) => l.pick("Hlášení nebylo potvrzeno.", "Report not confirmed."),
            }
        } else if self.connection.task.is_some() {
            l.pick("Obnovuji…", "Refreshing…")
        } else if let Some(issue) = self.connection.error {
            explain(issue, l)
        } else if self.connection.refreshed {
            l.pick("Obnoveno", "Refreshed")
        } else {
            l.pick("Pouze čtení", "Read only")
        };
        let label = if self.connection.error.is_some()
            || self.connection.reporting
            || self.connection.outcome.is_some()
        {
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
        text(label)
            .grid_row(4)
            .margin(Thickness::xy(14., 6.))
            .font_size(12.)
            .automation_id(if self.connection.task.is_some() {
                "PilotBusy"
            } else if self.connection.refreshed {
                "PilotRefreshed"
            } else {
                "PilotStatus"
            })
            .into()
    }

    pub(super) fn read_calendar(&self, cx: &Ctx, account: &Account) -> View {
        let l = self.lang;
        if let Some(error) = account.calendar_issue {
            return text(format!(
                "{} · {}",
                l.pick("Kalendář není dostupný", "Calendar unavailable"),
                explain(Failure::Read(error), l)
            ))
            .margin(20.)
            .into();
        }
        let mut controls: Vec<View> = vec![
            tool(Symbol::CalendarWeek, l.pick("Týden", "Week"), true)
                .automation_id("PilotWeek")
                .style(if self.week && !self.spiral {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.message(Command::Week(true)))
                .into(),
            tool(Symbol::List, "Agenda", true)
                .automation_id("PilotAgenda")
                .style(if self.week || self.spiral {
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
                .on_click(cx.message(Command::Day(self.day)))
                .into(),
        );
        if self.width >= 710. {
            let count = account.data.events.len();
            let summary = if count == 0 {
                l.pick(
                    "Žádné události v příštích 7 dnech",
                    "No events in the next 7 days",
                )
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
