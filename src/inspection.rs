//! Inspect the inert DOM before layout. Never resolve external style sheets.
#![forbid(unsafe_code)]
use crate::language::Language;
use scraper::{ElementRef as Element, Html};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub position: usize,
    pub reason: String,
    pub text: String,
    pub preview: bool,
}
#[derive(Default)]
pub(crate) struct Report {
    pub suppressed: HashSet<usize>,
    pub entries: Vec<Finding>,
    pub incomplete: bool,
}
pub(crate) fn key(el: Element<'_>) -> usize {
    std::ptr::from_ref(el.value()).addr()
}
fn joining(c: char) -> bool {
    matches!(c,'\u{0600}'..='\u{08ff}'|'\u{0900}'..='\u{0dff}') && c.is_alphabetic()
}
fn pict(c: char) -> bool {
    matches!(c,'\u{1f000}'..='\u{1faff}'|'\u{2600}'..='\u{27ff}'|'\u{fe0f}')
}
pub(crate) fn mark(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut prev = '\0';
    while let Some(c) = chars.next() {
        let next = chars.peek().copied().unwrap_or_default();
        let legitimate = matches!(c, '\u{200c}' | '\u{200d}')
            && ((joining(prev) && joining(next)) || (c == '\u{200d}' && pict(prev) && pict(next)));
        if !legitimate
            && matches!(c,'\u{00ad}'|'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{e0000}'..='\u{e007f}'|'\u{feff}')
        {
            let _ = write!(out, "[U+{:04X}]", c as u32);
        } else if c.is_control() && !c.is_whitespace() {
            out.push('�')
        } else {
            out.push(c)
        }
        prev = c;
    }
    out
}
type Props = HashMap<String, String>;
fn declarations(css: &str, map: &mut Props) {
    for entry in css.split(';') {
        if let Some((name, value)) = entry.split_once(':') {
            let k = name.trim().to_ascii_lowercase();
            if matches!(
                k.as_str(),
                "display"
                    | "visibility"
                    | "opacity"
                    | "font-size"
                    | "color"
                    | "background"
                    | "background-color"
                    | "position"
                    | "left"
                    | "top"
                    | "text-indent"
                    | "clip"
                    | "clip-path"
                    | "height"
                    | "width"
                    | "max-height"
                    | "max-width"
                    | "overflow"
                    | "mso-hide"
            ) {
                map.insert(
                    k,
                    value
                        .split('!')
                        .next()
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect::<String>()
                        .to_ascii_lowercase(),
                );
            }
        }
    }
}
fn colour(s: &str) -> &str {
    match s {
        "#fff" | "#ffffff" | "rgb(255,255,255)" | "rgba(255,255,255,1)" => "white",
        "#000" | "#000000" | "rgb(0,0,0)" | "rgba(0,0,0,1)" => "black",
        s => s,
    }
}
fn reason(el: Element<'_>, p: &Props, lang: Language) -> Option<&'static str> {
    let v = |k: &str| p.get(k).map(String::as_str).unwrap_or_default();
    let zero = |s: &str| matches!(s, "0" | "0px" | "0%" | "0.0" | "0em" | "0pt");
    let far = |s: &str| {
        s.trim_end_matches("px")
            .parse::<f32>()
            .is_ok_and(|x| x <= -500.)
    };
    let font = v("font-size");
    let small = font
        .strip_suffix("px")
        .and_then(|s| s.parse::<f32>().ok())
        .is_some_and(|x| x <= 1.)
        || zero(font);
    let fg = colour(v("color"));
    let bg = colour(v("background-color"));
    Some(if el.attr("hidden").is_some() {
        "hidden"
    } else if v("display") == "none" {
        "display: none"
    } else if matches!(v("visibility"), "hidden" | "collapse") {
        "visibility: hidden"
    } else if v("mso-hide") == "all" {
        "mso-hide: all"
    } else if zero(v("opacity"))
        || fg == "transparent"
        || (fg.starts_with("rgba(") && fg.ends_with(",0)"))
    {
        lang.pick("Nulová neprůhlednost", "Zero opacity")
    } else if small {
        lang.pick("Písmo do 1 px", "Font size up to 1 px")
    } else if !fg.is_empty() && fg == bg && fg != "inherit" {
        lang.pick("Barva textu splývá s pozadím", "Text matches background")
    } else if (v("overflow") == "hidden"
        && ["width", "height", "max-width", "max-height"]
            .iter()
            .any(|k| zero(v(k))))
        || matches!(
            v("clip").replace("px", "").as_str(),
            "rect(0,0,0,0)" | "rect(0000)"
        )
        || matches!(v("clip-path"), "inset(50%)" | "inset(100%)")
    {
        lang.pick("Úplné oříznutí", "Fully clipped")
    } else if far(v("text-indent"))
        || (matches!(v("position"), "absolute" | "fixed" | "relative")
            && (far(v("left")) || far(v("top"))))
    {
        lang.pick("Mimo viditelnou plochu", "Off screen")
    } else {
        return None;
    })
}
impl Report {
    fn add(&mut self, position: usize, why: &str, raw: &str, preview: bool) {
        if self.entries.len() >= 128 || raw.len() > 32768 {
            self.incomplete = true;
            return;
        }
        self.entries.push(Finding {
            position,
            reason: why.to_owned(),
            text: mark(raw),
            preview,
        })
    }
}
pub(crate) fn inspect(html: &Html, lang: Language) -> Report {
    let mut report = Report::default();
    let mut rules = HashMap::<String, Props>::new();
    for el in html.root_element().descendent_elements() {
        if el.value().name() == "link" {
            report.incomplete = true
        }
        if el.value().name() != "style" {
            continue;
        }
        let css = el.text().collect::<String>();
        for rule in css.split('}') {
            let Some((selectors, body)) = rule.split_once('{') else {
                continue;
            };
            let mut props = Props::new();
            declarations(body, &mut props);
            if props.is_empty() {
                continue;
            }
            for selector in selectors.split(',').map(str::trim) {
                let id = selector.trim_start_matches(['.', '#']);
                if rules.len() >= 512
                    || id.is_empty()
                    || !id
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                {
                    report.incomplete = true;
                    continue;
                }
                rules
                    .entry(selector.to_owned())
                    .or_default()
                    .extend(props.clone());
            }
        }
    }
    let mut colours = HashMap::<usize, (String, String)>::new();
    for (pos, el) in html.root_element().descendent_elements().enumerate() {
        if pos > 40000 {
            report.incomplete = true;
            report.suppressed.insert(key(html.root_element()));
            break;
        }
        let parent = el.parent().and_then(Element::wrap).map(key);
        if parent.is_some_and(|p| report.suppressed.contains(&p)) {
            report.suppressed.insert(key(el));
            continue;
        }
        if matches!(el.value().name(), "script" | "style" | "head" | "template") {
            continue;
        }
        let mut props = Props::new();
        if let Some((fg, bg)) = parent.and_then(|k| colours.get(&k)) {
            props.insert("color".into(), fg.clone());
            props.insert("background-color".into(), bg.clone());
        }
        if let Some(bg) = el.attr("bgcolor") {
            props.insert("background-color".into(), bg.to_ascii_lowercase());
        }
        if let Some(fg) = el.attr("color") {
            props.insert("color".into(), fg.to_ascii_lowercase());
        }
        let mut apply = |s: &str| {
            if let Some(values) = rules.get(s) {
                props.extend(values.clone());
            }
        };
        apply(el.value().name());
        for class in el.value().classes() {
            apply(&format!(".{class}"))
        }
        if let Some(id) = el.attr("id") {
            apply(&format!("#{id}"))
        }
        declarations(el.attr("style").unwrap_or_default(), &mut props);
        if let Some(bg) = props.remove("background")
            && bg != "transparent"
        {
            props.insert("background-color".into(), bg);
        }
        if props
            .values()
            .any(|v| v.contains("var(") || v.contains("calc("))
        {
            report.incomplete = true
        }
        if let Some(why) = reason(el, &props, lang) {
            report.suppressed.insert(key(el));
            let text = el.text().collect::<String>();
            if !text.trim().is_empty() {
                let preview = pos < 30
                    && text.split_whitespace().count() >= 3
                    && text.len() <= 360
                    && matches!(why, "display: none" | "visibility: hidden")
                    && !text.contains("://")
                    && mark(&text) == text;
                report.add(pos + 1, why, &text, preview)
            }
            continue;
        }
        colours.insert(
            key(el),
            (
                props.remove("color").unwrap_or_default(),
                props.remove("background-color").unwrap_or_default(),
            ),
        );
        for raw in el
            .children()
            .filter_map(|n| n.value().as_text().map(|t| t.as_ref()))
            .chain(el.attr("href"))
            .chain(el.attr("alt"))
        {
            if mark(raw) != raw {
                report.add(
                    pos + 1,
                    lang.pick("Neviditelné znaky Unicode", "Invisible Unicode characters"),
                    raw,
                    false,
                )
            }
        }
    }
    report
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_context() {
        for s in ["Žluťoučký", "سلام", "می\u{200c}روم", "👨‍👩‍👧‍👦"] {
            assert_eq!(mark(s), s)
        }
        assert_eq!(
            mark("a\u{200b}b\u{202e}\u{e0041}"),
            "a[U+200B]b[U+202E][U+E0041]"
        );
    }
}
