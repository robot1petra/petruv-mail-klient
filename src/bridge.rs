//! Local Proton Mail Bridge. No configurable host, TLS fallback or protocol logging.
mod inbox;
mod mime;
mod outgoing;
pub use outgoing::Outgoing;
#[cfg(test)]
mod tests;
pub use inbox::Page;
use native_tls::{Certificate, Protocol, TlsConnector, TlsStream};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Configuration,
    Offline,
    Certificate,
    Protocol,
    BodyUnavailable,
    Authentication,
    Changed,
    Size,
    TemporaryRejection,
    Rejected,
    Uncertain,
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Offline
    }
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    StartTls,
    Implicit,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Endpoint {
    pub port: u16,
    pub mode: Mode,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Accent {
    #[default]
    Violet,
    Blue,
    Teal,
    Orange,
}

#[derive(Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub name: String,
    pub personal: bool,
    pub accent: Accent,
}

impl Profile {
    fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn valid(&self) -> bool {
        self.name.chars().count() <= 32
            && self.name == self.name.trim()
            && self
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || " .-_()&".contains(c))
    }
}

#[test]
fn profile_is_not_an_address_or_header() {
    let mut profile = Profile {
        name: "Český tým (2)".into(),
        ..Profile::default()
    };
    assert!(profile.valid());
    for name in [
        "foo@example.org",
        "x\r\ny",
        "a\u{202e}b",
        " leading",
        &"a".repeat(33),
    ] {
        profile.name = name.into();
        assert!(!profile.valid());
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Profile::is_default")]
    pub profile: Profile,
    pub username: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub imap: Endpoint,
    pub smtp: Endpoint,
    pub certificate: Vec<u8>,
}

impl Config {
    pub(crate) fn senders(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.username.as_str()).chain(self.aliases.iter().map(String::as_str))
    }

    fn valid_senders(&self) -> bool {
        let mut unique = std::collections::HashSet::new();
        self.aliases.len() <= 20
            && self.senders().all(|s| {
                crate::connection::valid_address(s) && unique.insert(s.to_ascii_lowercase())
            })
    }

    // Incoming headers may only select an existing configured identity.
    // Unknown or ambiguous delivery (including Bcc) needs an explicit choice.
    pub(crate) fn reply_sender(&self, to: &[String], cc: &[String]) -> Option<&str> {
        if self.aliases.is_empty() {
            return Some(&self.username);
        }
        // Header parsing stops at 256 recipients per field. A further match
        // may have been omitted, so require a choice at that boundary.
        if to.len() >= 256 || cc.len() >= 256 {
            return None;
        }
        let mut matching = self
            .senders()
            .filter(|sender| to.iter().chain(cc).any(|s| sender.eq_ignore_ascii_case(s)));
        let first = matching.next()?;
        matching.next().is_none().then_some(first)
    }
}

#[test]
fn configured_senders_only_and_unambiguous_replies() {
    let mut config = Config {
        profile: Profile::default(),
        username: "owner@example.org".into(),
        aliases: vec!["Alias@work.example".into(), "office@work.example".into()],
        imap: Endpoint {
            port: 1143,
            mode: Mode::StartTls,
        },
        smtp: Endpoint {
            port: 1025,
            mode: Mode::StartTls,
        },
        certificate: vec![],
    };
    assert!(config.valid_senders());
    let alias = ["alias@work.example".to_string()];
    let me = ["owner@example.org".to_string()];
    let foreign = ["stranger@example.org".to_string()];
    assert_eq!(config.reply_sender(&alias, &[]), Some("Alias@work.example"));
    assert_eq!(
        config.reply_sender(&foreign, &alias),
        Some("Alias@work.example")
    );
    assert_eq!(
        config.reply_sender(&alias, &alias),
        Some("Alias@work.example")
    );
    assert_eq!(config.reply_sender(&me, &alias), None);
    assert_eq!(
        config.reply_sender(&me, &vec!["other@outside.example".to_owned(); 256]),
        None
    );
    assert_eq!(config.reply_sender(&foreign, &[]), None);
    assert_eq!(config.reply_sender(&[], &[]), None);
    config.aliases.push("OWNER@example.org".into());
    assert!(!config.valid_senders());
    config.aliases = vec!["alias@work.example\r\n".into()];
    assert!(!config.valid_senders());
    config.aliases.clear();
    assert_eq!(
        config.reply_sender(&foreign, &[]),
        Some("owner@example.org")
    );
}

