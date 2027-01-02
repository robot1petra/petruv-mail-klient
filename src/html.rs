//! Native document model. Live input is converted in the restricted worker.
#![forbid(unsafe_code)]
#[cfg(any(windows, test))]
pub(crate) mod domains;
pub(crate) mod image_space;
#[cfg(any(windows, test))]
pub(crate) mod safety;
use crate::language::Language;
use scraper::{ElementRef as Element, Html, Node};
use serde::{Deserialize, Serialize};

pub const PLAN_FIXTURE: usize = 7;
pub const FIXTURES: [(&str, &str); 12] = [
    (
        "Jarní ateliér",
        include_str!("../fixtures/html/01-newsletter.html"),
    ),
    (
        "FV-2026-041",
        include_str!("../fixtures/html/02-invoice.html"),
    ),
    (
        "Tyrkysová obálka",
        include_str!("../fixtures/html/03-thread.html"),
    ),
    (
        "Schůzka u mapy",
        include_str!("../fixtures/html/04-meeting.html"),
    ),
    (
        "Cvičná zpráva Kapradina",
        include_str!("../fixtures/html/05-risk.html"),
    ),
    (
        "Łódź a přátelé",
        include_str!("../fixtures/html/06-malformed.html"),
    ),
    (
        "Noční čítárna",
        include_str!("../fixtures/html/07-dark.html"),
    ),
    (
        "Galerie na cestách",
        include_str!("../fixtures/html/08-plans.html"),
    ),
    (
        "Kontrola oznámení",
        include_str!("../fixtures/safety/notice.html"),
    ),
    ("Oddělení", include_str!("../fixtures/safety/edge.html")),
    ("Rok", include_str!("../fixtures/safety/size.html")),
    (
        "Plakáty na výstavu",
        include_str!("../fixtures/html/12-images.html"),
    ),
];
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
    pub across: usize,
    pub down: usize,
    pub header: bool,
    pub content: Vec<Block>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub label: String,
    // Only the parent process can mint reviewable destinations.
    #[serde(skip)]
    pub reviews: Vec<Review>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Review {
    pub label: String,
    pub address: String,
}
impl std::fmt::Debug for Review {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Review([redacted])")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Inspection {
        fields: crate::inspection::SensitiveFields,
        entries: Vec<crate::inspection::Finding>,
        incomplete: bool,
    },
    Paragraph {
        runs: Vec<Run>,
        quote: usize,
        heading: bool,
        centered: bool,
        large: bool,
        emphasis: bool,
        small: bool,
        footer_note: bool,
        secondary: bool,
        compact_heading: bool,
        sole_link: bool,
        #[serde(skip)]
        action: Option<Review>,
        #[serde(skip)]
        link_row: Vec<Review>,
    },
    Table {
        rows: usize,
        cols: usize,
        cells: Vec<Cell>,
    },
    Link(Link),
    Placeholder {
        label: String,
        image: bool,
        space: Option<(u16, u16)>,
        cid: Option<String>,
        logo: bool,
    },
    Rule,
}

use crate::inspection::Spacing;

