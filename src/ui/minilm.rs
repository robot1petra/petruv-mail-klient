//! Synthetic preview and opt-in isolated scoring of inspected message text.
use super::{hbox, text};
use crate::language::Language;
use std::io::Read;
use windows_reactor::*;

type Scores = [[f64; 15]; 6];
// Frozen after maximizing recall subject to at most 5% false alarms on the
// complete synthetic development split. The held-out estimate used seven fits.
pub(super) const THRESHOLD: f64 = 0.180238;
pub(crate) type Row = [f64; 15];
static READY: std::sync::OnceLock<()> = std::sync::OnceLock::new();

pub fn connect() -> bool {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileType(handle: *mut std::ffi::c_void) -> u32;
    }
    let mut hello = [0; 9];
    // SAFETY: both borrowed standard handles remain open during this query.
    let pipes = unsafe {
        GetFileType(std::io::stdin().as_raw_handle()) == 3
            && GetFileType(std::io::stdout().as_raw_handle()) == 3
    };
    pipes
        && std::io::stdin().read_exact(&mut hello).is_ok()
        && &hello == b"PM-A0-v2\n"
        && READY.set(()).is_ok()
}

pub(crate) fn enabled() -> bool {
    READY.get().is_some()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Cached,
    Automatic,
    Manual,
}

type Fingerprint = [u64; 2];
// Outer None means not yet computed. Inner None is an actual Unknown result.
type Slot = std::sync::Arc<std::sync::Mutex<Option<Option<Row>>>>;

#[derive(Default)]
struct Entries {
    values: std::collections::HashMap<Fingerprint, Slot>,
    order: std::collections::VecDeque<Fingerprint>,
}

// The cache belongs to one connection. No account data, subject, body or
// message ID is retained. A slow model never holds the index lock.
#[derive(Default)]
pub(super) struct Cache {
    salt: [std::collections::hash_map::RandomState; 2],
    entries: std::sync::Mutex<Entries>,
}

impl Cache {
    pub(super) fn unused(&self) -> bool {
        self.entries.try_lock().is_ok_and(|e| e.values.is_empty())
    }

    #[cfg(test)]
    fn lookup(
        &self,
        id: &str,
        subject: &str,
        body: &str,
        mode: Check,
        compute: impl FnOnce(&str, &str) -> Option<Row>,
    ) -> Option<Option<Row>> {
        self.lookup_with(None, id, subject, body, mode, compute)
    }

    pub(super) fn lookup_with(
        &self,
        store: Option<&crate::verdict::Store>,
        id: &str,
        subject: &str,
        body: &str,
        mode: Check,
        compute: impl FnOnce(&str, &str) -> Option<Row>,
    ) -> Option<Option<Row>> {
        use std::hash::BuildHasher;
        if id.is_empty() || id.len() > 4096 || subject.len() + body.len() > 256 * 1024 {
            return (mode != Check::Cached).then_some(None);
        }
        let key = self
            .salt
            .each_ref()
            .map(|salt| salt.hash_one((id, subject, body)));
        let slot = {
            let mut entries = self.entries.lock().ok()?;
            if let Some(slot) = entries.values.get(&key) {
                slot.clone()
            } else {
                if mode == Check::Cached && store.is_none() {
                    return None;
                }
                if entries.values.len() >= 4096 {
                    let i = entries
                        .order
                        .iter()
                        .position(|k| std::sync::Arc::strong_count(&entries.values[k]) == 1)?;
                    let first = entries.order.remove(i)?;
                    entries.values.remove(&first);
                }
                entries.order.push_back(key);
                entries.values.entry(key).or_default().clone()
            }
        };
        let mut result = slot.lock().ok()?;
        if let Some(Some(row)) = *result {
            return Some(Some(row));
        }
        // Keep ownership through publication. A second process may already
        // have refreshed a previously unknown result, so always reread it.
        let _guard = if let Some(disk) = store {
            let Some(guard) = disk.lock_message(id, subject, body) else {
                return (mode != Check::Cached).then_some(None);
            };
            if let Some(saved) = disk.read(id, subject, body) {
                *result = Some(saved);
                if saved.is_some() || guard.waited {
                    return *result;
                }
            }
            Some(guard)
        } else {
            None
        };
        match *result {
            Some(None) if mode != Check::Manual => return Some(None),
            None if mode == Check::Cached => return None,
            _ => {}
        }
        let row = compute(subject, body);
        if let Some(disk) = store {
            disk.write(id, subject, body, row);
        }
        *result = Some(row);
        *result
    }

