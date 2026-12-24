//! Checks of a catalog, for an app's or a library's tests.
//!
//! ```
//! use phrasebook::{Catalog, Lang, Source, check, lang};
//!
//! const SV_SE: Lang = lang!("sv-SE");
//!
//! static L10N: Catalog = Catalog::new("app", &[
//!     Source::new(Lang::EN_US, "hello = Hello\nitems = { $count ->\n    [one] One item\n   *[other] { $count } items\n}\n"),
//!     Source::new(SV_SE, "hello = Hej\nitems = { $count ->\n    [one] En sak\n   *[other] { $count } saker\n}\n"),
//! ]);
//!
//! check::catalog(&L10N).unwrap();
//! check::parity(&L10N, SV_SE).unwrap();
//! assert_eq!(check::ids(&L10N, SV_SE), ["hello", "items"]);
//! ```
//!
//! A failing check lists every problem it found:
//!
//! ```
//! use phrasebook::{Catalog, Lang, Source, check};
//!
//! static LIB: Catalog = Catalog::new("lib", &[
//!     Source::new(Lang::EN_US, "lib-a = A\nlib-a = Again\nb = B\n"),
//! ])
//! .with_prefix("lib-");
//!
//! let problems = check::catalog(&LIB).unwrap_err();
//! assert_eq!(problems.to_string(), "\
//! lib en-US: `lib-a` is defined twice
//! lib en-US: `b` does not start with the catalog's prefix `lib-`");
//! ```
//!
//! An app's test module usually needs only [`all`], naming the library
//! catalogs it translates, and [`Phrasebook::has_catalog`] for each of them,
//! plus [`coverage`] if it collects the ids its code asks for:
//!
//! ```
//! use phrasebook::{Catalog, Lang, Phrasebook, Source, check, lang};
//!
//! # static LIB: Catalog = Catalog::new("lib", &[Source::new(Lang::EN_US, "lib-ok = OK\n")]).with_prefix("lib-");
//! static L10N: Catalog = Catalog::new("app", &[
//!     Source::new(Lang::EN_US, "title = App\n"),
//!     Source::new(lang!("sv-SE"), "title = App\nlib-ok = Okej\n"),
//! ]);
//!
//! fn phrasebook() -> Phrasebook {
//!     Phrasebook::builder()
//!         .language(Lang::EN_US, "English")
//!         .language(lang!("sv-SE"), "Svenska")
//!         .catalog(&L10N)
//!         .catalog(&LIB)
//!         .build()
//! }
//!
//! // In `#[test]` functions:
//! check::all(&L10N, &[&LIB]).unwrap();
//! assert!(phrasebook().has_catalog(&LIB));
//! ```
//!
//! [`Phrasebook::has_catalog`]: crate::Phrasebook::has_catalog

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::iter;
use core::ptr;
use std::collections::HashSet;
use std::collections::hash_map::{Entry, HashMap};

use fluent_bundle::resolver::ResolverError;
use fluent_bundle::resolver::errors::ReferenceKind;
use fluent_bundle::{FluentArgs, FluentError, FluentResource, FluentValue};
use fluent_syntax::ast;

use crate::syntax::{NUMBER, entry_id, new_bundle, owns, parse, walk};
use crate::{Catalog, Lang, Source};

type Pattern<'a> = ast::Pattern<&'a str>;
type Inline<'a> = ast::InlineExpression<&'a str>;

/// Every source parses; no language has two sources; no id is defined
/// twice in a source, nor a message and a term with the same name, of which
/// only the first can be used; every id has the catalog's prefix; every reference to a
/// message, term, attribute or function resolves and none leads back to where
/// it started, in every variant and whether or not a message uses it; and
/// every message and attribute formats without errors, given a placeholder for
/// every variable it uses.
///
/// References resolve within the source they are in. For a catalog that refers
/// to a library's messages or terms, [`all`] takes the libraries.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "items = { $count ->\n    [one] One\n   *[other] { -brnad }\n}\n"),
/// ]);
///
/// let problems = check::catalog(&APP).unwrap_err();
/// assert_eq!(
///     problems.to_string(),
///     "app en-US: `items` does not format: Resolver error: Unknown term: -brnad"
/// );
/// ```
pub fn catalog(catalog: &Catalog) -> Result<(), Problems> {
    sources(catalog, &[])
}

