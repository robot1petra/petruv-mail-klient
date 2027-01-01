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
        smtp_response(stream, "250")?;
        for address in self.recipients.iter().flatten() {
            write!(stream, "RCPT TO:<{address}>\r\n")?;
            smtp_response(stream, "250")?;
        }
        stream.write_all(b"DATA\r\n")?;
        smtp_response(stream, "354")?;
        stream.write_all(data)?;
        // Once the terminator may have reached Bridge, never retry or append to Sent.
        stream.write_all(b".\r\n").map_err(|_| Error::Uncertain)?;
        smtp_response(stream, "250").map_err(|_| Error::Uncertain)?;
        let _ = stream.write_all(b"QUIT\r\n");
        Ok(())
    }
}

impl Bridge {
    pub fn send(&self, message: &Outgoing) -> Result<()> {
        if !message.sender.eq_ignore_ascii_case(self.address()) {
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
    fn reject_header_injection_before_connect() {
        let mut m = message();
        m.subject.push_str("\r\nX-Test: test");
        assert_eq!(m.wire(), Err(Error::Configuration));
        let mut m = message();
        m.recipients[0].push("a@example.org\r\n".into());
        assert_eq!(m.wire(), Err(Error::Configuration));
    }
}
