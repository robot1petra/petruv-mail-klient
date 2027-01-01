//! One transient account and one detector per session. Never persist the input.
//! Use the Graph immutable message ID, independent of folder or row index.
use super::{
    AnalysisError, AnalysisInput, AnalysisResult, Pending, PhishingDetector, Worker, unknown,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

enum Entry {
    Running(Pending),
    Done(Arc<AnalysisResult>),
}
struct Store {
    active: Arc<()>,
    worker: Worker,
    entries: HashMap<String, Entry>,
}
pub struct OneTimeSession {
    store: Mutex<Option<Store>>,
    timeout: Duration,
}
type Answer = Result<Option<Arc<AnalysisResult>>, AnalysisError>;

impl OneTimeSession {
    pub fn new(detector: impl PhishingDetector, timeout: Duration) -> Result<Self, AnalysisError> {
        Ok(Self {
            store: Mutex::new(Some(Store {
                active: Arc::new(()),
                worker: Worker::start(detector)?,
                entries: HashMap::new(),
            })),
            timeout,
        })
    }

    /// The caller prepares input outside the lock. Only the winning submission
    /// crosses the worker boundary. None means in progress, never a safe verdict.
    pub fn open(&self, immutable_id: &str, input: AnalysisInput) -> Answer {
        self.access(immutable_id, Some(input))
    }

    pub fn poll(&self, immutable_id: &str) -> Answer {
        self.access(immutable_id, None)
    }

    fn access(&self, id: &str, input: Option<AnalysisInput>) -> Answer {
        if id.trim().is_empty() || id.len() > 4096 {
            return Err(AnalysisError::Invalid);
        }
        let mut guard = self.store.lock().map_err(|_| AnalysisError::Failed)?;
        let store = guard.as_mut().ok_or(AnalysisError::Unavailable)?;
        if let Some(entry) = store.entries.get_mut(id) {
            let result = match entry {
                Entry::Done(report) => return Ok(Some(Arc::clone(report))),
                Entry::Running(pending) => pending.try_finish(self.timeout),
            };
            let Some(result) = result else {
                return Ok(None);
            };
            let report = Arc::new(result);
            *entry = Entry::Done(Arc::clone(&report));
            return Ok(Some(report));
        }
        let input = input.ok_or(AnalysisError::Invalid)?;
        // Never evict a verdict and accidentally run the same message twice.
        if store.entries.len() >= 50_000 {
            return Err(AnalysisError::Busy);
        }
        let report = match store.worker.enqueue(
            input,
            Some(Arc::downgrade(&store.active)),
            Some(self.timeout),
        ) {
            Ok(pending) => {
                store.entries.insert(id.into(), Entry::Running(pending));
                return Ok(None);
            }
            Err(e) => Arc::new(unknown(store.worker.model, e, Duration::ZERO)),
        };
        store
            .entries
            .insert(id.into(), Entry::Done(Arc::clone(&report)));
        Ok(Some(report))
    }

    /// Revoke all handles, discard queued requests and ignore late answers.
    /// No waiting for an in-flight detector on the caller's thread.
    pub fn disconnect(&self) {
        self.store.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phishing::{Identity, Risk, Status};
    use std::{
        sync::{
            Barrier,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
        time::Instant,
    };

    struct Counting {
        calls: Arc<AtomicUsize>,
        gate: Option<mpsc::Receiver<()>>,
    }
    impl PhishingDetector for Counting {
        fn identity(&self) -> Identity {
            ("synthetic", "v1")
        }
        fn analyze(&self, _: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(gate) = &self.gate {
                gate.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            Err(AnalysisError::Failed)
        }
    }

    fn wait(session: &OneTimeSession, id: &str) -> Arc<AnalysisResult> {
        let start = Instant::now();
        loop {
            if let Some(answer) = session.poll(id).unwrap() {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
    }

    #[test]
    fn concurrent_reopen_and_move_share_one_failure_until_disconnect() {
        let calls = Arc::new(AtomicUsize::new(0));
        for expected in 1..=2 {
            let session = OneTimeSession::new(
                Counting {
                    calls: calls.clone(),
                    gate: None,
                },
                Duration::from_secs(5),
            )
            .unwrap();
            let start = Barrier::new(8);
            thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        start.wait();
                        session.open("stable-id", AnalysisInput::default()).unwrap();
                    });
                }
            });
            let result = wait(&session, "stable-id");
            assert_eq!(result.status, Status::Unknown(AnalysisError::Failed));
            assert_eq!(result.risk, Risk::Unknown);
            let reopened = session
                .open("stable-id", AnalysisInput::default())
                .unwrap()
                .unwrap();
            assert!(Arc::ptr_eq(&result, &reopened));
            assert_eq!(calls.load(Ordering::SeqCst), expected);
            session.disconnect();
            assert!(matches!(
                session.poll("stable-id"),
                Err(AnalysisError::Unavailable)
            ));
        }
    }

    #[test]
    fn expired_work_is_not_submitted_or_retried() {
        let calls = Arc::new(AtomicUsize::new(0));
        let session = OneTimeSession::new(
            Counting {
                calls: calls.clone(),
                gate: None,
            },
            Duration::ZERO,
        )
        .unwrap();
        session.open("a", AnalysisInput::default()).unwrap();
        let result = wait(&session, "a");
        assert_eq!(result.status, Status::Unknown(AnalysisError::Timeout));
        assert_eq!(result.risk, Risk::Unknown);
        let reopened = session
            .open("a", AnalysisInput::default())
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&result, &reopened));
        session.disconnect();
        let start = Instant::now();
        while Arc::strong_count(&calls) > 1 {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn disconnect_discards_the_queue_and_late_answer() {
        let (tx, rx) = mpsc::channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let session = OneTimeSession::new(
            Counting {
                calls: calls.clone(),
                gate: Some(rx),
            },
            Duration::from_secs(10),
        )
        .unwrap();
        session.open("one", AnalysisInput::default()).unwrap();
        let start = Instant::now();
        while calls.load(Ordering::SeqCst) == 0 {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        session.open("two", AnalysisInput::default()).unwrap();
        let busy = session
            .open("three", AnalysisInput::default())
            .unwrap()
            .unwrap();
        assert_eq!(busy.status, Status::Unknown(AnalysisError::Busy));
        session.disconnect();
        tx.send(()).unwrap();
        let start = Instant::now();
        while Arc::strong_count(&calls) > 1 {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(matches!(
            session.poll("one"),
            Err(AnalysisError::Unavailable)
        ));
    }
}
