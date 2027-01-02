use super::*;
use crate::bridge::{Bridge, Config, Endpoint, Error, Mode};
use std::io::Read;
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
pub enum Field {
    Name,
    Kind,
    Accent,
    User,
    Aliases,
    Certificate,
    Imap,
    Smtp,
    ImapMode,
    SmtpMode,
}

impl crate::bridge::Profile {
    fn kind(&self, l: Language) -> &'static str {
        if self.personal {
            l.pick("Osobní", "Personal")
        } else {
            l.pick("Pracovní", "Work")
        }
    }

    fn color(&self, l: Language) -> (Color, &'static str) {
        use crate::bridge::Accent::*;
        match self.accent {
            Violet => (Color::rgb(139, 94, 220), l.pick("Fialová", "Violet")),
            Blue => (Color::rgb(43, 125, 210), l.pick("Modrá", "Blue")),
            Teal => (Color::rgb(0, 147, 136), l.pick("Tyrkysová", "Teal")),
            Orange => (Color::rgb(220, 116, 35), l.pick("Oranžová", "Orange")),
        }
    }

    pub(crate) fn badge(&self, address: &str, l: Language, id: &'static str) -> View {
        let (color, color_name) = self.color(l);
        let name = if self.name.is_empty() {
            "Proton Mail"
        } else {
            &self.name
        };
        Grid::new()
            .columns([G::Auto, G::STAR])
            .children((
                Border::new()
                    .width(5.)
                    .corner_radius(2.)
                    .margin(Thickness::xy(6., 1.))
                    .background(color),
                text(format!(
                    "{} · {} · {} · {}",
                    name,
                    self.kind(l),
                    color_name,
                    address
                ))
                .font_size(13.)
                .font_weight(FontWeight::SEMI_BOLD)
                .grid_column(1)
                .automation_id(id),
            ))
            .into()
    }
}

pub(super) struct Form {
    profile: crate::bridge::Profile,
    saved: Option<crate::credentials::proton::Saved>,
    user: String,
    aliases: String,
    certificate: String,
    secret: Zeroizing<String>,
    imap: String,
    smtp: String,
    imap_mode: Mode,
    smtp_mode: Mode,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            profile: Default::default(),
            saved: None,
            user: String::new(),
            aliases: String::new(),
            certificate: String::new(),
            secret: Zeroizing::default(),
            imap: "1143".into(),
            smtp: "1025".into(),
            imap_mode: Mode::StartTls,
            smtp_mode: Mode::StartTls,
        }
    }
}

impl Form {
    pub(super) fn from_saved(saved: Option<crate::credentials::proton::Saved>) -> Self {
        let Some(settings) = saved else {
            return Self::default();
        };
        Self {
            profile: (*settings.profile).clone(),
            user: settings.username.clone(),
            aliases: settings.aliases.join("; "),
            imap: settings.imap.port.to_string(),
            smtp: settings.smtp.port.to_string(),
            imap_mode: settings.imap.mode,
            smtp_mode: settings.smtp.mode,
            saved: Some(settings),
            ..Self::default()
        }
    }

    pub(super) fn take_attempt(&mut self) -> Self {
        Self {
            profile: self.profile.clone(),
            saved: self.saved.clone(),
            user: self.user.clone(),
            aliases: self.aliases.clone(),
            certificate: self.certificate.clone(),
            imap: self.imap.clone(),
            smtp: self.smtp.clone(),
            imap_mode: self.imap_mode,
            smtp_mode: self.smtp_mode,
            secret: std::mem::take(&mut self.secret),
        }
    }
    pub(super) fn change(&mut self, field: Field, value: String) {
        let toggle = |mode| {
            if mode == Mode::StartTls {
                Mode::Implicit
            } else {
                Mode::StartTls
            }
        };
        match field {
            Field::Name => self.profile.name = value,
            Field::Kind => self.profile.personal = !self.profile.personal,
            Field::Accent => {
                use crate::bridge::Accent::*;
                self.profile.accent = match self.profile.accent {
                    Violet => Blue,
                    Blue => Teal,
                    Teal => Orange,
                    Orange => Violet,
                };
            }
            Field::User if self.saved.is_none() => self.user = value,
            Field::User => {}
            Field::Aliases => self.aliases = value,
            Field::Certificate => self.certificate = value,
            Field::Imap => self.imap = value,
            Field::Smtp => self.smtp = value,
            Field::ImapMode => self.imap_mode = toggle(self.imap_mode),
            Field::SmtpMode => self.smtp_mode = toggle(self.smtp_mode),
        }
    }

    pub(super) fn password(&mut self, value: &str) {
        self.secret = Zeroizing::new(value.to_owned())
    }

