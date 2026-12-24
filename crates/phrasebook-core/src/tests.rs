use alloc::borrow::ToOwned;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Once};
use std::thread_local;

use tracing::{Event, Level, Metadata, Subscriber, span};

use crate::{
    Args, Catalog, Lang, Language, ParseLangError, Part, Phrasebook, Phrases, Source, Value, args,
    lang,
};

const SV_SE: Lang = lang!("sv-SE");
const DE_DE: Lang = lang!("de-DE");

static APP: Catalog = Catalog::new(
    "app",
    &[
        Source::new(
            Lang::EN_US,
            r#"
hello = Hello
greeting = Hello, { $name }!
only-english = Only in English
items = { $count ->
    [0] No items
    [one] One item
   *[other] { $count } items
}
nested = { $kind ->
    [a] { $count ->
        [one] One A
       *[other] Many A
    }
   *[other] Other
}
code = Code { $code }
mixed = { $pts } of { $limit } points
lib-sign-in = Log in
"#,
        ),
        Source::new(
            SV_SE,
            r#"
hello = Hej
greeting = Hej, { $name }!
items = { $count ->
    [0] Inga saker
    [one] En sak
   *[other] { $count } saker
}
"#,
        ),
        // Not declared by the phrasebooks below, so ignored.
        Source::new(DE_DE, "hello = Hallo\n"),
    ],
);

static LIB: Catalog = Catalog::new(
    "lib",
    &[
        Source::new(
            Lang::EN_US,
            "lib-sign-in = Sign in\nlib-delete = Delete { $name }\n",
        ),
        Source::new(SV_SE, "lib-sign-in = Logga in\n"),
    ],
)
.with_prefix("lib-");

fn book() -> Phrasebook {
    init_tracing();
    Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&APP)
        .catalog(&LIB)
        .build()
}

/// Counts events at a chosen level logged on the current thread.
#[derive(Clone, Default)]
struct Counter {
    count: Arc<AtomicUsize>,
}

impl Counter {
    fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<(Level, Arc<AtomicUsize>)>> = const { RefCell::new(None) };
}

/// Installed once as the global default subscriber so `tracing`'s callsite
/// interest cache never records `Interest::never()` on a thread running
/// without a scoped subscriber.
struct TestSubscriber;

impl Subscriber for TestSubscriber {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        ACTIVE.with(|active| {
            if let Some((level, count)) = &*active.borrow()
                && *event.metadata().level() == *level
            {
                count.fetch_add(1, Ordering::SeqCst);
            }
        });
    }

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}

fn init_tracing() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = tracing::subscriber::set_global_default(TestSubscriber);
    });
}

fn count_events<T>(level: Level, counter: &Counter, f: impl FnOnce() -> T) -> T {
    init_tracing();

    struct Reset {
        prev: Option<(Level, Arc<AtomicUsize>)>,
    }

    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.with(|active| {
                *active.borrow_mut() = self.prev.take();
            });
        }
    }

    let prev = ACTIVE.with(|active| active.borrow_mut().replace((level, counter.count.clone())));
    let _reset = Reset { prev };
    f()
}

fn with_warnings<T>(warnings: &Counter, f: impl FnOnce() -> T) -> T {
    count_events(Level::WARN, warnings, f)
}

fn with_errors<T>(errors: &Counter, f: impl FnOnce() -> T) -> T {
    count_events(Level::ERROR, errors, f)
}

#[test]
fn lookup() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    let sv = book.phrases(SV_SE);

    assert_eq!(&*en.text("hello"), "Hello");
    assert_eq!(&*sv.text("hello"), "Hej");
    assert_eq!(en.msg("greeting", &args!(name = "Ada")), "Hello, Ada!");
    assert_eq!(sv.msg("greeting", &args!(name = "Ada")), "Hej, Ada!");
    assert_eq!(en.try_text("hello").as_deref(), Some("Hello"));
}

#[test]
fn text_is_cached() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    let a = en.text("hello");
    let b = en.text("hello");
    assert!(Rc::ptr_eq(&a, &b));
}

