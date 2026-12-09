//! Integration with sockel 0.24, through sockel-core 0.24.
//!
//! sockel's components ask the [`Translator`] in context for their words, and
//! say their own English without one. This module makes a phrasebook that
//! translator:
//!
//! * [`Translate`] for [`Phrases`], so a handle is a translator as it is;
//! * [`catalog!`], sockel's catalogs as a phrasebook [`Catalog`], from the
//!   `sockel::l10n::SOURCES` the app passes in;
//! * [`Provide`], a component providing the [`Phrases`] in context as the
//!   [`Translator`] below it;
//! * [`missing`], the ids an app in a language sockel lacks has left to
//!   translate.
//!
//! An app adds sockel's catalog after its own, so its own `sockel-*`
//! messages win, and wraps its components in [`Provide`] inside its
//! `ContextProvider<Phrases>`:
//!
//! ```
//! # extern crate yew023 as yew;
//! use phrasebook::{Catalog, Lang, Phrasebook, Phrases, Source};
//! use phrasebook::sockel024::Provide;
//! use yew::prelude::*;
//!
//! const SV_SE: Lang = Lang::new("sv-SE");
//!
//! static APP: Catalog = Catalog::new("app", &[
//!     Source::new(Lang::EN_US, "title = Hello\n"),
//!     Source::new(SV_SE, "title = Hej\n"),
//! ]);
//!
//! static SOCKEL: Catalog = phrasebook::sockel024::catalog!(sockel::l10n::SOURCES);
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

use std::collections::HashSet;
use std::rc::Rc;

use sockel024::l10n::{self, Translate, Translator};
use yew023::prelude::*;

use crate::{Args, Catalog, Lang, Phrases, Source, check};

#[doc(hidden)]
pub use sockel024::l10n::Source as SockelSource;

/// The prefix of every id in sockel's catalogs.
pub const PREFIX: &str = "sockel-";

impl Translate for Phrases {
    fn message(&self, id: &str, args: &l10n::Args<'_>) -> Option<String> {
        let mut out = Args::new();

        for (name, value) in args.iter() {
            match value {
                l10n::Value::Str(text) => out.set(name, &**text),
                l10n::Value::Int(n) => out.set(name, *n),
                l10n::Value::Float(n) => out.set(name, *n),
                value => out.set(name, value.to_string()),
            };
        }

        let message = self.try_msg(id, &out);

        if message.is_none() {
            self.missing(id);
        }

        message
    }

    fn text(&self, id: &str) -> Option<Rc<str>> {
        let text = self.try_text(id);

        if text.is_none() {
            self.missing(id);
        }

        text
    }
}

/// sockel's catalogs, `sockel::l10n::SOURCES`, as a [`Catalog`] named
/// `sockel` with the prefix [`PREFIX`], for a `static`.
///
/// ```
/// use phrasebook::Catalog;
///
/// static SOCKEL: Catalog = phrasebook::sockel024::catalog!(sockel::l10n::SOURCES);
///
/// assert_eq!(SOCKEL.prefix(), Some("sockel-"));
/// ```
#[doc(inline)]
pub use crate::__sockel024_catalog as catalog;

#[doc(hidden)]
#[macro_export]
macro_rules! __sockel024_catalog {
    ($sources:expr) => {{
        const SOURCES: &[$crate::sockel024::SockelSource] = $sources;
        const CONVERTED: [$crate::Source; SOURCES.len()] = $crate::sockel024::__sources(SOURCES);
        $crate::Catalog::new("sockel", &CONVERTED).with_prefix($crate::sockel024::PREFIX)
    }};
}

/// Converts sockel's sources for [`catalog!`], which evaluates it in a
/// constant, so a malformed language tag is a compile error.
#[doc(hidden)]
pub const fn __sources<const N: usize>(mut from: &[SockelSource]) -> [Source; N] {
    let mut out = [Source::new(Lang::EN_US, ""); N];
    let mut to: &mut [Source] = &mut out;

    while let (Some((first, rest)), Some((slot, more))) = (from.split_first(), to.split_first_mut())
    {
        *slot = Source::new(Lang::new(first.lang()), first.ftl());
        from = rest;
        to = more;
    }

    out
}

/// The ids of `ids` that none of `catalogs` define in `lang`: what an app in
/// `lang` has left to translate of sockel's messages. `ids` is usually
/// `sockel::l10n::ids()`, the ids of the sockel features the app builds.
///
/// ```
/// use phrasebook::{Catalog, Lang, Source};
/// use phrasebook::sockel024::missing;
///
/// const JA: Lang = Lang::new("ja");
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(JA, "sockel-pager-next = 次へ\n"),
/// ]);
///
/// static SOCKEL: Catalog = phrasebook::sockel024::catalog!(sockel::l10n::SOURCES);
///
/// let ids = sockel::l10n::ids();
/// let missing = missing(JA, ids, &[&APP, &SOCKEL]);
/// assert!(!missing.contains(&"sockel-pager-next"));
/// assert!(missing.contains(&"sockel-pager-previous"));
///
/// assert!(phrasebook::sockel024::missing(Lang::new("sv-SE"), ids, &[&SOCKEL]).is_empty());
/// ```
pub fn missing(lang: Lang, ids: &[&'static str], catalogs: &[&Catalog]) -> Vec<&'static str> {
    let defined = catalogs
        .iter()
        .flat_map(|catalog| check::ids(catalog, lang))
        .collect::<HashSet<_>>();

    ids.iter()
        .copied()
        .filter(|id| !defined.contains(*id))
        .collect()
}

/// The props of [`Provide`].
#[derive(Properties, PartialEq)]
pub struct ProvideProps {
    /// What reads the translator.
    pub children: Html,
}

/// Provides the [`Phrases`] in context as sockel's [`Translator`] to its
/// children; without one, the children are left to sockel's English.
#[function_component]
pub fn Provide(props: &ProvideProps) -> Html {
    let Some(phrases) = use_context::<Phrases>() else {
        return props.children.clone();
    };

    html! {
        <ContextProvider<Translator> context={Translator::new(phrases)}>
            { props.children.clone() }
        </ContextProvider<Translator>>
    }
}
