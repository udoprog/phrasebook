# phrasebook design

phrasebook is the Fluent localization layer of a Rust web frontend: one
Fluent bundle per supported language, built from `.ftl` resources compiled
into the binary; message lookup with arguments and plurals; a fallback
language and visible missing-message behaviour; the user's chosen language
remembered in the browser; and a handle, `Phrases`, that is itself the Yew
context type (with yew glue behind a versioned `yew023` feature), through
which any component looks messages up, including components of a library such
as watchword, which ship their own messages and fall back to built-in English
when the app provides nothing.

It replaces three hand-rolled `l10n.rs` modules:

- `~/repo/livemix/crates/web/src/l10n.rs` (642 lines),
- `~/repo/mafia/crates/frontend/src/l10n.rs` (261 lines),
- `~/repo/army/crates/web/src/l10n.rs` (121 lines).

This document records:

1. a survey of those modules, their catalogs, each app's `Locale` type and
   language choice, and how components call in, with where they differ;
2. the API: layout and features, then each part;
3. how livemix, mafia and army each wire it up and what each deletes;
4. the decisions behind the API's shape, and the questions left open;
5. the API's seams: which dependencies appear in it, what can grow without
   a breaking release, and what is deliberately left breaking-prone.

The API sketches in section 2 match the crate as built. The crate docs
(`src/lib.rs` and the items' own docs) are authoritative for the details,
written in terms of behaviour rather than of the apps it came from; this
document explains why the API is shaped as it is.

## 1. Survey

### 1.1 The three modules

All three are a context handle named `L10n` holding an `Rc` to parsed Fluent
bundles, compared by pointer (plus language, where there is one), so handing it
down a component tree re-renders only when the language changes. All three
embed their `.ftl` with `include_str!`, keep whatever parsed when a resource has
errors, call `set_use_isolating(false)` because the text lands in HTML text
nodes, and render a missing message as its own id so the hole is visible.

**mafia** (`crates/frontend/src/l10n.rs`, 261 lines; en-US and sv-SE):

- `L10n { inner: Rc<Inner { en, sv }>, lang: Locale }`, one field per language,
  matched by hand in `bundle()` and `langid()`.
- `text(key) -> String` and `msg(key, &FluentArgs) -> String`, plus a free
  `args([(name, value)])` building `FluentArgs` from same-typed pairs.
- Lookup: current language, then en-US, then the key. Silent: no logging of a
  missing message, a parse error or a format error.
- `detect(navigator.language)` matches the primary subtag (`sv`, `en`) by hand,
  `load()` reads localStorage key `"lang"` (value `en-US`/`sv-SE`), then the
  browser, then `Locale::DEFAULT`; `store(locale)` writes it.
- `with_lang(lang)` gives a handle onto the same bundles in another language.
- Tests: every en-US key resolves; sv-SE defines exactly the en-US keys (parity)
  and resolves each without fallback; placeables interpolate; detection.

**livemix** (`crates/web/src/l10n.rs`, 642 lines; en-US only so far, about 260
lines of code and 380 of tests):

- The same shape as mafia (it is the same code, grown), with `Inner { en,
  resolved }`; `bundle()` and `langid()` ignore the language because only en-US
  ships.
- `text(key) -> AttrValue`, resolved once per language and key and cached in
  `resolved: RefCell<HashMap<Locale, HashMap<Box<str>, AttrValue>>>`, so the
  1,516 `text` calls hand out `Rc` clones after the first render. `msg(key,
  &FluentArgs) -> String` is not cached.
- **Selector numbers**: a variant key such as `[one]` or `[0]` only matches a
  number, so a count passed as its digits always falls through to `*[other]`.
  `format_in` walks the message's AST (`fluent-syntax`) for the variables it
  selects on, at any depth, and re-parses any of those passed as a numeric
  string into a number. Variables not selected on stay as written (`"01"`
  stays `"01"`). This is redone on every `msg` call.
- `detect`, `load`, `store` and the `"lang"` key as in mafia.
- Components reach it through livemix's generic `ctx::use_ctx::<L10n>()` and
  `ctx::link_ctx(link, cb)` (47 `use_ctx::<L10n>()` sites; `link_ctx` has 188
  across all context types),
  whose `ContextFallback` builds `L10n::new(Locale::DEFAULT)` once per thread
  when no provider is present and warns once.
- Tests worth keeping somewhere: the catalog parses with unique ids; every key
  resolves; a selected count reads the same as a number and as digits, for
  every selecting message; unselected digits stay as written; placeables and
  plurals (`midi-orphaned`: "One mapping", "2 mappings"). The rest are
  livemix's own vocabulary rules (ASCII punctuation, Sends/Feeds wording,
  `-detail` keys having their line, keys named by the `api` crate resolving)
  and the `sweep` crate's two-way check that every key asked for exists and
  every key defined is asked for, which finds asks by grepping for
  `l10n.text("` and `l10n.msg("`.

**army** (`crates/web/src/l10n.rs`, 121 lines; en-US only, no language choice):

- `L10n { bundle: Rc<FluentBundle> }`, no language, no fallback chain.
- `get(key) -> String` and `args(key, [(name, value)]) -> String`, the pairs
  same-typed, so mixed-type calls stringify numbers
  (`[("pts", number(points)), ("limit", limit.to_string())]`), the exact case
  livemix's selector numbers exist for.
- The only one that logs: `tracing::warn!` on a missing message and on format
  errors, `tracing::error!` on syntax and resource errors.
- No storage or detection.
- Struct components use `armies::l10n(ctx)`, which on a missing provider
  returns `L10n::new()`, re-parsing the whole catalog on every call.
- Root builds its own `L10n` (`use_memo`) to pass `title` and
  `signed_out_notice` to watchword's `AuthProvider`, and `App` holds another,
  providing it with `ContextProvider<L10n>`.

### 1.2 Catalogs

| | livemix | mafia | army |
|---|---|---|---|
| Files | `en-US.ftl` | `en-US.ftl`, `sv-SE.ftl` | `en-US.ftl` |
| Messages | 2,388 (3,256 lines) | 278 each | 268 |
| Select expressions | 24 (`[one]`, `[0]`, `*[other]`) | none | 3 (`[one]`) |
| Terms, attributes, functions, message references | none | none | none |

So the Fluent in use is messages with variables and plural or numeric
selectors. The design supports all of Fluent (it is Fluent underneath) but has
to make this subset work well.

### 1.3 Locale types and language choice

- **livemix** `api::Locale` is a struct of `api::Language` and `api::Country`
  (each a `[u8; 4]` newtype over the `iso639`/`iso3166` tables, the code koine
  is being extracted from). It has `EN_US`, `ALL`, `DEFAULT`, `from_code`,
  `from_iso`, `label()` (the endonym, "English") and `flag()` (an ISO 3166
  alpha-2 code with a vendored flag, else `"UN"`). The toolbar's
  `LanguageSelector` lists `Locale::ALL` with flag and label and emits
  `Msg::SetLang`, which `App` handles with `with_lang` and `store`.
- **mafia** `api::Locale` is an enum `EnUs | SvSe` with `ALL`, `DEFAULT`,
  `code`, `label` and `from_code`, shared with the server: it is musli-encoded
  on the wire and stored in SQLite (`sqll`), because role and vote texts are
  translated in the database and travel keyed by it. About 25 components call
  `strings.get(api::Field::Name, l10n.lang())` to pick those texts. `App` owns
  the `L10n`, uses it for the tab title (`title_for_route`) above its own
  provider, handles `Msg::SetLang` with `with_lang` and `store`, and on
  projector pages cycles through `Locale::ALL` on a timer (`Msg::CycleLang`)
  without storing.
- **army** has no `Locale`.

So each app's locale type does more than pick a bundle (wire format, database
column, flags), and stays the app's. phrasebook needs its own small language
identifier that apps convert to and from.