/// [`catalog`], with references also resolved in `libraries`.
fn sources(catalog: &Catalog, libraries: &[&Catalog]) -> Result<(), Problems> {
    let mut problems = Problems::default();
    let mut langs = HashSet::new();

    for source in catalog.sources() {
        let lang = source.lang();
        let mut report = |message: String| problems.push(catalog, lang, message);

        if !langs.insert(lang) {
            report("a second source for this language, which is ignored".to_owned());
            continue;
        }

        check_source(catalog, source, libraries, &mut report);
    }

    problems.into_result()
}

fn check_source(
    catalog: &Catalog,
    source: &Source,
    libraries: &[&Catalog],
    report: &mut dyn FnMut(String),
) {
    let resource = parse(source, |line, error| {
        report(format!("syntax error on line {line}: {error}"));
    });

    let mut first = HashMap::new();

    for (key, name) in resource.entries().filter_map(entry_id) {
        match first.entry(name) {
            Entry::Vacant(e) => {
                e.insert(key.clone());
            }
            Entry::Occupied(e) if *e.get() == key => {
                report(format!("`{key}` is defined twice"));
            }
            Entry::Occupied(e) => report(format!(
                "`{key}` is hidden by `{}`, as a message and a term cannot share a name",
                e.get()
            )),
        }

        if !owns(catalog, name) {
            let prefix = catalog.prefix().unwrap_or_default();
            report(format!(
                "`{key}` does not start with the catalog's prefix `{prefix}`"
            ));
        }
    }

    let libraries = parse_all(libraries, source.lang());
    let mut scope = Scope::default();
    let mut bundle = new_bundle(source.lang());

    for resource in iter::once(&resource).chain(&libraries) {
        scope.add(resource);
        // Duplicates are reported on their own.
        let _ = bundle.add_resource(resource);
    }

    let library_ids = libraries.iter().flat_map(FluentResource::entries);

    for (key, name) in library_ids.filter_map(entry_id) {
        if let Some(by) = first.get(name)
            && *by != key
        {
            report(format!(
                "`{by}` hides a library's `{key}`, as a message and a term cannot share a name"
            ));
        }
    }

    let mut checked = HashSet::new();

    for entry in resource.entries() {
        let Some((key, name)) = entry_id(entry) else {
            continue;
        };

        // Only the first definition is ever used.
        if !checked.insert(name) {
            continue;
        }

        let (value, attributes, is_message) = match entry {
            ast::Entry::Message(m) => (m.value.as_ref(), &m.attributes, true),
            ast::Entry::Term(t) => (Some(&t.value), &t.attributes, false),
            _ => continue,
        };

        let patterns = value.map(|value| (key.clone(), value)).into_iter().chain(
            attributes
                .iter()
                .map(|a| (format!("{key}.{}", a.id.name), &a.value)),
        );

        for (name, pattern) in patterns {
            let mut errors = scope.reference_errors(pattern);

            // A term is formatted as part of the messages using it.
            if is_message {
                let mut args = FluentArgs::new();

                for variable in scope.variables(pattern).names {
                    args.set(variable, FluentValue::from(1));
                }

                let mut found = Vec::new();
                let _ = bundle.format_pattern(pattern, Some(&args), &mut found);
                errors.extend(found.into_iter().filter(|e| !is_reference_error(e)));
            }

            for error in errors {
                report(format!("`{name}` does not format: {error}"));
            }
        }
    }
}

