use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{OnceCell, RefCell};
use core::fmt;
use core::marker::PhantomData;
use core::ptr;
use std::collections::HashSet;
use std::collections::hash_map::{Entry, HashMap};

use fluent_bundle::types::FluentNumber;
use fluent_bundle::{FluentArgs, FluentError, FluentResource, FluentValue, builtins};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

use crate::args::large_integer;
use crate::negotiate::closeness;
use crate::syntax::walk;
use crate::{Args, Catalog, Lang, Phrases, Source};

/// Whether `id` (a message id, or a term id without its leading `-`) is
/// inside `catalog`'s prefix.
fn owns(catalog: &Catalog, id: &str) -> bool {
    catalog.prefix().is_none_or(|prefix| id.starts_with(prefix))
}

type Bundle = fluent_bundle::FluentBundle<FluentResource>;

/// One language's resolved plain texts by id.
type Texts = HashMap<Box<str>, Option<Rc<str>>>;

/// The variables a message, or one it refers to, selects on.
type Selectors = Rc<[Box<str>]>;

/// A supported language and its name in itself, for a language picker.
///
/// Declared with [`Builder::language`] and listed by [`Phrasebook::languages`].
/// Cheap to clone.
///
/// ```
/// use phrasebook_core::{Phrasebook, lang};
///
/// let book = Phrasebook::builder()
///     .language(lang!("sv-SE"), "Svenska")
///     .build();
///
/// for language in book.languages() {
///     assert_eq!(language.lang(), lang!("sv-SE"));
///     assert_eq!(language.name(), "Svenska");
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Language {
    lang: Lang,
    name: &'static str,
}

impl Language {
    /// The language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Its name in itself, such as `"Svenska"`.
    pub fn name(&self) -> &str {
        self.name
    }
}

/// The dictionary: every declared language's messages from every catalog.
///
/// Build one with [`Phrasebook::builder`] and hand out [`Phrases`] handles
/// with [`Phrasebook::phrases`]. Cloning is cheap: the bundles live behind
/// one `Rc` and two clones compare equal.
///
/// Each declared language gets one Fluent bundle holding every catalog's
/// source for it. A bundle is parsed when it is first needed, so an app
/// shipping five languages parses only the one it starts in (and the
/// fallback, once a message is missing).
///
/// # Examples
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Phrasebook, Source, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "hello = Hello\nbye = Bye"),
///     Source::new(SV_SE, "hello = Hej"),
/// ]);
///
/// let book = Phrasebook::builder()
///     .language(Lang::EN_US, "English")
///     .language(SV_SE, "Svenska")
///     .catalog(&APP)
///     .build();
///
/// let sv = book.phrases(SV_SE);
/// assert_eq!(&*sv.text("hello"), "Hej");
/// // Missing in Swedish: the fallback language, English.
/// assert_eq!(&*sv.text("bye"), "Bye");
/// // Missing everywhere: the id itself.
/// assert_eq!(&*sv.text("nope"), "nope");
///
/// assert_eq!(book.negotiate(["de-DE", "sv-FI", "en"]), SV_SE);
/// ```
#[derive(Clone)]
pub struct Phrasebook {
    pub(crate) inner: Rc<Inner>,
}

impl Phrasebook {
    /// Start declaring a phrasebook.
    pub fn builder() -> Builder {
        Builder {
            languages: Vec::new(),
            fallback: None,
            catalogs: Vec::new(),
            use_isolating: false,
            locale_numbers: true,
            _not_send: PhantomData,
        }
    }

    /// A handle in `lang`, or in the fallback language if `lang` is not
    /// declared.
    pub fn phrases(&self, lang: Lang) -> Phrases {
        Phrases::new(self.clone(), self.resolve(lang))
    }

    /// The declared languages, in the order they were declared.
    pub fn languages(&self) -> &[Language] {
        &self.inner.languages
    }

    /// The fallback language: where a message missing in a handle's language
    /// is looked up next.
    pub fn fallback(&self) -> Lang {
        self.inner.fallback
    }