    pub(super) fn connect(self, remember: bool) -> Result<Account, Failure> {
        let invalid = Failure::Bridge(Error::Configuration);
        if self.aliases.len() > 8192 || self.aliases.chars().any(char::is_control) {
            return Err(invalid);
        }
        let aliases: Vec<String> = self
            .aliases
            .split([';', ','])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let imap = Endpoint {
            port: self.imap.trim().parse().map_err(|_| invalid)?,
            mode: self.imap_mode,
        };
        let smtp = Endpoint {
            port: self.smtp.trim().parse().map_err(|_| invalid)?,
            mode: self.smtp_mode,
        };
        if let Some(saved) = self.saved.as_ref() {
            if !remember || self.secret.is_empty() != self.certificate.trim().is_empty() {
                return Err(invalid);
            }
            if self.secret.is_empty() {
                return saved
                    .clone()
                    .repair(imap, smtp, aliases, self.profile, None);
            }
        }
        let path = std::path::Path::new(self.certificate.trim().trim_matches('"'));
        if !path.is_absolute()
            || !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        {
            return Err(invalid);
        }
        let mut certificate = vec![];
        std::fs::File::open(path)
            .map_err(|_| invalid)?
            .take(16385)
            .read_to_end(&mut certificate)
            .map_err(|_| invalid)?;
        if let Some(saved) = self.saved {
            return saved.repair(
                imap,
                smtp,
                aliases,
                self.profile,
                Some((certificate, self.secret)),
            );
        }
        let config = Config {
            profile: self.profile,
            username: self.user.trim().to_owned(),
            aliases,
            certificate,
            imap,
            smtp,
        };
        let bridge = Bridge::new(config, self.secret).map_err(Failure::Bridge)?;
        crate::credentials::proton::connect(bridge, remember)
    }

    pub(super) fn view(&self, cx: &Ctx, l: Language, error: Option<Failure>) -> View {
        let field = |key: Field, id: &'static str, label: &'static str, value: &str| {
            TextBox::new()
                .automation_id(id)
                .automation_name(label)
                .placeholder_text(label)
                .text(value)
                .on_text_changed(cx.callback(move |s: Rc<str>| {
                    Command::Network(Request::EditBridge(key, s.to_string()))
                }))
        };
        let row = |name: &'static str, port: &str, key: Field, mode: Mode, change: Field| {
            let label = if mode == Mode::StartTls {
                "STARTTLS"
            } else {
                "TLS"
            };
            Grid::new().columns([G::STAR, G::Auto]).children((
                field(key, name, name, port).margin(Thickness::xy(4., 0.)),
                Button::new()
                    .grid_column(1)
                    .content(label)
                    .min_width(110.)
                    .automation_name(format!("{name} · {label}"))
                    .on_click(
                        cx.message(Command::Network(Request::EditBridge(change, String::new()))),
                    ),
            ))
        };
        let user = l.pick("Uživatelské jméno z Bridge", "Bridge username");
        let cert = l.pick(
            "Cesta k exportovanému certifikátu (.pem nebo .der)",
            "Path to exported certificate (.pem or .der)",
        );
        let password = l.pick(
            "Heslo vygenerované v Bridge",
            "Password generated by Bridge",
        );
        let (accent, color) = self.profile.color(l);
        let mut items:Vec<View>=vec![
            Button::new().content(l.pick("Zpět k Microsoftu","Back to Microsoft")).automation_id("BackMicrosoft")
                .on_click(cx.message(Command::Network(Request::ProtonForm(false)))).into(),
            title("Proton Mail Bridge").font_size(24.).into(),
            text(l.pick("Spusťte Bridge a použijte údaje z nastavení schránky. Nikdy nezadávejte hlavní heslo k Protonu.","Start Bridge and use its mailbox settings. Never enter your Proton account password.")).into(),
            Button::new().content(l.pick("Stáhnout Bridge","Download Bridge")).on_click(cx.message(Command::Network(Request::InstallBridge))).into(),
            if self.saved.is_some() {
                StackPanel::new().spacing(6.).children((
                    title(&self.user).font_size(18.).automation_id("BridgeSavedUser"),
                    text(l.pick("Pro opravu portů ponechte heslo i certifikát prázdné. Pro změnu přihlašovacích údajů vyplňte obě pole. Původní nastavení zůstane do úspěšného ověření.", "To repair ports, leave both password and certificate blank. To replace credentials, fill in both fields. Existing settings remain until verification succeeds.")),
                )).into()
            } else { field(Field::User,"BridgeUser",user,&self.user).into() },
            PasswordBox::new().placeholder_text(password).automation_name(password).automation_id("BridgePassword")
                .on_password_changed(cx.callback(|s:Rc<str>|Command::Network(Request::BridgePassword(Arc::new(Zeroizing::new(s.to_string())))))).into(),
            text("IMAP · 127.0.0.1").into(),row("IMAP",&self.imap,Field::Imap,self.imap_mode,Field::ImapMode).into(),
            text("SMTP · 127.0.0.1").into(),row("SMTP",&self.smtp,Field::Smtp,self.smtp_mode,Field::SmtpMode).into(),
            text(cert).into(),field(Field::Certificate,"BridgeCert",cert,&self.certificate).into(),
            text(l.pick("Označení účtu","Account label")).font_weight(FontWeight::SEMI_BOLD).into(),
            field(Field::Name,"BridgeName",l.pick("Vlastní název (volitelný)","Custom name (optional)"),&self.profile.name).into(),
            hbox(8.).children((
                Button::new().automation_id("BridgeKind")
                    .content(format!("{} · {}",l.pick("Typ","Type"),self.profile.kind(l)))
                    .on_click(cx.message(Command::Network(Request::EditBridge(Field::Kind,String::new())))),
                Button::new().automation_id("BridgeColor")
                    .automation_name(format!("{} · {color}",l.pick("Barva","Color")))
                    .content(hbox(6.).children((
                        Border::new().width(14.).height(14.).corner_radius(7.).background(accent),
                        inline(color),
                    )))
                    .on_click(cx.message(Command::Network(Request::EditBridge(Field::Accent,String::new())))),
            )).into(),
            text(l.pick("Další vlastní adresy pro odesílání (volitelné)","Additional sending addresses (optional)")).into(),
            field(Field::Aliases,"BridgeAliases",l.pick("Aliasy oddělené středníkem","Aliases separated by semicolons"),&self.aliases).into(),
            text(l.pick("Pouze pro společný režim Bridge. Zadejte vlastní adresy tohoto účtu, každou jen jednou. V odděleném režimu nechte prázdné.","For combined mode only. Enter only your own addresses on this account, each once. Leave blank in split mode.")).font_size(12.).into(),
        ];
        if !self.profile.valid() {
            items.push(text(l.pick(
                "Název může mít až 32 znaků. Použijte písmena, číslice, vnitřní mezery nebo . - _ ( ) &",
                "Use up to 32 characters. Letters, digits, internal spaces and . - _ ( ) & are allowed.",
            )).automation_id("BridgeNameError").into());
        }
        if let Some(e) = error {
            items.push(text(explain(e, l)).automation_id("BridgeError").into());
            if self.saved.is_some() {
                items.push(
                    Button::new()
                        .automation_id("BridgeRetry")
                        .content(l.pick("Zkusit uložené připojení znovu", "Retry saved connection"))
                        .on_click(cx.message(Command::Network(Request::RetryBridge)))
                        .into(),
                );
            }
        }
        items.push(
            Button::new()
                .automation_id("BridgeRemember")
                .is_enabled(self.profile.valid())
                .style(ButtonStyle::Accent)
                .content(if self.saved.is_some() {
                    l.pick("Ověřit a uložit změny", "Verify and save changes")
                } else {
                    l.pick(
                        "Ověřit a zapamatovat ve Windows",
                        "Verify and remember in Windows",
                    )
                })
                .on_click(cx.message(Command::Network(Request::ConnectBridge(true))))
                .into(),
        );
        if self.saved.is_none() {
            items.push(
                Button::new()
                    .automation_id("BridgeOnce")
                    .is_enabled(self.profile.valid())
                    .content(l.pick("Ověřit a připojit jednorázově", "Verify and connect once"))
                    .on_click(cx.message(Command::Network(Request::ConnectBridge(false))))
                    .into(),
            );
        }
        ScrollViewer::new()
            .content(
                Border::new()
                    .max_width(530.)
                    .margin(16.)
                    .corner_radius(10.)
                    .background(ThemeBrush::CardBackground)
                    .content(StackPanel::new().margin(22.).spacing(10.).children(items)),
            )
            .into()
    }
}

