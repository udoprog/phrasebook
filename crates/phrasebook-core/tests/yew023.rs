//! Components reading `Phrases` from yew's own context, rendered to a
//! string.

#![cfg(feature = "yew023")]

extern crate yew023 as yew;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use phrasebook_core::yew023::{PhrasesContext, html_msg, use_phrases, use_phrases_with};
use phrasebook_core::{Args, Catalog, Lang, Phrasebook, Phrases, Source, lang};
use tracing::{Event, Level, Metadata, Subscriber, span};
use yew::LocalServerRenderer;
use yew::html::{ImplicitClone, IntoPropValue};
use yew::prelude::*;
use yew::virtual_dom::AttrValue;

const SV_SE: Lang = lang!("sv-SE");

static APP: Catalog = Catalog::new(
    "app",
    &[
        Source::new(Lang::EN_US, "title = Mafia\nlib-sign-in = Log in"),
        Source::new(SV_SE, "title = Maffia"),
    ],
);

static LIB: Catalog = Catalog::new(
    "lib",
    &[
        Source::new(
            Lang::EN_US,
            "lib-sign-in = Sign in\nlib-sign-out = Sign out",
        ),
        Source::new(SV_SE, "lib-sign-out = Logga ut"),
    ],
)
.with_prefix("lib-");

fn phrases(lang: Lang) -> Phrases {
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&APP)
        .build()
        .phrases(lang)
}

#[function_component]
fn Title() -> Html {
    let phrases = use_phrases();
    html! { <h1 lang={phrases.lang()}>{phrases.text("title")}</h1> }
}

#[function_component]
fn SignIn() -> Html {
    let phrases = use_phrases_with(&LIB);
    html! { <b>{phrases.text("lib-sign-in")}</b> }
}

enum Msg {
    Phrases(Phrases),
}

struct SignOut {
    l10n: PhrasesContext,
}

impl Component for SignOut {
    type Message = Msg;
    type Properties = ();

    fn create(ctx: &Context<Self>) -> Self {
        let l10n = PhrasesContext::new_with(ctx.link(), ctx.link().callback(Msg::Phrases), &LIB);
        Self { l10n }
    }

    fn update(&mut self, _: &Context<Self>, msg: Msg) -> bool {
        match msg {
            Msg::Phrases(phrases) => self.l10n.set(phrases),
        }
    }

    fn view(&self, _: &Context<Self>) -> Html {
        html! { <i>{self.l10n.phrases().text("lib-sign-out")}</i> }
    }
}

/// An app's struct component, with no catalog of its own.
struct Heading {
    l10n: PhrasesContext,
}

impl Component for Heading {
    type Message = Msg;
    type Properties = ();

    fn create(ctx: &Context<Self>) -> Self {
        let l10n = PhrasesContext::new(ctx.link(), ctx.link().callback(Msg::Phrases));
        Self { l10n }
    }

    fn update(&mut self, _: &Context<Self>, msg: Msg) -> bool {
        match msg {
            Msg::Phrases(phrases) => self.l10n.set(phrases),
        }
    }

    fn view(&self, _: &Context<Self>) -> Html {
        html! { <h2>{self.l10n.phrases().text("title")}</h2> }
    }
}

#[derive(Properties, PartialEq)]
struct RootProps {
    phrases: Option<Phrases>,
}

#[function_component]
fn Root(props: &RootProps) -> Html {
    let body = html! { <><Title /><SignIn /><SignOut /><Heading /></> };

    match &props.phrases {
        Some(phrases) => html! {
            <ContextProvider<Phrases> context={phrases.clone()}>{body}</ContextProvider<Phrases>>
        },
        None => body,
    }
}

fn render(phrases: Option<Phrases>) -> String {
    let renderer = LocalServerRenderer::<Root>::with_props(RootProps { phrases }).hydratable(false);
    futures::executor::block_on(renderer.render())
}

#[test]
fn provided() {
    assert_eq!(
        render(Some(phrases(Lang::EN_US))),
        r#"<h1 lang="en-US">Mafia</h1><b>Log in</b><i>Sign out</i><h2>Mafia</h2>"#
    );
}

