//! Windows Reactor shell. One shell for live data, the offline self-test and HTML fixtures.
//! Mail and calendar content is displayed as inert text, never as markup or URLs.
use crate::options::Options;
use crate::{
    calendar,
    language::Language,
    mailbox::{Action, Field, Folder, Item, Layout, Notice, Session},
};
use std::rc::Rc;
mod connected;
mod document;
mod inspector;
pub mod minilm;
mod reporting;
mod saving;
mod spiral;
mod unsaved;
use windows_reactor::{GridLength as G, *};

#[derive(Clone)]
pub enum Command {
    Network(connected::Request),
    Reporting(reporting::Event),
    Resize(WindowSize),
    Logo(u64, usize),
    ImageLayout(u64, usize, bool),
    CheckLink(u64, usize, crate::html::Review),
    CancelLink,
    ConfirmLink(std::sync::Arc<crate::html::Review>),
    Calendar(bool),
    Week(bool),
    Day(chrono::NaiveDate),
    Period(i8),
    Clock,
    SelectEvent(Option<String>),
    SpiralMark(u64, u64, Option<String>),
    Account(usize),
    Mail(u64, Action),
    ResumeDraft(u64, u64, usize),
    DraftLoaded(
        u64,
        u64,
        usize,
        Option<std::sync::Arc<crate::graph::drafts::Resume>>,
    ),
    Prepare(u64, Action),
    ChooseBridgeSender(u64, u64, usize),
    SendBridge(u64, u64),
    BridgeSent(u64, u64, Result<(), crate::bridge::Error>),
    Working(u64, u64, Action),
    UnsavedClose,
    Draft(saving::Job),
    RowMove(u64, u64, usize, Folder),
    FocusRow(u64, u64, usize),
    Fold,
    Addresses,
    Initials,
    MiniLm,
    CheckA0(AnalysisKey),
    SetAutoA0(AnalysisKey, bool),
    A0Ready(
        AnalysisKey,
        Option<Option<minilm::Row>>,
        Option<std::sync::Arc<minilm::Diagnostics>>,
        Option<u128>,
    ),
    InspectMessage(AnalysisKey, bool),
    Theme(WindowTheme),
    Ignore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AnalysisKey {
    epoch: u64,
    request: u64,
    account: usize,
    index: usize,
    revision: u64,
}

impl Client {
    fn analysis_key(&self, index: usize) -> AnalysisKey {
        AnalysisKey {
            epoch: self.session.epoch,
            request: self.connection.body_request,
            account: self.session.current,
            index,
            revision: self.session.revision,
        }
    }
    fn revisit_a0(&mut self, cx: &ComponentContext<Self>) {
        if !minilm::enabled() || self.session.accounts.is_empty() {
            return;
        }
        if let Some(index) = self.session.active().selected {
            let mode = if self.connection.auto_a0 {
                minilm::Check::Automatic
            } else if self.connection.checks.unused()
                && self
                    .connection
                    .account
                    .as_ref()
                    .is_none_or(|a| a.verdicts.is_none())
            {
                return;
            } else {
                minilm::Check::Cached
            };
            self.request_a0(self.analysis_key(index), mode, cx);
        }
    }

    fn request_a0(&mut self, key: AnalysisKey, mode: minilm::Check, cx: &ComponentContext<Self>) {
        if !self.check_pending(key)
            && self.analysis_current(key)
            && let Some(item) = self.session.active().items.get(key.index)
            && let Some(blocks) = &item.html
        {
            let id = item.mail.id.clone();
            let subject = item.mail.subject.clone();
            let body = crate::html::citation(blocks);
            let cache = self.connection.checks.clone();
            let store = self
                .connection
                .account
                .as_ref()
                .and_then(|a| a.verdicts.clone());
            self.a0_result = None;
            self.computed_ms = None;
            self.a0_diagnostics = None;
            self.a0_task = Some((
                key,
                cx.spawn_background(move |_| {
                    let mut elapsed = None;
                    let mut details = None;
                    let result =
                        cache.lookup_with(store.as_deref(), &id, &subject, &body, mode, |s, b| {
                            let started = std::time::Instant::now();
                            let result = minilm::analyze(s, b);
                            elapsed = Some(started.elapsed().as_millis());
                            result.map(|(row, stats)| {
                                details = Some(std::sync::Arc::new(stats));
                                row
                            })
                        });
                    Command::A0Ready(key, result, details, elapsed)
                }),
            ));
        }
    }

