// One body for every supported sockel version, compiled once per version: the
// including module names its sockel-core `sockel_core`.

use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::collections::HashSet;

use yew023::prelude::*;

use super::SockelSource;
use super::sockel_core::l10n::{self, Translate, Translator};
use crate::{Args, Catalog, Lang, Phrases, Source, check};

/// The prefix of every id in sockel's catalogs.
pub const PREFIX: &str = "sockel-";

/// A [`Phrases`] as sockel's [`Translate`]: phrasebook defines neither, so it
/// cannot implement the one for the other.
#[derive(PartialEq)]
struct Handle {
    phrases: Phrases,
}

/// `phrases` as the [`Translator`] sockel's components read from context, for
/// an app that provides it itself rather than with [`Provide`].
///
/// A message the handle lacks in every bundle is logged as missing once, and
/// is `None`, which leaves sockel to say its English.
pub fn translator(phrases: Phrases) -> Translator {
    Translator::new(Handle { phrases })
}

impl Handle {
    /// Logs the miss of `id`, once per language, as a lookup that falls back
    /// to the id does.
    fn missing(&self, id: &str) {
        let _ = self.phrases.text(id);
    }
}

impl Translate for Handle {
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

        let message = self.phrases.try_msg(id, &out);

        if message.is_none() {
            self.missing(id);
        }

        message
    }

    fn text(&self, id: &str) -> Option<Rc<str>> {
        let text = self.phrases.try_text(id);

        if text.is_none() {
            self.missing(id);
        }

        text
    }
}

/// Converts sockel's sources for `catalog!`, or `None` if one's language tag is
/// malformed.
#[doc(hidden)]
pub const fn __sources<const N: usize>(mut from: &[SockelSource]) -> Option<[Source; N]> {
    let mut out = [const { Source::new(Lang::EN_US, "") }; N];
    let mut to: &mut [Source] = &mut out;

    while let (Some((first, rest)), Some((slot, more))) = (from.split_first(), to.split_first_mut())
    {
        let Some(lang) = Lang::new(first.lang()) else {
            return None;
        };

        *slot = Source::new(lang, first.ftl());
        from = rest;
        to = more;
    }

    Some(out)
}

/// The ids of `ids` that none of `catalogs` define in `lang`: what an app in
/// `lang` has left to translate of sockel's messages. `ids` is usually
/// `sockel::l10n::ids()`, the ids of the sockel features the app builds.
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
        <ContextProvider<Translator> context={translator(phrases)}>
            { props.children.clone() }
        </ContextProvider<Translator>>
    }
}
