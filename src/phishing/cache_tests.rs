use super::persistent::*;
use super::*;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Mock(Arc<AtomicUsize>, &'static str);
impl PhishingDetector for Mock {
    fn identity(&self) -> Identity {
        ("mock", self.1)
    }
    fn analyze(&self, input: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        if input.incomplete {
            return Err(AnalysisError::Failed);
        }
        Ok(AnalysisResult {
            model: "mock",
            version: self.1,
            status: Status::Complete,
            elapsed: Duration::ZERO,
            categories: vec![Category::Delivery],
            reasons: vec![Reason::LabelMismatch],
            risk: Risk::Medium,
        })
    }
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "petr-verdict-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let dir = self.0.join("PetrMail-Verdicts-v1");
        let _ = std::fs::remove_file(dir.join("verdict.db"));
        let _ = std::fs::remove_dir(dir);
        let _ = std::fs::remove_dir(&self.0);
    }
}
fn run(cache: &mut Remembered, id: &str) -> Verdict {
    cache.analyze_on_background_thread(
        id,
        AnalysisInput {
            subject: Some("SUBJECT-marker".into()),
            visible: "BODY-marker".into(),
            ..Default::default()
        },
        Duration::from_secs(5),
    )
}

#[test]
fn remembered_restart_account_variant_and_disconnect() {
    let dir = Scratch::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let open = |account, variant, revision| {
        Remembered::at(&dir.0, account, variant, Mock(calls.clone(), revision)).unwrap()
    };
    let mut first = open("account-marker", Variant::MiniLm, "1");
    assert_eq!(run(&mut first, "item-marker").risk, Risk::Medium);
    drop(first);
    let mut second = open("account-marker", Variant::MiniLm, "2");
    let stored = run(&mut second, "item-marker");
    assert_eq!(stored.revision, "1");
    assert_eq!(stored.reasons, [Reason::LabelMismatch]);
    assert_eq!(stored.categories, [Category::Delivery]);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut other = open("other-marker", Variant::MiniLm, "2");
    let mut variant = open("account-marker", Variant::Qwen, "2");
    assert_eq!(run(&mut other, "item-marker").risk, Risk::Medium);
    assert_eq!(run(&mut variant, "item-marker").risk, Risk::Medium);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    second.disconnect().unwrap();
    assert_eq!(run(&mut variant, "item-marker").risk, Risk::Unknown);
    let mut fresh = open("account-marker", Variant::Qwen, "3");
    assert_eq!(run(&mut fresh, "item-marker").revision, "3");
    variant.disconnect().unwrap();
    assert_eq!(run(&mut fresh, "item-marker").risk, Risk::Medium);
    assert_eq!(run(&mut other, "item-marker").risk, Risk::Medium);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    drop(other);
    drop(fresh);
    let file = crate::private_cache::prepare(&dir.0).unwrap();
    let bytes = std::fs::read(file).unwrap();
    assert!(!bytes.windows(7).any(|s| s == b"-marker"));
}

#[test]
fn inherited_directory_is_rejected_without_changing_permissions() {
    let dir = Scratch::new();
    let path = dir.0.join("PetrMail-Verdicts-v1");
    std::fs::create_dir(&path).unwrap();
    assert!(crate::private_cache::prepare(&dir.0).is_none());
    assert!(!path.join("verdict.db").exists());
}

