use super::*;
use crate::connection::valid_address;
use base64::{Engine, engine::general_purpose::STANDARD};

/// A frozen copy of what the sender reviewed, including the envelope-only Bcc list.
pub struct Outgoing {
    pub sender: String,
    pub recipients: [Vec<String>; 3],
    pub subject: String,
    pub text: String,
}

fn submission_reply(stream: &mut impl Read, expected: &[u16]) -> Result<()> {
    match smtp_reply(stream)?.0 {
        code if expected.contains(&code) => Ok(()),
        400..=499 => Err(Error::TemporaryRejection),
        500..=599 => Err(Error::Rejected),
        _ => Err(Error::Protocol),
    }
}

impl Outgoing {
    fn wire(&self) -> Result<Vec<u8>> {
        let count = self.recipients.iter().map(Vec::len).sum::<usize>();
        if !valid_address(&self.sender)
            || self.sender.len() > 254
            || !(1..=500).contains(&count)
            || self
                .recipients
                .iter()
                .flatten()
                .any(|a| !valid_address(a) || a.len() > 254)
            || self.subject.chars().any(char::is_control)
            || self.subject.len() > 4096
            || self.text.len() > 1024 * 1024
            || self.text.contains('\0')
        {
            return Err(Error::Configuration);
        }
        let mut headers = format!(
            "From: {}\r\nDate: {}\r\n",
            self.sender,
            chrono::Local::now().to_rfc2822()
        );
        for (name, list) in ["To", "Cc"].into_iter().zip(&self.recipients) {
            if !list.is_empty() {
                headers.push_str(&format!("{name}: {}\r\n", list.join(",\r\n ")));
            }
        }
        if self.recipients[..2].iter().all(Vec::is_empty) {
            headers.push_str("To: undisclosed-recipients:;\r\n")
        }
        headers.push_str("Subject: ");
        let mut rest = self.subject.as_str();
        while !rest.is_empty() {
            let len = rest.floor_char_boundary(42.min(rest.len()));
            headers.push_str(&format!(
                "=?UTF-8?B?{}?=",
                STANDARD.encode(&rest.as_bytes()[..len])
            ));
            rest = &rest[len..];
            if !rest.is_empty() {
                headers.push_str("\r\n ")
            }
        }
        headers.push_str("\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n");
        let mut data = headers.into_bytes();
        let body = self
            .text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "\r\n");
        for chunk in STANDARD.encode(body).as_bytes().chunks(76) {
            data.extend(chunk);
            data.extend(b"\r\n");
        }
        Ok(data)
    }

    fn submit(&self, stream: &mut (impl Read + Write), data: &[u8]) -> Result<()> {
        write!(stream, "MAIL FROM:<{}>\r\n", self.sender)?;
        submission_reply(stream, &[250])?;
        for address in self.recipients.iter().flatten() {
            write!(stream, "RCPT TO:<{address}>\r\n")?;
            submission_reply(stream, &[250, 251])?;
        }
        stream.write_all(b"DATA\r\n")?;
        submission_reply(stream, &[354])?;
        stream.write_all(data)?;
        // Once the terminator may have reached Bridge, never retry or append to Sent.
        stream.write_all(b".\r\n").map_err(|_| Error::Uncertain)?;
        match submission_reply(stream, &[250]) {
            Ok(()) => {}
            Err(e @ (Error::TemporaryRejection | Error::Rejected)) => return Err(e),
            Err(_) => return Err(Error::Uncertain),
        }
        let _ = stream.write_all(b"QUIT\r\n");
        Ok(())
    }
}

