use alloc::borrow::ToOwned;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::fmt;
use core::mem;
use std::thread_local;

use fluent_bundle::FluentValue;
use fluent_bundle::types::{FluentNumber, FluentNumberOptions};

use crate::{Args, Catalog, Lang, Language, Phrasebook};

/// The handle components use: a [`Phrasebook`] open at one language.
///
/// Cloning is cheap (an `Rc` and a few words), and two handles compare
/// equal when they share a phrasebook, a language and a backstop, so a
/// component tree handed one re-renders only when the language changes.
///
/// # Lookup
///
/// A message is formatted in the first of these that defines it:
///
/// 1. the handle's language;
/// 2. the phrasebook's fallback language;
/// 3. the handle's backstop catalog, if it has one
///    ([`Phrases::with_backstop`]): in the handle's language if the catalog
///    has a source for it, else in the catalog's default language;
/// 4. otherwise the result is the id itself, so the hole is visible on the
///    page rather than blank.
///
/// Each miss (the handle's language lacking a message, or every bundle
/// lacking it) is logged once per id and language with `tracing`, and
/// format errors (a missing argument, say) once per id, so a page that
/// re-renders often does not drown the console.
///
/// # Examples
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Phrasebook, Source, args};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, r#"
/// greeting = Hello, { $name }!
/// items = { $count ->
///     [one] One item
///    *[other] { $count } items
/// }
/// "#),
/// ]);
///
/// let book = Phrasebook::builder()
///     .language(Lang::EN_US, "English")
///     .catalog(&APP)
///     .build();
///
/// let phrases = book.phrases(Lang::EN_US);
///
/// assert_eq!(phrases.msg("greeting", &args!(name = "Ada")), "Hello, Ada!");
/// assert_eq!(phrases.msg("items", &args!(count = 1)), "One item");
/// // A count passed as its digits selects the same variant.
/// assert_eq!(phrases.msg("items", &args!(count = "1")), "One item");
/// assert_eq!(phrases.msg("items", &args!(count = 3)), "3 items");
/// ```
#[derive(Clone)]
pub struct Phrases {
    book: Phrasebook,
    lang: Lang,
    backstop: Option<Backstop>,
}

#[derive(Clone)]
struct Backstop {
    catalog: &'static Catalog,
    book: Phrasebook,
}

thread_local! {
    static EMPTY: Phrasebook = Phrasebook::builder().build();
    static CATALOGS: RefCell<Vec<(usize, Phrasebook)>> = const { RefCell::new(Vec::new()) };
}

/// The phrasebook of `catalog` alone, built once per thread: every language
/// it has a source for, its default language as the fallback.
fn catalog_book(catalog: &'static Catalog) -> Phrasebook {
    let address = catalog as *const Catalog as usize;

    CATALOGS.with(|books| {
        if let Some((_, book)) = books.borrow().iter().find(|(a, _)| *a == address) {
            return book.clone();
        }

        let mut builder = Phrasebook::builder();

        for lang in catalog.languages() {
            builder = builder.language(lang, "");
        }

        let book = builder.catalog(catalog).build();
        books.borrow_mut().push((address, book.clone()));
        book
    })
}

impl Phrases {
    pub(crate) fn new(book: Phrasebook, lang: Lang) -> Phrases {
        Phrases {
            book,
            lang,
            backstop: None,
        }
    }

    /// A handle with no catalogs, so every lookup renders the id; shared per
    /// thread, so every call returns an equal handle. For a component used
    /// where nothing provides a handle.
    ///
    /// ```
    /// use phrasebook_core::Phrases;
    ///
    /// let phrases = Phrases::empty();
    /// assert_eq!(&*phrases.text("hello"), "hello");
    /// assert!(phrases == Phrases::empty());
    /// ```
    pub fn empty() -> Phrases {
        let book = EMPTY.with(Phrasebook::clone);
        let lang = book.fallback();
        Phrases::new(book, lang)
    }