#[test]
fn process_restart_reuses_verdict_without_model() {
    const ROOT: &str = "PETR_SYNTHETIC_RESTART_ROOT";
    let calls = Arc::new(AtomicUsize::new(0));
    if let Some(root) = std::env::var_os(ROOT) {
        let path = PathBuf::from(root);
        assert_eq!(path.parent(), Some(std::env::temp_dir().as_path()));
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("petr-verdict-")
        );
        let mut reader =
            Remembered::at(&path, "a", Variant::Rules, Mock(calls.clone(), "v2")).unwrap();
        assert_eq!(run(&mut reader, "moved").revision, "v1");
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        reader.disconnect().unwrap();
        return;
    }
    let dir = Scratch::new();
    let mut first = Remembered::at(&dir.0, "a", Variant::Rules, Mock(calls.clone(), "v1")).unwrap();
    assert_eq!(run(&mut first, "moved").risk, Risk::Medium);
    drop(first);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "phishing::cache_tests::process_restart_reuses_verdict_without_model",
        ])
        .env(ROOT, &dir.0)
        .status()
        .unwrap();
    assert!(status.success());
    // The child must actually run and disconnect the old generation.
    let mut fresh = Remembered::at(&dir.0, "a", Variant::Rules, Mock(calls.clone(), "v3")).unwrap();
    assert_eq!(run(&mut fresh, "moved").revision, "v3");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn competing_reader_and_reconnect_cannot_duplicate_or_replace_verdict() {
    struct Gated(mpsc::SyncSender<()>, mpsc::Receiver<()>);
    impl PhishingDetector for Gated {
        fn identity(&self) -> Identity {
            ("gated", "old")
        }
        fn analyze(&self, _: &AnalysisInput) -> Result<AnalysisResult, AnalysisError> {
            self.0.send(()).unwrap();
            self.1.recv_timeout(Duration::from_secs(10)).unwrap();
            Err(AnalysisError::Failed)
        }
    }
    let dir = Scratch::new();
    let (started, waiting) = mpsc::sync_channel(1);
    let (release, gate) = mpsc::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let open = || Remembered::at(&dir.0, "a", Variant::MiniLm, Mock(calls.clone(), "new")).unwrap();
    let mut slow = Remembered::at(&dir.0, "a", Variant::MiniLm, Gated(started, gate)).unwrap();
    let mut peer = open();
    let job = std::thread::spawn(move || run(&mut slow, "m"));
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(run(&mut peer, "m").risk, Risk::Unknown);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    peer.disconnect().unwrap();
    let mut fresh = open();
    assert_eq!(run(&mut fresh, "m").risk, Risk::Medium);
    release.send(()).unwrap();
    assert_eq!(
        job.join().unwrap().status,
        Status::Unknown(AnalysisError::Unavailable)
    );
    assert_eq!(run(&mut fresh, "m").revision, "new");
    assert_eq!(run(&mut fresh, "m").risk, Risk::Medium);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn database_with_another_hard_link_is_rejected() {
    let dir = Scratch::new();
    let path = crate::private_cache::prepare(&dir.0).unwrap();
    let alias = dir.0.join("alias");
    std::fs::hard_link(path, &alias).unwrap();
    let rejected = crate::private_cache::prepare(&dir.0).is_none();
    std::fs::remove_file(alias).unwrap();
    assert!(rejected);
}

#[test]
fn corrupted_record_is_unknown_and_not_recomputed() {
    let dir = Scratch::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let open =
        || Remembered::at(&dir.0, "account", Variant::Rules, Mock(calls.clone(), "1")).unwrap();
    assert_eq!(run(&mut open(), "id").risk, Risk::Medium);
    let path = crate::private_cache::prepare(&dir.0).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute("UPDATE verdicts SET result=zeroblob(5000)", [])
        .unwrap();
    drop(db);
    let result = run(&mut open(), "id");
    assert_eq!(result.risk, Risk::Unknown);
    assert_eq!(result.status, Status::Unknown(AnalysisError::Invalid));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn failed_analysis_survives_restart_without_retry() {
    let dir = Scratch::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let open =
        || Remembered::at(&dir.0, "account", Variant::Rules, Mock(calls.clone(), "1")).unwrap();
    let mut first = open();
    let result = first.analyze_on_background_thread(
        "id",
        AnalysisInput {
            incomplete: true,
            ..Default::default()
        },
        Duration::from_secs(5),
    );
    assert_eq!(result.status, Status::Unknown(AnalysisError::Failed));
    drop(first);
    assert_eq!(run(&mut open(), "id").status, result.status);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