### 1.4 How components call in

| | livemix | mafia | army |
|---|---|---|---|
| Plain text | `l10n.text(` x1,516 | `l10n.text(` x295 | `l10n.get(` x230 |
| With arguments | `l10n.msg(` x207 | `l10n.msg(` x30 | `l10n.args(` x74 |
| Function components | `use_ctx::<L10n>()` | `use_context::<L10n>().expect(..)` | `use_context::<L10n>()` |
| Struct components | `link_ctx(link, cb)` | `.context::<L10n>(cb).expect(..)` | `armies::l10n(ctx)` |
| No provider | cached fallback, warn once | panic | re-parse per call |

### 1.5 Where they differ, and what phrasebook takes

| Concern | livemix | mafia | army | phrasebook |
|---|---|---|---|---|
| Languages | 1, hand-matched | 2, hand-matched | 1 | declared list, one bundle each |
| Fallback | en-US, then id | en-US, then id | id | declared fallback, then a library's built-in English, then id |
| Logging | none | none | `tracing` | `tracing`, once per message and language |
| Plain text type | cached `AttrValue` | `String` | `String` | cached `Rc<str>` |
| Arguments | `&FluentArgs`, same-typed `args()` | same | same-typed pairs | own `Args`, mixed types |
| Digits in selectors | read as numbers | no | no | read as numbers |
| Remembered language | localStorage `lang` | same | none | same key and value format |
| Detection | `navigator.language`, primary subtag | same | none | `navigator.languages`, exact then primary subtag |
| Missing provider | cached fallback, warn | panic | re-parse | cached fallback, warn once |
| Library messages | n/a | n/a | passed to watchword as props | library catalogs with prefixed ids |

## 2. API

### 2.1 Crates and features

Two crates. **phrasebook-core** (`crates/phrasebook-core`, decision 10) is
what a library shares with the apps that use it, and is meant to be stable:

- the language identifier and catalogs, `Lang`, `ParseLangError`, `Source` and
  `Catalog`, which are all there is without `std`: `no_std`, no `alloc`, no
  dependencies;
- the dictionary and the handle, `Phrasebook`, `Builder`, `Language`,
  `Phrases` and `Around`, and the arguments, `Args`, `Value` and `args!`;
- numbers formatted by the browser (`browser`), the `yew023` module, and the
  conversions and `is_known` of `koine03` and `koine05`.

**phrasebook** re-exports all of it, so an app names everything as
`phrasebook::Phrases` and so on and need not depend on phrasebook-core itself.
It adds what only an app needs and what changes more often, and is free to
make breaking releases: `check`, the `browser` helpers, koine's `name`, and
the sockel integrations.

| Where | What |
|---|---|
| phrasebook-core | `Lang`, `Source`, `Catalog`, `Phrasebook`, `Builder`, `Language`, `Phrases`, `Around`, `Args`, `Value`, `args!`, `yew023`, koine conversions, `Intl` number formatting |
| phrasebook | re-exports of the above, `check`, `browser`, `koine03::name`, `koine05::name`, `sockel024`, `sockel026` |

The orphan rule decides part of this. Only the crate that defines `Lang` and
`Phrases` may implement yew's and koine's traits for them, so those versioned
features are phrasebook-core's, and phrasebook's features of the same names
turn them on. A later yew or koine is an additive feature beside the old one.
sockel's `Translate` would have to be phrasebook-core's too if `Phrases`
implemented it, which would tie the stable crate to every sockel release.
Instead phrasebook implements it for a private wrapper, and hands that out as
a `Translator` (`Provide`, or the function `translator`).

`check` reads fluent's syntax tree with a few small functions phrasebook-core
also has (parsing a source, walking a pattern). Each crate has its own copy:
exporting them would put fluent's types in phrasebook-core's API (5.1).

`yew023` ships no components. The context type is the handle itself, so
an app provides it with yew's own `ContextProvider<Phrases>`, and a
component reads it with the `use_phrases` hook, or keeps a `PhrasesContext`
in a struct component. What `yew023` adds is trait impls on `Phrases` (and
`Lang` and `Language`), those hooks and that subscription type, and the
plain functions for when no handle is provided that they are built on
(2.10).

None of that needs yew's macros (`html!`, `#[function_component]`,
`#[derive(Properties)]`, `#[hook]`; the hooks implement yew's `Hook` trait by
hand), which expand to `::yew::` paths and
would force yew to be a direct dependency under the key `yew`; watchword
splits watchword-yew023 out for that reason. phrasebook-core depends on yew under
the versioned key `yew023` (`yew023 = { package = "yew", version = "0.23",
optional = true }`) and so needs no crate for it. A later yew is another module and
feature beside it (`yew024`). The sockel features do ship one component,
`Provide`; they use yew's macros by naming the dependency `yew` inside the
crate (`extern crate yew023 as yew`).

`std` is on by default in both crates; every other feature of phrasebook
enables it. `alloc`, which
`std` enables, adds nothing yet: the two exist so that a later
alloc-only build is not a breaking change.

| Feature | Enables | Pulls in |
|---|---|---|
| *(none)* | `Lang`, `Catalog`, `Source` | phrasebook-core |
| `std` (default) | `Phrasebook`, `Phrases`, `Args`, `Value`, `args!`, the `check` test helpers | phrasebook-core's `std`; fluent-bundle, fluent-syntax and unic-langid for `check` |
| `alloc` | nothing yet | phrasebook-core's `alloc` |
| `browser` | `phrasebook::browser`: remembered language in localStorage, browser preferences; numbers formatted through `Intl.NumberFormat` | phrasebook-core's `browser`; web-sys (on wasm32 only) |
| `koine03` | `phrasebook::koine03`: phrasebook-core's module and koine's English names (`name`) | phrasebook-core's `koine03`; koine 0.3 with its `std` |
| `koine05` | `phrasebook::koine05`: the same for koine 0.5 | phrasebook-core's `koine05`; koine 0.5 with its `std` |
| `yew023` | `phrasebook::yew023`: phrasebook-core's module as it is | phrasebook-core's `yew023` |
| `sockel024` | `phrasebook::sockel024`: `catalog!` (sockel's catalogs from the app's `sockel::l10n::SOURCES`, so phrasebook never depends on sockel), the `Provide` component, `translator` and `missing` | sockel-core 0.24 (as `sockel024`, released in lockstep with sockel); yew 0.23; `yew023` |
| `sockel026` | `phrasebook::sockel026`: the same for sockel 0.26 | sockel-core 0.26 (as `sockel026`); yew 0.23; `yew023` |

phrasebook-core's own features:

| Feature | Enables | Pulls in |
|---|---|---|
| *(none)* | `Lang`, `ParseLangError`, `Source`, `Catalog` | nothing |
| `std` (default) | `Phrasebook`, `Phrases`, `Args`, `Value`, `args!` | fluent-bundle, fluent-syntax, unic-langid, tracing (with its `std`) |
| `alloc` | nothing yet | nothing |
| `browser` | numbers formatted through `Intl.NumberFormat`; `std` | js-sys, wasm-bindgen, intl-memoizer (on wasm32 only) |
| `koine03` | `phrasebook_core::koine03`: `TryFrom` between `Lang` and koine's `Locale` and `Language`, `language`, `country`, `locale`, `lang`, `is_known` and `Error`; with `std`, the unknown-language warning | koine 0.3 (as `koine03`, feature `locale`) |
| `koine05` | `phrasebook_core::koine05`: the same for koine 0.5, whose `Locale` may have a script (2.8) | koine 0.5 (as `koine05`, feature `locale`) |
| `yew023` | `phrasebook_core::yew023`: trait impls on `Phrases`, `Lang` and `Language`, the `use_phrases` hooks, `PhrasesContext`, the no-provider helpers; `std` | yew 0.23 (as `yew023`) |

