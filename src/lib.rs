// Where the links of the crate docs go without the feature their item needs. The
// first definition of a link wins.
#![cfg_attr(
    not(feature = "std"),
    doc = "[`args!`]: https://docs.rs/phrasebook/latest/phrasebook/macro.args.html
[`Args`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Args.html
[`Phrasebook`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Phrasebook.html
[`Phrases`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Phrases.html
[`Value`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Value.html
[`check`]: https://docs.rs/phrasebook/latest/phrasebook/check/index.html
[`Phrases::msg`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Phrases.html#method.msg
[`Phrases::text`]: https://docs.rs/phrasebook/latest/phrasebook/struct.Phrases.html#method.text
"
)]
#![cfg_attr(
    not(feature = "browser"),
    doc = "[`browser`]: https://docs.rs/phrasebook/latest/phrasebook/browser/index.html
"
)]
#![cfg_attr(
    not(feature = "koine"),
    doc = "[`koine`]: https://docs.rs/phrasebook/latest/phrasebook/koine/index.html
"
)]
#![cfg_attr(
    not(feature = "yew023"),
    doc = "[`yew023`]: https://docs.rs/phrasebook/latest/phrasebook/yew023/index.html
"
)]
#![cfg_attr(
    not(feature = "sockel024"),
    doc = "[`sockel024`]: https://docs.rs/phrasebook/latest/phrasebook/sockel024/index.html
[`sockel024::Provide`]: https://docs.rs/phrasebook/latest/phrasebook/sockel024/struct.Provide.html
"
)]
#![cfg_attr(
    not(feature = "sockel026"),
    doc = "[`sockel026`]: https://docs.rs/phrasebook/latest/phrasebook/sockel026/index.html
[`sockel026::Provide`]: https://docs.rs/phrasebook/latest/phrasebook/sockel026/struct.Provide.html
"
)]

