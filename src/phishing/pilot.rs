//! Test-only stdin adapter for the pinned synthetic development split.
use super::{
    AnalysisError, AnalysisInput, AnalysisResult, Body, Identity, PhishingDetector, Status, rules,
    session::OneTimeSession,
};
use crate::{demo, html, language::Language};
use serde::Deserialize;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};
use std::{collections::HashSet, io::Read};

struct Technical(Arc<AtomicUsize>);
impl PhishingDetector for Technical {
    fn identity(&self) -> Identity {
        ("rules", "1")
    }
    fn analyze(&self, input: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let signals = rules::evaluate(input, None);
        Ok(AnalysisResult {
            model: self.identity().0,
            version: self.identity().1,
            status: Status::Complete,
            elapsed: Duration::ZERO,
            categories: Vec::new(),
            reasons: signals.reasons,
            risk: signals.risk,
        })
    }
}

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
    let calls = Arc::new(AtomicUsize::new(0));
    let session = OneTimeSession::new(Technical(calls.clone()), Duration::from_secs(5)).unwrap();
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
                let blocks = html::newsletter(blocks, Language::En);
                AnalysisInput::prepare(&mail, Body::Document(&blocks), None)
            }
            _ => panic!("unsupported format"),
        };
        let truncated = input.truncated;
        assert!(session.open(&mail.id, input).unwrap().is_none());
        let start = Instant::now();
        let result = loop {
            if let Some(report) = session.poll(&mail.id).unwrap() {
                break report;
            }
            assert!(start.elapsed() < Duration::from_secs(6));
            std::thread::sleep(Duration::from_millis(1));
        };
        let again = session
            .open(&mail.id, AnalysisInput::default())
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&result, &again));
        let reasons: Vec<_> = result
            .reasons
            .iter()
            .map(|reason| format!("{reason:?}"))
            .collect();
        let item = serde_json::json!({"id":mail.id,"risk":format!("{:?}",result.risk),
            "truncated":truncated,"reasons":reasons});
        println!("PILOT {item}");
    }
    assert_eq!(seen.len(), 210);
    assert_eq!(calls.load(Ordering::SeqCst), seen.len());
    session.disconnect();
}