#[derive(Clone, Copy, Default)]
struct Style {
    heading_tag: bool,
    title_tag: bool,
    bold: bool,
    heavy_face: bool,
    italic: bool,
    heading: bool,
    centered: bool,
    large: bool,
    emphasis: bool,
    small: bool,
    secondary: bool,
    compact_heading: bool,
    quote: usize,
    spacing: Spacing,
    depth: usize,
    list: usize,
}
#[derive(Default)]
struct Joins {
    candidates: std::collections::HashMap<usize, usize>,
    confirmed: std::cell::RefCell<std::collections::HashSet<usize>>,
}
struct Builder {
    marker_only: bool,
    link_label: Option<String>,
    link_image_label: Option<String>,
    joins: std::rc::Rc<Joins>,
    pending_joins: Vec<(usize, usize)>,
    boundary: usize,
    suppression: std::rc::Rc<std::collections::HashSet<usize>>,
    typography: std::rc::Rc<std::collections::HashMap<usize, crate::inspection::Typography>>,
    l: Language,
    blocks: Vec<Block>,
    pending_links: Vec<Link>,
    runs: Vec<Run>,
    quote: usize,
    heading: bool,
    centered: bool,
    large: bool,
    emphasis: bool,
    small: bool,
    secondary: bool,
    compact_heading: bool,
    space: bool,
}
fn visible_text(s: &str) -> String {
    crate::inspection::mark(s)
}
fn name(el: Element<'_>) -> &str {
    el.value().name()
}
fn list_marker(n: i64, kind: Option<&str>) -> String {
    let mut label = String::new();
    match kind {
        Some("a" | "A") if n > 0 => {
            let mut k = n;
            while k > 0 {
                k -= 1;
                label.insert(0, char::from(b'A' + (k % 26) as u8));
                k /= 26;
            }
        }
        Some("i" | "I") if (1..=3999).contains(&n) => {
            let mut k = n;
            for (v, part) in [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ] {
                while k >= v {
                    label.push_str(part);
                    k -= v;
                }
            }
        }
        _ => return format!("{n}."),
    }
    if matches!(kind, Some("a" | "i")) {
        label.make_ascii_lowercase();
    }
    label.push('.');
    label
}
pub(crate) fn valid_cid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value
            .bytes()
            .all(|b| b.is_ascii_graphic() && !b"<>/\\?#".contains(&b))
}
fn parse_cid(raw: &str) -> Option<String> {
    if raw.len() > 1536 {
        return None;
    }
    let mut out = Vec::new();
    let mut bytes = raw.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let a = char::from(bytes.next()?).to_digit(16)?;
            let z = char::from(bytes.next()?).to_digit(16)?;
            out.push((16 * a + z) as u8);
        } else {
            out.push(b);
        }
    }
    let value = String::from_utf8(out).ok()?;
    valid_cid(&value).then_some(value)
}
fn hidden(el: Element<'_>) -> bool {
    // Styles have already been resolved by inspection, including !important.
    el.attr("hidden").is_some()
}
impl Builder {
    // Read only inert text in an embedded label. Don't dispatch nested
    // elements to the normal link, image or paragraph builders.
    fn embedded_label(&self, el: Element<'_>) -> String {
        let mut label = String::new();
        for node in el.descendants() {
            let Some(t) = node.value().as_text() else {
                continue;
            };
            if self.suppression.contains(&std::ptr::from_ref(t).addr()) {
                continue;
            }
            let mut allowed = false;
            for ancestor in node.ancestors().filter_map(Element::wrap).take(80) {
                if hidden(ancestor) || self.suppression.contains(&crate::inspection::key(ancestor))
                {
                    break;
                }
                if ancestor == el {
                    allowed = true;
                    break;
                }
                if !matches!(name(ancestor), "tspan" | "textPath" | "a") {
                    break;
                }
            }
            if allowed {
                label.push_str(&visible_text(t));
            } else if !label.is_empty() && !label.ends_with(' ') {
                label.push(' ');
            }
        }
        label.trim().to_owned()
    }
    fn new(l: Language) -> Self {
        Self {
            l,
            joins: Default::default(),
            pending_joins: Vec::new(),
            boundary: 0,
            suppression: Default::default(),
            typography: Default::default(),
            blocks: vec![],
            pending_links: vec![],
            link_label: None,
            link_image_label: None,
            runs: vec![],
            quote: 0,
            heading: false,
            centered: false,
            large: false,
            emphasis: false,
            small: false,
            secondary: false,
            compact_heading: false,
            space: false,
            marker_only: false,
        }
    }
    // Inspect only adjacent runs inside one paragraph and one link scope.
    // Collapse the joined word into one run so native shaping and the second
    // validation pass both receive the complete sequence.
    fn finish_joins(&mut self) {
        if !self.pending_joins.is_empty() {
            let mut end = self.runs.len();
            while let Some((at, _)) = self.pending_joins.last().copied() {
                let mut start = at;
                let mut stop = at + 1;
                let edge = |i: usize| {
                    self.runs[i].text.starts_with(crate::inspection::join_edge)
                        || self.runs[i - 1]
                            .text
                            .ends_with(crate::inspection::join_edge)
                };
                while start > self.boundary && edge(start) {
                    start -= 1
                }
                while stop < end && edge(stop) {
                    stop += 1
                }
                let joined = self.runs[start..stop]
                    .iter()
                    .map(|r| r.text.as_str())
                    .collect::<String>();
                let valid =
                    stop - start > 1 && joined.len() <= 65536 && visible_text(&joined) == joined;
                while let Some(&(i, index)) = self.pending_joins.last() {
                    if i < start {
                        break;
                    }
                    self.pending_joins.pop();
                    if valid {
                        self.joins.confirmed.borrow_mut().insert(index);
                    } else {
                        self.runs[i].text = visible_text(&self.runs[i].text);
                    }
                }
                if valid {
                    let first = &self.runs[start];
                    let last = &self.runs[stop - 1];
                    let from = first.text.rfind(char::is_whitespace).map_or(0, |i| {
                        i + first.text[i..].chars().next().unwrap().len_utf8()
                    });
                    let to = joined.len() - last.text.len()
                        + last
                            .text
                            .find(char::is_whitespace)
                            .unwrap_or(last.text.len());
                    let mut replacement = Vec::with_capacity(3);
                    if from > 0 {
                        replacement.push(Run {
                            text: joined[..from].to_owned(),
                            bold: first.bold,
                            italic: first.italic,
                        });
                    }
                    replacement.push(Run {
                        text: joined[from..to].to_owned(),
                        bold: first.bold,
                        italic: first.italic,
                    });
                    if to < joined.len() {
                        replacement.push(Run {
                            text: joined[to..].to_owned(),
                            bold: last.bold,
                            italic: last.italic,
                        });
                    }
                    self.runs.splice(start..stop, replacement);
                }
                end = start;
            }
        }
        self.boundary = self.runs.len();
    }
    fn flush(&mut self) {
        self.marker_only = false;
        self.finish_joins();
        self.boundary = 0;
        if !self.runs.is_empty() {
            self.blocks.push(Block::Paragraph {
                runs: std::mem::take(&mut self.runs),
                quote: self.quote,
                heading: self.heading,
                centered: self.centered,
                large: self.large,
                emphasis: self.emphasis,
                small: self.small,
                footer_note: false,
                secondary: self.secondary,
                compact_heading: self.compact_heading,
                sole_link: self.pending_links.len() == 1,
                action: None,
                link_row: Vec::new(),
            });
        }
        // Preserve the rest of the sentence, including punctuation after an anchor.
        self.blocks
            .extend(self.pending_links.drain(..).map(Block::Link));
        self.space = false;
    }
    fn push(&mut self, b: Block) {
        self.flush();
        self.blocks.push(b);
    }
    fn add(&mut self, raw: &str, s: Style) {
        self.append(&visible_text(raw), s);
    }
    fn append(&mut self, raw: &str, s: Style) {
        let mut value = String::new();
        for c in raw.chars() {
            if c == '\n' && s.spacing != Spacing::Collapse {
                self.space = false;
                value.push('\n');
                continue;
            }
            if s.spacing != Spacing::Preserve && c.is_ascii_whitespace() {
                self.space = true;
                continue;
            }
            if self.space
                && if value.is_empty() {
                    self.runs.last().is_some_and(|r| !r.text.ends_with('\n'))
                } else {
                    !value.ends_with('\n')
                }
            {
                value.push(' ');
            }
            value.push(c);
            self.space = false;
        }
        // A text node containing only a non-breaking space may be the
        // separator between two formatted parts of an amount or a name.
        let separator = !self.runs.is_empty() && value.contains(['\u{a0}', '\u{202f}']);
        if value.is_empty()
            || (s.spacing == Spacing::Collapse && !separator && value.trim().is_empty())
        {
            return;
        }
        if let Some(label) = &mut self.link_label
            && label.len() < 1024
        {
            label.extend(value.chars().take(256));
        }
        self.marker_only = false;
        self.quote = s.quote;
        self.heading = s.heading;
        self.centered = s.centered;
        self.large = s.large;
        if self.runs.is_empty() {
            self.small = s.small;
            self.secondary = s.secondary;
            self.compact_heading = s.compact_heading;
        } else {
            self.small &= s.small;
            self.secondary &= s.secondary;
        }
        self.emphasis = s.emphasis;
        self.runs.push(Run {
            text: value,
            bold: s.bold || s.heavy_face || s.heading,
            italic: s.italic,
        });
    }
    fn note(&mut self, label: &str, alt: &str, logo: Option<bool>) {
        let label = if alt.is_empty() {
            label.to_string()
        } else {
            format!("{label} · {alt}")
        };
        self.push(Block::Placeholder {
            label,
            image: logo.is_some(),
            space: None,
            cid: None,
            logo: logo.unwrap_or(false),
        });
    }
    fn children(&mut self, el: Element<'_>, s: Style) {
        let ordered = name(el) == "ol";
        let reversed = ordered && el.attr("reversed").is_some();
        let visible_item = |node: Element<'_>| {
            name(node) == "li"
                && !hidden(node)
                && !self.suppression.contains(&crate::inspection::key(node))
        };
        let ordinal = |v: &str| v.trim().parse::<i32>().ok().map(i64::from);
        let mut number = el.attr("start").and_then(ordinal).unwrap_or_else(|| {
            if reversed {
                el.child_elements().filter(|n| visible_item(*n)).count() as i64
            } else {
                1
            }
        });
        let mut blank_after = None;
        for child in el.children() {
            if let Node::Text(t) = child.value() {
                let address = std::ptr::from_ref(t).addr();
                if self.suppression.contains(&address) {
                    self.note(self.l.pick("Skrytý obsah", "Hidden content"), "", None);
                } else if let Some(&index) = self.joins.candidates.get(&address) {
                    self.pending_joins.push((self.runs.len(), index));
                    self.append(t, s);
                } else {
                    self.add(t, s);
                }
            } else if let Some(node) = Element::wrap(child) {
                if name(node) == "li"
                    && !hidden(node)
                    && !self.suppression.contains(&crate::inspection::key(node))
                {
                    self.flush();
                    let prefix = if ordered {
                        number = node.attr("value").and_then(ordinal).unwrap_or(number);
                        list_marker(number, node.attr("type").or_else(|| el.attr("type")))
                    } else {
                        "•".into()
                    };
                    self.add(
                        &format!("{}{prefix} ", "\u{2003}".repeat(s.list.saturating_sub(1))),
                        s,
                    );
                    self.marker_only = true;
                    number += if reversed { -1 } else { 1 };
                }
                let before = self.blocks.len();
                self.element(node, s);
                // Word exports a blank line as a paragraph with a non-breaking
                // space, often followed by an empty o:p. Only preserve it
                // between adjacent selectable paragraphs in this container.
                if name(node) == "p"
                    && before > 0
                    && self.blocks.len() == before
                    && !hidden(node)
                    && !self.suppression.contains(&crate::inspection::key(node))
                    && node.children().any(|n| {
                        n.value().as_text().is_some_and(|t| {
                            t.contains('\u{a0}')
                                && t.trim().is_empty()
                                && !self.suppression.contains(&std::ptr::from_ref(t).addr())
                        })
                    })
                {
                    blank_after = Some(before);
                } else if blank_after.take() == Some(before)
                    && name(node) == "p"
                    && self.blocks.len() > before
                    && reading_group(&self.blocks[before - 1..=before]) == 2
                    && let Block::Paragraph { runs, .. } = &mut self.blocks[before - 1]
                    && let Some(last) = runs.last_mut()
                    && !last.text.ends_with('\n')
                {
                    last.text.push('\n');
                }
            }
        }
    }
    fn typography_for(&self, el: Element<'_>, mut s: Style) -> Style {
        use crate::inspection::TextSize;
        let tag = name(el);
        let hints = self
            .typography
            .get(&crate::inspection::key(el))
            .copied()
            .unwrap_or_default();
        s.bold = hints
            .bold
            .unwrap_or(s.bold || matches!(tag, "b" | "strong") || table_header(el));
        s.italic = hints
            .italic
            .unwrap_or(s.italic || matches!(tag, "i" | "em" | "cite"));
        if let Some(centered) = hints.centered {
            s.centered = centered;
        } else if let Some(align) = el.attr("align").filter(|v| !v.trim().is_empty()) {
            s.centered = align.trim().eq_ignore_ascii_case("center");
        } else if tag == "center" {
            s.centered = true;
        }
        if let Some(size) = hints.size {
            s.small = size == TextSize::Small;
            s.compact_heading = size == TextSize::Compact;
            s.large = size == TextSize::Large;
            s.heading = matches!(
                size,
                TextSize::Compact | TextSize::Heading | TextSize::Large
            );
        } else if matches!(tag, "footer" | "small") {
            s.small = true;
        }
        s.heavy_face = hints.heavy_face.unwrap_or(s.heavy_face);
        s.spacing = match hints.spacing {
            Some(Spacing::Inherit) => s.spacing,
            Some(mode) => mode,
            None if tag == "pre" => Spacing::Preserve,
            None => s.spacing,
        };
        s.secondary |= tag == "a" && hints.underline;
        s.emphasis |= hints.emphasis
            && (tag == "a"
                || (tag == "td"
                    && el.child_elements().any(|e| name(e) == "a")
                    && el.text().map(str::len).sum::<usize>() < 110));
        s.title_tag |= tag == "h1";
        s.heading_tag |= matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
        s.large |= s.title_tag;
        s.heading |= s.heading_tag;
        s
    }
    fn element(&mut self, el: Element<'_>, mut s: Style) {
        let l = self.l;
        let tag = name(el);
        if matches!(
            tag,
            "head" | "script" | "style" | "template" | "meta" | "link" | "base" | "title"
        ) {
            return;
        }
        if hidden(el) || self.suppression.contains(&crate::inspection::key(el)) {
            self.note(l.pick("Skrytý obsah", "Hidden content"), "", None);
            return;
        }
        if s.depth >= 80 {
            self.note(
                l.pick("Příliš hluboké vnoření", "Nesting limit reached"),
                "",
                None,
            );
            return;
        }
        s.depth += 1;
        s = self.typography_for(el, s);
        if tag == "blockquote" {
            s.quote += 1;
        }
        if matches!(tag, "ul" | "ol") {
            s.list += 1
        }
        let block = matches!(
            tag,
            "div"
                | "p"
                | "main"
                | "blockquote"
                | "section"
                | "article"
                | "header"
                | "footer"
                | "address"
                | "pre"
                | "ul"
                | "ol"
                | "dt"
                | "dd"
                | "option"
                | "select"
                | "button"
                | "textarea"
                | "form"
                | "td"
                | "th"
                | "tr"
                | "table"
                | "caption"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "figure"
                | "figcaption"
                | "center"
        );
        // Keep a leading paragraph of a list item on the marker's line.
        if block && !(self.marker_only && matches!(tag, "p" | "div")) {
            self.flush()
        }
        let alt = crate::inspection::caption(el)
            .map(visible_text)
            .unwrap_or_default();
        match tag {
            "br" => {
                self.add(
                    "\n",
                    Style {
                        spacing: Spacing::Preserve,
                        ..s
                    },
                );
            }
            "hr" => self.push(Block::Rule),
            "img" => {
                let src = el.attr("src").unwrap_or("").trim();
                let logo = src == "cid:logo";
                let inline = src.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("cid:"));
                let remote = src.starts_with("//")
                    || ["https://", "http://"].iter().any(|prefix| {
                        src.get(..prefix.len())
                            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
                    });
                let label = if logo {
                    l.pick("Vložený obrázek", "Inline image")
                } else if inline {
                    l.pick("Vložený obrázek není dostupný", "Inline image unavailable")
                } else if remote {
                    l.pick("Externí obrázek zablokován", "External image blocked")
                } else {
                    l.pick("Obrázek nelze bezpečně zobrazit", "Image unavailable")
                };
                // Use only the description actually shown in a visible placeholder.
                // Never derive a label from the image URL or a suppressed child.
                if self.link_label.is_some()
                    && self.link_image_label.is_none()
                    && !alt.trim().is_empty()
                {
                    self.link_image_label = Some(alt.trim().to_owned());
                }
                self.note(label, &alt, Some(logo));
                if inline
                    && let Some(id) = parse_cid(&src[4..])
                    && let Some(Block::Placeholder { cid, .. }) = self.blocks.last_mut()
                {
                    *cid = Some(id);
                }
                if remote && let Some(Block::Placeholder { space, .. }) = self.blocks.last_mut() {
                    *space = self
                        .typography
                        .get(&crate::inspection::key(el))
                        .and_then(|hint| hint.image_space);
                }
            }
            "a" => {
                self.finish_joins();
                let previous = self.link_label.replace(String::new());
                let previous_image = self.link_image_label.take();
                self.children(el, s);
                self.finish_joins();
                let label = std::mem::replace(&mut self.link_label, previous).unwrap_or_default();
                let image_label = std::mem::replace(&mut self.link_image_label, previous_image);
                let label = if label.trim().is_empty() {
                    image_label.unwrap_or_default()
                } else {
                    visible_text(label.trim())
                };
                if let Some(href) = el.attr("href") {
                    let target = href.trim();
                    let scheme = target.split_once("://").map(|(s, _)| s).unwrap_or_default();
                    if scheme.eq_ignore_ascii_case("https")
                        || scheme.eq_ignore_ascii_case("http")
                        || target.starts_with("mailto:")
                    {
                        // Keep the author's visible text. Validation replaces the
                        // destination with a host, so it cannot stand in for a label.
                        self.pending_links.push(Link {
                            target: target.to_owned(),
                            label,
                            reviews: Vec::new(),
                        });
                    } else {
                        self.note(l.pick("Odkaz zablokován", "Link blocked"), &alt, None);
                    }
                }
            }
            "table" if paired_columns(el) || data_table(el, &self.suppression) => {
                if let Some(table) = self.table(el, s) {
                    self.push(table)
                } else {
                    self.children(el, s)
                }
            }
            "form" | "button" | "select" | "textarea" | "input" => {
                let kind = if tag == "input" {
                    el.attr("type").unwrap_or_default()
                } else {
                    ""
                };
                if kind.eq_ignore_ascii_case("hidden") {
                    return;
                }
                // Only these input types display their value as a caption.
                // Never read values from credentials, ordinary fields or hidden inputs.
                let captioned = ["submit", "reset", "button"]
                    .iter()
                    .any(|t| kind.eq_ignore_ascii_case(t));
                let label = if tag == "form" {
                    l.pick(
                        "Formulář je neaktivní, aby nemohl odeslat vaše údaje.",
                        "Form disabled to prevent sending your data.",
                    )
                } else if tag == "button" || captioned || kind.eq_ignore_ascii_case("image") {
                    l.pick(
                        "Neaktivní tlačítko, akce ve zprávách jsou blokované",
                        "Disabled button, message actions are blocked",
                    )
                } else {
                    l.pick(
                        "Neaktivní pole, zadávání údajů ve zprávách je blokované",
                        "Disabled field, data entry in messages is blocked",
                    )
                };
                self.note(label, &alt, None);
                self.children(el, s);
            }
            "iframe" | "object" | "embed" | "svg" | "audio" | "video" | "canvas" | "math" => {
                let title = if alt.is_empty() {
                    el.child_elements()
                        .find(|e| name(*e) == "title")
                        .map(|e| self.embedded_label(e))
                        .unwrap_or_default()
                } else {
                    alt
                };
                let reason = match tag {
                    "iframe" => l.pick("Vložený rámec je neaktivní. Cizí stránka se kvůli ochraně soukromí nenačte.", "Embedded frame disabled. External pages are not loaded to protect your privacy."),
                    "video" => l.pick("Video je neaktivní. Přehrávač ani externí obsah se z bezpečnostních důvodů nenačtou.", "Video disabled. The player and remote media are blocked for safety."),
                    "audio" => l.pick("Zvuk je neaktivní. Vzdálená média se nenačítají.", "Audio disabled. Remote media are blocked."),
                    "svg" => l.pick("Grafika SVG je neaktivní, protože může obsahovat skripty nebo vzdálené odkazy.", "SVG disabled because it may contain scripts or remote references."),
                    _ => l.pick("Vložený obsah je z bezpečnostních důvodů neaktivní.", "Embedded content disabled for safety.")
                };
                self.note(reason, &title, None);
                if tag == "svg" {
                    let omitted = self.suppression.clone();
                    for label in el.descendent_elements().filter(|e| {
                        matches!(name(*e), "text" | "desc")
                            && !hidden(*e)
                            && !omitted.contains(&crate::inspection::key(*e))
                    }) {
                        let description = self.embedded_label(label);
                        if !description.is_empty() {
                            self.note(l.pick("Popisek SVG", "SVG label"), &description, None);
                        }
                    }
                }
                if matches!(tag, "iframe" | "video" | "audio" | "object" | "canvas") {
                    self.children(el, s);
                }
            }
            _ => self.children(el, s),
        }
        if block || tag == "li" {
            self.flush()
        }
    }
    fn table(&mut self, el: Element<'_>, s: Style) -> Option<Block> {
        let mut rows = vec![];
        let mut captions = vec![];
        let omitted = self.suppression.clone();
        for child in el
            .child_elements()
            .filter(|e| !hidden(*e) && !omitted.contains(&crate::inspection::key(*e)))
        {
            match name(child) {
                "caption" => captions.push(child),
                "tr" => rows.push(child),
                "thead" | "tbody" | "tfoot" => {
                    rows.extend(child.child_elements().filter(|e| name(*e) == "tr"))
                }
                _ => {}
            }
        }
        if rows.len() > 60 || rows.is_empty() {
            return None;
        }
        // A hidden row consumes a source rowspan but has no native grid slot.
        let visible =
            |tr: &Element<'_>| !hidden(*tr) && !omitted.contains(&crate::inspection::key(*tr));
        let mut busy = [0usize; 12];
        let mut cells = vec![];
        let mut cols = 0;
        let mut row = 0;
        for (source_row, tr) in rows.iter().enumerate() {
            if !visible(tr) {
                continue;
            }
            let group = tr
                .parent()
                .and_then(Element::wrap)
                .filter(|e| matches!(name(*e), "thead" | "tbody" | "tfoot"));
            let row_style =
                self.typography_for(*tr, group.map_or(s, |g| self.typography_for(g, s)));
            let mut col = 0;
            for td in tr.child_elements().filter(|e| {
                matches!(name(*e), "td" | "th")
                    && !hidden(*e)
                    && !omitted.contains(&crate::inspection::key(*e))
            }) {
                while col < busy.len() && busy[col] > row {
                    col += 1;
                }
                let span = |key| {
                    td.attr(key)
                        .and_then(|n| n.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                };
                let across = span("colspan").max(1);
                // Zero reaches the end of this row group, never the next tbody.
                let limit = match span("rowspan") {
                    0 => rows.len(),
                    n => n,
                };
                let down = rows[source_row..]
                    .iter()
                    .take(limit)
                    .take_while(|r| r.parent() == tr.parent())
                    .filter(|r| visible(r))
                    .count();
                if across > busy.len() - col || busy[col..col + across].iter().any(|n| *n > row) {
                    return None;
                }
                busy[col..col + across].fill(row + down);
                let mut builder = Self::new(self.l);
                builder.suppression = self.suppression.clone();
                builder.typography = self.typography.clone();
                builder.joins = self.joins.clone();
                builder.element(td, row_style);
                builder.flush();
                cells.push(Cell {
                    row,
                    col,
                    across,
                    down,
                    header: table_header(td),
                    content: builder.blocks,
                });
                col += across;
                cols = cols.max(col);
            }
            row += 1;
        }
        if cols == 0 {
            return None;
        }
        // A rejected grid falls back to normal traversal, including its captions.
        for caption in captions {
            self.children(
                caption,
                self.typography_for(caption, Style { bold: true, ..s }),
            );
            self.flush();
        }
        Some(Block::Table {
            rows: row,
            cols,
            cells,
        })
    }
}
pub fn document(index: usize, l: Language) -> Vec<Block> {
    let Some((_, input)) = FIXTURES.get(index) else {
        return vec![];
    };
    #[cfg(any(windows, test))]
    {
        // Exercise the same parent-side validation and layout as isolated mail.
        let mut blocks = convert(input, l);
        if validate(&mut blocks) {
            // Only compiled fixtures can access the bundled demonstration logo.
            // The live validator must keep clearing this flag on worker output.
            for block in &mut blocks {
                if let Block::Placeholder {
                    logo,
                    cid: Some(id),
                    ..
                } = block
                    && id == "logo"
                {
                    *logo = true;
                }
            }
            newsletter(blocks, l)
        } else {
            Vec::new()
        }
    }
    #[cfg(not(any(windows, test)))]
    convert(input, l)
}
fn has_role(el: Element<'_>, roles: &[&str]) -> bool {
    el.attr("role")
        .and_then(|s| s.split_ascii_whitespace().next())
        .is_some_and(|role| roles.iter().any(|r| role.eq_ignore_ascii_case(r)))
}