    /// Whether `catalog` was added with [`Builder::catalog`], for an app's
    /// test that a library's catalog is in its phrasebook. Catalogs are
    /// compared by identity, so declare them as `static`s.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Phrasebook, Source};
    ///
    /// static APP: Catalog = Catalog::new("app", &[Source::new(Lang::EN_US, "title = App\n")]);
    /// static LIB: Catalog = Catalog::new("lib", &[Source::new(Lang::EN_US, "lib-ok = OK\n")]);
    ///
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .catalog(&APP)
    ///     .build();
    ///
    /// assert!(book.has_catalog(&APP));
    /// assert!(!book.has_catalog(&LIB));
    /// ```
    pub fn has_catalog(&self, catalog: &Catalog) -> bool {
        self.inner
            .catalogs
            .iter()
            .any(|added| ptr::eq(*added, catalog))
    }

    /// Whether `lang` is declared, or is the fallback.
    pub fn supports(&self, lang: Lang) -> bool {
        self.inner.cell(lang).is_some()
    }

    /// The best supported language for a list of preferred tags, most
    /// preferred first, such as `navigator.languages`.
    ///
    /// Each tag is parsed leniently ([`Lang::parse`]) and, in order, matched
    /// exactly, then against the closest declared language with the same
    /// language subtag: one in the same script before one in the same region,
    /// and the first declared among equals. Without any match, the fallback.
    ///
    /// Which language counts as the closest may be refined in minor releases.
    ///
    /// ```
    /// use phrasebook_core::{Lang, Phrasebook, lang};
    ///
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .language(lang!("zh-Hans"), "简体中文")
    ///     .language(lang!("zh-Hant"), "繁體中文")
    ///     .build();
    ///
    /// assert_eq!(book.negotiate(["en-GB", "zh-TW"]), Lang::EN_US);
    /// assert_eq!(book.negotiate(["de", "zh-TW"]), lang!("zh-Hant"));
    /// assert_eq!(book.negotiate(["de"]), Lang::EN_US);
    /// ```
    pub fn negotiate<'a>(&self, preferred: impl IntoIterator<Item = &'a str>) -> Lang {
        for wanted in preferred.into_iter().filter_map(Lang::parse) {
            if self.supports(wanted) {
                return wanted;
            }

            // Reversed, as the last of several equal keys is the greatest.
            let closest = self
                .inner
                .languages
                .iter()
                .rev()
                .map(Language::lang)
                .filter(|lang| lang.primary() == wanted.primary())
                .max_by_key(|&lang| closeness(wanted, lang));

            if let Some(lang) = closest {
                return lang;
            }
        }

        self.inner.fallback
    }

    /// `lang` if supported, else the fallback.
    pub(crate) fn resolve(&self, lang: Lang) -> Lang {
        if self.supports(lang) {
            lang
        } else {
            self.inner.fallback
        }
    }

    /// The phrasebook of `catalog` alone: every language it has a source for,
    /// its default language as the fallback.
    pub(crate) fn from_catalog(catalog: &'static Catalog) -> Phrasebook {
        let mut builder = Phrasebook::builder();

        for lang in catalog.languages() {
            builder = builder.language(lang, "");
        }

        builder.catalog(catalog).build()
    }
}

/// Two phrasebooks are equal when they were built alike, and so say the same:
/// the same languages, fallback, options and catalogs, in the same order.
/// Catalogs are compared by identity.
impl PartialEq for Phrasebook {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&*self.inner, &*other.inner);

        ptr::eq(a, b)
            || a.languages == b.languages
                && a.fallback == b.fallback
                && a.use_isolating == b.use_isolating
                && a.locale_numbers == b.locale_numbers
                && a.catalogs.len() == b.catalogs.len()
                && a.catalogs
                    .iter()
                    .zip(&b.catalogs)
                    .all(|(a, b)| ptr::eq(*a, *b))
    }
}

