//! No CID becomes a URL. Resolve only in one message, under the active account.
#![forbid(unsafe_code)]
use super::{GraphError, InvalidData, validate_id};
use crate::{html::Block, inline};
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Pictures = BTreeMap<String, inline::Picture>;

pub(crate) const MAX_INLINE: usize = 10;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum InlineIds {
    Absent,
    TooMany,
    Ready(Vec<String>),
}

// Each placement creates a separate native image, even for repeated IDs.
pub(crate) fn ids(blocks: &[Block]) -> InlineIds {
    fn walk(blocks: &[Block], out: &mut Vec<String>) -> Option<()> {
        for block in blocks {
            match block {
                Block::Placeholder {
                    image: true,
                    cid: Some(id),
                    ..
                } => {
                    if out.len() == MAX_INLINE {
                        return None;
                    }
                    out.push(id.clone());
                }
                Block::Table { cells, .. } => {
                    for cell in cells {
                        walk(&cell.content, out)?;
                    }
                }
                _ => {}
            }
        }
        Some(())
    }
    let mut out = vec![];
    if walk(blocks, &mut out).is_none() {
        return InlineIds::TooMany;
    }
    if out.is_empty() {
        return InlineIds::Absent;
    }
    out.sort_unstable();
    out.dedup();
    InlineIds::Ready(out)
}

