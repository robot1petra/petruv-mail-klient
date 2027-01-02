//! Offline disclosure of host names only. HTTPS addresses are kept separate for explicit review.
use super::Block;
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub(crate) struct Destination {
    pub ascii: String,
    pub reviews: Vec<super::Review>,
    pub unicode: Option<String>,
    pub bold_from: Option<usize>,
}

/// Parse before displaying, and again immediately before dispatch. The
/// canonical HTTPS serialization shown in the confirmation is the only
/// value passed to the OS. Never unwrap redirectors or resolve DNS here.
pub(crate) fn https(value: &str) -> Option<String> {
    if value.len() > 8192
        || value.contains('\\')
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
        || crate::inspection::mark_identifier(value) != value
    {
        return None;
    }
    let (scheme, tail) = value.split_once("://")?;
    let authority = tail.split(['/', '?', '#']).next()?;
    if !scheme.eq_ignore_ascii_case("https")
        || authority.is_empty()
        || authority.contains(['@', '%'])
    {
        return None;
    }
    let url = url::Url::parse(value).ok()?;
    let host = url.host_str()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || host.starts_with('.')
        || host.contains("..")
        || url.as_str().len() > 8192
    {
        return None;
    }
    Some(url.into())
}

pub(crate) fn destination(value: &str) -> Destination {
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
        reviews: Vec::new(),
        ascii,
        unicode,
        bold_from,
    }
}

/// Only compare labels that are themselves explicit web addresses. Use the
/// whole canonical host (including subdomains), never a suffix or a redirect
/// parameter. The returned value is for display only.
pub(crate) fn different_label_host(label: &str, target: &str) -> Option<String> {
    let label = label.trim();
    if label.len() > 8192 || label.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (scheme, _) = label.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")) {
        return None;
    }
    let parsed = url::Url::parse(label).ok()?;
    let host = parsed.host_str()?;
    if !host.is_ascii() || host.trim_end_matches('.') == target.trim_end_matches('.') {
        return None;
    }
    Some(host.to_owned())
}

/// First visible mismatch for the reader header. Never include a path, query
/// or hidden label. Multiple reviewed links may share one compacted host.
pub(crate) fn first_mismatch(blocks: &[Block]) -> Option<(String, String)> {
    blocks.iter().find_map(|block| match block {
        Block::Link(link) => link.reviews.iter().find_map(|review| {
            let claimed = different_label_host(&review.label, &link.target)?;
            let target = url::Url::parse(&review.address).ok()?;
            let actual = target.host_str()?;
            (actual == link.target && actual.len() <= 254 && claimed.len() <= 254)
                .then(|| (claimed, actual.to_owned()))
        }),
        Block::Table { cells, .. } => cells.iter().find_map(|cell| first_mismatch(&cell.content)),
        _ => None,
    })
}

