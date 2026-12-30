/// A direct boolean literal used as a decision condition.
/// Positions are one-based character positions of the literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantCondition {
    pub value: bool,
    pub line: usize,
    pub column: usize,
}

use crate::ast::*;

/// Returns direct boolean conditions in decisions in a complete program.
pub fn constant_conditions(source: &str) -> Vec<ConstantCondition> {
    let Ok(program) = crate::parse(source) else {
        return Vec::new();
    };
    let mut statements: Vec<_> = program.statements.iter().collect();
    for routine in &program.routines {
        statements.extend(&routine.body);
    }
    let mut output = Vec::new();
    while let Some(statement) = statements.pop() {
        match &statement.kind {
            StatementKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                if let ExpressionKind::Logical(value) = condition.kind {
                    output.push(ConstantCondition {
                        value,
                        line: condition.line,
                        column: condition.column,
                    });
                }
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
    output.sort_by_key(|item| (item.line, item.column));
    output
}