#[test]
fn no_isolation_by_default() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    assert_eq!(en.msg("greeting", &args!(name = "Ada")), "Hello, Ada!");

    let isolating = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .catalog(&APP)
        .use_isolating(true)
        .build();

    assert_eq!(
        isolating
            .phrases(Lang::EN_US)
            .msg("greeting", &args!(name = "Ada")),
        "Hello, \u{2068}Ada\u{2069}!"
    );
}

#[test]
fn arguments() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    let name = String::from("Ada");

    assert_eq!(en.msg("greeting", &args!(name = &name)), "Hello, Ada!");
    assert_eq!(
        en.msg("greeting", &args!(name = name.clone())),
        "Hello, Ada!"
    );
    assert_eq!(
        en.msg("greeting", &Args::new().with("name", "Ada")),
        "Hello, Ada!"
    );
    assert_eq!(en.msg("greeting", &args([("name", "Ada")])), "Hello, Ada!");

    let mut a = Args::new();
    a.set("name", Rc::<str>::from("Ada"));
    assert_eq!(en.msg("greeting", &a), "Hello, Ada!");

    assert_eq!(
        en.msg("mixed", &args!(pts = 1.5, limit = 10u32)),
        "1.5 of 10 points"
    );
    assert_eq!(
        en.msg("mixed", &args!("pts" = 2, "limit" = "10",)),
        "2 of 10 points"
    );

    let collected: Args<'_> = [("name", Value::from("Ada"))].into_iter().collect();
    assert_eq!(en.msg("greeting", &collected), "Hello, Ada!");
}

#[test]
fn plurals_with_numbers_and_digit_strings() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    let sv = book.phrases(SV_SE);

    for (count, expected) in [(0, "No items"), (1, "One item"), (2, "2 items")] {
        assert_eq!(en.msg("items", &args!(count = count)), expected);
        let digits = count.to_string();
        assert_eq!(en.msg("items", &args!(count = &digits)), expected);
    }

    assert_eq!(sv.msg("items", &args!(count = "1")), "En sak");
    assert_eq!(sv.msg("items", &args!(count = 5)), "5 saker");

    // At any depth.
    assert_eq!(en.msg("nested", &args!(kind = "a", count = "1")), "One A");
    assert_eq!(en.msg("nested", &args!(kind = "a", count = 7)), "Many A");

    // Not a number: the default variant.
    assert_eq!(en.msg("items", &args!(count = "many")), "many items");
}

#[test]
fn unselected_digits_stay_as_written() {
    let book = book();
    let en = book.phrases(Lang::EN_US);
    assert_eq!(en.msg("code", &args!(code = "007")), "Code 007");
    // A selected variable is formatted as the number it spells.
    assert_eq!(en.msg("items", &args!(count = "02")), "2 items");
}

static DIGITS: Catalog = Catalog::new(
    "digits",
    &[Source::new(
        Lang::EN_US,
        r#"
seen = { $name ->
    [you] You were seen
   *[other] { $name } was seen
}
items = { $count ->
    [one] One item
   *[other] { $count } items
}
you-have = You have { items }
nested = { $kind ->
   *[any] So { you-have }
}
titled = Titled
    .title = { $count ->
        [one] One
       *[other] Many
    }
by-attribute = { titled.title }
number = { NUMBER($count, minimumFractionDigits: 0) ->
    [one] One
   *[other] Many
}
loop-a = { $count ->
    [one] One
   *[other] { loop-b }
}
loop-b = { $other ->
    [one] Other one
   *[other] { loop-a }
}
-term = { $count ->
    [one] One
   *[other] Term
}
with-term = { -term } { $count }
"#,
    )],
);

fn digits() -> Phrases {
    init_tracing();
    Phrases::from_catalog(&DIGITS)
}

