// One body for every supported sockel version, compiled once per version: the
// including module names its sockel-core `sockel_core`.

use std::collections::HashSet;
use std::rc::Rc;

use yew023::prelude::*;

use super::SockelSource;
use super::sockel_core::l10n::{self, Translate, Translator};
use crate::{Args, Catalog, Lang, Phrases, Source, check};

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

/// Converts sockel's sources for `catalog!`, which evaluates it in a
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
