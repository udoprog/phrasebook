//! Conversions between [`Lang`] and koine 0.5's compact identifiers.
//!
//! [koine] has `Copy` value types over the ISO tables: a [`Language`]
//! (ISO 639-3), a [`Country`] (ISO 3166-1 alpha-2) and a [`Locale`] (a
//! language with an optional script and country). A [`Lang`] converts to and
//! from a [`Locale`] with [`TryFrom`], or with [`locale`] and [`lang`];
//! [`language`] and [`country`] take its parts. A conversion fails where
//! koine's tables do not know the language or the region, and for koine's
//! `DEFAULT` sentinels, which name no language.
//!
//! A [`Lang`] made from koine spells its language with the ISO 639-1 code
//! where there is one and the ISO 639-3 code otherwise, as koine displays a
//! [`Locale`]: `swe` from koine becomes `sv`.
//!
//! koine 0.5's [`Locale`] may also have a [`Script`], which [`Lang`] has no
//! room for. A locale with a script does not convert to a [`Lang`], since
//! `zh-Hant` as `zh` could name another written language. To leave the script
//! out on purpose, take it off first with
//! `locale.with_script(Script::DEFAULT)`. A [`Locale`] made from a [`Lang`]
//! has no script.
//!
//! phrasebook's `koine05` feature turns this on and re-exports these
//! functions and [`Error`] from `phrasebook::koine05`, beside its own.
//!
//! ```
//! # extern crate koine05 as koine;
//! use koine::{Country, Language, Locale, Script};
//! use phrasebook_core::Lang;
//! use phrasebook_core::koine05;
//!
//! const SV_SE: Lang = Lang::new("sv-SE");
//!
//! let locale = Locale::try_from(SV_SE)?;
//! assert_eq!(locale.language(), Language::new(b"swe"));
//! assert_eq!(locale.country(), Country::new(b"SE"));
//! assert_eq!(Lang::try_from(locale)?, SV_SE);
//!
//! assert_eq!(koine05::country(SV_SE), Some(Country::new(b"SE")));
//! assert!(Locale::try_from(Lang::new("xx")).is_err());
//!
//! let with_script = locale.with_script(Script::LATN);
//! assert!(Lang::try_from(with_script).is_err());
//! assert_eq!(Lang::try_from(with_script.with_script(Script::DEFAULT))?, SV_SE);
//! # Ok::<_, koine05::Error>(())
//! ```
//!
//! [koine]: https://docs.rs/koine/0.5

use core::fmt;

use ::koine05::{Country, Language, Locale, Script};

use crate::Lang;

/// The koine language of a [`Lang`], or `None` if koine does not know it.
///
/// ```
/// # extern crate koine05 as koine;
/// use koine::Language;
/// use phrasebook_core::{Lang, koine05};
///
/// assert_eq!(koine05::language(Lang::EN_US), Some(Language::ENG));
/// assert_eq!(koine05::language(Lang::new("fil")), Some(Language::new(b"fil")));
/// assert_eq!(koine05::language(Lang::new("xx")), None);
/// ```
pub fn language(lang: Lang) -> Option<Language> {
    Language::from_code(lang.language())
}

/// The koine country of a [`Lang`]'s region, or `None` if it has no region
/// or koine does not know it.
///
/// ```
/// # extern crate koine05 as koine;
/// use koine::Country;
/// use phrasebook_core::{Lang, koine05};
///
/// assert_eq!(koine05::country(Lang::EN_US), Some(Country::US));
/// assert_eq!(koine05::country(Lang::new("en")), None);
/// assert_eq!(koine05::country(Lang::new("en-ZZ")), None);
/// ```
pub fn country(lang: Lang) -> Option<Country> {
    Country::from_code(lang.region()?)
}

/// The koine locale of a [`Lang`], the same as [`Locale::try_from`]: `None`
/// if koine does not know the language, or the region when there is one. The
/// locale has no script.
///
/// Whether the pair is one koine lists as a valid locale is a question for
/// [`Locale::is_listed`], or phrasebook's `koine05::is_known`.
///
/// ```
/// # extern crate koine05 as koine;
/// use koine::Locale;
/// use phrasebook_core::{Lang, koine05};
///
/// assert_eq!(koine05::locale(Lang::EN_US), Some(Locale::EN_US));
/// assert_eq!(koine05::locale(Lang::new("en-ZZ")), None);
/// ```
pub fn locale(lang: Lang) -> Option<Locale> {
    let country = match lang.region() {
        Some(_) => country(lang)?,
        None => Country::DEFAULT,
    };

    Some(Locale::new(language(lang)?, country))
}

