//! Plan IMAP sections from metadata alone. Never request an entire message.
use super::{Error, Result};
use crate::graph::attachments::{List, mime_entry};
use imap_proto::{
    BodyContentCommon as Common, BodyParams, BodyStructure as Node, ContentEncoding as Encoding,
};
use mail_parser::MessageParser;

pub(super) struct Plan {
    pub body: Option<Body>,
    pub files: List,
}

pub(super) struct Body {
    pub path: Vec<u32>,
    pub octets: u32,
    html: bool,
    header: String,
}

impl Body {
    pub fn decode(&self, raw: &[u8]) -> Result<String> {
        if raw.len() != self.octets as usize {
            return Err(Error::BodyUnavailable);
        }
        if raw.is_empty() {
            return Ok(String::new());
        }
        let mut message = self.header.as_bytes().to_vec();
        message.extend_from_slice(raw);
        let parsed = MessageParser::default()
            .parse(&message)
            .ok_or(Error::BodyUnavailable)?;
        // Escape plain text before it reaches the same isolated renderer as HTML.
        let html = parsed.body_html(0).ok_or(Error::BodyUnavailable)?;
        if html.len() > 2 * 1024 * 1024 {
            return Err(Error::Size);
        }
        Ok(html.into_owned())
    }
}

fn param<'a>(params: &'a BodyParams<'_>, key: &str) -> Option<&'a str> {
    params
        .as_ref()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_ref())
}

