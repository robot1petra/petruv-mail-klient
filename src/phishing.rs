//! Shared local detector contract. No model or runtime in the baseline build.
#![forbid(unsafe_code)]
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    time::{Duration, Instant},
};
pub const BUILD: &str = match (
    cfg!(feature = "phishing-minilm"),
    cfg!(feature = "phishing-qwen"),
) {
    (false, false) => "Petr Mail",
    (true, false) => "Petr Mail AI-A (MiniLM)",
    (false, true) => "Petr Mail AI-B (Qwen3)",
    (true, true) => "Petr Mail (combined contract tests only)",
};

#[cfg(all(windows, test, feature = "phishing-cache"))]
mod cache_tests;
#[cfg(any(test, windows))]
mod input;
#[cfg(all(windows, feature = "phishing-cache"))]
pub mod persistent;
#[cfg(test)]
mod pilot;
#[cfg(feature = "phishing-qwen")]
pub mod qwen;
#[cfg(all(windows, feature = "phishing-cache"))]
pub(crate) mod reader;
#[cfg(any(test, windows))]
pub mod rules;
#[cfg(test)]
mod scenarios;
pub mod session;
#[cfg(any(test, windows))]
pub use input::Body;

#[derive(Default)]
pub struct AnalysisInput {
    pub subject: Option<String>,
    pub name: Option<String>,
    pub from: Option<String>,
    pub reply_to: Vec<String>,
    pub visible: String,
    pub history: String,
    pub links: Vec<Link>,
    pub attachments: Option<Vec<Attachment>>,
    pub authentication: Option<Authentication>,
    pub hidden: Option<bool>,
    /// All hidden findings are informational newsletter previews.
    pub preview_only: bool,
    pub disabled_form: Option<bool>,
    pub incomplete: bool,
    pub truncated: bool,
}
pub struct Link {
    pub label: String,
    pub domain: Option<String>,
}
pub struct Attachment {
    pub name: String,
    pub bytes: u64,
    pub inline: bool,
    pub suspicious: bool,
    pub declaration: crate::graph::attachments::Declaration,
}
pub struct Authentication {
    pub spf: Option<bool>,
    pub dkim: Option<bool>,
    pub dmarc: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "phishing-cache",
    derive(serde::Serialize, serde::Deserialize)
)]
pub enum Risk {
    Unknown,
    Low,
    Medium,
    High,
    Critical,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "phishing-cache",
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(feature = "phishing-cache", serde(rename_all = "snake_case"))]
pub enum Category {
    Pressure,
    Fear,
    Authority,
    Secrecy,
    Login,
    Mfa,
    Payment,
    AccountChange,
    Invoice,
    Voucher,
    Delivery,
    Document,
    Prize,
    Support,
    Qr,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "phishing-cache",
    derive(serde::Serialize, serde::Deserialize)
)]
pub enum Reason {
    ReplyMismatch,
    LabelMismatch,
    Lookalike,
    HiddenContent,
    Attachment,
    SpfFailure,
    DkimFailure,
    DmarcFailure,
    Impersonation,
    DisabledForm,
    Semantic,
    RequestedAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "phishing-cache",
    derive(serde::Serialize, serde::Deserialize)
)]
pub enum AnalysisError {
    Busy,
    Unavailable,
    Failed,
    Timeout,
    Crashed,
    Invalid,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "phishing-cache",
    derive(serde::Serialize, serde::Deserialize)
)]
pub enum Status {
    Complete,
    Unknown(AnalysisError),
}
pub struct AnalysisResult {
    pub model: &'static str,
    pub version: &'static str,
    pub status: Status,
    pub elapsed: Duration,
    pub categories: Vec<Category>,
    pub reasons: Vec<Reason>,
    pub risk: Risk,
}
pub trait PhishingDetector: Send + 'static {
    fn identity(&self) -> (&'static str, &'static str);
    fn analyze(&self, message: &AnalysisInput) -> Result<AnalysisResult, AnalysisError>;
}

