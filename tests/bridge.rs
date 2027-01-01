//! Windows loopback integration with ephemeral TLS certificates.
#![cfg(windows)]
use base64::{Engine, engine::general_purpose::STANDARD};
use petr_mail::{
    bridge::{Bridge, Config, Endpoint, Error, Mode, Outgoing},
    mailbox::Folder,
};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn fixture(reject: bool) -> (Server, Config) {
    let mut server = Server(
        Command::new("pwsh.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-File",
                "scripts/Mock-Bridge.ps1",
            ])
            .args(reject.then_some("-Reject"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let mut fields = line.split_ascii_whitespace();
    let config = Config {
        username: "test@example.org".into(),
        imap: Endpoint {
            port: fields.next().unwrap().parse().unwrap(),
            mode: Mode::StartTls,
        },
        smtp: Endpoint {
            port: fields.next().unwrap().parse().unwrap(),
            mode: Mode::Implicit,
        },
        certificate: STANDARD.decode(fields.next().unwrap()).unwrap(),
    };
    (server, config)
}
#[test]
fn local_tls_bridge() {
    let (mut server, config) = fixture(false);
    let client = Bridge::new(config.clone(), "synthetic".to_owned().into()).unwrap();
    client.verify().unwrap();
    let (page, rows) = client.page(Folder::Inbox, None, None, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].unread);
    assert_eq!(rows[0].subject, "Bridge test");
    assert_eq!(
        client.html(&page, &rows[0].id).unwrap(),
        "<p>Local test</p>"
    );
    client
        .send(&Outgoing {
            sender: config.username.clone(),
            recipients: [vec![config.username.clone()], vec![], vec![]],
            subject: "Sample".into(),
            text: "Synthetic".into(),
        })
        .unwrap();
    let wrong = Bridge::new(config, "invalid".to_owned().into()).unwrap();
    assert_eq!(wrong.verify(), Err(Error::Authentication));
    assert!(server.0.wait().unwrap().success());
}
#[test]
fn reject_different_certificate() {
    let (mut server, config) = fixture(true);
    let client = Bridge::new(config, "synthetic".to_owned().into()).unwrap();
    assert_eq!(client.verify(), Err(Error::Certificate));
    assert!(server.0.wait().unwrap().success());
}