/// The [`Lang`] of a koine locale, the same as [`Lang::try_from`]: `None`
/// for [`Locale::DEFAULT`] and for a locale with a script.
///
/// ```
/// # extern crate koine05 as koine;
/// use koine::{Country, Language, Locale, Script};
/// use phrasebook_core::{Lang, koine05};
///
/// assert_eq!(koine05::lang(Locale::EN_US), Some(Lang::EN_US));
/// assert_eq!(koine05::lang(Locale::new(Language::new(b"fil"), Country::DEFAULT)), Some(Lang::new("fil")));
/// assert_eq!(koine05::lang(Locale::DEFAULT), None);
///
/// let zh_hant = Locale::new(Language::new(b"zho"), Country::DEFAULT).with_script(Script::HANT);
/// assert_eq!(koine05::lang(zh_hant), None);
/// assert_eq!(koine05::lang(zh_hant.with_script(Script::DEFAULT)), Some(Lang::new("zh")));
/// ```
pub fn lang(locale: Locale) -> Option<Lang> {
    Lang::try_from(locale).ok()
}

/// Whether koine knows a [`Lang`]: its language is in koine's table and,
/// when it has a region, the language and country are a combination koine
/// lists as a valid locale.
///
/// ```
/// use phrasebook_core::{Lang, koine05};
///
/// assert!(koine05::is_known(Lang::new("sv")));
/// assert!(koine05::is_known(Lang::new("sv-FI")));
/// assert!(!koine05::is_known(Lang::new("sv-JP")));
/// assert!(!koine05::is_known(Lang::new("xx")));
/// ```
pub fn is_known(lang: Lang) -> bool {
    match locale(lang) {
        Some(locale) if lang.region().is_some() => locale.is_listed(),
        Some(_) => true,
        None => false,
    }
}

/// Fails if koine does not know the language, or the region when there is
/// one. The locale has no script.
impl TryFrom<Lang> for Locale {
    type Error = Error;

    fn try_from(lang: Lang) -> Result<Self, Self::Error> {
        let Some(language) = language(lang) else {
            return Err(Error {
                kind: Kind::Language,
            });
        };

        let country = match lang.region() {
            Some(_) => country(lang).ok_or(Error {
                kind: Kind::Country,
            })?,
            None => Country::DEFAULT,
        };

        Ok(Locale::new(language, country))
    }
}

/// Fails for [`Locale::DEFAULT`], and for a locale with a script, which
/// `locale.with_script(Script::DEFAULT)` takes off.
impl TryFrom<Locale> for Lang {
    type Error = Error;

    fn try_from(locale: Locale) -> Result<Self, Self::Error> {
        if locale.script() != Script::DEFAULT {
            return Err(Error { kind: Kind::Script });
        }

        let Some(language) = locale.language().to_tag() else {
            return Err(Error {
                kind: Kind::Default,
            });
        };

        let country = locale.country();
        let region = (!country.is_default()).then(|| country.as_str());

        Lang::from_parts(language, region).ok_or(Error {
            kind: Kind::Default,
        })
    }
}

/// A [`Lang`] without a region. Fails for [`Language::DEFAULT`].
///
/// ```
/// # extern crate koine05 as koine;
/// use koine::Language;
/// use phrasebook_core::Lang;
///
/// assert_eq!(Lang::try_from(Language::ENG), Ok(Lang::new("en")));
/// assert!(Lang::try_from(Language::DEFAULT).is_err());
/// ```
impl TryFrom<Language> for Lang {
    type Error = Error;

    fn try_from(language: Language) -> Result<Self, Self::Error> {
        Lang::try_from(Locale::new(language, Country::DEFAULT))
    }
}

/// The error when a [`Lang`] and a koine identifier do not convert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Language,
    Country,
    Default,
    Script,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Language => f.write_str("koine does not know the language"),
            Kind::Country => f.write_str("koine does not know the region"),
            Kind::Default => f.write_str("koine's default sentinel names no language"),
            Kind::Script => f.write_str("a `Lang` cannot hold the locale's script"),
        }
    }
}

impl core::error::Error for Error {}

#[cfg(test)]
mod tests {
    use std::string::ToString;

    use ::koine05::{Country, Language, Locale, Script};

    use super::*;

    const SV_SE: Lang = Lang::new("sv-SE");

    #[test]
    fn lang_to_locale() {
        assert_eq!(Locale::try_from(Lang::EN_US), Ok(Locale::EN_US));
        assert_eq!(
            Locale::try_from(Lang::new("sv")),
            Ok(Locale::new(Language::new(b"swe"), Country::DEFAULT))
        );
        // A 3-letter code with a 2-letter form is the same language.
        assert_eq!(
            Locale::try_from(Lang::new("swe-SE")),
            Locale::try_from(SV_SE)
        );
        assert_eq!(
            Locale::try_from(Lang::new("xx-SE")),
            Err(Error {
                kind: Kind::Language
            })
        );
        assert_eq!(
            Locale::try_from(Lang::new("sv-ZZ")),
            Err(Error {
                kind: Kind::Country
            })
        );
        assert_eq!(locale(SV_SE), Locale::try_from(SV_SE).ok());
        assert_eq!(locale(Lang::new("sv-ZZ")), None);
    }

