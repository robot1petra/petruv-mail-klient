//! Manual Graph reporting. No dependency on classifier output.
use super::*;
use crate::graph::reporting::{Kind, Outcome};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Effect {
    Fireworks,
    Confetti,
    Shield,
}

fn effect(kind: Kind, outcome: Outcome, motion: bool, ordinal: usize) -> Option<Effect> {
    if kind != Kind::Phishing
        || !matches!(outcome, Outcome::Accepted { .. } | Outcome::Simulation)
        || !motion
    {
        return None;
    }
    Some([Effect::Fireworks, Effect::Confetti, Effect::Shield][ordinal % 3])
}

fn motion_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 0i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to our stack slot.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    ok != 0 && enabled != 0
}

struct Animation {
    key: AnalysisKey,
    style: Effect,
    running: bool,
    _timer: ComponentTask,
}

impl State {
    fn schedule(
        &self,
        cx: &ComponentContext<Client>,
        key: AnalysisKey,
        running: bool,
    ) -> ComponentTask {
        let session = std::sync::Arc::downgrade(&self.session);
        let serial = self.serial;
        cx.spawn_background(move |_| {
            std::thread::sleep(Duration::from_millis(if running { 1180 } else { 60 }));
            Command::Reporting(Event::Animate(session, serial, key, !running))
        })
    }

    fn feedback(
        &mut self,
        cx: &ComponentContext<Client>,
        key: AnalysisKey,
        kind: Kind,
        outcome: Outcome,
    ) {
        if self.panel != Some(key) || kind != Kind::Phishing {
            return;
        }
        if let Some(style) = effect(
            kind,
            outcome,
            motion_enabled(),
            self.outcomes
                .values()
                .filter(|(k, o)| {
                    *k == Kind::Phishing
                        && matches!(o, Outcome::Accepted { .. } | Outcome::Simulation)
                })
                .count()
                .saturating_sub(1),
        ) {
            self.animation = Some(Animation {
                key,
                style,
                running: false,
                _timer: self.schedule(cx, key, false),
            });
        }
    }
}

fn decoration(style: Effect, running: bool) -> View {
    let duration = Duration::from_millis(1100);
    let mut particles = Vec::<View>::new();
    if style == Effect::Shield {
        let size = if running { 1. } else { 0.45 };
        particles.push(Border::new().scale_transition(duration).scale(size,size)
            .content(PathIcon::new().width(24.).height(27.)
                .data("M12 0 L23 4 L23 12 Q22 22 12 27 Q2 22 1 12 L1 4 Z M12 3 L4 6 L4 12 Q5 20 12 24 Q19 20 20 12 L20 6 Z M6 13 L8 11 L11 14 L16 8 L18 10 L11 18 Z")).into());
    } else {
        for i in 0..16 {
            let angle = std::f64::consts::TAU * f64::from(i) / 16.;
            let color = if i % 2 == 0 {
                Color::rgb(0, 137, 215)
            } else {
                Color::rgb(226, 157, 13)
            };
            let (x, y, w, h, r) = if style == Effect::Confetti {
                let x = f64::from(i) * 5. - 37.5;
                if running {
                    (x + angle.cos() * 6., 14., 3., 6., 0.)
                } else {
                    (x, -14. + angle.sin() * 4., 3., 6., 0.)
                }
            } else {
                let radius = if running { 17. } else { 2. };
                (radius * angle.cos(), radius * angle.sin(), 3., 3., 2.)
            };
            particles.push(
                Border::new()
                    .background(color)
                    .width(w)
                    .height(h)
                    .corner_radius(r)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .translation_transition(duration)
                    .translation(x, y)
                    .opacity_transition(duration)
                    .opacity(if running { 0.08 } else { 1. })
                    .into(),
            );
        }
    }
    Grid::new()
        .width(94.)
        .height(42.)
        .children(particles)
        .into()
}

#[derive(Clone)]
pub enum Event {
    Open(AnalysisKey),
    Choose(AnalysisKey, Kind),
    Resolve(AnalysisKey, u64, Option<Kind>),
    Close(AnalysisKey),
    Finished(std::sync::Weak<()>, u64, Outcome),
    Animate(std::sync::Weak<()>, u64, AnalysisKey, bool),
}

