//! The remembered language, the browser's preferences and the page's
//! language, in a real browser.

#![cfg(all(target_arch = "wasm32", feature = "browser"))]

use phrasebook::{Lang, Phrasebook, browser};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

const SV_SE: Lang = Lang::new("sv-SE");

fn book() -> Phrasebook {
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .build()
}

fn storage() -> web_sys::Storage {
    web_sys::window().unwrap().local_storage().unwrap().unwrap()
}

fn document_lang() -> Option<String> {
    let document = web_sys::window().unwrap().document().unwrap();
    document.document_element().unwrap().get_attribute("lang")
}

// Each language in turn, so that one of them is not what the browser prefers.
#[wasm_bindgen_test]
fn stored_language_is_the_initial_one() {
    let book = book();

    for (lang, tag) in [(SV_SE, "sv-SE"), (Lang::EN_US, "en-US")] {
        book.phrases(lang).store();
        let stored = storage().get_item(browser::DEFAULT_KEY).unwrap();
        assert_eq!(stored.as_deref(), Some(tag));

        browser::set_document_lang(Lang::new("de-DE"));
        assert_eq!(browser::remembered(&book, browser::DEFAULT_KEY), Some(lang));
        assert_eq!(browser::initial(&book).lang(), lang);
        assert_eq!(document_lang().as_deref(), Some(tag));
    }
}

#[wasm_bindgen_test]
fn keys_are_separate() {
    let book = book();
    book.phrases(SV_SE).store_as("keys-a");
    book.phrases(Lang::EN_US).store_as("keys-b");

    assert_eq!(browser::initial_with_key(&book, "keys-a").lang(), SV_SE);
    assert_eq!(
        browser::initial_with_key(&book, "keys-b").lang(),
        Lang::EN_US
    );
    assert_eq!(browser::remembered(&book, "keys-c"), None);
}

#[wasm_bindgen_test]
fn without_a_usable_choice_the_preferences_decide() {
    let book = book();
    let preferred = browser::preferred();
    assert!(!preferred.is_empty());
    let expected = book.negotiate(preferred.iter().map(String::as_str));

    assert_eq!(browser::initial_lang(&book, "unset"), expected);

    for value in ["de-DE", "???"] {
        storage().set_item("unusable", value).unwrap();
        assert_eq!(browser::remembered(&book, "unusable"), None);
        assert_eq!(browser::initial_lang(&book, "unusable"), expected);
    }
}