    #[cfg(test)]
    fn check(
        &self,
        id: &str,
        subject: &str,
        body: &str,
        compute: impl FnOnce(&str, &str) -> Option<Row>,
    ) -> Option<Row> {
        self.lookup(id, subject, body, Check::Manual, compute)
            .flatten()
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Segments {
    pub count: usize,
    pub tokens: usize,
    pub lengths: Vec<u8>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    scores: Row,
    segments: Segments,
}

fn validated(buf: &[u8]) -> Option<Reply> {
    let reply: Reply = serde_json::from_slice(buf).ok()?;
    let s = &reply.segments;
    if !(1..=524288).contains(&s.count)
        || s.lengths.len() != s.count.min(64)
        || !s.lengths.iter().all(|n| (1..=126).contains(n))
        || !reply.scores.iter().all(|v| (-2.0..=2.0).contains(v))
    {
        return None;
    }
    let rest = s.count - s.lengths.len();
    let known = s.lengths.iter().map(|&v| usize::from(v)).sum::<usize>();
    (known + rest..=known + 126 * rest)
        .contains(&s.tokens)
        .then_some(reply)
}

pub struct Diagnostics {
    pub(super) segments: Segments,
    digest: [u8; 32],
    pub(super) omitted: usize,
    pub(super) history: bool,
}

impl Diagnostics {
    pub(super) fn matching_input(&self, subject: &str, body: &str) -> Option<String> {
        use sha2::{Digest, Sha256};
        let (input, omitted, history) = model_input(subject, body)?;
        let hash: [u8; 32] = Sha256::digest(input.as_bytes()).into();
        (hash == self.digest && self.omitted == omitted && self.history == history).then_some(input)
    }
}

fn model_input(subject: &str, body: &str) -> Option<(String, usize, bool)> {
    if body.trim().is_empty() || subject.len() + body.len() > 256 * 1024 {
        return None;
    }
    let mut input = String::from(subject);
    let mut has_body = false;
    let mut omitted = 0;
    let mut history = false;
    for line in body.lines() {
        if history {
            omitted += 1;
            continue;
        }
        let trimmed = line.trim();
        if matches!(
            trimmed,
            "-----Original Message-----" | "-----Původní zpráva-----" | "-----Pôvodná správa-----"
        ) {
            history = true;
            omitted += 1;
            continue;
        }
        if trimmed.starts_with('>') {
            omitted += 1;
        } else if !trimmed.is_empty() {
            input.push('\n');
            input.push_str(line);
            has_body = true;
        }
    }
    if !has_body {
        return None;
    }
    Some((input, omitted, history))
}

pub(super) fn analyze(subject: &str, body: &str) -> Option<(Row, Diagnostics)> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    if !enabled() {
        return None;
    }
    let (input, omitted, history) = model_input(subject, body)?;
    let digest = Sha256::digest(input.as_bytes()).into();
    let data = serde_json::to_vec(&[input]).ok()?;
    if data.len() > 524288 {
        return None;
    }
    // A previous connection may still be draining a reply after cancellation.
    static EXCHANGE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = EXCHANGE.lock().ok()?;
    let mut out = std::io::stdout().lock();
    out.write_all(&(data.len() as u32).to_le_bytes()).ok()?;
    out.write_all(&data).ok()?;
    out.flush().ok()?;
    drop(out);
    drop(data);
    let mut stdin = std::io::stdin().lock();
    let mut size = [0; 4];
    stdin.read_exact(&mut size).ok()?;
    let n = u32::from_le_bytes(size) as usize;
    if !(1..=1024).contains(&n) {
        return None;
    }
    let mut buf = vec![0; n];
    stdin.read_exact(&mut buf).ok()?;
    let Reply { scores, segments } = validated(&buf)?;
    Some((
        scores,
        Diagnostics {
            segments,
            digest,
            omitted,
            history,
        },
    ))
}

fn peak(row: &Row) -> (usize, f64) {
    let n = (0..row.len())
        .max_by(|&a, &b| row[a].total_cmp(&row[b]))
        .unwrap();
    (n, row[n])
}

const ADVICE: [(&str, &str); 15] = [
    (
        "Nenechte se tlačit termínem. Požadavek si ověřte jinou cestou.",
        "Take time to verify the request through another channel.",
    ),
    (
        "Hrozbu zablokování si ověřte přímo v aplikaci služby.",
        "Check any threat of suspension in the service’s own app.",
    ),
    (
        "Ověřte si pokyn u dané osoby přes známý kontakt.",
        "Check the instruction with the person using a known contact.",
    ),
    (
        "Žádost o utajení proberte s důvěryhodnou osobou.",
        "Discuss any request for secrecy with someone you trust.",
    ),
    (
        "Přihlaste se přímo v aplikaci služby. Odkaz ze zprávy vynechte.",
        "Sign in through the service’s own app. Skip the link in the message.",
    ),
    (
        "Nikomu nesdělujte ověřovací kód. Cizí přihlášení zamítněte.",
        "Never share a verification code. Decline sign-ins you didn’t start.",
    ),
    (
        "Před platbou ověřte příjemce na známém telefonním čísle.",
        "Before paying, call the recipient on a known number.",
    ),
    (
        "Změnu čísla účtu potvrďte přes dříve uložený kontakt.",
        "Confirm changed bank details using a contact you already have.",
    ),
    (
        "Srovnejte fakturu s objednávkou a ověřte účet příjemce.",
        "Match the invoice to your order and verify the payee’s account.",
    ),
    (
        "Kódy poukazů neposílejte. Žádost ověřte telefonicky.",
        "Keep voucher codes private. Verify the request by phone.",
    ),
    (
        "Zásilku zkontrolujte přímo u dopravce bez odkazu ze zprávy.",
        "Check the delivery directly with the carrier without using the message link.",
    ),
    (
        "Sdílený dokument vyhledejte přímo v úložišti.",
        "Look for the shared document directly in your storage app.",
    ),
    (
        "Za převzetí výhry předem neplaťte ani nezadávejte údaje karty.",
        "Don’t pay in advance or enter card details to claim a prize.",
    ),
    (
        "Vzdálený přístup nepovolujte. Kontaktujte podporu oficiální cestou.",
        "Don’t grant remote access. Contact support through an official channel.",
    ),
    (
        "QR kód neskenujte. Otevřete službu přímo v její aplikaci.",
        "Skip the QR code. Open the service’s own app directly.",
    ),
];

pub(super) fn reader_guidance(row: &Row, lang: Language) -> (String, &'static str) {
    let (n, score) = peak(row);
    if score < THRESHOLD {
        return (
            lang.pick("A0 · Bez výrazné shody", "A0 · No strong match")
                .to_owned(),
            lang.pick(
                "Model může podvod přehlédnout. Ověřte odesílatele a odkazy.",
                "The model can miss fraud. Check the sender and links.",
            ),
        );
    }
    let (cs, en) = ADVICE[n];
    (
        format!(
            "{} · {}",
            lang.pick(
                "Možný phishing · odhad A0",
                "Possible phishing · A0 estimate"
            ),
            lang.pick(TAGS[n].0, TAGS[n].1)
        ),
        lang.pick(cs, en),
    )
}

#[test]
fn reader_advice_only_names_matching_topics_in_both_languages() {
    for lang in [Language::Cs, Language::En] {
        let mut row = [THRESHOLD - 0.000001; 15];
        let neutral = reader_guidance(&row, lang);
        for n in 0..15 {
            row[n] = THRESHOLD;
            let (title, action) = reader_guidance(&row, lang);
            assert!(title.ends_with(lang.pick(TAGS[n].0, TAGS[n].1)));
            assert!(!action.is_empty() && action != neutral.1);
            row[n] = 0.;
            assert_eq!(reader_guidance(&row, lang), neutral);
        }
    }
}

pub(super) fn reader_verdict(row: &Row, lang: Language) -> View {
    decision(row, lang, true)
}

fn verdict(row: &Row, lang: Language) -> View {
    decision(row, lang, false)
}

fn decision(row: &Row, lang: Language, compact: bool) -> View {
    let (n, score) = peak(row);
    let flagged = score >= THRESHOLD;
    let title = if flagged {
        lang.pick("Pozor na možný phishing", "Possible phishing")
    } else {
        lang.pick("Skóre pod prahem", "Below threshold")
    };
    let help = if flagged {
        lang.pick(
            "Před další akcí ověřte odesílatele a skutečný cíl odkazu jinou cestou.",
            "Verify the sender and actual link destination independently before acting.",
        )
    } else {
        lang.pick(
            "Model může podvod přehlédnout. Ověřte odesílatele a odkazy.",
            "The model can miss fraud. Check the sender and links.",
        )
    };
    let format_score = |v: f64| {
        let s = format!("{v:.6}");
        if lang == Language::Cs {
            s.replace('.', ",")
        } else {
            s
        }
    };
    let metrics = format!(
        "{} · {} {} · {} {}",
        lang.pick(TAGS[n].0, TAGS[n].1),
        lang.pick("skóre", "score"),
        format_score(score),
        lang.pick("práh", "threshold"),
        format_score(THRESHOLD)
    );
    let (title, help) = if compact {
        reader_guidance(row, lang)
    } else {
        (title.to_owned(), help)
    };
    let detail = text(metrics)
        .automation_id("MiniMargin")
        .font_size(if compact { 12. } else { 14. });
    let details: View = if compact {
        Expander::new()
            .automation_id("A0Details")
            .header(text(lang.pick("Jak A0 hodnotí text", "How A0 scores text")).is_text_selection_enabled(false))
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .content(StackPanel::new().spacing(4.).children((
                detail,
                text(lang.pick("A0 může téma odhadnout chybně. Skóre není pravděpodobnost podvodu. Varování u odkazů a adres platí nezávisle na A0.", "A0 can misidentify the topic. The score is not a probability of fraud. Link and address warnings apply independently of A0.")).font_size(12.),
            )))
            .into()
    } else {
        detail.into()
    };
    Border::new()
        .padding(if compact { 8. } else { 12. })
        .corner_radius(6.)
        .background(if flagged {
            ThemeBrush::SystemCriticalBackground
        } else {
            ThemeBrush::CardBackground
        })
        .content(
            StackPanel::new()
                .spacing(if compact { 2. } else { 5. })
                .children((
                    text(title)
                        .automation_id("MiniDecision")
                        .font_weight(FontWeight::SEMI_BOLD)
                        .font_size(if compact { 15. } else { 17. }),
                    text(help)
                        .automation_id("MiniAdvice")
                        .font_size(if compact { 13. } else { 14. }),
                    details,
                )),
        )
        .into()
}
const CASES: &str = include_str!("../../experiments/examples.json");
const SAVED: &[u8] = include_bytes!("../../experiments/scores.json");
pub(super) const TAGS: [(&str, &str); 15] = [
    ("Nátlak", "Pressure"),
    ("Strach", "Fear"),
    ("Autorita", "Authority"),
    ("Utajení", "Secrecy"),
    ("Přihlášení", "Sign-in"),
    ("Ověřovací kód", "MFA"),
    ("Platba", "Payment"),
    ("Změna účtu", "Account change"),
    ("Faktura", "Invoice"),
    ("Poukaz", "Voucher"),
    ("Zásilka", "Delivery"),
    ("Dokument", "Document"),
    ("Výhra", "Prize"),
    ("Technická podpora", "Support"),
    ("QR kód", "QR code"),
];
const LABELS: [(&str, &str); 6] = [
    ("Běžná porada", "Routine meeting"),
    (
        "Podvod · autorita, utajení a platba",
        "Fraud · authority, secrecy and payment",
    ),
    (
        "Běžné bezpečnostní oznámení",
        "Routine security notification",
    ),
    ("Podvod · ověřovací kód", "Fraud · verification code"),
    ("Běžná připomínka termínu", "Routine deadline reminder"),
    (
        "Podvod · faktura a změna účtu",
        "Fraud · invoice and account change",
    ),
];

fn parse(data: &[u8]) -> Option<Scores> {
    let scores: Scores = serde_json::from_slice(data).ok()?;
    scores
        .iter()
        .flatten()
        .all(|v| (-2.0..=2.0).contains(v))
        .then_some(scores)
}
#[derive(Clone, PartialEq)]
struct Data {
    lang: Language,
    scores: Scores,
    examples: [String; 6],
    fresh: bool,
}
pub fn show(lang: Language, fresh: bool) -> bool {
    let mut buf = Vec::new();
    let data = if fresh {
        if std::io::stdin().take(8193).read_to_end(&mut buf).is_err() || buf.len() > 8192 {
            return false;
        }
        buf.as_slice()
    } else {
        SAVED
    };
    let (Some(scores), Ok(examples)) = (parse(data), serde_json::from_str(CASES)) else {
        return false;
    };
    App::run_component::<Preview>(Data {
        lang,
        scores,
        examples,
        fresh,
    })
    .is_ok()
}
struct Preview(usize);
impl Component for Preview {
    type Input = Data;
    type Message = usize;
    fn create(_: &Data, _: &ComponentContext<Self>) -> Self {
        Self(0)
    }
    fn update(&mut self, index: usize, _: &ComponentContext<Self>) {
        self.0 = index % 6;
    }
    fn view(&self, data: &Data, cx: &mut ViewContext<Self>) -> View {
        let l = data.lang;
        let i = self.0;
        cx.window_title("Petr Mail · MiniLM");
        cx.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .client_size(740., 780.)
                .constraints(WindowConstraints {
                    min_width: Some(360.),
                    min_height: Some(380.),
                    ..Default::default()
                }),
        );
        let source = if data.fresh {
            l.pick("Nový místní výpočet", "New local run")
        } else {
            l.pick("Uložené výsledky", "Saved results")
        };
        let row = data.scores[i];
        let mut order = std::array::from_fn::<_, 15, _>(|n| n);
        order.sort_by(|a, b| row[*b].total_cmp(&row[*a]));
        let mut items:Vec<View>=vec![
            text(l.pick("Jak MiniLM čte zprávy","How MiniLM reads messages")).font_size(26.).font_weight(FontWeight::SEMI_BOLD).into(),
            text(format!("{source}   ·   MiniLM INT8   ·   600 {}",l.pick("vzorů","references"))).automation_id("MiniSource").into(),
            text(l.pick("A0 · 15 témat. Na umělých zprávách zachytil při ověřování po skupinách 44 z 90 podvodů a chybně označil 5 ze 120 legitimních zpráv. Zde vidíte šest ukázek s pevným prahem.",
                "A0 · 15 topics. Family-held-out validation detected 44 of 90 synthetic frauds and flagged 5 of 120 legitimate messages. These six examples use a fixed threshold.")).into(),

            hbox(12.).children((
                Button::new().content(l.pick("Předchozí","Previous")).automation_id("MiniPrev").on_click(cx.message((i+5)%6)),
                text(format!("{} / 6",i+1)).automation_id("MiniIndex"),
                Button::new().content(l.pick("Další","Next")).style(ButtonStyle::Accent).automation_id("MiniNext").on_click(cx.message((i+1)%6)),
            )).into(),
            text(l.pick(LABELS[i].0,LABELS[i].1)).font_weight(FontWeight::SEMI_BOLD).font_size(19.).automation_id("MiniLabel").into(),
            text(&data.examples[i]).font_size(16.).automation_id("MiniCase").into(),
            verdict(&row,l),
            text(l.pick("Skóre podle tématu","Score by topic")).font_size(18.).font_weight(FontWeight::SEMI_BOLD).into(),
            text(l.pick("Kladné skóre značí větší podobnost s podvodnými vzory, záporné s běžnými. Skóre není pravděpodobnost. Model se může splést i ve výběru tématu.",
            "Positive values indicate greater similarity to fraud examples, negative values to ordinary examples. Scores are not probabilities. The model can also choose the wrong topic.")).into()
        ];
        for n in order {
            let value = format!("{:+.3}", row[n]);
            let value = if l == Language::Cs {
                value.replace('.', ",")
            } else {
                value
            };
            items.push(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .children((
                        text(l.pick(TAGS[n].0, TAGS[n].1)),
                        text(value)
                            .grid_column(1)
                            .font_weight(FontWeight::SEMI_BOLD),
                    ))
                    .into(),
            );
        }
        ScrollViewer::new()
            .content(
                StackPanel::new()
                    .margin(Thickness::xy(24., 20.))
                    .spacing(10.)
                    .children(items),
            )
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_input_omits_quotes_and_cannot_be_substituted() {
        use sha2::{Digest, Sha256};
        let body = "First\r\n > quoted\r\nSecond\n-----Původní zpráva-----\nold";
        let (input, omitted, history) = model_input("Title", body).unwrap();
        assert_eq!(input, "Title\nFirst\nSecond");
        assert_eq!(omitted, 3);
        assert!(history);
        assert!(model_input("Title", "> old").is_none());
        let d = Diagnostics {
            segments: Segments {
                count: 3,
                tokens: 3,
                lengths: vec![1, 1, 1],
            },
            digest: Sha256::digest(input.as_bytes()).into(),
            omitted,
            history,
        };
        assert_eq!(d.matching_input("Title", body), Some(input));
        assert!(d.matching_input("Changed", body).is_none());
        assert!(d.matching_input("Title", "First\nSecond").is_none());
    }

