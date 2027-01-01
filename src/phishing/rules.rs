//! Independent, offline technical signals. Never interpret absence of evidence as a safety verdict.
use super::{AnalysisInput, Reason, Risk};
use crate::{html::domains, mailbox::origin};
use std::collections::HashSet;
#[derive(Default)]
pub struct Organisation {
    domain: String,
    colleagues: HashSet<String>,
}
impl Organisation {
    pub fn new<'a>(domain: &str, names: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        Some(Self {
            domain: canonical(domain)?,
            colleagues: names.into_iter().filter_map(origin::normalized).collect(),
        })
    }
}
fn canonical(s: &str) -> Option<String> {
    let name = idna::domain_to_ascii_strict(s.trim_end_matches('.'))
        .ok()?
        .to_ascii_lowercase();
    (name.len() <= 253 && name.contains('.') && !name.contains("..")).then_some(name)
}
fn host(address: &str) -> Option<String> {
    let (user, d) = address.split_once('@')?;
    if user.is_empty() || d.contains('@') {
        return None;
    }
    canonical(d)
}
// A deliberately small set of common Cyrillic and Greek lookalikes.
// IDNA equivalence is checked before this heuristic.
fn skeleton(domain: &str) -> String {
    idna::domain_to_unicode(domain)
        .0
        .chars()
        .map(|c| match c {
            'а' | 'α' => 'a',
            'е' | 'ε' => 'e',
            'о' | 'ο' => 'o',
            'р' | 'ρ' => 'p',
            'х' | 'χ' => 'x',
            'с' => 'c',
            'і' | 'ι' => 'i',
            'у' => 'y',
            'ѕ' => 's',
            'к' | 'κ' => 'k',
            _ => c,
        })
        .collect()
}
pub struct Signals {
    pub reasons: Vec<Reason>,
    pub risk: Risk,
}
pub fn evaluate(input: &AnalysisInput, org: Option<&Organisation>) -> Signals {
    let mut reasons = Vec::new();
    if let Some(from) = input.from.as_deref().and_then(host) {
        if input
            .reply_to
            .iter()
            .filter_map(|s| host(s))
            .any(|h| h != from)
        {
            reasons.push(Reason::ReplyMismatch);
        }
        if let Some(org) =
            org.filter(|o| o.domain != from && !from.ends_with(&format!(".{}", o.domain)))
        {
            let caution = origin::caution(
                input.name.as_deref().unwrap_or_default(),
                &format!("sender@{from}"),
                &org.domain,
                &org.colleagues,
            );
            if matches!(caution, Some(origin::Caution::SimilarDomain))
                || skeleton(&from) == skeleton(&org.domain)
            {
                reasons.push(Reason::Lookalike);
            }
            if matches!(
                caution,
                Some(origin::Caution::SameName | origin::Caution::Address)
            ) {
                reasons.push(Reason::Impersonation);
            }
        }
    }
    if input.links.iter().any(|link| {
        link.domain
            .as_deref()
            .is_some_and(|d| domains::different_label_host(&link.label, d).is_some())
    }) {
        reasons.push(Reason::LabelMismatch);
    }
    if input.hidden == Some(true) {
        reasons.push(Reason::HiddenContent);
    }
    if input.disabled_form == Some(true) {
        reasons.push(Reason::DisabledForm);
    }
    if input
        .attachments
        .as_ref()
        .is_some_and(|entries| entries.iter().any(|a| a.suspicious))
    {
        reasons.push(Reason::Attachment);
    }
    if let Some(auth) = &input.authentication {
        for (flag, reason) in [
            (auth.spf, Reason::SpfFailure),
            (auth.dkim, Reason::DkimFailure),
            (auth.dmarc, Reason::DmarcFailure),
        ] {
            if flag == Some(false) {
                reasons.push(reason);
            }
        }
    }
    // Correlated authentication failures contribute only one family of evidence.
    let independent = reasons
        .iter()
        .filter(|r| {
            !matches!(
                r,
                Reason::DkimFailure | Reason::SpfFailure | Reason::DmarcFailure
            )
        })
        .count()
        + usize::from(reasons.iter().any(|r| {
            matches!(
                r,
                Reason::DkimFailure | Reason::SpfFailure | Reason::DmarcFailure
            )
        }));
    let risk = match independent {
        0 if input.incomplete || input.from.as_deref().and_then(host).is_none() => Risk::Unknown,
        0 => Risk::Low,
        1 => Risk::Medium,
        _ => Risk::High,
    };
    Signals { reasons, risk }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        demo, html,
        language::Language,
        phishing::{Authentication, Body, Link},
    };
    #[test]
    fn external_and_missing_do_not_trigger() {
        let org = Organisation::new("studio.example", ["Jana Zelená"]).unwrap();
        let mut input = AnalysisInput::default();
        assert_eq!(evaluate(&input, Some(&org)).risk, Risk::Unknown);
        input.from = Some("abc@partner.test".into());
        input.name = Some("Alice Adams".into());
        input.reply_to.push("help@PARTNER.TEST".into());
        assert!(evaluate(&input, Some(&org)).reasons.is_empty());
        input.name = Some("Jana Zelená".into());
        assert_eq!(
            evaluate(&input, Some(&org)).reasons,
            [Reason::Impersonation]
        );
        for d in ["studia.example", "studiо.example"] {
            input.from = Some(format!("x@{d}"));
            assert!(
                evaluate(&input, Some(&org))
                    .reasons
                    .contains(&Reason::Lookalike)
            );
        }
        input.from = Some("x@studio.example".into());
        assert_eq!(
            evaluate(&input, Some(&org)).reasons,
            [Reason::ReplyMismatch]
        );
    }
    #[test]
    fn authentication_is_not_derived_from_body() {
        let mut i = AnalysisInput {
            from: Some("a@example.test".into()),
            visible: "Authentication-Results: spf=fail".into(),
            ..Default::default()
        };
        assert!(evaluate(&i, None).reasons.is_empty());
        for ok in [true, false] {
            i.authentication = Some(Authentication {
                spf: Some(ok),
                dkim: Some(ok),
                dmarc: Some(ok),
            });
            let result = evaluate(&i, None);
            if ok {
                assert!(result.reasons.is_empty())
            } else {
                assert_eq!(
                    result.reasons,
                    [
                        Reason::SpfFailure,
                        Reason::DkimFailure,
                        Reason::DmarcFailure
                    ]
                );
                assert_eq!(result.risk, Risk::Medium);
            }
        }
    }
    #[test]
    fn suspicious_attachment_is_metadata_only() {
        let mut i = AnalysisInput::default();
        for suspicious in [true, false] {
            i.attachments = Some(vec![crate::phishing::Attachment {
                name: "sample.txt".into(),
                bytes: 12,
                inline: false,
                suspicious,
                declaration: crate::graph::attachments::Declaration::File,
            }]);
            assert_eq!(
                evaluate(&i, None).reasons.contains(&Reason::Attachment),
                suspicious
            );
        }
    }

    #[test]
    fn disabled_forms_hidden_sections_and_link_evidence() {
        for lang in [Language::Cs, Language::En] {
            let mut doc = html::convert("<p>Test</p><form>Test</form><p hidden>sample</p>", lang);
            assert!(html::validate(&mut doc));
            let mut i = AnalysisInput::prepare(
                &demo::accounts()[0].messages[0],
                Body::Document(&doc),
                None,
            );
            assert_eq!(
                evaluate(&i, None).reasons,
                [Reason::HiddenContent, Reason::DisabledForm]
            );
            i.hidden = Some(false);
            i.disabled_form = Some(false);
            i.links.push(Link {
                label: "https://alpha.example".into(),
                domain: Some("alpha.example".into()),
            });
            assert!(evaluate(&i, None).reasons.is_empty());
            i.links[0].domain = Some("beta.example".into());
            assert_eq!(evaluate(&i, None).reasons, [Reason::LabelMismatch]);
        }
    }
}
