//! sockel's components, translated through a phrasebook.

#![cfg(feature = "sockel024")]

extern crate yew023 as yew;

use phrasebook::sockel024::{Provide, missing};
use phrasebook::{Catalog, Lang, Phrasebook, Phrases, Source, check};
use sockel::l10n::{Args, Translate};
use sockel::{Pager, SaveBar};
use yew::prelude::*;

const SV_SE: Lang = Lang::new("sv-SE");

static SOCKEL: Catalog = phrasebook::sockel024::catalog!(sockel::l10n::SOURCES);

static APP: Catalog = Catalog::new(
    "app",
    &[
        Source::new(
            Lang::EN_US,
            "count = { $n ->\n    [one] One item\n   *[other] { $n } items\n}\nratio = { $x } of { $who }\n",
        ),
        Source::new(SV_SE, "sockel-save-bar-save = Spara nu\n"),
    ],
);

fn book() -> Phrasebook {
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&APP)
        .catalog(&SOCKEL)
        .build()
}

#[derive(Properties, PartialEq)]
struct Shown {
    phrases: Option<Phrases>,
    children: Html,
}

#[function_component]
fn Show(props: &Shown) -> Html {
    let inner = html! { <Provide>{ props.children.clone() }</Provide> };

    match &props.phrases {
        Some(phrases) => html! {
            <ContextProvider<Phrases> context={phrases.clone()}>{ inner }</ContextProvider<Phrases>>
        },
        None => inner,
    }
}

fn render(phrases: Option<Phrases>, children: Html) -> String {
    futures::executor::block_on(
        yew::LocalServerRenderer::<Show>::with_props(Shown { phrases, children })
            .hydratable(false)
            .render(),
    )
}

#[test]
fn the_catalog_is_sockel_s() {
    check::catalog(&SOCKEL).unwrap();
    assert_eq!(SOCKEL.name(), "sockel");
    assert_eq!(SOCKEL.prefix(), Some("sockel-"));
    let langs = SOCKEL.languages().collect::<Vec<_>>();
    assert_eq!(langs, [Lang::EN_US, SV_SE]);
    assert!(check::ids(&SOCKEL, SV_SE).contains(&"sockel-save-bar-save".to_owned()));
}

#[test]
fn components_read_the_provided_language_else_english() {
    let bar = |label: Option<&'static str>| {
        html! { <SaveBar dirty=true guard=false label={label.map(AttrValue::from)} /> }
    };

    let en = render(None, bar(None));
    assert!(
        en.contains(">Unsaved changes<") && en.contains(">Save<"),
        "{en}"
    );

    let sv = render(Some(book().phrases(SV_SE)), bar(None));
    assert!(sv.contains(">Osparade ändringar<"), "{sv}");
    // The app's own `sockel-*` message wins over sockel's catalog.
    assert!(sv.contains(">Spara nu<"), "{sv}");

    let given = render(Some(book().phrases(SV_SE)), bar(Some("Changed")));
    assert!(
        given.contains(">Changed<") && given.contains(">Spara nu<"),
        "{given}"
    );
}

#[test]
fn a_numbered_page_is_named_in_the_language() {
    let pager = |page_label: Option<&'static str>| {
        html! {
            <Pager page={0} pages={3} on_page={Callback::noop()}
                page_label={page_label.map(AttrValue::from)} />
        }
    };

    let en = render(None, pager(None));
    assert!(
        en.contains("aria-label=\"Page 2\"") && en.contains("aria-label=\"Next page\""),
        "{en}"
    );

    let sv = render(Some(book().phrases(SV_SE)), pager(None));
    assert!(
        sv.contains("aria-label=\"Sida 2\"") && sv.contains("aria-label=\"Nästa sida\""),
        "{sv}"
    );

    let given = render(Some(book().phrases(SV_SE)), pager(Some("Blad")));
    assert!(given.contains("aria-label=\"Blad 2\""), "{given}");
}

#[test]
fn a_phrasebook_without_sockel_s_catalog_leaves_it_english() {
    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&APP)
        .build();

    let sv = render(
        Some(book.phrases(SV_SE)),
        html! { <SaveBar dirty=true guard=false /> },
    );
    assert!(
        sv.contains(">Unsaved changes<") && sv.contains(">Spara nu<"),
        "{sv}"
    );
}

#[test]
fn arguments_keep_their_kind() {
    let phrases = book().phrases(Lang::EN_US);

    let one = Args::new().with("n", 1);
    assert_eq!(phrases.message("count", &one).as_deref(), Some("One item"));
    let many = Args::new().with("n", u64::MAX);
    assert!(phrases.message("count", &many).unwrap().ends_with(" items"));

    let ratio = Args::new().with("x", 0.5).with("who", "all");
    assert_eq!(
        phrases.message("ratio", &ratio).as_deref(),
        Some("0.5 of all")
    );

    assert_eq!(phrases.message("nothing", &Args::new()), None);
    assert_eq!(Translate::text(&phrases, "nothing"), None);
    assert_eq!(
        Translate::text(&phrases, "sockel-save-bar-save").as_deref(),
        Some("Save")
    );
}

#[test]
fn missing_lists_what_a_language_lacks() {
    let ids = sockel::l10n::ids();
    assert!(missing(SV_SE, ids, &[&APP, &SOCKEL]).is_empty());

    let ja = Lang::new("ja");
    assert_eq!(missing(ja, ids, &[&APP, &SOCKEL]), ids);
    assert_eq!(missing(Lang::EN_US, ids, &[]), ids);
}
