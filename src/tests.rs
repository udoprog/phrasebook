use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Once};

use tracing::{Event, Level, Metadata, Subscriber, span};

use crate::{Args, Catalog, Lang, Phrasebook, Phrases, Source, Value, args, check};

const SV_SE: Lang = Lang::new("sv-SE");
const DE_DE: Lang = Lang::new("de-DE");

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
struct Counter(Arc<AtomicUsize>);

impl Counter {
    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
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

    struct Reset(Option<(Level, Arc<AtomicUsize>)>);

    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.with(|active| {
                *active.borrow_mut() = self.0.take();
            });
        }
    }

    let prev = ACTIVE.with(|active| active.borrow_mut().replace((level, counter.0.clone())));
    let _reset = Reset(prev);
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
    assert!(std::rc::Rc::ptr_eq(&a, &b));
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
    a.set("name", std::rc::Rc::<str>::from("Ada"));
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
    assert!(book.phrases(SV_SE) != other.phrases(SV_SE));
    assert!(book.phrases(SV_SE).with_lang(Lang::EN_US) == book.phrases(Lang::EN_US));
    assert!(book == book.clone());
    assert!(book != other);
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
fn check_catalog() {
    check::catalog(&APP).unwrap();
    check::catalog(&LIB).unwrap();

    static BAD: Catalog = Catalog::new(
        "bad",
        &[
            Source::new(
                Lang::EN_US,
                "bad-a = A\nbad-a = Again\nb = B\nbad-c = { $x } { missing-ref }\n!junk\n-bad-term = T\n-term = T\n",
            ),
            Source::new(Lang::EN_US, "bad-a = A\n"),
        ],
    )
    .with_prefix("bad-");

    let problems = check::catalog(&BAD).unwrap_err();
    let messages = problems.iter().map(|p| p.message()).collect::<Vec<_>>();

    assert_eq!(
        messages,
        [
            "syntax error on line 5: Expected one of \"a-zA-Z\"",
            "`bad-a` is defined twice",
            "`b` does not start with the catalog's prefix `bad-`",
            "`-term` does not start with the catalog's prefix `bad-`",
            "`bad-c` does not format: Resolver error: Unknown message: missing-ref",
            "a second source for this language, which is ignored",
        ],
        "{problems}"
    );

    assert!(problems.iter().all(|p| p.catalog() == "bad"));
    assert!(problems.iter().all(|p| p.lang() == Lang::EN_US));
}

#[test]
fn check_parity_and_ids() {
    assert_eq!(check::ids(&APP, SV_SE), ["hello", "greeting", "items"]);
    assert!(check::ids(&APP, Lang::new("fr")).is_empty());

    let problems = check::parity(&APP, SV_SE).unwrap_err();
    let messages = problems.iter().map(|p| p.message()).collect::<Vec<_>>();
    assert_eq!(
        messages,
        [
            "`only-english` is missing (defined in en-US)",
            "`nested` is missing (defined in en-US)",
            "`code` is missing (defined in en-US)",
            "`mixed` is missing (defined in en-US)",
            "`lib-sign-in` is missing (defined in en-US)",
        ]
    );

    let problems = check::parity(&APP, DE_DE).unwrap_err();
    assert_eq!(
        problems.iter().map(|p| p.message()).collect::<Vec<_>>(),
        [
            "`greeting` is missing (defined in en-US)",
            "`only-english` is missing (defined in en-US)",
            "`items` is missing (defined in en-US)",
            "`nested` is missing (defined in en-US)",
            "`code` is missing (defined in en-US)",
            "`mixed` is missing (defined in en-US)",
            "`lib-sign-in` is missing (defined in en-US)",
        ]
    );

    static EXTRA: Catalog = Catalog::new(
        "extra",
        &[
            Source::new(Lang::EN_US, "a = A\n"),
            Source::new(SV_SE, "a = A\nb = B\n"),
        ],
    );

    let problems = check::parity(&EXTRA, SV_SE).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "extra sv-SE: `b` is not defined in en-US"
    );

    assert!(check::parity(&LIB, Lang::new("fr")).is_err());
}

