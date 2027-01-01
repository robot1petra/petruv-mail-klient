//! Standalone experiment. No account, mailbox, message parser or network.
use super::{hbox, text};
use crate::language::Language;
use std::io::Read;
use windows_reactor::*;

type Scores = [[f64; 15]; 6];
const CASES: &str = include_str!("../../experiments/examples.json");
const SAVED: &[u8] = include_bytes!("../../experiments/scores.json");
const TAGS: [(&str, &str); 15] = [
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
            text(l.pick("Experiment používá jen umělé zprávy. Vaši poštu nečte. Na vývojové sadě zachytil 37 z 90 podvodů a chybně označil 5 ze 120 legitimních zpráv.",
                "This experiment uses only synthetic examples. It does not read your mail. On development data it detected 37 of 90 frauds and flagged 5 of 120 legitimate messages.")).into(),
            hbox(12.).children((
                Button::new().content(l.pick("Předchozí","Previous")).automation_id("MiniPrev").on_click(cx.message((i+5)%6)),
                text(format!("{} / 6",i+1)).automation_id("MiniIndex"),
                Button::new().content(l.pick("Další","Next")).style(ButtonStyle::Accent).automation_id("MiniNext").on_click(cx.message((i+1)%6)),
            )).into(),
            text(l.pick(LABELS[i].0,LABELS[i].1)).font_weight(FontWeight::SEMI_BOLD).font_size(19.).automation_id("MiniLabel").into(),
            text(&data.examples[i]).font_size(16.).automation_id("MiniCase").into(),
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