    fn check_pending(&self, key: AnalysisKey) -> bool {
        self.a0_task
            .as_ref()
            .is_some_and(|(active, _)| *active == key)
    }
    fn analysis_current(&self, key: AnalysisKey) -> bool {
        !self.calendar && self.matches_reader(key)
    }
    fn matches_reader(&self, key: AnalysisKey) -> bool {
        minilm::enabled()
            && self.analysis_key(key.index) == key
            && !self.session.accounts.is_empty()
            && self.session.active().selected == Some(key.index)
            && self.connection.body_task.is_none()
            && self.connection.body_error.is_none()
    }
}

pub struct Client {
    a0_task: Option<(AnalysisKey, ComponentTask)>,
    a0_result: Option<(AnalysisKey, Option<minilm::Row>)>,
    computed_ms: Option<u128>,
    a0_diagnostics: Option<std::sync::Arc<minilm::Diagnostics>>,
    inspector: inspector::State,
    connection: connected::Connection,
    parked: Option<Box<(connected::Connection, Session)>>,
    bridge_restore: Option<ComponentTask>,
    bridge_error: Option<(
        crate::connection::Failure,
        Option<crate::credentials::proton::Saved>,
    )>,
    lang: Language,
    session: Session,
    width: f64,
    live_links: bool,
    review: Option<(std::sync::Arc<crate::html::Review>, bool)>,
    compact_images: bool,
    logo: bool,
    calendar: bool,
    period: calendar::Period,
    spiral: bool,
    clock: Option<ComponentTask>,
    selected_event: Option<String>,
    spiral_mark: Option<String>,
    spiral_preview: Option<String>,
    folded: bool,
    addresses: bool,
    initials: bool,
    theme: WindowTheme,
    to: ElementRef<TextBox>,
    body: ElementRef<TextBox>,
    row_refs: mail::RowRefs,
    row_source: std::cell::RefCell<Option<mail::CachedRows>>,
    row_focus: Option<ComponentTask>,
}

fn hbox(gap: f64) -> StackPanel {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(gap)
        .vertical_alignment(VerticalAlignment::Center)
}
fn inline(value: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(value)
        .text_trimming(TextTrimming::CharacterEllipsis)
        .max_lines(1)
        .vertical_alignment(VerticalAlignment::Center)
}
fn text(value: impl AsRef<str>) -> TextBlock {
    TextBlock::new()
        .text(value)
        .text_wrapping(TextWrapping::Wrap)
        .is_text_selection_enabled(true)
}
fn title(value: impl AsRef<str>) -> TextBlock {
    inline(value)
        .font_size(18.)
        .font_weight(FontWeight::SEMI_BOLD)
}
fn icon(symbol: Symbol) -> SymbolIcon {
    SymbolIcon::new()
        .symbol(symbol)
        .vertical_alignment(VerticalAlignment::Center)
}
fn tool(symbol: Symbol, label: &str, show: bool) -> Button {
    let child: View = if show {
        hbox(8.).children((icon(symbol), inline(label))).into()
    } else {
        icon(symbol).into()
    };
    Button::new()
        .automation_name(label)
        .min_width(32.)
        .min_height(32.)
        .padding(Thickness::xy(if show { 10. } else { 5. }, 5.))
        .style(ButtonStyle::Subtle)
        .content(child)
}
fn labeled(symbol: Symbol, label: &str, show: bool, callback: Callback<()>) -> View {
    tool(symbol, label, show).on_click(callback).tooltip(label)
}
fn sender_name(item: &Item, l: Language) -> String {
    if matches!(item.folder, Folder::Sent | Folder::Drafts) && !item.to.is_empty() {
        format!("{} · {}", l.pick("Komu", "To"), item.to)
    } else if item.mail.name.is_empty() {
        item.mail.from.clone()
    } else {
        item.mail.name.clone()
    }
}
fn subject(item: &Item, l: Language) -> &str {
    if item.mail.subject.trim().is_empty() {
        l.pick("(bez předmětu)", "(no subject)")
    } else {
        &item.mail.subject
    }
}
const AZURE: Color = Color::rgb(0, 120, 185);
const PALE: Color = Color::rgb(223, 243, 255);
const WHITE: Color = Color::rgb(255, 255, 255);

fn selection(theme: WindowTheme) -> Color {
    // System can switch at runtime. Over white this composites to #DFF3FF.
    if theme == WindowTheme::Light {
        PALE
    } else {
        Color::argb(32, 0, 159, 255)
    }
}

fn initials(name: &str, size: f64) -> Border {
    let mut parts = name.split_whitespace();
    let mut letters = String::new();
    for part in [parts.next(), parts.next_back()].into_iter().flatten() {
        if let Some(ch) = part.chars().find(|c| c.is_alphanumeric()) {
            letters.extend(ch.to_uppercase().take(1));
        }
    }
    Border::new()
        .width(size)
        .height(size)
        .corner_radius(size / 2.)
        .background(PALE)
        .content(
            inline(letters)
                .font_size(size * 0.39)
                .font_weight(FontWeight::SEMI_BOLD)
                .foreground(Color::rgb(0, 91, 146))
                .horizontal_alignment(HorizontalAlignment::Center),
        )
}

fn compose_button(label: &str, show: bool) -> Button {
    tool(Symbol::Add, label, show)
        .style(ButtonStyle::Accent)
        .background(AZURE)
        .resource_overrides(
            ResourceOverrides::new()
                .set("AccentButtonForeground", WHITE)
                .set("AccentButtonForegroundPointerOver", WHITE)
                .set("AccentButtonBackgroundPointerOver", Color::rgb(0, 100, 159))
                .set("AccentButtonBackgroundPressed", Color::rgb(0, 83, 133))
                .set("AccentButtonForegroundPressed", WHITE),
        )
}

fn mail_tab(label: &str, active: bool, theme: WindowTheme, show: bool, button: Button) -> View {
    if !active {
        return Border::new()
            .padding(Thickness::new(0., 0., 0., 3.))
            .content(button)
            .into();
    }
    let ink = if theme == WindowTheme::Dark {
        Color::rgb(112, 207, 255)
    } else {
        AZURE
    };
    let mail = FontIcon::new()
        .glyph("\u{e715}")
        .font_size(18.)
        .foreground(ink);
    let content: View = if show {
        hbox(8.)
            .children((
                mail,
                inline(label)
                    .foreground(ink)
                    .font_weight(FontWeight::SEMI_BOLD),
            ))
            .into()
    } else {
        mail.into()
    };
    Border::new()
        .border_thickness(Thickness::new(0., 0., 0., 3.))
        .border_brush(AZURE)
        .content(button.content(content))
        .into()
}

fn tab(label: &str, symbol: Symbol, active: bool, callback: Callback<()>) -> View {
    let b = Border::new().content(tool(symbol, label, true).on_click(callback));
    if active {
        b.border_thickness(Thickness::new(0., 0., 0., 3.))
            .border_brush(ThemeBrush::Accent)
            .into()
    } else {
        b.padding(Thickness::new(0., 0., 0., 3.)).into()
    }
}

type Ctx = ViewContext<Client>;

impl Component for Client {
    type Input = Options;
    type Message = Command;
    fn create(options: &Options, cx: &ComponentContext<Self>) -> Self {
        let mut session = Session::default();
        if let Some(n) = options.fixture {
            session = Session::localized(options.lang);
            session.dispatch(0, Action::Open(n + 3));
        }
        let mut connection = connected::Connection::default();
        if options.delivery {
            connection.address = crate::credentials::saved_address(*options).unwrap_or_default();
        }
        if !options.delivery
            && options.fixture.is_none()
            && (!options.offline_test || options.session_test.is_some())
        {
            let options = *options;
            connection.restoring = true;
            connection.task = Some(cx.spawn_background(move |_| {
                Command::Network(connected::Request::Restored(
                    crate::connection::Account::restore(options),
                ))
            }));
        }
        Self {
            connection,
            parked: None,
            bridge_error: None,
            bridge_restore: (!options.offline_test
                && !options.delivery
                && options.fixture.is_none())
            .then(|| {
                cx.spawn_background(move |_| {
                    Command::Network(connected::Request::BridgeRestored(
                        crate::credentials::proton::restore(),
                    ))
                })
            }),
            a0_task: None,
            a0_result: None,
            computed_ms: None,
            a0_diagnostics: None,
            inspector: Default::default(),
            lang: options.lang,
            live_links: !options.offline_test && options.fixture.is_none(),
            review: None,
            compact_images: false,
            logo: false,
            session,
            width: options.width as f64,
            calendar: false,
            period: calendar::Period::new(chrono::Local::now().date_naive(), false),
            spiral: false,
            clock: None,
            selected_event: None,
            spiral_mark: None,
            spiral_preview: None,
            folded: false,
            addresses: false,
            initials: true,
            theme: if options.dark {
                WindowTheme::Dark
            } else if options.fixture.is_some() {
                WindowTheme::Light
            } else {
                WindowTheme::System
            },
            to: ElementRef::new(),
            body: ElementRef::new(),
            row_refs: Default::default(),
            row_source: Default::default(),
            row_focus: None,
        }
    }
    fn update(&mut self, cmd: Command, cx: &ComponentContext<Self>) {
        if !matches!(
            &cmd,
            Command::InspectMessage(..)
                | Command::Resize(_)
                | Command::Ignore
                | Command::Clock
                | Command::A0Ready(..)
                | Command::Network(
                    connected::Request::Attachments(..)
                        | connected::Request::PollInbox(_)
                        | connected::Request::Arrivals(..)
                )
        ) {
            self.inspector.target = None;
            self.inspector.focus_request = None;
        }
        if !matches!(
            &cmd,
            Command::Resize(_)
                | Command::ConfirmLink(_)
                | Command::Ignore
                | Command::Clock
                | Command::Draft(_)
                | Command::Network(
                    connected::Request::PollInbox(_) | connected::Request::Arrivals(..)
                )
                | Command::SpiralMark(..)
        ) {
            self.review = None;
        }
        match cmd {
            Command::InspectMessage(key, open) => self.inspect_message(key, open),
            Command::Reporting(event) => self.report_event(event, cx),
            Command::Draft(saving::Job::Enable(epoch, _)) if epoch != self.session.epoch => {}
            Command::Draft(_)
                if self
                    .connection
                    .account
                    .as_ref()
                    .is_some_and(crate::connection::Account::is_proton) => {}
            Command::Draft(job) => self.connection.save_job(job, cx),
            Command::Resize(size) => self.width = size.width.max(360.),
            Command::UnsavedClose | Command::Network(connected::Request::Disconnect)
                if self
                    .connection
                    .writing
                    .as_ref()
                    .is_some_and(|d| d.sending.is_some()) => {}
            Command::UnsavedClose if self.parked_draft() => {
                if self.can_switch() {
                    self.switch_mailbox(cx);
                    if let Some(draft) = self.connection.writing.as_mut() {
                        draft.visible = true;
                        draft.confirming = Some(unsaved::Intent::Exit);
                        self.connection.edit_version += 1;
                    }
                }
            }
            Command::UnsavedClose | Command::Network(connected::Request::Disconnect)
                if self
                    .connection
                    .writing
                    .as_ref()
                    .is_some_and(|d| d.guard.dirty.get()) =>
            {
                let link = &mut self.connection;
                if let Some(draft) = link.writing.as_mut().filter(|d| d.confirming.is_none()) {
                    draft.confirming = Some(if matches!(cmd, Command::UnsavedClose) {
                        unsaved::Intent::Exit
                    } else {
                        unsaved::Intent::Disconnect
                    });
                    draft.visible = true;
                    link.edit_version += 1;
                }
            }
            Command::UnsavedClose => {}
            Command::Network(request) => {
                if cx.input().fixture.is_none() {
                    self.handle_request(request, cx);
                }
            }
            Command::ChooseBridgeSender(epoch, version, index) => {
                let link = &mut self.connection;
                if epoch != self.session.epoch || version != link.edit_version {
                    return;
                }
                let Some(from) = link
                    .account
                    .as_ref()
                    .and_then(|a| a.bridge_senders())
                    .and_then(|mut s| s.nth(index))
                else {
                    return;
                };
                let Some(draft) = link.writing.as_mut().filter(|d| {
                    d.visible
                        && d.sending.is_none()
                        && d.confirming.is_none()
                        && d.send_error != Some(crate::bridge::Error::Uncertain)
                }) else {
                    return;
                };
                if draft.item.mail.from != from {
                    draft.item.mail.from = from.to_owned();
                    draft.item.approved = false;
                    draft.send_error = None;
                    draft.guard.dirty.set(true);
                    link.edit_version += 1;
                }
            }
            Command::SendBridge(epoch, version)
                if self.session.epoch == epoch && self.connection.edit_version == version =>
            {
                let link = &mut self.connection;
                let Some(account) = link.account.clone().filter(|a| a.is_proton()) else {
                    return;
                };
                let Some(draft) = link.writing.as_mut().filter(|d| {
                    d.visible
                        && d.sending.is_none()
                        && d.confirming.is_none()
                        && d.send_error != Some(crate::bridge::Error::Uncertain)
                }) else {
                    return;
                };
                let item = &draft.item;
                if !account
                    .bridge_senders()
                    .is_some_and(|mut senders| senders.any(|s| s == item.mail.from))
                    || (item.review && !item.approved)
                {
                    return;
                }
                let Some(recipients) = crate::mailbox::draft_recipients(item)
                    .filter(|r| r.iter().any(|v| !v.is_empty()))
                else {
                    draft.send_error = Some(crate::bridge::Error::Configuration);
                    return;
                };
                let msg = crate::bridge::Outgoing {
                    sender: item.mail.from.clone(),
                    recipients,
                    subject: item.mail.subject.clone(),
                    text: crate::graph::drafts::visible_body(item),
                };
                // Retire commands queued by the previous button, even if a rejection
                // finishes before a second click reaches the UI thread.
                link.edit_version += 1;
                let version = link.edit_version;
                draft.send_error = None;
                draft.sending = Some(cx.spawn_background(move |_| {
                    Command::BridgeSent(epoch, version, account.send_bridge(&msg))
                }));
            }
            Command::BridgeSent(epoch, version, result)
                if self.session.epoch == epoch && self.connection.edit_version == version =>
            {
                let link = &mut self.connection;
                if let Some(draft) = link.writing.as_mut().filter(|d| d.sending.is_some()) {
                    draft.sending = None;
                    match result {
                        Ok(()) => {
                            draft.guard.dirty.set(false);
                            link.writing = None;
                            link.sent = true;
                            link.error = None;
                        }
                        Err(error) => draft.send_error = Some(error),
                    }
                }
            }
            Command::Working(..)
                if self
                    .connection
                    .writing
                    .as_ref()
                    .is_some_and(|d| d.sending.is_some()) => {}
            Command::Working(epoch, version, action) => {
                let link = &mut self.connection;
                if epoch != self.session.epoch || version != link.edit_version {
                    return;
                }
                let Some(draft) = link.writing.as_mut().filter(|d| d.visible) else {
                    return;
                };
                match action {
                    Action::Confirm(_, discard) if draft.confirming.is_some() => {
                        let intent = draft.confirming.take();
                        if discard {
                            link.writing = None;
                            match intent {
                                Some(unsaved::Intent::Exit) => {
                                    let _ = cx.close_window();
                                }
                                Some(unsaved::Intent::Disconnect) => {
                                    self.handle_request(connected::Request::Disconnect, cx)
                                }
                                _ => {}
                            }
                        }
                    }
                    _ if draft.confirming.is_some() => {}
                    Action::Cancel => draft.confirming = Some(unsaved::Intent::Discard),
                    Action::Close => draft.visible = false,
                    Action::Edit(_, field, value) => {
                        let prior = match field {
                            Field::To => &draft.item.to,
                            Field::Cc => &draft.item.cc,
                            Field::Bcc => &draft.item.bcc,
                            Field::Subject => &draft.item.mail.subject,
                            Field::Body => &draft.item.body,
                        };
                        if prior == &value {
                            return;
                        }
                        draft.guard.dirty.set(true);
                        draft.item.edit(field, value);
                        if draft.send_error != Some(crate::bridge::Error::Uncertain) {
                            draft.send_error = None;
                        }
                        draft.sync.changed(cx);
                    }
                    Action::ApproveRecipients(_) if draft.item.review => draft.item.approved = true,
                    _ => {}
                }
            }
            // Drain the pending request even while a composer or calendar covers
            // the reader. A folder change invalidates the key independently.
            Command::A0Ready(key, result, details, elapsed) if self.check_pending(key) => {
                self.a0_task = None;
                if self.matches_reader(key) {
                    self.computed_ms = elapsed;
                    self.a0_diagnostics = details;
                    self.a0_result = result.map(|row| (key, row));
                }
            }
            Command::A0Ready(..) => {}
            _ if self.session.accounts.is_empty() || self.connection.task.is_some() => {}
            _ if self.connection.writing.as_ref().is_some_and(|d| d.visible) => {}
            Command::ResumeDraft(..) | Command::Prepare(..) | Command::DraftLoaded(..)
                if self.parked_draft() => {}
            Command::ResumeDraft(epoch, request, i)
            | Command::DraftLoaded(epoch, request, i, _) => {
                let link = &mut self.connection;
                let a = self.session.active();
                if self.session.epoch != epoch
                    || self.calendar
                    || !link.directories.is_empty()
                    || link.body_request != request
                    || link.writing.is_some()
                    || a.selected != Some(i)
                    || link.task.is_some()
                    || cx.input().delivery
                    || cx.input().fixture.is_some()
                    || a.items
                        .get(i)
                        .is_none_or(|item| item.folder != Folder::Drafts)
                {
                    return;
                }
                let Some(account) = link
                    .account
                    .as_ref()
                    .filter(|a| a.folder == Folder::Drafts && a.search.is_none())
                else {
                    return;
                };
                if let Command::DraftLoaded(_, _, _, result) = cmd {
                    if link.resume_task.take().is_none() {
                        return;
                    }
                    link.resume_failed = true;
                    let Some(mut item) = a.prepare(&Action::Write) else {
                        return;
                    };
                    let Some(version) = result.and_then(|data| data.apply(&mut item)) else {
                        return;
                    };
                    link.resume_failed = false;
                    link.writing = Some(connected::WorkingDraft {
                        sending: None,
                        send_error: None,
                        sync: saving::State::resumed(version),
                        item,
                        original: None,
                        visible: true,
                        confirming: None,
                        guard: unsaved::watch(cx),
                    });
                    link.edit_version += 1;
                    link.pictures = Default::default();
                    self.logo = false;
                } else if link.resume_task.is_none() {
                    link.resume_failed = false;
                    let account = account.clone();
                    link.resume_task = Some(cx.spawn_background(move |_| {
                        Command::DraftLoaded(
                            epoch,
                            request,
                            i,
                            account.resume_draft(i).ok().map(std::sync::Arc::new),
                        )
                    }));
                }
            }
            Command::Prepare(epoch, action) => {
                self.connection.resume_task = None;
                let link = &mut self.connection;
                if epoch != self.session.epoch
                    || link.account.is_none()
                    || self.calendar
                    || !link.directories.is_empty()
                {
                    return;
                }
                if let Some(draft) = link.writing.as_mut() {
                    if !matches!(action, Action::Write) {
                        return;
                    }
                    draft.visible = true;
                    draft.confirming = None;
                } else {
                    if !matches!(action, Action::Write)
                        && (link.body_task.is_some() || link.body_error.is_some())
                    {
                        return;
                    }
                    let a = self.session.active();
                    let Some(mut item) = a.prepare(&action) else {
                        return;
                    };
                    let original = item.source.map(|i| a.items[i].clone());
                    if matches!(action, Action::Reply(_) | Action::ReplyAll(_))
                        && let Some(account) = link.account.as_ref().filter(|a| a.is_proton())
                        && let Some(source) = original.as_ref()
                    {
                        item.mail.from = account
                            .bridge_reply_sender(&source.mail)
                            .unwrap_or_default()
                            .to_owned();
                    }
                    link.writing = Some(connected::WorkingDraft {
                        sending: None,
                        send_error: None,
                        sync: Default::default(),
                        item,
                        original,
                        visible: true,
                        confirming: None,
                        guard: unsaved::watch(cx),
                    });
                }
                link.edit_version += 1;
                link.pictures = Default::default();
                self.logo = false;
            }
            Command::CancelLink => {}
            Command::CheckLink(epoch, index, choice) => {
                let a = self.session.active();
                if epoch == self.session.epoch
                    && a.selected == Some(index)
                    && !self.calendar
                    && self.connection.body_task.is_none()
                    && self.connection.body_error.is_none()
                    && self.connection.error.is_none()
                    && let Some(doc) = a.items.get(index).and_then(|item| item.html.as_ref())
                    && crate::html::domains::collect(doc)
                        .iter()
                        .any(|d| d.reviews.contains(&choice))
                {
                    self.review = Some((std::sync::Arc::new(choice), false));
                }
            }
            Command::ConfirmLink(ticket) => {
                if let Some((current, false)) = self.review.take()
                    && std::sync::Arc::ptr_eq(&current, &ticket)
                    && !self.calendar
                    && self.connection.error.is_none()
                    && self.connection.body_error.is_none()
                    && self.connection.body_task.is_none()
                    && !cx.input().offline_test
                    && cx.input().fixture.is_none()
                    && self.connection.account.is_some()
                    && self.session.active().read_only
                    && let Some(doc) = self
                        .session
                        .active()
                        .selected
                        .and_then(|i| self.session.active().items.get(i))
                        .and_then(|item| item.html.as_ref())
                    && crate::html::domains::collect(doc)
                        .iter()
                        .any(|d| d.reviews.contains(&current))
                    && let Some(url) = crate::html::domains::https(&current.address)
                    && url == current.address
                    // The pinned Windows backend uses ShellExecuteExW only
                    // on the detached path. Never pass mail URLs to a shell.
                    && open::that_detached(url).is_err()
                {
                    self.review = Some((current, true));
                }
            }
            Command::ImageLayout(epoch, id, compact) => {
                if self.session.epoch == epoch && self.session.active().selected == Some(id) {
                    self.compact_images = compact;
                }
            }
            Command::Logo(epoch, id) => {
                if self.session.epoch == epoch
                    && self.session.active().selected == Some(id)
                    && self.session.current == 0
                    && id == 3
                {
                    self.logo = true;
                }
            }
            Command::Calendar(value) => {
                self.clear_spiral_mark();
                self.connection.refreshed = false;
                if !value && self.connection.account.is_some() {
                    self.connection.body_task = None;
                    self.connection.body_error = None;
                    self.connection.attachment_task = None;
                    self.connection.pictures = Default::default();
                    self.session.dispatch(self.session.epoch, Action::Close);
                    self.connection.error = None;
                }
                self.select_event(None, cx);
                self.calendar = value;
                self.spiral = false;
                self.clock = None;
                if value {
                    self.period = calendar::Period::new(chrono::Local::now().date_naive(), false);
                    self.load_period(cx);
                } else {
                    self.connection.period_task = None;
                }
            }
            Command::Day(day) => {
                if self.period.selected != day {
                    self.clear_spiral_mark();
                }
                self.spiral = true;
                let first = self.period.first;
                self.period = self.period.select(day);
                self.select_event(None, cx);
                if first != self.period.first {
                    self.load_period(cx);
                }
                self.schedule_clock(cx);
            }
            Command::Period(direction) => {
                self.clear_spiral_mark();
                self.select_event(None, cx);
                self.period = if direction == 0 {
                    calendar::Period::new(chrono::Local::now().date_naive(), self.period.week)
                } else {
                    self.period.shift(direction)
                };
                self.load_period(cx);
            }
            Command::Clock => {
                if self.calendar && self.spiral {
                    self.schedule_clock(cx)
                }
            }
            Command::Week(value) => {
                self.clear_spiral_mark();
                self.spiral = false;
                self.clock = None;
                let first = self.period.first;
                self.period = calendar::Period::new(self.period.selected, value);
                self.select_event(None, cx);
                if self.period.first != first {
                    self.load_period(cx);
                }
            }
            Command::SelectEvent(id) => {
                self.select_event(id, cx);
                self.spiral_preview = None;
                if self.spiral && self.selected_event.is_some() {
                    self.spiral_mark.clone_from(&self.selected_event);
                }
            }
            Command::SpiralMark(epoch, request, id) => {
                if self.calendar
                    && self.spiral
                    && self.selected_event.is_none()
                    && self.session.epoch == epoch
                    && self.connection.event_request == request
                    && self.connection.period_task.is_none()
                {
                    self.spiral_preview = id;
                }
            }
            Command::Account(i) => {
                self.clear_spiral_mark();
                self.connection.pictures = Default::default();
                self.logo = false;
                self.select_event(None, cx);
                self.session.switch(i);
            }
            Command::Fold => self.folded = !self.folded,
            Command::Addresses => self.addresses = !self.addresses,
            Command::Initials => self.initials = !self.initials,
            Command::CheckA0(key) => self.request_a0(key, minilm::Check::Manual, cx),
            Command::SetAutoA0(key, enabled) => {
                if self.analysis_current(key)
                    && (!enabled || !self.check_pending(key))
                    && self.connection.auto_a0 != enabled
                {
                    self.connection.auto_a0 = enabled;
                    if enabled && !self.a0_result.is_some_and(|(k, _)| k == key) {
                        self.request_a0(key, minilm::Check::Automatic, cx);
                    }
                }
            }
            Command::MiniLm => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe)
                        .args(["--minilm", "--lang", self.lang.pick("cs", "en")])
                        .spawn();
                }
            }
            Command::Theme(t) => self.theme = t,
            Command::FocusRow(epoch, revision, id) => {
                if self.session.epoch == epoch
                    && self.session.revision == revision
                    && !self.calendar
                    && self.connection.account.is_none()
                {
                    self.row_focus = None;
                    let _ = self.row_refs.button(id).request_focus();
                }
            }
            Command::RowMove(epoch, revision, i, folder) => {
                if self.calendar || self.connection.account.is_some() {
                    return;
                }
                self.row_focus = self
                    .session
                    .move_focused(epoch, revision, i, folder)
                    .map(|id| {
                        // ItemsRepeater materializes replacement buttons after layout.
                        let revision = self.session.revision;
                        cx.spawn_background(move |_| {
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            Command::FocusRow(epoch, revision, id)
                        })
                    });
            }
            Command::Mail(epoch, action) => {
                if let Action::Folder(folder) = &action
                    && self.connection.account.is_some()
                    && self.session.epoch == epoch
                {
                    self.handle_request(connected::Request::OpenFolder(*folder), cx);
                    return;
                }
                if self.session.epoch == epoch
                    && matches!(action, Action::Write | Action::Folder(_))
                {
                    self.calendar = false;
                }
                if let Action::Open(i) = action
                    && self.connection.account.is_some()
                    && epoch == self.session.epoch
                    && self.session.active().visible.contains(&i)
                {
                    if self.session.active().selected == Some(i)
                        && self.connection.body_error.is_none()
                        && self.connection.error.is_none()
                    {
                        return;
                    }
                    self.session.dispatch(epoch, Action::Open(i));
                    self.load_body(i, cx);
                    return;
                }
                let before = self.session.active().selected;
                self.session.dispatch(epoch, action);
                if self.session.active().selected != before {
                    self.connection.body_task = None;
                    self.connection.body_error = None;
                    self.connection.attachment_task = None;
                    self.connection.pictures = Default::default();
                    self.logo = false;
                }
            }
            Command::Ignore | Command::SendBridge(..) | Command::BridgeSent(..) => {}
        }
    }

    fn view(&self, options: &Options, cx: &mut Ctx) -> View {
        let l = self.lang;
        if self.session.accounts.is_empty()
            || self.calendar
            || !self.connection.directories.is_empty()
        {
            self.row_source.take();
        }

        cx.on_window_size(cx.callback(Command::Resize));
        let name = l.pick("Pošta a kalendář", "Mail and Calendar");
        let suffix = options
            .fixture
            .map(|n| format!(" · HTML {}", n + 1))
            .unwrap_or_default();
        if options.fixture.is_some() {
            cx.window_title(format!(
                "{} · {} · Demo{suffix}",
                name,
                self.session.active().address
            ));
        } else {
            cx.window_title(name);
        }
        cx.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .theme(self.theme)
                .client_size(options.width as f64, 800.)
                .constraints(WindowConstraints {
                    min_width: Some(360.),
                    min_height: Some(380.),
                    ..Default::default()
                }),
        );
        if self.session.accounts.is_empty() {
            return self.landing(
                cx,
                options.offline_test,
                options.session_test.is_some(),
                options.delivery,
            );
        }
        let a = self.session.active();
        if let Some(draft) = self.connection.writing.as_ref().filter(|d| d.visible) {
            let focus = if draft.item.to.is_empty() {
                self.to.clone()
            } else {
                self.body.clone()
            };
            cx.use_effect("focus-working", self.connection.edit_version, move || {
                let _ = focus.request_focus();
                None
            });
            return self.working_editor(cx, draft, options);
        }
        let layout = Layout::new(self.width, self.folded);
        self.inspector.focus(cx);
        let draft = a
            .selected
            .filter(|i| a.items[*i].folder == Folder::Drafts && !a.read_only && !self.calendar);
        let focus = draft.map(|i| {
            if a.items[i].to.is_empty() {
                self.to.clone()
            } else {
                self.body.clone()
            }
        });
        cx.use_effect("focus-draft", (self.session.epoch, draft), move || {
            if let Some(target) = focus {
                let _ = target.request_focus();
            }
            None
        });
        let mut rows = if a.read_only {
            vec![
                self.read_header(cx, options.offline_test),
                self.read_commands(cx),
            ]
        } else {
            vec![self.header(cx), self.commands(cx)]
        };
        // Keep a stable child slot for the search row even when search
        // moves into the title bar or into the single-pane list.
        let single = layout.nav == 0.;
        let mut search = Border::new().grid_row(2);
        if !self.calendar
            && !single
            && a.read_only
            && self.width <= 840.
            && self.connection.directories.is_empty()
        {
            search = search
                .margin(Thickness::xy(10., 4.))
                .content(self.search(cx));
        }
        rows.push(search.into());
        let work: View = if let Some(page) = self.connection.directories.last() {
            self.folder_page(cx, page)
        } else if self.calendar {
            if let Some(account) = &self.connection.account {
                self.read_calendar(cx, account)
            } else {
                self.calendar_view(cx)
            }
        } else {
            // Keep the list and its scroll anchor mounted across resizes.
            // A zero-width column clips the inactive pane without changing
            // the list's viewport height when a message opens.
            let reading = single && a.selected.is_some();
            let mut local_search = Border::new();
            let mut folders = Border::new();
            let mut frame = Border::new().grid_column(1);
            let mut detail = Border::new().grid_column(2);
            if single {
                local_search = local_search
                    .margin(Thickness::xy(10., 4.))
                    .content(self.search(cx).is_enabled(!reading));
            } else {
                folders = folders.content(self.folders(cx, layout.nav));
                frame = frame
                    .margin(Thickness::new(0., 0., 8., 0.))
                    .corner_radius(8.)
                    .border_brush(ThemeBrush::CardStroke)
                    .border_thickness(1.)
                    .background(ThemeBrush::CardBackground);
                detail = detail.background(ThemeBrush::CardBackground);
            }
            if !single || reading {
                detail = detail.content(self.detail(cx, layout.reader));
            }
            let mut list = Grid::new()
                .width(layout.list)
                .horizontal_alignment(HorizontalAlignment::Left)
                .rows([G::Auto, G::STAR])
                .children((
                    local_search,
                    Border::new()
                        .grid_row(1)
                        .content(self.list(cx, layout.list)),
                ));
            if reading {
                list = list.is_hit_test_visible(false).opacity(0.);
            }
            let columns = if reading {
                [G::Pixel(0.), G::Pixel(0.), G::STAR]
            } else if single {
                [G::STAR, G::Pixel(0.), G::Pixel(0.)]
            } else {
                [G::Pixel(layout.list), G::Pixel(1.), G::STAR]
            };
            let panel = Grid::new().columns(columns).children((
                list,
                Border::new()
                    .grid_column(1)
                    .background(ThemeBrush::CardStroke),
                detail,
            ));
            Grid::new()
                .columns([G::Pixel(layout.nav), G::STAR])
                .children((folders, frame.content(panel)))
                .into()
        };
        rows.push(
            Grid::new()
                .grid_row(3)
                .keyed_children([keyed(
                    if a.read_only {
                        format!(
                            "{}-{}-{}-{}",
                            a.address,
                            a.folder as usize,
                            self.connection.directories.len(),
                            if a.folder == Folder::Other {
                                self.session.epoch
                            } else {
                                0
                            }
                        )
                    } else {
                        self.session.epoch.to_string()
                    },
                    work,
                )])
                .into(),
        );
        rows.push(if a.read_only {
            self.read_status(cx)
        } else {
            self.status(cx)
        });
        let root = Grid::new()
            .rows([G::Auto, G::Auto, G::Auto, G::STAR, G::Auto])
            .children(rows);
        if let Some(i) = a.confirmation {
            let item = &a.items[i];
            let epoch = self.session.epoch;
            root.content_dialog(
                ContentDialog::new()
                    .title(l.pick("Nahlásit spam?", "Report spam?"))
                    .is_open(true)
                    .content(StackPanel::new().spacing(10.).children((
                        text(&a.address),
                        text(subject(item, l)).font_weight(FontWeight::SEMI_BOLD),
                        text(&item.mail.from),
                        text(l.pick(
                            "Ukázka přesune zprávu do nevyžádané pošty. Hlášení se nikam neodešle.",
                            "This demo moves the message to Junk. No report leaves the app.",
                        )),
                    )))
                    .primary_button_text(l.pick("Nahlásit", "Report"))
                    .secondary_button_text(l.pick("Jen přesunout", "Move only"))
                    .close_button_text(l.pick("Zrušit", "Cancel"))
                    .default_button(ContentDialogButton::Close)
                    .on_closed(cx.callback(move |result| {
                        Command::Mail(
                            epoch,
                            match result {
                                ContentDialogResult::Primary => Action::Confirm(i, true),
                                ContentDialogResult::Secondary => Action::Confirm(i, false),
                                _ => Action::Cancel,
                            },
                        )
                    })),
            )
        } else {
            root.into()
        }
    }
}