/// Whether [`Scope::reference_errors`] finds `error`, and in the pattern it
/// is in, where formatting reports it for every pattern that leads there.
fn is_reference_error(error: &FluentError) -> bool {
    match error {
        FluentError::ResolverError(ResolverError::Reference(kind)) => {
            !matches!(kind, ReferenceKind::Variable { .. })
        }
        FluentError::ResolverError(error) => {
            matches!(error, ResolverError::NoValue(_) | ResolverError::Cyclic)
        }
        _ => false,
    }
}

/// What parses of each catalog's source for `lang`.
fn parse_all(catalogs: &[&Catalog], lang: Lang) -> Vec<FluentResource> {
    catalogs
        .iter()
        .filter_map(|catalog| catalog.source(lang))
        .map(|source| parse(source, |_, _| {}))
        .collect()
}

/// What names refer to in one language, as in a phrasebook's bundle: the
/// first definition of a name wins, and messages and terms share their names.
#[derive(Default)]
struct Scope<'a> {
    entries: HashMap<&'a str, &'a ast::Entry<&'a str>>,
}

/// The variables a pattern uses, itself or through the messages it refers to.
struct Variables<'a> {
    names: Vec<&'a str>,
    /// Whether every message it refers to was found, so none is left out.
    complete: bool,
}

impl<'a> Scope<'a> {
    fn new(resources: &'a [FluentResource]) -> Self {
        let mut scope = Scope::default();

        for resource in resources {
            scope.add(resource);
        }

        scope
    }

    fn add(&mut self, resource: &'a FluentResource) {
        for entry in resource.entries() {
            if let Some((_, name)) = entry_id(entry) {
                self.entries.entry(name).or_insert(entry);
            }
        }
    }

    fn message(&self, id: &str) -> Option<&'a ast::Message<&'a str>> {
        match self.entries.get(id)? {
            ast::Entry::Message(message) => Some(message),
            _ => None,
        }
    }

    fn term(&self, id: &str) -> Option<&'a ast::Term<&'a str>> {
        match self.entries.get(id)? {
            ast::Entry::Term(term) => Some(term),
            _ => None,
        }
    }

    /// The pattern `expression` refers to, `None` if it is not a reference to
    /// one, or the error fluent formats it with.
    fn resolve(&self, expression: &Inline<'a>) -> Result<Option<&'a Pattern<'a>>, ResolverError> {
        let pattern = match expression {
            ast::InlineExpression::MessageReference { id, attribute } => {
                let message = self.message(id.name);

                match (message, attribute) {
                    (Some(message), Some(attribute)) => {
                        find_attribute(&message.attributes, attribute.name)
                    }
                    (Some(message), None) => {
                        let no_value = || ResolverError::NoValue(id.name.to_owned());
                        Some(message.value.as_ref().ok_or_else(no_value)?)
                    }
                    (None, _) => None,
                }
            }
            ast::InlineExpression::TermReference { id, attribute, .. } => {
                let term = self.term(id.name);

                match attribute {
                    Some(attribute) => {
                        term.and_then(|t| find_attribute(&t.attributes, attribute.name))
                    }
                    None => term.map(|t| &t.value),
                }
            }
            ast::InlineExpression::FunctionReference { id, .. } if id.name != NUMBER => None,
            _ => return Ok(None),
        };

        match pattern {
            Some(pattern) => Ok(Some(pattern)),
            None => Err(expression.into()),
        }
    }

    /// The references in `pattern` that lead nowhere, each once, and whether
    /// any leads back to it.
    fn reference_errors(&self, pattern: &'a Pattern<'a>) -> Vec<FluentError> {
        let mut errors = Vec::new();

        walk(pattern, &mut |expression, _| {
            if let Err(error) = self.resolve(expression) {
                let error = FluentError::from(error);

                if !errors.contains(&error) {
                    errors.push(error);
                }
            }
        });

        if self.is_cyclic(pattern) {
            errors.push(ResolverError::Cyclic.into());
        }

        errors
    }