#[derive(Deserialize)]
struct Page {
    value: Vec<Row>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    #[serde(rename = "@odata.type")]
    kind: String,
    id: String,
    size: usize,
    is_inline: bool,
    content_type: Option<String>,
    content_id: Option<String>,
    content_bytes: Option<String>,
}
impl Row {
    fn cid(&self) -> Option<&str> {
        let id = self.content_id.as_deref()?;
        let id = id
            .strip_prefix('<')
            .and_then(|v| v.strip_suffix('>'))
            .unwrap_or(id);
        crate::html::valid_cid(id).then_some(id)
    }
    fn format(&self) -> Result<u8, GraphError> {
        validate_id(&self.id)?;
        if !self.is_inline
            || self.kind.trim_start_matches('#') != "microsoft.graph.fileAttachment"
            || !(1..=inline::MAX_BYTES).contains(&self.size)
        {
            return Err(InvalidData);
        }
        match self
            .content_type
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "image/png" => Ok(inline::PNG),
            "image/jpeg" => Ok(inline::JPEG),
            _ => Err(InvalidData),
        }
    }
}
fn resolve<'a>(page: &'a Page, requested: &[String]) -> Result<Vec<&'a Row>, GraphError> {
    if requested.is_empty()
        || requested.len() > MAX_INLINE
        || page.next.is_some()
        || page.value.len() > 50
        || page.value.iter().any(|r| r.content_bytes.is_some())
    {
        return Err(InvalidData);
    }
    requested
        .iter()
        .map(|id| {
            let mut matches = page
                .value
                .iter()
                .filter(|row| row.cid() == Some(id.as_str()));
            let row = matches.next().ok_or(InvalidData)?;
            if matches.next().is_some() || page.value.iter().filter(|r| r.id == row.id).count() != 1
            {
                return Err(InvalidData);
            }
            row.format()?;
            Ok(row)
        })
        .collect()
}
fn bytes(row: &Row, detail: Row) -> Result<Vec<u8>, GraphError> {
    use base64::Engine;
    if row.id != detail.id
        || row.cid() != detail.cid()
        || row.size != detail.size
        || row.format()? != detail.format()?
    {
        return Err(InvalidData);
    }
    let encoded = detail.content_bytes.ok_or(InvalidData)?;
    if encoded.len() > inline::MAX_BYTES.div_ceil(3) * 4 {
        return Err(InvalidData);
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| InvalidData)?;
    if data.is_empty() || data.len() > inline::MAX_BYTES {
        return Err(InvalidData);
    }
    Ok(data)
}
#[cfg(windows)]
pub(crate) fn fetch(
    token: &str,
    message: &str,
    requested: &[String],
) -> Result<Pictures, GraphError> {
    use super::{IMMUTABLE, client, endpoint, get};
    validate_id(message)?;
    let http = client()?;
    let fields = "id,isInline,contentId,contentType,size";
    let mut url = endpoint(&["messages", message, "attachments"], fields)?;
    url.query_pairs_mut().append_pair("$top", "50");
    let page: Page = get(&http, token, url, Some(IMMUTABLE), 256 * 1024)?;
    let selected = resolve(&page, requested)?;
    let mut result = Pictures::new();
    let mut left = inline::TOTAL;
    for row in selected {
        let url = endpoint(
            &["messages", message, "attachments", &row.id],
            &format!("{fields},contentBytes"),
        )?;
        let detail: Row = get(&http, token, url, Some(IMMUTABLE), 7 * 1024 * 1024)?;
        let picture = crate::isolated::picture(row.format()?, bytes(row, detail)?, left)
            .ok_or(InvalidData)?;
        left = left.checked_sub(picture.cost).ok_or(InvalidData)?;
        result.insert(row.cid().ok_or(InvalidData)?.to_owned(), picture);
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> Row {
        serde_json::from_str(r##"{"@odata.type":"#microsoft.graph.fileAttachment","id":"A1","contentId":"<A@demo>","size":3,"contentType":"image/png","isInline":true}"##).unwrap()
    }
    #[test]
    fn resolve_only_unique_inline_file_in_complete_page() {
        let ids = vec!["A@demo".to_owned()];
        let mut page = Page {
            value: vec![row()],
            next: None,
        };
        assert_eq!(resolve(&page, &ids).unwrap().len(), 1);
        assert!(resolve(&page, &vec!["A@demo".to_string(); 11]).is_err());
        assert!(resolve(&page, &["a@demo".into()]).is_err());
        page.next = Some("more".into());
        assert!(resolve(&page, &ids).is_err());
        page.next = None;
        page.value.push(row());
        page.value[1].id = "A2".into();
        assert!(resolve(&page, &ids).is_err());
        page.value.pop();
        page.value[0].is_inline = false;
        assert!(resolve(&page, &ids).is_err());
        page.value[0].is_inline = true;
        page.value[0].content_type = Some("image/svg+xml".into());
        assert!(resolve(&page, &ids).is_err());
        page.value[0] = row();
        page.value[0].size = inline::MAX_BYTES + 1;
        assert!(resolve(&page, &ids).is_err());
    }
    #[test]
    fn do_not_accept_substituted_attachment() {
        let mut detail = row();
        detail.content_bytes = Some("AQID".into());
        assert_eq!(bytes(&row(), detail).unwrap(), [1, 2, 3]);
        let mut detail = row();
        detail.content_bytes = Some("AQID".into());
        detail.content_id = Some("other".into());
        assert!(bytes(&row(), detail).is_err());
    }
    #[test]
    fn image_limit_counts_nested_placements_and_ignores_hidden_and_remote_images() {
        let placed = "<table><tr><th>Title</th><td><img src='cid:a'></td></tr></table>";
        for count in [0, 10, 11] {
            let input = format!(
                "{}<img hidden src='cid:b'><img src='https://images.example/a'>",
                placed.repeat(count)
            );
            let mut blocks = crate::html::convert(&input, crate::language::Language::En);
            assert!(crate::html::validate(&mut blocks));
            let expected = match count {
                0 => InlineIds::Absent,
                10 => InlineIds::Ready(vec!["a".into()]),
                _ => InlineIds::TooMany,
            };
            assert_eq!(ids(&blocks), expected);
        }
    }

    #[test]
    fn collect_only_visible_cids_and_never_serialize_into_quotes() {
        let mut blocks = crate::html::convert(
            r#"<img src="cid:A%40demo"><img src="CID:A@demo"><img hidden src="cid:B"><img src="https://images.example/a"><img src="cid:../path"><img src="cid:%00">"#,
            crate::language::Language::En,
        );
        assert!(crate::html::validate(&mut blocks));
        assert_eq!(ids(&blocks), InlineIds::Ready(vec!["A@demo".into()]));
        let repeats = std::iter::repeat_n(blocks.clone(), 6)
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(ids(&repeats), InlineIds::TooMany);
        assert!(!crate::html::citation(&blocks).contains("A@demo"));
    }
}