    /// `catalog` alone, in its default language (that of its first source),
    /// built once per thread per catalog: what a library renders when
    /// nothing provides a handle. Its other languages are reachable with
    /// [`Phrases::with_lang`]; their [`Language::name`]s are empty.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Phrases, Source};
    ///
    /// static LIB: Catalog = Catalog::new("lib", &[
    ///     Source::new(Lang::EN_US, "lib-hello = Hello"),
    /// ])
    /// .with_prefix("lib-");
    ///
    /// let phrases = Phrases::from_catalog(&LIB);
    /// assert_eq!(phrases.lang(), Lang::EN_US);
    /// assert_eq!(&*phrases.text("lib-hello"), "Hello");
    /// assert!(phrases == Phrases::from_catalog(&LIB));
    /// ```
    pub fn from_catalog(catalog: &'static Catalog) -> Phrases {
        let book = catalog_book(catalog);
        let lang = book.fallback();
        Phrases::new(book, lang)
    }

    /// The same handle, consulting `catalog` when every bundle in the chain
    /// lacks a message (see [Lookup](Phrases#lookup)). It replaces the
    /// backstop the handle has, if any.
    ///
    /// A library component uses this on the handle its app provides, so its
    /// own messages render even when the app did not add its catalog, or
    /// not in this language. A message found only in the backstop is not
    /// logged as missing.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Phrasebook, Source};
    ///
    /// static APP: Catalog = Catalog::new("app", &[
    ///     Source::new(Lang::EN_US, "hello = Hello"),
    /// ]);
    ///
    /// static LIB: Catalog = Catalog::new("lib", &[
    ///     Source::new(Lang::EN_US, "lib-sign-in = Sign in"),
    /// ])
    /// .with_prefix("lib-");
    ///
    /// // The app did not add the library's catalog.
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .catalog(&APP)
    ///     .build();
    ///
    /// let phrases = book.phrases(Lang::EN_US).with_backstop(&LIB);
    /// assert_eq!(&*phrases.text("lib-sign-in"), "Sign in");
    /// assert_eq!(&*phrases.text("hello"), "Hello");
    /// ```
    pub fn with_backstop(&self, catalog: &'static Catalog) -> Phrases {
        Phrases {
            book: self.book.clone(),
            lang: self.lang,
            backstop: Some(Backstop {
                catalog,
                book: catalog_book(catalog),
            }),
        }
    }

    /// The handle's language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// The phrasebook's declared languages, for a language picker.
    pub fn languages(&self) -> &[Language] {
        self.book.languages()
    }

    /// The phrasebook this handle reads.
    pub fn phrasebook(&self) -> &Phrasebook {
        &self.book
    }

    /// The same bundles (and backstop) in another language, or in the
    /// fallback language if `lang` is not declared. An app's root calls
    /// this on a language change and provides the result.
    ///
    /// ```
    /// use phrasebook_core::{Lang, Phrasebook, lang};
    ///
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .language(lang!("sv-SE"), "Svenska")
    ///     .build();
    ///
    /// let phrases = book.phrases(Lang::EN_US);
    /// assert_eq!(phrases.with_lang(lang!("sv-SE")).lang(), lang!("sv-SE"));
    /// assert_eq!(phrases.with_lang(lang!("de-DE")).lang(), Lang::EN_US);
    /// ```
    pub fn with_lang(&self, lang: Lang) -> Phrases {
        Phrases {
            book: self.book.clone(),
            lang: self.book.resolve(lang),
            backstop: self.backstop.clone(),
        }
    }

    /// A message without arguments, or its id if nothing defines it.
    ///
    /// Resolved once per language and id and handed out as an `Rc` clone
    /// after that.
    pub fn text(&self, id: &str) -> Rc<str> {
        match self.try_text(id) {
            Some(text) => text,
            None => {
                self.missing(id);
                Rc::from(id)
            }
        }
    }