impl Client {
    fn act(&self, cx: &Ctx, action: Action) -> Callback<()> {
        cx.message(Command::Mail(self.session.epoch, action))
    }

    fn search(&self, cx: &Ctx) -> TextBox {
        let online = self
            .connection
            .account
            .as_ref()
            .is_some_and(|a| a.is_live());
        let label = if online {
            self.lang
                .pick("Odesílatel, předmět nebo obsah", "Sender, subject or body")
        } else if self.session.active().read_only {
            self.lang
                .pick("Hledat v načtených hlavičkách", "Search loaded headers")
        } else {
            self.lang.pick("Hledat v účtu", "Search this account")
        };
        let epoch = self.session.epoch;
        TextBox::new()
            .placeholder_text(label)
            .automation_name(label)
            .automation_id("Search")
            .text(if online {
                &self.connection.search.draft
            } else {
                &self.session.active().query
            })
            .on_text_changed(cx.callback(move |s: Rc<str>| {
                if online {
                    Command::Network(connected::Request::Query(epoch, s.to_string()))
                } else {
                    Command::Mail(epoch, Action::Search(s.to_string()))
                }
            }))
    }

    fn header(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let a = self.session.active();
        let account_type = if self.session.current == 0 {
            l.pick("Pracovní", "Work")
        } else {
            l.pick("Osobní", "Personal")
        };
        let label = if self.width > 940. {
            format!("{account_type} · {}", a.address)
        } else {
            a.address.clone()
        };
        let menu = Menu::new(
            self.session
                .accounts
                .iter()
                .enumerate()
                .map(|(i, account)| {
                    let mark = if i == self.session.current {
                        "✓ "
                    } else {
                        ""
                    };
                    MenuItem::item(i.to_string(), format!("{mark}{}", account.address))
                }),
            cx.callback(|k: Key| {
                k.as_str()
                    .and_then(|s| s.parse().ok())
                    .map_or(Command::Ignore, Command::Account)
            }),
        );
        let account = DropDownButton::new()
            .automation_name(format!(
                "{} · {}",
                l.pick("Přepnout účet", "Switch account"),
                a.address
            ))
            .content(inline(&label))
            .menu(menu);
        let mut bar = TitleBar::new().right_header(account).min_height(50.);
        if self.width >= 540. {
            bar = bar
                .icon(Icon::symbol(Symbol::Mail))
                .title(l.pick("Pošta a kalendář", "Mail and Calendar"));
        }
        if self.width > 680. && !self.calendar {
            bar = bar.content(self.search(cx).width((self.width - 560.).clamp(124., 365.)));
        }
        bar.into()
    }