#[test]
fn check_parity_with_libraries() {
    // The app translates one of the library's messages, misspells another,
    // and has a stray id of its own.
    static TRANSLATING: Catalog = Catalog::new(
        "app",
        &[
            Source::new(Lang::EN_US, "a = A\nb = B\n"),
            Source::new(
                SV_SE,
                "a = A\nlib-sign-in = Logga in\nlib-sign-up = Registrera\nc = C\n",
            ),
        ],
    );

    // Without libraries, parity reports every id English lacks, and
    // parity_with with none says the same.
    let problems = check::parity(&TRANSLATING, SV_SE).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "\
app sv-SE: `b` is missing (defined in en-US)
app sv-SE: `lib-sign-in` is not defined in en-US
app sv-SE: `lib-sign-up` is not defined in en-US
app sv-SE: `c` is not defined in en-US"
    );
    assert_eq!(
        check::parity_with(&TRANSLATING, SV_SE, &[]).unwrap_err(),
        problems
    );

    // With the library, its id is accepted; an unknown id under its prefix
    // and the stray id are still reported, and the library's other ids are
    // not required.
    let problems = check::parity_with(&TRANSLATING, SV_SE, &[&LIB]).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "\
app sv-SE: `b` is missing (defined in en-US)
app sv-SE: `lib-sign-up` is defined neither in en-US nor in any given library
app sv-SE: `c` is defined neither in en-US nor in any given library"
    );

    // Only a library's default language counts: an id the library defines
    // in Swedish alone is not accepted.
    static PARTIAL: Catalog = Catalog::new(
        "lib",
        &[
            Source::new(Lang::EN_US, "lib-sign-in = Sign in\n"),
            Source::new(SV_SE, "lib-sign-in = Logga in\nlib-sign-up = Registrera\n"),
        ],
    )
    .with_prefix("lib-");

    let problems = check::parity_with(&TRANSLATING, SV_SE, &[&PARTIAL]).unwrap_err();
    assert_eq!(
        problems,
        check::parity_with(&TRANSLATING, SV_SE, &[&LIB]).unwrap_err()
    );

    // Missing ids are reported as before.
    let problems = check::parity_with(&APP, SV_SE, &[&LIB]).unwrap_err();
    assert_eq!(problems, check::parity(&APP, SV_SE).unwrap_err());
}

#[test]
fn msg_around() {
    static AROUND: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            "twice = { $user } and { $user } again\nlast = Hello { $user }\n",
        )],
    );

    for isolating in [false, true] {
        let book = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .catalog(&AROUND)
            .use_isolating(isolating)
            .build();
        let phrases = book.phrases(Lang::EN_US);

        // A value given for the argument is ignored; later uses are dropped.
        let around = phrases.msg_around("twice", &Args::new().with("user", "Ada"), "user");
        assert_eq!(around.before, "");
        assert_eq!(around.after.as_deref(), Some(" and  again"), "{isolating}");

        let around = phrases.msg_around("last", &Args::new(), "user");
        assert_eq!(around.before, "Hello ");
        assert_eq!(around.after.as_deref(), Some(""));

        // A missing message is its id, without the argument.
        let around = phrases.msg_around("missing", &Args::new(), "user");
        assert_eq!(around.before, "missing");
        assert_eq!(around.after, None);
    }
}

#[test]
fn check_all() {
    // One report: the catalog's own problems, then parity in each other
    // language, once per language even with a second source for it.
    static ALL: Catalog = Catalog::new(
        "app",
        &[
            Source::new(Lang::EN_US, "a = A\nb = B\nb = Again\n"),
            Source::new(SV_SE, "a = A\nlib-sign-in = Logga in\n"),
            Source::new(DE_DE, "a = A\nb = B\nc = C\n"),
            Source::new(SV_SE, "a = A\n"),
        ],
    );

    let problems = check::all(&ALL, &[&LIB]).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "\
app en-US: `b` is defined twice
app sv-SE: a second source for this language, which is ignored
app sv-SE: `b` is missing (defined in en-US)
app de-DE: `c` is defined neither in en-US nor in any given library"
    );

    assert_eq!(check::all_ids(&ALL), ["a", "b", "lib-sign-in", "c"]);
}