impl fmt::Debug for Phrasebook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phrasebook")
            .field("languages", &self.inner.languages)
            .field("fallback", &self.inner.fallback)
            .field(
                "catalogs",
                &self
                    .inner
                    .catalogs
                    .iter()
                    .map(|c| c.name())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// Declares a [`Phrasebook`]'s languages and catalogs.
#[derive(Debug)]
#[must_use = "a builder does nothing until built"]
pub struct Builder {
    languages: Vec<Language>,
    fallback: Option<Lang>,
    catalogs: Vec<&'static Catalog>,
    use_isolating: bool,
    locale_numbers: bool,
    /// Keeps it from being `Send` or `Sync`, as what it builds is neither, so
    /// that an option holding an `Rc` can be added without a breaking change.
    _not_send: PhantomData<Rc<()>>,
}

impl Builder {
    /// Declare a supported language with its name in itself, in picker
    /// order. The first declared language is the fallback unless
    /// [`Builder::fallback`] says otherwise. Declaring a language again has
    /// no effect.
    pub fn language(mut self, lang: Lang, name: &'static str) -> Self {
        if self.languages.iter().all(|l| l.lang != lang) {
            self.languages.push(Language { lang, name });
        }

        self
    }

    /// Declare each language of a list with its name in itself, in order, as
    /// [`Builder::language`] does: the first is the fallback unless
    /// [`Builder::fallback`] says otherwise. For an app whose languages come
    /// from a table of its own.
    ///
    /// ```
    /// use phrasebook_core::{Lang, Phrasebook, lang};
    ///
    /// const LANGUAGES: &[(Lang, &str)] = &[
    ///     (lang!("sv-SE"), "Svenska"),
    ///     (Lang::EN_US, "English"),
    /// ];
    ///
    /// let book = Phrasebook::builder()
    ///     .languages(LANGUAGES.iter().copied())
    ///     .build();
    ///
    /// assert_eq!(book.languages().len(), 2);
    /// assert_eq!(book.fallback(), lang!("sv-SE"));
    /// ```
    pub fn languages(self, languages: impl IntoIterator<Item = (Lang, &'static str)>) -> Self {
        languages
            .into_iter()
            .fold(self, |builder, (lang, name)| builder.language(lang, name))
    }

    /// Set the fallback language, for a fallback other than the first
    /// declared language, which is the fallback without this. It should be
    /// declared; if it is not, it still gets a bundle but is not listed in
    /// [`Phrasebook::languages`].
    ///
    /// ```
    /// use phrasebook_core::{Lang, Phrasebook, lang};
    ///
    /// let book = Phrasebook::builder()
    ///     .language(lang!("sv-SE"), "Svenska")
    ///     .language(Lang::EN_US, "English")
    ///     .fallback(Lang::EN_US)
    ///     .build();
    ///
    /// assert_eq!(book.fallback(), Lang::EN_US);
    /// assert_eq!(book.phrases(lang!("de-DE")).lang(), Lang::EN_US);
    /// ```
    pub fn fallback(mut self, lang: Lang) -> Self {
        self.fallback = Some(lang);
        self
    }

    /// Add a catalog. Earlier catalogs win a duplicate id, so an app adds
    /// its own catalog first and can override or translate a library's
    /// messages in it.
    ///
    /// A catalog's source for an undeclared language is ignored, and a
    /// declared language a catalog has no source for falls back for that
    /// catalog's messages.
    pub fn catalog(mut self, catalog: &'static Catalog) -> Self {
        self.catalogs.push(catalog);
        self
    }

    /// Whether to put Unicode bidi isolation marks around placeables. Off
    /// by default, since in HTML text nodes they show up as stray
    /// characters; a right-to-left app may want them on.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Phrasebook, Source, args};
    ///
    /// static APP: Catalog = Catalog::new("app", &[
    ///     Source::new(Lang::EN_US, "hello = Hello { $name }"),
    /// ]);
    ///
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .catalog(&APP)
    ///     .use_isolating(true)
    ///     .build();
    ///
    /// let text = book.phrases(Lang::EN_US).msg("hello", &args!(name = "Ada"));
    /// assert_eq!(text, "Hello \u{2068}Ada\u{2069}");
    /// ```
    pub fn use_isolating(mut self, on: bool) -> Self {
        self.use_isolating = on;
        self
    }

    /// Whether numbers are formatted in the handle's language, with the
    /// `browser` feature in the browser: `12345.5` as `12,345.5` in
    /// `en-US` and `12 345,5` in `sv-SE`, through the browser's
    /// `Intl.NumberFormat`, honouring `NUMBER()`'s options in a message
    /// (such as `minimumFractionDigits`, `useGrouping` and
    /// `style: "percent"`). On by default.
    ///
    /// Elsewhere, such as in an app's host-side tests, numbers are formatted
    /// as fluent does: no grouping and a `.` decimal separator, the same in
    /// every language.
    pub fn locale_numbers(mut self, on: bool) -> Self {
        self.locale_numbers = on;
        self
    }

    /// Build the phrasebook. Nothing is parsed yet.
    pub fn build(self) -> Phrasebook {
        let fallback = self
            .fallback
            .or_else(|| self.languages.first().map(|l| l.lang))
            .unwrap_or(Lang::EN_US);

        let mut langs = self.languages.iter().map(|l| l.lang).collect::<Vec<_>>();

        if !langs.contains(&fallback) {
            if !self.languages.is_empty() {
                tracing::warn!(%fallback, "phrasebook: the fallback language is not declared");
            }

            langs.push(fallback);
        }

        let bundles = langs
            .into_iter()
            .map(|lang| (lang, OnceCell::new()))
            .collect();

        Phrasebook {
            inner: Rc::new(Inner {
                languages: self.languages.into(),
                fallback,
                bundles,
                catalogs: self.catalogs.into(),
                use_isolating: self.use_isolating,
                locale_numbers: self.locale_numbers,
                texts: RefCell::new(HashMap::new()),
                logged: RefCell::new(HashMap::new()),
                errors_logged: RefCell::new(HashSet::new()),
                backstops: RefCell::new(Vec::new()),
                #[cfg(all(feature = "browser", target_arch = "wasm32"))]
                numbers: crate::intl::Numbers::default(),
            }),
        }
    }
}

pub(crate) struct Inner {
    languages: Box<[Language]>,
    fallback: Lang,
    /// The lazily built bundle of every declared language, and the fallback.
    bundles: Box<[(Lang, OnceCell<LangBundle>)]>,
    catalogs: Box<[&'static Catalog]>,
    use_isolating: bool,
    pub(crate) locale_numbers: bool,
    /// Plain texts, resolved once per language and id; `None` when neither
    /// the language nor the fallback defines the id.
    texts: RefCell<HashMap<Lang, Texts>>,
    /// Misses already logged, per language and id.
    logged: RefCell<HashMap<Lang, HashSet<Box<str>>>>,
    /// Ids whose format errors are already logged.
    errors_logged: RefCell<HashSet<Box<str>>>,
    /// The phrasebook of each catalog a handle has had as its backstop.
    backstops: RefCell<Vec<(&'static Catalog, Phrasebook)>>,
    /// The formatters of numbers outside a message.
    #[cfg(all(feature = "browser", target_arch = "wasm32"))]
    pub(crate) numbers: crate::intl::Numbers,
}

impl Inner {
    /// The phrasebook of `catalog` alone, built once.
    pub(crate) fn backstop(&self, catalog: &'static Catalog) -> Phrasebook {
        let mut backstops = self.backstops.borrow_mut();

        if let Some((_, book)) = backstops.iter().find(|(c, _)| ptr::eq(*c, catalog)) {
            return book.clone();
        }

        let book = Phrasebook::from_catalog(catalog);
        backstops.push((catalog, book.clone()));
        book
    }

    fn cell(&self, lang: Lang) -> Option<&OnceCell<LangBundle>> {
        let (_, cell) = self.bundles.iter().find(|(l, _)| *l == lang)?;
        Some(cell)
    }

    fn bundle(&self, lang: Lang) -> Option<&LangBundle> {
        Some(self.cell(lang)?.get_or_init(|| self.build_bundle(lang)))
    }

    fn build_bundle(&self, lang: Lang) -> LangBundle {
        let mut bundle = new_bundle(lang, self.use_isolating, self.locale_numbers);
        // The first definition of each name: its catalog's index and name, and
        // its key. The bundle keeps only that one, message or term.
        let mut seen = HashMap::<String, (usize, &str, String)>::new();

        for (index, catalog) in self.catalogs.iter().enumerate() {
            let Some(source) = catalog.source(lang) else {
                continue;
            };

            let resource = parse(source, |line, error| {
                tracing::error!(
                    catalog = catalog.name(),
                    %lang,
                    line,
                    "phrasebook: syntax error: {error}"
                );
            });

            for (key, name) in resource.entries().filter_map(entry_id) {
                if !owns(catalog, name) {
                    tracing::warn!(
                        catalog = catalog.name(),
                        %lang,
                        id = key,
                        prefix = catalog.prefix().unwrap_or_default(),
                        "phrasebook: id outside the catalog's prefix"
                    );
                }

                match seen.entry(name.to_owned()) {
                    Entry::Vacant(e) => {
                        e.insert((index, catalog.name(), key));
                    }
                    Entry::Occupied(e) if e.get().2 != key => {
                        let (_, first, by_id) = e.get();

                        tracing::warn!(
                            catalog = catalog.name(),
                            by = first,
                            by_id,
                            %lang,
                            id = key,
                            "phrasebook: a message and a term share a name; the first wins"
                        );
                    }
                    Entry::Occupied(e) if e.get().0 == index => {
                        tracing::warn!(
                            catalog = catalog.name(),
                            %lang,
                            id = key,
                            "phrasebook: id defined twice; the first wins"
                        );
                    }
                    Entry::Occupied(e) => {
                        let (_, first, _) = *e.get();

                        // An earlier catalog defining an id inside a later
                        // catalog's prefix is an app overriding or
                        // translating a library's message on purpose.
                        if catalog.prefix().is_some() && owns(catalog, name) {
                            tracing::debug!(
                                catalog = catalog.name(),
                                by = first,
                                %lang,
                                id = key,
                                "phrasebook: message overridden by an earlier catalog"
                            );
                        } else {
                            tracing::warn!(
                                catalog = catalog.name(),
                                by = first,
                                %lang,
                                id = key,
                                "phrasebook: id already defined by an earlier catalog, which wins"
                            );
                        }
                    }
                }
            }

            // Overriding entries are reported above; the bundle keeps the
            // first definition of each.
            let _ = bundle.add_resource(resource);
        }

        LangBundle {
            bundle,
            selectors: RefCell::new(HashMap::new()),
        }
    }

    /// Format `id` in `lang`, then in the fallback. `quiet` leaves a miss
    /// in `lang` unlogged, for a backstop's lookups. Format errors are
    /// logged once per id either way.
    pub(crate) fn format(
        &self,
        lang: Lang,
        id: &str,
        args: Option<&Args<'_>>,
        quiet: bool,
    ) -> Option<String> {
        if let Some(text) = self.format_in(lang, id, args) {
            return Some(text);
        }

        if lang == self.fallback {
            return None;
        }

        let text = self.format_in(self.fallback, id, args)?;

        if !quiet && self.first_miss(lang, id) {
            tracing::warn!(
                %lang,
                fallback = %self.fallback,
                id,
                "phrasebook: message missing, using the fallback language"
            );
        }

        Some(text)
    }

    /// [`Inner::format`] without arguments, cached per language and id.
    pub(crate) fn text(&self, lang: Lang, id: &str, quiet: bool) -> Option<Rc<str>> {
        if let Some(text) = self.texts.borrow().get(&lang).and_then(|t| t.get(id)) {
            return text.clone();
        }

        let text = self.format(lang, id, None, quiet).map(Rc::<str>::from);

        self.texts
            .borrow_mut()
            .entry(lang)
            .or_default()
            .insert(Box::from(id), text.clone());

        text
    }

    fn format_in(&self, lang: Lang, id: &str, args: Option<&Args<'_>>) -> Option<String> {
        let mut errors = Vec::new();
        let text = self.bundle(lang)?.format(id, args, &mut errors)?;

        if !errors.is_empty() && self.errors_logged.borrow_mut().insert(Box::from(id)) {
            for error in errors {
                tracing::warn!(%lang, id, "phrasebook: format error: {error}");
            }
        }

        Some(text)
    }

    /// Whether this is the first miss of `id` in `lang` to be logged.
    pub(crate) fn first_miss(&self, lang: Lang, id: &str) -> bool {
        let mut logged = self.logged.borrow_mut();
        let logged = logged.entry(lang).or_default();
        !logged.contains(id) && logged.insert(Box::from(id))
    }
}

/// One language's bundle and the selector variables of the messages
/// formatted in it so far.
struct LangBundle {
    bundle: Bundle,
    selectors: RefCell<HashMap<Box<str>, Selectors>>,
}

impl LangBundle {
    fn format(
        &self,
        id: &str,
        args: Option<&Args<'_>>,
        errors: &mut Vec<FluentError>,
    ) -> Option<String> {
        let message = self.bundle.get_message(id)?;
        let pattern = message.value()?;

        let owned;

        let args = match args {
            Some(args) if args.has_strings() => {
                let selectors = self.selectors(id);
                owned = numbered(&args.inner, &selectors);
                owned.as_ref().or(Some(&args.inner))
            }
            Some(args) => Some(&args.inner),
            None => None,
        };

        Some(
            self.bundle
                .format_pattern(pattern, args, errors)
                .into_owned(),
        )
    }

    /// The variables `id` selects a variant on, itself or through the messages
    /// it refers to, which are formatted with the same arguments. Worked out
    /// once. Terms see only the arguments given in the message.
    fn selectors(&self, id: &str) -> Selectors {
        if let Some(selectors) = self.selectors.borrow().get(id) {
            return selectors.clone();
        }

        let mut names = Vec::new();
        let mut seen = HashSet::new();
        let mut pending = vec![(id, None)];

        while let Some((id, attribute)) = pending.pop() {
            if !seen.insert((id, attribute)) {
                continue;
            }

            let Some(pattern) = self.pattern(id, attribute) else {
                continue;
            };

            walk(pattern, &mut |expression, is_selector| {
                if is_selector
                    && let Some(name) = number_variable(expression)
                    && !names.contains(&name)
                {
                    names.push(name);
                }

                if let ast::InlineExpression::MessageReference { id, attribute } = expression {
                    pending.push((id.name, attribute.as_ref().map(|a| a.name)));
                }
            });
        }

        let selectors = names.into_iter().map(Box::from).collect::<Selectors>();

        self.selectors
            .borrow_mut()
            .insert(Box::from(id), selectors.clone());

        selectors
    }

    fn pattern(&self, id: &str, attribute: Option<&str>) -> Option<&ast::Pattern<&str>> {
        let message = self.bundle.get_message(id)?;

        match attribute {
            Some(attribute) => Some(message.get_attribute(attribute)?.value()),
            None => message.value(),
        }
    }
}

/// The only function in a bundle.
const NUMBER: &str = "NUMBER";

/// fluent's `NUMBER()`, which also takes the digits an integer too large for an
/// `f64` is passed as (see [`Value`](crate::Value)), rounded.
fn number<'a>(positional: &[FluentValue<'a>], named: &FluentArgs<'_>) -> FluentValue<'a> {
    if let Some(FluentValue::String(digits)) = positional.first()
        && let Some(rounded) = large_integer(digits)
    {
        return builtins::NUMBER(&[FluentValue::from(rounded)], named);
    }

    builtins::NUMBER(positional, named)
}

/// A new empty bundle for `lang` with the built-in functions.
fn new_bundle(lang: Lang, use_isolating: bool, locale_numbers: bool) -> Bundle {
    let langid = lang
        .to_string()
        .parse::<LanguageIdentifier>()
        .unwrap_or_default();

    let mut bundle = Bundle::new(vec![langid]);
    bundle.set_use_isolating(use_isolating);
    // Only fails if a function is already defined, and the bundle is new.
    let _ = bundle.add_function(NUMBER, number);

    #[cfg(all(feature = "browser", target_arch = "wasm32"))]
    if locale_numbers {
        bundle.set_formatter(Some(crate::intl::format));
    }

    #[cfg(not(all(feature = "browser", target_arch = "wasm32")))]
    let _ = locale_numbers;

    bundle
}

/// Parse `source`, keeping whatever parsed and reporting each syntax error
/// with its 1-based line.
fn parse(source: &Source, mut report: impl FnMut(usize, &dyn fmt::Display)) -> FluentResource {
    match FluentResource::try_new(source.ftl().to_owned()) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            for error in errors {
                let line = line_of(source.ftl(), error.pos.start);
                report(line, &error);
            }

            resource
        }
    }
}

fn line_of(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|&b| b == b'\n').count() + 1
}

