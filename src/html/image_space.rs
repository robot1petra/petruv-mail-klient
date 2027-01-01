//! Inert geometry hints for blocked illustrations. Never retain a source URL.
use super::Element;

pub(super) fn allowed((width, height): (u16, u16)) -> bool {
    (320..=4096).contains(&width) && (96..=4096).contains(&height)
}

fn pixels(raw: &str) -> Option<u16> {
    let s = raw.trim();
    let n = s.strip_suffix("px").unwrap_or(s);
    if n.len() > 4 || !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

pub(crate) fn hint(
    el: Element<'_>,
    style_width: &str,
    style_height: &str,
    max_width: &str,
) -> Option<(u16, u16)> {
    let attr = |key| el.attr(key).unwrap_or("").trim();
    let width = match style_width {
        "" | "auto" | "100%" => pixels(attr("width")).or_else(|| pixels(max_width))?,
        value => pixels(value)?,
    };
    let height = match style_height {
        "" | "auto" => match attr("height") {
            "" | "auto" if width >= 480 => width / 2,
            value => pixels(value)?,
        },
        value => pixels(value)?,
    };
    allowed((width, height)).then_some((width, height))
}

#[cfg(any(windows, test))]
pub(crate) fn height((width, height): (u16, u16), available: f64) -> f64 {
    if !allowed((width, height)) || !available.is_finite() || available < 200. {
        return 0.;
    }
    let width = f64::from(width);
    (f64::from(height) * available.min(width) / width).clamp(84., 320.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{Block, Language, citation, convert, newsletter, plain, validate};
    fn spaces(html: &str) -> Vec<(u16, u16)> {
        let mut blocks = convert(html, Language::En);
        assert!(validate(&mut blocks));
        newsletter(blocks, Language::En)
            .into_iter()
            .filter_map(|b| {
                if let Block::Placeholder { space, .. } = b {
                    space
                } else {
                    None
                }
            })
            .collect()
    }
    #[test]
    fn image_slots_use_resolved_sizes_without_fetching_images() {
        assert_eq!(
            spaces(
                r#"<style>.hero{width:100%;max-width:640PX ! Important;height:auto}</style>
            <img class="hero" style="max-width:480px" src="//images.example/a">
            <img style="width:2px;width:560px;height:180PX" src="//images.example/b">"#
            ),
            [(640, 320), (560, 180)]
        );
        assert!(spaces(r#"<style>#tiny{height:1px!important}</style><img id="tiny" height="300" width="600" src="//images.example/c">"#).is_empty());
    }

    #[test]
    fn scale_only_bounded_numeric_hints() {
        assert_eq!(
            spaces(
                r#"<img width="600" height="300" src="https://images.example/a"><img style="width:100%;max-width:640px;height:auto" src="//images.example/b">"#
            ),
            [(600, 300), (640, 320)]
        );
        assert_eq!(height((600, 300), 400.), 200.);
        assert_eq!(height((600, 300), 800.), 300.);
        assert_eq!(height((600, 4000), 600.), 320.);
        assert_eq!(height((0, 100), 600.), 0.);
        assert_eq!(height((600, 300), f64::NAN), 0.);
    }
    #[test]
    fn skip_tracking_pixels_unsupported_sources_and_untrusted_layout() {
        for attrs in [
            r#"width="1" height="1""#,
            r#"width="600" height="1""#,
            r#"width="600" height="90000""#,
            r#"width="600" style="height:calc(10px)""#,
            r#"style="width:200vw;height:20px""#,
            r#"hidden width="600" height="300""#,
        ] {
            assert!(spaces(&format!(r#"<img src="https://images.example/x" {attrs}>"#)).is_empty());
        }
        for source in ["cid:logo", "data:image/png;base64,abc", "local.png", ""] {
            assert!(
                spaces(&format!(r#"<img src="{source}" width="640" height="320">"#)).is_empty()
            );
        }
    }
    #[test]
    fn limit_large_slots_and_preserve_every_description() {
        let mut input = String::from("<h1>Title</h1><h2>Section</h2>");
        for i in 0..10 {
            input.push_str(&format!(r#"<img src="https://images.example/{i}" width="600" height="300" alt="Caption {i}">"#));
        }
        assert_eq!(spaces(&input).len(), 5);
        let mut blocks = convert(&input, Language::Cs);
        assert!(validate(&mut blocks));
        let doc = newsletter(blocks, Language::Cs);
        let text = plain(&doc);
        for i in 0..10 {
            assert!(text.contains(&format!("Caption {i}")));
        }
        assert!(!text.contains("images.example"));
        assert!(!citation(&doc).contains("Caption"));
    }
}
