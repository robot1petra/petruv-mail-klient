//! Offline disclosure of host names only. No path, query or navigation capability.
use super::Block;
use std::collections::HashSet;

#[derive(Debug, PartialEq)]
pub(crate) struct Destination {
    pub ascii: String,
    pub unicode: Option<String>,
    pub bold_from: Option<usize>,
}

fn destination(value: &str) -> Destination {
    // Older local demonstrations carry full URLs. Live IPC has already
    // discarded everything except the parsed host or the blocked marker.
    let ascii = if value.contains("://") {
        url::Url::parse(value)
            .ok()
            .filter(|u| {
                matches!(u.scheme(), "https" | "http")
                    && u.username().is_empty()
                    && u.password().is_none()
            })
            .and_then(|u| u.host_str().map(str::to_owned))
    } else {
        url::Host::parse(value)
            .ok()
            .map(|h| h.to_string())
            .filter(|h| h == value && h.is_ascii())
    }
    .unwrap_or_else(|| "—".into());
    let host = ascii.strip_suffix('.').unwrap_or(&ascii);
    let bold_from =
        if matches!(url::Host::parse(host), Ok(url::Host::Domain(_))) && !host.contains("..") {
            psl::domain_str(host).map(|d| host.len() - d.len())
        } else {
            None
        };
    let unicode = if ascii.contains("xn--") {
        let (name, status) = idna::domain_to_unicode(&ascii);
        (status.is_ok() && name != ascii && idna::domain_to_ascii(&name).is_ok_and(|s| s == ascii))
            .then(|| super::visible_text(&name))
    } else {
        None
    };
    Destination {
        ascii,
        unicode,
        bold_from,
    }
}

pub(crate) fn collect(blocks: &[Block]) -> Vec<Destination> {
    fn walk(blocks: &[Block], seen: &mut HashSet<String>, out: &mut Vec<Destination>) {
        for block in blocks {
            match block {
                Block::Link(host) => {
                    let d = destination(host);
                    if seen.insert(d.ascii.clone()) {
                        out.push(d);
                    }
                }
                Block::Table { cells, .. } => {
                    for cell in cells {
                        walk(&cell.content, seen, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut HashSet::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registrable_suffix_ignores_misleading_prefix_and_respects_private_suffixes() {
        for (host, expected) in [
            ("login.microsoft.com.example.org", "example.org"),
            ("portal.example.co.uk", "example.co.uk"),
            ("www.one.github.io", "one.github.io"),
            ("a.example.org.", "example.org."),
        ] {
            let d = destination(host);
            assert_eq!(&d.ascii[d.bold_from.unwrap()..], expected);
        }
        for host in ["co.uk", "localhost", "127.0.0.1", "[::1]", "—"] {
            assert!(destination(host).bold_from.is_none());
        }
    }
    #[test]
    fn international_names_round_trip_and_never_disclose_query_or_userinfo() {
        let d = destination("https://bücher.example/path?private=1");
        assert_eq!(d.ascii, "xn--bcher-kva.example");
        assert_eq!(d.unicode.as_deref(), Some("bücher.example"));
        for value in [
            "https://user@example.org/path",
            "mailto:test@example.org",
            "—",
        ] {
            assert_eq!(destination(value).ascii, "—");
        }
    }
    #[test]
    fn validated_nested_hosts_keep_order_without_duplicates_or_hidden_links() {
        let mut blocks = super::super::convert(
            r#"<p><a href="https://a.example">A</a></p><table><tr><th><a href="https://b.example">B</a></th></tr></table><a href="https://a.example/again">C</a><a hidden href="https://private.example">D</a>"#,
            super::super::Language::En,
        );
        assert!(super::super::validate(&mut blocks));
        assert_eq!(
            collect(&blocks)
                .iter()
                .map(|d| d.ascii.as_str())
                .collect::<Vec<_>>(),
            ["a.example", "b.example"]
        );
    }
}