    /// A message with arguments, or its id if nothing defines it.
    ///
    /// A variable the message selects a variant on (`{ $count -> ... }` or
    /// `{ NUMBER($count) -> ... }`, at any depth and in the messages it refers
    /// to) that is passed as a string spelling a number is formatted as that
    /// number, so `[one]` and `[1]` match whether the caller passed `1` or
    /// `"1"`. Other variables are left as written.
    ///
    /// Only a plain decimal of at most 15 significant digits counts as a
    /// number: an optional `-`, digits, and an optional `.` with digits after
    /// it. Any other string, such as `"Nan"`, `"1e3"` or a long serial number,
    /// is left as written too.
    pub fn msg(&self, id: &str, args: &Args<'_>) -> String {
        match self.try_msg(id, args) {
            Some(text) => text,
            None => {
                self.missing(id);
                id.to_owned()
            }
        }
    }

    /// [`Phrases::text`] without the fallback to the id: `None` when nothing
    /// in the chain defines it.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Phrases, Source};
    ///
    /// static APP: Catalog = Catalog::new("app", &[
    ///     Source::new(Lang::EN_US, "error-404 = Not found"),
    /// ]);
    ///
    /// let phrases = Phrases::from_catalog(&APP);
    /// assert_eq!(phrases.try_text("error-404").as_deref(), Some("Not found"));
    /// assert_eq!(phrases.try_text("error-500"), None);
    /// ```
    pub fn try_text(&self, id: &str) -> Option<Rc<str>> {
        if let Some(text) = self.book.inner.text(self.lang, id, false) {
            return Some(text);
        }

        let backstop = self.backstop.as_ref()?;
        let lang = backstop.book.resolve(self.lang);
        let text = backstop.book.inner.text(lang, id, true)?;
        self.backstopped(id, backstop);
        Some(text)
    }

    /// [`Phrases::msg`] without the fallback to the id: `None` when nothing
    /// in the chain defines it.
    pub fn try_msg(&self, id: &str, args: &Args<'_>) -> Option<String> {
        if let Some(text) = self.book.inner.format(self.lang, id, Some(args), false) {
            return Some(text);
        }

        let backstop = self.backstop.as_ref()?;
        let lang = backstop.book.resolve(self.lang);
        let text = backstop.book.inner.format(lang, id, Some(args), true)?;
        self.backstopped(id, backstop);
        Some(text)
    }

    /// A number shown outside a message, such as in a table cell, formatted
    /// as numbers in messages are (see [`Builder::locale_numbers`]): in the
    /// handle's language in the browser, as fluent does elsewhere. For
    /// other options, pass the number to a message using `NUMBER()`.
    ///
    /// ```
    /// use phrasebook_core::Phrases;
    ///
    /// // Outside the browser.
    /// assert_eq!(Phrases::empty().number(12345.5), "12345.5");
    /// ```
    ///
    /// [`Builder::locale_numbers`]: crate::Builder::locale_numbers
    pub fn number(&self, value: f64) -> String {
        let number = FluentNumber::new(value, FluentNumberOptions::default());

        #[cfg(all(feature = "browser", target_arch = "wasm32"))]
        if self.book.inner.locale_numbers
            && let Some(text) = crate::intl::number(self.lang, &number)
        {
            return text;
        }

        number.as_string().into_owned()
    }