// Decode RFC 2231 continuations and encoded words with the existing MIME parser.
// No message-controlled field can add another header or change the selected section.
fn filename(params: &BodyParams<'_>, key: &str) -> Option<String> {
    let mut header = String::from("Content-Disposition: attachment");
    let mut found = false;
    for (name, value) in params.iter().flatten() {
        let lower = name.to_ascii_lowercase();
        let Some(tail) = lower.strip_prefix(key) else {
            continue;
        };
        if !tail.is_empty() && !tail.starts_with('*') {
            continue;
        }
        found = true;
        if !tail.bytes().all(|c| c == b'*' || c.is_ascii_digit())
            || value.len() > 4096
            || header.len() > 8192
            || value.contains(['\r', '\n', '\0'])
        {
            return Some("—".into());
        }
        header.push_str(&format!(
            "; filename{tail}=\"{}\"",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    if !found {
        return None;
    }
    header.push_str("\r\n\r\n");
    Some(
        MessageParser::default()
            .parse_headers(header.as_bytes())
            .and_then(|m| {
                m.root_part()
                    .attachment_name()
                    .filter(|v| !v.trim().is_empty() && v.len() <= 1024)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "—".into()),
    )
}

fn name(common: &Common<'_>) -> Option<String> {
    common
        .disposition
        .as_ref()
        .and_then(|d| filename(&d.params, "filename"))
        .or_else(|| filename(&common.ty.params, "name"))
}

fn content_id<'a>(node: &'a Node<'_>) -> Option<&'a str> {
    match node {
        Node::Text { other, .. } | Node::Basic { other, .. } | Node::Message { other, .. } => {
            other.id.as_deref()
        }
        Node::Multipart { .. } => None,
    }
}

impl Plan {
    pub fn build(root: &Node<'_>) -> Result<Self> {
        let mut files = List {
            entries: vec![],
            more: false,
        };
        let body = walk(root, &mut vec![], true, &mut files, &mut 512)?;
        Ok(Self { body, files })
    }
}

fn walk(
    node: &Node<'_>,
    path: &mut Vec<u32>,
    eligible: bool,
    files: &mut List,
    remaining: &mut usize,
) -> Result<Option<Body>> {
    if path.len() > 16 || *remaining == 0 {
        return Err(Error::Size);
    }
    *remaining -= 1;
    let (common, part) = match node {
        Node::Multipart { common, bodies, .. } => {
            let subtype = &common.ty.subtype;
            let alt = subtype.eq_ignore_ascii_case("alternative");
            let related = subtype.eq_ignore_ascii_case("related");
            let start = param(&common.ty.params, "start");
            let allowed = eligible
                && name(common).is_none()
                && common
                    .disposition
                    .as_ref()
                    .is_none_or(|d| d.ty.eq_ignore_ascii_case("inline"));
            let mut selected: Option<Body> = None;
            for (i, child) in bodies.iter().enumerate() {
                let root = !related || start.map_or(i == 0, |id| content_id(child) == Some(id));
                let candidate = allowed && root && (alt || selected.is_none());
                path.push((i + 1) as u32);
                let found = walk(child, path, candidate, files, remaining)?;
                path.pop();
                if let Some(body) = found
                    && (selected.is_none() || body.html)
                {
                    selected = Some(body);
                }
            }
            return Ok(selected);
        }
        Node::Text { common, other, .. }
        | Node::Basic { common, other, .. }
        | Node::Message { common, other, .. } => (common, other),
    };
    let filename = name(common);
    let inline = common
        .disposition
        .as_ref()
        .is_some_and(|d| d.ty.eq_ignore_ascii_case("inline"));
    let html = common.ty.subtype.eq_ignore_ascii_case("html");
    if eligible
        && matches!(node, Node::Text { .. })
        && (html || common.ty.subtype.eq_ignore_ascii_case("plain"))
        && filename.is_none()
        && (inline || common.disposition.is_none())
    {
        let charset = param(&common.ty.params, "charset").unwrap_or("utf-8");
        if charset.is_empty()
            || charset.len() > 64
            || !charset
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
        {
            return Err(Error::BodyUnavailable);
        }
        let encoding = match part.transfer_encoding {
            Encoding::SevenBit => "7bit",
            Encoding::EightBit => "8bit",
            Encoding::Binary => "binary",
            Encoding::Base64 => "base64",
            Encoding::QuotedPrintable => "quoted-printable",
            Encoding::Other(_) => return Err(Error::BodyUnavailable),
        };
        let kind = if html { "html" } else { "plain" };
        let header = format!(
            "MIME-Version: 1.0\r\nContent-Type: text/{kind}; charset={charset}\r\nContent-Transfer-Encoding: {encoding}\r\n\r\n"
        );
        return Ok(Some(Body {
            path: if path.is_empty() {
                vec![1]
            } else {
                path.clone()
            },
            octets: part.octets,
            html,
            header,
        }));
    }
    if files.entries.len() >= 250 {
        files.more = true;
        return Ok(None);
    }
    let encoded = !matches!(
        part.transfer_encoding,
        Encoding::SevenBit | Encoding::EightBit | Encoding::Binary
    );
    let media = format!("{}/{}", common.ty.ty, common.ty.subtype);
    files.entries.push(
        mime_entry(
            filename.as_deref().unwrap_or("—"),
            &media,
            part.octets,
            inline,
            encoded,
        )
        .map_err(|_| Error::BodyUnavailable)?,
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use imap_proto::{AttributeValue, Response};

    fn plan(description: &str) -> Result<Plan> {
        let data = format!("* 1 FETCH (BODYSTRUCTURE {description})\r\n");
        let (_, Response::Fetch(_, attrs)) = Response::from_bytes(data.as_bytes()).unwrap() else {
            panic!()
        };
        let AttributeValue::BodyStructure(node) = &attrs[0] else {
            panic!()
        };
        Plan::build(node)
    }

    #[test]
    fn plain_text_is_decoded_and_escaped_before_rendering() {
        let body = plan(r#"("TEXT" "PLAIN" ("CHARSET" "utf-8") NIL NIL "BASE64" 12 1)"#)
            .unwrap()
            .body
            .unwrap();
        assert_eq!(body.path, vec![1]);
        let html = body.decode(b"PGI+eDwvYj4=").unwrap();
        assert!(html.contains("&lt;b") && !html.contains("<b>"));
        assert_eq!(body.decode(b"PGI+"), Err(Error::BodyUnavailable));
    }

    #[test]
    fn attachments_cannot_replace_the_message_body() {
        let parsed=plan(r#"(("TEXT" "HTML" NIL NIL NIL "7BIT" 80 1 NIL ("ATTACHMENT" ("FILENAME" "view.html")))("TEXT" "PLAIN" NIL NIL NIL "7BIT" 2 1)("TEXT" "HTML" ("NAME" "other.html") NIL NIL "7BIT" 80 1) "MIXED")"#).unwrap();
        assert_eq!(parsed.body.unwrap().path, vec![2]);
        assert_eq!(parsed.files.entries.len(), 2);
        assert_eq!(parsed.files.entries[0].name, "view.html");
        assert_eq!(parsed.files.entries[1].name, "other.html");
        let only =
            plan(r#"("TEXT" "PLAIN" NIL NIL NIL "7BIT" 90 2 NIL ("ATTACHMENT" NIL))"#).unwrap();
        assert!(only.body.is_none());
        assert_eq!(only.files.entries.len(), 1);
    }

    #[test]
    fn related_start_and_alternative_follow_section_numbers() {
        let p=plan(r#"(("IMAGE" "PNG" NIL "<logo>" NIL "BASE64" 22 NIL ("INLINE" NIL))("TEXT" "HTML" NIL "<main>" NIL "QUOTED-PRINTABLE" 10 1) "RELATED" ("START" "<main>"))"#).unwrap();
        let body = p.body.unwrap();
        assert_eq!(body.path, vec![2]);
        assert_eq!(body.decode(b"<p>=3D</p>").unwrap(), "<p>=</p>");
        assert!(p.files.entries[0].inline);
        assert!(p.files.entries[0].transfer_size);
        let alt=plan(r#"(("TEXT" "HTML" NIL NIL NIL "7BIT" 3 1)("TEXT" "PLAIN" NIL NIL NIL "7BIT" 1 1) "ALTERNATIVE")"#).unwrap();
        assert_eq!(alt.body.unwrap().path, vec![1]);
        assert!(alt.files.entries.is_empty());
    }

    #[test]
    fn encoded_names_are_checked_after_decoding() {
        let file=plan(r#"("APPLICATION" "PDF" NIL NIL NIL "BASE64" 100 NIL ("ATTACHMENT" ("FILENAME*" "utf-8''test%E2%80%AE.pdf.exe")))"#).unwrap();
        let entry = &file.files.entries[0];
        assert!(!entry.name.contains('\u{202e}'));
        assert!(entry.suspicious);
        assert_eq!(entry.extension.as_deref(), Some(".exe"));
    }

    #[test]
    fn limits_and_invalid_charset_fail_closed() {
        assert!(matches!(
            plan(r#"("TEXT" "HTML" ("CHARSET" "bad;name") NIL NIL "7BIT" 12 1)"#),
            Err(Error::BodyUnavailable)
        ));
        let tree = format!(
            "{}{}{}",
            "(".repeat(17),
            r#"("TEXT" "PLAIN" NIL NIL NIL "7BIT" 1 1)"#,
            " \"MIXED\")".repeat(17)
        );
        assert!(matches!(plan(&tree), Err(Error::Size)));
    }
}
