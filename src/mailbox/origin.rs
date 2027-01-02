//! Local reply-domain comparisons and offline work-account fixtures. No directory lookup.
use super::{Item, Language, Rc};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Origin {
    Unknown,
    NotExternal,
    External(Option<Caution>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Caution {
    Address,
    SimilarDomain,
    SameName,
}

fn domain(address: &str) -> Option<&str> {
    let (local, host) = address.split_once('@')?;
    (!local.is_empty()
        && !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }))
    .then_some(host)
}

fn normalized(name: &str) -> Option<String> {
    let mut parts = name.split_whitespace();
    parts.next()?;
    parts.next()?;
    Some(name.split_whitespace().collect::<String>().to_lowercase())
}

fn one_edit(a: &str, b: &str) -> bool {
    let (a, b) = if a.len() <= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    if b.len() - a.len() > 1 || a == b {
        return false;
    }
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    a[i + usize::from(a.len() == b.len())..] == b[i + 1..]
}

// Compare registrable domains, never mailbox names, URL fragments or arbitrary
// pairs of subdomains. Display only canonical ASCII to avoid repeating a spoof.
fn registered(address: &str) -> Option<String> {
    let (local, raw) = address.split_once('@')?;
    if local.is_empty()
        || raw.len() > 1024
        || address.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let raw = raw.strip_suffix('.').unwrap_or(raw);
    let host = idna::domain_to_ascii_strict(raw).ok()?;
    if host.ends_with('.') || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    psl::domain_str(&host).map(str::to_owned)
}

