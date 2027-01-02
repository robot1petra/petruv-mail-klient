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
/// Only field purposes cross the reader boundary. Never collect field values,
/// names, labels or submission destinations for this diagnostic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensitiveFields {
    password: bool,
    code: bool,
    card: bool,
}

impl SensitiveFields {
    fn observe(&mut self, el: Element<'_>) {
        if el.value().name() != "input"
            || el.attr("disabled").is_some()
            || el.attr("readonly").is_some()
        {
            return;
        }
        let kind = el.attr("type").unwrap_or("text").trim();
        if [
            "hidden", "button", "submit", "reset", "image", "radio", "checkbox", "file",
        ]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k))
        {
            return;
        }
        if el
            .ancestors()
            .filter_map(Element::wrap)
            .take(64)
            .any(|a| a.value().name() == "template")
        {
            return;
        }
        self.password |= kind.eq_ignore_ascii_case("password");
        for token in el
            .attr("autocomplete")
            .unwrap_or_default()
            .split_ascii_whitespace()
        {
            self.password |= token.eq_ignore_ascii_case("current-password")
                || token.eq_ignore_ascii_case("new-password");
            self.code |= token.eq_ignore_ascii_case("one-time-code");
            self.card |=
                token.eq_ignore_ascii_case("cc-number") || token.eq_ignore_ascii_case("cc-csc");
        }
    }

    pub(crate) fn warning(self, lang: Language) -> Option<String> {
        let mut fields = Vec::new();
        if self.password {
            fields.push(lang.pick("heslo", "password"));
        }
        if self.code {
            fields.push(lang.pick("jednorázový kód", "one-time code"));
        }
        if self.card {
            fields.push(lang.pick("údaje platební karty", "payment card details"));
        }
        if fields.is_empty() {
            return None;
        }
        Some(format!(
            "{} · {}\n{}",
            lang.pick("Zablokovaná pole", "Blocked fields"),
            fields.join(", "),
            lang.pick(
                "Citlivé údaje nezadávejte z e-mailu. Otevřete službu přímo.",
                "Do not enter sensitive details from an email. Open the service directly."
            )
        ))
    }
}

#[derive(Default)]
pub(crate) struct Report {
    pub fields: SensitiveFields,
    pub typography: HashMap<usize, Typography>,
    // Text-node addresses are valid only during this immutable DOM conversion.
    pub joins: HashMap<usize, usize>,
    // Addresses of whole elements or individual text nodes in the same DOM.
    pub suppressed: HashSet<usize>,
    pub entries: Vec<Finding>,
    pub incomplete: bool,
}
pub(crate) fn key(el: Element<'_>) -> usize {
    std::ptr::from_ref(el.value()).addr()
}
// Share the label selection with the reader. A control's internal name and
// ordinary input values are not captions and must never enter the report.
pub(crate) fn caption(el: Element<'_>) -> Option<&str> {
    let tag = el.value().name();
    if tag == "input" {
        let kind = el.attr("type").unwrap_or_default();
        if kind.eq_ignore_ascii_case("hidden") {
            return None;
        }
        if ["submit", "reset", "button"]
            .iter()
            .any(|t| kind.eq_ignore_ascii_case(t))
            && let Some(value) = el.attr("value").filter(|v| !v.trim().is_empty())
        {
            return Some(value);
        }
    }
    if !matches!(
        tag,
        "img"
            | "a"
            | "form"
            | "button"
            | "select"
            | "textarea"
            | "input"
            | "iframe"
            | "object"
            | "embed"
            | "svg"
            | "audio"
            | "video"
            | "canvas"
            | "math"
    ) {
        return None;
    }
    ["alt", "aria-label", "title", "placeholder"]
        .into_iter()
        .filter_map(|k| el.attr(k))
        .find(|v| !v.trim().is_empty())
}
fn joining(c: char) -> bool {
    matches!(c,'\u{0600}'..='\u{08ff}'|'\u{0900}'..='\u{0dff}') && c.is_alphabetic()
}
fn pict(c: char) -> bool {
    matches!(c,'\u{1f000}'..='\u{1faff}'|'\u{2600}'..='\u{27ff}'|'\u{fe0f}')
}
pub(crate) fn mark(input: &str) -> String {
    mark_with(input, true, |_, _| {})
}
pub(crate) fn mark_identifier(input: &str) -> String {
    mark_with(input, false, |_, _| {})
}
pub(crate) fn join_edge(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}' | '\u{e0000}'..='\u{e007f}')
}
// Unicode emoji-sequences.txt, RGI_Emoji_Tag_Sequence. Match the complete
// suffix including CANCEL TAG. Never extend the exception to adjacent tags.
const FLAG_TAGS: [&str; 3] = [
    "\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    "\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];