    /// A message in parts, split where the translation places the arguments
    /// `names`, for markup in their place, such as a user's name in
    /// `<strong>`. The parts come in the order the translation has them.
    ///
    /// The other arguments are formatted as in [`Phrases::msg`], and a value
    /// `args` gives for one of `names` is ignored. An argument the message uses
    /// twice is two parts, and one it does not use is none.
    ///
    /// ```
    /// use phrasebook_core::{Catalog, Lang, Part, Phrasebook, Source, args, lang};
    ///
    /// const SV_SE: Lang = lang!("sv-SE");
    ///
    /// static APP: Catalog = Catalog::new("app", &[
    ///     Source::new(Lang::EN_US, "moved = Moved { $user } to { $team } { $when }"),
    ///     Source::new(SV_SE, "moved = { $when } flyttades { $user } till { $team }"),
    /// ]);
    ///
    /// let book = Phrasebook::builder()
    ///     .language(Lang::EN_US, "English")
    ///     .language(SV_SE, "Svenska")
    ///     .catalog(&APP)
    ///     .build();
    ///
    /// let parts = book
    ///     .phrases(SV_SE)
    ///     .msg_parts("moved", &args!(when = "Idag"), &["user", "team"])
    ///     .collect::<Vec<_>>();
    ///
    /// assert_eq!(parts, [
    ///     Part::Text("Idag flyttades ".into()),
    ///     Part::Arg("user"),
    ///     Part::Text(" till ".into()),
    ///     Part::Arg("team"),
    /// ]);
    /// ```
    pub fn msg_parts<'n>(
        &self,
        id: &str,
        args: &Args<'_>,
        names: &[&'n str],
    ) -> impl Iterator<Item = Part<'n>> + use<'n> {
        let mut marked = Args::new();

        for (key, value) in args.inner.iter() {
            if names.contains(&key) {
                continue;
            }

            let value = match value {
                FluentValue::String(text) if text.contains(OPEN) => {
                    FluentValue::from(text.replace(OPEN, "\u{FFFD}"))
                }
                value => value.clone(),
            };

            marked.inner.set(key, value);
        }

        for (index, name) in names.iter().enumerate() {
            marked.inner.set(*name, format!("{OPEN}{index}{CLOSE}"));
        }

        split(&self.msg(id, &marked), names).into_iter()
    }

    fn missing(&self, id: &str) {
        if self.book.inner.first_miss(self.lang, id) {
            tracing::warn!(lang = %self.lang, id, "phrasebook: message missing");
        }
    }

    fn backstopped(&self, id: &str, backstop: &Backstop) {
        if self.book.inner.first_miss(self.lang, id) {
            tracing::debug!(
                lang = %self.lang,
                id,
                catalog = backstop.catalog.name(),
                "phrasebook: message from the backstop catalog"
            );
        }
    }
}

/// Around the index of a name in [`Phrases::msg_parts`]. Noncharacters, which
/// Unicode reserves for internal use, so no text has a use for them.
const OPEN: char = '\u{FDD0}';
const CLOSE: char = '\u{FDD1}';

/// Bidi isolation around an argument, with `use_isolating`.
const ISOLATE: char = '\u{2068}';
const POP_ISOLATE: char = '\u{2069}';

/// Split `text` at each marked index of `names`.
fn split<'n>(text: &str, names: &[&'n str]) -> Vec<Part<'n>> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut rest = text;

    while let Some((before, after)) = rest.split_once(OPEN) {
        let marked = after.split_once(CLOSE).and_then(|(index, after)| {
            let name = names.get(index.parse::<usize>().ok()?)?;
            Some((*name, after))
        });

        // The message itself has the character.
        let Some((name, after)) = marked else {
            current.push_str(before);
            current.push(OPEN);
            rest = after;
            continue;
        };

        let isolated = before
            .strip_suffix(ISOLATE)
            .zip(after.strip_prefix(POP_ISOLATE));

        let (before, after) = isolated.unwrap_or((before, after));
        current.push_str(before);

        if !current.is_empty() {
            parts.push(Part::Text(mem::take(&mut current)));
        }

        parts.push(Part::Arg(name));
        rest = after;
    }

    current.push_str(rest);

    if !current.is_empty() {
        parts.push(Part::Text(current));
    }

    parts
}

/// A part of a message, from [`Phrases::msg_parts`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part<'a> {
    /// Text, never empty.
    Text(String),
    /// Where the translation places the argument of this name.
    Arg(&'a str),
}

/// Equal when they share a phrasebook (by pointer), a language and a
/// backstop catalog (by pointer).
impl PartialEq for Phrases {
    fn eq(&self, other: &Self) -> bool {
        self.lang == other.lang
            && self.book.ptr_eq(&other.book)
            && match (&self.backstop, &other.backstop) {
                (None, None) => true,
                (Some(a), Some(b)) => core::ptr::eq(a.catalog, b.catalog),
                _ => false,
            }
    }
}

impl fmt::Debug for Phrases {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Phrases")
            .field("lang", &self.lang)
            .field("phrasebook", &self.book)
            .field(
                "backstop",
                &self.backstop.as_ref().map(|b| b.catalog.name()),
            )
            .finish()
    }
}
