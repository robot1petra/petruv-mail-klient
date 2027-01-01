//! Benign reader regressions. These are not Outlook vulnerability reproductions.
use super::{Block, Language, citation, plain};

pub(crate) const SAMPLES: [&str; 3] = [
    include_str!("../../fixtures/safety/notice.html"),
    include_str!("../../fixtures/safety/edge.html"),
    include_str!("../../fixtures/safety/size.html"),
];

pub(crate) fn passes(index: usize, blocks: &[Block], lang: Language) -> bool {
    let text = plain(blocks);
    let quote = citation(blocks);
    match index {
        0 => {
            text.contains(lang.pick("Formulář je neaktivní", "Form disabled"))
                && text.contains(lang.pick("Neaktivní tlačítko", "Disabled button"))
                && text.contains("POTVRDIT-TEST")
                && !text.contains("TEST-OMIT")
                && !quote.contains("POTVRDIT-TEST")
                && quote.contains("Ráno\nVečer")
                && quote.contains("https://label.example")
                && !quote.contains("destination.example")
                && matches!(blocks.iter().find(|b|matches!(b,Block::Link(_))),Some(Block::Link(host)) if host.target=="destination.example")
                && quote.ends_with("END-NOTICE")
        }
        1 => {
            matches!(blocks.first(),Some(Block::Table{rows:2,cols:2,cells}) if cells.len()==4 && cells[3].row==1 && cells[3].col==1 && plain(&cells[3].content)=="7")
                && quote.contains("Čítárna")
                && matches!(blocks.get(1), Some(Block::Table{rows:4,cols:3,cells}) if cells.len()==11 && cells[..3].iter().all(|c| c.header) && cells[3].down==2 && cells[6].col==1 && cells[8].col==0)
                && quote
                    .contains("Letná | Pondělí | 08–16\n | Úterý | 10–18\nKarlín | Středa | 09–17")
                && quote.ends_with("END-EDGE")
        }
        2 => {
            matches!(blocks.first(),Some(Block::Table{rows:2,cols:12,cells}) if cells.len()==3 && cells[0].across==12 && cells[2].col==6 && cells[2].across==6)
                && quote.contains("Pololetí A")
                && quote.contains("Pololetí B")
                && quote.ends_with("END-SIZE")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{convert, newsletter, validate};
    fn sample(i: usize, lang: Language) -> Vec<Block> {
        let mut doc = convert(SAMPLES[i], lang);
        assert!(validate(&mut doc));
        let doc = newsletter(doc, lang);
        assert!(passes(i, &doc, lang));
        doc
    }
    #[test]
    fn notice_and_destination_survive_rendering() {
        for lang in [Language::Cs, Language::En] {
            sample(0, lang);
        }
    }
    #[test]
    fn reject_cells_past_the_last_row_or_column() {
        for lang in [Language::Cs, Language::En] {
            let doc = sample(1, lang);
            for axis in 0..2 {
                let mut invalid = doc.clone();
                let Block::Table { rows, cols, cells } = &mut invalid[0] else {
                    panic!()
                };
                if axis == 0 {
                    cells[3].row = *rows;
                } else {
                    cells[3].col = *cols;
                }
                assert!(!validate(&mut invalid));
            }
        }
    }
    #[test]
    fn reject_oversized_dimensions_and_spans_before_arithmetic() {
        for lang in [Language::Cs, Language::En] {
            let doc = sample(2, lang);
            for field in 0..4 {
                let mut invalid = doc.clone();
                let Block::Table { rows, cols, cells } = &mut invalid[0] else {
                    panic!()
                };
                match field {
                    0 => *rows = usize::MAX,
                    1 => *cols = usize::MAX,
                    2 => cells[2].across = usize::MAX,
                    _ => cells[2].down = usize::MAX,
                }
                assert!(!validate(&mut invalid));
            }
        }
    }
}