    fn is_cyclic(&self, pattern: &'a Pattern<'a>) -> bool {
        let mut seen = HashSet::new();
        let mut pending = vec![pattern];
        let mut cyclic = false;

        while let Some(next) = pending.pop() {
            walk(next, &mut |expression, _| {
                if let Ok(Some(target)) = self.resolve(expression) {
                    cyclic |= ptr::eq(target, pattern);

                    if seen.insert(ptr::from_ref(target)) {
                        pending.push(target);
                    }
                }
            });
        }

        cyclic
    }

    /// A term's own variables are left out: they are the arguments the message
    /// gives it.
    fn variables(&self, pattern: &'a Pattern<'a>) -> Variables<'a> {
        let mut out = Variables {
            names: Vec::new(),
            complete: true,
        };

        let mut seen = HashSet::new();
        let mut pending = vec![pattern];

        while let Some(next) = pending.pop() {
            if !seen.insert(ptr::from_ref(next)) {
                continue;
            }

            walk(next, &mut |expression, _| match expression {
                ast::InlineExpression::VariableReference { id } => {
                    if !out.names.contains(&id.name) {
                        out.names.push(id.name);
                    }
                }
                ast::InlineExpression::MessageReference { .. } => match self.resolve(expression) {
                    Ok(target) => pending.extend(target),
                    Err(_) => out.complete = false,
                },
                _ => {}
            });
        }

        out
    }
}

fn find_attribute<'a>(
    attributes: &'a [ast::Attribute<&'a str>],
    name: &str,
) -> Option<&'a Pattern<'a>> {
    let attribute = attributes.iter().find(|a| a.id.name == name)?;
    Some(&attribute.value)
}

/// `lang` defines exactly the message ids of the catalog's default
/// language (its first source), each with a value if it has one there, and
/// uses no variable in a message that the default language's does not, which
/// the code would not pass. Leaving a variable out is fine. Variables count
/// where a lookup shows them: in a message's value and the messages it refers
/// to. Terms are a translation's own business and are not compared.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "hi = Hello { $name }\nbye = Bye\n"),
///     Source::new(SV_SE, "hi = Hej { $namn }\nbye =\n    .title = Adjö\n"),
/// ]);
///
/// let problems = check::parity(&APP, SV_SE).unwrap_err();
/// assert_eq!(problems.to_string(), "\
/// app sv-SE: `hi` uses `$namn`, which the message it translates does not
/// app sv-SE: `bye` has no value, which the message it translates has");
/// ```
///
/// An app that translates a library's messages in its own catalog checks
/// it with [`parity_with`] instead.
pub fn parity(catalog: &Catalog, lang: Lang) -> Result<(), Problems> {
    parity_with(catalog, lang, &[])
}