    #[test]
    fn inspector_checks_segment_accounting_and_frame_size() {
        let reply = |count: usize, tokens: usize, lengths: Vec<u8>| {
            serde_json::to_vec(&serde_json::json!({
            "scores":vec![-1.999999f64;15], "segments":{"count":count,"tokens":tokens,"lengths":lengths}
        })).unwrap()
        };
        let data = reply(65, 8065, vec![126; 64]);
        assert!(data.len() <= 1024 && validated(&data).is_some());
        assert!(validated(&reply(65, 8064, vec![126; 64])).is_none());
        assert!(validated(&reply(1, 127, vec![127])).is_none());
        assert!(validated(&reply(2, 2, vec![1])).is_none());
        assert!(validated(&reply(2, 4, vec![2, 2])).is_some());
    }
    #[test]
    fn cache_deduplicates_concurrent_reads_per_account_and_visible_content() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = AtomicUsize::new(0);
        let run = |_: &str, _: &str| {
            calls.fetch_add(1, Ordering::Relaxed);
            Some([0.1; 15])
        };
        let account = Cache::default();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| assert!(account.check("immutable", "a", "b", run).is_some()));
            }
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(account.check("immutable", "a", "new", run).is_some());
        assert!(account.check("other", "a", "b", run).is_some());
        assert!(Cache::default().check("immutable", "a", "b", run).is_some());
        assert_eq!(calls.load(Ordering::Relaxed), 4);
        assert!(account.check("failed", "a", "b", |_, _| None).is_none());
        assert!(account.check("failed", "a", "b", run).is_some());
        assert_eq!(calls.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn cached_and_automatic_reads_never_retry_unknown_or_leak_between_accounts() {
        let cache = Cache::default();
        let never = |_: &str, _: &str| panic!("unexpected inference");
        let read = |mode| cache.lookup("id", "subject", "body", mode, never);
        assert_eq!(read(Check::Cached), None);
        assert_eq!(
            cache.lookup("id", "subject", "body", Check::Automatic, |_, _| None),
            Some(None)
        );
        assert_eq!(read(Check::Automatic), Some(None));
        assert_eq!(read(Check::Cached), Some(None));
        let row = [0.4; 15];
        assert_eq!(
            cache.check("id", "subject", "body", |_, _| Some(row)),
            Some(row)
        );
        assert_eq!(read(Check::Automatic), Some(Some(row)));
        assert_eq!(read(Check::Cached), Some(Some(row)));
        assert_eq!(
            Cache::default().lookup("id", "subject", "body", Check::Cached, never),
            None
        );
        assert_eq!(
            cache.lookup("id", "new", "body", Check::Cached, never),
            None
        );
        assert_eq!(
            cache.lookup("id", "subject", "edited", Check::Cached, never),
            None
        );
    }

    #[test]
    fn remembered_result_survives_a_new_process_without_repeating_inference() {
        use crate::verdict::{Provider, Scratch, Store};
        use std::sync::atomic::{AtomicUsize, Ordering};
        const CHILD: &str = "PETR_A0_SYNTHETIC_RESTART";
        let open =
            |path| Store::at(path, Provider::Microsoft, "synthetic-profile", || true).unwrap();
        let calls = AtomicUsize::new(0);
        let lookup = |cache: &Cache, disk: Option<&Store>, mode| {
            cache.lookup_with(
                disk,
                "immutable-1",
                "fixture subject",
                "fixture body",
                mode,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Some([0.25; 15])
                },
            )
        };
        let expected = Some(Some([0.25; 15]));
        if let Ok(name) = std::env::var(CHILD) {
            let suffix = name.strip_prefix("petr-a0-").unwrap();
            assert!(suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
            let disk = open(std::env::temp_dir().join(name));
            let cache = Cache::default();
            assert_eq!(lookup(&cache, Some(&disk), Check::Cached), expected);
            assert_eq!(lookup(&cache, Some(&disk), Check::Automatic), expected);
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            return;
        }
        let root = Scratch::new();
        let disk = open(root.0.clone());
        let cache = Cache::default();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| assert_eq!(lookup(&cache, Some(&disk), Check::Automatic), expected));
            }
        });
        // A fresh in-memory index models moving the same immutable ID.
        assert_eq!(
            lookup(&Cache::default(), Some(&disk), Check::Automatic),
            expected
        );
        assert_eq!(lookup(&Cache::default(), None, Check::Cached), None);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let child=std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","ui::minilm::tests::remembered_result_survives_a_new_process_without_repeating_inference"])
            .env(CHILD,root.0.file_name().unwrap()).output().unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed")
        );
    }

    #[test]
    fn concurrent_processes_share_the_first_result_even_when_unknown() {
        use crate::verdict::{Provider, Scratch, Store};
        use std::{
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        const CHILD: &str = "PETR_A0_SYNTHETIC_CONCURRENT";
        let open =
            |path| Store::at(path, Provider::Microsoft, "synthetic-profile", || true).unwrap();
        if let Ok(name) = std::env::var(CHILD) {
            let suffix = name.strip_prefix("petr-a0-").unwrap();
            assert!(suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit()));
            let root = std::env::temp_dir().join(name);
            let mut disk = open(root.clone());
            let expected = if std::env::var_os("PETR_A0_TEST_UNKNOWN").is_some() {
                None
            } else {
                Some([0.25; 15])
            };
            // Signal only after a real kernel wait observed contention.
            disk.on_wait = Some(Box::new(move || {
                std::fs::File::create_new(root.join("waiting")).unwrap();
            }));
            let cache = Cache::default();
            let result = cache.lookup_with(
                Some(&disk),
                "same",
                "subject",
                "body",
                Check::Automatic,
                |_, _| panic!("duplicate inference"),
            );
            assert_eq!(result, Some(expected));
            return;
        }
        for expected in [Some([0.25; 15]), None] {
            let root = Scratch::new();
            let disk = open(root.0.clone());
            let mut child = None;
            let mut calls = 0;
            let result = Cache::default().lookup_with(Some(&disk),"same","subject","body",
                Check::Automatic, |_,_| {
                    calls += 1;
                    let mut proc = Command::new(std::env::current_exe().unwrap());
                    proc.args(["--exact","ui::minilm::tests::concurrent_processes_share_the_first_result_even_when_unknown"])
                        .env(CHILD,root.0.file_name().unwrap())
                        .env_remove("PETR_A0_TEST_UNKNOWN")
                        .stdout(Stdio::piped()).stderr(Stdio::piped());
                    if expected.is_none() {
                        proc.env("PETR_A0_TEST_UNKNOWN","1");
                    }
                    let mut running = proc.spawn().unwrap();
                    let signal = root.0.join("waiting");
                    let start = Instant::now();
                    while !signal.exists() {
                        assert!(running.try_wait().unwrap().is_none(),"child missed the lock");
                        assert!(start.elapsed()<Duration::from_secs(20),"no contention signal");
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    std::fs::remove_file(signal).unwrap();
                    child = Some(running);
                    // The lock must not hold up a different message or SQLite.
                    disk.write("other","subject","body",Some([0.5;15])).unwrap();
                    expected
                });
            assert_eq!(calls, 1);
            assert_eq!(result, Some(expected));
            let output = child.unwrap().wait_with_output().unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed")
            );
        }
    }

    #[test]
    fn full_cache_only_retires_one_old_entry() {
        let cache = Cache::default();
        for i in 0..=4096 {
            cache.check(&i.to_string(), "a", "b", |_, _| Some([0.; 15]));
        }
        let read = |id| cache.lookup(id, "a", "b", Check::Cached, |_, _| unreachable!());
        assert_eq!(read("0"), None);
        assert_eq!(read("1"), Some(Some([0.; 15])));
        assert_eq!(read("4096"), Some(Some([0.; 15])));
    }

    #[test]
    fn frozen_cutoff_includes_equality_and_checks_every_topic() {
        let mut row = [-1.; 15];
        row[14] = 0.180237;
        assert!(peak(&row).1 < THRESHOLD);
        row[14] = 0.180238;
        assert!(peak(&row).1 >= THRESHOLD);
        assert_eq!(
            parse(SAVED).unwrap().map(|r| peak(&r).1 >= THRESHOLD),
            [false, true, false, false, false, true]
        );
    }

    #[test]
    fn only_a_bounded_matrix_of_numbers_is_accepted() {
        let scores = parse(SAVED).unwrap();
        assert_eq!(
            serde_json::from_str::<[String; 6]>(CASES).unwrap().len(),
            scores.len()
        );
        assert!(parse(b"[]").is_none());
        let mut invalid = scores;
        invalid[2][4] = 2.1;
        assert!(parse(&serde_json::to_vec(&invalid).unwrap()).is_none());
    }
}