#[test]
fn only_plain_decimals_are_numbers() {
    let phrases = digits();
    let seen = |name: &str| phrases.msg("seen", &args!(name = name));

    let as_written = [
        "Nan",
        "nan",
        "Inf",
        "Infinity",
        "-inf",
        "1e3",
        "+5",
        ".5",
        "5.",
        "-",
        "--1",
        "1.2.3",
        "1 000",
        "\u{0661}",
        "",
        // More significant digits than an `f64` always keeps.
        "12345678901234567890",
        "1234567890123456",
        "0.1234567890123456",
        "1.0000000000000000",
        "0.00000000000000000000000",
    ];

    for text in as_written {
        assert_eq!(seen(text), format!("{text} was seen"));
    }

    // Outside the range of an `f64`.
    for text in [
        format!("1{}", "0".repeat(400)),
        format!("0.{}1", "0".repeat(400)),
        format!("0.{}123456789012345", "0".repeat(310)),
    ] {
        assert_eq!(seen(&text), format!("{text} was seen"));
    }

    // Converted, which shows only in the leading zeros.
    for (text, shown) in [
        ("0", "0"),
        ("007", "7"),
        ("-02", "-2"),
        ("0.1", "0.1"),
        ("1.50", "1.50"),
        ("0.00", "0.00"),
        ("0000000000000000001", "1"),
        ("123456789012345", "123456789012345"),
        ("0.00000000000000000001", "0.00000000000000000001"),
    ] {
        assert_eq!(seen(text), format!("{shown} was seen"));
    }
}

#[test]
fn digit_strings_select_like_numbers() {
    let phrases = digits();

    for (id, one, two) in [
        ("items", "One item", "2 items"),
        ("you-have", "You have One item", "You have 2 items"),
        ("nested", "So You have One item", "So You have 2 items"),
        ("by-attribute", "One", "Many"),
        ("number", "One", "Many"),
    ] {
        for (count, digits, expected) in [(1, "1", one), (2, "2", two)] {
            let number = phrases.msg(id, &args!(kind = "x", count = count));
            let string = phrases.msg(id, &args!(kind = "x", count = digits));
            assert_eq!(number, expected, "{id}");
            assert_eq!(string, expected, "{id}");
        }
    }

    // Messages referring to each other, from either end.
    assert_eq!(
        phrases.msg("loop-a", &args!(count = "2", other = "1")),
        "Other one"
    );
    assert_eq!(
        phrases.msg("loop-b", &args!(count = "1", other = "2")),
        "One"
    );

    // A term does not see the message's arguments.
    assert_eq!(phrases.msg("with-term", &args!(count = "01")), "Term 01");
}

#[test]
fn fallback_language() {
    let book = book();
    let sv = book.phrases(SV_SE);

    assert_eq!(&*sv.text("only-english"), "Only in English");
    assert_eq!(
        sv.try_text("only-english").as_deref(),
        Some("Only in English")
    );

    // An explicit fallback.
    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .fallback(SV_SE)
        .catalog(&APP)
        .build();

    assert_eq!(book.fallback(), SV_SE);
    assert_eq!(book.phrases(DE_DE).lang(), SV_SE);
    assert_eq!(&*book.phrases(Lang::EN_US).text("hello"), "Hello");
}

#[test]
fn undeclared_language_uses_the_fallback() {
    let book = book();
    let de = book.phrases(DE_DE);
    assert_eq!(de.lang(), Lang::EN_US);
    assert_eq!(&*de.text("hello"), "Hello");
    assert_eq!(book.phrases(SV_SE).with_lang(DE_DE).lang(), Lang::EN_US);
    assert!(!book.supports(DE_DE));
}

#[test]
fn missing_ids() {
    let book = book();
    let sv = book.phrases(SV_SE);

    assert_eq!(&*sv.text("no-such-id"), "no-such-id");
    assert_eq!(sv.msg("no-such-id", &args!(count = 1)), "no-such-id");
    assert_eq!(sv.try_text("no-such-id"), None);
    assert_eq!(sv.try_msg("no-such-id", &Args::new()), None);
}