    fn commands(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let epoch = self.session.epoch;
        let mut tabs = Vec::new();
        if !self.calendar {
            let label = l.pick("Složky", "Folders");
            let menu = tool(Symbol::GlobalNavigationButton, label, false);
            tabs.push(if self.width >= 780. {
                menu.on_click(cx.message(Command::Fold)).tooltip(label)
            } else {
                menu.menu(Menu::new(
                    Folder::ALL.map(|f| MenuItem::item((f as usize).to_string(), f.label(l))),
                    cx.callback(move |key: Key| {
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
        let mail = l.pick("Pošta", "Mail");
        tabs.push(mail_tab(
            mail,
            !self.calendar,
            self.theme,
            true,
            tool(Symbol::Mail, mail, true).on_click(cx.message(Command::Calendar(false))),
        ));
        tabs.push(tab(
            l.pick("Kalendář", "Calendar"),
            Symbol::Calendar,
            self.calendar,
            cx.message(Command::Calendar(true)),
        ));
        let mut actions = vec![];
        if !self.calendar {
            let new = l.pick("Nová zpráva", "New message");
            actions.push(
                compose_button(new, self.width >= 550.)
                    .automation_id("Compose")
                    .on_click(self.act(cx, Action::Write))
                    .tooltip(new),
            );
        }
        let on = |flag: bool, label: &str| format!("{}{}", if flag { "✓ " } else { "" }, label);
        let mut entries = vec![
            MenuItem::item(
                "system",
                on(
                    self.theme == WindowTheme::System,
                    l.pick("Podle systému", "System theme"),
                ),
            ),
            MenuItem::item(
                "light",
                on(
                    self.theme == WindowTheme::Light,
                    l.pick("Světlý motiv", "Light theme"),
                ),
            ),
            MenuItem::item(
                "dark",
                on(
                    self.theme == WindowTheme::Dark,
                    l.pick("Tmavý motiv", "Dark theme"),
                ),
            ),
        ];
        if !self.calendar {
            entries.extend([
                MenuItem::separator("line"),
                MenuItem::item(
                    "addresses",
                    on(self.addresses, l.pick("Celé adresy", "Full addresses")),
                ),
                MenuItem::item(
                    "initials",
                    on(self.initials, l.pick("Iniciály", "Initials")),
                ),
            ]);
        }
        entries.push(MenuItem::separator("mini-divider"));
        entries.push(MenuItem::item(
            "mini",
            l.pick("MiniLM · experiment", "MiniLM · experiment"),
        ));
        let label = l.pick("Zobrazení", "View");
        actions.push(
            tool(Symbol::Setting, label, self.width > 840.)
                .menu(Menu::new(
                    entries,
                    cx.callback(|key: Key| match key.as_str() {
                        Some("system") => Command::Theme(WindowTheme::System),
                        Some("light") => Command::Theme(WindowTheme::Light),
                        Some("dark") => Command::Theme(WindowTheme::Dark),
                        Some("addresses") => Command::Addresses,
                        Some("initials") => Command::Initials,
                        Some("mini") => Command::MiniLm,
                        _ => Command::Ignore,
                    }),
                ))
                .tooltip(label),
        );
        Grid::new()
            .grid_row(1)
            .min_height(46.)
            .margin(Thickness::xy(8., 0.))
            .columns([G::STAR, G::Auto])
            .children((
                hbox(3.).children(tabs),
                hbox(6.).grid_column(1).children(actions),
            ))
            .into()
    }

    fn status(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let a = self.session.active();
        let status = match a.notice.filter(|_| !self.calendar) {
            Some(Notice::Sent) => l.pick(
                "Ukázka · Uloženo do Odeslané. Nic neodešlo.",
                "Demo · Moved to Sent. Nothing was sent.",
            ),
            Some(Notice::Reported) => l.pick(
                "Ukázka · Hlášení simulováno, zpráva je v nevyžádané poště.",
                "Demo · Report simulated. Message moved to Junk.",
            ),
            Some(Notice::Moved) => l.pick("Ukázka · Zpráva přesunuta.", "Demo · Message moved."),
            Some(Notice::Missing) => l.pick(
                "Zkontrolujte adresy, duplicity a text zprávy.",
                "Check addresses, duplicates and message text.",
            ),
            Some(Notice::Review) => {
                l.pick("Nejprve potvrďte příjemce.", "Confirm recipients first.")
            }
            Some(Notice::Changed) => l.pick(
                "Odeslání zastaveno. Zkontrolujte citaci, obsah a účet.",
                "Send blocked. Review the quote, message and account.",
            ),
            Some(Notice::Saved) => l.pick(
                "Ukázka · Koncept zůstane do zavření aplikace.",
                "Demo · Draft kept until the app closes.",
            ),
            None => l.pick("Ukázka · Pouze místní data", "Demo · Local data only"),
        };
        let mut items: Vec<View> = vec![
            TextBlock::new()
                .text(status)
                .text_wrapping(TextWrapping::Wrap)
                .font_size(12.)
                .vertical_alignment(VerticalAlignment::Center)
                .into(),
        ];
        if a.notice.is_some() && !self.calendar {
            items.push(
                Button::new()
                    .grid_column(1)
                    .style(ButtonStyle::Subtle)
                    .automation_name(l.pick("Skrýt", "Dismiss"))
                    .content("×")
                    .on_click(self.act(cx, Action::ClearNotice))
                    .into(),
            );
        } else if self.width > 600. {
            let note = if self.calendar {
                a.address.clone()
            } else {
                format!(
                    "{} · {} {}",
                    a.address,
                    a.counts[0],
                    l.pick("nepřečtených", "unread")
                )
            };
            items.push(inline(note).grid_column(1).font_size(12.).into());
        }
        Grid::new()
            .grid_row(4)
            .margin(Thickness::xy(14., 0.))
            .min_height(30.)
            .columns([G::STAR, G::Auto])
            .children(items)
            .into()
    }

    fn schedule_clock(&mut self, cx: &ComponentContext<Self>) {
        self.clock = None;
        if self.period.selected == chrono::Local::now().date_naive() {
            self.clock = Some(cx.spawn_background(|stop| {
                let delay = 60 - chrono::Local::now().timestamp().rem_euclid(60);
                for _ in 0..delay {
                    if stop.is_cancelled() {
                        return Command::Ignore;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                Command::Clock
            }));
        }
    }
    fn calendar_view(&self, cx: &Ctx) -> View {
        let l = self.lang;
        Grid::new()
            .rows([G::Auto, G::STAR])
            .background(ThemeBrush::CardBackground)
            .children((
                hbox(8.).margin(8.).children((
                    tab(
                        l.pick("Agenda", "Agenda"),
                        Symbol::List,
                        !self.period.week && !self.spiral,
                        cx.message(Command::Week(false)),
                    ),
                    tab(
                        l.pick("Týden", "Week"),
                        Symbol::CalendarWeek,
                        self.period.week && !self.spiral,
                        cx.message(Command::Week(true)),
                    ),
                    Button::new()
                        .content(l.pick("Spirála", "Spiral"))
                        .automation_id("PilotSpiral")
                        .on_click(cx.message(Command::Day(self.period.selected))),
                )),
                Border::new().grid_row(1).content(self.calendar_content(cx)),
            ))
            .into()
    }

    fn folders(&self, cx: &Ctx, width: f64) -> View {
        let l = self.lang;
        let a = self.session.active();
        let labels = width > 56.;
        let mut rows = vec![];
        if labels {
            rows.push(
                title(l.pick("Složky", "Folders"))
                    .font_size(14.)
                    .margin(Thickness::xy(12., 14.))
                    .into(),
            );
        }
        for (f, s) in Folder::ALL.into_iter().zip([
            Symbol::Mail,
            Symbol::Edit,
            Symbol::Send,
            Symbol::Folder,
            Symbol::ReportHacked,
            Symbol::Delete,
        ]) {
            let count = a.counts[f as usize];
            let selected = f == a.folder
                && a.query.trim().is_empty()
                && !self
                    .connection
                    .account
                    .as_ref()
                    .is_some_and(|a| a.search.is_some());
            let caption = f.label(l);
            let name = if count == 0 {
                caption.to_string()
            } else {
                format!("{caption} · {count}")
            };
            let mut button = tool(s, &name, false)
                .automation_id(format!("PilotFolder{f:?}"))
                .min_height(38.)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .on_click(self.act(cx, Action::Folder(f)));
            if labels {
                let badge = if count > 0 {
                    count.to_string()
                } else {
                    String::new()
                };
                button = button
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .content(
                        Grid::new()
                            .columns([G::Pixel(23.), G::STAR, G::Auto])
                            .column_spacing(5.)
                            .children((
                                icon(s),
                                inline(caption).grid_column(1).font_weight(if selected {
                                    FontWeight::SEMI_BOLD
                                } else {
                                    FontWeight::NORMAL
                                }),
                                Border::new()
                                    .grid_column(2)
                                    .background(AZURE)
                                    .corner_radius(10.)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .padding(Thickness::xy(7., 2.))
                                    .opacity(if count > 0 { 1. } else { 0. })
                                    .content(
                                        inline(badge)
                                            .foreground(WHITE)
                                            .font_size(12.)
                                            .font_weight(FontWeight::SEMI_BOLD),
                                    ),
                            )),
                    );
            }
            let mut row = Border::new()
                .corner_radius(4.)
                .content(button.tooltip(&name));
            if selected {
                row = row
                    .background(selection(self.theme))
                    .border_thickness(Thickness::new(3., 0., 0., 0.))
                    .border_brush(AZURE);
            }
            rows.push(row.into());
        }
        if a.read_only {
            let label = l.pick("Všechny složky", "All folders");
            rows.push(
                tool(Symbol::Folder, label, labels)
                    .automation_id("AllFolders")
                    .min_height(38.)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Left)
                    .on_click(self.browse(cx, connected::Browse::Root))
                    .tooltip(label),
            );
        }
        ScrollViewer::new()
            .content(
                StackPanel::new()
                    .margin(Thickness::xy(6., 4.))
                    .spacing(2.)
                    .children(rows),
            )
            .into()
    }
}

mod mail;