fn messages(result: Result<(), check::Problems>) -> Vec<String> {
    match result {
        Ok(()) => Vec::new(),
        Err(problems) => problems.iter().map(|p| p.to_string()).collect(),
    }
}

#[test]
fn check_references_in_every_variant() {
    static BROKEN: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            r#"
items = { $count ->
    [one] One
   *[other] { $count } { -brnad } { missing } { missing } { NOPE() }
}
kind = { $kind ->
    [a] { items.title }
   *[other] { -brand.nope ->
        [x] X
       *[other] Other
    }
}
selector = { NOPE($count) ->
    [one] One
   *[other] Many
}
nested = { NUMBER($count) ->
    [one] { $kind ->
        [a] { valueless }
       *[other] B
    }
   *[other] C
}
valueless =
    .title = Title { -gone }
-brand = Acme { gone }
    .gender = { $x ->
        [a] { lost }
       *[other] b
    }
uses-items = { items }
"#,
        )],
    );

    assert_eq!(
        messages(check::catalog(&BROKEN)),
        [
            "app en-US: `items` does not format: Resolver error: Unknown term: -brnad",
            "app en-US: `items` does not format: Resolver error: Unknown message: missing",
            "app en-US: `items` does not format: Resolver error: Unknown function: NOPE()",
            "app en-US: `kind` does not format: Resolver error: Unknown attribute: items.title",
            "app en-US: `kind` does not format: Resolver error: Unknown attribute: -brand.nope",
            "app en-US: `selector` does not format: Resolver error: Unknown function: NOPE()",
            "app en-US: `nested` does not format: Resolver error: No value: valueless",
            "app en-US: `valueless.title` does not format: Resolver error: Unknown term: -gone",
            "app en-US: `-brand` does not format: Resolver error: Unknown message: gone",
            "app en-US: `-brand.gender` does not format: Resolver error: Unknown message: lost",
        ]
    );
}

#[test]
fn check_cycles() {
    static CYCLES: Catalog = Catalog::new(
        "app",
        &[Source::new(
            Lang::EN_US,
            r#"
a = { $x ->
    [one] One
   *[other] { b }
}
b = { -c }
-c = { a }
into-the-cycle = { a }
own-attribute = { own-attribute.title }
    .title = Title
twice = { own-attribute } { own-attribute }
"#,
        )],
    );

    let cyclic = "does not format: Resolver error: Cyclical dependency detected";

    assert_eq!(
        messages(check::catalog(&CYCLES)),
        ["a", "b", "-c"].map(|id| format!("app en-US: `{id}` {cyclic}"))
    );
}

#[test]
fn check_formats_with_placeholders() {
    // More placeables than fluent formats in one message, which only
    // formatting it finds.
    let source = format!("many ={}\n", " { $x }".repeat(101));
    let source: &'static str = Box::leak(source.into_boxed_str());
    let sources: &'static [Source] = Box::leak(Box::new([Source::new(Lang::EN_US, source)]));

    assert_eq!(
        messages(check::catalog(&Catalog::new("app", sources))),
        ["app en-US: `many` does not format: Resolver error: Too many placeables"]
    );
}

#[test]
fn check_variables_of_a_translation() {
    static NAMES: Catalog = Catalog::new(
        "app",
        &[
            Source::new(
                Lang::EN_US,
                r#"
hi = Hello { $name }
drops = { $count } of { $limit }
refers = { greeting }
greeting = Hello { $name }
plain = Plain
selects = { $count } items
broken = { missing }
"#,
            ),
            Source::new(
                SV_SE,
                r#"
hi = Hej { $namn }
drops = { $count }
refers = Hej { $name }
greeting = Hej { $name }
plain = { greeting }
selects = { $antal ->
    [one] En
   *[other] { $count }
}
broken = { $anything }
"#,
            ),
        ],
    );

    assert_eq!(
        messages(check::parity(&NAMES, SV_SE)),
        [
            "app sv-SE: `hi` uses `$namn`, which the message it translates does not",
            "app sv-SE: `plain` uses `$name`, which the message it translates does not",
            "app sv-SE: `selects` uses `$antal`, which the message it translates does not",
        ]
    );

    // A library's message is compared to the library's, also when the app
    // overrides it with fewer variables in its default language.
    static TRANSLATING: Catalog = Catalog::new(
        "app",
        &[
            Source::new(Lang::EN_US, "lib-delete = Delete\n"),
            Source::new(SV_SE, "lib-delete = Ta bort { $name }\n"),
            Source::new(DE_DE, "lib-delete = { $nam } löschen\n"),
        ],
    );

    assert_eq!(
        messages(check::all(&TRANSLATING, &[&LIB])),
        ["app de-DE: `lib-delete` uses `$nam`, which the message it translates does not"]
    );
}

