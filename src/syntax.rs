//! Reading a catalog's Fluent source for `check`, as phrasebook-core does
//! when it builds a bundle. Its own functions for this are private: they name
//! fluent's types, which would tie its API to fluent's version.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use core::fmt;

use fluent_bundle::{FluentBundle, FluentResource};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

use crate::{Catalog, Lang, Source};

type Pattern<'a> = ast::Pattern<&'a str>;
type Expression<'a> = ast::Expression<&'a str>;
type Inline<'a> = ast::InlineExpression<&'a str>;

/// Calls `visit` with every inline expression in `pattern`, in every variant
/// and at any depth, and whether it is what a variant is selected by.
///
/// Named arguments are left out, as the syntax allows only literals there.
pub(crate) fn walk<'a>(pattern: &'a Pattern<'a>, visit: &mut dyn FnMut(&'a Inline<'a>, bool)) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            walk_expression(expression, visit);
        }
    }
}

fn walk_expression<'a>(
    expression: &'a Expression<'a>,
    visit: &mut dyn FnMut(&'a Inline<'a>, bool),
) {
    match expression {
        ast::Expression::Select { selector, variants } => {
            walk_inline(selector, true, visit);

            for variant in variants {
                walk(&variant.value, visit);
            }
        }
        ast::Expression::Inline(inline) => walk_inline(inline, false, visit),
    }
}

fn walk_inline<'a>(
    inline: &'a Inline<'a>,
    is_selector: bool,
    visit: &mut dyn FnMut(&'a Inline<'a>, bool),
) {
    visit(inline, is_selector);

    let arguments = match inline {
        ast::InlineExpression::FunctionReference { arguments, .. } => Some(arguments),
        ast::InlineExpression::TermReference { arguments, .. } => arguments.as_ref(),
        ast::InlineExpression::Placeable { expression } => {
            walk_expression(expression, visit);
            None
        }
        _ => None,
    };

    for argument in arguments.iter().flat_map(|a| &a.positional) {
        walk_inline(argument, false, visit);
    }
}

/// The only function in a bundle.
pub(crate) const NUMBER: &str = "NUMBER";

/// Whether `id` (a message id, or a term id without its leading `-`) is
/// inside `catalog`'s prefix.
pub(crate) fn owns(catalog: &Catalog, id: &str) -> bool {
    catalog.prefix().is_none_or(|prefix| id.starts_with(prefix))
}

/// A new empty bundle for `lang` with the built-in functions.
pub(crate) fn new_bundle<R>(lang: Lang) -> FluentBundle<R> {
    let langid = lang
        .to_string()
        .parse::<LanguageIdentifier>()
        .unwrap_or_default();

    let mut bundle = FluentBundle::new(vec![langid]);
    bundle.set_use_isolating(false);
    // Only fails if a function is already defined, and the bundle is new.
    let _ = bundle.add_builtins();
    bundle
}

/// Parse `source`, keeping whatever parsed and reporting each syntax error
/// with its 1-based line.
pub(crate) fn parse(
    source: &Source,
    mut report: impl FnMut(usize, &dyn fmt::Display),
) -> FluentResource {
    match FluentResource::try_new(source.ftl().to_owned()) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            for error in errors {
                let line = line_of(source.ftl(), error.pos.start);
                report(line, &error);
            }

            resource
        }
    }
}

fn line_of(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|&b| b == b'\n').count() + 1
}

/// The key of an entry (a term keeps its leading `-`) and its name.
pub(crate) fn entry_id<'s>(entry: &ast::Entry<&'s str>) -> Option<(String, &'s str)> {
    match entry {
        ast::Entry::Message(m) => Some((m.id.name.to_owned(), m.id.name)),
        ast::Entry::Term(t) => Some((format!("-{}", t.id.name), t.id.name)),
        _ => None,
    }
}