    #[test]
    fn locale_to_lang() {
        assert_eq!(Lang::try_from(Locale::EN_US), Ok(Lang::EN_US));
        assert_eq!(Lang::try_from(Locale::UNKNOWN), Ok(Lang::new("und")));
        assert_eq!(
            Lang::try_from(Locale::new(Language::new(b"swe"), Country::new(b"FI"))),
            Ok(Lang::new("sv-FI"))
        );
        // No ISO 639-1 code: the ISO 639-3 code.
        assert_eq!(
            Lang::try_from(Locale::new(Language::new(b"fil"), Country::new(b"PH"))),
            Ok(Lang::new("fil-PH"))
        );
        assert_eq!(
            Lang::try_from(Locale::DEFAULT),
            Err(Error {
                kind: Kind::Default
            })
        );
        // A country without a language is still no language.
        assert_eq!(
            Lang::try_from(Locale::new(Language::DEFAULT, Country::US)),
            Err(Error {
                kind: Kind::Default
            })
        );
        assert_eq!(lang(Locale::EN_US), Some(Lang::EN_US));
    }

    #[test]
    fn scripts() {
        let zh_tw = Locale::new(Language::new(b"zho"), Country::new(b"TW"));

        for locale in [zh_tw, Locale::new(Language::new(b"zho"), Country::DEFAULT)] {
            let hant = locale.with_script(Script::HANT);
            assert_eq!(
                Lang::try_from(hant),
                Err(Error { kind: Kind::Script }),
                "{hant}"
            );
            assert_eq!(lang(hant), None, "{hant}");

            let bare = hant.with_script(Script::DEFAULT);
            assert_eq!(Lang::try_from(bare), Lang::try_from(locale), "{hant}");
            assert!(lang(bare).is_some(), "{hant}");
        }

        // `Lang` skips the script of a tag it parses, so the locale has none.
        let parsed = Lang::parse("zh-Hant-TW").unwrap();
        assert_eq!(Locale::try_from(parsed), Ok(zh_tw));
        assert_eq!(locale(parsed).unwrap().script(), Script::DEFAULT);

        // The sentinel cannot be given a script.
        assert_eq!(
            Lang::try_from(Locale::DEFAULT.with_script(Script::HANT)),
            Err(Error {
                kind: Kind::Default
            })
        );
    }

    #[test]
    fn language_to_lang() {
        assert_eq!(Lang::try_from(Language::new(b"swe")), Ok(Lang::new("sv")));
        assert_eq!(Lang::try_from(Language::UND), Ok(Lang::new("und")));
        assert_eq!(
            Lang::try_from(Language::DEFAULT),
            Err(Error {
                kind: Kind::Default
            })
        );
    }

    #[test]
    fn round_trips() {
        for tag in ["en-US", "sv-SE", "sv", "fil-PH", "pt-BR", "zh-TW", "und"] {
            let lang = Lang::new(tag);
            let locale = Locale::try_from(lang).unwrap();
            assert_eq!(Lang::try_from(locale), Ok(lang), "{tag}");
            assert_eq!(locale.to_string(), tag, "{tag}");
        }

        for locale in ::koine05::locale::iter().step_by(13) {
            let locale = Locale::from(locale);
            let lang = Lang::try_from(locale).unwrap();
            assert_eq!(Locale::try_from(lang), Ok(locale), "{locale}");
            assert_eq!(lang.to_string(), locale.to_string(), "{locale}");
        }
    }

    #[test]
    fn parts() {
        assert_eq!(language(SV_SE), Some(Language::new(b"swe")));
        assert_eq!(language(Lang::new("xx")), None);
        assert_eq!(country(SV_SE), Some(Country::new(b"SE")));
        assert_eq!(country(Lang::new("sv")), None);
        assert_eq!(country(Lang::new("sv-ZZ")), None);
    }

    #[test]
    fn error_messages() {
        assert_eq!(
            Error {
                kind: Kind::Language
            }
            .to_string(),
            "koine does not know the language"
        );
        assert_eq!(
            Error {
                kind: Kind::Country
            }
            .to_string(),
            "koine does not know the region"
        );
        assert_eq!(
            Error {
                kind: Kind::Default
            }
            .to_string(),
            "koine's default sentinel names no language"
        );
        assert_eq!(
            Error { kind: Kind::Script }.to_string(),
            "a `Lang` cannot hold the locale's script"
        );
    }

    #[test]
    fn known() {
        assert!(is_known(Lang::EN_US));
        assert!(is_known(Lang::new("en")));
        assert!(is_known(Lang::new("fil")));
        assert!(!is_known(Lang::new("xx")));
        assert!(!is_known(Lang::new("en-ZZ")));
        assert!(!is_known(Lang::new("sv-JP")));

        for locale in ::koine05::locale::iter().step_by(13) {
            let lang = Lang::try_from(Locale::from(locale)).unwrap();
            assert!(is_known(lang), "{lang}");
        }
    }
}