**Versioned dependencies.** By convention, a pre-1.0 dependency that
appears in the public API is named after its version. fluent (0.17,
fluent-bundle 0.16) and unic-langid (0.9) are not 1.0 and are kept out of the
API entirely: `Args`, `Value` and `Lang` are phrasebook's own types, so a
fluent upgrade is an internal change rather than a `fluent017` feature. yew is
in the API (its traits, implemented on `Phrases`), hence `yew023`. koine is
not 1.0 and its types appear in the API, hence `koine03` and `koine05` (see
2.8). web-sys appears nowhere in the API, so `browser` is unversioned. tracing
is an internal dependency.

**Only a versioned feature names its dependency.** A weak reference such as
`koine03?/std` in `std` turns nothing on by itself, but cargo still resolves
the dependency for every app that has `std`, so koine 0.3 and all it depends
on end up in the lock file of an app that never asked for koine. That is not
only noise: koine 0.3 brings in a version of sqll that links SQLite, and
cargo refuses two such versions in one lock file, so an app on a newer sqll
could not use phrasebook at all. phrasebook's koine features therefore turn on
koine's `std` themselves (`koine03/std`, `koine05/std`), which they can since
both imply phrasebook's `std`, and `std` and `alloc` name no versioned dependency.
An app that turns on `koine03` still gets that sqll; `koine05` does not have
the problem, since koine 0.5 depends on sqll-core, which links nothing.

sockel-core's traits and types appear in the API too, hence `sockel024` and
`sockel026`. A newer version is added beside the older one, so apps still on
sockel 0.24 keep working, and both features can be enabled at once. The two
modules are one body (`src/sockel.rs`) built against each version, which
holds while sockel-core's `l10n` API is the same in both; a version that
changes it gets a module of its own. Only the module docs and `catalog!`,
which names its module, are written per version.

### 2.2 `Lang`: a language identifier

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Lang { /* language subtag, optional region subtag, inline */ }