#[test]
fn provided_other_language() {
    // The app overrides `lib-sign-in` in English only, so Swedish falls back
    // to the app's English; `lib-sign-out` comes from the library's Swedish.
    assert_eq!(
        render(Some(phrases(SV_SE))),
        r#"<h1 lang="sv-SE">Maffia</h1><b>Log in</b><i>Logga ut</i><h2>Maffia</h2>"#
    );
}

#[test]
fn not_provided() {
    assert_eq!(
        render(None),
        r#"<h1 lang="en-US">title</h1><b>Sign in</b><i>Sign out</i><h2>title</h2>"#
    );
}

/// A component which renders four times has the same handle each time, and says
/// once that nothing provides one.
#[test]
fn not_provided_is_kept() {
    #[derive(Default)]
    struct Log {
        warnings: Arc<AtomicUsize>,
    }

    impl Subscriber for Log {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
            span::Id::from_u64(1)
        }

        fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

        fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

        fn event(&self, event: &Event<'_>) {
            if *event.metadata().level() == Level::WARN {
                self.warnings.fetch_add(1, Ordering::Relaxed);
            }
        }

        fn enter(&self, _: &span::Id) {}

        fn exit(&self, _: &span::Id) {}
    }

    #[derive(Properties, PartialEq)]
    struct Props {
        texts: Rc<RefCell<Vec<Rc<str>>>>,
    }

    #[function_component]
    fn Again(props: &Props) -> Html {
        let phrases = use_phrases();
        let library = use_phrases_with(&LIB);
        let renders = use_state(|| 0);

        // A phrasebook hands out clones of a text it has resolved.
        props.texts.borrow_mut().push(library.text("lib-sign-in"));

        if *renders < 3 {
            renders.set(*renders + 1);
        }

        html! { {phrases.lang()} }
    }

    let log = Log::default();
    let warnings = log.warnings.clone();
    let _guard = tracing::subscriber::set_default(log);

    let texts = Rc::<RefCell<Vec<Rc<str>>>>::default();

    let props = Props {
        texts: texts.clone(),
    };

    let renderer = LocalServerRenderer::<Again>::with_props(props);
    futures::executor::block_on(renderer.render());

    let texts = texts.borrow();
    assert_eq!(texts.len(), 4);
    assert!(texts.iter().all(|text| Rc::ptr_eq(text, &texts[0])));
    assert_eq!(warnings.load(Ordering::Relaxed), 1);
}

#[test]
fn traits() {
    let provided = phrases(SV_SE);
    assert!(provided.implicit_clone() == provided);
    assert_eq!(SV_SE.implicit_clone(), SV_SE);
    let value: AttrValue = SV_SE.into_prop_value();
    assert_eq!(&*value, "sv-SE");
    let value: Option<AttrValue> = Lang::EN_US.into_prop_value();
    assert_eq!(value.as_deref(), Some("en-US"));
}

#[test]
fn markup() {
    static MARKUP: Catalog = Catalog::new(
        "app",
        &[
            Source::new(
                Lang::EN_US,
                "removed = Removed { $user } from { $team } { $when }\nempty = Nobody\n",
            ),
            Source::new(SV_SE, "removed = { $when } togs { $user } bort\n"),
        ],
    );

    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&MARKUP)
        .build();

    #[derive(Properties, PartialEq)]
    struct Props {
        phrases: Phrases,
        id: &'static str,
    }

    #[function_component]
    fn Removed(props: &Props) -> Html {
        let args = Args::new().with("when", "Today");
        html_msg(
            &props.phrases,
            props.id,
            &args,
            [
                ("user", html! { <b>{"Ada"}</b> }),
                ("team", html! { <i>{"Red"}</i> }),
            ],
        )
    }

    let render = |lang, id| {
        let props = Props {
            phrases: book.phrases(lang),
            id,
        };
        let renderer = LocalServerRenderer::<Removed>::with_props(props).hydratable(false);
        futures::executor::block_on(renderer.render())
    };

    assert_eq!(
        render(Lang::EN_US, "removed"),
        "Removed <b>Ada</b> from <i>Red</i> Today"
    );
    assert_eq!(
        render(SV_SE, "removed"),
        "Today togs <b>Ada</b> bort<i>Red</i>"
    );
    // Elements whose arguments are not used follow the text, in order.
    assert_eq!(render(Lang::EN_US, "empty"), "Nobody<b>Ada</b><i>Red</i>");
}
