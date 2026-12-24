use core::fmt;
use core::str::FromStr;

/// A language identifier: a language, an optional script and an optional
/// region, such as `sv`, `en-US`, `zh-Hant` or `es-419`.
///
/// It is small and `Copy`, and displays canonically. Only the shape of a tag
/// is checked, not that its parts exist. What [`Ord`] sorts by is unspecified.
///
/// Use [`lang!`](crate::lang!) for constants and [`Lang::parse`] for tags from
/// elsewhere.
///
/// # Examples
///
/// ```
/// use phrasebook_core::{Lang, lang};
///
/// const ZH_HANT_TW: Lang = lang!("zh-Hant-TW");
///
/// assert_eq!(ZH_HANT_TW.language(), "zh");
/// assert_eq!(ZH_HANT_TW.script(), Some("Hant"));
/// assert_eq!(ZH_HANT_TW.region(), Some("TW"));
/// assert_eq!(ZH_HANT_TW.primary(), lang!("zh"));
/// assert_eq!(ZH_HANT_TW.to_string(), "zh-Hant-TW");
///
/// assert_eq!(Lang::parse("zh_hant_tw"), Some(ZH_HANT_TW));
/// assert_eq!(Lang::parse("english"), None);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Lang {
    /// Lower-case ASCII letters, padded with zeros.
    language: [u8; 3],
    /// Title-case ASCII letters, or all zeros for no script.
    script: [u8; 4],
    /// Two upper-case ASCII letters and a zero, three ASCII digits, or all
    /// zeros for no region.
    region: [u8; 3],
}

/// A constant [`Lang`](crate::Lang) from a canonical tag, as
/// [`Lang::new`](crate::Lang::new) takes. Any other tag is a compile error.
///
/// ```
/// use phrasebook_core::{Lang, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
/// assert_eq!(SV_SE.to_string(), "sv-SE");
/// ```
///
/// ```compile_fail,E0080
/// use phrasebook_core::{Lang, lang};
///
/// const BAD: Lang = lang!("sv_se");
/// ```
#[macro_export]
macro_rules! lang {
    ($tag:expr $(,)?) => {
        const {
            match $crate::Lang::new($tag) {
                ::core::option::Option::Some(lang) => lang,
                ::core::option::Option::None => {
                    ::core::panic!(
                        "not a canonical language tag, such as `sv`, `en-US` or `zh-Hant`"
                    )
                }
            }
        }
    };
}

impl Lang {
    /// English as spoken in the United States, `en-US`.
    pub const EN_US: Lang = Lang {
        language: *b"en\0",
        script: [0; 4],
        region: *b"US\0",
    };

    /// The language of a canonical tag: two or three lower-case letters, then
    /// optionally `-` and a title-case script, then optionally `-` and a
    /// region of two upper-case letters or three digits. `None` for any other
    /// tag, which [`Lang::parse`] may still take.
    ///
    /// ```
    /// use phrasebook_core::Lang;
    ///
    /// assert_eq!(Lang::new("en-US"), Some(Lang::EN_US));
    /// assert_eq!(Lang::new("en_us"), None);
    /// ```
    pub const fn new(tag: &str) -> Option<Lang> {
        let (language, rest) = match tag.as_bytes() {
            [a @ b'a'..=b'z', b @ b'a'..=b'z', c @ b'a'..=b'z', rest @ ..] => ([*a, *b, *c], rest),
            [a @ b'a'..=b'z', b @ b'a'..=b'z', rest @ ..] => ([*a, *b, 0], rest),
            _ => return None,
        };

        let (script, rest) = match rest {
            [
                b'-',
                a @ b'A'..=b'Z',
                b @ b'a'..=b'z',
                c @ b'a'..=b'z',
                d @ b'a'..=b'z',
                rest @ ..,
            ] => ([*a, *b, *c, *d], rest),
            rest => ([0; 4], rest),
        };

        let region = match rest {
            [] => [0; 3],
            [b'-', a @ b'A'..=b'Z', b @ b'A'..=b'Z'] => [*a, *b, 0],
            [b'-', a @ b'0'..=b'9', b @ b'0'..=b'9', c @ b'0'..=b'9'] => [*a, *b, *c],
            _ => return None,
        };

        Some(Lang {
            language,
            script,
            region,
        })
    }

    /// Parse a tag leniently, as browsers and users write them: in any case,
    /// with `-` or `_` between subtags. Variants, extensions and anything
    /// else after the region are ignored.
    ///
    /// Returns `None` unless the tag starts with two or three letters.
    ///
    /// ```
    /// use phrasebook_core::{Lang, lang};
    ///
    /// assert_eq!(Lang::parse("en_gb"), Some(lang!("en-GB")));
    /// assert_eq!(Lang::parse("es-419"), Some(lang!("es-419")));
    /// assert_eq!(Lang::parse("de-CH-1996"), Some(lang!("de-CH")));
    /// assert_eq!(Lang::parse("*"), None);
    /// ```
    pub fn parse(tag: &str) -> Option<Lang> {
        let mut subtags = tag.split(['-', '_']).map(str::as_bytes);

        let first = subtags.next()?;

        if !first.iter().all(u8::is_ascii_alphabetic) {
            return None;
        }

        let language = match first {
            [a, b] => [*a, *b, 0],
            [a, b, c] => [*a, *b, *c],
            _ => return None,
        };

        let mut lang = Lang {
            language: language.map(|b| b.to_ascii_lowercase()),
            script: [0; 4],
            region: [0; 3],
        };

        for subtag in subtags {
            match subtag {
                [a, b] if subtag.iter().all(u8::is_ascii_alphabetic) => {
                    lang.region = [a.to_ascii_uppercase(), b.to_ascii_uppercase(), 0];
                    break;
                }
                [a, b, c] if subtag.iter().all(u8::is_ascii_digit) => {
                    lang.region = [*a, *b, *c];
                    break;
                }
                // An extended language, such as `cmn` in `zh-cmn-Hans`.
                [_, _, _] if lang.script().is_none() => {}
                [a, b, c, d]
                    if subtag.iter().all(u8::is_ascii_alphabetic) && lang.script().is_none() =>
                {
                    lang.script = [
                        a.to_ascii_uppercase(),
                        b.to_ascii_lowercase(),
                        c.to_ascii_lowercase(),
                        d.to_ascii_lowercase(),
                    ];
                }
                _ => break,
            }
        }

        Some(lang)
    }