impl Lang {
    pub const EN_US: Lang;
    /// For constants: `const SV_SE: Lang = Lang::new("sv-SE");`. Panics (a
    /// compile error in a const) unless `tag` is `ll[-RR]` or `lll[-RR]`.
    pub const fn new(tag: &str) -> Lang;
    /// Case-insensitive, `-` or `_`, ignoring script and variant subtags, so
    /// it accepts what browsers report (`sv`, `en_GB`, `zh-Hant-TW`).
    pub fn parse(tag: &str) -> Option<Lang>;
    pub fn language(&self) -> &str;          // "sv"
    pub fn region(&self) -> Option<&str>;    // Some("SE")
    pub fn primary(&self) -> Lang;           // "sv"
}
// Display and FromStr: canonical "sv-SE"; Debug the same.
```

It is the shape of tag all three apps use (`language-REGION`), Copy and
comparable like their `Locale`s, and canonicalizes to the string they already
store (`en-US`). It is phrasebook's own type (defined in phrasebook-core,
2.1) and not `koine::Locale`, although
koine now has that compact identifier, because `koine::Locale` is validated
against koine's tables: using it means linking koine's language table (about
106k generated lines), which every app would carry in its wasm for a check its
own declaration already makes. So the core checks only the shape, and koine is
behind `koine03` and `koine05`, where `Lang` converts to and from koine's
`Locale`, `Language` and `Country` (see 2.8 and decision 11).

### 2.3 Catalogs: an app's or a library's messages

Both types are phrasebook-core's, without `std` (2.1 and decision 10).

```rust
/// One language's `.ftl` source, embedded in the binary.
pub struct Source { /* lang, ftl */ }
impl Source {
    pub const fn new(lang: Lang, ftl: &'static str) -> Source;
    pub const fn lang(&self) -> Lang;
    pub const fn ftl(&self) -> &'static str;
}

/// Everything one crate ships: its name, the prefix every message id it
/// defines must start with (if any), and one source per language.
pub struct Catalog { /* name, prefix, sources */ }
impl Catalog {
    pub const fn new(name: &'static str, sources: &'static [Source]) -> Catalog;
    pub const fn with_prefix(self, prefix: &'static str) -> Catalog;
    pub const fn name(&self) -> &'static str;
    pub const fn prefix(&self) -> Option<&'static str>;
    pub const fn sources(&self) -> &'static [Source];
    /// The first source's language.
    pub fn default_lang(&self) -> Option<Lang>;
    pub fn languages(&self) -> impl Iterator<Item = Lang>;
    pub fn source(&self, lang: Lang) -> Option<&'static Source>;
}
```

An app declares its catalog as a static:

```rust
pub(crate) static L10N: Catalog = Catalog::new("mafia", &[
    Source::new(Lang::EN_US, include_str!("../locales/en-US.ftl")),
    Source::new(SV_SE, include_str!("../locales/sv-SE.ftl")),
]);
```

and a library with its prefix:

```rust
pub static L10N: Catalog = Catalog::new("watchword", &[
    Source::new(Lang::EN_US, include_str!("../locales/en-US.ftl")),
])
.with_prefix("watchword-");
```

The first source is the catalog's own default language, which is what it
falls back to when used without a provider (2.10). Sources stay `&'static str`
and are parsed only when a bundle for that language is first needed.

### 2.4 `Phrasebook`: the dictionary

```rust
#[derive(Clone)]
pub struct Phrasebook { /* Rc<Inner> */ }

impl Phrasebook {
    pub fn builder() -> Builder;
    /// A handle in `lang`, or in the fallback if `lang` is not declared.
    pub fn phrases(&self, lang: Lang) -> Phrases;
    pub fn languages(&self) -> &[Language];
    pub fn fallback(&self) -> Lang;
    /// Whether `catalog` was added, compared by identity.
    pub fn has_catalog(&self, catalog: &Catalog) -> bool;
    /// Whether `lang` is declared, or is the fallback.
    pub fn supports(&self, lang: Lang) -> bool;
    /// The best declared language for a list of preferred tags, most
    /// preferred first: an exact match, then the first declared language
    /// with the same primary subtag, then the fallback.
    pub fn negotiate<'a>(&self, preferred: impl IntoIterator<Item = &'a str>) -> Lang;
}

/// A supported language and its name in itself, for a language picker.
/// Clone, not Copy, with private fields (see 5.3).
pub struct Language { /* lang: Lang, name: &'static str */ }
impl Language {
    pub const fn new(lang: Lang, name: &'static str) -> Language;
    pub fn lang(&self) -> Lang;
    pub fn name(&self) -> &str;
}

impl Builder {
    /// Declare a supported language, in picker order. The first is the
    /// fallback unless `fallback` says otherwise.
    pub fn language(self, lang: Lang, name: &'static str) -> Self;
    /// Each of a list, in order, as `language`.
    pub fn languages(self, languages: impl IntoIterator<Item = (Lang, &'static str)>) -> Self;
    pub fn fallback(self, lang: Lang) -> Self;
    /// Add a catalog. Earlier catalogs win a duplicate id, so the app adds
    /// its own first and can override a library's message (see 4.4).
    pub fn catalog(self, catalog: &'static Catalog) -> Self;
    /// Bidi isolation marks around placeables; off by default (4.6).
    pub fn use_isolating(self, on: bool) -> Self;
    /// With `browser` in the browser, numbers through `Intl.NumberFormat`
    /// in the bundle's language (a fluent formatter). On by default.
    pub fn locale_numbers(self, on: bool) -> Self;
    pub fn build(self) -> Phrasebook;
}
```

The app declares its languages in one place, the builder, with their
endonyms. A catalog source for an undeclared language is ignored; a declared
language with no source in some catalog falls back for that catalog's
messages. Each declared language gets one Fluent bundle holding every
catalog's resource for it, built and cached on first use, so an app shipping
five languages parses one at start-up. A duplicate id across catalogs, an id
outside its catalog's prefix, and a syntax error are logged with `tracing`
when the bundle is built; `check` (2.9) turns them into test failures.

### 2.5 `Phrases`: the handle components use

`Phrasebook` is the shared set of every language's bundles; `Phrases` is the
phrasebook open at the current language, and is what components get from
context: `use_context::<Phrases>()`, then `phrases.text(...)` and
`phrases.msg(...)`.

```rust
#[derive(Clone)]
pub struct Phrases { /* Phrasebook, Lang, Option<&'static Catalog> backstop */ }
// PartialEq: same Phrasebook (pointer), same language, same backstop.

impl Phrases {
    /// A shared, per-thread handle with no catalogs: every lookup renders
    /// the id.
    pub fn empty() -> Phrases;
    /// A catalog alone, in its own default language, built once per thread
    /// per catalog; what a library renders when nothing is provided.
    pub fn from_catalog(catalog: &'static Catalog) -> Phrases;
    /// The same handle, with `catalog` consulted after every bundle in the
    /// chain lacks a message (see Lookup).
    pub fn with_backstop(&self, catalog: &'static Catalog) -> Phrases;

    pub fn lang(&self) -> Lang;
    pub fn languages(&self) -> &[Language];
    pub fn phrasebook(&self) -> &Phrasebook;
    /// The same bundles in another language; an app's root calls this on a
    /// language change and provides the result.
    pub fn with_lang(&self, lang: Lang) -> Phrases;

    /// A message without arguments, resolved once per language and id and
    /// handed out as an `Rc` clone after that. Converts into yew's
    /// `AttrValue` and into children without copying.
    pub fn text(&self, id: &str) -> Rc<str>;
    /// A message with arguments.
    pub fn msg(&self, id: &str, args: &Args<'_>) -> String;
    /// The same, without the fallback to the id: `None` when no language in
    /// the chain defines it.
    pub fn try_text(&self, id: &str) -> Option<Rc<str>>;
    pub fn try_msg(&self, id: &str, args: &Args<'_>) -> Option<String>;
    /// A number shown outside a message, formatted as numbers in messages.
    pub fn number(&self, value: f64) -> String;
    /// A message split where the translation places the argument `name`, for
    /// markup in its place.
    pub fn msg_around(&self, id: &str, args: &Args<'_>, name: &str) -> Around;
}
```

The handle carries no way to switch language. Switching is the app's state:
its root calls `with_lang` (and `browser::store`, 2.7) and provides the new handle. A
deep component that changes the language (a picker) gets a callback from the
app, as it would for any other app state.

`text` and `msg` keep the names livemix and mafia use, so their call sites
carry over with at most a variable rename (`l10n` to `phrases`); army's `get`
and `args` are renamed (section 3).

**Lookup.** A message is formatted in the first of these that defines it:
the handle's language; the fallback language; the handle's backstop catalog,
if it has one (`with_backstop`, used by `or_catalog` in 2.10), in the
handle's language when the catalog has a source for it and in the catalog's
default language otherwise; and otherwise
the result is the id itself, so the hole is
visible on the page rather than blank. Each miss (the handle's language
lacking a message, or every bundle lacking it) is logged once per id and
language with `tracing::warn!`, and format errors (a missing argument, say)
once per id; a page re-renders often, and a warning per render would drown
the console.

**Selector numbers.** A variable a message selects on (`{ $count -> ...}` or
`{ NUMBER($count) -> ...}`, at any depth) that is passed as a string spelling a
number is formatted as that number, so `[one]` and `[1]` match whether the
caller passed `1` or `"1"`. The variables selected on by the messages it refers
to count as well, since those are formatted with the same arguments; a term's
do not, since a term sees only the arguments the message gives it. Other
variables are left as written.

A string spells a number when it is a plain decimal: an optional `-`, ASCII
digits, and an optional `.` with digits after it. The number replaces the string
everywhere in the message, so what else `f64` parses stays a string: a person
named `Nan` is not `NaN`, and `1e3` is not `1000`. So does a number with more
than 15 significant digits, the most an `f64` always keeps, which would be shown
with other digits than it was written with. Leading zeros are not kept: `"02"`
is shown as `2`.

This is livemix's rule, narrowed to plain decimals and extended to references
and `NUMBER()`; phrasebook works out each message's selector variables once,
when it is first formatted, rather than walking the AST on every call
(decision 13).

### 2.6 Arguments

```rust
pub struct Args<'a> { /* FluentArgs<'a> */ }
impl<'a> Args<'a> {
    pub fn new() -> Self;
    pub fn set(&mut self, name: &'a str, value: impl Into<Value<'a>>) -> &mut Self;
    pub fn with(self, name: &'a str, value: impl Into<Value<'a>>) -> Self;
}
impl<'a, V: Into<Value<'a>>> FromIterator<(&'a str, V)> for Args<'a>;

/// Same-typed pairs, as the apps' `args()` today: `args([("count", n)])`.
pub fn args<'a, V: Into<Value<'a>>>(pairs: impl IntoIterator<Item = (&'a str, V)>) -> Args<'a>;

/// Mixed types: `args!(count = 3, name = &name)`.
macro_rules! args { ... }

pub struct Value<'a> { /* FluentValue<'a> */ }
// From: every integer and float type, &str, String, Cow<str>, Rc<str>.
```

`args([...])` keeps today's call sites compiling; `args!` covers the
mixed-type calls that currently stringify numbers.

### 2.7 Remembering the language (`browser`)

```rust
pub mod browser {
    /// localStorage key the apps already use.
    pub const DEFAULT_KEY: &str = "lang";
    /// The remembered choice, if it parses and is declared.
    pub fn remembered(book: &Phrasebook, key: &str) -> Option<Lang>;
    /// `navigator.languages`, most preferred first.
    pub fn preferred() -> Vec<String>;
    /// The handle to start with, open at the choice remembered under
    /// `DEFAULT_KEY`, else the browser's preferences negotiated against the
    /// declared languages, else the fallback; marks the page as in it.
    pub fn initial(book: &Phrasebook) -> Phrases;
    /// The same, with the choice remembered under another key.
    pub fn initial_with_key(book: &Phrasebook, key: &str) -> Phrases;
    /// The language `initial_with_key` opens its handle at.
    pub fn initial_lang(book: &Phrasebook, key: &str) -> Lang;
    /// Set `<html lang>`, for screen readers and hyphenation.
    pub fn set_document_lang(lang: Lang);
    /// Remember `lang` under `DEFAULT_KEY`.
    pub fn store(lang: Lang);
    /// The same, under another key.
    pub fn store_as(lang: Lang, key: &str);
}
```

An app's root calls `browser::initial` once for its starting handle,
`browser::initial(&book)`, which also sets the page's `<html lang>`, and on
a language the user picked, `phrases.with_lang(lang)` followed by
`browser::set_document_lang(lang)` and `browser::store(lang)`. A change
the user did not choose (a projector page cycling through languages) skips
`store`. Storing was a method on `Phrases` until phrasebook-core split off:
`Phrases` is that crate's, and localStorage is no business of it.

The key and value format (`"lang"`, `"en-US"`) are the apps' current ones, so
users keep their choice across the switch. Detection reads the whole
`navigator.languages` list rather than `navigator.language`, so a user
preferring `de, sv` gets Swedish from mafia instead of English. Outside wasm
(an app's host-side tests and clippy) these return nothing and store nothing.

### 2.8 koine (`koine03`, `koine05`)

koine has `Copy` value types over generated ISO
tables: `koine::Language` (an ISO 639-3 code, four bytes), `koine::Country`
(an ISO 3166-1 alpha-2 code, four bytes) and `koine::Locale` (a language and
an optional country, and since 0.5 an optional script, eight bytes), each with
a `DEFAULT` sentinel that names nothing, and the tables behind them
(`language::by_part1`, `by_id`, `country::by_alpha2`, `locale::contains`, each
entry with its codes and English `name`). phrasebook depends on it as
`koine03` and `koine05`, each with `default-features = false, features =
["locale"]` (which implies `language` and `country`), so a `Lang` converts to
and from the compact types rather than the records the first draft of this
section planned for. The two modules have the same functions and impls and can
be on together; `koine03` stands for both below, except for scripts.

```rust
pub mod koine03 {
    // Lang <-> koine; fails for an unknown language or region, and for a
    // DEFAULT sentinel.
    impl TryFrom<Lang> for koine::Locale { type Error = Error; }
    impl TryFrom<koine::Locale> for Lang { type Error = Error; }
    impl TryFrom<koine::Language> for Lang { type Error = Error; } // no region

    pub fn locale(lang: Lang) -> Option<koine::Locale>;   // the TryFrom, as Option
    pub fn lang(locale: koine::Locale) -> Option<Lang>;   // the TryFrom, as Option
    pub fn language(lang: Lang) -> Option<koine::Language>;
    pub fn country(lang: Lang) -> Option<koine::Country>;  // None without a region
    /// The language is in koine's table and, with a region, koine lists the
    /// pair as a valid locale (`Locale::is_listed`).
    pub fn is_known(lang: Lang) -> bool;
    /// koine's English reference name of the language ("Swedish").
    pub fn name(lang: Lang) -> Option<&'static str>;
    pub struct Error; // Display, std::error::Error
}
```

A `Lang` from koine spells its language as koine displays a `Locale`: the
ISO 639-1 code where there is one, the ISO 639-3 code otherwise (`swe`
becomes `sv`, `fil` stays `fil`), so `Lang` to `Locale` and back is the
identity for every canonical tag koine knows. The conversions are trait impls
on koine's types and plain functions, not `From`, because neither direction
is total. All of it but `name` is phrasebook-core's, behind its `koine03`
feature: the orphan rule allows the impls only in the crate that defines
`Lang`, and `Builder::build` needs `is_known`. `phrasebook::koine03`
re-exports it beside `name`.

**Scripts.** `Lang` has no script, and koine 0.5's `Locale` may have one. The
script says which written language is meant: `zh-Hant` turned into `zh` could
pick simplified Chinese. So a `Locale` with a script fails to convert, with an
error of its own (`lang` gives `None`), rather than losing it silently, and a
caller who does want it gone says so with
`locale.with_script(Script::DEFAULT)`. `Lang::parse` does skip a script,
because it reads what browsers report, where the alternative is to match no
language at all. A `Locale` made from a `Lang` has no script.

With a koine feature on, `Builder::build` warns about a declared language that
is not `is_known`; with both on, one that either does not know, once. An app
with no endonym to hand names a language with `koine03::name(lang)`, koine's
English name, which leaves out the region (`en-US` and `en-GB` are both
"English"): `.language(lang, koine03::name(lang).unwrap_or("..."))`. The
builder had a `language_named_by_koine` method for this until the seam audit
(5.3), which removed it: a koine-gated method outside the `koine03` module
could not sit beside one for a later koine, and it leaked a string for unknown
languages.

### 2.9 Checks for an app's or library's tests

```rust
pub mod check {
    /// Every source parses; no id is defined twice, nor a message and a
    /// term with the same name; every id has the
    /// catalog's prefix; every reference resolves, in every variant; every
    /// message formats without errors given placeholder arguments.
    pub fn catalog(catalog: &Catalog) -> Result<(), Problems>;
    /// `lang` defines exactly the ids of the catalog's default language, with
    /// values where it has them and no variables it does not use.
    pub fn parity(catalog: &Catalog, lang: Lang) -> Result<(), Problems>;
    /// As `parity`, but an id in `lang` the default language lacks is
    /// accepted when one of `libraries` defines it in its default language.
    pub fn parity_with(
        catalog: &Catalog,
        lang: Lang,
        libraries: &[&Catalog],
    ) -> Result<(), Problems>;
    /// `catalog`, with references also resolved in `libraries`, and
    /// `parity_with` for every language but the default.
    pub fn all(catalog: &Catalog, libraries: &[&Catalog]) -> Result<(), Problems>;
    /// The message ids a catalog defines in one language, in file order.
    pub fn ids(catalog: &Catalog, lang: Lang) -> Vec<String>;
    /// The message ids a catalog defines in any language.
    pub fn all_ids(catalog: &Catalog) -> Vec<String>;
    /// The ids the code asks for against those defined in `lang`, both ways.
    pub fn coverage<'a>(
        catalog: &Catalog,
        lang: Lang,
        asked: impl IntoIterator<Item = &'a str>,
        libraries: &[&Catalog],
    ) -> Result<(), Problems>;
    /// The missing half of `coverage`, for ids built at runtime.
    pub fn defines<'a>(
        catalog: &Catalog,
        lang: Lang,
        ids: impl IntoIterator<Item = &'a str>,
        libraries: &[&Catalog],
    ) -> Result<(), Problems>;

    /// Every problem found, each naming its catalog and language; `Display`
    /// lists them one per line, so `check::catalog(&L10N).unwrap()` fails a
    /// test with all of them.
    pub struct Problems;
    pub struct Problem; // catalog(), lang(), message()
}
```

These replace each app's "the catalog parses, every key resolves" tests and
mafia's sv-SE parity test. livemix's vocabulary rules stay in livemix, built
on `ids` and a `Phrases`.

Formatting a message shows only the variant its arguments select, so
references are checked by walking the syntax tree instead: messages, terms,
attributes and functions in every variant, those in terms included. A broken
reference is reported once, for the message or term it is written in, and a
reference that leads back to its own message is reported in whichever variant
it is. Formatting with placeholders still finds what the tree does not show,
such as a message with too many placeables.

A translation that uses a variable the default language's message does not is
reported, since the code passes only the variables of the latter. The reverse is
not, as a translation may leave one out on purpose. What counts is what a lookup
shows: the variables of the message's value and of the messages it refers to,
so moving part of a message into another one makes no difference. A message
with only attributes is never found by a lookup, so it does not count as
translating one with a value.

`all` resolves references as a phrasebook with the `libraries` added does: the
app's own source first, then each library's in the same language.
`catalog` takes no libraries, so there a reference to one is a problem.

An app that translates a library's messages in its own catalog (the
`watchword-*` ids in an app's `sv-SE.ftl`, section 2.11) checks parity with
`check::parity_with(&APP, SV_SE, &[&auth::yew023::L10N])`: those ids
pass because the library defines them, while a misspelled one, defined
neither in the app's default language nor in any given library, is still
reported. Library ids are never required in the app.

### 2.10 Yew (`yew023`)

`yew023` ships no components. The context type is `Phrases` itself, so an
app provides it with yew's own `ContextProvider<Phrases>` (army already does
this with its `L10n`) and components read it with `use_phrases`, or a
`PhrasesContext` in a struct component. The feature adds only this:

```rust
pub mod yew023 {
    // So the handle and language pass as props and context like yew's own
    // cheap values.
    impl ImplicitClone for Phrases {}
    impl ImplicitClone for Lang {}
    impl ImplicitClone for Language {}
    // For an element's `lang` attribute. `text`'s `Rc<str>` already
    // converts into `AttrValue` and into children.
    impl IntoPropValue<AttrValue> for Lang {}
    impl IntoPropValue<Option<AttrValue>> for Lang {}

    /// The provided handle, or `Phrases::empty()` (renders ids) with one
    /// warning per thread.
    pub fn or_default(phrases: Option<Phrases>) -> Phrases;

    /// For a library: the provided handle with the library's catalog as its
    /// backstop (`with_backstop`), so a message the app's bundles lack (the
    /// app did not add the catalog, or not in this language) comes from the
    /// library's default language; or, with no handle provided,
    /// `Phrases::from_catalog(catalog)`, the library's catalog alone in its
    /// default language.
    pub fn or_catalog(phrases: Option<Phrases>, catalog: &'static Catalog) -> Phrases;

    /// The message with `element` where the translation places `name`
    /// (`Phrases::msg_around`); appended if the translation lacks it.
    pub fn html_around(phrases: &Phrases, id: &str, args: &Args, name: &str, element: Html) -> Html;

    /// `or_default` and `or_catalog` over `use_context`, as hooks.
    pub fn use_phrases() -> impl Hook<Output = Phrases>;
    pub fn use_phrases_with(catalog: &'static Catalog) -> impl Hook<Output = Phrases>;

    /// A struct component's subscription: the current handle and the
    /// `ContextHandle`, kept together so the subscription cannot be dropped
    /// by accident.
    pub struct PhrasesContext;

    impl PhrasesContext {
        pub fn new<C: BaseComponent>(link: &Scope<C>, callback: Callback<Phrases>) -> Self;
        pub fn new_with<C: BaseComponent>(link: &Scope<C>, callback: Callback<Phrases>, catalog: &'static Catalog) -> Self;
        pub fn phrases(&self) -> &Phrases;
        /// Takes a later handle, with the backstop; whether it changed.
        pub fn set(&mut self, phrases: Phrases) -> bool;
    }
}
```

Every user wrapped the context read by hand, and struct components got it
wrong: reading `ctx.link().context::<Phrases>(Callback::noop())` in `view`
subscribes nothing, so the component misses language changes. The hooks
and `PhrasesContext` wrap the core constructors in 2.5:

```rust
// A function component.
let phrases = use_phrases();
// A library's function component.
let phrases = use_phrases_with(&L10N);

// A struct component, in `create`; `Msg::Phrases(Phrases)` receives later
// handles, for `self.l10n.set(phrases)` in `update`.
let l10n = PhrasesContext::new(ctx.link(), ctx.link().callback(Msg::Phrases));
```

The app's root owns the handle, as with any other app state:

```rust
// create
let phrases = browser::initial(&l10n::phrasebook());
// update, on a language the user picked
self.phrases = self.phrases.with_lang(lang);
browser::store(lang);
// view
html! { <ContextProvider<Phrases> context={self.phrases.clone()}> ... </ContextProvider<Phrases>> }
```

phrasebook ships no language picker: the apps' pickers differ in looks (flags,
a context menu, a toolbar select) and need only `phrases.languages()`,
`phrases.lang()` and a `Callback<Lang>` from the app.

### 2.11 Library components (watchword)

watchword-yew023 has about a hundred English strings inline (`"Sign in"`,
`"Delete {name}"`, ...) and takes a few as props (`AuthProvider`'s `title` and
`signed_out_notice`, default `SESSION_ENDED`). With phrasebook it:

1. adds `crates/watchword-yew023/locales/en-US.ftl` with every string under
   the `watchword-` prefix (`watchword-sign-in`, `watchword-delete = Delete {
   $name }`), and exports `pub static L10N: phrasebook::Catalog` from
   `watchword::yew023`;
2. calls `or_catalog(use_context::<Phrases>(), &L10N)` in each function
   component (in a struct component, the same over `ctx.link().context`
   mapped to its first element) and looks its strings up by id;
3. keeps the props as overrides, defaulting to its own messages, so an app
   passing them today is unaffected;
4. tests its catalog with `check::catalog(&L10N)`, which also enforces the
   prefix.

An app adds the catalog after its own, `.catalog(&APP).catalog(&auth::yew023::L10N)`,
and translates watchword into Swedish by adding `watchword-*` messages to its
own `sv-SE.ftl` (the app's catalog wins a duplicate id) until watchword ships
`sv-SE` itself, checking them with `check::parity_with`. Without any provider, or with a provider that never added the
catalog, watchword renders its built-in English, as it does today. That change
is watchword's own.

## 3. Wiring up the apps

Each app migrates on its own, after phrasebook is published (or path-depended
on locally). The same steps apply to all three:
add `phrasebook = { version = "0.1", features = ["yew023", "browser"] }`,
remove `fluent`, `unic-langid` and `fluent-syntax`, turn `l10n.rs` into a
catalog and a phrasebook constructor, and keep the `.ftl` files where they
are. The new code below names the handle variable `phrases`; an app may keep
calling it `l10n` at its existing call sites, which is only a matter of
naming.

### 3.1 army

```rust
// crates/web/src/l10n.rs, whole file
use phrasebook::{Catalog, Lang, Phrasebook, Source};
pub(crate) use phrasebook::{Phrases, args};

static L10N: Catalog = Catalog::new("army", &[
    Source::new(Lang::EN_US, include_str!("../locales/en-US.ftl")),
]);

pub(crate) fn phrasebook() -> Phrasebook {
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .catalog(&L10N)
        .catalog(&auth::yew023::L10N)
        .build()
}
```

- `Root` builds the handle once, replacing its own `use_memo(L10n::new)`:
  `use_memo((), |_| browser::initial(&l10n::phrasebook()))` (a
  `use_state` instead once army has a language to switch to), passes its
  messages to watchword's `AuthProvider`, and renders
  `ContextProvider<Phrases>` around it. `App` reads the provided handle with
  `use_context::<Phrases>()` instead of building a second `L10n` and its own
  `ContextProvider<L10n>`.
- `l10n.get(` becomes `phrases.text(` (230 sites) and `l10n.args(key, [...])`
  becomes `phrases.msg(key, &args([...]))` (74 sites), mixed-type ones
  `&args!(pts = number(points), limit = limit)`, which also stops
  stringifying counts.
- `armies::l10n(ctx)` becomes `phrasebook::yew023::or_default` over
  `ctx.link().context::<Phrases>(..)` mapped to its first element (2.10).
- `signed_out_notice` can go once watchword's own message says the same.
- **Deletes**: the `L10n` type, `format`, `bundle` and the tests in `l10n.rs`
  (about 105 of its 121 lines), the re-parse-per-call fallback, and three
  dependencies. Its logging is phrasebook's now. Its test becomes
  `check::catalog(&L10N)`.
- **Gains**: a language list ready for a second language, remembered choice,
  selector numbers.

### 3.2 mafia

`api::Locale` stays: it is the wire and database key for translated game
content. The frontend maps between it and `Lang`:

```rust
// crates/frontend/src/l10n.rs
pub(crate) use api::Locale;
pub(crate) use phrasebook::{Phrases, args};
use phrasebook::{Catalog, Lang, Phrasebook, Source};

const SV_SE: Lang = Lang::new("sv-SE");

static L10N: Catalog = Catalog::new("mafia", &[
    Source::new(Lang::EN_US, include_str!("../locales/en-US.ftl")),
    Source::new(SV_SE, include_str!("../locales/sv-SE.ftl")),
]);

pub(crate) fn phrasebook() -> Phrasebook {
    let mut builder = Phrasebook::builder();
    for locale in Locale::ALL {
        builder = builder.language(lang(locale), locale.label());
    }
    builder.catalog(&L10N).build()
}

pub(crate) fn lang(locale: Locale) -> Lang { Lang::parse(locale.code()).expect("a shipped locale") }
pub(crate) fn locale(lang: Lang) -> Locale { Locale::from_code(&lang.to_string()).unwrap_or(Locale::DEFAULT) }

/// `phrases.locale()` for the components picking server-side translations.
pub(crate) trait LocaleExt { fn locale(&self) -> Locale; }
impl LocaleExt for Phrases { fn locale(&self) -> Locale { locale(self.lang()) } }
```

- `App` keeps owning the handle, since it needs it above the provider for
  the tab title: `L10n::new(l10n::load())` becomes
  `browser::initial(&l10n::phrasebook())`; `Msg::SetLang` does
  `self.phrases = self.phrases.with_lang(lang); browser::store(lang);`
  (replacing `l10n::store`); `Msg::CycleLang` does `with_lang` without
  storing. It renders `ContextProvider<Phrases>`. The toolbar's
  `lang`/`onsetlang` props stay as they are: the picker's callback comes
  from `App`.
- The ~25 `strings.get(api::Field::..., l10n.lang())` become
  `phrases.locale()` (a rename at those sites, with `LocaleExt` in scope).
- The `.expect("Expected l10n context")` sites become
  `or_default(use_context::<Phrases>())` and, in struct components,
  `or_default` over `ctx.link().context` mapped to its first element (2.10),
  which do not panic.
- **Deletes**: `langid`, `detect`, `load`, `store`, `STORAGE_KEY`, `Inner`,
  `bundle`, `format_in`, the `L10n` type and `args` (about 180 of 261 lines;
  what stays is the catalog and the mapping above), the hand-matched
  per-language fields, and `fluent` and `unic-langid`. Tests: every-key and
  parity become `check::catalog(&L10N)` and `check::parity(&L10N, SV_SE)`;
  the detection test moves into phrasebook.
- **Gains**: logging of missing Swedish messages, `navigator.languages`
  detection, and adding a language is a `Locale` variant and a `.ftl` file.

### 3.3 livemix

`api::Locale` stays for its flags, labels and `from_iso`; `Locale::ALL` still
drives both the picker and the builder.

```rust
// crates/web/src/l10n.rs
pub(crate) use api::Locale;
pub(crate) use phrasebook::{Args, Phrases, Value, args};

static L10N: Catalog = Catalog::new("livemix", &[
    Source::new(Lang::EN_US, include_str!("../locales/en-US.ftl")),
]);

pub(crate) fn phrasebook() -> Phrasebook { /* as mafia, from Locale::ALL */ }
pub(crate) fn lang(locale: Locale) -> Lang { Lang::parse(&locale.code()).expect("a shipped locale") }
```

- `App` keeps owning the handle: its `L10n::new(crate::l10n::load())` and
  `Msg::SetLang` change as in mafia; `LanguageSelector` keeps emitting
  `Msg::SetLang` through its callback and maps the chosen `Locale` with
  `lang()`.
- `ctx.rs`'s `impl ContextFallback for L10n` becomes `impl ContextFallback
  for Phrases` (a local trait on a foreign type is allowed), with
  `fallback()` returning `phrasebook().phrases(Lang::EN_US)`; its
  `use_ctx::<L10n>()` sites name `Phrases` instead, and the `link_ctx` sites
  do not change. Alternatively livemix drops that impl and uses
  `or_default(use_context::<Phrases>())`, whose fallback renders ids rather
  than English.
- `text` returns `Rc<str>` instead of `AttrValue`: props and children accept
  it unchanged; the few places that name `AttrValue` as the binding's type
  add `.into()`.
- `FluentArgs`/`FluentValue` in signatures become `Args`/`Value`;
  `FluentValue::from(count)` becomes `Value::from(count)` or plain `count`.
- `sweep` finds asks by grepping for `l10n.text("` and `l10n.msg("`: the
  method names are the same, so it keeps matching if livemix keeps naming
  the variable `l10n`, and its two patterns become `phrases.text("` and
  `phrases.msg("` if the call sites rename it.
- **Deletes**: `args`, `langid`, `detect`, `load`, `store`, `STORAGE_KEY`,
  `Inner`, `bundle`, `format_in`, `selectors`, `expression_selectors`,
  `numbered`, the `L10n` type and its cache (lines 1 to 260), and `fluent`,
  `fluent-syntax` and `unic-langid`. Tests: the catalog-parses and
  every-key-resolves tests become `check::catalog`; the selector-number,
  unselected-digits, placeable and detection tests move into phrasebook's own
  suite, where they cover every app. Kept in livemix: the vocabulary tests,
  `every_key_the_wire_contract_names_resolves`, the clock vocabulary, the
  `-detail` rule and the flag test, all rewritten onto
  `phrasebook().phrases(..)`.
- **Gains**: a second language is a `Locale` constant in `ALL` and a `.ftl`;
  missing messages are logged.

## 4. Decisions

1. **One dictionary, many cheap handles.** The bundles live behind one `Rc`
   in `Phrasebook`; a `Phrases` is that `Rc` plus a `Lang`, compared by pointer
   and language, as in all three apps. Switching language is `with_lang`, so
   a re-render happens exactly when the language changes. The handle is
   named `Phrases`, the phrasebook open at one language, and
   `Phrasebook::phrases` opens it.
2. **phrasebook's own `Lang`, apps keep their `Locale`.** Each app's locale
   type carries app concerns (mafia's database column and wire format,
   livemix's flags). A generic `Phrases<L>` would let apps use theirs directly,
   but a library component cannot name the app's type, so the context type
   has to be concrete. Apps convert with a one-line function each way.
3. **Fluent stays out of the API.** fluent and unic-langid are pre-1.0;
   exposing `FluentArgs` would mean a `fluent017` feature and a breaking
   release per fluent upgrade. `Args`/`Value` cost one wrapper each.
4. **Catalogs in builder order, first wins.** Library ids are prefixed, so
   collisions are mistakes, except where an app deliberately overrides or
   translates a library message, which is why the app's catalog goes first
   and wins. A duplicate is logged when the bundle is built; one within a
   single source also fails `check::catalog`. Fluent keeps messages and terms
   under the same names, so `brand` after `-brand` is dropped as well, and the
   other way around. That is never a deliberate override: it is a warning even
   inside a library's prefix, and `check::catalog` reports it, as `check::all`
   does between the app and its `libraries`.
5. **The context type is `Phrases`, provided and read with yew's own
   tools.** Every app's root owns the handle as app state and renders
   `ContextProvider<Phrases>`; components read it with `use_phrases` (or a
   `PhrasesContext`), thin wrappers over `use_context`. A provider component
   would only wrap `ContextProvider`, and a callback inside
   the handle would duplicate what the app already has: changing language is
   `with_lang` (and `browser::store`) at the root, and a deep component (a picker)
   gets a callback from the app like for any other app state.
6. **Bidi isolation off by default.** All three apps turn it off: in HTML
   text nodes the isolation marks show as stray characters. A right-to-left
   app can turn it on with `use_isolating(true)`.
7. **A missing message renders its id and is logged once.** Visible and
   searchable; the log names the language, which mafia's silent fallback to
   English never did.
8. **No provider is not a panic.** A component outside a provider (a test, a
   portal, a library used without phrasebook set up) renders ids, or a
   library's built-in English, with one warning, as livemix does: the plain
   functions `or_default` and `or_catalog` over what `use_context` returns,
   which the hooks use (2.10).
9. **Bundles parse lazily, per language.** livemix's en-US is 3,256 lines;
   parsing languages nobody is reading only slows start-up.
10. **What libraries share is its own crate, `Phrases` included.** A library
    such as watchword ships its translations as a `pub static L10N: Catalog`,
    which an app hands to its own phrasebook, and its components read the
    app's `Phrases` from context. Both only work when the app and every
    library name the same types, so with them defined in phrasebook, each
    breaking phrasebook release would make every library and every app using
    it bump together. They live in phrasebook-core instead, and phrasebook
    re-exports them.

    The first split, phrasebook-catalog, moved only `Lang`, `Source` and
    `Catalog`, on the grounds that the handle would need an object-safe trait
    to follow. It does not: the concrete `Phrases` can move, since fluent is
    private to it. Leaving it behind cost what the split was meant to save.
    phrasebook 0.3.0 added `sockel024` and changed nothing in `Phrases`, yet
    made it a type of its own, and every library reading it from context had
    to move.

    What stays in phrasebook is what changes for other reasons: sockel's
    releases, the checks, the browser's storage. The cost is a larger API to
    keep stable, and yew's and koine's versioned features living in the
    stable crate (2.1, 5.4). The alternatives were accepting the lockstep, or
    `Builder::catalog` accepting older versions' catalogs through conversion
    features, which does nothing for the context.
11. **koine is optional.** The core checks only a tag's shape, and koine's
    conversions are the `koine03` and `koine05` features (2.2, 2.8).
    Validating against koine's tables would link its language table into every
    app's wasm for a check the app's own list of languages already makes.
12. **The yew integration is a feature, not a crate.** `phrasebook::yew023`
    is trait impls, plain functions and hooks implemented by hand, with no
    components, so it uses none of yew's macros. Those expand to paths
    under `::yew` and so need the dependency under that name rather than
    `yew023`. A module behind a feature therefore suffices, with nothing
    extra to publish; a separate phrasebook-yew023 crate would only pay off
    for components. The module is phrasebook-core's, since a library's
    components use it (decision 10).
13. **Digits passed to a selector are numbers.** A selector variable given
    a string that spells a plain decimal matches the numeric variants, as in
    livemix (2.5), so callers that format counts themselves still get the
    right plural. The alternative, matching only real numbers, silently
    picks the default variant for `"3"`.

## 5. API seams

This began as an audit before phrasebook 0.2.0 and phrasebook-catalog 0.1.0
(2026-10-21), and was revised for phrasebook 0.4.0 and phrasebook-core 1.0.0,
which replaces phrasebook-catalog (2026-12-24). It records what in the public
API would turn a dependency upgrade or an addition into a breaking release. Breaking changes are cheapest before
the first release of each, so this is where they were made.

### 5.1 Dependency types in the public API

| Dependency | In the API? | Where |
|---|---|---|
| fluent-bundle, fluent-syntax | no | `Args` and `Value` wrap `FluentArgs` and `FluentValue` in private fields; `Phrases::number` takes an `f64` |
| unic-langid, intl-memoizer | no | bundles are built from a `Lang` inside phrasebook |
| web-sys, js-sys, wasm-bindgen | no | `browser` takes and returns `Lang`, `&str`, `String` and phrasebook's types, so it is unversioned |
| tracing | no | log messages and their fields are diagnostics, not API |
| yew | yes | only in `phrasebook_core::yew023`, which phrasebook re-exports, and the `Provide` component of the sockel modules |
| koine | yes | only in the `koine03` and `koine05` modules of `phrasebook_core`, which phrasebook re-exports |
| sockel-core | yes | only in `phrasebook::sockel024` and `phrasebook::sockel026`; not in phrasebook-core |
| phrasebook-core | yes | everything it defines, re-exported at phrasebook's root |

The std types the API commits to are `Rc<str>` from `Phrases::text` (so a
text converts into yew's `AttrValue` and children without a copy),
`std::slice::Iter` as `&Problems`' iterator, and `String` in `Around`. `Rc`
makes `Phrasebook` and `Phrases` neither `Send` nor `Sync`, which suits
single-threaded wasm frontends.

Features follow the versioned convention: `yew023`, `koine03` and `koine05` in
both crates, and the same names on both sides so that phrasebook's forwards to
phrasebook-core's, and `sockel024` and `sockel026` in phrasebook alone.
`std`, `alloc` and `browser` are unversioned because no type of their
dependencies appears in the API.

### 5.2 The phrasebook-core split

A library depends on phrasebook-core alone, with phrasebook as a
dev-dependency for `check` in its tests:

- one that only ships a catalog turns the default features off. `Catalog`,
  `Source` and `Lang` are built in `const` context and need no `std`, no
  `alloc` and no dependency;
- one whose components read the app's handle turns on `yew023`.

An app depends on phrasebook, and gets the same types through it. A
phrasebook release that does not move to a new breaking phrasebook-core
changes nothing for libraries, whatever its own version.

Every struct but `Around`, which is `#[non_exhaustive]`, has private fields,
and options are added as further methods: `const fn with_*` on `Catalog`,
methods on `Builder`. So the crate grows without breaking. A later yew or
koine is another feature beside the current one, a minor release.

### 5.3 What the audit changed

- **`Builder::language_named_by_koine` removed.** An inherent method gated
  on `koine03` lives outside the versioned module, so it could not sit
  beside a later `koine04`, and it leaked a string per unknown language.
  `koine03::name(lang)` gives the same name:
  `.language(lang, koine03::name(lang).unwrap_or("..."))`. No consumer used
  it.
- **`Language` has private fields, accessors and no `Copy`.** It was
  `#[non_exhaustive]` with public `lang` and `name: &'static str`. Fields
  could be added to it, but the name could never become owned, which a
  language declared at runtime (from a server, say) needs. `lang()` and
  `name() -> &str` read it now; it is `Clone` (and still `ImplicitClone`,
  being cheap). An owned name can be added beside the `&'static str`
  constructor later without a break. No consumer read the fields.

Reviewed and kept:

- `#[non_exhaustive]` remains on `ParseLangError` and on `Around`, a return
  value whose two public fields callers destructure; every other public
  struct has private fields. There are no public enums.
- There are no public traits, so nothing to seal; the hooks return
  `impl Hook<Output = Phrases>`.
- `__args_name` is `#[doc(hidden)]` and exported only because `args!`
  expands to it; it is not API.
- `Builder` takes options as methods over private fields, so new options
  are additions.
- `check::Problem` and `Problems` have private fields. The wording of a
  problem's message is for people reading a failed test and may change in
  a minor release; its `catalog()` and `lang()` are the stable parts.

### 5.4 Deliberately breaking-prone

These were weighed and left as they are. Each makes some future change a
breaking release.

1. **`Phrases` is the yew context type.** A library's components read
   `Phrases` from context, so a library and the app using it must share a
   phrasebook-core major version. They need not share a phrasebook version.
2. **`Lang` is a language and a region.** `parse` drops script, variant and
   extension subtags (`zh-Hant-TW` is `zh-TW`), and numeric regions (`es-419`
   is `es`). So an app cannot declare `zh-Hans` beside `zh-Hant`, and a
   browser asking for `zh-Hant` may get simplified Chinese. The
   representation is private, but adding either would change what `parse`,
   equality, ordering and negotiation give for tags that have them, a
   breaking phrasebook-core release. This is open, and has to be settled
   before phrasebook-core 1.0.0 is published.
3. **phrasebook re-exports phrasebook-core.** A breaking phrasebook-core
   release is also a breaking phrasebook release, and splits libraries and
   apps between the two until they move. phrasebook-core therefore starts at
   1.0, as a 0.1 first would make them all move twice, while phrasebook stays
   at 0.x. Its versioned features (`yew023`, `koine03`, `koine05`) can only be
   dropped in a 2.0.
4. **Language names are `&'static str` where they go in.**
   `Builder::language`, `Builder::languages` and `Language::new` take
   `&'static str`; owned names would be new methods beside these, not a
   change to them.
5. **`Phrases::text` returns `Rc<str>`** and `Phrases` is not `Send`.
   Making it thread-safe would change the return type.
6. **`Value`'s conversions.** Removing a `From` impl is breaking; adding one
   is not, which is how booleans or dates would arrive.
7. **`Around`'s fields** are a `String` and an `Option<String>`.

### 5.5 Moving to phrasebook 0.4

For an app:

- `phrases.store()` is `browser::store(phrases.lang())`, and
  `phrases.store_as(key)` is `browser::store_as(phrases.lang(), key)`.
- `Phrases` is no longer sockel's `Translate`. `Provide` works as before; an
  app that made its own `Translator::new(phrases)` calls
  `sockel026::translator(phrases)`.

For a library:

- a dependency on phrasebook-catalog 0.1 becomes phrasebook-core 1.0 with
  `default-features = false`. The two crates' `Catalog`s are different types,
  so phrasebook 0.4 does not take a phrasebook-catalog one;
- a dependency on phrasebook for `Phrases` and the yew hooks becomes
  phrasebook-core with `yew023`.

watchword is both: watchword-core names `Catalog` and watchword-yew023 names
`Phrases`.