#[test]
fn misses_are_logged_once() {
    let warnings = Counter::default();

    with_warnings(&warnings, || {
        let book = book();
        let sv = book.phrases(SV_SE);

        for _ in 0..3 {
            sv.text("no-such-id");
            sv.msg("no-such-id", &Args::new());
        }

        assert_eq!(warnings.count(), 1);

        for _ in 0..3 {
            sv.msg("only-english", &Args::new());
            sv.text("only-english");
        }

        assert_eq!(warnings.count(), 2);

        // Another language is logged on its own.
        book.phrases(Lang::EN_US).text("no-such-id");
        assert_eq!(warnings.count(), 3);

        // A missing argument: a format error, logged once per id.
        let en = book.phrases(Lang::EN_US);

        for _ in 0..3 {
            assert_eq!(en.msg("greeting", &Args::new()), "Hello, {$name}!");
        }

        assert_eq!(warnings.count(), 4);
    });
}

#[test]
fn library_catalog_fallback() {
    static APP_ONLY: Catalog = Catalog::new("app", &[Source::new(Lang::EN_US, "hello = Hello\n")]);

    let warnings = Counter::default();

    with_warnings(&warnings, || {
        // The app did not add the library's catalog.
        let book = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .language(SV_SE, "Svenska")
            .catalog(&APP_ONLY)
            .build();

        let en = book.phrases(Lang::EN_US).with_backstop(&LIB);
        assert_eq!(&*en.text("lib-sign-in"), "Sign in");
        assert_eq!(en.msg("lib-delete", &args!(name = "x")), "Delete x");
        assert_eq!(&*en.text("hello"), "Hello");

        // The library's own Swedish, and its default language after that.
        let sv = en.with_lang(SV_SE);
        assert_eq!(&*sv.text("lib-sign-in"), "Logga in");
        assert_eq!(sv.msg("lib-delete", &args!(name = "x")), "Delete x");

        // Found in the backstop: not a warning.
        assert_eq!(warnings.count(), 0);

        // Missing from the backstop too: the id.
        assert_eq!(&*sv.text("lib-nope"), "lib-nope");
        assert_eq!(sv.try_text("lib-nope"), None);
        assert_eq!(warnings.count(), 1);
    });

    // Without any phrasebook: the catalog alone.
    let lib = Phrases::from_catalog(&LIB);
    assert_eq!(lib.lang(), Lang::EN_US);
    assert_eq!(&*lib.text("lib-sign-in"), "Sign in");
    assert_eq!(&*lib.with_lang(SV_SE).text("lib-sign-in"), "Logga in");
    assert!(lib == Phrases::from_catalog(&LIB));

    // An app that added the catalog overrides it.
    let book = book();
    let en = book.phrases(Lang::EN_US).with_backstop(&LIB);
    assert_eq!(&*en.text("lib-sign-in"), "Log in");
    assert_eq!(en.msg("lib-delete", &args!(name = "x")), "Delete x");
}

#[test]
fn backstop_is_kept() {
    static BROKEN: Catalog =
        Catalog::new("broken", &[Source::new(Lang::EN_US, "ok = OK\n= bad\n")]);

    let errors = Counter::default();

    count_events(Level::ERROR, &errors, || {
        let phrases = Phrases::empty();

        // Parsing it logs its syntax error, so once is parsed once, whichever
        // of the phrasebook's handles asks.
        for _ in 0..3 {
            assert_eq!(&*phrases.with_backstop(&BROKEN).text("ok"), "OK");
            let again = phrases.phrasebook().phrases(SV_SE);
            assert_eq!(&*again.with_backstop(&BROKEN).text("ok"), "OK");
        }
    });

    assert_eq!(errors.count(), 1);
}

#[test]
fn empty() {
    init_tracing();
    let empty = Phrases::empty();
    assert_eq!(&*empty.text("hello"), "hello");
    assert_eq!(empty.msg("hello", &args!(n = 1)), "hello");
    assert!(empty.languages().is_empty());
    assert!(empty == Phrases::empty());
    assert!(empty.with_backstop(&LIB) == Phrases::empty().with_backstop(&LIB));
    assert!(empty != Phrases::empty().with_backstop(&LIB));
    assert_eq!(&*empty.with_backstop(&LIB).text("lib-sign-in"), "Sign in");
}

