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
//! The conversions, and [`Error`], are phrasebook-core's, which defines
//! [`Lang`] and so may implement koine's traits for it; this module
//! re-exports them beside [`name`], and this feature turns
//! on phrasebook-core's `koine05` feature.
//!
//! With this feature on, [`Builder::build`] also warns about a declared
//! language koine does not know (see [`is_known`]). An app with no name of
//! a language in itself to hand can declare it under koine's English
//! reference name, [`name`]:
//!
//! ```
//! use phrasebook::{Lang, Phrasebook, koine05};
//!
//! const SV_SE: Lang = Lang::new("sv-SE");
//!
//! let book = Phrasebook::builder()
//!     .language(SV_SE, koine05::name(SV_SE).unwrap_or("sv-SE"))
//!     .build();
//!
//! assert_eq!(book.languages()[0].name(), "Swedish");
//! ```
//!
//! ```
//! # extern crate koine05 as koine;
//! use koine::{Country, Language, Locale};
//! use phrasebook::Lang;
//! use phrasebook::koine05;
//!
//! const SV_SE: Lang = Lang::new("sv-SE");
//!
//! let locale = Locale::try_from(SV_SE)?;
//! assert_eq!(locale.language(), Language::new(b"swe"));
//! assert_eq!(locale.country(), Country::new(b"SE"));
//! assert_eq!(Lang::try_from(locale)?, SV_SE);
//!
//! assert_eq!(koine05::country(SV_SE), Some(Country::new(b"SE")));
//! assert_eq!(koine05::name(SV_SE), Some("Swedish"));
//! assert!(koine05::is_known(SV_SE));
//! assert!(!koine05::is_known(Lang::new("sv-US")));
//! assert!(Locale::try_from(Lang::new("xx")).is_err());
//! # Ok::<_, koine05::Error>(())
//! ```
//!
//! [koine]: https://docs.rs/koine/0.5
//! [`Country`]: ::koine05::Country
//! [`Language`]: ::koine05::Language
//! [`Locale`]: ::koine05::Locale
//! [`Script`]: ::koine05::Script
//! [`Builder::build`]: crate::Builder::build

use crate::Lang;

#[doc(inline)]
pub use phrasebook_core::koine05::{Error, country, is_known, lang, language, locale};

/// koine's English reference name for a [`Lang`]'s language, or `None` if
/// koine does not know it. The region is not part of the name, so `en-US`
/// and `en-GB` are both `"English"`.
///
/// ```
/// use phrasebook::{Lang, koine05};
///
/// assert_eq!(koine05::name(Lang::new("sv-SE")), Some("Swedish"));
/// assert_eq!(koine05::name(Lang::new("xx")), None);
/// ```
pub fn name(lang: Lang) -> Option<&'static str> {
    language(lang)?.name()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(name(Lang::new("sv-SE")), Some("Swedish"));
        assert_eq!(name(Lang::new("en-GB")), Some("English"));
        assert_eq!(name(Lang::new("xx")), None);
    }
}
