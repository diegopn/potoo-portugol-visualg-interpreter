use std::collections::HashMap;

/// A statically known index outside the bounds of a declared array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantIndexViolation {
    pub name: String,
    pub index: i64,
    pub lower_bound: i64,
    pub upper_bound: i64,
    pub line: usize,
    pub column: usize,
}

// The public result has no scope information. Ambiguous names are omitted.
type Bounds = HashMap<String, Option<Vec<(i64, i64)>>>;

fn declare(bounds: &mut Bounds, name: &str, dimensions: Option<Vec<(i64, i64)>>) {
    bounds
        .entry(name.to_lowercase())
        .and_modify(|entry| *entry = None)
        .or_insert(dimensions);
}

fn check(
    bounds: &Bounds,
    name: &str,
    indices: &[i64],
    line: usize,
    column: usize,
    output: &mut Vec<ConstantIndexViolation>,
) {
    let Some(Some(dimensions)) = bounds.get(&name.to_lowercase()) else {
        return;
    };
    for (&index, &(lower_bound, upper_bound)) in indices.iter().zip(dimensions) {
        if !(lower_bound..=upper_bound).contains(&index) {
            output.push(ConstantIndexViolation {
                name: name.to_owned(),
                index,
                lower_bound,
                upper_bound,
                line,
                column,
            });
        }
    }
}

use crate::ast::*;

fn integer(expression: &Expression) -> Option<i64> {
    match &expression.kind {
        ExpressionKind::Integer(value) => Some(*value),
        ExpressionKind::Unary { operator, operand } if operator == "-" => {
            integer(operand)?.checked_neg()
        }
        ExpressionKind::Unary { operator, operand } if operator == "+" => integer(operand),
        _ => None,
    }
}

/// Reports only literal indices against unambiguous declarations in a complete program.
/// Expressions and names are taken from the parser. Invalid programs return no findings.
pub fn constant_index_violations(source: &str) -> Vec<ConstantIndexViolation> {
    let Ok(program) = crate::parse(source) else {
        return Vec::new();
    };
    // AST names are normalized for case-insensitive lookup. Keep the spelling
    // of each use for diagnostics and editor presentation.
    let spellings: HashMap<_, _> = crate::syntax::lexer::scan(source)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|token| match token.kind {
            crate::syntax::lexer::TokenKind::Identifier(_) => source
                .get(token.range)
                .map(|name| ((token.line, token.column), name)),
            _ => None,
        })
        .collect();
    let mut bounds = Bounds::new();
    let mut add = |name: &str, dims: &[ArrayDimension]| {
        declare(
            &mut bounds,
            name,
            Some(dims.iter().map(|d| (d.lower, d.upper)).collect()),
        );
    };
    for variable in &program.globals {
        add(&variable.name, &variable.dimensions);
    }
    for routine in &program.routines {
        for parameter in &routine.parameters {
            add(&parameter.name, &parameter.bounds);
        }
        for variable in &routine.locals {
            add(&variable.name, &variable.dimensions);
        }
    }

    let mut statements: Vec<_> = program.statements.iter().collect();
    for routine in &program.routines {
        statements.extend(&routine.body);
    }
    let mut expressions = Vec::new();
    while let Some(statement) = statements.pop() {
        match &statement.kind {
            StatementKind::Write { values, .. } => {
                for value in values {
                    expressions.push(&value.expression);
                    expressions.extend(value.width.iter());
                    expressions.extend(value.precision.iter());
                }
            }
            StatementKind::Read(values) => expressions.extend(values),
            StatementKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                expressions.push(condition);
                statements.extend(then_branch);
                statements.extend(else_branch);
            }
            StatementKind::Choice {
                expression,
                cases,
                default,
            } => {
                expressions.push(expression);
                for case in cases {
                    expressions.extend(&case.values);
                    statements.extend(&case.body);
                }
                statements.extend(default);
            }
            StatementKind::While { condition, body } => {
                expressions.push(condition);
                statements.extend(body);
            }
            StatementKind::Repeat { body, condition } => {
                expressions.extend(condition.iter());
                statements.extend(body);
            }
            StatementKind::For {
                start,
                end,
                step,
                body,
                ..
            } => {
                expressions.extend([start, end]);
                expressions.extend(step.iter());
                statements.extend(body);
            }
            StatementKind::Debug(expression) | StatementKind::Expression(expression) => {
                expressions.push(expression)
            }
            StatementKind::Return(expression) => expressions.extend(expression.iter()),
            _ => {}
        }
    }
    let mut output = Vec::new();
    while let Some(expression) = expressions.pop() {
        match &expression.kind {
            ExpressionKind::Index { name, indexes } => {
                if let Some(indices) = indexes.iter().map(integer).collect::<Option<Vec<_>>>() {
                    check(
                        &bounds,
                        name,
                        &indices,
                        expression.line,
                        expression.column,
                        &mut output,
                    );
                }
                expressions.extend(indexes);
            }
            ExpressionKind::Unary { operand, .. } => expressions.push(operand),
            ExpressionKind::Binary { left, right, .. } => {
                expressions.extend([left.as_ref(), right.as_ref()])
            }
            ExpressionKind::Assign { target, value } => {
                expressions.extend([target.as_ref(), value.as_ref()])
            }
            ExpressionKind::Call { arguments, .. } => expressions.extend(arguments),
            _ => {}
        }
    }
    for item in &mut output {
        if let Some(name) = spellings.get(&(item.line, item.column)) {
            item.name = (*name).to_owned();
        }
    }
    output.sort_by_key(|item| (item.line, item.column));
    output
}