// Only a local IPC adapter belongs here in production. A bounded mailbox
// prevents slow analysis from retaining an unbounded queue of messages.
type Identity = (&'static str, &'static str);
type Response = (Instant, AnalysisResult);
struct Job {
    input: AnalysisInput,
    response: SyncSender<Response>,
    active: Option<std::sync::Weak<()>>,
    deadline: Option<Instant>,
}
pub struct Worker {
    sender: SyncSender<Job>,
    model: Identity,
}
pub struct Pending {
    response: Receiver<Response>,
    model: Identity,
    start: Instant,
}
fn unknown((model, version): Identity, error: AnalysisError, elapsed: Duration) -> AnalysisResult {
    AnalysisResult {
        model,
        version,
        status: Status::Unknown(error),
        elapsed,
        categories: vec![],
        reasons: vec![],
        risk: Risk::Unknown,
    }
}
impl Worker {
    pub fn start(detector: impl PhishingDetector) -> Result<Self, AnalysisError> {
        let model = detector.identity();
        let (sender, requests) = mpsc::sync_channel::<Job>(1);
        std::thread::Builder::new()
            .name("local-detection".into())
            .spawn(move || {
                while let Ok(job) = requests.recv() {
                    if job
                        .active
                        .is_some_and(|session| session.upgrade().is_none())
                    {
                        continue;
                    }
                    if job.deadline.is_some_and(|end| Instant::now() >= end) {
                        let _ = job.response.send((
                            Instant::now(),
                            unknown(model, AnalysisError::Timeout, Duration::ZERO),
                        ));
                        continue;
                    }
                    let start = Instant::now();
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        detector.analyze(&job.input)
                    }));
                    let elapsed = start.elapsed();
                    let crashed = result.is_err();
                    let report = match result {
                        Ok(Ok(mut r))
                            if (r.model, r.version) == model
                                && r.status == Status::Complete
                                && r.risk != Risk::Unknown =>
                        {
                            r.elapsed = elapsed;
                            r
                        }
                        Ok(Ok(r)) => unknown(
                            model,
                            match r.status {
                                Status::Unknown(e) => e,
                                _ => AnalysisError::Invalid,
                            },
                            elapsed,
                        ),
                        Ok(Err(e)) => unknown(model, e, elapsed),
                        Err(_) => unknown(model, AnalysisError::Crashed, elapsed),
                    };
                    let _ = job.response.send((Instant::now(), report));
                    if crashed {
                        break;
                    }
                }
            })
            .map_err(|_| AnalysisError::Unavailable)?;
        Ok(Self { sender, model })
    }
    pub fn submit(&self, message: AnalysisInput) -> Result<Pending, AnalysisError> {
        self.enqueue(message, None, None)
    }
    fn enqueue(
        &self,
        input: AnalysisInput,
        active: Option<std::sync::Weak<()>>,
        limit: Option<Duration>,
    ) -> Result<Pending, AnalysisError> {
        let start = Instant::now();
        let (tx, response) = mpsc::sync_channel(1);
        let job = Job {
            input,
            response: tx,
            active,
            deadline: limit.and_then(|d| start.checked_add(d)),
        };
        self.sender.try_send(job).map_err(|e| match e {
            TrySendError::Full(_) => AnalysisError::Busy,
            TrySendError::Disconnected(_) => AnalysisError::Unavailable,
        })?;
        Ok(Pending {
            response,
            model: self.model,
            start,
        })
    }
}
impl Pending {
    /// One-shot poll. Discarding the handle never joins the worker.
    pub fn poll(self, limit: Duration) -> Result<AnalysisResult, Self> {
        self.try_finish(limit).ok_or(self)
    }
    fn try_finish(&self, limit: Duration) -> Option<AnalysisResult> {
        let elapsed = self.start.elapsed();
        match self.response.try_recv() {
            Ok((finished, report)) if finished.duration_since(self.start) < limit => Some(report),
            Err(TryRecvError::Empty) if elapsed < limit => None,
            Ok(_) | Err(TryRecvError::Empty) => {
                Some(unknown(self.model, AnalysisError::Timeout, elapsed))
            }
            Err(TryRecvError::Disconnected) => {
                Some(unknown(self.model, AnalysisError::Crashed, elapsed))
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Sim(Receiver<()>, bool);
    impl PhishingDetector for Sim {
        fn identity(&self) -> Identity {
            ("sim", "1")
        }
        fn analyze(&self, _: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
            self.0.recv().unwrap();
            if self.1 {
                panic!("synthetic worker crash")
            }
            Err(AnalysisError::Failed)
        }
    }
    #[test]
    fn reading_continues_during_delay_failure_and_crash() {
        for crash in [false, true] {
            let (tx, rx) = mpsc::channel();
            let worker = Worker::start(Sim(rx, crash)).unwrap();
            let p = worker.submit(AnalysisInput::default()).unwrap();
            let p = match p.poll(Duration::from_secs(10)) {
                Err(p) => p,
                _ => panic!("detector finished before release"),
            };
            let doc = crate::html::convert("<p>Čtení pokračuje</p>", crate::language::Language::Cs);
            assert!(crate::html::plain(&doc).contains("Čtení pokračuje"));
            tx.send(()).unwrap();
            let (_, r) = p.response.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(r.risk, Risk::Unknown);
            assert_eq!(
                r.status,
                Status::Unknown(if crash {
                    AnalysisError::Crashed
                } else {
                    AnalysisError::Failed
                })
            );
        }
    }
    #[test]
    fn delayed_ui_poll_uses_finish_time_not_poll_time() {
        let start = Instant::now() - Duration::from_secs(10);
        let model = ("sim", "1");
        for (seconds, expected) in [(1, AnalysisError::Failed), (6, AnalysisError::Timeout)] {
            let (tx, response) = mpsc::sync_channel(1);
            let report = unknown(model, AnalysisError::Failed, Duration::from_secs(seconds));
            tx.send((start + Duration::from_secs(seconds), report))
                .unwrap();
            let pending = Pending {
                response,
                model,
                start,
            };
            let Ok(result) = pending.poll(Duration::from_secs(5)) else {
                panic!("ready result was missed");
            };
            assert_eq!(result.status, Status::Unknown(expected));
        }
    }

    #[test]
    fn timeout_is_never_a_safe_verdict() {
        let (tx, rx) = mpsc::channel();
        let worker = Worker::start(Sim(rx, false)).unwrap();
        let p = worker.submit(AnalysisInput::default()).unwrap();
        assert!(matches!(
            p.poll(Duration::ZERO),
            Ok(AnalysisResult {
                risk: Risk::Unknown,
                status: Status::Unknown(AnalysisError::Timeout),
                ..
            })
        ));
        tx.send(()).unwrap();
    }
}