/// As [`parity`], for a catalog that also translates the messages of
/// `libraries`: an id in `lang` that the catalog's default language lacks
/// is accepted when one of `libraries` defines it in that library's default
/// language, whose message it is then compared to. Library ids are never
/// required in the catalog.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
///
/// static LIB: Catalog = Catalog::new("lib", &[
///     Source::new(Lang::EN_US, "lib-sign-in = Sign in\nlib-sign-out = Sign out\n"),
/// ])
/// .with_prefix("lib-");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "title = Mafia\n"),
///     Source::new(SV_SE, "title = Maffia\nlib-sign-in = Logga in\nlib-sing-out = Logga ut\n"),
/// ]);
///
/// assert!(check::parity(&APP, SV_SE).is_err());
///
/// let problems = check::parity_with(&APP, SV_SE, &[&LIB]).unwrap_err();
/// assert_eq!(
///     problems.to_string(),
///     "app sv-SE: `lib-sing-out` is defined neither in en-US nor in any given library"
/// );
/// ```
pub fn parity_with(catalog: &Catalog, lang: Lang, libraries: &[&Catalog]) -> Result<(), Problems> {
    let mut problems = Problems::default();

    let Some(default) = catalog.default_lang() else {
        problems.push(catalog, lang, "the catalog has no sources".to_owned());
        return problems.into_result();
    };

    if catalog.source(lang).is_none() {
        problems.push(catalog, lang, "no source for this language".to_owned());
        return problems.into_result();
    }

    let expected = ids(catalog, default);
    let actual = ids(catalog, lang);

    let expected_set = expected.iter().collect::<HashSet<_>>();
    let actual_set = actual.iter().collect::<HashSet<_>>();

    let library_ids = libraries
        .iter()
        .filter_map(|library| Some(ids(library, library.default_lang()?)))
        .flatten()
        .collect::<HashSet<_>>();

    for id in &expected {
        if !actual_set.contains(id) {
            problems.push(
                catalog,
                lang,
                format!("`{id}` is missing (defined in {default})"),
            );
        }
    }

    let with_libraries = |catalog, lang| {
        let catalogs = iter::once(catalog).chain(libraries.iter().copied());
        parse_all(&catalogs.collect::<Vec<_>>(), lang)
    };

    let translation = with_libraries(catalog, lang);
    let translation = Scope::new(&translation);

    // The catalog's default language, and each library's.
    let originals = iter::once(catalog)
        .chain(libraries.iter().copied())
        .filter_map(|catalog| Some(with_libraries(catalog, catalog.default_lang()?)))
        .collect::<Vec<_>>();

    let originals = originals
        .iter()
        .map(|resources| Scope::new(resources))
        .collect::<Vec<_>>();

    for id in &actual {
        if expected_set.contains(id) || library_ids.contains(id) {
            for message in differences(&translation, &originals, id) {
                problems.push(catalog, lang, message);
            }

            continue;
        }

        let message = if libraries.is_empty() {
            format!("`{id}` is not defined in {default}")
        } else {
            format!("`{id}` is defined neither in {default} nor in any given library")
        };

        problems.push(catalog, lang, message);
    }

    problems.into_result()
}

/// What keeps a lookup of `id` in `translation` from showing what it does in
/// the default languages, `originals`. An app overriding a library's message in
/// its default language too may use fewer variables there than the library
/// passes, so one that any of `originals` uses is fine.
fn differences(translation: &Scope<'_>, originals: &[Scope<'_>], id: &str) -> Vec<String> {
    let Some(message) = translation.message(id) else {
        return Vec::new();
    };

    let originals = originals
        .iter()
        .filter_map(|scope| Some(scope.variables(scope.message(id)?.value.as_ref()?)))
        .collect::<Vec<_>>();

    if originals.is_empty() {
        return Vec::new();
    }

    let Some(value) = &message.value else {
        return vec![format!(
            "`{id}` has no value, which the message it translates has"
        )];
    };

    if originals.iter().any(|original| !original.complete) {
        return Vec::new();
    }

    translation
        .variables(value)
        .names
        .into_iter()
        .filter(|name| {
            !originals
                .iter()
                .any(|original| original.names.contains(name))
        })
        .map(|name| format!("`{id}` uses `${name}`, which the message it translates does not"))
        .collect()
}

/// Every check of a catalog in one report: [`catalog`], and
/// [`parity_with`] `libraries` for every language besides the default, so a
/// language added later is checked without touching the test.
///
/// A reference may also be to a message or term that one of `libraries`
/// defines in the same language, as in a phrasebook with their catalogs added,
/// and a message that hides a library's term of the same name, or a term that
/// hides a message, is reported.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check, lang};
///
/// const SV_SE: Lang = lang!("sv-SE");
///
/// static LIB: Catalog = Catalog::new("lib", &[
///     Source::new(Lang::EN_US, "lib-sign-in = Sign in\n"),
/// ])
/// .with_prefix("lib-");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "title = Mafia\nrules = Rules\n"),
///     Source::new(SV_SE, "title = Maffia\nlib-sign-in = Logga in\n"),
/// ]);
///
/// let problems = check::all(&APP, &[&LIB]).unwrap_err();
/// assert_eq!(problems.to_string(), "app sv-SE: `rules` is missing (defined in en-US)");
/// ```
pub fn all(catalog: &Catalog, libraries: &[&Catalog]) -> Result<(), Problems> {
    let mut problems = Problems::default();
    problems.extend(sources(catalog, libraries));

    let default = catalog.default_lang();
    let mut seen = HashSet::new();

    for lang in catalog.languages() {
        if Some(lang) != default && seen.insert(lang) {
            problems.extend(parity_with(catalog, lang, libraries));
        }
    }

    problems.into_result()
}

