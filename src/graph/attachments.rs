//! Names and lengths for display only. Never use these strings as paths.
use super::{GraphError, IMMUTABLE, InvalidData, Url, client, endpoint, get, validate_id};
use serde::Deserialize;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub extension: Option<String>,
    pub bytes: u64,
    pub inline: bool,
    pub suspicious: bool,
    pub unsupported: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub entries: Vec<Entry>,
    pub more: bool,
}
#[derive(Deserialize)]
struct Page {
    value: Vec<Row>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}
#[derive(Deserialize)]
struct Row {
    name: String,
    size: u64,
    #[serde(rename = "isInline")]
    inline: bool,
    // These are outside the projection. Reject unexpected data instead of
    // accepting it as a valid metadata response.
    #[serde(default, rename = "contentBytes")]
    _bytes: (),
    #[serde(default, rename = "item")]
    _item: (),
}
fn url(id: &str) -> Result<Url, GraphError> {
    validate_id(id)?;
    let mut url = endpoint(&["messages", id, "attachments"], "name,size,isInline")?;
    url.query_pairs_mut().append_pair("$top", "50");
    Ok(url)
}
fn project(row: Row) -> Result<Entry, GraphError> {
    let raw = &row.name;
    if raw.trim().is_empty() || raw.len() > 1024 {
        return Err(InvalidData);
    }
    let mut label = String::new();
    for c in raw.chars() {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{200c}' | '\u{200d}') {
            let _ = write!(label, "[U+{:04X}]", c as u32);
        } else {
            label.push(c)
        }
    }
    let name = crate::inspection::mark(&label);
    let parts = raw.rsplit_once('.');
    // A standalone suffix has a fixed reading order. Do not copy ambiguous
    // punctuation or directional characters into that separate field.
    let extension = parts
        .filter(|(base, ext)| {
            !base.is_empty()
                && !ext.is_empty()
                && ext.len() <= 16
                && ext.bytes().all(|c| c.is_ascii_alphanumeric())
        })
        .map(|(_, ext)| format!(".{}", ext.to_ascii_lowercase()));
    let suspicious = name != *raw
        || raw.contains(['/', '\\', ':'])
        || raw.trim() != raw
        || raw.ends_with('.')
        || parts.is_some_and(|(base, _)| {
            base.rsplit_once('.').is_some_and(|(_, part)| {
                matches!(
                    part.to_ascii_lowercase().as_str(),
                    "pdf"
                        | "txt"
                        | "jpeg"
                        | "jpg"
                        | "png"
                        | "docx"
                        | "xlsx"
                        | "pptx"
                        | "exe"
                        | "cmd"
                        | "bat"
                        | "js"
                        | "lnk"
                        | "ps1"
                )
            })
        });
    let unsupported = !matches!(
        extension.as_deref(),
        Some(".pdf" | ".txt" | ".jpeg" | ".jpg" | ".png" | ".docx" | ".xlsx" | ".pptx")
    );
    Ok(Entry {
        name,
        extension,
        bytes: row.size,
        inline: row.inline,
        suspicious,
        unsupported,
    })
}
impl Page {
    fn list(self) -> Result<List, GraphError> {
        if self.value.is_empty() || self.value.len() > 50 {
            return Err(InvalidData);
        }
        Ok(List {
            entries: self
                .value
                .into_iter()
                .map(project)
                .collect::<Result<_, _>>()?,
            more: self.next.is_some(),
        })
    }
}
pub fn list(token: &str, id: &str) -> Result<List, GraphError> {
    let page: Page = get(&client()?, token, url(id)?, Some(IMMUTABLE), 256 * 1024)?;
    page.list()
}
pub(crate) fn sample(unicode: bool) -> Result<List, GraphError> {
    let json = if unicode {
        r#"{"value":[{"name":"doklad\u202Efdp.exe","size":1536,"isInline":false}]}"#
    } else {
        r#"{"value":[{"name":"Program porady.pdf","size":184000,"isInline":false}]}"#
    };
    serde_json::from_str::<Page>(json)
        .map_err(|_| InvalidData)?
        .list()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_metadata_for_one_opaque_message() {
        let u = url("aa/BB==").unwrap();
        assert_eq!(u.path(), "/v1.0/me/messages/aa%2FBB==/attachments");
        assert_eq!(u.query_pairs().count(), 2);
        assert!(
            u.query_pairs()
                .any(|(k, v)| k == "$select" && v == "name,size,isInline")
        );
        assert!(u.query_pairs().any(|(k, v)| k == "$top" && v == "50"));
        assert_eq!(url("../"), Err(InvalidData));
        for raw in [
            r#"{"value":[{"name":"x","size":1,"isInline":true,"contentBytes":"AA=="}]}"#,
            r#"{"value":[{"name":"x","size":1,"isInline":false,"item":{}}]}"#,
            r#"{"value":[{"name":"x","size":-1,"isInline":false}]}"#,
        ] {
            assert!(serde_json::from_str::<Page>(raw).is_err());
        }
    }
    #[test]
    fn separate_last_suffix_and_mark_controls() {
        let row = sample(true).unwrap().entries.remove(0);
        assert_eq!(row.name, "doklad[U+202E]fdp.exe");
        assert_eq!(row.extension.as_deref(), Some(".exe"));
        assert!(row.suspicious && row.unsupported);
        let row = sample(false).unwrap().entries.remove(0);
        assert_eq!(row.extension.as_deref(), Some(".pdf"));
        assert!(!row.suspicious && !row.unsupported);
        for name in [
            "s.pdf.exe",
            "x.exe.PDF",
            "a\\b.pdf",
            "..:x.txt",
            "p\u{200b}.txt",
            "x.pdf ",
            "x\r\n.pdf",
            "x\u{e0041}.txt",
        ] {
            let row = project(Row {
                name: name.into(),
                size: 1,
                inline: false,
                _bytes: (),
                _item: (),
            })
            .unwrap();
            assert!(row.suspicious);
            assert!(!row.name.chars().any(char::is_control));
        }
    }
    #[test]
    fn invalid_or_partial_lists_are_never_reported_as_complete() {
        let page = |n| Page {
            value: (0..n)
                .map(|_| Row {
                    name: "a.txt".into(),
                    size: 0,
                    inline: true,
                    _bytes: (),
                    _item: (),
                })
                .collect(),
            next: Some("ignored".into()),
        };
        assert_eq!(page(0).list(), Err(InvalidData));
        assert_eq!(page(51).list(), Err(InvalidData));
        assert!(page(1).list().unwrap().more);
    }
}