impl Bridge {
    pub fn send(&self, message: &Outgoing) -> Result<()> {
        if !self.config.senders().any(|a| a == message.sender) {
            return Err(Error::Configuration);
        }
        let data = message.wire()?;
        message.submit(&mut self.smtp()?, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Script;
    use super::*;
    fn message() -> Outgoing {
        Outgoing {
            sender: "self@example.org".into(),
            recipients: [
                vec!["to@example.org".into()],
                vec![],
                vec!["copy@example.org".into()],
            ],
            subject: "Český předmět ".repeat(10),
            text: "Řádek\n.\nKonec".into(),
        }
    }
    #[test]
    fn one_envelope_no_bcc_in_mime() {
        let m = message();
        let data = m.wire().unwrap();
        let parsed = mail_parser::MessageParser::default().parse(&data).unwrap();
        assert_eq!(parsed.subject(), Some(m.subject.as_str()));
        assert!(parsed.bcc().is_none());
        assert_eq!(parsed.body_text(0).unwrap(), "Řádek\r\n.\r\nKonec");
        let mut io = Script::new("250 ok\r\n250 ok\r\n250 ok\r\n354 go\r\n250 accepted\r\n");
        m.submit(&mut io, &data).unwrap();
        let sent = String::from_utf8(io.written).unwrap();
        assert_eq!(sent.matches("copy@example.org").count(), 1);
        assert_eq!(sent.matches("\r\n.\r\n").count(), 1);
    }
    #[test]
    fn failed_confirmation_never_retries() {
        let m = message();
        let mut io = Script::new("250 ok\r\n250 ok\r\n250 ok\r\n354 go\r\n");
        assert_eq!(m.submit(&mut io, &m.wire().unwrap()), Err(Error::Uncertain));
        assert_eq!(
            String::from_utf8(io.written)
                .unwrap()
                .matches("MAIL FROM:")
                .count(),
            1
        );
    }
    #[test]
    fn only_a_complete_rejection_unlocks_another_explicit_attempt() {
        let m = message();
        let data = m.wire().unwrap();
        for (reply, result) in [
            ("451 try later\r\n", Err(Error::TemporaryRejection)),
            ("550-not accepted\r\n550 denied\r\n", Err(Error::Rejected)),
            ("550", Err(Error::Uncertain)),
            ("550-still waiting\r\n", Err(Error::Uncertain)),
            ("550-bad\r\n250 accepted\r\n", Err(Error::Uncertain)),
            ("250-partial\r\n550 refused\r\n", Err(Error::Uncertain)),
            ("550bad\r\n", Err(Error::Uncertain)),
            ("+50 invalid\r\n", Err(Error::Uncertain)),
            ("354 unexpected\r\n", Err(Error::Uncertain)),
            ("250-queued\r\n250 accepted\r\n", Ok(())),
        ] {
            let mut io = Script::new(&format!("250 ok\r\n251 ok\r\n250 ok\r\n354 go\r\n{reply}"));
            assert_eq!(m.submit(&mut io, &data), result);
            let wire = String::from_utf8(io.written).unwrap();
            assert_eq!(wire.matches("MAIL FROM:").count(), 1);
            assert_eq!(wire.matches("\r\n.\r\n").count(), 1);
            assert_eq!(wire.ends_with("QUIT\r\n"), result.is_ok());
        }
    }

    #[test]
    fn recipient_refusal_aborts_the_whole_transaction_before_data() {
        let m = message();
        for (reply, error) in [
            ("450 busy\r\n", Error::TemporaryRejection),
            ("553 address rejected\r\n", Error::Rejected),
            ("", Error::Offline),
        ] {
            let mut io = Script::new(&format!("250 ok\r\n250 ok\r\n{reply}"));
            assert_eq!(m.submit(&mut io, &m.wire().unwrap()), Err(error));
            let wire = String::from_utf8(io.written).unwrap();
            assert_eq!(wire.matches("RCPT TO:").count(), 2);
            assert!(!wire.contains("DATA"));
        }
    }

    #[test]
    fn reject_header_injection_before_connect() {
        let mut m = message();
        m.subject.push_str("\r\nX-Test: test");
        assert_eq!(m.wire(), Err(Error::Configuration));
        let mut m = message();
        m.recipients[0].push("a@example.org\r\n".into());
        assert_eq!(m.wire(), Err(Error::Configuration));
    }
}