/// The message ids a catalog defines in any language, each once: the
/// default language's in file order, then any other language's extras.
/// For a library's ids, which an app's own checks of coverage exempt.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check, lang};
///
/// static LIB: Catalog = Catalog::new("lib", &[
///     Source::new(Lang::EN_US, "a = A\nb = B\n"),
///     Source::new(lang!("sv-SE"), "b = B\nc = C\n"),
/// ]);
///
/// assert_eq!(check::all_ids(&LIB), ["a", "b", "c"]);
/// ```
pub fn all_ids(catalog: &Catalog) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for lang in catalog.languages() {
        for id in ids(catalog, lang) {
            if seen.insert(id.clone()) {
                out.push(id);
            }
        }
    }

    out
}

/// The ids the code asks for against the ids the catalog defines in `lang`:
/// an asked id that neither the catalog nor any of `libraries` defines with a
/// value is missing, and a catalog id that nobody asked for is unused, unless one of
/// `libraries` defines it (the app translating or overriding a library's
/// message).
///
/// Finding the ids the code asks for is the app's business, such as a scan
/// of its sources for the ids it spells out; ids it builds at runtime are
/// passed in as well, or checked with [`defines`].
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check};
///
/// static LIB: Catalog = Catalog::new("lib", &[
///     Source::new(Lang::EN_US, "lib-sign-in = Sign in\n"),
/// ])
/// .with_prefix("lib-");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "title = App\nold = Old\nlib-sign-in = Log in\n"),
/// ]);
///
/// let asked = ["title", "subtitle", "lib-sign-in"];
/// let problems = check::coverage(&APP, Lang::EN_US, asked, &[&LIB]).unwrap_err();
/// assert_eq!(problems.to_string(), "\
/// app en-US: `subtitle` is asked for but not defined
/// app en-US: `old` is defined but never asked for");
/// ```
pub fn coverage<'a>(
    catalog: &Catalog,
    lang: Lang,
    asked: impl IntoIterator<Item = &'a str>,
    libraries: &[&Catalog],
) -> Result<(), Problems> {
    let mut problems = Problems::default();

    if catalog.source(lang).is_none() {
        problems.push(catalog, lang, "no source for this language".to_owned());
        return problems.into_result();
    }

    let defined = definitions(catalog, lang);
    let library_ids = library_definitions(libraries);
    let asked = asked.into_iter().collect::<Vec<_>>();
    let asked_set = asked.iter().copied().collect::<HashSet<_>>();

    for message in missing(asked, &defined, &library_ids) {
        problems.push(catalog, lang, message);
    }

    for (id, _) in &defined {
        if !asked_set.contains(id.as_str()) && !library_ids.contains_key(id) {
            problems.push(
                catalog,
                lang,
                format!("`{id}` is defined but never asked for"),
            );
        }
    }

    problems.into_result()
}

/// Every id in `ids` is defined with a value in `lang` by the catalog or one of
/// `libraries`: the missing half of [`coverage`] alone, for ids the code
/// builds at runtime.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source, check};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "role-mafia = Mafia\nrole-town = Town\n"),
/// ]);
///
/// let roles = ["mafia", "town", "doctor"].map(|role| format!("role-{role}"));
/// let problems = check::defines(&APP, Lang::EN_US, roles.iter().map(String::as_str), &[])
///     .unwrap_err();
/// assert_eq!(problems.to_string(), "app en-US: `role-doctor` is asked for but not defined");
/// ```
pub fn defines<'a>(
    catalog: &Catalog,
    lang: Lang,
    ids: impl IntoIterator<Item = &'a str>,
    libraries: &[&Catalog],
) -> Result<(), Problems> {
    let mut problems = Problems::default();
    let defined = definitions(catalog, lang);

    for message in missing(ids, &defined, &library_definitions(libraries)) {
        problems.push(catalog, lang, message);
    }

    problems.into_result()
}

