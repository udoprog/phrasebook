//! Conversions between [`Lang`] and koine's compact identifiers.
//!
//! A [`Lang`] is only the shape of a tag, while [koine] knows which languages,
//! scripts and regions exist. So converting to koine gives an [`Option`],
//! `None` where koine does not know a part of the tag. Going back spells the
//! language as koine displays it, with its ISO 639-1 code where there is one:
//! `swe` becomes `sv`.
//!
//! ```
//! use koine::{Language, Region, Script};
//! use phrasebook::{koine as convert, lang};
//!
//! let locale = convert::locale(lang!("zh-Hant-TW")).unwrap();
//! assert_eq!(locale.language(), Language::new(b"zho"));
//! assert_eq!(locale.script(), Script::HANT);
//! assert_eq!(locale.region(), Region::new(b"TW"));
//!
//! assert_eq!(convert::lang(locale), Some(lang!("zh-Hant-TW")));
//! assert_eq!(convert::locale(lang!("xx")), None);
//! ```
//!
//! An app can assert in a test that koine knows each language it declares, with
//! [`is_known`], and take a language's English name from [`name`].
//!
//! [koine]: https://docs.rs/koine/1

use alloc::string::ToString;

use ::koine::{Language, Locale};

use crate::Lang;

/// The koine locale of a [`Lang`], or `None` if koine does not know its
/// language, or the script or region it has.
pub fn locale(lang: Lang) -> Option<Locale> {
    Locale::from_code(&lang.to_string())
}

/// The [`Lang`] of a koine locale, or `None` for [`Locale::DEFAULT`].
pub fn lang(locale: Locale) -> Option<Lang> {
    Lang::new(&locale.to_string())
}

/// The koine language of a [`Lang`], or `None` if koine does not know it,
/// whatever the script and region.
pub fn language(lang: Lang) -> Option<Language> {
    Language::from_code(lang.language())
}

/// Whether koine knows every part of a [`Lang`] and, when it has a region,
/// lists the language as used there.
///
/// ```
/// use phrasebook::{koine, lang};
///
/// assert!(koine::is_known(lang!("sv")));
/// assert!(koine::is_known(lang!("es-419")));
/// assert!(!koine::is_known(lang!("sv-JP")));
/// assert!(!koine::is_known(lang!("xx")));
/// ```
pub fn is_known(lang: Lang) -> bool {
    locale(lang).is_some_and(|locale| lang.region().is_none() || locale.is_listed())
}

/// koine's English name for a [`Lang`]'s language, or `None` if koine does not
/// know it. The script and region are not part of the name.
///
/// ```
/// use phrasebook::{koine, lang};
///
/// assert_eq!(koine::name(lang!("sv-SE")), Some("Swedish"));
/// ```
pub fn name(lang: Lang) -> Option<&'static str> {
    language(lang)?.name()
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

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
            tag!("es-419"),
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
            tag!("es-999"),
        ] {
            assert_eq!(locale(lang), None, "{lang}");
            assert!(!is_known(lang), "{lang}");
        }

        assert_eq!(language(tag!("sv-ZZ")), Some(Language::new(b"swe")));
    }

    /// Every code of koine's is a tag that phrasebook takes, and the two read
    /// what a browser reports alike. koine differs on `_` between parts, which it does
    /// not take, and on `zh-cmn`, which it reads as `cmn`.
    #[test]
    fn agrees_with_koine() {
        for entry in ::koine::locale::iter() {
            let locale = Locale::from(entry);
            let lang = lang(locale).unwrap();
            assert_eq!(super::locale(lang), Some(locale), "{lang}");
            assert!(is_known(lang), "{lang}");
        }

        for tag in [
            "en-US-u-hc-h23",
            "de-CH-1996",
            "ca-valencia",
            "es-419",
            "sr-Latn-u-nu-latn",
        ] {
            let lang = Lang::parse(tag).unwrap();
            assert_eq!(Locale::from_tag(tag), locale(lang), "{tag}");
        }
    }

    #[test]
    fn known() {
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