// Deliberately limited to common visual substitutions. No network lookup,
// reputation claim or blanket warning for non-Latin names.
fn shape(label: &str) -> Option<String> {
    let (decoded, result) = idna::domain_to_unicode(label);
    result.ok()?;
    decoded
        .chars()
        .map(|c| {
            Some(match c {
                'а' | 'α' => 'a',
                'с' => 'c',
                'е' | 'ε' => 'e',
                'і' | '1' | 'l' => 'i',
                'о' | 'ο' | '0' => 'o',
                'р' | 'ρ' => 'p',
                'ѕ' => 's',
                'х' | 'χ' => 'x',
                'у' => 'y',
                c if c.is_ascii() => c,
                _ => return None,
            })
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Similarity {
    Confusable,
    OneEdit,
}

fn similar(a: &str, b: &str) -> Option<Similarity> {
    let (left, suffix) = a.split_once('.')?;
    let (right, other) = b.split_once('.')?;
    if suffix != other || left == right {
        return None;
    }
    if let (Some(x), Some(y)) = (shape(left), shape(right))
        && x.len() >= 4
        && x == y
    {
        return Some(Similarity::Confusable);
    }
    // Never measure edit distance on the encoded bytes of international names.
    (left.len().min(right.len()) >= 6
        && !left.starts_with("xn--")
        && !right.starts_with("xn--")
        && one_edit(left, right))
    .then_some(Similarity::OneEdit)
}

pub(crate) fn reply_warning(from: &str, replies: &[String], l: Language) -> Option<String> {
    let sender = registered(from)?;
    replies.iter().find_map(|address| {
        let reply = registered(address)?;
        let reason = match similar(&sender, &reply)? {
            Similarity::Confusable => l.pick(
                "Domény odesílatele a odpovědi obsahují zaměnitelné znaky",
                "Sender and reply domains contain look-alike characters",
            ),
            Similarity::OneEdit => l.pick(
                "Domény odesílatele a odpovědi se liší o jeden znak",
                "Sender and reply domains differ by one character",
            ),
        };
        Some(format!("{reason} · {sender} → {reply}"))
    })
}

fn caution(
    name: &str,
    address: &str,
    organization: &str,
    colleagues: &HashSet<String>,
) -> Option<Caution> {
    let host = domain(address)?.to_ascii_lowercase();
    if host != organization
        && name
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-'))
            .any(|token| {
                token
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case(organization)
            })
    {
        Some(Caution::Address)
    } else if one_edit(&host, organization) {
        Some(Caution::SimilarDomain)
    } else if normalized(name).is_some_and(|n| colleagues.contains(&n)) {
        Some(Caution::SameName)
    } else {
        None
    }
}

pub(super) fn classify_demo(items: &mut [Rc<Item>], address: &str) {
    let Some(org) = domain(address) else { return };
    let mut colleagues = HashSet::new();
    for item in items.iter_mut() {
        // Explicit fixture labels. A different domain alone is not evidence.
        let value = match domain(&item.mail.from) {
            Some("studio.example") => Origin::NotExternal,
            Some("externi.example" | "host.example" | "tisk.example" | "klenba.example") => {
                Origin::External(None)
            }
            _ => Origin::Unknown,
        };
        if value == Origin::NotExternal
            && let Some(n) = normalized(&item.mail.name)
        {
            colleagues.insert(n);
        }
        Rc::make_mut(item).origin = value;
    }
    for item in items {
        if matches!(item.origin, Origin::External(_)) {
            let mail = &item.mail;
            let reason = caution(&mail.name, &mail.from, org, &colleagues);
            Rc::make_mut(item).origin = Origin::External(reason);
        }
    }
}

impl Origin {
    pub(crate) fn label(self, l: Language) -> Option<&'static str> {
        matches!(self, Self::External(_)).then_some(l.pick("Externí", "External"))
    }
    pub(crate) fn warning(self, address: &str, l: Language) -> Option<String> {
        let Self::External(reason) = self else {
            return None;
        };
        let lead = match reason {
            Some(Caution::Address) => l.pick("Jméno uvádí doménu vaší organizace, adresa je ale jiná.", "The name includes your organization’s domain, but the address differs."),
            Some(Caution::SimilarDomain) => l.pick("Doména se o jeden znak liší od domény vaší organizace.", "The domain differs from your organization’s by one character."),
            Some(Caution::SameName) => l.pick("Jméno se shoduje se jménem kolegy, zpráva ale přišla zvenčí.", "The name matches a colleague, but the message came from outside your organization."),
            None => l.pick("Odesílatel je mimo organizaci.", "The sender is outside your organization."),
        };
        let check = match domain(address) {
            Some(host) => format!(
                "{} {host}.",
                l.pick("Zkontrolujte doménu", "Check the domain")
            ),
            None => l
                .pick("Zkontrolujte adresu.", "Check the address.")
                .to_owned(),
        };
        Some(format!("{lead} {check}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warnings_are_scoped_to_the_demo_work_account() {
        let session = crate::mailbox::Session::local();
        let items = &session.active().items;
        assert_eq!(items[0].origin, Origin::NotExternal);
        assert_eq!(items[1].origin, Origin::External(None));
        assert_eq!(items[2].origin, Origin::External(Some(Caution::SameName)));
        assert_eq!(items[3].origin, Origin::Unknown);
        assert!(
            session.accounts[1]
                .items
                .iter()
                .all(|i| i.origin == Origin::Unknown)
        );
        for l in [Language::Cs, Language::En] {
            for o in [Origin::Unknown, Origin::NotExternal] {
                assert!(o.label(l).is_none() && o.warning("a@b.example", l).is_none());
            }
        }
    }
    #[test]
    fn compare_reply_domains_without_treating_external_mail_as_phishing() {
        for other in [
            "other@sender.example",
            "other@lists.sender.example",
            "other@sender.co.uk",
            "x@unknown.example",
            "x@sender.example.invalid",
            "x@sender.example..",
            "x@@senderr.example",
            "x@senderr.example/path",
            "x@senderr.example:8080",
            "x@[::1]",
            "missing",
            "",
        ] {
            assert_eq!(
                reply_warning("a@Sender.example.", &[other.into()], Language::En),
                None,
                "{other}"
            );
        }
        assert_eq!(
            reply_warning("", &["a@sender.example".into()], Language::En),
            None
        );
        assert_eq!(similar("ab.com", "ac.com"), None);
        assert_eq!(
            similar("example.org", "examp1e.org"),
            Some(Similarity::Confusable)
        );
        assert_eq!(
            similar("example.org", "exammple.org"),
            Some(Similarity::OneEdit)
        );
        assert_eq!(
            similar("example.org", "exqmple.org"),
            Some(Similarity::OneEdit)
        );
        assert_eq!(
            similar("example.org", "exmple.org"),
            Some(Similarity::OneEdit)
        );
    }

    #[test]
    fn canonicalizes_international_domains_and_finds_a_later_similar_reply() {
        let spoof = "mail@еxаmple.co.uk"; // Cyrillic e and a
        let ascii = registered(spoof).unwrap();
        assert!(ascii.starts_with("xn--"));
        for l in [Language::Cs, Language::En] {
            for target in [spoof.to_owned(), format!("other@{ascii}")] {
                let reason =
                    reply_warning("private@mail.EXAMPLE.co.uk", &["bad".into(), target], l)
                        .unwrap();
                assert!(reason.contains(l.pick("zaměnitelné znaky", "look-alike characters")));
                assert!(reason.ends_with(&format!("example.co.uk → {ascii}")));
                assert!(!reason.contains('@'));
            }
            assert!(reply_warning(spoof, &[format!("a@{ascii}")], l).is_none());
        }
    }

    #[test]
    fn cautions_use_whole_domains_and_multiword_names() {
        let names = HashSet::from([normalized("Jana Malá").unwrap()]);
        let check = |n, d| caution(n, d, "studio.example", &names);
        assert_eq!(
            check("JANA   malá", "x@partner.example"),
            Some(Caution::SameName)
        );
        assert_eq!(
            check("jana@studio.example", "x@partner.example"),
            Some(Caution::Address)
        );
        for host in ["x@studlo.example", "x@studi.example", "x@studioo.example"] {
            assert_eq!(check("Partner", host), Some(Caution::SimilarDomain));
        }
        assert_eq!(check("notstudio.example", "x@partner.example"), None);
        assert_eq!(check("Jana", "wrong@@example"), None);
        assert_eq!(normalized("Jana"), None);
        assert!(!one_edit("abc", "abc") && one_edit("abc", "abcd"));
    }
}