/// What is wrong with each id in `asked` that a lookup does not find. An id
/// the catalog defines hides the libraries' even when it has no value.
fn missing<'a>(
    asked: impl IntoIterator<Item = &'a str>,
    defined: &[(String, bool)],
    library_ids: &HashMap<String, bool>,
) -> Vec<String> {
    let defined = defined
        .iter()
        .map(|(id, has_value)| (id.as_str(), has_value))
        .collect::<HashMap<_, _>>();

    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for id in asked {
        if !seen.insert(id) {
            continue;
        }

        match defined.get(id).copied().or_else(|| library_ids.get(id)) {
            Some(true) => {}
            Some(false) => out.push(format!("`{id}` is asked for but has no value")),
            None => out.push(format!("`{id}` is asked for but not defined")),
        }
    }

    out
}

/// The ids `libraries` define in any language, and whether one has a value.
fn library_definitions(libraries: &[&Catalog]) -> HashMap<String, bool> {
    let mut out = HashMap::new();

    for library in libraries {
        for lang in library.languages() {
            for (id, has_value) in definitions(library, lang) {
                *out.entry(id).or_default() |= has_value;
            }
        }
    }

    out
}

/// The message ids a catalog defines in `lang`, in file order, each once.
/// Empty if the catalog has no source for `lang`. Whatever parses is
/// listed, so a source with syntax errors still lists the rest.
pub fn ids(catalog: &Catalog, lang: Lang) -> Vec<String> {
    definitions(catalog, lang)
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

/// [`ids`], and whether each has a value, which a lookup needs.
fn definitions(catalog: &Catalog, lang: Lang) -> Vec<(String, bool)> {
    let Some(source) = catalog.source(lang) else {
        return Vec::new();
    };

    let resource = parse(source, |_, _| {});
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for entry in resource.entries() {
        if let ast::Entry::Message(m) = entry
            && seen.insert(m.id.name)
        {
            out.push((m.id.name.to_owned(), m.value.is_some()));
        }
    }

    out
}

/// The problems a check found, one per line when displayed.
#[derive(Default, Clone, PartialEq, Eq)]
pub struct Problems {
    problems: Vec<Problem>,
}

impl Problems {
    fn push(&mut self, catalog: &Catalog, lang: Lang, message: String) {
        self.problems.push(Problem {
            catalog: catalog.name().to_owned(),
            lang,
            message,
        });
    }

    fn extend(&mut self, result: Result<(), Problems>) {
        if let Err(other) = result {
            self.problems.extend(other.problems);
        }
    }

    fn into_result(self) -> Result<(), Problems> {
        if self.problems.is_empty() {
            Ok(())
        } else {
            Err(self)
        }
    }

    /// The problems, in the order found.
    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.problems.iter()
    }
}

impl<'a> IntoIterator for &'a Problems {
    type Item = &'a Problem;
    type IntoIter = core::slice::Iter<'a, Problem>;

    fn into_iter(self) -> Self::IntoIter {
        self.problems.iter()
    }
}

impl fmt::Display for Problems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (n, problem) in self.problems.iter().enumerate() {
            if n > 0 {
                writeln!(f)?;
            }

            problem.fmt(f)?;
        }

        Ok(())
    }
}

/// Lists the problems as [`Display`](fmt::Display) does, so a failed
/// `unwrap()` in a test reads well.
impl fmt::Debug for Problems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f)?;
        fmt::Display::fmt(self, f)
    }
}

impl core::error::Error for Problems {}

/// One problem a check found, in one catalog and language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    catalog: String,
    lang: Lang,
    message: String,
}

impl Problem {
    /// The name of the catalog it is in.
    pub fn catalog(&self) -> &str {
        &self.catalog
    }

    /// The language of the source it is in.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// What is wrong.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.catalog, self.lang, self.message)
    }
}
