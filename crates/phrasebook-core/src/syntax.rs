use fluent_syntax::ast;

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