fn table_header(el: Element<'_>) -> bool {
    name(el) == "th" || (name(el) == "td" && has_role(el, &["columnheader", "rowheader"]))
}

fn data_table(el: Element<'_>, omitted: &std::collections::HashSet<usize>) -> bool {
    if has_role(el, &["presentation", "none"]) {
        return false;
    }
    if has_role(el, &["table", "grid", "treegrid"]) {
        return true;
    }
    // Older mail exports often use only td and a nonzero border. Don't
    // turn a single framed layout cell or a nested newsletter into a grid.
    let bordered = el
        .attr("border")
        .is_some_and(|v| v.trim().parse::<u32>().is_ok_and(|n| n > 0));
    let mut multi = 0;
    for node in el.descendent_elements() {
        if hidden(node) || omitted.contains(&crate::inspection::key(node)) {
            continue;
        }
        if !(table_header(node) || name(node) == "caption" || (bordered && name(node) == "tr")) {
            continue;
        }
        if node
            .ancestors()
            .filter_map(Element::wrap)
            .find(|a| name(*a) == "table")
            != Some(el)
        {
            continue;
        }
        if name(node) != "tr" {
            return true;
        }
        if node
            .child_elements()
            .filter(|c| {
                name(*c) == "td" && !hidden(*c) && !omitted.contains(&crate::inspection::key(*c))
            })
            .nth(1)
            .is_some()
        {
            multi += 1;
            if multi >= 2 {
                return true;
            }
        }
    }
    false
}
fn paired_columns(el: Element<'_>) -> bool {
    let mut rows = el
        .child_elements()
        .filter(|e| name(*e) == "tbody")
        .flat_map(|e| e.child_elements());
    let Some(row) = rows.next() else { return false };
    if rows.next().is_some() || name(row) != "tr" {
        return false;
    }
    let mut cells = row.child_elements().filter(|e| !hidden(*e));
    let readable = |cell: Element<'_>| {
        name(cell) == "td" && cell.text().map(|t| t.trim().chars().count()).sum::<usize>() >= 36
    };
    cells.next().is_some_and(readable)
        && cells.next().is_some_and(readable)
        && cells.next().is_none()
}
pub(crate) fn convert(input: &str, l: Language) -> Vec<Block> {
    let mut b = Builder::new(l);
    if input.len() > 5 * 1024 * 1024 {
        b.note(
            l.pick("Zpráva je příliš velká", "Message too large"),
            "",
            None,
        );
    } else {
        let html = Html::parse_document(input);
        let mut findings = crate::inspection::inspect(&html, l);
        b.joins = std::rc::Rc::new(Joins {
            candidates: findings.joins,
            ..Default::default()
        });
        b.suppression = std::rc::Rc::new(findings.suppressed);
        b.typography = std::rc::Rc::new(findings.typography);
        b.element(html.root_element(), Style::default());
        b.flush();
        let incomplete=findings.incomplete || b.blocks.iter().any(|b|matches!(b,Block::Placeholder{label,..} if label==l.pick("Příliš hluboké vnoření","Nesting limit reached")));
        let confirmed = b.joins.confirmed.borrow();
        let mut i = 0;
        findings.entries.retain(|_| {
            let keep = !confirmed.contains(&i);
            i += 1;
            keep
        });
        if incomplete || !findings.entries.is_empty() || findings.fields != Default::default() {
            b.blocks.push(Block::Inspection {
                fields: findings.fields,
                entries: findings.entries,
                incomplete,
            });
        }
    }
    b.blocks
}
/// Recheck even successfully decoded IPC. Keep the fixture-only image action
/// and raw tracking URLs out of plain text, previews and citations.
#[cfg(any(windows, test))]
pub(crate) fn validate(blocks: &mut [Block]) -> bool {
    fn check(blocks: &mut [Block], depth: usize, remaining: &mut usize) -> bool {
        if depth > 4 || blocks.len() > *remaining {
            return false;
        }
        *remaining -= blocks.len();
        let mut large_images = 0;
        for b in blocks.iter_mut() {
            match b {
                Block::Paragraph { runs, quote, .. } => {
                    if *quote > 48 || runs.len() > *remaining || runs.is_empty() {
                        return false;
                    }
                    *remaining -= runs.len();
                    for r in runs {
                        if r.text.len() > 65536 {
                            return false;
                        }
                        r.text = visible_text(&r.text);
                    }
                }
                Block::Table { rows, cols, cells } => {
                    if !(1..=60).contains(rows)
                        || !(1..=12).contains(cols)
                        || cells.len() > *remaining
                    {
                        return false;
                    }
                    *remaining -= cells.len();
                    let mut used = vec![false; *rows * *cols];
                    for c in cells {
                        if c.row >= *rows
                            || c.col >= *cols
                            || c.down == 0
                            || c.across == 0
                            || c.down > *rows - c.row
                            || c.across > *cols - c.col
                        {
                            return false;
                        }
                        for y in c.row..c.row + c.down {
                            for x in c.col..c.col + c.across {
                                if std::mem::replace(&mut used[y * *cols + x], true) {
                                    return false;
                                }
                            }
                        }
                        if !check(&mut c.content, depth + 1, remaining) {
                            return false;
                        }
                    }
                }
                Block::Placeholder {
                    label,
                    logo,
                    image,
                    space,
                    cid,
                } => {
                    if let Some(id) = cid
                        && (!*image || space.is_some() || !valid_cid(id))
                    {
                        return false;
                    }
                    if let Some(size) = *space {
                        if !*image
                            || *logo
                            || depth != 0
                            || !image_space::allowed(size)
                            || large_images >= 5
                        {
                            *space = None;
                        } else {
                            large_images += 1;
                        }
                    }
                    if label.len() > 2048 {
                        return false;
                    }
                    *label = visible_text(label);
                    *logo = false;
                }
                Block::Link(link) => {
                    link.reviews.clear();
                    if link.label.len() > 16384 {
                        return false;
                    }
                    let label = visible_text(&std::mem::take(&mut link.label));
                    if let Some(address) = domains::https(&link.target) {
                        link.reviews.push(Review { label, address });
                    }
                    link.target = url::Url::parse(&link.target)
                        .ok()
                        .filter(|url| {
                            matches!(url.scheme(), "http" | "https")
                                && url.username().is_empty()
                                && url.password().is_none()
                        })
                        .and_then(|url| url.host_str().map(str::to_owned))
                        .unwrap_or_else(|| "—".to_string());
                }
                Block::Inspection { entries, .. } => {
                    if depth != 0 || entries.len() > 128 || entries.len() > *remaining {
                        return false;
                    }
                    *remaining -= entries.len();
                    for entry in entries {
                        if entry.reason.len() > 256
                            || entry.text.len() > 65536
                            || entry.position > 40001
                        {
                            return false;
                        }
                        entry.reason = visible_text(&entry.reason);
                        entry.text = visible_text(&entry.text);
                    }
                }
                Block::Rule => {}
            }
        }
        // Bind before grouping hosts or moving offer cards. Never guess from a
        // repeated caption or let the worker supply a reviewable address.
        let mut following = Vec::new();
        for block in blocks.iter_mut().rev() {
            if let Block::Link(link) = block {
                following.push(link.reviews.first());
                continue;
            }
            if let Block::Paragraph {
                action,
                link_row,
                sole_link,
                emphasis,
                runs,
                quote,
                heading,
                ..
            } = block
            {
                *action = None;
                link_row.clear();
                if *sole_link
                    && *quote == 0
                    && !*heading
                    && let Some(Some(choice)) = following.last().copied()
                    && !choice.label.is_empty()
                    && choice.label.len() <= 512
                    && runs
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<String>()
                        .trim()
                        == choice.label
                {
                    *action = Some(choice.clone());
                } else if !*sole_link
                    && *quote == 0
                    && !*heading
                    && (2..=4).contains(&following.len())
                {
                    // Bind only complete rows, in source order, before host grouping.
                    // Do not turn a mixed sentence or an unverified link into a button.
                    let text = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                    let mut rest = text.trim();
                    for (n, choice) in following.iter().rev().enumerate() {
                        let Some(choice) = *choice else { break };
                        if choice.label.is_empty()
                            || choice.label.chars().count() > 90
                            || choice.label.contains('\n')
                        {
                            break;
                        }
                        if n > 0 {
                            let Some(tail) = rest.trim_start().strip_prefix('·') else {
                                break;
                            };
                            rest = tail.trim_start();
                        }
                        let Some(tail) = rest.strip_prefix(&choice.label) else {
                            break;
                        };
                        rest = tail;
                        link_row.push(choice.clone());
                    }
                    if !rest.is_empty() || link_row.len() != following.len() {
                        link_row.clear();
                    }
                }
                // Sender styling alone must never create a button lookalike.
                *emphasis &= action.is_some();
            }
            following.clear();
        }
        true
    }
    let mut budget = 1200;
    !blocks.is_empty() && check(blocks, 0, &mut budget)
}

