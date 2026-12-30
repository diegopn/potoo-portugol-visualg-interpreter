use crate::ast::*;
use crate::syntax::lexer::{Token, TokenKind as T, lex_for_editor};

/// Original text used to explain a selected statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorExpression {
    pub text: Option<String>,
    pub target: Option<String>,
    /// UTF-8 byte range of the first decimal integer literal in text, excluding its sign.
    pub integer_range: Option<std::ops::Range<usize>>,
}

fn integer_range(text: &str) -> Option<std::ops::Range<usize>> {
    lex_for_editor(text).into_iter().find_map(|token| {
        if !matches!(token.kind, T::Integer(_) | T::IntegerMinMagnitude) {
            return None;
        }
        text.get(token.range.clone())?.parse::<i64>().ok()?;
        Some(token.range)
    })
}

fn slice(source: &str, tokens: &[Token]) -> Option<String> {
    let first = tokens.iter().find(|t| !matches!(t.kind, T::Newline))?;
    let last = tokens.iter().rfind(|t| !matches!(t.kind, T::Newline))?;
    let text = source.get(first.range.start..last.range.end)?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn enclosed(source: &str, tokens: &[Token]) -> Option<String> {
    let open = tokens
        .iter()
        .position(|t| matches!(t.kind, T::Symbol('(')))?;
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.kind {
            T::Symbol('(') => depth += 1,
            T::Symbol(')') => {
                depth -= 1;
                if depth == 0 {
                    return slice(source, &tokens[open + 1..i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn line_tokens(tokens: &[Token], line: usize, column: usize) -> Option<&[Token]> {
    let start = tokens
        .iter()
        .position(|t| (t.line, t.column) == (line, column))?;
    let end = tokens[start..]
        .iter()
        .position(|t| matches!(t.kind, T::Newline | T::Eof))
        .map_or(tokens.len(), |offset| start + offset);
    Some(&tokens[start..end])
}

fn before_keyword(source: &str, tokens: &[Token], keyword: &str) -> Option<String> {
    let end = tokens
        .iter()
        .position(|t| matches!(&t.kind, T::Identifier(name) if name == keyword))?;
    slice(source, &tokens[1..end])
}

/// Returns original text for a statement starting at a one-based position.
/// Invalid programs and unsupported constructs return None.
pub fn editor_expression(source: &str, line: usize, column: usize) -> Option<EditorExpression> {
    let program = crate::parse(source).ok()?;
    let mut statements: Vec<_> = program.statements.iter().collect();
    for routine in &program.routines {
        statements.extend(&routine.body);
    }
    while let Some(statement) = statements.pop() {
        if (statement.line, statement.column) == (line, column) {
            let tokens = lex_for_editor(source);
            let selected = line_tokens(&tokens, line, column)?;
            let mut result = EditorExpression::default();
            match &statement.kind {
                StatementKind::If { .. } => result.text = before_keyword(source, selected, "entao"),
                StatementKind::While { .. } => {
                    result.text = before_keyword(source, selected, "faca")
                }
                StatementKind::Repeat {
                    condition: Some(condition),
                    ..
                } => {
                    let start = tokens.iter().position(|t| {
                        t.line == condition.line
                            && matches!(&t.kind, T::Identifier(name) if name == "ate")
                    })?;
                    let end = tokens[start..]
                        .iter()
                        .position(|t| matches!(t.kind, T::Newline | T::Eof))?
                        + start;
                    result.text = slice(source, &tokens[start + 1..end]);
                }
                StatementKind::Read(_) => result.target = enclosed(source, selected),
                StatementKind::Write { .. } => result.text = enclosed(source, selected),
                StatementKind::Return(Some(_)) => result.text = slice(source, selected.get(1..)?),
                StatementKind::Expression(Expression {
                    kind: ExpressionKind::Assign { .. },
                    ..
                }) => {
                    let mut depth = 0usize;
                    let mut operator = None;
                    for (index, token) in selected.iter().enumerate() {
                        match &token.kind {
                            T::Symbol('(' | '[') => depth += 1,
                            T::Symbol(')' | ']') => depth = depth.checked_sub(1)?,
                            T::Operator(op) if depth == 0 && op == "<-" => {
                                operator = Some(index);
                                break;
                            }
                            _ => {}
                        }
                    }
                    let index = operator?;
                    result.target = slice(source, &selected[..index]);
                    result.text = slice(source, &selected[index + 1..]);
                }
                StatementKind::Expression(Expression {
                    kind: ExpressionKind::Call { name, .. },
                    ..
                }) if name == "leia" => result.target = enclosed(source, selected),
                StatementKind::Expression(Expression {
                    kind: ExpressionKind::Call { name, .. },
                    ..
                }) if name == "escreva" || name == "escreval" => {
                    result.text = enclosed(source, selected)
                }
                _ => return None,
            }
            result.integer_range = result.text.as_deref().and_then(integer_range);
            return Some(result);
        }
        match &statement.kind {
            StatementKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                statements.extend(then_branch);
                statements.extend(else_branch);
            }
            StatementKind::While { body, .. }
            | StatementKind::Repeat { body, .. }
            | StatementKind::For { body, .. } => statements.extend(body),
            StatementKind::Choice { cases, default, .. } => {
                for case in cases {
                    statements.extend(&case.body);
                }
                statements.extend(default);
            }
            _ => {}
        }
    }
    None
}