#[test]
fn duplicate_id_precedence() {
    static FIRST: Catalog = Catalog::new("first", &[Source::new(Lang::EN_US, "a = First\n")]);
    static SECOND: Catalog = Catalog::new(
        "second",
        &[Source::new(Lang::EN_US, "a = Second\nb = Only second\n")],
    );
    static TWICE: Catalog =
        Catalog::new("twice", &[Source::new(Lang::EN_US, "c = One\nc = Two\n")]);

    let warnings = Counter::default();

    with_warnings(&warnings, || {
        let book = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .catalog(&FIRST)
            .catalog(&SECOND)
            .catalog(&TWICE)
            .build();

        let en = book.phrases(Lang::EN_US);
        assert_eq!(&*en.text("a"), "First");
        assert_eq!(&*en.text("b"), "Only second");
        assert_eq!(&*en.text("c"), "One");
        // `a` across catalogs and `c` within one.
        assert_eq!(warnings.count(), 2);
    });

    // An app overriding a library message inside its prefix is deliberate.
    let warnings = Counter::default();

    with_warnings(&warnings, || {
        let book = book();
        assert_eq!(&*book.phrases(Lang::EN_US).text("lib-sign-in"), "Log in");
        assert_eq!(warnings.count(), 0);
    });
}

#[test]
fn equality() {
    let book = book();
    let other = self::book();

    assert!(book.phrases(SV_SE) == book.phrases(SV_SE));
    assert!(book.phrases(SV_SE) != book.phrases(Lang::EN_US));
    assert!(book.phrases(SV_SE) == other.phrases(SV_SE));
    assert!(book.phrases(SV_SE).with_lang(Lang::EN_US) == book.phrases(Lang::EN_US));
    assert!(book == book.clone());
    assert!(book == other);
}

#[test]
fn equality_of_phrasebooks() {
    let book = |lang| {
        Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .language(lang, "Other")
            .catalog(&LIB)
    };

    // Built alike, they say the same.
    let sv = book(SV_SE).build();
    assert!(sv == book(SV_SE).build());
    assert!(sv.phrases(SV_SE) == book(SV_SE).build().phrases(SV_SE));
    assert!(sv.phrases(SV_SE) != sv.phrases(Lang::EN_US));

    assert!(sv != book(lang!("de-DE")).build());
    assert!(sv != book(SV_SE).fallback(SV_SE).build());
    assert!(sv != book(SV_SE).catalog(&DIGITS).build());
    assert!(sv != book(SV_SE).use_isolating(true).build());
    assert!(sv != book(SV_SE).locale_numbers(false).build());
}

#[test]
fn languages_and_negotiation() {
    let book = book();
    let names = book
        .languages()
        .iter()
        .map(|l| (l.lang(), l.name()))
        .collect::<Vec<_>>();
    assert_eq!(names, [(Lang::EN_US, "English"), (SV_SE, "Svenska")]);
    assert_eq!(book.phrases(SV_SE).languages(), book.languages());
    assert_eq!(book.fallback(), Lang::EN_US);

    assert_eq!(book.negotiate(["sv-SE"]), SV_SE);
    assert_eq!(book.negotiate(["sv"]), SV_SE);
    assert_eq!(book.negotiate(["de", "sv"]), SV_SE);
    assert_eq!(book.negotiate(["en-GB", "sv"]), Lang::EN_US);
    assert_eq!(book.negotiate(["*", "de"]), Lang::EN_US);
    assert_eq!(book.negotiate([]), Lang::EN_US);
}

#[test]
fn bundles_parse_lazily() {
    // Swedish has a syntax error, logged only once Swedish is used.
    static BROKEN: Catalog = Catalog::new(
        "broken",
        &[
            Source::new(Lang::EN_US, "a = A\n"),
            Source::new(SV_SE, "a = A\n!junk\nc = C\n"),
        ],
    );

    let errors = Counter::default();

    with_errors(&errors, || {
        let book = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .language(SV_SE, "Svenska")
            .catalog(&BROKEN)
            .build();

        assert_eq!(&*book.phrases(Lang::EN_US).text("a"), "A");
        assert_eq!(errors.count(), 0);

        // What parsed is kept.
        let sv = book.phrases(SV_SE);
        assert_eq!(&*sv.text("a"), "A");
        assert_eq!(&*sv.text("c"), "C");
        assert_eq!(errors.count(), 1);
    });
}