#[test]
fn saved_settings_are_bound_to_identity_and_never_replay_a_typed_password() {
    let saved = crate::credentials::proton::Saved::new(
        1,
        &Config {
            profile: Default::default(),
            username: "test@example.org".into(),
            aliases: vec!["alias@work.example".into()],
            certificate: vec![1],
            imap: Endpoint {
                port: 3210,
                mode: Mode::Implicit,
            },
            smtp: Endpoint {
                port: 4567,
                mode: Mode::StartTls,
            },
        },
    );
    let mut form = Form::from_saved(Some(saved));
    form.change(Field::User, "other@example.org".into());
    assert_eq!(form.user, "test@example.org");
    assert_eq!(form.aliases, "alias@work.example");
    assert_eq!(form.imap, "3210");
    assert!(form.imap_mode == Mode::Implicit);
    assert_eq!(form.smtp, "4567");
    form.change(Field::Smtp, "7890".into());
    assert!(!form.profile.personal);
    form.change(Field::Name, "Tým".into());
    form.change(Field::Kind, String::new());
    form.change(Field::Accent, String::new());
    form.password("synthetic");
    let attempt = form.take_attempt();
    assert!(form.secret.is_empty());
    assert!(attempt.profile.personal);
    assert_eq!(attempt.profile.name, "Tým");
    assert!(attempt.profile.accent == crate::bridge::Accent::Blue);
    assert_eq!(form.smtp, "7890");
    assert!(matches!(
        attempt.connect(true),
        Err(Failure::Bridge(Error::Configuration))
    ));
    form.change(Field::Certificate, "test.der".into());
    assert!(matches!(
        form.take_attempt().connect(true),
        Err(Failure::Bridge(Error::Configuration))
    ));
    assert!(matches!(
        form.connect(false),
        Err(Failure::Bridge(Error::Configuration))
    ));
}