#[derive(Default)]
pub(super) struct State {
    panel: Option<AnalysisKey>,
    confirm: Option<(AnalysisKey, u64, Kind)>,
    session: std::sync::Arc<()>,
    serial: u64,
    task: Option<ComponentTask>,
    active: Option<(String, bool, Kind, AnalysisKey)>,
    animation: Option<Animation>,
    outcomes: std::collections::HashMap<(String, bool), (Kind, Outcome)>,
}

impl State {
    pub(super) fn pending(&self) -> bool {
        self.active.is_some()
    }

    fn consume(&mut self, key: AnalysisKey, serial: u64, choice: Option<Kind>) -> Option<Kind> {
        let (expected, number, kind) = self.confirm?;
        if expected != key || number != serial || self.panel != Some(key) {
            return None;
        }
        self.confirm = None;
        choice.filter(|&answer| answer == kind || answer == Kind::Move)
    }

    fn allowed(&self, id: &str, folder: Folder, kind: Kind) -> bool {
        !self.pending()
            && kind.allowed(folder)
            && !matches!(
                self.outcomes.get(&(id.to_owned(), folder == Folder::Junk)),
                Some((
                    _,
                    Outcome::Accepted { .. } | Outcome::Unknown | Outcome::Simulation
                ))
            )
    }
}

impl Client {
    pub(super) fn report_target(&self, i: usize) -> Option<&crate::connection::Account> {
        let link = &self.connection;
        let account = link.account.as_ref()?;
        let active = self.session.active();
        let item = active.items.get(i)?;
        if self.calendar
            || !active.read_only
            || active.selected != Some(i)
            || link.task.is_some()
            || link.writing.is_some()
            || link.resume_task.is_some()
            || account.report.is_some()
            || account.is_proton()
            || account.search.is_some()
            || item.folder != account.folder
            || !Kind::Move.allowed(item.folder)
            || account.data.messages.get(i)?.id != item.mail.id
            || account.data.address != active.address
        {
            return None;
        }
        Some(account)
    }

    pub(super) fn report_event(&mut self, event: Event, cx: &ComponentContext<Self>) {
        use Event::*;
        let key = match event {
            Animate(session, serial, key, start) => {
                let state = &mut self.connection.reports;
                if !session.ptr_eq(&std::sync::Arc::downgrade(&state.session))
                    || serial != state.serial
                    || !state
                        .animation
                        .as_ref()
                        .is_some_and(|a| a.key == key && a.running != start)
                {
                    return;
                }
                if start && state.panel == Some(key) && motion_enabled() {
                    let timer = state.schedule(cx, key, true);
                    if let Some(a) = &mut state.animation {
                        a.running = true;
                        a._timer = timer;
                    }
                } else {
                    state.animation = None;
                }
                return;
            }
            Finished(session, serial, outcome) => {
                let state = &mut self.connection.reports;
                if !session.ptr_eq(&std::sync::Arc::downgrade(&state.session))
                    || serial != state.serial
                {
                    return;
                }
                if let Some((id, junk, kind, key)) = state.active.take() {
                    state.task = None;
                    state.outcomes.insert((id, junk), (kind, outcome));
                    state.feedback(cx, key, kind, outcome);
                }
                return;
            }
            Open(k) | Choose(k, _) | Resolve(k, ..) | Close(k) => k,
        };
        if key != self.analysis_key(key.index) {
            return;
        }
        let Some(account) = self.report_target(key.index) else {
            return;
        };
        let folder = account.folder;
        let id = account.data.messages[key.index].id.clone();
        let local = !account.is_live();
        let data = account.data.clone();
        let other = account.other.as_ref().map(|f| f.id.clone());
        let state = &mut self.connection.reports;
        match event {
            Open(_) if state.panel != Some(key) => {
                state.confirm = None;
                state.panel = Some(key);
                state.animation = None;
            }
            Close(_) if state.panel == Some(key) => {
                state.panel = None;
                state.animation = None;
                state.confirm = None;
            }
            Choose(_, kind)
                if state.panel == Some(key)
                    && state.confirm.is_none()
                    && state.allowed(&id, folder, kind) =>
            {
                state.serial += 1;
                state.confirm = Some((key, state.serial, kind));
            }
            Resolve(_, serial, choice) => {
                let Some(kind) = state.consume(key, serial, choice) else {
                    return;
                };
                if !state.allowed(&id, folder, kind) {
                    return;
                }
                if local {
                    state
                        .outcomes
                        .insert((id, folder == Folder::Junk), (kind, Outcome::Simulation));
                    state.feedback(cx, key, kind, Outcome::Simulation);
                    return;
                }
                state.active = Some((id.clone(), folder == Folder::Junk, kind, key));
                let session = std::sync::Arc::downgrade(&state.session);
                state.task = Some(cx.spawn_background(move |_| {
                    let result = crate::graph::reporting::perform(
                        &data,
                        &id,
                        folder,
                        other.as_deref(),
                        kind,
                        &session,
                    );
                    Command::Reporting(Finished(session, serial, result))
                }));
            }
            _ => {}
        }
    }