#[test]
fn msg_parts() {
    static PARTS: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            "twice = { $user } and { $user } again\n\
             two = { $team } lost { $user } today\n\
             nested = So { two }\n\
             stray = a\u{FDD0}b { $user }\u{FDD0}9\u{FDD1}\n",
        )],
    );

    fn text(text: &str) -> Part<'_> {
        Part::Text(text.to_owned())
    }

    for isolating in [false, true] {
        let book = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .catalog(&PARTS)
            .use_isolating(isolating)
            .build();
        let phrases = book.phrases(Lang::EN_US);
        let parts = |id, args: &Args<'_>, names: &[&'static str]| {
            phrases.msg_parts(id, args, names).collect::<Vec<_>>()
        };

        // A value given for a named argument is ignored.
        assert_eq!(
            parts("twice", &args!(user = "Ada"), &["user"]),
            [
                Part::Arg("user"),
                text(" and "),
                Part::Arg("user"),
                text(" again")
            ],
        );

        // Names in another order than the message has them, and one it lacks.
        assert_eq!(
            parts("two", &Args::new(), &["user", "nope", "team"]),
            [
                Part::Arg("team"),
                text(" lost "),
                Part::Arg("user"),
                text(" today")
            ],
        );

        // A missing message is its id.
        assert_eq!(parts("missing", &Args::new(), &["user"]), [text("missing")]);
    }

    let phrases = Phrases::from_catalog(&PARTS);

    let team = |team: &str| {
        phrases
            .msg_parts("nested", &args!(team = team), &["user"])
            .collect::<Vec<_>>()
    };

    for (value, expected) in [
        ("Red", "So Red lost "),
        // Private use characters, as icon fonts use, are kept.
        ("R\u{E000}ed", "So R\u{E000}ed lost "),
        // An argument cannot pass for the place of another.
        ("\u{FDD0}0\u{FDD1}", "So \u{FFFD}0\u{FDD1} lost "),
    ] {
        assert_eq!(
            team(value),
            [text(expected), Part::Arg("user"), text(" today")]
        );
    }

    assert_eq!(
        phrases
            .msg_parts("stray", &Args::new(), &["user"])
            .collect::<Vec<_>>(),
        [
            text("a\u{FDD0}b "),
            Part::Arg("user"),
            text("\u{FDD0}9\u{FDD1}")
        ],
    );
}

#[test]
fn large_integers_keep_their_digits() {
    static CATALOG: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            "show = { $n }\n\
             number = { NUMBER($n) }\n\
             select = { NUMBER($n) ->\n    [one] one\n   *[other] { $n } others\n}\n",
        )],
    );

    let phrases = Phrases::from_catalog(&CATALOG);
    let show = |value: Value<'static>| phrases.msg("show", &Args::new().with("n", value));

    assert_eq!(show((1_i64 << 53).into()), "9007199254740992");
    assert_eq!(show(((1_i64 << 53) + 1).into()), "9007199254740993");
    assert_eq!(show((-(1_i64 << 53) - 1).into()), "-9007199254740993");
    assert_eq!(show((&u64::MAX).into()), u64::MAX.to_string());
    assert_eq!(show(i64::MIN.into()), i64::MIN.to_string());
    assert_eq!(show(usize::MAX.into()), usize::MAX.to_string());
    assert_eq!(show(u128::MAX.into()), u128::MAX.to_string());
    assert_eq!(show(i128::MIN.into()), i128::MIN.to_string());

    // `NUMBER()` takes them too, and rounds.
    let n = args!(n = (1_i64 << 53) + 1);
    assert_eq!(phrases.msg("number", &n), "9007199254740992");
    assert_eq!(phrases.msg("select", &n), "9007199254740993 others");
    assert_eq!(phrases.msg("select", &args!(n = 1_i64)), "one");
}

