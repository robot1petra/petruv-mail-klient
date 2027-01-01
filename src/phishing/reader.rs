//! Offline reader integration. No Graph account, token or model enters this path.
use super::{
    AnalysisError, AnalysisInput, AnalysisResult, Body, Identity, PhishingDetector, Risk, Status,
    persistent::{Remembered, Variant},
    rules,
    session::OneTimeSession,
};
use crate::{connection::Account, mailbox::Item, options::Options};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

struct Technical(Arc<AtomicUsize>);
impl PhishingDetector for Technical {
    fn identity(&self) -> Identity {
        ("rules", "1")
    }
    fn analyze(&self, input: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let signals = rules::evaluate(input, None);
        if signals.risk == Risk::Unknown {
            return Err(AnalysisError::Invalid);
        }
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

enum State {
    New(Option<String>),
    Memory(OneTimeSession),
    Disk(Remembered),
    Closed,
}
pub(crate) struct Reader {
    state: Mutex<State>,
    calls: Arc<AtomicUsize>,
    results: AtomicUsize,
}

const LIMIT: Duration = Duration::from_secs(5);

impl Reader {
    pub(crate) fn bind(account: &Account, options: Options, remember: bool) -> Option<Arc<Self>> {
        if account.is_live()
            || !options.offline_test
            || options.delivery
            || options.fixture.is_some()
        {
            return None;
        }
        let key = options
            .session_test
            .filter(|_| remember)
            .map(|session| format!("offline/{session:032x}/{}", account.data.id));
        Some(Arc::new(Self {
            state: Mutex::new(State::New(key)),
            calls: Arc::new(AtomicUsize::new(0)),
            results: AtomicUsize::new(0),
        }))
    }

    pub(crate) fn results(&self) -> usize {
        self.results.load(Ordering::Acquire)
    }

    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    /// The caller checks epoch, selection and both outstanding requests.
    /// No HTML, URL target, credential or account object is sent to the worker.
    pub(crate) fn project(item: &Item) -> (String, AnalysisInput) {
        let body = match &item.html {
            Some(doc) => Body::Document(doc),
            None => Body::Fallback(&item.body),
        };
        let attachments = item.attachments.as_ref().and_then(|v| v.as_ref().ok());
        let mut input = AnalysisInput::prepare(&item.mail, body, attachments);
        input.incomplete |= item.mail.attachment && attachments.is_none();
        (item.mail.id.clone(), input)
    }

    fn initialize(&self, state: &mut State) -> Result<(), AnalysisError> {
        if let State::New(key) = state {
            let detector = Technical(self.calls.clone());
            *state = if let Some(key) = key {
                State::Disk(Remembered::open(key, Variant::Rules, detector)?)
            } else {
                State::Memory(OneTimeSession::new(detector, LIMIT)?)
            };
        }
        Ok(())
    }

    /// Called only from a background task. The UI never waits on the mutex.
    pub(crate) fn inspect(&self, id: &str, input: AnalysisInput) -> Result<Risk, AnalysisError> {
        let risk = self.analyze(id, input)?;
        if risk != Risk::Unknown {
            self.results.fetch_add(1, Ordering::Release);
        }
        Ok(risk)
    }

    fn analyze(&self, id: &str, input: AnalysisInput) -> Result<Risk, AnalysisError> {
        let mut state = self.state.lock().map_err(|_| AnalysisError::Failed)?;
        self.initialize(&mut state)?;
        match &mut *state {
            State::Disk(store) => Ok(store.analyze_on_background_thread(id, input, LIMIT).risk),
            State::Memory(store) => {
                let mut ready = store.open(id, input)?;
                loop {
                    if let Some(result) = ready {
                        return Ok(result.risk);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                    ready = store.poll(id)?;
                }
            }
            _ => Err(AnalysisError::Unavailable),
        }
    }

    /// Closing a window only drops the handle. Explicit sign-out must also
    /// delete an earlier session's results if no message was opened this time.
    pub(crate) fn forget(&self) -> Result<(), AnalysisError> {
        let mut state = self.state.lock().map_err(|_| AnalysisError::Failed)?;
        if matches!(*state, State::New(Some(_))) {
            self.initialize(&mut state)?;
        }
        match std::mem::replace(&mut *state, State::Closed) {
            State::Disk(store) => store.disconnect()?,
            State::Memory(store) => store.disconnect(),
            _ => (),
        }
        Ok(())
    }
}