//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/phrasebook-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/phrasebook)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/phrasebook.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/phrasebook)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-phrasebook-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/phrasebook)
//!
//! Fluent localization for Rust web frontends: message catalogs per
//! language, formatting with arguments and plurals, a fallback language, and
//! the user's chosen language remembered in the browser.
//!
//! An app declares its languages and catalogs once, in a [`Phrasebook`], and
//! hands its components a [`Phrases`] handle: the phrasebook open at the
//! current language. Components look messages up with [`Phrases::text`] and
//! [`Phrases::msg`]. A library ships its own [`Catalog`] under a prefix,
//! which an app adds to its phrasebook and can override or translate, and
//! which the library falls back to when the app provides nothing.
//!
//! [`Catalog`], [`Phrasebook`], [`Phrases`] and the types they are made of are
//! defined in their own crate, [phrasebook-core], and re-exported here. It
//! changes far more rarely than phrasebook, and is what a library depends on
//! for its catalog and components, so an app moves to a new phrasebook without
//! waiting for every library it uses to move with it. phrasebook adds what an
//! app needs around them: [`check`] for its tests, [`browser`], and
//! integrations such as [`sockel026`].
//!
//! <br>
//!
//! ## Features
//!
//! `std` is on by default and is what everything but [`Lang`], [`Catalog`]
//! and [`Source`] needs; the other features enable it. On docs.rs, items that
//! need a feature are marked with it.
//!
//! | Feature | Module | What it provides |
//! |---|---|---|
//! | *(none)* | | [`Lang`], [`lang!`], [`Catalog`] and [`Source`] |
//! | `std` (default) | [`check`] | [`Phrasebook`], [`Phrases`], [`Args`], [`Value`], [`args!`], and the [`check`] test helpers |
//! | `alloc` | | nothing yet; enabled by `std` |
//! | `browser` | [`browser`] | the language remembered in localStorage, the browser's preferred languages, and numbers formatted in the handle's language |
//! | `yew023` | [`yew023`] | yew 0.23: the `use_phrases` hooks, `PhrasesContext` for struct components, `html_msg` for markup inside a message, and `ImplicitClone` and `IntoPropValue` impls |
//! | `sockel024` | [`sockel024`] | sockel 0.24, through sockel-core 0.24: a [`Phrases`] as the translator of sockel's components, sockel's catalogs as a [`Catalog`], and the `Provide` component; turns on `yew023` |
//! | `sockel026` | [`sockel026`] | sockel 0.26, through sockel-core 0.26: a [`Phrases`] as the translator of sockel's components, sockel's catalogs as a [`Catalog`], and the `Provide` component; turns on `yew023` |
//! | `koine` | [`koine`] | conversions between [`Lang`] and koine's `Language` and `Locale`, whether koine knows a language, and its English name |
//!
//! Fluent and unic-langid are used underneath but appear nowhere in the
//! API, so upgrading them is never a breaking change. A dependency that is
//! not yet 1.0 and does appear in the API is named after its version in its
//! feature and module, so a later version can be added beside it.
//!
//! `yew023` does not enable `browser`; an app in the browser enables both.
//!
//! `std`, `browser` and `yew023` turn on phrasebook-core's features of the same
//! names. The [`yew023`] module is phrasebook-core's as it is, so a library's
//! components and an app's use the same hooks.
//!
//! <br>
//!
//! ## Example
//!
//! ```rust
//! # #[cfg(feature = "std")] {
//! use phrasebook::{Catalog, Lang, Phrasebook, Source, args, lang};
//!
//! const SV_SE: Lang = lang!("sv-SE");
//!
//! static APP: Catalog = Catalog::new("app", &[
//!     Source::new(Lang::EN_US, "
//! title = Mafia
//! players = { $count ->
//!     [one] One player
//!    *[other] { $count } players
//! }
//! "),
//!     Source::new(SV_SE, "
//! title = Maffia
//! "),
//! ]);
//!
//! // The first declared language is the fallback.
//! let book = Phrasebook::builder()
//!     .language(Lang::EN_US, "English")
//!     .language(SV_SE, "Svenska")
//!     .catalog(&APP)
//!     .build();
//!
//! let phrases = book.phrases(SV_SE);
//!
//! assert_eq!(&*phrases.text("title"), "Maffia");
//! // Not translated yet: the fallback language, logged once.
//! assert_eq!(phrases.msg("players", &args!(count = 1)), "One player");
//! // Not defined anywhere: the id, so the hole is visible.
//! assert_eq!(&*phrases.text("missing"), "missing");
//!
//! let phrases = phrases.with_lang(Lang::EN_US);
//! assert_eq!(phrases.msg("players", &args!(count = "4")), "4 players");
//! # }
//! ```
//!
//! Pass numbers as numbers, not as strings formatted beforehand. With
//! `browser`, in the browser, a number is formatted in the handle's language
//! (`12,345` in English, `12 345` in Swedish), honouring `NUMBER()`'s options
//! in the message; a string is shown as written. A number that is not a
//! quantity, such as a year, is passed as a string, or formatted with
//! `NUMBER($year, useGrouping: "false")`. `Phrases::number` formats a number
//! shown outside a message the same way.
//!
//! In an app's tests, [`check`] turns a catalog's problems (syntax errors,
//! duplicate ids, ids outside the prefix, messages that do not format,
//! references to nothing in any variant, untranslated or extra messages, and
//! variables only a translation uses) into failures. `check::all` runs every
//! check of a catalog in every language at once, naming the library catalogs
//! the app translates, and `Phrasebook::has_catalog` asserts that a
//! library's catalog was added. `check::coverage` compares the ids the code
//! asks for with the ones a catalog defines, both ways.
//!
//! <br>
//!
//! ## With yew
//!
//! The context type is [`Phrases`] itself. The app's root owns the handle as
//! app state and provides it with yew's own `ContextProvider<Phrases>`; on a
//! language change it provides `phrases.with_lang(lang)` (and, with `browser`,
//! calls `browser::set_document_lang` and `browser::store`). Components read it with
//! the `use_phrases` hook, or keep a `PhrasesContext` in a struct component.
//!
//! ```rust,ignore
//! // The app's root, in `view`.
//! html! {
//!     <ContextProvider<Phrases> context={self.phrases.clone()}>
//!         <Main />
//!     </ContextProvider<Phrases>>
//! }
//!
//! // An app's component.
//! let phrases = use_phrases();
//!
//! // A library's component, with its own catalog `L10N`.
//! let phrases = use_phrases_with(&L10N);
//!
//! // A struct component, in `create`; each later handle arrives as a
//! // message, for `self.l10n.set(phrases)` in `update`.
//! let l10n = PhrasesContext::new(ctx.link(), ctx.link().callback(Msg::Phrases));
//! ```
//!
//! A library's component falls back to its own catalog for messages the app
//! lacks, or to the catalog alone when nothing is provided. The [`yew023`]
//! module documents both forms in full, struct components included.
//!
//! With `sockel026` (sockel 0.26) or `sockel024` (sockel 0.24), sockel's
//! components speak the handle's language: an app adds sockel's catalog after
//! its own and wraps its root in [`sockel026::Provide`], or
//! [`sockel024::Provide`], inside the `ContextProvider<Phrases>`:
//!
//! ```rust,ignore
//! static SOCKEL: Catalog = phrasebook::sockel026::catalog!(sockel::l10n::SOURCES);
//!
//! html! {
//!     <ContextProvider<Phrases> context={self.phrases.clone()}>
//!         <Provide><Main /></Provide>
//!     </ContextProvider<Phrases>>
//! }
//! ```
//!
//! To put markup where a translation places an argument, such as a user's
//! name in `<strong>`, `yew023::html_msg` renders a message with elements in
//! place of its arguments (`Phrases::msg_parts` gives the parts).
//!
//! <br>
//!
//! ## Examples
//!
//! [`examples/tour.rs`] prints what an app's catalog, a library's catalog
//! with a backstop, plurals and the fallback language produce, in English
//! and Swedish:
//!
//! ```sh
//! cargo run --example tour
//! ```
//!
//! [`examples/app`] is a small Yew app: the root owns and provides the
//! handle, a picker switches and remembers the language, and a library-style
//! component falls back to its own catalog. It is its own cargo workspace,
//! so it adds nothing to the crate's builds, and is built and served with
//! [trug]:
//!
//! ```sh
//! cd examples/app && trug serve
//! ```
//!
//! [`Args`]: crate::Args
//! [`args!`]: crate::args!
//! [`browser`]: crate::browser
//! [`Catalog`]: crate::Catalog
//! [`check`]: crate::check
//! [`examples/app`]: https://github.com/udoprog/phrasebook/tree/main/examples/app
//! [`examples/tour.rs`]: https://github.com/udoprog/phrasebook/blob/main/examples/tour.rs
//! [`koine`]: crate::koine
//! [`Lang`]: crate::Lang
//! [`lang!`]: crate::lang!
//! [`Phrasebook`]: crate::Phrasebook
//! [phrasebook-core]: phrasebook_core
//! [`Phrases::msg`]: crate::Phrases::msg
//! [`Phrases::text`]: crate::Phrases::text
//! [`Phrases`]: crate::Phrases
//! [`Source`]: crate::Source
//! [`Value`]: crate::Value
//! [`sockel024`]: crate::sockel024
//! [`sockel024::Provide`]: crate::sockel024::Provide
//! [`sockel026`]: crate::sockel026
//! [`sockel026::Provide`]: crate::sockel026::Provide
//! [`yew023`]: crate::yew023
//! [trug]: https://github.com/udoprog/trug

#![no_std]
#![cfg_attr(phrasebook_docsrs, feature(doc_cfg))]
#![deny(missing_docs)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

// yew's macros name it `::yew`.
#[cfg(any(feature = "sockel024", feature = "sockel026"))]
extern crate yew023 as yew;

#[cfg(feature = "std")]
mod syntax;

#[cfg(feature = "browser")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "browser")))]
pub mod browser;

#[cfg(feature = "koine")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "koine")))]
pub mod koine;

#[cfg(feature = "std")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
pub mod check;

#[cfg(feature = "yew023")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "yew023")))]
#[doc(inline)]
pub use phrasebook_core::yew023;

#[cfg(feature = "sockel024")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "sockel024")))]
pub mod sockel024;

#[cfg(feature = "sockel026")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "sockel026")))]
pub mod sockel026;

#[cfg(feature = "std")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
#[doc(inline)]
pub use phrasebook_core::{Args, Builder, Language, Part, Phrasebook, Phrases, Value, args};
#[doc(inline)]
pub use phrasebook_core::{Catalog, Lang, ParseLangError, Source, lang};

#[cfg(all(test, feature = "std"))]
mod tests;