    pub(super) fn report_panel(&self, cx: &Ctx, i: usize, item: &Item) -> Option<View> {
        let state = &self.connection.reports;
        let key = self.analysis_key(i);
        if state.panel != Some(key) {
            return None;
        }
        let account = self.report_target(i)?;
        let l = self.lang;
        let junk = item.folder == Folder::Junk;
        let id = &item.mail.id;
        let local = !account.is_live();
        let mut rows: Vec<View> = vec![
            Button::new()
                .automation_id("CloseReport")
                .content(l.pick("Zpět ke zprávě", "Back to message"))
                .on_click(cx.message(Command::Reporting(Event::Close(key))))
                .into(),
            text(l.pick("Nahlásit nebo přesunout", "Report or move"))
                .font_size(22.)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            text(&account.data.address)
                .automation_id("ReportAccount")
                .into(),
            text(subject(item, l))
                .automation_id("ReportSubject")
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            text(format!("{} · {}", l.pick("Od", "From"), item.mail.from))
                .automation_id("ReportFrom")
                .into(),
        ];
        if state.pending() {
            rows.push(
                text(l.pick(
                    "Čekám na dokončení potvrzené akce. Ověřte účet v prohlížeči.",
                    "Waiting for the confirmed action. Check the account in your browser.",
                ))
                .automation_id("ReportBusy")
                .into(),
            );
        } else if let Some(&(kind, outcome)) = state.outcomes.get(&(id.clone(), junk)) {
            let status = text(outcome_text(kind, outcome, junk, l))
                .automation_id("ReportOutcome")
                .font_weight(FontWeight::SEMI_BOLD);
            if kind == Kind::Phishing
                && matches!(outcome, Outcome::Accepted { .. } | Outcome::Simulation)
            {
                let heading = if outcome == Outcome::Simulation {
                    l.pick(
                        "Děkujeme za vyzkoušení hlášení phishingu.",
                        "Thank you for trying phishing reporting.",
                    )
                } else {
                    l.pick("Výborný postřeh!", "Well spotted!")
                };
                let mut children = vec![
                    StackPanel::new()
                        .spacing(4.)
                        .vertical_alignment(VerticalAlignment::Center)
                        .children((
                            text(heading)
                                .automation_id("ReportThanks")
                                .font_size(18.)
                                .font_weight(FontWeight::SEMI_BOLD),
                            status,
                        ))
                        .into(),
                ];
                if let Some(animation) = state.animation.as_ref().filter(|a| a.key == key) {
                    children.push(
                        Border::new()
                            .grid_column(1)
                            .content(decoration(animation.style, animation.running))
                            .into(),
                    );
                }
                rows.push(
                    Grid::new()
                        .column_spacing(6.)
                        .columns([G::STAR, G::Pixel(94.)])
                        .min_height(42.)
                        .children(children)
                        .into(),
                );
            } else {
                rows.push(status.into());
            }
        }
        if state.allowed(id, item.folder, Kind::Move) {
            rows.push(text(if local {
                l.pick("Ukázka bez odeslání a přesunu.","Simulation only. Nothing will be sent or moved.")
            } else {
                l.pick("Po potvrzení se otevře Microsoft pro jednorázový přístup ke čtení a zápisu pošty. Přihlášení ke čtení zůstane beze změny.",
                       "After confirmation Microsoft will ask for one-time mail read and write access. Your reading session stays unchanged.")
            }).into());
            for (kind, name) in [
                (Kind::Phishing, "ReportPhishing"),
                (Kind::Spam, "ReportSpam"),
                (Kind::NotJunk, "ReportNotJunk"),
                (Kind::Move, "MoveOnly"),
            ] {
                if kind.allowed(item.folder) {
                    rows.push(
                        Button::new()
                            .automation_id(name)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .content(text(label(kind, junk, l)).is_text_selection_enabled(false))
                            .on_click(cx.message(Command::Reporting(Event::Choose(key, kind))))
                            .into(),
                    );
                }
            }
        }
        let panel =
            ScrollViewer::new().content(StackPanel::new().margin(16.).spacing(10.).children(rows));
        let root = Grid::new().children((panel,));
        let Some((active, serial, kind)) = state.confirm.filter(|v| v.0 == key) else {
            return Some(root.into());
        };
        let move_only = kind == Kind::Move;
        let mut dialog = ContentDialog::new()
            .title(label(kind, junk, l))
            .is_open(true)
            .content(StackPanel::new().spacing(8.).children((
                text(&account.data.address),
                text(subject(item,l)).max_lines(3).text_trimming(TextTrimming::CharacterEllipsis),
                text(&item.mail.from),
                text(if local {
                    l.pick("Jen simulace. Zpráva se nepřesune ani neodešle.", "Simulation only. The message will not be moved or submitted.")
                } else if move_only {
                    l.pick("Změní se pouze složka. Žádné hlášení se neodešle.", "Only the folder changes. No report will be sent.")
                } else {
                    l.pick("K analýze může být předána celá zpráva včetně příloh. Požádáme také o přesun. Dřívější předání dat nelze odvolat.",
                           "The entire message and attachments may be submitted for analysis. A move will also be requested. Previous submissions cannot be withdrawn.")
                }),
            )))
            .primary_button_text(if local { l.pick("Simulovat","Simulate") }
                else if move_only { l.pick("Přesunout","Move") } else { l.pick("Nahlásit","Report") })
            .close_button_text(l.pick("Zrušit","Cancel"))
            .default_button(ContentDialogButton::Close)
            .on_closed(cx.callback(move |result| Command::Reporting(Event::Resolve(active,serial,
                match result {
                    ContentDialogResult::Primary => Some(kind),
                    ContentDialogResult::Secondary if !move_only => Some(Kind::Move),
                    _ => None,
                }))));
        if !move_only {
            dialog = dialog.secondary_button_text(l.pick("Jen přesunout", "Move only"));
        }
        Some(root.content_dialog(dialog))
    }
}

