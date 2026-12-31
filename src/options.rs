use crate::{html::FIXTURES, language::Language};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub lang: Language,
    pub delivery: bool,
    pub offline_test: bool,
    pub session_test: Option<u128>,
    pub fixture: Option<usize>,
    pub width: u16,
    pub dark: bool,
}

impl Options {
    pub fn parse(args: &[String], system: Language) -> Option<Self> {
        let mut iter = args.iter();
        let mut fixture = None;
        let mut width = None;
        let mut lang = vec![];
        let mut offline_test = false;
        let mut session_test = None;
        let mut delivery = false;
        let mut dark = false;
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--self-test" if !offline_test && fixture.is_none() => offline_test = true,
                "--session-test" if session_test.is_none() => {
                    let id = iter.next()?;
                    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return None;
                    }
                    session_test = Some(u128::from_str_radix(id, 16).ok()?);
                }
                "--fixture" if fixture.is_none() && !offline_test => {
                    let index = iter.next()?.parse::<usize>().ok()?.checked_sub(1)?;
                    FIXTURES.get(index)?;
                    fixture = Some(index);
                }
                "--width" if width.is_none() => {
                    let n = iter.next()?.parse::<u16>().ok()?;
                    if !(360..=2400).contains(&n) {
                        return None;
                    }
                    width = Some(n);
                }
                "--test-delivery" if !delivery => delivery = true,
                "--dark" if !dark => dark = true,
                "--lang" => {
                    lang.push(arg.clone());
                    lang.push(iter.next()?.clone());
                }
                x if x.starts_with("--lang=") => lang.push(arg.clone()),
                _ => return None,
            }
        }
        if (session_test.is_some() && !offline_test)
            || (delivery && (offline_test || fixture.is_some()))
        {
            return None;
        }
        Some(Self {
            delivery,
            session_test,
            lang: Language::resolve(&lang, system)?,
            offline_test,
            fixture,
            width: width.unwrap_or(1280),
            dark,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_test_requires_offline_mode_and_an_isolated_key() {
        let id = "0123456789abcdef0123456789abcdef";
        let parse = |args: &[&str]| {
            Options::parse(
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                Language::Cs,
            )
        };
        assert!(parse(&["--session-test", id]).is_none());
        assert!(parse(&["--fixture", "1", "--session-test", id]).is_none());
        assert!(parse(&["--self-test", "--session-test", "../live"]).is_none());
        assert!(
            parse(&["--self-test", "--session-test", id])
                .unwrap()
                .session_test
                .is_some()
        );
    }

    #[test]
    fn fixture_cli_accepts_only_packaged_indices() {
        let parse = |s: &str| {
            Options::parse(
                &s.split_whitespace().map(str::to_string).collect::<Vec<_>>(),
                Language::En,
            )
        };
        assert!(parse("").unwrap().fixture.is_none());
        for width in [1280, 465] {
            for n in 1..=FIXTURES.len() {
                let opts = parse(&format!("--lang cs --fixture {n} --width {width}")).unwrap();
                assert_eq!(
                    (opts.fixture, opts.width, opts.lang),
                    (Some(n - 1), width, Language::Cs)
                );
            }
        }
        for arg in [
            "--test-delivery --self-test",
            "--test-delivery --fixture 1",
            "--self-test --fixture 2",
            "--fixture 2 --self-test",
            "--fixture 0",
            "--fixture 13",
            "--fixture test.html",
            "--fixture https://example.com",
            "--width 0",
            "--lang=en --lang=cs",
        ] {
            assert!(parse(arg).is_none())
        }
    }
}