#[test]
fn a_message_and_a_term_share_a_name() {
    static TERM_FIRST: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            "-brand = Acme\nbrand = Our brand\nhi = Hi { -brand }\n",
        )],
    );
    static MESSAGE_FIRST: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            "brand = Our brand\n-brand = Acme\nhi = Hi { -brand }\n",
        )],
    );

    let warnings = Counter::default();

    with_warnings(&warnings, || {
        let phrases = |catalog| {
            Phrasebook::builder()
                .language(Lang::EN_US, "English")
                .catalog(catalog)
                .build()
                .phrases(Lang::EN_US)
        };

        let term_first = phrases(&TERM_FIRST);
        assert_eq!(&*term_first.text("hi"), "Hi Acme");
        assert_eq!(warnings.count(), 1);
        assert_eq!(term_first.try_text("brand"), None);

        let message_first = phrases(&MESSAGE_FIRST);
        assert_eq!(&*message_first.text("brand"), "Our brand");
        assert_eq!(warnings.count(), 2);
    });
}

#[test]
fn a_message_hides_a_term_of_a_library() {
    static BRANDED: Catalog = Catalog::new(
        "lib",
        &[Source::new(
            Lang::EN_US,
            "-lib-brand = Acme\nlib-name = Name\nlib-hi = Hi { -lib-brand }\n",
        )],
    )
    .with_prefix("lib-");
    static MESSAGE: Catalog = Catalog::new(
        "app",
        &[Source::new(Lang::EN_US, "lib-brand = Our brand\n")],
    );
    static TERM: Catalog =
        Catalog::new("app", &[Source::new(Lang::EN_US, "-lib-name = Our name\n")]);
    static OVERRIDE: Catalog =
        Catalog::new("app", &[Source::new(Lang::EN_US, "-lib-brand = Ours\n")]);

    for (app, hides) in [(&MESSAGE, true), (&TERM, true), (&OVERRIDE, false)] {
        // Logged even inside the library's prefix, where an override is not.
        let warnings = Counter::default();

        with_warnings(&warnings, || {
            Phrasebook::builder()
                .language(Lang::EN_US, "English")
                .catalog(app)
                .catalog(&BRANDED)
                .build()
                .phrases(Lang::EN_US)
                .try_text("nope");
        });

        assert_eq!(warnings.count(), usize::from(hides));
    }
}

#[test]
fn has_catalog() {
    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .catalog(&APP)
        .build();

    assert!(book.has_catalog(&APP));
    assert!(!book.has_catalog(&LIB));
}

#[test]
fn negotiates_scripts() {
    let book = |tags: &[Lang]| {
        Phrasebook::builder()
            .languages(tags.iter().map(|&lang| (lang, "")))
            .build()
    };

    let scripts = book(&[Lang::EN_US, lang!("zh-Hans"), lang!("zh-Hant")]);

    for (wanted, expected) in [
        ("zh", lang!("zh-Hans")),
        ("zh-CN", lang!("zh-Hans")),
        ("zh-TW", lang!("zh-Hant")),
        ("zh-HK", lang!("zh-Hant")),
        ("zh-Hant-HK", lang!("zh-Hant")),
        ("zh-Hans-HK", lang!("zh-Hans")),
    ] {
        assert_eq!(scripts.negotiate([wanted]), expected, "{wanted}");
    }

    // Declared by region, asked for by script.
    let regions = book(&[lang!("zh-CN"), lang!("zh-TW")]);
    assert_eq!(regions.negotiate(["zh-Hant-TW"]), lang!("zh-TW"));
    assert_eq!(regions.negotiate(["zh-Hant"]), lang!("zh-TW"));
    assert_eq!(regions.negotiate(["zh-Hans-SG"]), lang!("zh-CN"));

    // Another script of the language still comes before another language.
    let simplified = book(&[Lang::EN_US, lang!("zh-Hans")]);
    assert_eq!(simplified.negotiate(["zh-TW", "en"]), lang!("zh-Hans"));

    let serbian = book(&[lang!("sr-Latn"), lang!("sr")]);
    assert_eq!(serbian.negotiate(["sr-RS"]), lang!("sr"));
    assert_eq!(serbian.negotiate(["sr-Latn-RS"]), lang!("sr-Latn"));

    // A language without its script may be in the wanted one; another script
    // is not.
    let punjabi = book(&[Lang::EN_US, lang!("pa-Arab"), lang!("pa")]);
    assert_eq!(punjabi.negotiate(["pa-Guru-IN"]), lang!("pa"));
    assert_eq!(punjabi.negotiate(["pa-Arab-PK"]), lang!("pa-Arab"));
}