// A pair of otherwise unstyled three-line price cards can lose all
// weight changes in transit. Preserve every character, including line breaks.
#[cfg(any(windows, test))]
fn price_lines(block: &Block) -> Option<Vec<Run>> {
    let Block::Paragraph {
        runs,
        heading: false,
        emphasis: false,
        quote: 0,
        ..
    } = block
    else {
        return None;
    };
    if runs.iter().any(|r| r.bold || r.italic) {
        return None;
    }
    let text = runs.iter().map(|r| r.text.as_str()).collect::<String>();
    let mut lines = text.split_inclusive('\n');
    let (name, price, terms) = (lines.next()?, lines.next()?, lines.next()?);
    if lines.next().is_some() || name.trim().is_empty() || terms.trim().is_empty() {
        return None;
    }
    let amount = price.trim().split_once('/')?.0.trim();
    let number = amount
        .strip_prefix(['$', '€', '£', '¥'])
        .or_else(|| amount.strip_suffix("Kč"))?
        .trim();
    if !number.chars().any(|c| c.is_ascii_digit())
        || !number
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | ' ' | '\u{a0}'))
    {
        return None;
    }
    Some(
        [name, price, terms]
            .into_iter()
            .enumerate()
            .map(|(i, line)| Run {
                text: line.to_owned(),
                bold: i == 1,
                italic: false,
            })
            .collect(),
    )
}

/// Compact repeated decorations in validated live newsletters, retaining every
/// alternative description and the first occurrence of each inert destination.
#[cfg(any(windows, test))]
pub(crate) fn newsletter(blocks: Vec<Block>, l: Language) -> Vec<Block> {
    if blocks
        .iter()
        .filter(|b| matches!(b, Block::Paragraph { heading: true, .. }))
        .count()
        < 2
    {
        return blocks;
    }
    let mut result: Vec<Block> = Vec::new();
    let mut hosts = std::collections::HashMap::<String, usize>::new();
    let image = l.pick("Externí obrázek zablokován", "External image blocked");
    let hidden = l.pick("Skrytý obsah", "Hidden content");
    let mut align = true;
    for block in blocks {
        match block {
            Block::Link(host) => {
                if let Some(Block::Paragraph {
                    runs,
                    action: Some(_),
                    heading: false,
                    emphasis,
                    secondary,
                    small,
                    centered,
                    ..
                }) = result.last_mut()
                    && !*secondary
                    && !*small
                    && !runs.is_empty()
                    && runs.iter().all(|r| r.bold)
                    && runs.iter().map(|r| r.text.len()).sum::<usize>() <= 80
                {
                    *emphasis = true;
                    *centered = align;
                }
                if let Some(&index) = hosts.get(&host.target) {
                    if let Block::Link(existing) = &mut result[index] {
                        existing.reviews.extend(host.reviews);
                    }
                } else {
                    hosts.insert(host.target.clone(), result.len());
                    result.push(Block::Link(host))
                }
            }
            Block::Placeholder {
                label,
                logo: false,
                image: true,
                space: None,
                cid: None,
            } if label.starts_with(image) => {
                if let Some(Block::Placeholder {
                    label: last,
                    image: true,
                    space: None,
                    cid: None,
                    logo: false,
                }) = result.last_mut()
                    && last.starts_with(image)
                    && last.len() + label.len() < 2048
                {
                    let alt = label[image.len()..].trim_start_matches([' ', '·']);
                    if !alt.is_empty() {
                        last.push_str(" · ");
                        last.push_str(alt)
                    }
                } else {
                    result.push(Block::Placeholder {
                        label,
                        logo: false,
                        image: true,
                        space: None,
                        cid: None,
                    });
                }
            }
            Block::Placeholder { ref label, .. }
                if label == hidden
                    && matches!(result.last(),Some(Block::Placeholder{label,..}) if label==hidden) =>
                {}
            Block::Paragraph {
                heading: true,
                centered,
                ..
            } => {
                align = centered;
                result.push(block);
            }
            _ => result.push(block),
        }
    }
    // Some email generators use adjacent nested layout tables for two plans.
    // Rebuild only a matched pair of short, numeric headings with the same
    // suffix and identical body structure. Keep the footer outside the grid.
    let numeric = |b: &Block| -> Option<String> {
        let Block::Paragraph {
            runs,
            heading: true,
            centered: false,
            ..
        } = b
        else {
            return None;
        };
        let text = runs.iter().map(|r| r.text.as_str()).collect::<String>();
        let mut words = text.split_whitespace();
        words.next()?.parse::<u64>().ok()?;
        words.next()?;
        let suffix = words.collect::<Vec<_>>().join(" ");
        (!suffix.is_empty()).then_some(suffix)
    };
    let heads = result
        .iter()
        .enumerate()
        .filter_map(|(i, b)| numeric(b).map(|key| (i, key)))
        .collect::<Vec<_>>();
    if let [(left, key), (right, other)] = heads.as_slice()
        && key == other
    {
        let width = right - left;
        if (3..=10).contains(&width)
            && right + width <= result.len()
            && (1..width).all(|offset| {
                std::mem::discriminant(&result[left + offset])
                    == std::mem::discriminant(&result[right + offset])
            })
        {
            let mut pair = result.drain(*left..right + width).collect::<Vec<_>>();
            let second = pair.split_off(width);
            // In a matched plan pair, distinguish the primary action from
            // subsequent plain links. Never infer this from a product name.
            let mut plans = [pair, second];
            if let [Some(a), Some(b)] = [price_lines(&plans[0][1]), price_lines(&plans[1][1])] {
                for (plan, lines) in plans.iter_mut().zip([a, b]) {
                    if let Block::Paragraph { runs, .. } = &mut plan[1] {
                        *runs = lines;
                    }
                }
            }
            for plan in &mut plans {
                let mut primary = false;
                for item in plan {
                    if let Block::Paragraph {
                        heading,
                        large,
                        compact_heading,
                        emphasis,
                        secondary,
                        ..
                    } = item
                    {
                        if *heading && !*large {
                            *compact_heading = true;
                        }
                        if *emphasis {
                            if primary {
                                *secondary = true;
                                *emphasis = false;
                            }
                            primary = true;
                        }
                    }
                }
            }
            let cells = plans
                .into_iter()
                .enumerate()
                .map(|(col, content)| Cell {
                    row: 0,
                    col,
                    down: 1,
                    across: 1,
                    header: false,
                    content,
                })
                .collect();
            // A short legal paragraph followed by two small print lines is
            // outside the offers. Do not inherit centering from a layout table.
            normalize_footer(&mut result[*left..]);
            result.insert(
                *left,
                Block::Table {
                    rows: 1,
                    cols: 2,
                    cells,
                },
            );
        }
    }
    result
}

fn normalize_footer(tail: &mut [Block]) {
    let mut paragraphs = Vec::new();
    for (i, b) in tail.iter().enumerate() {
        match b {
            Block::Paragraph {
                small,
                heading: false,
                large: false,
                quote: 0,
                emphasis: false,
                ..
            } => paragraphs.push((i, *small)),
            Block::Paragraph { .. } | Block::Table { .. } => return,
            _ => {}
        }
    }
    let [(note, false), (privacy, true), (address, true)] = paragraphs.as_slice() else {
        return;
    };
    for i in [*note, *privacy, *address] {
        if let Block::Paragraph {
            centered,
            footer_note,
            ..
        } = &mut tail[i]
        {
            *centered = false;
            *footer_note = i == *note;
        }
    }
}

/// Consecutive plain paragraphs can share a native selection, but an
/// intervening warning, action, change of quote depth or table ends the run.
pub(crate) fn reading_group(blocks: &[Block]) -> usize {
    fn level(b: &Block) -> Option<usize> {
        match b {
            Block::Paragraph {
                quote,
                heading: false,
                centered: false,
                large: false,
                emphasis: false,
                small: false,
                footer_note: false,
                secondary: false,
                compact_heading: false,
                sole_link: false,
                action: None,
                link_row,
                ..
            } if link_row.is_empty() => Some(*quote),
            _ => None,
        }
    }
    let Some(depth) = blocks.first().and_then(level) else {
        return 0;
    };
    blocks
        .iter()
        .take_while(|b| level(b) == Some(depth))
        .count()
}