    /// The language subtag, such as `"sv"`.
    pub fn language(&self) -> &str {
        ascii(&self.language).unwrap_or_default()
    }

    /// The script subtag, such as `Some("Hant")`.
    pub fn script(&self) -> Option<&str> {
        ascii(&self.script)
    }

    /// The region subtag, such as `Some("SE")` or `Some("419")`.
    pub fn region(&self) -> Option<&str> {
        ascii(&self.region)
    }

    /// The language alone, such as `sv` for `sv-SE`.
    pub fn primary(&self) -> Lang {
        Lang {
            language: self.language,
            script: [0; 4],
            region: [0; 3],
        }
    }
}

/// A subtag without its padding, or `None` if it is all padding.
fn ascii(bytes: &[u8]) -> Option<&str> {
    let text = core::str::from_utf8(bytes).ok()?.trim_end_matches('\0');
    (!text.is_empty()).then_some(text)
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.language())?;

        if let Some(script) = self.script() {
            write!(f, "-{script}")?;
        }

        if let Some(region) = self.region() {
            write!(f, "-{region}")?;
        }

        Ok(())
    }
}

impl fmt::Debug for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Parses as [`Lang::parse`] does.
///
/// ```
/// use phrasebook_core::{Lang, lang};
///
/// let sv_se: Lang = "sv-se".parse()?;
/// assert_eq!(sv_se, lang!("sv-SE"));
/// assert!("?".parse::<Lang>().is_err());
/// # Ok::<_, phrasebook_core::ParseLangError>(())
/// ```
impl FromStr for Lang {
    type Err = ParseLangError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Lang::parse(s).ok_or(ParseLangError)
    }
}

/// The error when a string is not a language tag.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseLangError;

impl fmt::Display for ParseLangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a language tag")
    }
}

impl core::error::Error for ParseLangError {}

#[cfg(test)]
mod tests {
    use std::format;
    use std::string::ToString;

    use super::Lang;

    #[test]
    fn new_and_display() {
        assert_eq!(Lang::EN_US, lang!("en-US"));

        for tag in [
            "sv",
            "fil",
            "en-US",
            "fil-PH",
            "zh-Hant",
            "zh-Hant-TW",
            "es-419",
            "sr-Latn-419",
        ] {
            let lang = Lang::new(tag).unwrap();
            assert_eq!(lang.to_string(), tag);
            assert_eq!(format!("{lang:?}"), tag);
            assert_eq!(Lang::parse(tag), Some(lang));
        }
    }

    #[test]
    fn parts() {
        let lang = lang!("zh-Hant-TW");
        assert_eq!(lang.language(), "zh");
        assert_eq!(lang.script(), Some("Hant"));
        assert_eq!(lang.region(), Some("TW"));
        assert_eq!(lang.primary(), lang!("zh"));

        let lang = lang!("fil");
        assert_eq!(lang.language(), "fil");
        assert_eq!(lang.script(), None);
        assert_eq!(lang.region(), None);
        assert_eq!(lang.primary(), lang);
    }

    #[test]
    fn new_rejects_other_shapes() {
        for tag in [
            "",
            "s",
            "sv-se",
            "abcd",
            "SV",
            "s1",
            "sv-",
            "sv-S",
            "sv-SEE",
            "abcd-SE",
            "s-SE",
            "sv_SE",
            "-SE",
            "sv-SE-SE",
            "sv\0",
            "sv-S1",
            "zh-hant",
            "zh-HANT",
            "zh-Han",
            "zh-Hantt",
            "zh-TW-Hant",
            "zh-Hant-",
            "es-41",
            "es-4190",
            "es-4A9",
        ] {
            assert_eq!(Lang::new(tag), None, "{tag}");
        }
    }

    #[test]
    fn parse() {
        for (tag, expected) in [
            ("en", "en"),
            ("EN-us", "en-US"),
            ("en_US", "en-US"),
            ("zh-Hant-TW", "zh-Hant-TW"),
            ("ZH_hANT_tw", "zh-Hant-TW"),
            ("zh-hant", "zh-Hant"),
            ("zh-cmn-Hans-CN", "zh-Hans-CN"),
            ("zh-Hant-Hans", "zh-Hant"),
            ("es-419", "es-419"),
            ("de-CH-1996", "de-CH"),
            ("de-1996", "de"),
            ("ca-valencia", "ca"),
            ("en-u-ca-gregory", "en"),
            ("sr-Latn-u-nu-latn", "sr-Latn"),
        ] {
            assert_eq!(Lang::parse(tag).unwrap().to_string(), expected, "{tag}");
        }

        for tag in ["", "x-private", "e1", "engl", "*", "e\0", "\0\0"] {
            assert_eq!(Lang::parse(tag), None, "{tag:?}");
        }
    }
}
