// Where the links of the crate docs go without the feature their item needs. The
// first definition of a link wins.
#![cfg_attr(
    not(feature = "std"),
    doc = "[`args!`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/macro.args.html
[`Args`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/struct.Args.html
[`Phrasebook`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/struct.Phrasebook.html
[`Phrases`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/struct.Phrases.html
[`Value`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/struct.Value.html
"
)]
#![cfg_attr(
    not(feature = "yew023"),
    doc = "[`yew023`]: https://docs.rs/phrasebook-core/latest/phrasebook_core/yew023/index.html
"
)]

//! [<img alt="github" src="https://img.shields.io/badge/github-udoprog/phrasebook-8da0cb?style=for-the-badge&logo=github" height="20">](https://github.com/udoprog/phrasebook)
//! [<img alt="crates.io" src="https://img.shields.io/crates/v/phrasebook-core.svg?style=for-the-badge&color=fc8d62&logo=rust" height="20">](https://crates.io/crates/phrasebook-core)
//! [<img alt="docs.rs" src="https://img.shields.io/badge/docs.rs-phrasebook--core-66c2a5?style=for-the-badge&logoColor=white&logo=data:image/svg+xml;base64,PHN2ZyByb2xlPSJpbWciIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgdmlld0JveD0iMCAwIDUxMiA1MTIiPjxwYXRoIGZpbGw9IiNmNWY1ZjUiIGQ9Ik00ODguNiAyNTAuMkwzOTIgMjE0VjEwNS41YzAtMTUtOS4zLTI4LjQtMjMuNC0zMy43bC0xMDAtMzcuNWMtOC4xLTMuMS0xNy4xLTMuMS0yNS4zIDBsLTEwMCAzNy41Yy0xNC4xIDUuMy0yMy40IDE4LjctMjMuNCAzMy43VjIxNGwtOTYuNiAzNi4yQzkuMyAyNTUuNSAwIDI2OC45IDAgMjgzLjlWMzk0YzAgMTMuNiA3LjcgMjYuMSAxOS45IDMyLjJsMTAwIDUwYzEwLjEgNS4xIDIyLjEgNS4xIDMyLjIgMGwxMDMuOS01MiAxMDMuOSA1MmMxMC4xIDUuMSAyMi4xIDUuMSAzMi4yIDBsMTAwLTUwYzEyLjItNi4xIDE5LjktMTguNiAxOS45LTMyLjJWMjgzLjljMC0xNS05LjMtMjguNC0yMy40LTMzLjd6TTM1OCAyMTQuOGwtODUgMzEuOXYtNjguMmw4NS0zN3Y3My4zek0xNTQgMTA0LjFsMTAyLTM4LjIgMTAyIDM4LjJ2LjZsLTEwMiA0MS40LTEwMi00MS40di0uNnptODQgMjkxLjFsLTg1IDQyLjV2LTc5LjFsODUtMzguOHY3NS40em0wLTExMmwtMTAyIDQxLjQtMTAyLTQxLjR2LS42bDEwMi0zOC4yIDEwMiAzOC4ydi42em0yNDAgMTEybC04NSA0Mi41di03OS4xbDg1LTM4Ljh2NzUuNHptMC0xMTJsLTEwMiA0MS40LTEwMi00MS40di0uNmwxMDItMzguMiAxMDIgMzguMnYuNnoiPjwvcGF0aD48L3N2Zz4K" height="20">](https://docs.rs/phrasebook-core)
//!
//! The stable core of [phrasebook]: message catalogs, the [`Phrasebook`] built
//! from them, and the [`Phrases`] handle components read their words from.
//!
//! An app uses all of this through phrasebook, which re-exports it at its crate
//! root as `phrasebook::{Catalog, Lang, Phrases, ...}` and adds what changes more
//! often: checks for tests, the language remembered in the browser, and
//! integrations such as sockel's. It lives in this crate of its own so that a
//! library and the app using it can share it across phrasebook's breaking
//! releases. An app hands a library's [`Catalog`] to its own phrasebook, and the
//! library's components read the app's [`Phrases`] from context, which only works
//! when both name the same types.
//!
//! So a library depends on this crate, not on phrasebook:
//!
//! * one that only ships a catalog takes it with `default-features = false`,
//!   which is `no_std`, needs no `alloc` and has no dependencies;
//! * one whose components read the app's handle takes the feature of its
//!   framework, such as `yew023`.
//!
//! phrasebook is then a dev-dependency, for its `check` helpers in tests.
//!
//! <br>
//!
//! ## Features
//!
//! `std` is on by default. A feature named after a version is for a dependency
//! that appears in the API and is not yet 1.0; a later version is another
//! feature beside it, not a breaking release. phrasebook's features of the same
//! names turn these on. Fluent and unic-langid are used underneath but appear
//! nowhere in the API, so upgrading them is never a breaking change.
//!
//! | Feature | What it provides |
//! |---|---|
//! | *(none)* | [`Lang`], [`lang!`], [`ParseLangError`], [`Source`] and [`Catalog`] |
//! | `std` (default) | [`Phrasebook`], [`Phrases`], [`Args`], [`Value`] and [`args!`] |
//! | `alloc` | nothing yet; enabled by `std` |
//! | `browser` | numbers formatted in the handle's language, through the browser's `Intl.NumberFormat`; enables `std` |
//! | `yew023` | [`yew023`], for yew 0.23: the `use_phrases` hooks, `PhrasesContext` for struct components, `html_msg` for markup inside a message, and yew's `ImplicitClone` and `IntoPropValue` for these types; enables `std` |
//!
//! <br>
//!
//! ## Example
//!
//! A library's catalog, and its words with and without an app:
//!
//! ```rust
//! # #[cfg(feature = "std")] {
//! use phrasebook_core::{Catalog, Lang, Phrasebook, Phrases, Source, lang};
//!
//! const SV_SE: Lang = lang!("sv-SE");
//!
//! pub static L10N: Catalog = Catalog::new("watchword", &[
//!     Source::new(Lang::EN_US, "watchword-sign-in = Sign in"),
//!     Source::new(SV_SE, "watchword-sign-in = Logga in"),
//! ])
//! .with_prefix("watchword-");
//!
//! // Nothing provides a handle: the catalog alone, in its default language.
//! let phrases = Phrases::from_catalog(&L10N);
//! assert_eq!(&*phrases.text("watchword-sign-in"), "Sign in");
//!
//! // An app that added the catalog provides a handle in its own language.
//! let book = Phrasebook::builder()
//!     .language(Lang::EN_US, "English")
//!     .language(SV_SE, "Svenska")
//!     .catalog(&L10N)
//!     .build();
//!
//! assert_eq!(&*book.phrases(SV_SE).text("watchword-sign-in"), "Logga in");
//! # }
//! ```
//!
//! [`args!`]: crate::args!
//! [`Args`]: crate::Args
//! [`Catalog`]: crate::Catalog
//! [`Lang`]: crate::Lang
//! [`lang!`]: crate::lang!
//! [`ParseLangError`]: crate::ParseLangError
//! [`Phrasebook`]: crate::Phrasebook
//! [`Phrases`]: crate::Phrases
//! [`Source`]: crate::Source
//! [`Value`]: crate::Value
//! [`yew023`]: crate::yew023
//! [phrasebook]: https://docs.rs/phrasebook

#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(phrasebook_docsrs, feature(doc_cfg))]
#![deny(missing_docs)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(all(test, not(feature = "std")))]
extern crate std;

#[cfg(feature = "std")]
mod args;
mod catalog;
mod lang;
#[cfg(feature = "std")]
mod negotiate;
#[cfg(feature = "std")]
mod phrasebook;
#[cfg(feature = "std")]
mod phrases;
#[cfg(feature = "std")]
mod syntax;

#[cfg(all(feature = "browser", target_arch = "wasm32"))]
mod intl;

#[cfg(feature = "yew023")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "yew023")))]
pub mod yew023;

#[cfg(feature = "std")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
pub use self::args::{Args, Value, args};
pub use self::catalog::{Catalog, Source};
pub use self::lang::{Lang, ParseLangError};
#[cfg(feature = "std")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
pub use self::phrasebook::{Builder, Language, Phrasebook};
#[cfg(feature = "std")]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
pub use self::phrases::{Part, Phrases};

#[cfg(all(test, feature = "std"))]
mod tests;