fn mark_with(input: &str, prose: bool, mut found: impl FnMut(usize, char)) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    let mut prev = '\0';
    let mut flag_end = 0;
    while let Some((offset, c)) = chars.next() {
        if prose && c == '\u{1f3f4}' {
            let start = offset + c.len_utf8();
            if let Some(tags) = FLAG_TAGS
                .iter()
                .find(|tags| input[start..].starts_with(**tags))
            {
                flag_end = start + tags.len();
            }
        }
        let next = chars.peek().map(|&(_, c)| c).unwrap_or_default();
        let legitimate = offset < flag_end
            || prose
                && matches!(c, '\u{200c}' | '\u{200d}')
                && ((joining(prev) && joining(next))
                    || (c == '\u{200d}' && pict(prev) && pict(next)));
        if !legitimate
            && matches!(c,'\u{00ad}'|'\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{e0000}'..='\u{e007f}'|'\u{feff}')
        {
            found(offset, c);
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Locations {
    pub total: usize,
    pub entries: Vec<(usize, usize, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainText {
    pub text: String,
    pub(crate) locations: Locations,
}
impl From<&str> for PlainText {
    fn from(raw: &str) -> Self {
        // Count original Unicode scalars, not bytes or the expanded [U+…] labels.
        // Normalize line breaks before counting so CRLF is one line boundary.
        let normalized = raw
            .replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
        let mut locations = Locations::default();
        let (mut line, mut column, mut start) = (1, 1, 0);
        let text = mark_with(&normalized, true, |offset, c| {
            locations.total += 1;
            if locations.entries.len() < 128 {
                for ch in normalized[start..offset].chars() {
                    if ch == '\n' {
                        line += 1;
                        column = 1;
                    } else {
                        column += 1;
                    }
                }
                locations.entries.push((line, column, c as u32));
                start = offset;
            }
        });
        Self {
            text: text.replace(|c: char| c.is_control() && !matches!(c, '\n' | '\t'), "�"),
            locations,
        }
    }
}
type Props = HashMap<String, String>;
// Compare importance, selector specificity, then source position.
type Rules<T = String> = HashMap<String, ((bool, u8, usize), T)>;
// Only these native choices survive the DOM pass. Keep the selector budget
// separate so decorative rules cannot crowd out visibility checks.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Typography {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub centered: Option<bool>,
    pub size: Option<TextSize>,
    pub spacing: Option<Spacing>,
    pub heavy_face: Option<bool>,
    pub underline: bool,
    pub emphasis: bool,
    pub image_space: Option<(u16, u16)>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Spacing {
    #[default]
    Collapse,
    Lines,
    Preserve,
    Inherit,
}

#[derive(Clone, Copy)]
enum Hint {
    Flag(bool),
    Space(Spacing),
}

fn priority(raw: &str) -> (&str, bool) {
    match raw.rsplit_once('!') {
        Some((v, flag)) if flag.trim().eq_ignore_ascii_case("important") => (v.trim(), true),
        _ => (raw.trim(), false),
    }
}

// Keep a weight hint only. The client never loads a font from a message.
fn heavy_face(value: &str) -> bool {
    let first = value
        .split(',')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches(['\'', '"'])
        .to_ascii_lowercase();
    [
        " semibold",
        " semi bold",
        " semi-bold",
        " bold",
        " demi bold",
    ]
    .iter()
    .any(|suffix| first.ends_with(suffix))
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TextSize {
    Small,
    Body,
    Compact,
    Heading,
    Large,
}
impl TextSize {
    fn classify(px: f64) -> Option<Self> {
        match px {
            8.0..=13.0 => Some(Self::Small),
            21.0..25.0 => Some(Self::Compact),
            25.0..34.0 => Some(Self::Heading),
            34.0..=96.0 => Some(Self::Large),
            8.0..=96.0 => Some(Self::Body),
            _ => None,
        }
    }
}

fn typography_rules(css: &str, order: usize) -> Rules<Hint> {
    use Hint::{Flag, Space};
    let mut result = Rules::<Hint>::new();
    for (name, raw) in css.split(';').filter_map(|s| s.split_once(':')) {
        let name = name.trim().to_ascii_lowercase();
        if !matches!(
            name.as_str(),
            "font-weight"
                | "font-style"
                | "text-align"
                | "white-space"
                | "font-family"
                | "text-decoration"
                | "text-decoration-line"
                | "border"
                | "border-style"
        ) {
            continue;
        }
        let (raw, important) = priority(raw);
        if raw.is_empty() || raw.len() > 1024 || raw.contains('!') {
            continue;
        }
        let value = raw.to_ascii_lowercase();
        let name = match name.as_str() {
            "text-decoration" => "text-decoration-line".to_owned(),
            "border" => "border-style".to_owned(),
            _ => name,
        };
        let on = match (name.as_str(), value.as_str()) {
            ("font-weight", "bold" | "bolder" | "600" | "700" | "800" | "900")
            | ("font-style", "italic" | "oblique")
            | ("text-align", "center") => Flag(true),
            ("font-weight", "normal" | "lighter" | "100" | "200" | "300" | "400" | "500")
            | ("font-style", "normal")
            | ("text-align", "left" | "start" | "right" | "end" | "justify") => Flag(false),
            ("white-space", "pre" | "pre-wrap" | "break-spaces") => Space(Spacing::Preserve),
            ("white-space", "pre-line") => Space(Spacing::Lines),
            ("white-space", "normal" | "nowrap" | "initial") => Space(Spacing::Collapse),
            ("white-space", "inherit" | "unset") => Space(Spacing::Inherit),
            ("font-family", "inherit" | "unset") => continue,
            ("font-family", v) => Flag(heavy_face(v)),
            ("text-decoration-line", v) => {
                Flag(v.split_ascii_whitespace().any(|w| w == "underline"))
            }
            ("border-style", v) => Flag(v.split_ascii_whitespace().any(|w| w == "solid")),
            _ => continue,
        };
        if result
            .get(&name)
            .is_none_or(|((old, _, _), _)| important || !*old)
        {
            result.insert(name, ((important, 0, order), on));
        }
    }
    result
}
fn cascade<T: Clone>(dst: &mut Rules<T>, src: &Rules<T>, specificity: u8) {
    for (prop, ((important, _, position), value)) in src {
        let rank = (*important, specificity, *position);
        if dst.get(prop).is_none_or(|(old, _)| rank >= *old) {
            dst.insert(prop.clone(), (rank, value.clone()));
        }
    }
}
// Expand the shorthand before cascading. Each physical axis may have a
// different winning rule, even within a single inline style.
fn overflow_axes(name: &str, raw: &str) -> Option<[Option<&'static str>; 2]> {
    let mut parts = raw.split_ascii_whitespace();
    let parse = |value: &str| match value {
        "clip" => Some("clip"),
        "hidden" => Some("hidden"),
        "visible" => Some("visible"),
        "scroll" => Some("scroll"),
        "auto" => Some("auto"),
        _ => None,
    };
    if matches!(raw, "initial" | "unset") {
        return overflow_axes(name, "visible");
    }
    let first = parse(parts.next()?)?;
    let second = parts.next();
    if parts.next().is_some() {
        return None;
    }
    match (name, second) {
        ("overflow", Some(y)) => Some([Some(first), Some(parse(y)?)]),
        ("overflow", None) => Some([Some(first); 2]),
        ("overflow-x", None) => Some([Some(first), None]),
        ("overflow-y", None) => Some([None, Some(first)]),
        _ => None,
    }
}

fn declarations(css: &str, map: &mut Rules, order: usize, incomplete: &mut bool) {
    if css.contains("/*") || css.contains('\\') || css.to_ascii_lowercase().contains("@import") {
        *incomplete = true;
    }
    for entry in css.split(';') {
        if let Some((name, value)) = entry.split_once(':') {
            let k = name.trim().to_ascii_lowercase();
            if matches!(k.as_str(), "overflow" | "overflow-x" | "overflow-y") {
                let (raw, important) = priority(value);
                if raw.len() > 1024 {
                    *incomplete = true;
                    continue;
                }
                let Some(axes) = overflow_axes(&k, &raw.to_ascii_lowercase()) else {
                    *incomplete = true;
                    continue;
                };
                for (axis, value) in ["overflow-x", "overflow-y"].into_iter().zip(axes) {
                    if let Some(value) = value
                        && map
                            .get(axis)
                            .is_none_or(|((old, _, _), _)| important || !*old)
                    {
                        map.insert(axis.to_owned(), ((important, 0, order), value.to_owned()));
                    }
                }
                continue;
            }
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
                    | "mso-hide"
            ) {
                let (value, important) = priority(value);
                let value = if matches!(
                    k.as_str(),
                    "clip"
                        | "clip-path"
                        | "color"
                        | "background-color"
                        | "background"
                        | "font-size"
                ) {
                    value.trim().to_ascii_lowercase()
                } else {
                    value
                        .split_whitespace()
                        .collect::<String>()
                        .to_ascii_lowercase()
                };
                let key = if k == "background" {
                    "background-color".to_string()
                } else {
                    k
                };
                if value.len() > 1024 {
                    *incomplete = true;
                    continue;
                }
                if !value.is_empty()
                    && map
                        .get(&key)
                        .is_none_or(|((old, _, _), _)| important || !*old)
                {
                    map.insert(key, ((important, 0, order), value));
                }
            }
        }
    }
}
// Compare opaque colours by their components, never by concatenating
// whitespace-separated channels. Keep alpha separate from the RGB bytes.
pub(crate) fn opaque_colour(s: &str) -> bool {
    !s.is_empty() && matches!(colour(&s.to_ascii_lowercase()), Some((_, 1.)))
}
fn colour(s: &str) -> Option<([u8; 3], f64)> {
    fn component(value: &str, scale: f64) -> Option<f64> {
        let v = match value.trim().strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok()? / 100.,
            None => value.trim().parse::<f64>().ok()? / scale,
        };
        v.is_finite().then(|| v.clamp(0., 1.))
    }
    let s = s.trim();
    if s == "transparent" {
        return Some(([0; 3], 0.));
    }
    if let Ok((r, g, b)) = cssparser::color::parse_named_color(s) {
        return Some(([r, g, b], 1.));
    }
    if let Some(hex) = s.strip_prefix('#') {
        if !matches!(hex.len(), 3 | 4 | 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut bytes = [255; 4];
        let step = if hex.len() <= 4 { 1 } else { 2 };
        for (byte, chunk) in bytes.iter_mut().zip(hex.as_bytes().chunks_exact(step)) {
            let value = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
            *byte = if step == 1 { value * 17 } else { value };
        }
        let [r, g, b, a] = bytes;
        return Some(([r, g, b], f64::from(a) / 255.));
    }
    let (function, args) = s.strip_suffix(')')?.split_once('(')?;
    let (channels, alpha) = if args.contains(',') {
        let mut values = args.split(',');
        let channels = [values.next()?, values.next()?, values.next()?];
        let alpha = values.next().unwrap_or("1");
        if values.next().is_some() {
            return None;
        }
        (channels, alpha)
    } else {
        let (rgb, alpha) = args.split_once('/').unwrap_or((args, "1"));
        let mut values = rgb.split_whitespace();
        let channels = [values.next()?, values.next()?, values.next()?];
        if values.next().is_some() {
            return None;
        }
        (channels, alpha)
    };
    let [r, g, b] = channels;
    if matches!(function, "hsl" | "hsla") {
        let angle = r.trim();
        let (number, period) = [
            ("deg", 360.),
            ("grad", 400.),
            ("turn", 1.),
            ("rad", std::f64::consts::TAU),
        ]
        .into_iter()
        .find_map(|(unit, period)| angle.strip_suffix(unit).map(|n| (n, period)))
        .unwrap_or((angle, 360.));
        let hue = number.parse::<f64>().ok()?;
        if !hue.is_finite() || !g.trim().ends_with('%') || !b.trim().ends_with('%') {
            return None;
        }
        let sector = hue.rem_euclid(period) / period * 12.;
        let light = component(b, 1.)?;
        let amplitude = component(g, 1.)? * light.min(1. - light);
        let channel = |offset: f64| {
            let k = (sector + offset) % 12.;
            ((light - amplitude * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u8
        };
        return Some((
            [channel(0.), channel(8.), channel(4.)],
            component(alpha, 1.)?,
        ));
    }
    if !matches!(function, "rgb" | "rgba") {
        return None;
    }
    let byte = |v| Some((component(v, 255.)? * 255.).round() as u8);
    Some(([byte(r)?, byte(g)?, byte(b)?], component(alpha, 1.)?))
}
fn same_colour(fg: &str, bg: &str) -> bool {
    match (colour(fg), colour(bg)) {
        (Some((ink, _)), Some((paper, 1.))) => ink == paper,
        (None, None) => {
            !fg.is_empty()
                && fg == bg
                && !matches!(fg, "inherit" | "initial" | "unset" | "currentcolor")
        }
        _ => false,
    }
}
// Percentage offsets that consume an entire axis leave no visible area.
fn clipped(value: &str) -> Option<bool> {
    if value.is_empty() || value == "none" {
        return Some(false);
    }
    let mut offsets = [0.; 4];
    let mut count = 0;
    for part in value
        .strip_prefix("inset(")?
        .strip_suffix(')')?
        .split_whitespace()
    {
        let n = match part {
            "0" | "0px" => 0.,
            _ => part.strip_suffix('%')?.parse::<f64>().ok()?,
        };
        if !n.is_finite() {
            return None;
        }
        *offsets.get_mut(count)? = n;
        count += 1;
    }
    let [t, r, b, l] = offsets;
    Some(match count {
        1 => t >= 50.,
        2 => t >= 50. || r >= 50.,
        3 => t + b >= 100. || r >= 50.,
        4 => t + b >= 100. || r + l >= 100.,
        _ => return None,
    })
}
// Legacy rect() specifies edge coordinates, not inset distances.
fn empty_rect(value: &str) -> Option<bool> {
    if matches!(value, "" | "auto") {
        return Some(false);
    }
    let args = value.strip_prefix("rect(")?.strip_suffix(')')?;
    let mut edges = [0.; 4];
    let mut count = 0;
    let separated = args.contains(',');
    for token in args.split(|c: char| {
        if separated {
            c == ','
        } else {
            c.is_ascii_whitespace()
        }
    }) {
        if !separated && token.is_empty() {
            continue;
        }
        let token = token.trim();
        let number = token
            .strip_suffix("px")
            .unwrap_or(token)
            .parse::<f64>()
            .ok()?;
        if !number.is_finite() || (number != 0. && !token.ends_with("px")) {
            return None;
        }
        *edges.get_mut(count)? = number;
        count += 1;
    }
    let [top, right, bottom, left] = edges;
    (count == 4).then_some(bottom <= top || right <= left)
}
fn transparent(fg: &str) -> bool {
    matches!(colour(fg), Some((_, 0.)))
}
fn zero(s: &str) -> bool {
    let v = ["px", "%", "rem", "em", "pt"]
        .into_iter()
        .find_map(|unit| s.strip_suffix(unit))
        .unwrap_or(s);
    v.parse::<f32>() == Ok(0.)
}
// Use a stable reference in the inert document, independent of display DPI.
const INITIAL_FONT: f64 = 16.;
fn font_pixels(font: &str, parent: f64, root: f64, incomplete: &mut bool) -> Option<f64> {
    if matches!(font, "" | "inherit" | "unset") {
        return None;
    }
    if font.parse::<f64>() == Ok(0.) {
        return Some(0.);
    }
    for (unit, scale) in [
        ("px", 1.),
        ("pt", 4. / 3.),
        ("pc", 16.),
        ("in", 96.),
        ("mm", 96. / 25.4),
        ("cm", 96. / 2.54),
        ("q", 96. / 101.6),
        ("rem", root),
        ("em", parent),
        ("%", parent / 100.),
    ] {
        if let Some(raw) = font.strip_suffix(unit) {
            if let Ok(number) = raw.parse::<f64>()
                && number >= 0.
                && (number * scale).is_finite()
            {
                // Preserve the conservative treatment of a hidden ancestor.
                if parent <= 1. && matches!(unit, "em" | "%" | "rem") && number != 0. {
                    *incomplete = true;
                    return None;
                }
                return Some(number * scale);
            }
            break;
        }
    }
    *incomplete = true;
    None
}
fn subtree_reason(el: Element<'_>, p: &Props, lang: Language) -> Option<&'static str> {
    let v = |k: &str| p.get(k).map(String::as_str).unwrap_or_default();
    // CSS Overflow 3: visible computes to auto opposite a scrollable axis.
    let clips = |axis, other| {
        matches!(v(axis), "hidden" | "clip" | "scroll" | "auto")
            || matches!(v(other), "hidden" | "scroll" | "auto")
    };
    let far = |s: &str| {
        s.trim_end_matches("px")
            .parse::<f32>()
            .is_ok_and(|x| x <= -500.)
    };
    Some(
        if matches!(
            el.value().name(),
            "defs" | "symbol" | "clipPath" | "mask" | "pattern" | "marker" | "metadata"
        ) && el.value().name.ns.as_ref() == "http://www.w3.org/2000/svg"
        {
            lang.pick("Interní definice SVG", "Internal SVG definition")
        } else if el.attr("hidden").is_some() {
            lang.pick("Prvek má nastavené skrytí", "Element marked as hidden")
        } else if v("display") == "none" {
            lang.pick(
                "Styl vypíná zobrazení prvku",
                "Style removes the element from view",
            )
        } else if matches!(v("visibility"), "hidden" | "collapse") {
            lang.pick("Styl skrývá obsah prvku", "Style hides the content")
        } else if v("mso-hide") == "all" {
            lang.pick("Skryto pro Outlook", "Hidden in Outlook")
        } else if zero(v("opacity")) {
            lang.pick("Nulová neprůhlednost", "Zero opacity")
        } else if (clips("overflow-x", "overflow-y") && (zero(v("width")) || zero(v("max-width"))))
            || (clips("overflow-y", "overflow-x") && (zero(v("height")) || zero(v("max-height"))))
            || empty_rect(v("clip")) == Some(true)
            || clipped(v("clip-path")) == Some(true)
        {
            lang.pick("Úplné oříznutí", "Fully clipped")
        } else if far(v("text-indent"))
            || (matches!(v("position"), "absolute" | "fixed" | "relative")
                && (far(v("left")) || far(v("top"))))
        {
            lang.pick("Mimo viditelnou plochu", "Off screen")
        } else {
            return None;
        },
    )
}
// Colour can be overridden on a child. This is different from an
// ancestor with opacity:0, clipping, or display:none.
fn ink_reason(p: &Props, lang: Language) -> Option<&'static str> {
    let fg = p.get("color")?;
    if transparent(fg) {
        Some(lang.pick("Nulová neprůhlednost", "Zero opacity"))
    } else if p
        .get("background-color")
        .is_some_and(|bg| same_colour(fg, bg))
    {
        Some(lang.pick("Barva textu splývá s pozadím", "Text matches background"))
    } else {
        None
    }
}

fn text_container(el: Element<'_>) -> bool {
    matches!(
        el.value().name(),
        "html"
            | "body"
            | "main"
            | "article"
            | "section"
            | "header"
            | "footer"
            | "p"
            | "div"
            | "span"
            | "strong"
            | "em"
            | "b"
            | "i"
            | "font"
            | "center"
            | "blockquote"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
    ) && el.child_elements().next().is_some()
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
    let mut rules = HashMap::<String, Rules>::new();
    let mut typography = HashMap::<String, Rules<Hint>>::new();
    let mut order = 0usize;
    for el in html.root_element().descendent_elements() {
        if el.value().name() == "link" {
            report.incomplete = true
        }
        if el.value().name() != "style" {
            continue;
        }
        let css = el.text().collect::<String>();
        if css.to_ascii_lowercase().contains("@import") {
            report.incomplete = true;
        }
        for rule in css.split('}') {
            let Some((selectors, body)) = rule.split_once('{') else {
                continue;
            };
            order += 1;
            let mut props = Rules::new();
            declarations(body, &mut props, order, &mut report.incomplete);
            let hints = typography_rules(body, order);
            if props.is_empty() && hints.is_empty() {
                continue;
            }
            for selector in selectors.split(',').map(str::trim) {
                let id = selector.strip_prefix(['.', '#']).unwrap_or(selector);
                if id.is_empty()
                    || !id
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                {
                    report.incomplete |= !props.is_empty();
                    continue;
                }
                let selector = if selector.starts_with(['.', '#']) {
                    selector.to_owned()
                } else {
                    selector.to_ascii_lowercase()
                };
                if !hints.is_empty()
                    && (typography.len() < 512 || typography.contains_key(&selector))
                {
                    cascade(typography.entry(selector.clone()).or_default(), &hints, 0);
                }
                if !props.is_empty() {
                    if rules.len() >= 512 {
                        report.incomplete = true;
                        continue;
                    }
                    cascade(rules.entry(selector).or_default(), &props, 0);
                }
            }
        }
    }
    let mut visible_body = false;
    let mut hidden_ink = HashMap::new();
    let mut font_sizes = HashMap::new();
    let mut root_font = INITIAL_FONT;
    let mut colours = HashMap::<usize, (String, String)>::new();
    for (pos, el) in html.root_element().descendent_elements().enumerate() {
        if pos > 40000 {
            report.incomplete = true;
            report.suppressed.insert(key(html.root_element()));
            break;
        }
        // A form hidden by the sender still contains a sensitive control.
        report.fields.observe(el);
        let parent = el.parent().and_then(Element::wrap).map(key);
        if parent.is_some_and(|p| report.suppressed.contains(&p)) {
            report.suppressed.insert(key(el));
            if el.value().name() == "img"
                && let Some(label) = caption(el)
            {
                report.add(
                    pos + 1,
                    lang.pick("Obrázek ve skrytém prvku", "Image in hidden element"),
                    label,
                    false,
                );
            }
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
        let mut selected = Rules::new();
        let mut hints = Rules::<Hint>::new();
        let mut apply = |s: &str, specificity| {
            if let Some(values) = typography.get(s) {
                cascade(&mut hints, values, specificity);
            }
            if let Some(values) = rules.get(s) {
                cascade(&mut selected, values, specificity);
            }
        };
        apply(el.value().name(), 1);
        for class in el.value().classes() {
            apply(&format!(".{class}"), 2)
        }
        if let Some(id) = el.attr("id") {
            apply(&format!("#{id}"), 3)
        }
        let mut inline = Rules::new();
        declarations(
            el.attr("style").unwrap_or_default(),
            &mut inline,
            order + 1,
            &mut report.incomplete,
        );
        cascade(&mut selected, &inline, 4);
        if let Some(style) = el.attr("style") {
            cascade(&mut hints, &typography_rules(style, order + 1), 4);
        }
        let parent_font = parent
            .and_then(|id| font_sizes.get(&id).copied())
            .unwrap_or(INITIAL_FONT);
        let size = selected
            .get("font-size")
            .and_then(|(_, v)| font_pixels(v, parent_font, root_font, &mut report.incomplete));
        let computed = size.unwrap_or(parent_font);
        if el == html.root_element() {
            root_font = computed;
        }
        font_sizes.insert(key(el), computed);
        let size = size.and_then(TextSize::classify);
        let face = el.attr("face");
        let background = matches!(el.value().name(), "a" | "td")
            && selected
                .get("background-color")
                .map_or_else(|| el.attr("bgcolor").is_some(), |(_, v)| opaque_colour(v));
        let image_space = if el.value().name() == "img" {
            let dimension = |key: &str| selected.get(key).map_or("", |(_, v)| v.as_str());
            crate::html::image_space::hint(
                el,
                dimension("width"),
                dimension("height"),
                dimension("max-width"),
            )
        } else {
            None
        };
        if !hints.is_empty()
            || size.is_some()
            || face.is_some()
            || background
            || image_space.is_some()
        {
            let flag = |name: &str| match hints.get(name) {
                Some((_, Hint::Flag(value))) => Some(*value),
                _ => None,
            };
            report.typography.insert(
                key(el),
                Typography {
                    bold: flag("font-weight"),
                    italic: flag("font-style"),
                    centered: flag("text-align"),
                    size,
                    heavy_face: flag("font-family").or_else(|| face.map(heavy_face)),
                    spacing: match hints.get("white-space") {
                        Some((_, Hint::Space(value))) => Some(*value),
                        _ => None,
                    },
                    underline: flag("text-decoration-line") == Some(true),
                    emphasis: background || flag("border-style") == Some(true),
                    image_space,
                },
            );
        }
        // Resolve ink before paper regardless of declaration or HashMap order.
        // A child's color must not change its ancestor's painted background.
        let inherited = parent.and_then(|id| colours.get(&id));
        if let Some((_, value)) = selected.remove("color") {
            let ink = match value.as_str() {
                "currentcolor" | "inherit" | "unset" => {
                    inherited.map(|v| v.0.clone()).unwrap_or_default()
                }
                _ => value,
            };
            props.insert("color".into(), ink);
        }
        if let Some((_, value)) = selected.remove("background-color") {
            let behind = inherited.map_or("", |v| v.1.as_str());
            let paper = if value == "currentcolor" {
                let ink = props.entry("color".into()).or_default();
                if ink.is_empty() {
                    // Symbolic equality only. Never assume a particular Windows theme.
                    *ink = "canvastext".into();
                }
                ink.clone()
            } else {
                value
            };
            let paper = if matches!(paper.as_str(), "inherit" | "initial" | "unset")
                || transparent(&paper)
            {
                behind.to_owned()
            } else if let Some((front, alpha)) = colour(&paper)
                && alpha < 1.
                && let Some((back, 1.)) = colour(behind)
            {
                let [r, g, b] = std::array::from_fn(|i| {
                    (f64::from(front[i]) * alpha + f64::from(back[i]) * (1. - alpha)).round() as u8
                });
                format!("#{r:02x}{g:02x}{b:02x}")
            } else {
                paper
            };
            props.insert("background-color".into(), paper);
        }
        for (k, (_, value)) in selected {
            props.insert(k, value);
        }
        if ["color", "background-color"]
            .iter()
            .filter_map(|k| props.get(*k))
            .any(|v| (v.contains('(') || v.starts_with('#')) && colour(v).is_none())
            || props.get("clip-path").is_some_and(|v| clipped(v).is_none())
            || props.get("clip").is_some_and(|v| empty_rect(v).is_none())
            || props
                .values()
                .any(|v| v.contains("var(") || v.contains("calc("))
        {
            report.incomplete = true
        }
        let subtree = subtree_reason(el, &props, lang);
        let mut ink = ink_reason(&props, lang);
        if ink.is_none() && let Some(&why) = parent.and_then(|k| hidden_ink.get(&k))
            // Unknown colour syntax cannot establish that the text became visible.
            && (props.get("color").and_then(|v| colour(v)).is_none()
                || props.get("background-color").is_some_and(|v| !v.is_empty() && !matches!(colour(v), Some((_, 1.)))))
        {
            report.incomplete = true;
            ink = Some(why);
        }
        let small = computed <= 1.;
        let hidden_text = if small {
            Some(lang.pick("Písmo do 1 px", "Font size up to 1 px"))
        } else {
            ink
        };
        if subtree.is_none()
            && let Some(why) = hidden_text
            && text_container(el)
        {
            if let Some(reason) = ink {
                hidden_ink.insert(key(el), reason);
            }
            // Suppress only the direct text. Each descendant inherits these
            // colours before applying its own cascade. Skip the Unicode join
            // path for hidden nodes, as a finding already contains marked text.
            for node in el.children().filter_map(|n| n.value().as_text()) {
                if !node.trim().is_empty() {
                    report.suppressed.insert(std::ptr::from_ref(node).addr());
                    report.add(pos + 1, why, node, false);
                }
            }
            colours.insert(
                key(el),
                (
                    props.remove("color").unwrap_or_default(),
                    props.remove("background-color").unwrap_or_default(),
                ),
            );
            continue;
        }
        if let Some(why) = subtree.or(hidden_text) {
            report.suppressed.insert(key(el));
            if el.value().name() == "img"
                && let Some(label) = caption(el)
            {
                report.add(pos + 1, why, label, false);
            }
            let text = el.text().collect::<String>();
            if !text.trim().is_empty() {
                let preview = !visible_body
                    && pos < 30
                    && el.attr("href").is_none()
                    && text.split_whitespace().count() >= 3
                    && text.len() <= 360
                    && el.attr("hidden").is_none()
                    && (props.get("display").is_some_and(|v| v == "none")
                        || props.get("visibility").is_some_and(|v| v == "hidden"))
                    && !el.descendent_elements().any(|e| e.attr("href").is_some())
                    && !text.contains("://")
                    && mark(&text) == text;
                report.add(pos + 1, why, &text, preview)
            }
            continue;
        }
        if !matches!(el.value().name(), "title" | "meta" | "link")
            && el
                .children()
                .any(|n| n.value().as_text().is_some_and(|v| !v.trim().is_empty()))
        {
            visible_body = true;
        }
        colours.insert(
            key(el),
            (
                props.remove("color").unwrap_or_default(),
                props.remove("background-color").unwrap_or_default(),
            ),
        );
        for (raw, node) in el
            .children()
            .filter_map(|n| {
                n.value()
                    .as_text()
                    .map(|t| (t.as_ref(), Some(std::ptr::from_ref(t).addr())))
            })
            .chain(caption(el).map(|v| (v, None)))
        {
            if mark(raw) != raw {
                let index = report.entries.len();
                report.add(
                    pos + 1,
                    lang.pick("Neviditelné znaky Unicode", "Invisible Unicode characters"),
                    raw,
                    false,
                );
                if let Some(id) = node
                    && report.entries.len() > index
                    && (raw.starts_with(join_edge) || raw.ends_with(join_edge))
                {
                    report.joins.insert(id, index);
                }
            }
        }
        if let Some(href) = el.attr("href") {
            let marked = mark_identifier(href);
            if marked != href {
                report.add(
                    pos + 1,
                    lang.pick(
                        "Neviditelné znaky v cíli odkazu",
                        "Invisible characters in link target",
                    ),
                    &marked,
                    false,
                );
            }
        }
    }
    report
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_regional_flags_are_prose() {
        for tags in FLAG_TAGS {
            let flag = format!("\u{1f3f4}{tags}");
            let p = PlainText::from(format!("{flag}\u{e0041}").as_str());
            assert_eq!(p.text, format!("{flag}[U+E0041]"));
            assert_eq!(p.locations.entries, [(1, 8, 0xe0041)]);
            assert_eq!(mark_identifier(&flag).matches("[U+").count(), 6);
            assert_eq!(mark(tags).matches("[U+").count(), 6);
            assert_eq!(
                mark(flag.trim_end_matches('\u{e007f}'))
                    .matches("[U+")
                    .count(),
                5
            );
        }
        assert_eq!(
            mark("\u{1f3f4}\u{e0041}\u{e007f}"),
            "\u{1f3f4}[U+E0041][U+E007F]"
        );
    }

    #[test]
    fn flag_split_by_inline_emphasis_survives_validation_and_quotation() {
        use crate::html::{Block, citation, convert, validate};
        for tags in FLAG_TAGS {
            let flag = format!("\u{1f3f4}{tags}");
            for cut in (4..flag.len()).step_by(4) {
                let input = format!("<p>Test {}<b>{}</b> text</p>", &flag[..cut], &flag[cut..]);
                let mut blocks = convert(&input, Language::Cs);
                assert!(validate(&mut blocks));
                assert_eq!(citation(&blocks), format!("Test {flag} text"));
                assert!(!blocks.iter().any(|b| matches!(b, Block::Inspection { .. })));
            }
        }
    }

    #[test]
    fn prose_exceptions_never_authorize_invisible_characters_in_urls() {
        use crate::html::{Block, citation, convert, validate};
        for (text, code) in [
            ("👩‍💻", "[U+200D]"),
            ("می‌روم", "[U+200C]"),
            (
                "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
                "[U+E0067]",
            ),
        ] {
            let input = format!("<p><a href='https://studio.example/{text}'>{text}</a></p>");
            let mut blocks = convert(&input, Language::En);
            assert!(validate(&mut blocks));
            assert_eq!(citation(&blocks), text);
            assert!(
                blocks
                    .iter()
                    .any(|b| matches!(b,Block::Link(link) if link.reviews.is_empty()))
            );
            assert!(blocks.iter().any(|b|matches!(b,Block::Inspection{entries,..} if entries.len()==1 && entries[0].text.contains(code))));
        }
    }
    #[test]
    fn plain_locations_use_original_columns_and_ignore_literal_labels() {
        let p = PlainText::from("č😀\u{200b}\u{202e}\r\ně\u{e0041}\u{2028}\u{2060}\r[U+200B]");
        assert_eq!(
            p.locations.entries,
            [
                (1, 3, 0x200b),
                (1, 4, 0x202e),
                (2, 2, 0xe0041),
                (3, 1, 0x2060)
            ]
        );
        assert_eq!(
            p.text,
            "č😀[U+200B][U+202E]\ně[U+E0041]\n[U+2060]\n[U+200B]"
        );
        let normal = "Čeština سلام می‌روم 👨‍👩‍👧‍👦 [U+202E]";
        let p = PlainText::from(normal);
        assert_eq!(p.text, normal);
        assert_eq!(p.locations.total, 0);
    }
    #[test]
    fn long_plain_input_bounds_panel_without_losing_markers() {
        let p = PlainText::from("\u{200b}".repeat(257).as_str());
        assert_eq!(p.locations.total, 257);
        assert_eq!(p.locations.entries.len(), 128);
        assert_eq!(p.text, "[U+200B]".repeat(257));
    }
    #[test]
    fn equivalent_colours_and_alpha_are_checked_before_quoting() {
        for (a, b) in [
            ("hsla(120deg,100%,50%,.5)", "lime"),
            ("hsl(-120 100% 50%)", "#00f"),
            ("hsl(.5turn 100% 50%)", "cyan"),
            ("hsl(200grad 100% 50%)", "#0ff"),
            ("rebeccapurple", "#663399"),
        ] {
            assert!(same_colour(a, b), "{a}");
        }
        assert!(transparent("hsl(120 20% 30% / 0%)"));
        assert!(!same_colour("hsl(0 100% 50%)", "blue"));
        for lang in [Language::Cs, Language::En] {
            for style in [
                "color:hsl(0 20%)",
                "color:unknown(0)",
                "clip:rect(0,auto,1em,0)",
            ] {
                let html = format!("<p style='{style}'>Unknown</p>");
                assert!(inspect(&Html::parse_document(&html), lang).incomplete);
                assert!(crate::html::citation(&crate::html::convert(&html, lang)).is_empty());
            }
            let html = "<div style='background:navy;color:#000080'>Hidden<span style='color:hsl(0 0% 100%)'>Visible</span></div>";
            assert_eq!(
                crate::html::citation(&crate::html::convert(html, lang)),
                "Visible"
            );
        }
    }
    #[test]
    fn rectangle_edges_keep_partial_content_visible() {
        for rect in [
            "rect(0 0 0 0)",
            "rect(-1px, 2px, -1px, 0)",
            "rect(0 9px 10px 10px)",
        ] {
            assert_eq!(empty_rect(rect), Some(true));
        }
        assert_eq!(empty_rect("rect(-1px, 2px, 0, 0)"), Some(false));
        for unknown in [
            "rect(0000)",
            "rect(0,0,0)",
            "rect(0,,0,0)",
            "rect(0 0 0 0 0)",
        ] {
            assert_eq!(empty_rect(unknown), None);
        }
    }
    #[test]
    fn full_and_partial_clipping_are_distinct() {
        for value in [
            "inset(50% 0)",
            "inset(0 60% 0 40%)",
            "inset(80% 0px 20%)",
            "inset(100%)",
        ] {
            assert_eq!(clipped(value), Some(true));
        }
        for value in ["inset(49% 0)", "inset(0 40% 0 55%)", "none"] {
            assert_eq!(clipped(value), Some(false));
        }
        for value in ["inset(4px)", "circle(25%)", "inset(100% 0 0 0 0)"] {
            let html = format!("<p style='clip-path:{value}'>UNKNOWN</p>");
            let doc = crate::html::convert(&html, Language::En);
            assert!(crate::html::citation(&doc).is_empty());
            assert!(inspect(&Html::parse_document(&html), Language::En).incomplete);
        }
        for fg in ["rgba(0,0,0,0.00)", "#fff0", "#eeeeee00"] {
            assert!(transparent(fg));
        }
        for fg in ["#ff0", "#000000", "#000000ff", "rgba(0,0,0,0.4)"] {
            assert!(!transparent(fg));
        }
    }
    #[test]
    fn order_specificity_and_importance_determine_visibility() {
        for lang in [Language::Cs, Language::En] {
            let css = "<style>.show {display:block} .hide {display:none} #id{display:block} .force{display:none!important}</style>";
            for attrs in [
                "class='hide show'",
                "class='show hide'",
                "id='id' class='force' style='display:block'",
                "style='display:none!important;display:block'",
                "style='opacity:0.00'",
                "style='font-size:0.75pt'",
                "style='font-size:1px ! IMPORTANT;font-size:16px'",
                "style='color:white ! important;color:black;background:white'",
                "style='background-color:white ! Important;background:black;color:#fff'",
            ] {
                let input = format!("{css}<p>A</p><p {attrs}>SECRET</p><p>B</p>");
                let doc = crate::html::convert(&input, lang);
                assert_eq!(crate::html::citation(&doc), "A\nB", "{attrs}");
                let report = inspect(&Html::parse_document(&input), lang);
                assert_eq!(report.entries.len(), 1);
                assert_eq!(report.entries[0].text, "SECRET");
            }
            for attrs in [
                "id='id' class='hide'",
                "style='display:none;display:block'",
                "style='display:block!important' class='force'",
            ] {
                let doc = crate::html::convert(&format!("{css}<p {attrs}>Visible</p>"), lang);
                assert_eq!(crate::html::citation(&doc), "Visible");
            }
        }
    }
    #[test]
    fn only_a_leading_non_link_preview_is_informational() {
        let html = Html::parse_document(
            "<div style='display:none'>A short preview</div><div style='display:none'><a href='https://example.test'>A hidden link</a></div><p>Main</p><p style='display:none'>Not a preview</p>",
        );
        let r = inspect(&html, Language::Cs);
        assert_eq!(
            r.entries.iter().map(|f| f.preview).collect::<Vec<_>>(),
            [true, false, false]
        );
        assert_eq!(r.entries[0].reason, "Styl vypíná zobrazení prvku");
    }
    #[test]
    fn incomplete_css_blocks_quoting_and_hidden_cells_keep_word_boundaries() {
        for lang in [Language::Cs, Language::En] {
            for input in [
                "<style>@import 'unavailable.css';</style><p>Text</p>",
                "<p style='color:var(--ink)'>Text</p>",
            ] {
                let b = crate::html::convert(input, lang);
                assert!(crate::html::citation(&b).is_empty());
                assert!(matches!(
                    b.last(),
                    Some(crate::html::Block::Inspection {
                        incomplete: true,
                        ..
                    })
                ));
            }
            let doc = crate::html::convert(
                "<style>.mask{display:none!important}</style><table><tr><th>A</th><td class='mask'>PRIVATE-CELL</td><td>B</td></tr></table><p>12<span class='mask'>PRIVATE-SUM</span>34</p>",
                lang,
            );
            let citation = crate::html::citation(&doc);
            assert!(!citation.contains("PRIVATE") && !citation.contains("1234"));
            assert!(citation.contains("A | B") && citation.contains("12\n34"));
        }
    }
    #[test]
    fn compare_rgb_without_losing_channel_boundaries_or_alpha() {
        for (ink, paper) in [
            ("rgb(100% 100% 100%)", "#fff"),
            ("#abcd", "rgba(170, 187, 204, 100%)"),
            ("rgba(0 0 0 / 25%)", "black"),
            ("#123456ff", "rgb(18,52,86)"),
        ] {
            assert!(same_colour(ink, paper));
        }
        for (ink, paper) in [
            ("rgb(1 23 4)", "rgb(12 3 4)"),
            ("#111", "#1118"),
            ("white", "rgb(254 255 255)"),
            ("rgba(0,0,0,.4)", "rgba(0,0,0,.4)"),
        ] {
            assert!(!same_colour(ink, paper));
        }
        for bad in [
            "#abcé",
            "rgb(1 2)",
            "rgb(1,2,3,4,5)",
            "rgb(1 2 NaN)",
            "rgba(1 2 3 /)",
        ] {
            assert!(colour(bad).is_none());
        }
    }
    #[test]
    fn current_colour_resolves_after_cascade_and_does_not_follow_child_ink() {
        for lang in [Language::Cs, Language::En] {
            for input in [
                "<p style='background:currentColor;color:navy'>PRIVATE<span style='color:white'>Readable</span></p>",
                "<style>.mask{background-color:CURRENTCOLOR!important}</style><div class='mask' style='background:white;color:navy'>PRIVATE<b style='color:#fff'>Readable</b></div>",
                "<div style='color:navy'><p style='background:#000080;color:currentcolor'>PRIVATE</p><p>Readable</p></div>",
                "<p style='background:currentcolor'>PRIVATE</p><p>Readable</p>",
                "<div style='background:white'><p style='color:#808080;background:rgba(0,0,0,.5)'>PRIVATE</p><p>Readable</p></div>",
                "<div style='background:white'><p bgcolor='black' style='background:transparent;color:#fff'>PRIVATE</p><p>Readable</p></div>",
            ] {
                let report = inspect(&Html::parse_document(input), lang);
                assert!(!report.incomplete);
                assert_eq!(report.entries.len(), 1);
                assert_eq!(report.entries[0].text, "PRIVATE");
                let blocks = crate::html::convert(input, lang);
                assert_eq!(crate::html::citation(&blocks), "Readable");
                assert!(!crate::html::plain(&blocks).contains("PRIVATE"));
            }
            let visible = "<div style='background:white'><span style='background:rgba(0,0,0,.5);color:black'>Readable</span></div>";
            assert_eq!(
                crate::html::citation(&crate::html::convert(visible, lang)),
                "Readable"
            );
        }
    }

    #[test]
    fn transparent_paper_preserves_ancestor_and_visible_text() {
        for lang in [Language::Cs, Language::En] {
            let input = "<div style='background:#fff'><p>First</p><p style='background:rgb(0 0 0 / 0%);color:rgb(255 255 255)'>PRIVATE</p><p style='color:rgba(15, 15, 15, 1)'>Last</p></div>";
            let blocks = crate::html::convert(input, lang);
            assert_eq!(crate::html::citation(&blocks), "First\nLast");
            let r = inspect(&Html::parse_document(input), lang);
            assert!(!r.incomplete);
            assert_eq!(r.entries.len(), 1);
            assert_eq!(r.entries[0].text, "PRIVATE");
            assert_eq!(
                r.entries[0].reason,
                lang.pick("Barva textu splývá s pozadím", "Text matches background")
            );
            let invalid = "<p style='color:rgb(1 2)'>Unverified</p>";
            assert!(inspect(&Html::parse_document(invalid), lang).incomplete);
            assert!(crate::html::citation(&crate::html::convert(invalid, lang)).is_empty());
        }
    }
    #[test]
    fn descendant_colours_restore_only_visible_text() {
        for lang in [Language::Cs, Language::En] {
            for html in [
                "<p style='color:white;background:#fff'>PRIVATE-A<span style='color:#111'>Readable</span>PRIVATE-B</p>",
                "<style>.ok{background:#234}</style><div style='background:white;color:#fff'>PRIVATE-A<div><b class='ok'>Readable</b></div>PRIVATE-B</div>",
                "<div style='color:transparent'>PRIVATE-A<span style='color:#123'>Readable</span>PRIVATE-B</div>",
            ] {
                let blocks = crate::html::convert(html, lang);
                assert_eq!(crate::html::citation(&blocks), "Readable");
                assert!(!crate::html::plain(&blocks).contains("PRIVATE"));
                let r = inspect(&Html::parse_document(html), lang);
                assert!(!r.incomplete);
                assert_eq!(
                    r.entries
                        .iter()
                        .map(|e| e.text.as_str())
                        .collect::<Vec<_>>(),
                    ["PRIVATE-A", "PRIVATE-B"]
                );
            }
        }
    }
    #[test]
    fn newsletter_spacer_keeps_explicitly_sized_text_only() {
        let input = r#"<style>.copy{font-size:12pt}</style>
            <p>First</p><div style="font-size:0">PRIVATE-A
            <a href="https://hidden.example/">PRIVATE-LINK</a>
            <span><strong class="copy">Readable</strong></span>
            <b style="font-size:1px">PRIVATE-B</b></div><p>Last</p>"#;
        for lang in [Language::En, Language::Cs] {
            let blocks = crate::html::convert(input, lang);
            assert_eq!(
                crate::html::citation(&blocks)
                    .split_whitespace()
                    .collect::<Vec<_>>(),
                ["First", "Readable", "Last"]
            );
            assert!(!crate::html::plain(&blocks).contains("PRIVATE"));
            assert!(
                !blocks
                    .iter()
                    .any(|b| matches!(b, crate::html::Block::Link(_)))
            );
            let report = inspect(&Html::parse_document(input), lang);
            assert!(!report.incomplete);
            assert_eq!(
                report
                    .entries
                    .iter()
                    .map(|f| f.text.trim())
                    .collect::<Vec<_>>(),
                ["PRIVATE-A", "PRIVATE-LINK", "PRIVATE-B"]
            );
        }
    }

    #[test]
    fn readable_size_cannot_cancel_other_hiding_rules() {
        for style in [
            "display:none",
            "opacity:0",
            "color:white;background:white",
            "visibility:hidden",
        ] {
            let input = format!(
                "<p>First</p><div style='font-size:0;{style}'><span style='font-size:16px'>PRIVATE</span></div><p>Last</p>"
            );
            let blocks = crate::html::convert(&input, Language::En);
            assert_eq!(crate::html::citation(&blocks), "First\nLast");
            assert!(!crate::html::plain(&blocks).contains("PRIVATE"));
        }
        for size in ["2em", "1 6px", "16 px", "var(--size)"] {
            let input =
                format!("<div style='font-size:0'><b style='font-size:{size}'>PRIVATE</b></div>");
            let report = inspect(&Html::parse_document(&input), Language::En);
            assert!(report.incomplete);
            assert_eq!(report.entries[0].text, "PRIVATE");
        }
    }

    #[test]
    fn child_colour_cannot_restore_an_entirely_hidden_subtree() {
        for style in [
            "opacity:0",
            "display:none",
            "clip-path:inset(50%)",
            "visibility:hidden",
            "font-size:1px",
            "position:absolute;left:-600px",
        ] {
            let input = format!(
                "<p>First</p><div style='color:white;background:white;{style}'><b style='color:black'>PRIVATE</b></div><p>Last</p>"
            );
            let blocks = crate::html::convert(&input, Language::En);
            assert_eq!(crate::html::citation(&blocks), "First\nLast");
            assert!(!crate::html::plain(&blocks).contains("PRIVATE"));
        }
        let input = "<div style='color:#fff;background:#fff'><span style='color:var(--ink)'>PRIVATE</span></div>";
        let r = inspect(&Html::parse_document(input), Language::En);
        assert!(r.incomplete);
        assert_eq!(r.entries[0].text, "PRIVATE");
        assert!(
            !crate::html::plain(&crate::html::convert(input, Language::En)).contains("PRIVATE")
        );
    }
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
