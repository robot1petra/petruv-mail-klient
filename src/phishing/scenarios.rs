//! Differential tests through the native HTML reader and the rules engine.
//! Every host belongs to a reserved test namespace. No network or mailbox.
use super::{
    AnalysisInput, Body,
    Reason::*,
    Risk::*,
    rules::{Organisation, evaluate},
};
use crate::{demo, html, language::Language};

fn fixture(lang: Language, content: &str, reply: &str) -> AnalysisInput {
    let mut mail = demo::accounts()[0].messages[0].clone();
    mail.name = "Studio".into();
    mail.from = "news@office.test".into();
    mail.reply_to = if reply.is_empty() {
        vec![]
    } else {
        vec![reply.into()]
    };
    let mut blocks = html::convert(content, lang);
    assert!(html::validate(&mut blocks));
    AnalysisInput::prepare(&mail, Body::Document(&blocks), None)
}

const PREVIEW: &str = "<div style='display:none'>Krátký náhled obsahu vydání</div><p>Program</p>";
const HIDDEN: &str = "<p>Program</p><p style='background-color:#fff;color:#fff'>CONTROL</p>";
const VISIBLE: &str = "<p>Program</p><p style='background-color:#fff;color:#000'>CONTROL</p>";
const MISMATCH: &str = "<a href='https://beta.test/day?fixture=1'>https://alpha.test/day</a>";
const MATCH: &str = "<a href='https://alpha.test/day?fixture=1'>https://ALPHA.test/day</a>";

#[test]
fn incomplete_or_truncated_absence_of_evidence_is_unknown() {
    let mut input = fixture(Language::En, "<p>Example</p>", "");
    assert_eq!(evaluate(&input, None).risk, Low);
    input.truncated = true;
    assert_eq!(evaluate(&input, None).risk, Unknown);
    input.truncated = false;
    input.incomplete = true;
    assert_eq!(evaluate(&input, None).risk, Unknown);
    input.reply_to.push("contact@partner.test".into());
    input.disabled_form = Some(true);
    assert_eq!(evaluate(&input, None).risk, High);
}

#[test]
fn authentication_failures_count_once_and_require_independent_evidence() {
    let flags = [None, Some(true), Some(false)];
    for reply in ["", "other@partner.test"] {
        let mut input = fixture(
            Language::En,
            "<p>Authentication-Results: spf=fail dkim=fail dmarc=fail</p>",
            reply,
        );
        for spf in flags {
            for dkim in flags {
                for dmarc in flags {
                    input.authentication = Some(super::Authentication { spf, dkim, dmarc });
                    let actual = evaluate(&input, None);
                    let mut expected = Vec::new();
                    if !reply.is_empty() {
                        expected.push(ReplyMismatch);
                    }
                    for (flag, reason) in [
                        (spf, SpfFailure),
                        (dkim, DkimFailure),
                        (dmarc, DmarcFailure),
                    ] {
                        if flag == Some(false) {
                            expected.push(reason);
                        }
                    }
                    assert_eq!(actual.reasons, expected);
                    let failure = [spf, dkim, dmarc].contains(&Some(false));
                    let level = match (failure, reply.is_empty()) {
                        (false, true) => Low,
                        (true, false) => High,
                        _ => Medium,
                    };
                    assert_eq!(actual.risk, level);
                }
            }
        }
    }
}

#[test]
fn preview_is_still_inspectable_without_escalating_a_newsletter() {
    for lang in [Language::Cs, Language::En] {
        let input = fixture(lang, PREVIEW, "contact@partner.test");
        assert_eq!(input.hidden, Some(true));
        assert!(!input.visible.contains("náhled"));
        let signals = evaluate(&input, None);
        assert_eq!(signals.reasons, [ReplyMismatch]);
        assert_eq!(signals.risk, Medium);
        for extra in [
            HIDDEN,
            "<div hidden>CONTROL</div>",
            "<a hidden href='https://beta.test'>CONTROL</a>",
        ] {
            let mixed = fixture(lang, &format!("{PREVIEW}{extra}"), "contact@partner.test");
            assert_eq!(evaluate(&mixed, None).risk, High);
            assert!(!mixed.visible.contains("CONTROL"));
        }
    }
}

#[test]
fn white_on_white_and_explicit_link_hosts_are_independent() {
    for lang in [Language::Cs, Language::En] {
        for (body, hidden) in [(VISIBLE, false), (HIDDEN, true)] {
            for (link, mismatch) in [(MATCH, false), (MISMATCH, true)] {
                for (reply, different) in
                    [("news@OFFICE.test.", false), ("desk@partner.test", true)]
                {
                    let input = fixture(lang, &format!("{body}{link}"), reply);
                    assert_eq!(input.visible.contains("CONTROL"), !hidden);
                    assert_eq!(input.hidden, Some(hidden));
                    assert_eq!(input.links.len(), 1);
                    assert_eq!(
                        input.links[0].domain.as_deref(),
                        Some(if mismatch { "beta.test" } else { "alpha.test" })
                    );
                    let signals = evaluate(&input, None);
                    assert_eq!(signals.reasons.contains(&ReplyMismatch), different);
                    assert_eq!(signals.reasons.contains(&LabelMismatch), mismatch);
                    assert_eq!(signals.reasons.contains(&HiddenContent), hidden);
                    let count =
                        usize::from(hidden) + usize::from(mismatch) + usize::from(different);
                    assert_eq!(signals.reasons.len(), count);
                    assert_eq!(
                        signals.risk,
                        match count {
                            0 => Low,
                            1 => Medium,
                            _ => High,
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn similar_sender_and_colleague_name_do_not_mask_each_other() {
    let org = Organisation::new("studio.example", ["Jana Zelená"]).unwrap();
    let mut input = fixture(Language::Cs, "<p>Program</p>", "");
    for name in ["Jana Zelená", "Výbor studio.example"] {
        input.name = Some(name.into());
        for domain in ["studia.example", "studiо.example"] {
            input.from = Some(format!("x@{domain}"));
            let signals = evaluate(&input, Some(&org));
            assert_eq!(signals.reasons, [Lookalike, Impersonation]);
            assert_eq!(signals.risk, High);
        }
        for domain in ["studio.example", "team.studio.example"] {
            input.from = Some(format!("x@{domain}"));
            assert!(evaluate(&input, Some(&org)).reasons.is_empty());
        }
    }
}
