//! Consume only the reader's inert output. No HTTP, filesystem or raw HTML.
use super::{AnalysisInput, Attachment, Link};
use crate::{
    graph::attachments::List,
    html::{Block, domains},
    model::Message,
};
pub enum Body<'a> {
    Document(&'a [Block]),
    Plain(&'a str),
    Fallback(&'a str),
}
const MAX_TEXT: usize = 256 * 1024;
const MAX_FIELDS: usize = 128;
fn clip(text: &str, limit: usize, truncated: &mut bool) -> String {
    if text.len() <= limit {
        return text.into();
    }
    *truncated = true;
    const GAP: &str = "\n[…]\n";
    if limit < GAP.len() {
        return text[..text.floor_char_boundary(limit)].into();
    }
    let available = limit - GAP.len();
    let split = text.floor_char_boundary(available / 2);
    let end = text.ceil_char_boundary(text.len() - (available - split));
    format!("{}{GAP}{}", &text[..split], &text[end..])
}
fn field(value: &str, flag: &mut bool) -> Option<String> {
    (!value.trim().is_empty()).then(|| clip(value, 2048, flag))
}
impl AnalysisInput {
    pub fn prepare(mail: &Message, body: Body<'_>, attachments: Option<&List>) -> Self {
        let mut cut = false;
        let mut input = Self {
            subject: field(&mail.subject, &mut cut),
            name: field(&mail.name, &mut cut),
            from: field(&mail.from, &mut cut),
            reply_to: mail
                .reply_to
                .iter()
                .take(MAX_FIELDS)
                .map(|s| clip(s, 2048, &mut cut))
                .collect(),
            attachments: attachments.map(|a| {
                cut |= a.more || a.entries.len() > MAX_FIELDS;
                a.entries
                    .iter()
                    .take(MAX_FIELDS)
                    .map(|f| Attachment {
                        name: clip(&f.name, 512, &mut cut),
                        bytes: f.bytes,
                        inline: f.inline,
                        suspicious: f.suspicious,
                        declaration: f.declaration,
                    })
                    .collect()
            }),
            // Authentication is unknown until provided by a trusted server source.
            ..Default::default()
        };
        input.truncated = cut || mail.reply_to.len() > MAX_FIELDS;
        match body {
            Body::Document(doc) => {
                input.disabled_form = Some(false);
                input.hidden = Some(false);
                input.walk(doc, &mut false);
                if input.incomplete && input.disabled_form != Some(true) {
                    input.disabled_form = None;
                }
                if input.incomplete && input.hidden != Some(true) {
                    input.hidden = None;
                }
            }
            Body::Plain(s) | Body::Fallback(s) => {
                input.incomplete = matches!(body, Body::Fallback(_));
                input.lines(s, false, &mut false);
            }
        }
        input.visible = clip(&input.visible, MAX_TEXT, &mut input.truncated);
        input.history = clip(&input.history, MAX_TEXT / 2, &mut input.truncated);
        input
    }
    fn lines(&mut self, text: &str, quoted: bool, history: &mut bool) {
        for line in text.lines() {
            let trimmed = line.trim();
            if !quoted
                && matches!(
                    trimmed,
                    "-----Original Message-----"
                        | "-----Původní zpráva-----"
                        | "-----Pôvodná správa-----"
                )
            {
                *history = true;
            }
            self.push(line, quoted || *history || trimmed.starts_with('>'));
        }
    }
    fn push(&mut self, s: &str, quoted: bool) {
        let dest = if quoted {
            &mut self.history
        } else {
            &mut self.visible
        };
        if !dest.is_empty() {
            dest.push('\n');
        }
        dest.push_str(s);
    }
    fn walk(&mut self, doc: &[Block], history: &mut bool) {
        for b in doc {
            match b {
                Block::Inspection {
                    entries,
                    incomplete,
                } => {
                    self.incomplete |= *incomplete;
                    if !entries.is_empty() {
                        self.preview_only = (self.hidden != Some(true) || self.preview_only)
                            && entries.iter().all(|finding| finding.preview);
                        self.hidden = Some(true);
                    }
                }
                Block::Paragraph { runs, quote, .. } => {
                    let value = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                    self.lines(&value, *quote > 0, history);
                }
                Block::Table { cells, .. } => {
                    for cell in cells {
                        // A separator inside a cell only applies to that cell.
                        let mut local = *history;
                        self.walk(&cell.content, &mut local);
                    }
                }
                Block::Link(link) => {
                    self.truncated |= link.label_truncated;
                    let domain = domains::destination(&link.target).ascii;
                    let mut add = |label: &str| {
                        if self.links.len() >= MAX_FIELDS {
                            self.truncated = true;
                            return;
                        }
                        self.links.push(Link {
                            label: clip(label, 512, &mut self.truncated),
                            domain: (domain != "—").then(|| domain.clone()),
                        });
                    };
                    if link.analysis_labels.is_empty() {
                        add(&link.label);
                    } else {
                        for label in &link.analysis_labels {
                            add(label);
                        }
                    }
                }
                Block::Placeholder {
                    image: false,
                    label,
                    ..
                } => {
                    use crate::language::Language;
                    if [Language::Cs, Language::En]
                        .iter()
                        .any(|&l| label.starts_with(crate::html::disabled_form_label(l)))
                    {
                        self.disabled_form = Some(true)
                    }
                }
                Block::Rule | Block::Placeholder { .. } => {}
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demo, html, language::Language};
    #[test]
    fn visible_document_is_separate_from_hidden_data_and_history() {
        let mail = &demo::accounts()[0].messages[0];
        let mut doc = html::convert(
            r#"<p>Příliš žluťoučký 🦊</p><p hidden>NEVER-EXPOSE</p><blockquote>History</blockquote><a href="https://example.test/a?private=1">Prehľad</a>"#,
            Language::Cs,
        );
        assert!(html::validate(&mut doc));
        let input = AnalysisInput::prepare(mail, Body::Document(&doc), None);
        assert!(input.visible.contains("Příliš žluťoučký 🦊"));
        assert!(!input.visible.contains("NEVER-EXPOSE") && !input.visible.contains("History"));
        assert!(input.history.contains("History"));
        assert_eq!(input.hidden, Some(true));
        assert_eq!(input.links[0].domain.as_deref(), Some("example.test"));
        assert_eq!(input.links[0].label, "Prehľad");
        assert!(input.attachments.is_none() && input.authentication.is_none());
    }
    #[test]
    fn clipping_includes_marker_in_utf8_budget() {
        for text in ["a".repeat(513), "Ž🚦".repeat(100)] {
            let mut cut = false;
            let value = clip(&text, 512, &mut cut);
            assert!(cut && value.len() <= 512 && value.contains("[…]"));
            assert_eq!(value.chars().next(), text.chars().next());
            assert_eq!(value.chars().last(), text.chars().last());
        }
    }
    #[test]
    fn original_message_boundary_is_consistent_across_formats() {
        let mail = &demo::accounts()[0].messages[0];
        for marker in [
            "-----Original Message-----",
            "-----Původní zpráva-----",
            "-----Pôvodná správa-----",
        ] {
            let doc = html::convert(
                &format!("<p>Now</p><p>{marker}</p><p>Earlier</p>"),
                Language::En,
            );
            let plain = format!("Now\n{marker}\nEarlier");
            for body in [Body::Document(&doc), Body::Plain(&plain)] {
                let input = AnalysisInput::prepare(mail, body, None);
                assert_eq!(input.visible, "Now");
                assert_eq!(input.history, format!("{marker}\nEarlier"));
            }
        }
    }
    #[test]
    fn nested_separator_keeps_following_reply_visible() {
        let mail = &demo::accounts()[0].messages[0];
        let doc = html::convert(
            "<blockquote>-----Original Message-----</blockquote><p>Current</p>",
            Language::En,
        );
        let input = AnalysisInput::prepare(mail, Body::Document(&doc), None);
        assert_eq!(input.visible, "Current");
        assert_eq!(input.history, "-----Original Message-----");
    }
    #[test]
    fn multilingual_plain_and_damaged_fallback_keep_unknowns_and_tail() {
        let mail = &demo::accounts()[0].messages[0];
        let input = AnalysisInput::prepare(mail, Body::Plain("Schůzka\n> Earlier\nOdpoveď"), None);
        assert_eq!(input.visible, "Schůzka\nOdpoveď");
        assert_eq!(input.history, "> Earlier");
        let long = format!("begin{}závěr", "ľšč🚦".repeat(MAX_TEXT / 8));
        let input = AnalysisInput::prepare(mail, Body::Fallback(&long), None);
        assert!(input.truncated && input.incomplete && input.hidden.is_none());
        assert!(input.visible.starts_with("begin") && input.visible.ends_with("závěr"));
        let mut broken = html::convert("<div><b>Nedokončeno<table><tr><td>riadok", Language::Cs);
        assert!(html::validate(&mut broken));
        assert!(
            AnalysisInput::prepare(mail, Body::Document(&broken), None)
                .visible
                .contains("riadok")
        );
    }
}
