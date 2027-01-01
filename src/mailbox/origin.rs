//! Sender warnings for the offline work account. No directory lookup.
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

pub(crate) fn normalized(name: &str) -> Option<String> {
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

// The UI displays one warning. The detector must retain every independent signal.
pub(crate) struct SenderEvidence {
    pub similar_domain: bool,
    pub claims_domain: bool,
    pub same_name: bool,
}
pub(crate) fn sender_evidence(
    name: &str,
    host: &str,
    organization: &str,
    colleagues: &HashSet<String>,
) -> SenderEvidence {
    let claims_domain = host != organization
        && name
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-'))
            .any(|token| {
                token
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case(organization)
            });
    SenderEvidence {
        claims_domain,
        similar_domain: one_edit(host, organization),
        same_name: normalized(name).is_some_and(|n| colleagues.contains(&n)),
    }
}

fn caution(
    name: &str,
    address: &str,
    organization: &str,
    colleagues: &HashSet<String>,
) -> Option<Caution> {
    let host = domain(address)?.to_ascii_lowercase();
    let evidence = sender_evidence(name, &host, organization, colleagues);
    if evidence.claims_domain {
        Some(Caution::Address)
    } else if evidence.similar_domain {
        Some(Caution::SimilarDomain)
    } else if evidence.same_name {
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
