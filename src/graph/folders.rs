//! Read one page of visible folders. Navigation never uses display names as IDs.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub display_name: String,
    pub child_folder_count: usize,
    pub unread_item_count: usize,
}

pub struct Directory {
    pub parent: Option<Entry>,
    pub entries: Vec<Entry>,
    pub next: Option<Url>,
}

fn endpoint_for(parent: Option<&Entry>) -> Result<Url, GraphError> {
    let fields = "id,displayName,childFolderCount,unreadItemCount";
    let mut url = if let Some(entry) = parent {
        validate_id(&entry.id)?;
        endpoint(&["mailFolders", &entry.id, "childFolders"], fields)?
    } else {
        endpoint(&["mailFolders"], fields)?
    };
    url.query_pairs_mut().append_pair("$top", "50");
    Ok(url)
}

fn page_url(base: &Url, link: &str) -> Result<Url, GraphError> {
    let url = checked_continuation(base, link)?;
    // Opaque folder IDs can differ by case.
    if url.path() != base.path() {
        return Err(InvalidData);
    }
    Ok(url)
}

pub(crate) fn read(
    token: &str,
    parent: Option<Entry>,
    next: Option<&Url>,
) -> Result<Directory, GraphError> {
    let base = endpoint_for(parent.as_ref())?;
    let url = match next {
        Some(link) => page_url(&base, link.as_str())?,
        None => base.clone(),
    };
    let page: Page<Entry> = get(&client()?, token, url.clone(), None, 2 * MIB)?;
    let after = page
        .next_link
        .as_deref()
        .map(|s| page_url(&base, s))
        .transpose()?;
    if after.as_ref() == Some(&url) {
        return Err(InvalidData);
    }
    directory(parent, page.value, after)
}

pub(crate) fn directory(
    parent: Option<Entry>,
    mut entries: Vec<Entry>,
    next: Option<Url>,
) -> Result<Directory, GraphError> {
    if entries.len() > INBOX_SIZE {
        return Err(InvalidData);
    }
    let mut ids = HashSet::new();
    for item in &mut entries {
        validate_id(&item.id)?;
        if !ids.insert(item.id.clone())
            || parent.as_ref().is_some_and(|p| p.id == item.id)
            || item.display_name.trim().is_empty()
            || item.display_name.len() > 4096
        {
            return Err(InvalidData);
        }
        item.display_name = display_text(&item.display_name, false);
    }
    Ok(Directory {
        parent,
        entries,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Entry {
        Entry {
            id: "Ab/c==".into(),
            display_name: "Notes\nA\u{202e}".into(),
            child_folder_count: 2,
            unread_item_count: 3,
        }
    }

    #[test]
    fn navigation_binds_every_page_to_its_parent() {
        let root = endpoint_for(None).unwrap();
        assert_eq!(root.path(), "/v1.0/me/mailFolders");
        assert!(!root.as_str().contains("includeHiddenFolders"));
        let child = endpoint_for(Some(&example())).unwrap();
        assert_eq!(child.path(), "/v1.0/me/mailFolders/Ab%2Fc==/childFolders");
        assert!(page_url(&child, root.as_str()).is_err());
        assert!(page_url(&child, &child.as_str().replace("Ab", "ab")).is_err());
        assert!(
            page_url(
                &child,
                &child.as_str().replace("graph.microsoft.com", "example.org")
            )
            .is_err()
        );
        assert!(page_url(&child, &format!("{child}&$skip=50")).is_ok());
        assert_eq!(
            folder_url(&example().id).unwrap().path(),
            "/v1.0/me/mailFolders/Ab%2Fc==/messages"
        );
        assert!(folder_url("../messages").is_err());
        assert!(folder_key(Folder::Other, None).is_err());
    }

    #[test]
    fn folder_names_are_display_only_and_pages_are_bounded() {
        let e = example();
        let d = directory(None, vec![e.clone()], None).unwrap();
        assert_eq!(d.entries[0].display_name, "Notes A[U+202E]");
        assert!(directory(None, vec![e.clone(); 2], None).is_err());
        assert!(directory(Some(e.clone()), vec![e.clone()], None).is_err());
        assert!(directory(None, vec![e; 51], None).is_err());
    }
}
