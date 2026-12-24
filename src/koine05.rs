//! Conversions between [`Lang`] and koine 0.5's compact identifiers.
//!
//! A [`Lang`] is only the shape of a tag, while [koine] knows which languages,
//! scripts and countries exist. So each conversion to koine is an [`Option`],
//! `None` where koine does not know a part of the tag. Going back spells the
//! language as koine displays it, with its ISO 639-1 code where there is one:
//! `swe` becomes `sv`.
//!
//! ```
//! # extern crate koine05 as koine;
//! use koine::{Country, Language, Script};
//! use phrasebook::{koine05, lang};
//!
//! let locale = koine05::locale(lang!("zh-Hant-TW")).unwrap();
//! assert_eq!(locale.language(), Language::new(b"zho"));
//! assert_eq!(locale.script(), Script::HANT);
//! assert_eq!(locale.country(), Country::new(b"TW"));
//!
//! assert_eq!(koine05::lang(locale), Some(lang!("zh-Hant-TW")));
//! assert_eq!(koine05::locale(lang!("xx")), None);
//! ```
//!
//! An app can assert in a test that koine knows each language it declares, with
//! [`is_known`], and take a language's English name from [`name`].
//!
//! [koine]: https://docs.rs/koine/0.5

use ::koine05::{Country, Language, Locale, Script};

use crate::Lang;

/// The koine language of a [`Lang`], or `None` if koine does not know it.
pub fn language(lang: Lang) -> Option<Language> {
    Language::from_code(lang.language())
}

/// The koine script of a [`Lang`], or `None` if it has none or koine does not
/// know it.
pub fn script(lang: Lang) -> Option<Script> {
    Script::from_code(lang.script()?)
}

/// The koine country of a [`Lang`]'s region, or `None` if it has none or koine
/// does not know it. An area such as `419` is not a country.
pub fn country(lang: Lang) -> Option<Country> {
    Country::from_code(lang.region()?)
}

/// The koine locale of a [`Lang`], or `None` if koine does not know its
/// language, or the script or region it has.
pub fn locale(lang: Lang) -> Option<Locale> {
    let script = match lang.script() {
        Some(_) => script(lang)?,
        None => Script::DEFAULT,
    };

    let country = match lang.region() {
        Some(_) => country(lang)?,
        None => Country::DEFAULT,
    };

    Some(Locale::new(language(lang)?, country).with_script(script))
}

/// The [`Lang`] of a koine locale, or `None` for [`Locale::DEFAULT`].
pub fn lang(locale: Locale) -> Option<Lang> {
    Lang::new(&locale.to_string())
}

/// Whether koine knows every part of a [`Lang`] and, when it has a region,
/// lists the language as used there.
///
/// ```
/// use phrasebook::{koine05, lang};
///
/// assert!(koine05::is_known(lang!("sv")));
/// assert!(koine05::is_known(lang!("sv-FI")));
/// assert!(!koine05::is_known(lang!("sv-JP")));
/// assert!(!koine05::is_known(lang!("xx")));
/// ```
pub fn is_known(lang: Lang) -> bool {
    locale(lang).is_some_and(|locale| lang.region().is_none() || locale.is_listed())
}

/// koine's English name for a [`Lang`]'s language, or `None` if koine does not
/// know it. The script and region are not part of the name.
///
/// ```
/// use phrasebook::{koine05, lang};
///
/// assert_eq!(koine05::name(lang!("sv-SE")), Some("Swedish"));
/// ```
pub fn name(lang: Lang) -> Option<&'static str> {
    language(lang)?.name()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang as tag;

    #[test]
    fn converts_both_ways() {
        for lang in [
            tag!("en-US"),
            tag!("sv"),
            tag!("fil-PH"),
            tag!("zh-Hant"),
            tag!("zh-Hant-TW"),
            tag!("und"),
        ] {
            let locale = locale(lang).unwrap();
            assert_eq!(super::lang(locale), Some(lang));
            assert_eq!(locale.to_string(), lang.to_string());
        }

        // Another code for the same language.
        assert_eq!(locale(tag!("swe-SE")), locale(tag!("sv-SE")));
        assert_eq!(super::lang(Locale::DEFAULT), None);
    }

    #[test]
    fn unknown_parts() {
        for lang in [
            tag!("xx"),
            tag!("xx-SE"),
            tag!("sv-ZZ"),
            tag!("sv-Zzxy"),
            tag!("es-419"),
        ] {
            assert_eq!(locale(lang), None, "{lang}");
            assert!(!is_known(lang), "{lang}");
        }

        assert_eq!(script(tag!("sv")), None);
        assert_eq!(country(tag!("sv")), None);
    }

    #[test]
    fn listed_locales_are_known() {
        for locale in ::koine05::locale::iter().step_by(13) {
            let lang = lang(Locale::from(locale)).unwrap();
            assert!(is_known(lang), "{lang}");
        }

        assert!(is_known(tag!("en")));
        assert!(is_known(tag!("zh-Hant-TW")));
        assert!(!is_known(tag!("sv-JP")));
    }

    #[test]
    fn names() {
        assert_eq!(name(tag!("sv-SE")), Some("Swedish"));
        assert_eq!(name(tag!("en-GB")), Some("English"));
        assert_eq!(name(tag!("xx")), None);
    }
}