/// The key of an entry (a term keeps its leading `-`) and its name.
fn entry_id<'s>(entry: &ast::Entry<&'s str>) -> Option<(String, &'s str)> {
    match entry {
        ast::Entry::Message(m) => Some((m.id.name.to_owned(), m.id.name)),
        ast::Entry::Term(t) => Some((format!("-{}", t.id.name), t.id.name)),
        _ => None,
    }
}

/// The variable `selector` reads a number from: `$x`, or `NUMBER($x)`.
fn number_variable<'a>(selector: &ast::InlineExpression<&'a str>) -> Option<&'a str> {
    match selector {
        ast::InlineExpression::VariableReference { id } => Some(id.name),
        ast::InlineExpression::FunctionReference { id, arguments } if id.name == NUMBER => {
            number_variable(arguments.positional.first()?)
        }
        _ => None,
    }
}

/// `args` with every selected variable that is a number spelled as a string
/// turned into that number, or `None` if there is none to turn.
fn numbered<'a>(args: &'a FluentArgs<'_>, selected: &[Box<str>]) -> Option<FluentArgs<'a>> {
    let number = |name: &str, value: &FluentValue<'_>| match value {
        FluentValue::String(text) if selected.iter().any(|s| **s == *name) => decimal(text),
        _ => None,
    };

    if !args
        .iter()
        .any(|(name, value)| number(name, value).is_some())
    {
        return None;
    }

    let mut out = FluentArgs::with_capacity(args.iter().count());

    for (name, value) in args.iter() {
        match number(name, value) {
            Some(number) => out.set(name, number),
            None => out.set(name, value.clone()),
        }
    }

    Some(out)
}

/// The number `text` spells as a plain decimal: an optional `-`, digits, and
/// an optional `.` with digits after it. `None` for anything else, including
/// what `f64` parses beyond that (`nan`, `inf`, `1e3`, `+5`, `.5`), and for a
/// number an `f64` does not keep every digit of.
fn decimal(text: &str) -> Option<FluentNumber> {
    fn is_digits(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
    }

    let unsigned = text.strip_prefix('-').unwrap_or(text);

    let (integer, fraction) = match unsigned.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (unsigned, None),
    };

    if !is_digits(integer) || !fraction.is_none_or(is_digits) {
        return None;
    }

    let fraction = fraction.unwrap_or_default();

    let significant = integer
        .bytes()
        .chain(fraction.bytes())
        .skip_while(|&b| b == b'0')
        .count();

    let number = text.parse::<FluentNumber>().ok()?;

    // Zero has only the digits written after its point. Any other number has
    // to be in the range where an `f64` keeps `f64::DIGITS` of them.
    let (digits, in_range) = if significant == 0 {
        (fraction.len(), true)
    } else {
        (significant, number.value.is_normal())
    };

    (in_range && digits <= f64::DIGITS as usize).then_some(number)
}