fn label(kind: Kind, junk: bool, l: Language) -> &'static str {
    match kind {
        Kind::Spam => l.pick("Nahlásit spam", "Report spam"),
        Kind::Phishing => l.pick("Nahlásit phishing", "Report phishing"),
        Kind::NotJunk => l.pick("Není spam", "Not junk"),
        Kind::Move if junk => l.pick("Jen přesunout do Doručené pošty", "Move only to Inbox"),
        Kind::Move => l.pick("Jen přesunout do Nevyžádané pošty", "Move only to Junk"),
    }
}

fn outcome_text(kind: Kind, outcome: Outcome, junk: bool, l: Language) -> String {
    let move_only = kind == Kind::Move;
    match outcome {
        Outcome::Simulation => l
            .pick(
                "Simulace dokončena. Nic se neodeslalo ani nepřesunulo.",
                "Simulation complete. Nothing was sent or moved.",
            )
            .into(),
        Outcome::NotSent => l
            .pick(
                "Ověření se nepodařilo. Požadavek se neodeslal.",
                "Verification failed. No request was sent.",
            )
            .into(),
        Outcome::Rejected if move_only => l
            .pick("Služba odmítla přesun.", "The service rejected the move.")
            .into(),
        Outcome::Rejected => l
            .pick(
                "Zprávu se nepodařilo nahlásit. Můžete ji jen přesunout.",
                "Reporting failed. You can move the message separately.",
            )
            .into(),
        Outcome::Unknown if move_only => l
            .pick(
                "Výsledek přesunu není známý. Obnovte seznam zpráv.",
                "Move outcome unknown. Refresh your message list.",
            )
            .into(),
        Outcome::Unknown => l
            .pick(
                "Výsledek hlášení není známý. Požadavek neopakuji. Ověřte stav schránky.",
                "Report outcome unknown. No retry. Check your mailbox.",
            )
            .into(),
        Outcome::Accepted { verified } => {
            let accepted = if move_only {
                l.pick("Žádost o přesun přijata.", "Move request accepted.")
            } else if kind == Kind::Phishing {
                l.pick(
                    "Hlášení bylo odesláno. Děkujeme za vaši pozornost.",
                    "Your report was sent. Thank you for paying attention.",
                )
            } else {
                l.pick("Hlášení přijato.", "Report accepted.")
            };
            let location = if !verified {
                l.pick(
                    "Cílovou složku se nepodařilo ověřit.",
                    "Destination not verified.",
                )
            } else if junk {
                l.pick("Ověřeno v Doručené poště.", "Verified in Inbox.")
            } else {
                l.pick("Ověřeno v Nevyžádané poště.", "Verified in Junk.")
            };
            format!(
                "{} {} {}",
                accepted,
                location,
                l.pick("Obnovte seznam zpráv.", "Refresh your message list.")
            )
        }
    }
}

