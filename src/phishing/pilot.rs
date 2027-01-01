//! Test-only stdin adapter for the pinned synthetic development split.
use super::{AnalysisInput, Body, rules};
use crate::{demo, html, language::Language};
use serde::Deserialize;
use std::{collections::HashSet, io::Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    id: String,
    subject: String,
    name: String,
    from: String,
    reply_to: String,
    format: String,
    body: String,
}

#[test]
#[ignore = "requires the pinned synthetic inputs from experiments/technical_pilot.py"]
fn score_dev() {
    let mut raw = String::new();
    std::io::stdin()
        .take(65537)
        .read_to_string(&mut raw)
        .unwrap();
    assert!(raw.len() <= 65536);
    let mut seen = HashSet::new();
    let mut mail = demo::accounts()[0].messages[0].clone();
    for line in raw.lines() {
        let row: Fixture = serde_json::from_str(line).expect("fixture schema");
        assert!(row.id.len() == 24 && row.id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(row.from.ends_with("@office.test") && row.reply_to.is_empty());
        assert!(seen.insert(row.id.clone()));
        mail.id = row.id;
        mail.name = row.name;
        mail.subject = row.subject;
        mail.from = row.from;
        mail.sender = mail.from.clone();
        mail.reply_to.clear();
        let input = match row.format.as_str() {
            "text" => AnalysisInput::prepare(&mail, Body::Plain(&row.body), None),
            "html" => {
                let mut blocks = html::convert(&row.body, Language::En);
                assert!(html::validate(&mut blocks));
                AnalysisInput::prepare(&mail, Body::Document(&blocks), None)
            }
            _ => panic!("unsupported format"),
        };
        let result = rules::evaluate(&input, None);
        let reasons: Vec<_> = result
            .reasons
            .iter()
            .map(|reason| format!("{reason:?}"))
            .collect();
        let item = serde_json::json!({"id":mail.id,"risk":format!("{:?}",result.risk),
            "truncated":input.truncated,"reasons":reasons});
        println!("PILOT {item}");
    }
    assert_eq!(seen.len(), 210);
}