#[test]
fn check_messages_without_a_value() {
    static ATTRIBUTES: Catalog = Catalog::new(
        "app",
        &[
            Source::new(Lang::EN_US, "hi = Hello\nmenu =\n    .title = Menu\n"),
            Source::new(
                SV_SE,
                "hi =\n    .title = Hej\nmenu =\n    .title = Meny\nlib-sign-in =\n    .title = Logga in\n",
            ),
        ],
    );

    assert_eq!(
        messages(check::all(&ATTRIBUTES, &[&LIB])),
        [
            "app sv-SE: `hi` has no value, which the message it translates has",
            "app sv-SE: `lib-sign-in` has no value, which the message it translates has",
        ]
    );

    // Not translated, as far as a lookup goes.
    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&ATTRIBUTES)
        .catalog(&LIB)
        .build();
    let sv = book.phrases(SV_SE);
    assert_eq!(&*sv.text("hi"), "Hello");
    assert_eq!(&*sv.text("lib-sign-in"), "Sign in");

    assert_eq!(
        messages(check::coverage(&ATTRIBUTES, SV_SE, ["hi"], &[&LIB])),
        [
            "app sv-SE: `hi` is asked for but has no value",
            "app sv-SE: `menu` is defined but never asked for",
        ]
    );
    assert_eq!(
        messages(check::defines(
            &ATTRIBUTES,
            SV_SE,
            ["lib-sign-in", "lib-delete"],
            &[&LIB]
        )),
        ["app sv-SE: `lib-sign-in` is asked for but has no value"]
    );
}

