use crate::{Catalog, Lang, Phrasebook, Source, check};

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
    // An app naming its languages by koine, unknown ones by a placeholder.
    let mut builder = Phrasebook::builder();

    for lang in [SV_SE, Lang::new("fil"), Lang::new("xx-YY")] {
        builder = builder.language(lang, name(lang).unwrap_or("?"));
    }

    let book = builder.build();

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
            Vec::from_iter(expected)
        );
    }
}