pub struct Bridge {
    pub(crate) config: Config,
    pub(crate) secret: Zeroizing<String>,
    tls: TlsConnector,
    // Unique for this authenticated client, including two sessions with the same address.
    scope: u128,
}

#[derive(Clone, Copy)]
enum Service {
    Imap,
    Smtp,
}

fn line(stream: &mut impl Read) -> Result<String> {
    // Do not buffer across the plaintext/TLS boundary.
    let mut bytes = Vec::new();
    for _ in 0..4096 {
        let mut b = [0];
        stream.read_exact(&mut b)?;
        bytes.push(b[0]);
        if bytes.ends_with(b"\r\n") {
            bytes.truncate(bytes.len() - 2);
            if bytes.iter().any(|b| b.is_ascii_control()) {
                return Err(Error::Protocol);
            }
            return String::from_utf8(bytes).map_err(|_| Error::Protocol);
        }
    }
    Err(Error::Size)
}

/// A multiline reply is authoritative only after a final line with the same code.
fn smtp_reply(stream: &mut impl Read) -> Result<(u16, Vec<String>)> {
    let mut capabilities = Vec::new();
    let mut code = None;
    for _ in 0..64 {
        let answer = line(stream)?;
        let (prefix, tail) = answer.split_at_checked(3).ok_or(Error::Protocol)?;
        if !prefix.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::Protocol);
        }
        let current = prefix.parse::<u16>().map_err(|_| Error::Protocol)?;
        if code.replace(current).is_some_and(|prior| prior != current) {
            return Err(Error::Protocol);
        }
        if let Some(value) = tail.strip_prefix('-') {
            capabilities.push(value.to_ascii_uppercase());
        } else if tail.is_empty() || tail.starts_with(' ') {
            capabilities.push(tail.trim().to_ascii_uppercase());
            return Ok((current, capabilities));
        } else {
            return Err(Error::Protocol);
        }
    }
    Err(Error::Protocol)
}

fn smtp_response(stream: &mut impl Read, expected: u16) -> Result<Vec<String>> {
    let (code, response) = smtp_reply(stream)?;
    (code == expected)
        .then_some(response)
        .ok_or(Error::Protocol)
}

fn hello(stream: &mut (impl Read + Write)) -> Result<Vec<String>> {
    stream.write_all(b"EHLO [127.0.0.1]\r\n")?;
    smtp_response(stream, 250)
}

fn start_tls(stream: &mut (impl Read + Write), service: Service) -> Result<()> {
    match service {
        Service::Imap => {
            if !line(stream)?.to_ascii_uppercase().starts_with("* OK ") {
                return Err(Error::Protocol);
            }
            stream.write_all(b"pm1 STARTTLS\r\n")?;
            let reply = line(stream)?;
            let mut fields = reply.split_ascii_whitespace();
            if fields.next() != Some("pm1")
                || !fields.next().is_some_and(|s| s.eq_ignore_ascii_case("OK"))
            {
                return Err(Error::Protocol);
            }
        }
        Service::Smtp => {
            smtp_response(stream, 220)?;
            if !hello(stream)?.iter().any(|v| v == "STARTTLS") {
                return Err(Error::Protocol);
            }
            stream.write_all(b"STARTTLS\r\n")?;
            smtp_response(stream, 220)?;
        }
    }
    Ok(())
}