#[test]
fn check_references_to_libraries() {
    static BRANDED: Catalog = Catalog::new(
        "lib",
        &[
            Source::new(
                Lang::EN_US,
                "-lib-brand = Acme\nlib-hi = Welcome to { -lib-brand }\nlib-name = Hi { $name }\n",
            ),
            Source::new(
                SV_SE,
                "-lib-brand = Acme\nlib-hi = Hej\nlib-name = Hej { $name }\n",
            ),
        ],
    )
    .with_prefix("lib-");

    static APP: Catalog = Catalog::new(
        "app",
        &[
            Source::new(Lang::EN_US, "t = T { lib-name }\n"),
            Source::new(SV_SE, "t = T { $name }\nlib-hi = Till { -lib-brand }\n"),
            // The library has no German, so its term is not in that bundle.
            Source::new(DE_DE, "t = T\nlib-hi = Zu { -lib-brand }\n"),
        ],
    );

    let german = "app de-DE: `lib-hi` does not format: Resolver error: Unknown term: -lib-brand";

    assert_eq!(messages(check::all(&APP, &[&BRANDED])), [german]);
    assert_eq!(
        messages(check::catalog(&APP)),
        [
            "app en-US: `t` does not format: Resolver error: Unknown message: lib-name",
            "app sv-SE: `lib-hi` does not format: Resolver error: Unknown term: -lib-brand",
            german,
        ]
    );

    let book = Phrasebook::builder()
        .language(Lang::EN_US, "English")
        .language(SV_SE, "Svenska")
        .catalog(&APP)
        .catalog(&BRANDED)
        .build();
    assert_eq!(&*book.phrases(SV_SE).text("lib-hi"), "Till Acme");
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

    let shared = "as a message and a term cannot share a name";

    assert_eq!(
        messages(check::catalog(&TERM_FIRST)),
        [format!(
            "app en-US: `brand` is hidden by `-brand`, {shared}"
        )]
    );
    assert_eq!(
        messages(check::catalog(&MESSAGE_FIRST)),
        [
            format!("app en-US: `-brand` is hidden by `brand`, {shared}"),
            "app en-US: `hi` does not format: Resolver error: Unknown term: -brand".to_owned(),
        ]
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

    let shared = "as a message and a term cannot share a name";

    for (app, expected) in [
        (
            &MESSAGE,
            Some(format!(
                "app en-US: `lib-brand` hides a library's `-lib-brand`, {shared}"
            )),
        ),
        (
            &TERM,
            Some(format!(
                "app en-US: `-lib-name` hides a library's `lib-name`, {shared}"
            )),
        ),
        (&OVERRIDE, None),
    ] {
        check::catalog(app).unwrap();
        assert_eq!(
            messages(check::all(app, &[&BRANDED])),
            Vec::from_iter(expected.clone())
        );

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

        assert_eq!(warnings.count(), usize::from(expected.is_some()));
    }
}

#[test]
fn check_coverage() {
    // Asked twice, asked and missing, defined only by the library, and
    // an app translation of a library id that nobody asks for.
    let asked = ["hello", "hello", "nowhere", "lib-sign-in"];
    let problems = check::coverage(&APP, SV_SE, asked, &[&LIB]).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "\
app sv-SE: `nowhere` is asked for but not defined
app sv-SE: `greeting` is defined but never asked for
app sv-SE: `items` is defined but never asked for"
    );

    let all = check::ids(&APP, SV_SE);
    check::coverage(&APP, SV_SE, all.iter().map(String::as_str), &[]).unwrap();

    let problems = check::coverage(&APP, Lang::new("fr"), [], &[]).unwrap_err();
    assert_eq!(problems.to_string(), "app fr: no source for this language");

    check::defines(&APP, SV_SE, ["hello", "lib-sign-in"], &[&LIB]).unwrap();
    let problems = check::defines(&APP, SV_SE, ["hello", "lib-sign-in"], &[]).unwrap_err();
    assert_eq!(
        problems.to_string(),
        "app sv-SE: `lib-sign-in` is asked for but not defined"
    );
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

// Once per language, also with both features on.
#[cfg(any(feature = "koine03", feature = "koine05"))]
#[test]
fn koine_warns_about_unknown_languages() {
    let warnings = Counter::default();

    with_warnings(&warnings, || {
        let _ = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .language(Lang::new("sv"), "Svenska")
            .language(Lang::new("fil-PH"), "Filipino")
            .build();
    });

    assert_eq!(warnings.count(), 0);

    with_warnings(&warnings, || {
        let _ = Phrasebook::builder()
            .language(Lang::EN_US, "English")
            .language(Lang::new("xx"), "Unknown")
            .language(Lang::new("sv-JP"), "Svenska")
            .language(Lang::new("en-ZZ"), "English")
            .build();
    });

    assert_eq!(warnings.count(), 3);
}

#[cfg(feature = "koine03")]
#[test]
fn koine03_names() {
    koine_names(crate::koine03::name);
}

#[cfg(feature = "koine05")]
#[test]
fn koine05_names() {
    koine_names(crate::koine05::name);
}

#[cfg(any(feature = "koine03", feature = "koine05"))]
fn koine_names(name: fn(Lang) -> Option<&'static str>) {
    let warnings = Counter::default();

    // An app naming its languages by koine, unknown ones by a placeholder.
    let book = with_warnings(&warnings, || {
        let mut builder = Phrasebook::builder();

        for lang in [SV_SE, Lang::new("fil"), Lang::new("xx-YY")] {
            builder = builder.language(lang, name(lang).unwrap_or("?"));
        }

        builder.build()
    });

    let names = book
        .languages()
        .iter()
        .map(|l| (l.lang(), l.name()))
        .collect::<Vec<_>>();

    assert_eq!(
        names,
        [
            (SV_SE, "Swedish"),
            (Lang::new("fil"), "Filipino"),
            (Lang::new("xx-YY"), "?"),
        ]
    );
    assert_eq!(book.fallback(), SV_SE);
    assert_eq!(warnings.count(), 1);
}
