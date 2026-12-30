//! Match only the first Windows UI language. A regional format is a separate preference.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Cs,
    En,
}

impl Language {
    pub fn pick(self, cs: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Cs => cs,
            Self::En => en,
        }
    }

    pub fn from_primary(tag: &str) -> Self {
        if tag
            .split('-')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("cs"))
        {
            Self::Cs
        } else {
            Self::En
        }
    }

    pub fn resolve(args: &[String], system: Self) -> Option<Self> {
        let value = match args {
            [] => return Some(system),
            [arg] => arg.strip_prefix("--lang=")?,
            [name, value] if name == "--lang" => value.as_str(),
            _ => return None,
        };
        match value {
            "cs" => Some(Self::Cs),
            "en" => Some(Self::En),
            "auto" => Some(system),
            _ => None,
        }
    }

    #[cfg(windows)]
    pub fn system() -> Self {
        use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
        let mut count = 0;
        let mut size = 0;
        // SAFETY: size and count are writable DWORDs. Null requests only the buffer size.
        let ok = unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if ok == 0 || !(2..=65536).contains(&size) {
            return Self::En;
        }
        let mut names = vec![0u16; size as usize];
        // SAFETY: capacity is exactly size UTF-16 code units. A concurrent change can
        // cause an insufficient-buffer error; never interpret a failed call.
        let ok = unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                names.as_mut_ptr(),
                &mut size,
            )
        };
        if ok == 0 || count == 0 {
            return Self::En;
        }
        Self::from_windows_list(&names)
    }

    #[cfg(any(windows, test))]
    fn from_windows_list(names: &[u16]) -> Self {
        let first = names.split(|c| *c == 0).next().unwrap_or_default();
        String::from_utf16(first).map_or(Self::En, |name| Self::from_primary(&name))
    }
}

#[cfg(test)]
mod tests {
    use super::Language::{self, Cs, En};
    #[test]
    fn primary_only() {
        for (s, lang) in [
            ("cs-CZ\0en-US\0\0", Cs),
            ("CS\0", Cs),
            ("sk-SK\0cs-CZ\0\0", En),
            ("en-CZ\0", En),
            ("csb-PL\0", En),
            ("", En),
        ] {
            assert_eq!(
                Language::from_windows_list(&s.encode_utf16().collect::<Vec<_>>()),
                lang
            );
        }
        assert_eq!(Language::from_windows_list(&[0xD800, 0]), En);
    }

    #[test]
    fn explicit_language_wins_for_one_process() {
        let run = |cmd: &str, sys| {
            Language::resolve(
                &cmd.split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<_>>(),
                sys,
            )
        };
        assert_eq!(run("--lang cs", En), Some(Cs));
        assert_eq!(run("--lang=en", Cs), Some(En));
        assert_eq!(run("--lang=auto", Cs), Some(Cs));
        assert_eq!(run("", En), Some(En));
        for bad in [
            "--lang",
            "--lang de",
            "--lang=en --lang=cs",
            "--language cs",
            "--lang=",
        ] {
            assert_eq!(run(bad, Cs), None);
        }
    }
}
