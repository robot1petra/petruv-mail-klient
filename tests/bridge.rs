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
fn fixture(mode: Option<&str>) -> (Server, Config) {
    let mut server = Server(
        Command::new("pwsh.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-File",
                "scripts/Mock-Bridge.ps1",
            ])
            .args(mode)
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
        profile: Default::default(),
        username: "test@example.org".into(),
        aliases: vec!["alias@work.example".into()],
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
    let (mut server, config) = fixture(None);
    let client = Bridge::new(config.clone(), "synthetic".to_owned().into()).unwrap();
    client.verify().unwrap();
    let (page, rows) = client.page(Folder::Inbox, None, None, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].unread);
    assert_eq!(rows[0].subject, "Bridge test");
    assert!(rows[0].attachment);
    let list = page.attachments(&rows[0].id).unwrap();
    assert_eq!(list.entries.len(), 1);
    let file = &list.entries[0];
    assert_eq!(file.name, "Agenda.pdf");
    assert_eq!(file.extension.as_deref(), Some(".pdf"));
    assert_eq!(file.bytes, 24000000);
    assert!(file.transfer_size);
    assert_eq!(
        client.html(&page, &rows[0].id).unwrap(),
        "<p>Local test</p>"
    );
    let mut message = Outgoing {
        sender: "other@example.org".into(),
        recipients: [vec![config.username.clone()], vec![], vec![]],
        subject: "Sample".into(),
        text: "Synthetic".into(),
    };
    assert_eq!(client.send(&message), Err(Error::Configuration));
    message.sender = config.aliases[0].clone();
    client.send(&message).unwrap();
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
    let (mut server, config) = fixture(Some("-Reject"));
    let client = Bridge::new(config, "synthetic".to_owned().into()).unwrap();
    assert_eq!(client.verify(), Err(Error::Certificate));
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn scoped_paging_and_generation_reset() {
    let (mut server, config) = fixture(Some("-Paging"));
    let bridge = Bridge::new(config.clone(), "synthetic".to_owned().into()).unwrap();
    let other = Bridge::new(config, "synthetic".to_owned().into()).unwrap();
    let search = Some("test");
    let (page, rows) = bridge.page(Folder::Inbox, None, search, None).unwrap();
    assert_eq!(rows.len(), 50);
    assert_eq!(rows[0].subject, "Test 72-51");
    assert_eq!(rows[49].subject, "Test 72-2");
    assert!(!rows[49].unread && rows[0].unread && page.has_more());
    assert_eq!(other.html(&page, &rows[0].id), Err(Error::Changed));
    assert!(matches!(
        other.page(Folder::Inbox, None, search, Some(&page)),
        Err(Error::Changed)
    ));
    assert!(matches!(
        bridge.page(Folder::Inbox, None, Some("another"), Some(&page)),
        Err(Error::Changed)
    ));
    let (last, tail) = bridge
        .page(Folder::Inbox, None, search, Some(&page))
        .unwrap();
    assert!(!last.has_more());
    assert_eq!(tail.len(), 1);
    assert_eq!(tail[0].subject, "Test 72-1");
    assert_eq!(bridge.html(&last, &rows[0].id), Err(Error::Changed));
    let (fresh, replaced) = bridge.page(Folder::Inbox, None, search, None).unwrap();
    assert_ne!(rows[0].id, replaced[0].id);
    assert_eq!(bridge.html(&fresh, &rows[0].id), Err(Error::Changed));
    assert_eq!(
        bridge.html(&fresh, &replaced[0].id).unwrap(),
        "<p>New generation</p>"
    );
    assert!(matches!(
        bridge.page(Folder::Inbox, None, search, Some(&fresh)),
        Err(Error::Changed)
    ));
    assert!(server.0.wait().unwrap().success());
}
