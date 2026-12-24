//! Integration with sockel 0.26, through sockel-core 0.26.
//!
//! sockel's components ask the [`Translator`] in context for their words, and
//! say their own English without one. This module makes a phrasebook that
//! translator:
//!
//! * [`catalog!`], sockel's catalogs as a phrasebook [`Catalog`], from the
//!   `sockel::l10n::SOURCES` the app passes in;
//! * [`Provide`], a component providing the [`Phrases`] in context as the
//!   [`Translator`] below it, and [`translator`], the function it is built on;
//! * [`missing`], the ids an app in a language sockel lacks has left to
//!   translate.
//!
//! An app adds sockel's catalog after its own, so its own `sockel-*`
//! messages win, and wraps its components in [`Provide`] inside its
//! `ContextProvider<Phrases>`:
//!
//! ```
//! # extern crate yew023 as yew;
//! # use sockel026_ui as sockel;
//! use phrasebook::{Catalog, Lang, Phrasebook, Phrases, Source, lang};
//! use phrasebook::sockel026::Provide;
//! use yew::prelude::*;
//!
//! const SV_SE: Lang = lang!("sv-SE");
//!
//! static APP: Catalog = Catalog::new("app", &[
//!     Source::new(Lang::EN_US, "title = Hello\n"),
//!     Source::new(SV_SE, "title = Hej\n"),
//! ]);
//!
//! static SOCKEL: Catalog = phrasebook::sockel026::catalog!(sockel::l10n::SOURCES);
//!
//! let book = Phrasebook::builder()
//!     .language(Lang::EN_US, "English")
//!     .language(SV_SE, "Svenska")
//!     .catalog(&APP)
//!     .catalog(&SOCKEL)
//!     .build();
//!
//! let phrases = book.phrases(SV_SE);
//!
//! let _ = html! {
//!     <ContextProvider<Phrases> context={phrases}>
//!         <Provide>
//!             <sockel::SaveBar dirty=true guard=false />
//!         </Provide>
//!     </ContextProvider<Phrases>>
//! };
//! ```
//!
//! A message the handle lacks in every bundle is logged as missing once, and
//! sockel says its English.
//!
//! [`missing`] lists what a language sockel lacks has left to translate:
//!
//! ```
//! # use sockel026_ui as sockel;
//! use phrasebook::{Catalog, Lang, Source, lang};
//! use phrasebook::sockel026::missing;
//!
//! const JA: Lang = lang!("ja");
//!
//! static APP: Catalog = Catalog::new("app", &[
//!     Source::new(JA, "sockel-pager-next = 次へ\n"),
//! ]);
//!
//! static SOCKEL: Catalog = phrasebook::sockel026::catalog!(sockel::l10n::SOURCES);
//!
//! let ids = sockel::l10n::ids();
//! let missing = missing(JA, ids, &[&APP, &SOCKEL]);
//! assert!(!missing.contains(&"sockel-pager-next"));
//! assert!(missing.contains(&"sockel-pager-previous"));
//!
//! assert!(phrasebook::sockel026::missing(lang!("sv-SE"), ids, &[&SOCKEL]).is_empty());
//! ```
//!
//! [`Catalog`]: crate::Catalog
//! [`Phrases`]: crate::Phrases
//! [`Translator`]: ::sockel026::l10n::Translator

use ::sockel026 as sockel_core;

#[doc(hidden)]
pub use sockel_core::l10n::Source as SockelSource;

#[allow(clippy::duplicate_mod)]
#[path = "sockel.rs"]
mod glue;

pub use self::glue::{__sources, PREFIX, Provide, ProvideProps, missing, translator};

/// sockel's catalogs, `sockel::l10n::SOURCES`, as a [`Catalog`] named
/// `sockel` with the prefix [`PREFIX`], for a `static`.
///
/// ```
/// # use sockel026_ui as sockel;
/// use phrasebook::Catalog;
///
/// static SOCKEL: Catalog = phrasebook::sockel026::catalog!(sockel::l10n::SOURCES);
///
/// assert_eq!(SOCKEL.prefix(), Some("sockel-"));
/// ```
///
/// [`Catalog`]: crate::Catalog
#[doc(inline)]
pub use crate::__sockel026_catalog as catalog;

#[doc(hidden)]
#[macro_export]
macro_rules! __sockel026_catalog {
    ($sources:expr) => {{
        const SOURCES: &[$crate::sockel026::SockelSource] = $sources;
        const CONVERTED: [$crate::Source; SOURCES.len()] =
            match $crate::sockel026::__sources(SOURCES) {
                ::core::option::Option::Some(sources) => sources,
                ::core::option::Option::None => ::core::panic!("malformed language tag"),
            };
        $crate::Catalog::new("sockel", &CONVERTED).with_prefix($crate::sockel026::PREFIX)
    }};
}
