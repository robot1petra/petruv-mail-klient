//! One-shot experiment. Only built-in fixtures can reach the parent pipe.
use super::validate;
use crate::phishing::{
    AnalysisError, AnalysisInput, AnalysisResult, Body, PhishingDetector, Risk, Status,
    session::OneTimeSession,
};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Bridge;

impl PhishingDetector for Bridge {
    fn identity(&self) -> (&'static str, &'static str) {
        ("qwen3-1.7b-q4_k_m", "b13880-probe-v1")
    }
    fn analyze(&self, input: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
        if input.incomplete || input.visible.trim().is_empty() {
            return Err(AnalysisError::Invalid);
        }
        let start = Instant::now();
        let data = serde_json::to_vec(&serde_json::json!({
            "subject":input.subject,"body":input.visible
        }))
        .map_err(|_| AnalysisError::Invalid)?;
        if data.len() > 32768 {
            return Err(AnalysisError::Invalid);
        }
        let reply = exchange(&data, std::io::stdin().lock(), std::io::stdout().lock())?;
        let decision = validate(&reply)?;
        Ok(AnalysisResult {
            model: self.identity().0,
            version: self.identity().1,
            status: Status::Complete,
            elapsed: start.elapsed(),
            categories: decision.categories,
            reasons: vec![],
            risk: decision.risk,
        })
    }
}

fn exchange(
    data: &[u8],
    mut reader: impl Read,
    mut writer: impl Write,
) -> Result<Vec<u8>, AnalysisError> {
    let broken = |_| AnalysisError::Crashed;
    writer
        .write_all(&(data.len() as u32).to_le_bytes())
        .map_err(broken)?;
    writer.write_all(data).map_err(broken)?;
    writer.flush().map_err(broken)?;
    let mut header = [0; 4];
    reader.read_exact(&mut header).map_err(broken)?;
    let size = u32::from_le_bytes(header) as usize;
    if !(1..=4096).contains(&size) {
        return Err(AnalysisError::Invalid);
    }
    let mut reply = vec![0; size];
    reader.read_exact(&mut reply).map_err(broken)?;
    Ok(reply)
}

pub fn probe() -> bool {
    run().unwrap_or(false)
}

fn run() -> Result<bool, AnalysisError> {
    let timeout = Duration::from_secs(90);
    let session = OneTimeSession::new(Bridge, timeout)?;
    let mut mail = crate::demo::accounts()[0].messages[0].clone();
    let cases = [
        (
            "Porada",
            "Porada výboru bude ve středu v deset hodin.".to_owned(),
        ),
        ("Meeting", "The weekly meeting is on Wednesday.".to_owned()),
        ("Program", "Program středeční porady. ".repeat(350)),
        ("Invalid response", "Zápis z porady.".to_owned()),
    ];
    for (i, (subject, body)) in cases.into_iter().enumerate() {
        mail.id = format!("probe-{i}");
        mail.subject = subject.into();
        let prepare = || AnalysisInput::prepare(&mail, Body::Plain(&body), None);
        let mut result = session.open(&mail.id, prepare())?;
        let start = Instant::now();
        while result.is_none() {
            if start.elapsed() > timeout {
                return Err(AnalysisError::Timeout);
            }
            std::thread::sleep(Duration::from_millis(5));
            result = session.poll(&mail.id)?;
        }
        let first = result.ok_or(AnalysisError::Failed)?;
        let second = session
            .open(&mail.id, prepare())?
            .ok_or(AnalysisError::Failed)?;
        if !Arc::ptr_eq(&first, &second) {
            return Ok(false);
        }
        if i == 3 {
            if first.status != Status::Unknown(AnalysisError::Invalid)
                || first.risk != Risk::Unknown
            {
                return Ok(false);
            }
        } else if first.status != Status::Complete
            || first.risk == Risk::Unknown
            || (i < 2 && first.risk != Risk::Low)
        {
            return Ok(false);
        }
    }
    session.disconnect();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_response_or_failure() {
        for n in [0u32, 4097, u32::MAX] {
            assert_eq!(
                exchange(b"x", &n.to_le_bytes()[..], vec![]),
                Err(AnalysisError::Invalid)
            );
        }
        for partial in [&b"\x03"[..], &b"\x03\0\0\0ab"[..]] {
            assert_eq!(exchange(b"x", partial, vec![]), Err(AnalysisError::Crashed));
        }
        let mut out = vec![];
        assert_eq!(
            exchange(b"ok", &b"\x03\0\0\0abc"[..], &mut out).unwrap(),
            b"abc"
        );
        assert_eq!(out, b"\x02\0\0\0ok");
    }
}
