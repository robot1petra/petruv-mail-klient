//! Interactive sign-in and the read-only controls used with the same inbox and reader.
use super::*;
use crate::auth::AuthError;
use crate::connection::{Account, Failure};
use crate::graph::GraphError;

#[derive(Default)]
pub(super) struct Connection {
    pub address: String,
    pub account: Option<Account>,
    pub task: Option<ComponentTask>,
    pub error: Option<Failure>,
    pub refreshed: bool,
}

#[derive(Clone)]
pub enum Request {
    Address(String),
    Connect,
    Disconnect,
    Refresh,
    Connected(Result<Account, Failure>, bool),
    Body(usize, Result<String, GraphError>),
}

pub(super) fn explain(error: Failure, l: Language) -> &'static str {
    use Failure::{Address, Login, Read};
    match error {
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
        Login(_) => l.pick(
            "Přihlášení nebylo přijato. Ověřte registraci a oprávnění aplikace.",
            "Sign-in rejected. Check registration and permissions.",
        ),
        Read(GraphError::Access) => l.pick(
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
        self.connection = Connection {
            error: issue,
            ..Default::default()
        };
        self.session = Session {
            epoch: self.session.epoch + 1,
            ..Default::default()
        };
        self.calendar = false;
        self.week = false;
    }

    pub(super) fn handle_request(&mut self, req: Request, cx: &ComponentContext<Self>) {
        use Request::*;
        let options = *cx.input();
        let link = &mut self.connection;
        match req {
            Connected(result, refreshed) if link.task.is_some() => {
                link.task = None;
                match result {
                    Ok(account) => {
                        self.session
                            .replace_inbox((*account.data).clone(), self.lang);
                        link.account = Some(account);
                        link.refreshed = refreshed;
                        link.error = None;
                        self.calendar = false;
                        self.week = false;
                    }
                    Err(error) => self.disconnect(Some(error)),
                }
            }
            Body(index, result) if link.task.is_some() => {
                link.task = None;
                match result {
                    Ok(body) => self.session.set_body(index, body),
                    Err(GraphError::Access) => {
                        self.disconnect(Some(Failure::Read(GraphError::Access)))
                    }
                    Err(error) => link.error = Some(Failure::Read(error)),
                }
            }
            _ if link.task.is_some() => {}
            Address(address) if link.account.is_none() && address != link.address => {
                link.address = address;
                link.error = None;
            }
            Connect if link.account.is_none() => {
                let address = link.address.trim().to_owned();
                if !options.offline_test && !crate::connection::valid_address(&address) {
                    link.error = Some(Failure::Address);
                    return;
                }
                link.task = Some(cx.spawn_background(move |_| {
                    Command::Network(Connected(Account::connect(options, &address), false))
                }));
            }
            Refresh => {
                if let Some(account) = link.account.clone() {
                    link.refreshed = false;
                    link.task = Some(cx.spawn_background(move |_| {
                        Command::Network(Connected(account.refresh(), true))
                    }));
                }
            }
            Disconnect => self.disconnect(None),
            _ => {}
        }
    }

    pub(super) fn load_body(&mut self, index: usize, cx: &ComponentContext<Self>) {
        if let Some(account) = self.connection.account.clone() {
            self.connection.error = None;
            self.connection.refreshed = false;
            self.connection.task = Some(cx.spawn_background(move |_| {
                Command::Network(Request::Body(index, account.body(index)))
            }));
        }
    }

    pub(super) fn landing(&self, cx: &Ctx, offline: bool) -> View {
        let l = self.lang;
        let mut items: Vec<View> = vec![
            icon(Symbol::Mail).into(),
            title(l.pick("Pošta a kalendář", "Mail and Calendar"))
                .font_size(24.)
                .into(),
        ];
        if self.connection.task.is_some() {
            let status = if self.connection.account.is_some() || offline {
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
                items.push(text(l.pick(
                    "Pouze pro čtení · Zadejte primární adresu testovací schránky Outlook.com. Heslo zadávejte jen na stránce Microsoftu.",
                    "Read only · Enter the primary test Outlook.com address. Enter your password only on Microsoft's site.",
                )).into());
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
                l.pick("Přihlásit přes Microsoft", "Sign in with Microsoft")
            };
            if let Some(error) = self.connection.error {
                items.push(text(explain(error, l)).automation_id("PilotError").into());
            }
            items.push(
                Button::new()
                    .content(label)
                    .automation_id("PilotSignIn")
                    .style(ButtonStyle::Accent)
                    .on_click(cx.message(Command::Network(Request::Connect)))
                    .into(),
            );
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
        let caption = if offline {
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
        if self.width > 840. && !self.calendar {
            bar = bar.content(self.search(cx).width((self.width - 650.).clamp(124., 365.)));
        }
        bar.into()
    }

    pub(super) fn read_commands(&self, cx: &Ctx) -> View {
        let l = self.lang;
        let refresh = l.pick("Obnovit", "Refresh");
        let leave = l.pick("Odpojit", "Disconnect");
        let labels = self.width >= 550.;
        Grid::new()
            .grid_row(1)
            .min_height(46.)
            .columns([G::STAR, G::Auto])
            .margin(Thickness::xy(8., 0.))
            .children((
                hbox(3.).children((
                    tool(Symbol::Mail, l.pick("Pošta", "Mail"), true)
                        .automation_id("PilotMail")
                        .style(if self.calendar {
                            ButtonStyle::Subtle
                        } else {
                            ButtonStyle::Accent
                        })
                        .on_click(cx.message(Command::Calendar(false))),
                    tool(Symbol::Calendar, l.pick("Kalendář", "Calendar"), true)
                        .automation_id("PilotCalendar")
                        .style(if self.calendar {
                            ButtonStyle::Accent
                        } else {
                            ButtonStyle::Subtle
                        })
                        .on_click(cx.message(Command::Calendar(true))),
                )),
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
        let msg = if let Some(issue) = self.connection.error {
            explain(issue, l)
        } else if self.connection.refreshed {
            l.pick("Obnoveno", "Refreshed")
        } else {
            l.pick("Pouze čtení", "Read only")
        };
        let label = if self.calendar {
            format!(
                "{} · {}",
                msg,
                l.pick("7 dní od dneška", "7 days from today")
            )
        } else {
            format!(
                "{} · {} {} · {}",
                msg,
                l.pick("Doručená", "Inbox"),
                count,
                l.pick(
                    "Prostý text · HTML se nekontroluje",
                    "Plain text · HTML not inspected"
                )
            )
        };
        text(label)
            .grid_row(4)
            .margin(Thickness::xy(14., 6.))
            .font_size(12.)
            .automation_id(if self.connection.refreshed {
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
        let (label, id) = if self.week {
            (l.pick("Agenda", "Agenda"), "PilotAgenda")
        } else {
            (l.pick("Týden", "Week"), "PilotWeek")
        };
        Grid::new()
            .rows([G::Auto, G::STAR])
            .children((
                Button::new()
                    .margin(8.)
                    .automation_id(id)
                    .content(label)
                    .on_click(cx.message(Command::Week(!self.week))),
                Border::new().grid_row(1).content(calendar::view(
                    &account.data.events,
                    l,
                    self.week,
                    self.width as f32,
                )),
            ))
            .into()
    }
}