impl Bridge {
    pub fn new(mut config: Config, secret: Zeroizing<String>) -> Result<Self> {
        if config.imap.port == 0
            || config.smtp.port == 0
            || config.imap.port == config.smtp.port
            || !config.profile.valid()
            || !config.valid_senders()
            || secret.is_empty()
            || secret.len() > 512
            || secret.chars().any(char::is_control)
            || config.certificate.len() > 16384
        {
            return Err(Error::Configuration);
        }
        let bytes = &config.certificate;
        let cert = if bytes.starts_with(b"-----BEGIN CERTIFICATE-----") {
            Certificate::from_pem(bytes)
        } else {
            Certificate::from_der(bytes)
        }
        .map_err(|_| Error::Certificate)?;
        config.certificate = cert.to_der().map_err(|_| Error::Certificate)?;
        let tls = TlsConnector::builder()
            .disable_built_in_roots(true)
            .min_protocol_version(Some(Protocol::Tlsv12))
            .add_root_certificate(cert)
            .build()
            .map_err(|_| Error::Certificate)?;
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| Error::Configuration)?;
        Ok(Self {
            scope: u128::from_le_bytes(bytes),
            config,
            secret,
            tls,
        })
    }

    fn connect(&self, service: Service) -> Result<TlsStream<TcpStream>> {
        let endpoint = match service {
            Service::Imap => self.config.imap,
            Service::Smtp => self.config.smtp,
        };
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
        let mut tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        tcp.set_read_timeout(Some(Duration::from_secs(15)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(15)))?;
        if endpoint.mode == Mode::StartTls {
            start_tls(&mut tcp, service)?;
        }
        let stream = self
            .tls
            .connect("localhost", tcp)
            .map_err(|_| Error::Certificate)?;
        let peer = stream
            .peer_certificate()
            .ok()
            .flatten()
            .ok_or(Error::Certificate)?;
        if peer.to_der().map_err(|_| Error::Certificate)? != self.config.certificate {
            return Err(Error::Certificate);
        }
        Ok(stream)
    }

    fn smtp(&self) -> Result<TlsStream<TcpStream>> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut stream = self.connect(Service::Smtp)?;
        if self.config.smtp.mode == Mode::Implicit {
            smtp_response(&mut stream, 220)?;
        }
        if !hello(&mut stream)?.iter().any(|v| {
            v.strip_prefix("AUTH ")
                .is_some_and(|methods| methods.split_ascii_whitespace().any(|m| m == "PLAIN"))
        }) {
            return Err(Error::Protocol);
        }
        let auth = Zeroizing::new(format!(
            "\0{}\0{}",
            self.config.username,
            self.secret.as_str()
        ));
        let blob = Zeroizing::new(STANDARD.encode(auth.as_bytes()));
        stream.write_all(b"AUTH PLAIN ")?;
        stream.write_all(blob.as_bytes())?;
        stream.write_all(b"\r\n")?;
        smtp_response(&mut stream, 235).map_err(|_| Error::Authentication)?;
        Ok(stream)
    }

    pub fn verify(&self) -> Result<()> {
        self.session()?.logout().map_err(|_| Error::Protocol)?;
        self.smtp()?.write_all(b"QUIT\r\n")?;
        Ok(())
    }

    fn session(&self) -> Result<imap::Session<Bounded>> {
        let mut client = imap::Client::new(Bounded(self.connect(Service::Imap)?, 24 * 1024 * 1024));
        if self.config.imap.mode == Mode::Implicit {
            client.read_greeting().map_err(|_| Error::Protocol)?;
        }
        client
            .login(&self.config.username, self.secret.as_str())
            .map_err(|_| Error::Authentication)
    }
}

// Limit cumulative server input across a single operation, including IMAP literals.
struct Bounded(TlsStream<TcpStream>, usize);
impl Read for Bounded {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1 == 0 {
            return Err(io::Error::other("Bridge response limit"));
        }
        let len = buf.len().min(self.1);
        let count = self.0.read(&mut buf[..len])?;
        self.1 -= count;
        Ok(count)
    }
}
impl Write for Bounded {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