#[test]
fn phishing_feedback_only_follows_accepted_reports() {
    for outcome in [Outcome::NotSent, Outcome::Unknown, Outcome::Rejected] {
        assert_eq!(effect(Kind::Phishing, outcome, true, 0), None);
    }
    for outcome in [
        Outcome::Accepted { verified: true },
        Outcome::Accepted { verified: false },
        Outcome::Simulation,
    ] {
        for kind in [Kind::Move, Kind::Spam, Kind::NotJunk] {
            assert_eq!(effect(kind, outcome, true, 0), None);
        }
        assert_eq!(effect(Kind::Phishing, outcome, false, 0), None);
        for (i, style) in [
            Effect::Fireworks,
            Effect::Confetti,
            Effect::Shield,
            Effect::Fireworks,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(effect(Kind::Phishing, outcome, true, i), Some(style));
        }
    }
    for lang in [Language::Cs, Language::En] {
        let accepted = outcome_text(
            Kind::Phishing,
            Outcome::Accepted { verified: false },
            false,
            lang,
        );
        assert!(accepted.contains(lang.pick("Hlášení bylo odesláno.", "Your report was sent.")));
        assert!(accepted.contains(lang.pick("nepodařilo ověřit", "not verified")));
        assert!(
            outcome_text(Kind::Phishing, Outcome::Simulation, false, lang).starts_with("Simul")
        );
    }
}

#[test]
fn confirmation_is_bound_to_selection_kind_and_one_attempt() {
    let key = AnalysisKey {
        epoch: 2,
        index: 0,
        request: 3,
        account: 1,
        revision: 4,
    };
    let mut state = State {
        panel: Some(key),
        confirm: Some((key, 5, Kind::Spam)),
        ..State::default()
    };
    assert_eq!(
        state.consume(AnalysisKey { request: 4, ..key }, 5, Some(Kind::Spam)),
        None
    );
    assert_eq!(state.consume(key, 4, Some(Kind::Spam)), None);
    assert_eq!(state.consume(key, 5, None), None);
    assert_eq!(state.consume(key, 5, Some(Kind::Spam)), None);
    state.confirm = Some((key, 6, Kind::Spam));
    assert_eq!(state.consume(key, 6, Some(Kind::Phishing)), None);
    state.confirm = Some((key, 7, Kind::Phishing));
    assert_eq!(state.consume(key, 7, Some(Kind::Move)), Some(Kind::Move));
    assert_eq!(state.consume(key, 7, Some(Kind::Move)), None);
    state
        .outcomes
        .insert(("a".into(), false), (Kind::Spam, Outcome::Unknown));
    assert!(!state.allowed("a", Folder::Inbox, Kind::Phishing));
    assert!(state.allowed("b", Folder::Inbox, Kind::Phishing));
    assert!(state.allowed("a", Folder::Junk, Kind::NotJunk));
}