#[test]
fn negotiates_regions() {
    let book = Phrasebook::builder()
        .language(lang!("es-ES"), "Español")
        .language(lang!("es-419"), "Español (Latinoamérica)")
        .language(lang!("en-US"), "English")
        .language(lang!("en-GB"), "English (UK)")
        .build();

    for (wanted, expected) in [
        ("es", lang!("es-ES")),
        ("es-MX", lang!("es-419")),
        ("es-419", lang!("es-419")),
        ("es-GQ", lang!("es-ES")),
        ("en-Latn-GB", lang!("en-GB")),
        ("en-AU", lang!("en-US")),
    ] {
        assert_eq!(book.negotiate([wanted]), expected, "{wanted}");
    }
}

/// Fluent is given tags with a script or a numeric region as they are.
#[test]
fn plurals_with_scripts_and_areas() {
    const MESSAGES: &str = "n = { $n ->\n    [one] one\n   *[other] other\n}\n";

    static CATALOG: Catalog = Catalog::new(
        "plurals",
        &[
            Source::new(lang!("es-419"), MESSAGES),
            Source::new(lang!("zh-Hant"), MESSAGES),
            Source::new(lang!("sr-Latn"), MESSAGES),
        ],
    );

    let phrases = Phrases::from_catalog(&CATALOG);

    for (lang, one) in [
        (lang!("es-419"), "one"),
        (lang!("zh-Hant"), "other"),
        (lang!("sr-Latn"), "one"),
    ] {
        let phrases = phrases.with_lang(lang);
        assert_eq!(phrases.msg("n", &args!(n = 1)), one, "{lang}");
        assert_eq!(phrases.msg("n", &args!(n = 5)), "other", "{lang}");
    }
}

/// Any number an app passes is given a plural category, or none.
#[test]
fn selecting_on_extreme_numbers() {
    static CATALOG: Catalog = Catalog::new(
        "extremes",
        &[Source::new(
            Lang::EN_US,
            "n = { $n ->\n    [one] one\n   *[other] other\n}\n",
        )],
    );

    let phrases = Phrases::from_catalog(&CATALOG);

    for n in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        f64::MIN,
        f64::MIN_POSITIVE,
        f64::EPSILON,
        0.1 + 0.2,
        1e20,
    ] {
        assert_eq!(phrases.msg("n", &args!(n = n)), "other", "{n}");
    }

    assert_eq!(phrases.msg("n", &args!(n = u128::MAX)), "other");
    assert_eq!(phrases.msg("n", &args!(n = i128::MIN)), "other");
}

/// What a type is follows from its private fields, so a change to those must
/// not take these away unnoticed.
#[test]
fn auto_traits_and_variance() {
    const fn send_sync<T: Send + Sync + Unpin>() {}
    const fn send<T: Send + Unpin>() {}

    const {
        send_sync::<Lang>();
        send_sync::<Source>();
        send_sync::<Catalog>();
        send_sync::<Language>();
        send_sync::<Part<'_>>();
        send_sync::<ParseLangError>();
        send::<Args<'_>>();
        send::<Value<'_>>();
    }

    fn shorten<'a>(args: Args<'static>, value: Value<'static>) -> (Args<'a>, Value<'a>) {
        (args, value)
    }

    let _ = shorten(Args::new(), Value::from(1));
}
