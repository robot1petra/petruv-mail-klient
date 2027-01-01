use super::*;
use std::io::Cursor;

pub(super) struct Script {
    replies: Cursor<Vec<u8>>,
    pub(super) written: Vec<u8>,
}
impl Script {
    pub(super) fn new(replies: &str) -> Self {
        Self {
            replies: Cursor::new(replies.as_bytes().to_vec()),
            written: vec![],
        }
    }
}
impl Read for Script {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.replies.read(out)
    }
}
impl Write for Script {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.written.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn no_credentials_before_tls() {
    for reply in [
        "pm1 NO unavailable",
        "other OK ready",
        "pm1 OKAY",
        "pm1 BAD",
    ] {
        let mut io = Script::new(&format!("* OK ready\r\n{reply}\r\n"));
        assert!(start_tls(&mut io, Service::Imap).is_err());
        assert_eq!(io.written, b"pm1 STARTTLS\r\n");
    }
    let mut io = Script::new("220 Bridge\r\n250-localhost\r\n250 AUTH PLAIN\r\n");
    assert!(start_tls(&mut io, Service::Smtp).is_err());
    assert_eq!(io.written, b"EHLO [127.0.0.1]\r\n");
}

#[test]
fn upgrade_consumes_only_plaintext() {
    let mut io = Script::new("220 Bridge\r\n250-localhost\r\n250 STARTTLS\r\n220 ready\r\nTLS");
    start_tls(&mut io, Service::Smtp).unwrap();
    assert_eq!(io.written, b"EHLO [127.0.0.1]\r\nSTARTTLS\r\n");
    let mut rest = Vec::new();
    io.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"TLS");
    let mut io = Script::new("* OK ready\r\npm1 OK ready\r\nTLS");
    start_tls(&mut io, Service::Imap).unwrap();
    assert_eq!(io.written, b"pm1 STARTTLS\r\n");
}

#[test]
fn bound_greeting_and_reject_malformed_multiline() {
    assert_eq!(line(&mut Script::new(&"A".repeat(4096))), Err(Error::Size));
    assert_eq!(
        smtp_response(&mut Script::new("250-test\r\n220 ok\r\n"), "250"),
        Err(Error::Protocol)
    );
}