pub(crate) fn collect(blocks: &[Block]) -> Vec<Destination> {
    fn walk(blocks: &[Block], seen: &mut HashMap<String, usize>, out: &mut Vec<Destination>) {
        for block in blocks {
            match block {
                Block::Link(host) => {
                    let d = destination(&host.target);
                    let index = *seen.entry(d.ascii.clone()).or_insert_with(|| {
                        out.push(d);
                        out.len() - 1
                    });
                    out[index].reviews.extend(host.reviews.iter().cloned());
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
    walk(blocks, &mut HashMap::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_uses_verified_visible_hosts_in_nested_and_compacted_links() {
        use crate::html::{Language, convert, newsletter, validate};
        let raw = r#"<table><tr><td><a href="https://target.example/one">Open</a>
            <a href="https://target.example/two?private=1">https://label.example/info</a>
            </td></tr></table>"#;
        let mut blocks = convert(raw, Language::En);
        assert!(first_mismatch(&blocks).is_none());
        assert!(validate(&mut blocks));
        let doc = newsletter(blocks, Language::En);
        assert_eq!(
            first_mismatch(&doc),
            Some(("label.example".into(), "target.example".into()))
        );
    }

    #[test]
    fn header_skips_hidden_or_blocked_links_and_same_host() {
        use crate::html::{Language, convert, validate};
        let raw = r#"<a hidden href="https://hidden.example/">https://other.example</a>
            <a href="http://blocked.example">https://other.example</a>
            <a href="https://docs.example/a">https://DOCS.example/b</a>
            <a href="https://docs.example/c">Manual</a>"#;
        let mut blocks = convert(raw, Language::En);
        assert!(validate(&mut blocks));
        assert!(first_mismatch(&blocks).is_none());
    }

    #[test]
    fn compare_label_with_real_host_without_unwrapping_redirects() {
        for label in [
            "Read more",
            "Visit https://other.example",
            "https://",
            "mailto:a@example.org",
            "HTTPS://BÜCHER.example.:443/a",
            "https://xn--bcher-kva.example/path",
        ] {
            assert_eq!(different_label_host(label, "xn--bcher-kva.example"), None);
        }
        for target in [
            "portal.example.org.other.example",
            "login.portal.example.org",
            "eur01.safelinks.protection.outlook.com",
        ] {
            assert_eq!(
                different_label_host("http://portal.example.org/info?x=3", target).as_deref(),
                Some("portal.example.org")
            );
        }
        assert_eq!(
            different_label_host("https://bücher.example/a", "other.example").as_deref(),
            Some("xn--bcher-kva.example")
        );
    }
    #[test]
    fn reviewed_query_survives_both_https_checks_verbatim() {
        for address in [
            "https://example.org/?a=%OS%",
            "https://example.org/?a=1&b=%20x",
        ] {
            let html = format!(
                r#"<p><a href="{}">Details</a></p>"#,
                address.replace('&', "&amp;")
            );
            let lang = super::super::Language::En;
            let mut blocks = super::super::convert(&html, lang);
            assert!(super::super::validate(&mut blocks));
            let destinations = collect(&super::super::newsletter(blocks, lang));
            assert_eq!(destinations.len(), 1);
            assert_eq!(destinations[0].ascii, "example.org");
            assert_eq!(destinations[0].reviews.len(), 1);
            let reviewed = destinations[0].reviews[0].address.as_str();
            assert_eq!(reviewed, address);
            assert_eq!(https(reviewed).as_deref(), Some(address));
        }
    }
    #[test]
    fn only_explicit_https_survives_and_safe_links_stay_wrapped() {
        for value in [
            "http://example.org",
            "mailto:u@example.org",
            "file:///c:/demo",
            "//example.org",
            "https:///example.org",
            "https://@example.org",
            "https://user:pass@example.org",
            "https://ex\nample.org",
            "https://bad\\path",
            "https://a\u{202e}.example",
            "https://a.example:99999",
            "https://a..example/",
        ] {
            assert!(https(value).is_none());
        }
        let wrapped = "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.org&data=1#test";
        assert_eq!(https(wrapped).as_deref(), Some(wrapped));
        assert_eq!(
            https("HTTPS://bücher.example/a").as_deref(),
            Some("https://xn--bcher-kva.example/a")
        );
    }
    #[test]
    fn separate_labels_survive_newsletter_compaction_and_never_quote_targets() {
        use crate::html::{Language, citation, convert, newsletter, plain, validate};
        let raw = r#"<h1>Title</h1><h2>Section</h2><p>Read <a href="https://docs.example/a"><b>First</b> guide<span hidden>SECRET</span></a>, <a href="https://docs.example/b?private=1">Second</a>.</p><a href="https://u@docs.example/bad">Bad</a>"#;
        let mut blocks = convert(raw, Language::En);
        assert!(validate(&mut blocks));
        let doc = newsletter(blocks, Language::En);
        let destinations = collect(&doc);
        let entries = &destinations[0].reviews;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "First guide");
        assert_eq!(entries[0].address, "https://docs.example/a");
        assert_eq!(entries[1].label, "Second");
        assert_eq!(entries[1].address, "https://docs.example/b?private=1");
        assert_eq!(
            destinations.iter().map(|d| d.reviews.len()).sum::<usize>(),
            2
        );
        assert!(!citation(&doc).contains("private"));
        assert!(!plain(&doc).contains("private"));
        assert!(!format!("{doc:?}").contains("private"));
        assert!(!serde_json::to_string(&doc).unwrap().contains("private"));
    }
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
