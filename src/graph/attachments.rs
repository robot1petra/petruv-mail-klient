//! Names and lengths for display only. Never use these strings as paths.
use super::{GraphError, IMMUTABLE, InvalidData, Url, client, endpoint, get, validate_id};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

const FIELDS: &str = "id,name,size,isInline";
const PAGE_SIZE: usize = 50;
// Bound both network work and the number of native cards in one reader.
const MAX_PAGES: usize = 5;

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
    id: String,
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
    let mut url = endpoint(&["messages", id, "attachments"], FIELDS)?;
    url.query_pairs_mut()
        .append_pair("$top", &PAGE_SIZE.to_string());
    Ok(url)
}
fn suspicious_name(raw: &str) -> bool {
    if raw.trim() != raw
        || raw.ends_with('.')
        || raw.encode_utf16().count() > 255
        || raw.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
    {
        return true;
    }
    let mut parts = raw.split('.');
    let stem = parts
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if stem.is_empty()
        || matches!(
            stem.as_str(),
            "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
        )
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
    {
        return true;
    }
    // Check every interior extension, including padded ones.
    parts.next_back();
    parts.any(|part| {
        matches!(
            part.trim().to_ascii_lowercase().as_str(),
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
                | "vbs"
                | "scr"
                | "msi"
                | "com"
                | "url"
                | "hta"
                | "docm"
                | "xlsm"
                | "pptm"
        )
    })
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
    let suspicious = name != *raw || suspicious_name(raw);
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
fn continuation(base: &Url, link: &str) -> Result<Url, GraphError> {
    let next = super::checked_continuation(base, link)?;
    if next.path() != base.path() {
        return Err(InvalidData);
    }
    let (mut projection, mut cursor, mut top) = (false, false, false);
    for (key, value) in next.query_pairs() {
        match key.as_ref() {
            "$select" if !projection && value == FIELDS => projection = true,
            "$top"
                if !top
                    && value
                        .parse::<usize>()
                        .is_ok_and(|n| (1..=PAGE_SIZE).contains(&n)) =>
            {
                top = true
            }
            "$skip" | "$skiptoken" if !cursor && !value.is_empty() => cursor = true,
            _ => return Err(InvalidData),
        }
    }
    if !projection || !cursor {
        return Err(InvalidData);
    }
    Ok(next)
}
fn collect(
    base: Url,
    mut fetch: impl FnMut(Url) -> Result<Page, GraphError>,
) -> Result<List, GraphError> {
    let mut visited = HashSet::new();
    let mut ids = HashMap::new();
    let mut next = base.clone();
    let mut entries = Vec::new();
    for _ in 0..MAX_PAGES {
        if !visited.insert(next.clone()) {
            return Err(InvalidData);
        }
        let page = fetch(next)?;
        if page.value.len() > PAGE_SIZE {
            return Err(InvalidData);
        }
        for row in page.value {
            validate_id(&row.id)?;
            let id = row.id.clone();
            let entry = project(row)?;
            if let Some(&index) = ids.get(&id) {
                if entries[index] != entry {
                    return Err(InvalidData);
                }
            } else {
                ids.insert(id, entries.len());
                entries.push(entry);
            }
        }
        let Some(link) = page.next else {
            if entries.is_empty() {
                return Err(InvalidData);
            }
            return Ok(List {
                entries,
                more: false,
            });
        };
        next = continuation(&base, &link)?;
    }
    if entries.is_empty() || visited.contains(&next) {
        return Err(InvalidData);
    }
    Ok(List {
        entries,
        more: true,
    })
}
pub fn list(token: &str, id: &str) -> Result<List, GraphError> {
    let http = client()?;
    collect(url(id)?, |page| {
        get(&http, token, page, Some(IMMUTABLE), 256 * 1024)
    })
}
pub(crate) fn sample(unicode: bool) -> Result<List, GraphError> {
    let json = if unicode {
        r#"{"value":[{"id":"A","name":"doklad\u202Efdp.exe","size":1536,"isInline":false}]}"#
    } else {
        r#"{"value":[{"id":"B","name":"Program porady.pdf","size":184000,"isInline":false}]}"#
    };
    collect(url("sample")?, |_| {
        serde_json::from_str(json).map_err(|_| InvalidData)
    })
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
                .any(|(k, v)| k == "$select" && v == "id,name,size,isInline")
        );
        assert!(u.query_pairs().any(|(k, v)| k == "$top" && v == "50"));
        assert_eq!(url("../"), Err(InvalidData));
        for raw in [
            r#"{"value":[{"id":"a","name":"x","size":1,"isInline":true,"contentBytes":"AA=="}]}"#,
            r#"{"value":[{"id":"a","name":"x","size":1,"isInline":false,"item":{}}]}"#,
            r#"{"value":[{"id":"a","name":"x","size":-1,"isInline":false}]}"#,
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
            "x.ExE .v2.pdf",
            "AUX.txt",
            "lpt².docx",
            "com1 .v2.xlsx",
            "a?.pdf",
            ".pdf",
            "a\\b.pdf",
            "..:x.txt",
            "p\u{200b}.txt",
            "x.pdf ",
            "x\r\n.pdf",
            "x\u{e0041}.txt",
        ] {
            let row = project(Row {
                id: "a".into(),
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
    fn page(range: std::ops::Range<usize>, next: Option<String>) -> Page {
        Page {
            value: range
                .map(|i| Row {
                    id: format!("A{i}"),
                    name: "a.txt".into(),
                    size: i as u64,
                    inline: true,
                    _bytes: (),
                    _item: (),
                })
                .collect(),
            next,
        }
    }
    #[test]
    fn keep_same_named_files_and_skip_overlapping_ids() {
        let base = url("Aa").unwrap();
        let second = format!("{base}&%24skiptoken=a%2Bb%3D");
        let third = format!("{base}&$skip=99");
        let mut pages = [
            (base.to_string(), page(0..50, Some(second.clone()))),
            (second, page(49..99, Some(third.clone()))),
            (third, page(99..101, None)),
        ]
        .into_iter();
        let result = collect(base, |request| {
            let (expected, response) = pages.next().unwrap();
            assert_eq!(request.as_str(), expected);
            Ok(response)
        })
        .unwrap();
        assert!(!result.more);
        assert_eq!(
            result.entries.iter().map(|e| e.bytes).collect::<Vec<_>>(),
            (0..101).collect::<Vec<_>>()
        );
    }
    #[test]
    fn reject_other_messages_cycles_and_expanded_content_before_fetch() {
        let base = url("Aa").unwrap();
        for bad in [
            format!("{}&$skip=1", url("aa").unwrap()),
            format!("{base}&$skip=1&$expand=item"),
            format!("{base}&$skip=1&$select=contentBytes"),
            format!("{base}&$skip=1&$skiptoken=z"),
            format!("{base}&$skip=1").replace("graph.microsoft.com", "example.org"),
            format!("{base}&$skip=1").replace("id%2Cname", "contentBytes%2Cname"),
        ] {
            let mut calls = 0;
            assert_eq!(
                collect(base.clone(), |_| {
                    calls += 1;
                    Ok(page(0..1, Some(bad.clone())))
                }),
                Err(InvalidData)
            );
            assert_eq!(calls, 1);
        }
        let next = format!("{base}&$skip=1");
        let mut calls = 0;
        assert_eq!(
            collect(base.clone(), |_| {
                calls += 1;
                Ok(page(0..1, Some(next.clone())))
            }),
            Err(InvalidData)
        );
        assert_eq!(calls, 2);
        assert_eq!(
            collect(base.clone(), |u| {
                if u == base {
                    Ok(page(0..1, Some(next.clone())))
                } else {
                    Err(GraphError::Network)
                }
            }),
            Err(GraphError::Network)
        );
        assert_eq!(
            collect(base.clone(), |u| {
                if u == base {
                    Ok(page(0..1, Some(next.clone())))
                } else {
                    let mut changed = page(0..1, None);
                    changed.value[0].size = 55;
                    Ok(changed)
                }
            }),
            Err(InvalidData)
        );
    }
    #[test]
    fn invalid_or_partial_lists_are_never_reported_as_complete() {
        let base = url("Aa").unwrap();
        for n in [0, 51] {
            assert_eq!(
                collect(base.clone(), |_| Ok(page(0..n, None))),
                Err(InvalidData)
            );
        }
        let mut count = 0;
        let result = collect(base.clone(), |_| {
            let start = count * PAGE_SIZE;
            count += 1;
            Ok(page(
                start..start + PAGE_SIZE,
                Some(format!("{base}&$skip={}", start + PAGE_SIZE)),
            ))
        })
        .unwrap();
        assert_eq!(count, MAX_PAGES);
        assert_eq!(result.entries.len(), MAX_PAGES * PAGE_SIZE);
        assert!(result.more);
        assert!(!suspicious_name("COM10.2026.pdf"));
        assert!(!suspicious_name("Rozpočet.1.2.xlsx"));
        assert!(suspicious_name(&format!("{}.txt", "a".repeat(252))));
    }
}
