use crate::Lang;

/// One language's Fluent source, usually embedded with `include_str!`.
///
/// It is parsed only when a bundle in its language is first needed.
#[derive(Debug, Clone)]
pub struct Source {
    lang: Lang,
    ftl: &'static str,
}

impl Source {
    /// The Fluent source `ftl` for `lang`.
    pub const fn new(lang: Lang, ftl: &'static str) -> Source {
        Source { lang, ftl }
    }

    /// The language of this source.
    pub const fn lang(&self) -> Lang {
        self.lang
    }

    /// The Fluent source text.
    pub const fn ftl(&self) -> &str {
        self.ftl
    }
}

/// Everything one crate ships: its name, the prefix every id it defines must
/// start with (if any), and one [`Source`] per language.
///
/// The first source is the catalog's default language. Declare a catalog as a
/// `static`, not a `const`: it is told apart from others by its address.
///
/// # Examples
///
/// An app's catalog:
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Source, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
///
/// static L10N: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "hello = Hello"),
///     Source::new(SV_SE, "hello = Hej"),
/// ]);
///
/// assert_eq!(L10N.languages().collect::<Vec<_>>(), [Lang::EN_US, SV_SE]);
/// ```
///
/// A library's, whose ids all start with its prefix:
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Source};
///
/// pub static L10N: Catalog = Catalog::new("watchword", &[
///     Source::new(Lang::EN_US, "watchword-sign-in = Sign in"),
/// ])
/// .with_prefix("watchword-");
///
/// assert_eq!(L10N.prefix(), Some("watchword-"));
/// ```
#[derive(Debug)]
pub struct Catalog {
    name: &'static str,
    prefix: Option<&'static str>,
    sources: &'static [Source],
}

impl Catalog {
    /// A catalog named `name` (used in logs and check reports) with one
    /// source per language, the default language first.
    pub const fn new(name: &'static str, sources: &'static [Source]) -> Catalog {
        Catalog {
            name,
            prefix: None,
            sources,
        }
    }

    /// Require every message and term id this catalog defines to start with
    /// `prefix`. In phrasebook, a violation is logged when a bundle is built
    /// and fails [`check::catalog`].
    ///
    /// [`check::catalog`]: https://docs.rs/phrasebook/latest/phrasebook/check/fn.catalog.html
    pub const fn with_prefix(self, prefix: &'static str) -> Catalog {
        Catalog {
            prefix: Some(prefix),
            ..self
        }
    }

    /// The catalog's name.
    pub const fn name(&self) -> &str {
        self.name
    }

    /// The prefix its ids must have, if any.
    pub const fn prefix(&self) -> Option<&str> {
        self.prefix
    }

    /// Its sources, the default language first.
    pub fn sources(&self) -> impl ExactSizeIterator<Item = &Source> {
        self.sources.iter()
    }

    /// The catalog's default language, that of its first source.
    pub fn default_lang(&self) -> Option<Lang> {
        self.sources.first().map(Source::lang)
    }

    /// The languages it has sources for, in order.
    pub fn languages(&self) -> impl Iterator<Item = Lang> {
        self.sources.iter().map(Source::lang)
    }

    /// The source for `lang`, the first if there are several.
    pub fn source(&self, lang: Lang) -> Option<&Source> {
        self.sources.iter().find(|s| s.lang == lang)
    }
}
