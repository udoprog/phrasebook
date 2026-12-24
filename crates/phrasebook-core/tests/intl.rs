//! Numbers formatted by `Intl.NumberFormat`, which Node has as browsers do.

#![cfg(all(target_arch = "wasm32", feature = "browser"))]

use phrasebook_core::{Catalog, Lang, Phrasebook, Phrases, Source, args, lang};
use wasm_bindgen_test::wasm_bindgen_test;

const SV_SE: Lang = lang!("sv-SE");

const MESSAGES: &str = r#"
plain = { $n }
year = { NUMBER($n, useGrouping: "false") }
price = { NUMBER($n, minimumFractionDigits: 2) }
share = { NUMBER($n, style: "percent") }
euros = { NUMBER($n, style: "currency", currency: "EUR") }
refused = { NUMBER($n, style: "currency", currency: "nonsense") }
"#;

static CATALOG: Catalog = Catalog::new(
    "numbers",
    &[
        Source::new(Lang::EN_US, MESSAGES),
        Source::new(SV_SE, MESSAGES),
    ],
);

fn book(locale_numbers: bool) -> Phrasebook {
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&CATALOG)
        .locale_numbers(locale_numbers)
        .build()
}

fn open(lang: Lang) -> Phrases {
    book(true).phrases(lang)
}

#[track_caller]
fn check(id: &str, n: f64, en: &str, sv: &str) {
    assert_eq!(open(Lang::EN_US).msg(id, &args!(n = n)), en);
    assert_eq!(open(SV_SE).msg(id, &args!(n = n)), sv);
}

#[wasm_bindgen_test]
fn separators_follow_the_language() {
    check("plain", 12345.0, "12,345", "12\u{a0}345");
    check("plain", 12345.5, "12,345.5", "12\u{a0}345,5");
}

#[wasm_bindgen_test]
fn number_outside_a_message() {
    assert_eq!(open(Lang::EN_US).number(12345.5), "12,345.5");
    assert_eq!(open(SV_SE).number(12345.5), "12\u{a0}345,5");
}

#[wasm_bindgen_test]
fn grouping_turned_off() {
    check("year", 2026.0, "2026", "2026");
    check("year", 12345.5, "12345.5", "12345,5");
}

#[wasm_bindgen_test]
fn minimum_fraction_digits() {
    check("price", 1234.5, "1,234.50", "1\u{a0}234,50");
}

#[wasm_bindgen_test]
fn percent() {
    check("share", 0.25, "25%", "25\u{a0}%");
}

#[wasm_bindgen_test]
fn currency() {
    check("euros", 1234.5, "€1,234.50", "1\u{a0}234,50\u{a0}€");
}

#[wasm_bindgen_test]
fn refused_options_fall_back_to_fluent() {
    check("refused", 12345.5, "12345.5", "12345.5");
}

#[wasm_bindgen_test]
fn strings_are_shown_as_written() {
    let text = open(Lang::EN_US).msg("plain", &args!(n = "12345"));
    assert_eq!(text, "12345");
}

#[wasm_bindgen_test]
fn locale_numbers_turned_off() {
    for lang in [Lang::EN_US, SV_SE] {
        let phrases = book(false).phrases(lang);
        assert_eq!(phrases.msg("plain", &args!(n = 12345.5)), "12345.5");
        assert_eq!(phrases.number(12345.5), "12345.5");
    }
}