fn table_text(rows: usize, cols: usize, cells: &[Cell]) -> String {
    if !(1..=60).contains(&rows) || !(1..=12).contains(&cols) {
        return String::new();
    }
    // Preserve holes (including covered cells) instead of moving a value into
    // an adjacent column. Do not duplicate the contents of a spanning cell.
    let mut grid = vec![vec![String::new(); cols]; rows];
    for cell in cells {
        if let Some(slot) = grid.get_mut(cell.row).and_then(|row| row.get_mut(cell.col)) {
            *slot = citation(&cell.content);
        }
    }
    if grid.iter().flatten().all(String::is_empty) {
        return String::new();
    }
    grid.into_iter()
        .map(|row| row.join(" | "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Only visible content for a quote. UI metadata, hidden sections and
/// destinations are not recipients' message text. Never quote partial scans.
pub fn citation(blocks: &[Block]) -> String {
    if blocks.iter().any(|b| {
        matches!(
            b,
            Block::Inspection {
                incomplete: true,
                ..
            }
        )
    }) {
        return String::new();
    }
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph { runs, quote, .. } => {
                let text = runs.iter().map(|r| r.text.as_str()).collect::<String>();
                if *quote == 0 {
                    return Some(text);
                }
                let prefix = ">".repeat((*quote).min(48));
                Some(
                    text.split('\n')
                        .map(|line| format!("{prefix} {line}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
            Block::Table { rows, cols, cells } => Some(table_text(*rows, *cols, cells)),
            Block::Rule => Some("—".to_owned()),
            Block::Link(_) | Block::Placeholder { .. } | Block::Inspection { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// Alternative image descriptions and link destinations are not body paragraphs.
pub fn images_without_text(blocks: &[Block]) -> bool {
    fn scan(blocks: &[Block], images: &mut bool) -> bool {
        for block in blocks {
            match block {
                Block::Paragraph { runs, .. } if runs.iter().any(|r| !r.text.trim().is_empty()) => {
                    return false;
                }
                Block::Placeholder { image: true, .. } => *images = true,
                Block::Table { cells, .. }
                    if !cells.iter().all(|cell| scan(&cell.content, images)) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        true
    }
    let mut images = false;
    scan(blocks, &mut images) && images
}

pub fn plain(blocks: &[Block]) -> String {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(i, block)| {
            // The inspection panel is outside the message. Even its separator
            // must not change the last line of the plain projection.
            if matches!(block, Block::Inspection { .. }) {
                return None;
            }
            // Only the plain projection prints destinations alongside body text.
            if let Block::Link(link) = block
                && link.label == link.target
                && let Some(Block::Paragraph {
                    sole_link: true,
                    runs,
                    ..
                }) = i.checked_sub(1).and_then(|n| blocks.get(n))
                && runs.iter().map(|r| r.text.as_str()).collect::<String>() == link.label
            {
                return None;
            }
            Some(block)
        })
        .map(|b| match b {
            Block::Paragraph { runs, .. } => runs.iter().map(|r| r.text.as_str()).collect(),
            Block::Table { cells, .. } => cells
                .iter()
                .map(|c| plain(&c.content))
                .collect::<Vec<_>>()
                .join(" | "),
            Block::Link(target) => visible_text(&target.target),
            Block::Placeholder { label, .. } => format!("[{label}]"),
            Block::Rule => "—".into(),
            Block::Inspection { .. } => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::{Cs, En};

    #[test]
    fn computed_sizes_follow_the_cascade_and_native_hierarchy() {
        let blocks = convert(
            "<style>html{font-size:20px}.hero{font-size:2rem!important}#note{font-size:9PT}</style><div class='hero' style='font-size:12px'><p>Title</p><p style='font-size:55%'>Section</p><p id='note'>Note</p><p style='font-size:24px;font-size:16px'>Body</p></div>",
            En,
        );
        assert!(matches!(blocks[0], Block::Paragraph { large: true, .. }));
        assert!(matches!(
            blocks[1],
            Block::Paragraph {
                heading: true,
                large: false,
                compact_heading: true,
                ..
            }
        ));
        assert!(matches!(
            blocks[2],
            Block::Paragraph {
                heading: false,
                small: true,
                ..
            }
        ));
        assert!(matches!(
            blocks[3],
            Block::Paragraph {
                heading: false,
                small: false,
                ..
            }
        ));
        assert_eq!(citation(&blocks), "Title\nSection\nNote\nBody");
    }

    #[test]
    fn relative_one_pixel_text_is_reported_and_never_quoted() {
        for size in ["10%", "0.1em", "0.0625rem", "0.75pt", "0.01in", "0.25mm"] {
            let input = format!(
                "<style>.tiny{{font-size:{size}}}</style><p>First</p><div style='font-size:20px'><div style='font-size:50%'><span class='tiny'>PRIVATE</span></div></div><p>Last</p>"
            );
            let blocks = convert(&input, En);
            assert!(!plain(&blocks).contains("PRIVATE"), "{size}");
            assert_eq!(citation(&blocks), "First\nLast", "{size}");
            assert!(blocks.iter().any(|b|matches!(b,Block::Inspection{entries,incomplete:false,..} if entries.iter().any(|e|e.text=="PRIVATE" && e.reason.contains("1 px")))),"{size}");
        }
    }

    #[test]
    fn relative_text_above_threshold_survives_and_unknown_size_blocks_quotation() {
        let blocks = convert(
            "<p style='font-size:10px'><span style='font-size:10.1%'>Visible</span></p>",
            En,
        );
        assert_eq!(citation(&blocks), "Visible");
        let blocks = convert("<p style='font-size:calc(1em - 15px)'>Unknown</p>", En);
        assert!(citation(&blocks).is_empty());
        assert!(blocks.iter().any(|b| matches!(
            b,
            Block::Inspection {
                incomplete: true,
                ..
            }
        )));
    }

    #[test]
    fn native_typography_follows_specificity_and_resets_inside_a_paragraph() {
        let blocks = convert(
            r#"<style>p{font-weight:normal} .lead{font-weight:BOLD; font-style:italic; text-align:center}
            #intro{font-weight:700 !important}</style><p id="intro" class="lead" align="left" style="font-weight:400">A<span style="font-style:normal;font-weight:normal">B</span>C</p>"#,
            En,
        );
        let Block::Paragraph { centered, runs, .. } = &blocks[0] else {
            panic!()
        };
        assert!(*centered);
        assert_eq!(
            runs.iter()
                .map(|r| (r.text.as_str(), r.bold, r.italic))
                .collect::<Vec<_>>(),
            [("A", true, true), ("B", false, false), ("C", true, true)]
        );
        assert_eq!(citation(&blocks).trim(), "ABC");
    }

    #[test]
    fn table_typography_uses_source_order_and_inline_priority() {
        let blocks = convert(
            "<style>.a,.b{font-weight:normal}.a{font-weight:600}.b{font-style:italic}tbody{text-align:center}tr{font-style:italic}</style><table><tr><td class='a b' style='font-style:normal ! IMPORTANT; font-style:italic'>Price</td><th>12</th></tr></table>",
            En,
        );
        let Block::Table { cells, .. } = &blocks[0] else {
            panic!()
        };
        let Block::Paragraph { runs, .. } = &cells[0].content[0] else {
            panic!()
        };
        assert!(runs[0].bold && !runs[0].italic);
        assert!(
            matches!(&cells[1].content[0],Block::Paragraph{runs,centered:true,..} if runs[0].italic)
        );
    }

    #[test]
    fn formatting_budget_cannot_displace_hidden_content_checks() {
        let rules = (0..520)
            .map(|i| format!(".c{i}{{font-weight:bold}}"))
            .collect::<String>();
        let blocks = convert(
            &format!(
                "<style>{rules}.secret{{color:white;background-color:white}}</style><p>Visible</p><p class='secret'>HIDDEN</p>"
            ),
            En,
        );
        assert!(!plain(&blocks).contains("HIDDEN"));
        assert_eq!(citation(&blocks).trim(), "Visible");
        assert!(blocks.iter().any(|b|matches!(b,Block::Inspection{entries,incomplete:false,..} if entries.iter().any(|e|e.text.contains("HIDDEN")))));
    }

    #[test]
    fn list_ordinals_and_paragraphs_survive_reading_and_quoting() {
        for lang in [Cs, En] {
            let mut doc = convert(
                "<ol reversed><li><p>First</p><p>More</p></li><li hidden>PRIVATE</li><li value=' 9 ' type='i'><div>Second</div><ol type='A' start='26'><li>Nested<li>Next</ol></li><li>Last</li></ol><ul><li><p>End</p></li></ul>",
                lang,
            );
            assert!(validate(&mut doc));
            for body in [plain(&doc), citation(&doc)] {
                for expected in [
                    "3. First",
                    "More",
                    "ix. Second",
                    "Z. Nested",
                    "AA. Next",
                    "8. Last",
                    "• End",
                ] {
                    assert!(body.contains(expected), "{expected}: {body}");
                }
                assert!(!body.contains("PRIVATE"));
            }
        }
        assert_eq!(list_marker(4000, Some("I")), "4000.");
        assert_eq!(list_marker(-1, Some("a")), "-1.");
    }
    #[test]
    fn native_groups_preserve_boundaries_and_quote_depth() {
        for lang in [Cs, En] {
            let mut blocks = convert(
                "<p>První <b>věta</b></p><p>Druhý odstavec</p><p hidden>PRIVATE</p><p>Třetí</p><blockquote><p>A</p><p>B</p><blockquote>C<br>D</blockquote></blockquote><p><a href='https://example.test/a'>Label</a></p>",
                lang,
            );
            assert!(validate(&mut blocks));
            let groups = blocks
                .iter()
                .enumerate()
                .filter(|(i, _)| reading_group(&blocks[*i..]) > 1)
                .count();
            assert_eq!(groups, 2);
            assert_eq!(
                citation(&blocks),
                "První věta\nDruhý odstavec\nTřetí\n> A\n> B\n>> C\n>> D\nLabel"
            );
        }
    }

    #[test]
    fn td_grids_preserve_groups_and_count_hidden_source_rows() {
        for span in [" 0 ", "2", "999"] {
            let mut blocks = convert(
                &format!(
                    "<table role='TABLE'><tbody><tr><td rowspan='{span}'>North</td><td>A</td></tr><tr hidden><td>PRIVATE</td></tr><tr><td>B</td></tr></tbody><tbody><tr><td>South</td><td>C</td></tr></tbody></table>"
                ),
                En,
            );
            assert!(validate(&mut blocks));
            let expected = if span == "2" {
                "North | A\nB | \nSouth | C"
            } else {
                "North | A\n | B\nSouth | C"
            };
            assert_eq!(citation(&blocks), expected);
        }
    }

    #[test]
    fn data_grid_signals_do_not_promote_layout_wrappers() {
        let rows = "<tr><td>Day</td><td>Time</td></tr><tr><td>Fri</td><td>12</td></tr>";
        for attr in ["border='1'", "role='grid'", "role='table'"] {
            let mut blocks = convert(&format!("<table {attr}>{rows}</table>"), En);
            assert!(validate(&mut blocks));
            assert_eq!(citation(&blocks), "Day | Time\nFri | 12");
        }
        for attr in [
            "border='0'",
            "border='1' role=' Presentation '",
            "role='NONE'",
        ] {
            let blocks = convert(&format!("<table {attr}>{rows}</table>"), En);
            assert!(!blocks.iter().any(|b| matches!(b, Block::Table { .. })));
        }
        let blocks = convert(
            "<table border='1'><tr><td><table><tr><td role='rowheader'>Day</td><td>Fri</td></tr></table></td></tr></table>",
            En,
        );
        assert!(matches!(blocks.as_slice(),[Block::Table{cols:2,cells,..}] if cells[0].header));
    }

    #[test]
    fn caption_appears_once_even_if_grid_falls_back_to_text() {
        for span in [1, 13] {
            let mut blocks = convert(
                &format!(
                    "<table><caption>Schedule</caption><tr><td colspan='{span}'>Monday</td></tr></table>"
                ),
                En,
            );
            assert!(validate(&mut blocks));
            let quote = citation(&blocks);
            assert_eq!(quote.matches("Schedule").count(), 1);
            assert!(quote.ends_with("Monday"));
        }
    }

    #[test]
    fn copy_table_by_coordinates_including_empty_and_spanning_cells() {
        let mut blocks = convert(
            "<table><tr><th>Plan</th><th>Year</th><th>Month</th></tr><tr><td rowspan='2'>A</td><td>12</td><td>1</td></tr><tr><td></td><td>2</td></tr></table>",
            En,
        );
        assert!(validate(&mut blocks));
        let table = blocks
            .iter_mut()
            .find(|b| matches!(b, Block::Table { .. }))
            .unwrap();
        if let Block::Table { cells, .. } = table {
            cells.reverse();
        }
        assert_eq!(
            citation(&blocks),
            "Plan | Year | Month\nA | 12 | 1\n |  | 2"
        );
    }

    #[test]
    fn link_rows_match_the_entire_paragraph_before_host_grouping() {
        let mut blocks = convert(
            r#"<h1>One</h1><h2>Two</h2>
        <p><a href="https://a.example/1">Same</a> · <a href="https://a.example/2">Same</a> · <a href="https://b.example/3">More</a></p>
        <p>Before <a href="https://a.example/4">A</a> · <a href="https://a.example/5">B</a></p>
        <p><a href="https://a.example/6">A</a> · <a href="http://a.example/7">B</a></p>
        <p><a href="https://a.example/8">A</a> · <a href="https://a.example/9">B</a> after</p>"#,
            En,
        );
        assert!(validate(&mut blocks));
        let doc = newsletter(blocks, En);
        let rows = doc
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph { link_row, .. } if !link_row.is_empty() => Some(link_row),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0]
                .iter()
                .map(|r| r.address.as_str())
                .collect::<Vec<_>>(),
            [
                "https://a.example/1",
                "https://a.example/2",
                "https://b.example/3"
            ]
        );
        assert!(citation(&doc).contains("Same · Same · More"));
        assert!(!citation(&doc).contains(".example"));
        let sample = document(6, Cs);
        assert!(
            sample
                .iter()
                .any(|b| matches!(b,Block::Paragraph{link_row,..} if link_row.len()==2))
        );
    }

    #[test]
    fn standalone_actions_keep_their_own_address_after_grouping() {
        let mut blocks = convert(
            r#"<h1>First</h1><p><a href="https://docs.example/one">Open</a></p>
            <h2>Second</h2><p><a href="https://docs.example/two">Open</a></p>
            <p>Before <a href="https://docs.example/three">Open</a></p>
            <p><a href="https://docs.example/a">A</a><a href="https://docs.example/b">B</a></p>
            <p><a href="http://docs.example/no">No</a></p>
            <p hidden><a href="https://docs.example/hidden">Hidden</a></p>"#,
            En,
        );
        assert!(validate(&mut blocks));
        let doc = newsletter(blocks, En);
        let actions = doc
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph {
                    action: Some(review),
                    ..
                } => Some(review.address.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            actions,
            ["https://docs.example/one", "https://docs.example/two"]
        );
        assert!(!citation(&doc).contains("docs.example"));
    }
    #[test]
    fn mixed_meeting_label_keeps_one_verified_action_and_its_formatting() {
        for lang in [Cs, En] {
            let blocks = document(3, lang);
            let mut labels = blocks.iter().filter_map(|block| match block {
                Block::Paragraph {
                    runs,
                    action: Some(choice),
                    ..
                } if choice.label == "Připojit se ke schůzce" => Some((runs, choice)),
                _ => None,
            });
            let (runs, choice) = labels.next().expect("meeting action");
            assert!(labels.next().is_none());
            assert_eq!(
                choice.address,
                "https://teams.example/l/meetup-join/mapa?lang=cs&region=cz"
            );
            assert!(runs.iter().any(|r| r.bold && r.text.contains("Připojit")));
            assert!(
                runs.iter()
                    .any(|r| !r.bold && !r.italic && r.text.contains("se ke"))
            );
            assert!(runs.iter().any(|r| r.italic && r.text.contains("schůzce")));
        }
    }

    #[test]
    fn each_message_has_a_start_middle_and_end_in_both_languages() {
        let checkpoints = [
            ["ruční tisk", "Odpoledne", "Spravovat odběr"],
            ["Vazba V1", "2\u{a0}420,00 Kč", "Nic dalšího neplaťte."],
            ["Kterou barvu", "matný papír", "Studio Lípa & partneři"],
            [
                "Praha, UTC+01:00",
                "Připojit se ke schůzce",
                "Na shledanou ve čtvrtek",
            ],
            ["Ověřovací pole", "Cvičný rámec", "Konec cvičné zprávy"],
            [
                "Zażółć gęślą jaźń",
                "東京からこんにちは",
                "Poslední řádek zápisu",
            ],
            ["23 hodin", "Večerní program", "Tým noční čítárny"],
            [
                "Vybrat prostor",
                "25 GB pro fotografie",
                "Podmínky členství",
            ],
            ["https://label.example", "destination.example", "END-NOTICE"],
            ["Čítárna", "7", "END-EDGE"],
            ["Pololetí A", "Pololetí B", "END-SIZE"],
            ["Jarní katalog", "Mapa areálu", "Návštěvní doba"],
        ];
        for (i, (start, _)) in FIXTURES.iter().enumerate() {
            for l in [Cs, En] {
                let body = plain(&document(i, l));
                let mut tail = body.as_str();
                for term in std::iter::once(*start).chain(checkpoints[i]) {
                    tail = tail
                        .split_once(term)
                        .unwrap_or_else(|| panic!("Missing or misplaced {term} in {body}"))
                        .1;
                }
            }
        }
    }
    #[test]
    fn plan_fixture_preserves_distinct_actions_and_preview() {
        for lang in [Cs, En] {
            let blocks = document(PLAN_FIXTURE, lang);
            let text = citation(&blocks);
            assert!(!text.contains("PREVIEW") && !text.contains("example"));
            assert!(
                matches!(blocks.last(),Some(Block::Inspection{entries,incomplete:false,..}) if entries.len()==1 && entries[0].preview)
            );
            let cells = blocks
                .iter()
                .find_map(|b| {
                    if let Block::Table { cells, .. } = b {
                        Some(cells)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert_eq!(cells.len(), 2);
            for cell in cells {
                assert!(matches!(
                    &cell.content[2],
                    Block::Placeholder { logo: false, .. }
                ));
                assert!(
                    matches!(&cell.content[1],Block::Paragraph{runs,..} if runs.len()==3 && runs[1].bold && !runs[2].bold)
                );
                assert!(matches!(
                    &cell.content[3],
                    Block::Paragraph { emphasis: true, .. }
                ));
                assert!(matches!(
                    &cell.content[4],
                    Block::Paragraph {
                        secondary: true,
                        emphasis: false,
                        ..
                    }
                ));
            }
        }
    }
    #[test]
    fn newsletter_keeps_hierarchy_without_executable_markup() {
        let mut blocks = convert(
            r#"<table role="presentation"><tr><td align="center" style="font-size:40px">Welcome</td></tr></table><img src="cid:logo"><a href="https://example.test/secret?x=3">Open</a><script>attack()</script>"#,
            En,
        );
        assert!(validate(&mut blocks));
        assert!(matches!(
            blocks.first(),
            Some(Block::Paragraph {
                centered: true,
                large: true,
                ..
            })
        ));
        let copy = plain(&blocks);
        assert!(
            copy.contains("example.test") && !copy.contains("secret") && !copy.contains("attack")
        );
        assert!(
            !blocks
                .iter()
                .any(|b| matches!(b, Block::Placeholder { logo: true, .. }))
        );
    }
    #[test]
    fn newsletter_columns_and_outline_are_inert() {
        let b = convert(
            r#"<table role="presentation"><tr><td>First plan with details and a monthly subscription<a style="border:1px solid blue">Choose</a></td><td>Second plan with more storage and a yearly subscription</td></tr></table>"#,
            En,
        );
        assert!(
            matches!(b.first(), Some(Block::Table{cols:2,rows:1,cells}) if matches!(cells[0].content.first(),Some(Block::Paragraph{emphasis:true,..})))
        );
    }
    #[test]
    fn paired_offers_do_not_center_the_legal_footer() {
        for lang in [Cs, En] {
            let doc = document(PLAN_FIXTURE, lang);
            let mut rows = doc
                .iter()
                .rev()
                .filter(|b| matches!(b, Block::Paragraph { .. }));
            for _ in 0..2 {
                assert!(matches!(
                    rows.next(),
                    Some(Block::Paragraph {
                        small: true,
                        centered: false,
                        footer_note: false,
                        ..
                    })
                ));
            }
            assert!(matches!(
                rows.next(),
                Some(Block::Paragraph {
                    small: false,
                    centered: false,
                    footer_note: true,
                    ..
                })
            ));
            assert!(citation(&doc).contains("Platí pro členy klubu."));
            let mut ordinary = convert(
                "<center><p>First</p><p>Second</p><p>Third</p></center>",
                lang,
            );
            let unchanged = ordinary.clone();
            normalize_footer(&mut ordinary);
            assert_eq!(ordinary, unchanged);
        }
    }
    #[test]
    fn compact_newsletter_preserves_deep_calls_to_action_and_footer() {
        let sample = format!(
            "{}<a href='https://example.test/a'>Top</a><h1>Plans</h1><h2>100 GB of storage</h2><p>First</p><p><a href='https://example.test/a'><b>Select</b></a></p><h2>1 TB of storage</h2><p>Second</p><p><a href='https://example.test/b'><b>Buy</b></a></p><p>Footer</p>",
            "<div>".repeat(51)
        );
        let mut blocks = convert(&sample, En);
        assert!(validate(&mut blocks));
        let result = newsletter(blocks, En);
        let text = plain(&result);
        assert!(text.contains("Select") && text.contains("Buy") && text.contains("Footer"));
        assert_eq!(text.matches("example.test").count(), 1);
        assert!(
            result
                .iter()
                .any(|b| matches!(b, Block::Table { cols: 2, .. }))
        );
    }
    #[test]
    fn price_line_preserves_copy_and_regular_terms() {
        let blocks = convert(
            "<p>Plan<br>95 Kč / rok<br>Podmínky</p><p>A<br>B / C<br>D</p><p>Z<br><i>€20 / year</i><br>T</p>",
            Cs,
        );
        let lines = price_lines(&blocks[0]).unwrap();
        assert_eq!(
            lines.iter().map(|r| r.text.as_str()).collect::<String>(),
            plain(&blocks[..1])
        );
        assert_eq!(
            lines.iter().map(|r| r.bold).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert!(price_lines(&blocks[1]).is_none() && price_lines(&blocks[2]).is_none());
    }
    #[test]
    fn named_weight_applies_only_to_the_requested_face() {
        let doc = convert(
            r#"<p>Plan <span style="font-family:'Segoe UI Semibold',sans-serif;font-weight:normal">25<span style="font-family:Segoe UI"> per year</span></span> terms</p>"#,
            En,
        );
        assert!(
            matches!(&doc[0],Block::Paragraph{runs,..} if runs.iter().map(|r|r.bold).collect::<Vec<_>>()==[false,true,false,false])
        );
    }
    #[test]
    fn newsletter_plan_actions_and_fine_print_stay_distinct() {
        for lang in [Cs, En] {
            let plan = |units: &str| {
                format!(
                    r#"<h2>{units} of storage</h2><p style="font-weight:700"><span style="font-weight:400">Plan</span> <b>20</b></p><p><a href="https://docs.example/buy"><b>Annual</b></a></p><p><a href="https://docs.example/month"><b>Monthly</b></a></p>"#
                )
            };
            let input = format!(
                r#"<h1>Choices</h1><a href="https://docs.example/start">Start</a>{}{}<footer><p style="font-size:7.5pt">Details</p></footer>"#,
                plan("25 GB"),
                plan("2 TB")
            );
            let mut blocks = convert(&input, lang);
            assert!(validate(&mut blocks));
            let out = newsletter(blocks, lang);
            let cells = out
                .iter()
                .find_map(|b| {
                    if let Block::Table { cells, .. } = b {
                        Some(cells)
                    } else {
                        None
                    }
                })
                .unwrap();
            assert_eq!(cells.len(), 2);
            for c in cells {
                assert!(matches!(
                    &c.content[0],
                    Block::Paragraph {
                        compact_heading: true,
                        ..
                    }
                ));
                assert!(
                    matches!(&c.content[1],Block::Paragraph{runs,..} if !runs[0].bold && runs.last().unwrap().bold)
                );
                assert!(matches!(
                    &c.content[2],
                    Block::Paragraph {
                        emphasis: true,
                        secondary: false,
                        ..
                    }
                ));
                assert!(matches!(
                    &c.content[3],
                    Block::Paragraph {
                        emphasis: false,
                        secondary: true,
                        ..
                    }
                ));
            }
            assert!(matches!(
                out.last(),
                Some(Block::Paragraph {
                    small: true,
                    emphasis: false,
                    ..
                })
            ));
            assert_eq!(citation(&out).matches("Monthly").count(), 2);
        }
    }
    #[test]
    fn rejects_bad_ipc_dimensions() {
        assert!(!validate(&mut [Block::Table {
            rows: usize::MAX,
            cols: 1,
            cells: vec![]
        }]));
    }
    #[test]
    fn invoice_preserves_cell_positions_and_spans() {
        let doc = document(1, Cs);
        let (rows, cols, cells) = doc
            .iter()
            .find_map(|b| {
                if let Block::Table { rows, cols, cells } = b {
                    Some((*rows, *cols, cells))
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!((rows, cols), (7, 4));
        let mut occupied = vec![vec![false; cols]; rows];
        for cell in cells {
            for row in &mut occupied[cell.row..cell.row + cell.down] {
                for slot in &mut row[cell.col..cell.col + cell.across] {
                    assert!(!*slot);
                    *slot = true;
                }
            }
        }
        assert!(occupied.iter().flatten().all(|v| *v));
        let total = cells.last().unwrap();
        assert_eq!((total.row, total.col), (6, 3));
        assert_eq!(plain(&total.content), "2\u{a0}420,00 Kč");
    }
    #[test]
    fn meeting_button_is_bound_to_the_reviewed_address_in_every_reader() {
        for lang in [Cs, En] {
            let blocks = document(3, lang);
            let buttons: Vec<_> = blocks
                .iter()
                .filter_map(|block| match block {
                    Block::Paragraph {
                        emphasis: true,
                        action: Some(review),
                        ..
                    } => Some(review.address.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                buttons,
                ["https://teams.example/l/meetup-join/mapa?lang=cs&region=cz"]
            );
            assert!(!plain(&blocks).contains("lang=cs"));
            assert!(!citation(&blocks).contains("teams.example"));
            assert_eq!(
                domains::collect(&blocks)
                    .iter()
                    .map(|d| d.reviews.len())
                    .sum::<usize>(),
                3
            );
        }
    }

    #[test]
    fn appearance_is_not_authority_for_links() {
        for (target, background) in [
            ("http://example.test", "navy"),
            ("javascript:void(0)", "red"),
            ("https://example.test", "transparent"),
            ("https://example.test", "url(https://image.example)"),
        ] {
            let mut blocks = convert(
                &format!(
                    "<h1>A</h1><h2>B</h2><p><a href='{target}' style='display:inline-block;background:{background}'>Join</a></p>"
                ),
                En,
            );
            assert!(validate(&mut blocks));
            let doc = newsletter(blocks, En);
            assert!(
                !doc.iter()
                    .any(|b| matches!(b, Block::Paragraph { emphasis: true, .. }))
            );
        }
    }

    #[test]
    fn decorations_links_and_nested_quotes_survive() {
        let doc = document(2, Cs);
        assert!(
            doc.iter()
                .any(|b| matches!(b, Block::Paragraph { quote: 2, .. }))
        );
        assert!(doc.iter().any(|b|matches!(b,Block::Paragraph{runs,..} if runs.iter().any(|r|r.italic && r.text.contains("vedle okna")))));
        assert!(doc.iter().any(|b|matches!(b,Block::Paragraph{runs,..} if runs.iter().any(|r|r.bold && r.text.contains("Tyrkysová")))));
        let meeting = convert(FIXTURES[3].1, En);
        assert_eq!(
            meeting
                .iter()
                .filter(|b| matches!(b, Block::Link(_)))
                .count(),
            3
        );
        assert!(plain(&meeting).contains("lang=cs&region=cz"));
        assert!(plain(&document(5, Cs)).contains("3. Opravit popisky"));
    }
    #[test]
    fn newsletter_separates_cid_and_remote_images() {
        let doc = document(0, En);
        assert_eq!(
            doc.iter()
                .filter(|b| matches!(b, Block::Placeholder { logo: true, .. }))
                .count(),
            1
        );
        assert_eq!(
            doc.iter()
                .filter(|b| matches!(
                    b,
                    Block::Table {
                        rows: 1,
                        cols: 2,
                        ..
                    }
                ))
                .count(),
            1
        );
        let body = plain(&doc);
        assert!(body.contains("External image blocked · Dřevěný lis u okna"));
        assert!(body.contains("Logo studia Lípa"));
        assert!(!body.contains("lis.jpg"));
    }
    #[test]
    fn concealed_runs_only_appear_in_inspection() {
        for l in [Cs, En] {
            for style in [
                "hidden",
                "class='hide'",
                "id='hide'",
                "style='visibility:hidden'",
                "style='opacity:0'",
                "style='font-size:1px;color:#fff'",
                "style='color:white'",
                "style='clip:rect(0,0,0,0)'",
                "style='position:absolute;left:-9999px'",
                "style='height:0;overflow:hidden'",
            ] {
                let mut b = convert(
                    &format!(
                        "<style>.hide,#hide{{display:none}}</style><div style='background-color:#fff'>before<span {style}>SECRET</span>after</div>"
                    ),
                    l,
                );
                assert!(validate(&mut b));
                let body = plain(&b);
                assert!(
                    body.contains("before") && body.contains("after") && !body.contains("SECRET"),
                    "{style}"
                );
                assert!(
                    matches!(b.last(),Some(Block::Inspection{entries,..}) if entries.len()==1 && entries[0].text=="SECRET")
                );
            }
        }
    }
    #[test]
    fn overflow_axes_respect_cascade_and_do_not_leak_into_replies() {
        for lang in [Cs, En] {
            for (style, hidden) in [
                ("max-height:0;overflow-y:hidden", true),
                ("width:0px;overflow-x:clip", true),
                ("height:0;overflow:visible clip", true),
                ("width:0;overflow:clip visible", true),
                ("height:0;overflow:clip visible", false),
                ("width:0;overflow:visible clip", false),
                ("height:0;overflow:clip;overflow-y:visible", false),
                ("height:0;overflow-y:visible;overflow:clip", true),
                (
                    "height:0;overflow:visible!important;overflow-y:hidden",
                    false,
                ),
                ("height:0;overflow-x:visible;overflow-y:visible", false),
                ("height:0;overflow-x:visible", true),
                ("height:30px;overflow:clip", false),
                ("width:0;overflow:visible hidden", true),
                ("width:0;overflow-x:auto", true),
                ("max-height:0;overflow:scroll", true),
                ("height:0;overflow:initial", false),
                ("height:0;overflow-y:unset", false),
            ] {
                let mut blocks = convert(
                    &format!(
                        "<style>.sample{{overflow-y:hidden}}</style><p>First</p><div class='sample' style='{style}'><b>Marker</b></div><p>Last</p>"
                    ),
                    lang,
                );
                assert!(validate(&mut blocks));
                for body in [plain(&blocks), citation(&blocks)] {
                    assert!(body.contains("First") && body.contains("Last"), "{style}");
                    assert_eq!(body.contains("Marker"), !hidden, "{style}");
                }
                let found = blocks.iter().any(|b| {
                    matches!(b, Block::Inspection {entries,..}
                    if entries.iter().any(|f| f.text.contains("Marker")))
                });
                assert_eq!(found, hidden, "{style}");
            }
        }
    }

    #[test]
    fn unresolved_overflow_blocks_automatic_quotation() {
        for style in [
            "overflow:var(--mode)",
            "overflow-y:inherit",
            "overflow:clip auto visible",
        ] {
            let blocks = convert(&format!("<div style='{style}'>Sample</div>"), En);
            assert!(blocks.iter().any(|b| matches!(
                b,
                Block::Inspection {
                    incomplete: true,
                    ..
                }
            )));
            assert!(citation(&blocks).is_empty());
        }
    }

    #[test]
    fn quote_excludes_hidden_runs_tracking_targets_and_incomplete_scans() {
        let b = convert(
            "<p>Left<span hidden>private</span>Right</p><a href='https://example.test/track'>Label</a>",
            En,
        );
        let text = citation(&b);
        assert_eq!(text, "Left\nRight\nLabel");
        assert!(
            citation(&convert(
                "<style>p span{display:none}</style><p>Partial</p>",
                En
            ))
            .is_empty()
        );
    }
    #[test]
    fn inline_joiners_keep_their_context_but_never_cross_links_or_hidden_content() {
        for lang in [Cs, En] {
            let input = "<p>Rodina 👨<span>&#x200d;</span>👩<b>&#x200d;👧&#x200d;👦 konec</b></p><p>می<span>&#x200c;</span>روم</p>";
            let mut blocks = convert(input, lang);
            assert!(validate(&mut blocks));
            assert_eq!(citation(&blocks), "Rodina 👨‍👩‍👧‍👦 konec\nمی‌روم");
            assert!(
                matches!(&blocks[0],Block::Paragraph{runs,..} if runs.last().is_some_and(|r|r.bold && r.text==" konec"))
            );
            assert!(!blocks.iter().any(|b| matches!(b, Block::Inspection { .. })));
            for input in [
                "<p>👨<a href='https://example.test'>&#x200d;</a>👧</p>",
                "<p>👨<span>&#x200d;</span><span hidden>secret</span>👧</p>",
                "<p>👨&#x200d;</p><p>👧</p>",
                "<p>a<span>&#x200d;</span>b</p>",
            ] {
                let mut blocks = convert(input, lang);
                assert!(validate(&mut blocks));
                assert!(citation(&blocks).contains("[U+200D]"));
                assert!(
                    matches!(blocks.last(),Some(Block::Inspection{entries,..}) if entries.iter().any(|e|e.text.contains("[U+200D]")))
                );
            }
        }
    }
    #[test]
    fn multilingual_fixture_keeps_only_real_unicode_findings() {
        for lang in [Cs, En] {
            let mut blocks = convert(FIXTURES[5].1, lang);
            assert!(validate(&mut blocks));
            let text = citation(&blocks);
            for expected in [
                "👨‍👩‍👧‍👦",
                "می‌روم",
                "po[U+200B]sta@example.test",
                "doklad[U+202E].pdf",
                "A[U+E0041][U+E0042][U+E007F]B",
            ] {
                assert!(text.contains(expected), "{expected}");
            }
            assert!(
                matches!(blocks.last(),Some(Block::Inspection{entries,incomplete:false,..}) if entries.len()==3 && entries.iter().all(|e|e.position>0 && !e.preview && e.text.contains("[U+")))
            );
        }
    }
    #[test]
    fn invisible_entity_has_a_visible_code() {
        let b = convert("<p>a&#x200b;b</p>", En);
        assert!(plain(&b).contains("a[U+200B]b"));
        assert!(matches!(b.last(),Some(Block::Inspection{entries,..}) if entries.len()==1));
    }
    #[test]
    fn blocked_sensitive_fields_are_independent_of_hidden_text_and_links() {
        for lang in [Cs, En] {
            let mut blocks = convert(
                r#"<p>Notice</p><form action="https://unused.example/">
                <input TYPE=PASSWORD name=PRIVATE-NAME value=PRIVATE-VALUE>
                <input autocomplete="section-blue ONE-TIME-CODE">
                <input autocomplete="billing cc-number"><input autocomplete=cc-csc>
                </form>"#,
                lang,
            );
            assert!(validate(&mut blocks));
            assert_eq!(citation(&blocks), "Notice");
            let wire = serde_json::to_string(&blocks).unwrap();
            assert!(!wire.contains("PRIVATE-") && !wire.contains("unused.example"));
            let Some(Block::Inspection {
                fields, entries, ..
            }) = blocks.last()
            else {
                panic!()
            };
            assert!(entries.is_empty());
            let notice = fields.warning(lang).unwrap();
            for label in [
                lang.pick("heslo", "password"),
                lang.pick("jednorázový kód", "one-time code"),
                lang.pick("údaje platební karty", "payment card details"),
            ] {
                assert_eq!(notice.matches(label).count(), 1);
            }
        }
    }

    #[test]
    fn sensitive_form_evidence_is_structural() {
        for html in [
            "<input type=password>",
            "<form hidden><input autocomplete=current-password></form>",
            "<input autocomplete=new-password>",
            "<input autocomplete=cc-csc>",
            "<input autocomplete=one-time-code>",
        ] {
            assert!(convert(html, En).iter().any(
                |b| matches!(b,Block::Inspection {fields,..} if fields.warning(En).is_some())
            ));
        }
        for html in [
            "<form action='https://outside.example'><input type=email><button>Subscribe</button></form>",
            "<input type=hidden autocomplete=cc-number>",
            "<input type=password readonly><input disabled autocomplete=one-time-code>",
            "<input autocomplete=not-one-time-code><input autocomplete=off>",
            "<template><input type=password></template>",
            "<p>Password and one-time code</p><input placeholder='cc-number'>",
        ] {
            assert!(!convert(html, En).iter().any(
                |b| matches!(b,Block::Inspection {fields,..} if fields.warning(En).is_some())
            ));
        }
    }

    #[test]
    fn white_on_white_and_hidden_link_stay_out_of_body_and_quote() {
        for lang in [Cs, En] {
            let mut blocks = convert(include_str!("../fixtures/white-links.html"), lang);
            fn targets(blocks: &[Block]) -> Vec<&str> {
                blocks
                    .iter()
                    .filter_map(|block| {
                        if let Block::Link(s) = block {
                            Some(s.target.as_str())
                        } else {
                            None
                        }
                    })
                    .collect()
            }
            assert_eq!(
                targets(&blocks),
                ["https://docs.example/help", "https://target.example/check"]
            );
            assert!(validate(&mut blocks));
            for value in [plain(&blocks), citation(&blocks)] {
                for visible in ["VISIBLE-DARK", "TEST-LINK", "https://label.example"] {
                    assert!(value.contains(visible), "{visible}");
                }
                assert!(!value.contains("PRIVATE-") && !value.contains("hidden.example"));
            }
            assert_eq!(targets(&blocks), ["docs.example", "target.example"]);
            assert!(
                matches!(blocks.last(),Some(Block::Inspection{entries,..}) if entries.iter().map(|e| e.text.as_str()).eq(["PRIVATE-WHITE","PRIVATE-LINK","PRIVATE-HSL","PRIVATE-NAMED","PRIVATE-CLIP","PRIVATE-CURRENT","PRIVATE-BLEND","PRIVATE-AXIS"]))
            );
        }
    }
    #[test]
    fn hostile_markup_never_becomes_an_action() {
        let doc = convert(FIXTURES[4].1, En);
        let body = plain(&doc);
        for term in [
            "SKRYTO_",
            "javascript:",
            "pozadi.example",
            "mereni.example",
            "ramecek.example",
            "obrazky.example",
        ] {
            assert!(!body.contains(term), "{term}");
        }
        for term in [
            "VISIBLE-DARK",
            "External image blocked",
            "SVG disabled",
            "Embedded frame disabled",
            "Video disabled",
            "Popisek nákresu",
            "Alternativní text rámce",
            "Form disabled",
            "Ověřit",
            "Link blocked",
            "https://portal.example",
            "https://jiny-cil.example/kontrola",
            "Popis videa",
        ] {
            assert!(body.contains(term), "{term}");
        }
        assert_eq!(
            doc.iter().filter(|b| matches!(b, Block::Link(_))).count(),
            1
        );
    }
    #[test]
    fn image_link_reviews_use_visible_descriptions_only_when_text_is_absent() {
        for lang in [Cs, En] {
            let doc = document(11, lang);
            let reviews = |blocks: &[Block]| {
                blocks
                    .iter()
                    .filter_map(|b| match b {
                        Block::Link(link) => Some(
                            link.reviews
                                .iter()
                                .map(|r| (r.label.clone(), r.address.clone())),
                        ),
                        _ => None,
                    })
                    .flatten()
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                reviews(&doc),
                [
                    (
                        "Plakáty na výstavu".into(),
                        "https://galerie.example/poster".into()
                    ),
                    ("Mapa areálu".into(), "https://galerie.example/map".into()),
                ]
            );
            assert!(images_without_text(&doc));
            assert!(citation(&doc).is_empty());
            let mut mixed = convert(
                r#"<a href="https://a.example/"><img src="CID:x" alt="Logo">Visit</a>
                <a href="https://b.example/"><img hidden alt="PRIVATE"></a>
                <a href="https://c.example/"><img src="HTTP://cdn.example/secret"></a>"#,
                lang,
            );
            assert!(validate(&mut mixed));
            let labels = reviews(&mixed)
                .into_iter()
                .map(|(label, _)| label)
                .collect::<Vec<_>>();
            assert_eq!(labels, ["Visit", "", ""]);
            assert!(
                plain(&mixed)
                    .contains(lang.pick("Externí obrázek zablokován", "External image blocked"))
            );
            assert!(
                plain(&mixed).contains(
                    lang.pick("Vložený obrázek není dostupný", "Inline image unavailable")
                )
            );
            assert_eq!(citation(&mixed), "Visit");
        }
    }
    #[test]
    fn image_only_warning_uses_visible_paragraphs_not_hidden_text_or_alt() {
        for lang in [Cs, En] {
            let doc = document(11, lang);
            assert!(images_without_text(&doc));
            assert!(citation(&doc).is_empty());
            for input in [
                "<p hidden>secret</p><img src='cid:poster' alt='image'>",
                "<table><tr><th><img src='https://cdn.example/a.png'></th></tr></table>",
            ] {
                let mut blocks = convert(input, lang);
                assert!(validate(&mut blocks));
                assert!(images_without_text(&blocks));
            }
            for input in [
                "<form></form>",
                "<img src='cid:poster'><p>Visible</p>",
                "<table><tr><th>Title</th></tr></table><img src='cid:poster'>",
            ] {
                assert!(!images_without_text(&convert(input, lang)));
            }
        }
    }
    #[test]
    fn newsletter_styles_resolve_before_native_rendering() {
        for lang in [Cs, En] {
            let blocks = convert(
                r#"<style>.price{font-family:'Segoe UI Semibold',sans-serif ! important}
            .buy{border:1px SOLID navy !important}.terms{text-decoration:UNDERLINE solid}
            #quiet{text-decoration-line:none;border-style:none}</style>
            <p class="price" style="font-family:Arial">25<span style="font-family:Arial"> per year</span></p>
            <p><a class="buy" style="border:none" href="https://example.test/a">Annual</a></p>
            <p><a class="terms" href="https://example.test/b">Monthly</a></p>
            <p><a id="quiet" class="terms" style="border:1px solid;border:none" href="https://example.test/c">Other</a></p>"#,
                lang,
            );
            assert!(
                matches!(&blocks[0],Block::Paragraph{runs,..} if runs[0].bold && !runs[1].bold)
            );
            assert!(matches!(
                &blocks[1],
                Block::Paragraph { emphasis: true, .. }
            ));
            assert!(matches!(&blocks[2], Block::Link(link) if link.label == "Annual"));
            assert!(matches!(
                &blocks[3],
                Block::Paragraph {
                    secondary: true,
                    ..
                }
            ));
            assert!(matches!(&blocks[4], Block::Link(link) if link.label == "Monthly"));
            assert!(matches!(
                &blocks[5],
                Block::Paragraph {
                    secondary: false,
                    emphasis: false,
                    ..
                }
            ));
            assert!(matches!(&blocks[6], Block::Link(link) if link.label == "Other"));
        }
    }

    #[test]
    fn formatted_lines_survive_conversion_and_citation() {
        for lang in [Cs, En] {
            for (html, expected) in [
                (
                    "<style>.note{white-space:pre-wrap ! Important}</style><div class='note' style='white-space:normal'><p>A  B\n C</p></div>",
                    "A  B\n C",
                ),
                (
                    "<p style='white-space:pre;white-space:normal'>A   B</p>",
                    "A B",
                ),
                (
                    "<style>pre{white-space:inherit}</style><pre>A   B</pre>",
                    "A B",
                ),
                (
                    "<p style='white-space:PRE-wrap !important'>A  B\n  <b>C</b>   D</p>",
                    "A  B\n  C   D",
                ),
                (
                    "<p style='white-space:pre-line'>A    B   \n  C \n\n  D</p>",
                    "A B\nC\n\nD",
                ),
                (
                    "<p style='white-space:pre-line'><b>A </b>\n  <i>B</i></p>",
                    "A\nB",
                ),
                (
                    "<pre>A  <span style='white-space:normal'>B\n   C</span>  D</pre>",
                    "A  B C  D",
                ),
                ("<p style='white-space:break-spaces'>A  B\nC</p>", "A  B\nC"),
                // The hidden-content notice separates visible paragraphs. Never
                // join tokens across that boundary in the outgoing citation.
                (
                    "<p style='white-space:break-spaces'>A  <span hidden>PRIVATE</span>B\nC</p>",
                    "A  \nB\nC",
                ),
                ("<p>A  <br>  B</p><p>C\n D</p>", "A\nB\nC D"),
                (
                    "<blockquote style='white-space:pre-wrap'>A\n  B</blockquote>",
                    "> A\n>   B",
                ),
            ] {
                let mut blocks = convert(html, lang);
                assert!(validate(&mut blocks));
                assert_eq!(citation(&blocks), expected, "{html}");
            }
            assert!(citation(&document(2, lang)).contains("> 09:00  Studio\n>   10:30  Tisk"));
        }
    }

    #[test]
    fn word_spacing_preserves_visible_boundaries_only() {
        for lang in [Cs, En] {
            for (html, expected) in [
                ("<p><b>2</b>&nbsp;<b>420,00</b> Kč</p>", "2\u{a0}420,00 Kč"),
                ("<p>12<span>&#8239;</span><i>345</i></p>", "12\u{202f}345"),
                (
                    "<p>A</p><p>&nbsp;<o:p></o:p></p><p>&nbsp;</p><p>B</p>",
                    "A\n\nB",
                ),
                ("<p>A</p><p hidden>&nbsp;</p><p>B</p>", "A\nB"),
                ("<p>&nbsp;</p><p>A</p><p>&nbsp;</p>", "A"),
                (
                    "<p>A</p><p>&nbsp;</p><blockquote><p>B</p></blockquote>",
                    "A\n> B",
                ),
                ("<p>A</p><p>&nbsp;</p><p hidden>PRIVATE</p><p>B</p>", "A\nB"),
            ] {
                let mut blocks = convert(html, lang);
                assert!(validate(&mut blocks));
                assert_eq!(citation(&blocks), expected);
            }
            assert!(citation(&document(2, lang)).contains("tisku.\n\nDěkuji\nJana"));
        }
    }
    #[test]
    fn inspection_matrix_keeps_each_finding_out_of_quotes() {
        for lang in [Cs, En] {
            let mut blocks = convert(FIXTURES[4].1, lang);
            assert!(validate(&mut blocks));
            let quote = citation(&blocks);
            assert!(
                quote.contains("START-CHECK")
                    && quote.contains("VISIBLE-INK")
                    && quote.contains("VISIBLE-LAYER")
                    && quote.contains("END-CHECK")
                    && !quote.contains("SKRYTO_")
            );
            let Some(Block::Inspection {
                entries,
                incomplete: false,
                ..
            }) = blocks.last()
            else {
                panic!("missing inspection")
            };
            let names = [
                "HIDDEN",
                "DISPLAY",
                "VISIBILITY",
                "WHITE",
                "LINK",
                "OPACITY",
                "SMALL",
                "CLIP",
                "OUTSIDE",
                "CLASS",
                "PARENT",
                "ALPHA",
                "RGB",
                "PAPER",
                "CLEAR",
                "INK",
                "LAYER",
                "TITLE",
                "DEFINITION",
                "ALT",
            ];
            assert_eq!(entries.len(), names.len());
            for (e, name) in entries.iter().zip(names) {
                assert_eq!(e.text, format!("SKRYTO_{name}"));
                assert!(!e.preview && !e.reason.is_empty() && e.position > 0);
            }
            assert!(
                entries
                    .windows(2)
                    .all(|pair| pair[0].position < pair[1].position)
            );
        }
    }
    #[test]
    fn embedded_labels_are_inert_and_respect_suppressed_text() {
        for lang in [Cs, En] {
            let mut blocks = convert(
                r#"<p>Before</p><svg>
            <title hidden>PRIVATE-TITLE</title>
            <defs><text>PRIVATE-DEFINITION</text></defs>
            <text>12<tspan style="display:none">PRIVATE-HIDDEN</tspan>34<a href="https://unused.example"> EUR</a></text>
            <desc>Diagram</desc></svg><p>After</p>"#,
                lang,
            );
            assert!(validate(&mut blocks));
            let body = plain(&blocks);
            assert!(!body.contains("PRIVATE") && !body.contains("unused.example"));
            assert!(body.contains("12 34 EUR") && body.contains("Diagram"));
            assert!(!blocks.iter().any(|b| matches!(b, Block::Link(_))));
            assert_eq!(citation(&blocks), "Before\nAfter");
            assert!(
                matches!(blocks.last(),Some(Block::Inspection{entries,..}) if entries.len()==3)
            );
        }
    }

    #[test]
    fn captions_use_only_displayed_attributes_and_report_unicode() {
        let mut blocks = convert(
            r#"<p>Start</p><img hidden alt="PRIVATE-IMAGE">
        <input type="password" name="PRIVATE-NAME" value="PRIVATE-VALUE">
        <video title="Demo&#x202e; clip"></video><img aria-label="Logo&#x200b; label">
        <input type="submit" value="Send&#x202e; now"><p>End</p>"#,
            En,
        );
        assert!(validate(&mut blocks));
        let body = plain(&blocks);
        assert!(!body.contains("PRIVATE"));
        assert_eq!(citation(&blocks), "Start\nEnd");
        let Some(Block::Inspection { entries, .. }) = blocks.last() else {
            panic!()
        };
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].text, "PRIVATE-IMAGE");
        for (entry, expected) in entries[1..].iter().zip([
            "Demo[U+202E] clip",
            "Logo[U+200B] label",
            "Send[U+202E] now",
        ]) {
            assert_eq!(entry.text, expected);
            assert!(body.contains(expected));
        }
    }

    #[test]
    fn inert_controls_keep_only_visible_button_values_and_separate_choices() {
        let input = r#"<form type="hidden"><select><option>First</option><option>Last</option></select>
            <input type="SUBMIT" name="internal" value="Send&#x202e; now">
            <input type="button" value="Preview"><input type="reset" value="Clear">
            <input type="image" alt="Logo" value="PRIVATE">
            <input type="HIDDEN" name="PRIVATE" value="PRIVATE">
            <input type="password" value="PRIVATE"><input value="PRIVATE">
            <input type="submit" hidden value="PRIVATE"></form>After"#;
        for lang in [Cs, En] {
            let blocks = convert(input, lang);
            let body = plain(&blocks);
            for label in ["Send[U+202E] now", "Preview", "Clear", "Logo"] {
                assert!(body.contains(label));
                assert!(!citation(&blocks).contains(label));
            }
            assert!(!body.contains("PRIVATE") && !body.contains("internal"));
            assert!(citation(&blocks).contains("First\nLast"));
            assert!(body.ends_with("After"));
        }
    }

    #[test]
    fn disabled_content_keeps_labels_and_alternatives_with_reasons() {
        let body = plain(&document(4, Cs));
        for phrase in [
            "Ověřovací pole",
            "Ověřit",
            "Ukázkové video",
            "Popis videa",
            "Cvičný rámec",
            "Alternativní text rámce",
            "odeslat vaše údaje",
            "ochraně soukromí",
            "Přehrávač",
        ] {
            assert!(body.contains(phrase), "{phrase}");
        }
    }
    #[test]
    fn link_targets_do_not_break_sentences_or_repeat_identical_urls() {
        let body = plain(&convert(FIXTURES[5].1, Cs));
        assert!(body.contains("stránce překladatelů.\nhttps://slova.example/vystava"));
        let long = plain(&convert(FIXTURES[6].1, Cs));
        assert_eq!(long.matches("https://knihovna.example/katalog/").count(), 1);
    }
    #[test]
    fn visible_url_survives_validation_without_promoting_a_hidden_destination() {
        for lang in [Cs, En] {
            let doc = document(6, lang);
            let url = doc
                .iter()
                .find_map(|block| match block {
                    Block::Paragraph {
                        action: Some(review),
                        runs,
                        ..
                    } if review
                        .address
                        .starts_with("https://knihovna.example/katalog/") =>
                    {
                        assert_eq!(review.label, review.address);
                        assert!(review.label.ends_with("?poradi=autor&jazyk=cs"));
                        assert_eq!(
                            runs.iter().map(|r| r.text.as_str()).collect::<String>(),
                            review.label
                        );
                        Some(review.label.as_str())
                    }
                    _ => None,
                })
                .expect("visible catalog address in the reader");
            assert_eq!(plain(&doc).matches(url).count(), 1);
            let mut sample = convert(
                r#"<p><a href="https://docs.example/page">https://docs.example/page</a></p><p><a href="https://docs.example/private"></a></p>"#,
                lang,
            );
            assert!(validate(&mut sample));
            assert_eq!(citation(&sample), "https://docs.example/page");
        }
    }
    #[test]
    fn invalid_tables_and_depth_have_bounded_fallbacks() {
        let input = "<table><tr><th>Title</th><td colspan='999999999'>Keep this</td></tr></table>";
        assert!(plain(&convert(input, En)).contains("Keep this"));
        assert!(plain(&convert(&"<div>".repeat(90), En)).contains("Nesting limit reached"));
        assert!(plain(&convert(&"x".repeat(5 * 1024 * 1024 + 1), En)).contains("too large"));
    }
}
