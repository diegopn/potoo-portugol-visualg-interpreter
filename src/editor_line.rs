use crate::ast::*;

/// Structural information for a source line. Locations are one-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorConstruct {
    Program,
    Function,
    Procedure,
    VariableDeclaration,
    Assignment,
    Call,
    MethodCall,
    Import,
    Input,
    Output,
    Decision,
    Loop,
    Return,
    Unrecognized,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCall {
    pub receiver: Option<String>,
    pub member: String,
    pub arguments: Vec<String>,
    pub library: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorDimension {
    pub lower_bound: Option<i64>,
    pub upper_bound: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSymbol {
    pub name: String,
    pub type_name: String,
    pub is_constant: bool,
    pub by_reference: bool,
    pub dimensions: Vec<EditorDimension>,
    pub initializer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorLineAnalysis {
    pub line: usize,
    pub column: usize,
    pub construct: EditorConstruct,
    pub name: Option<String>,
    pub return_type: Option<String>,
    pub parameters: Vec<EditorSymbol>,
    pub variables: Vec<EditorSymbol>,
    pub call: Option<EditorCall>,
}

/// Inspects a line of an already parsed program, including nested statements.
pub fn editor_line(
    program: &Program,
    source: &str,
    line: usize,
) -> Option<EditorLineAnalysis> {
    if source.lines().nth(line.saturating_sub(1)).is_some_and(|row| row.trim_start().to_lowercase().starts_with("algoritmo"))
        && let Some(token) = crate::syntax::lexer::lex_for_editor(source).iter().find(|token| {
            token.line == line && matches!(&token.kind, crate::syntax::lexer::TokenKind::Identifier(word) if word == "algoritmo")
        }) {
        return Some(EditorLineAnalysis {
            line, column: token.column, construct: EditorConstruct::Program, name: None,
            return_type: None, parameters: Vec::new(), variables: Vec::new(), call: None,
        });
    }

    if let Some(routine) = program.routines.iter().find(|routine| routine.line == line) {
        return Some(analyze_routine(routine));
    }

    if let Some(variable) = program
        .globals
        .iter()
        .find(|variable| variable.line == line)
    {
        let variables = program
            .globals
            .iter()
            .filter(|candidate| candidate.line == line)
            .map(source_variable)
            .collect();
        return Some(EditorLineAnalysis {
            line,
            column: variable.column,
            construct: EditorConstruct::VariableDeclaration,
            name: None,
            return_type: None,
            parameters: Vec::new(),
            variables,
            call: None,
        });
    }

    for routine in &program.routines {
        if let Some(variable) = routine.locals.iter().find(|variable| variable.line == line) {
            let variables = routine
                .locals
                .iter()
                .filter(|candidate| candidate.line == line)
                .map(source_variable)
                .collect();
            return Some(EditorLineAnalysis {
                line,
                column: variable.column,
                construct: EditorConstruct::VariableDeclaration,
                name: None,
                return_type: None,
                parameters: Vec::new(),
                variables,
                call: None,
            });
        }
        if let Some(mut analysis) = analyze_statements(&routine.body, source, line) {
            if analysis.construct == EditorConstruct::Return {
                analysis.return_type = routine
                    .return_type
                    .map(|data_type| type_name(data_type).to_owned());
            }
            return Some(analysis);
        }
    }

    analyze_statements(&program.statements, source, line)
}

fn analyze_routine(routine: &Routine) -> EditorLineAnalysis {
    EditorLineAnalysis {
        line: routine.line,
        column: routine.column,
        construct: match routine.kind {
            RoutineKind::Procedure => EditorConstruct::Procedure,
            RoutineKind::Function => EditorConstruct::Function,
        },
        name: Some(routine.name.clone()),
        return_type: routine
            .return_type
            .map(|data_type| type_name(data_type).to_owned()),
        parameters: routine
            .parameters
            .iter()
            .map(|parameter| EditorSymbol {
                name: parameter.name.clone(),
                type_name: type_name(parameter.data_type).to_owned(),
                is_constant: false,
                by_reference: parameter.by_reference,
                dimensions: parameter
                    .bounds
                    .iter()
                    .map(|dimension| EditorDimension {
                        lower_bound: Some(dimension.lower),
                        upper_bound: Some(dimension.upper),
                    })
                    .collect(),
                initializer: None,
            })
            .collect(),
        variables: Vec::new(),
        call: None,
    }
}

fn analyze_statements(
    statements: &[Statement],
    source: &str,
    line: usize,
) -> Option<EditorLineAnalysis> {
    for statement in statements {
        if statement.line == line {
            let construct = match &statement.kind {
                StatementKind::Write { .. } => EditorConstruct::Output,
                StatementKind::Read(_) => EditorConstruct::Input,
                StatementKind::If { .. } | StatementKind::Choice { .. } => {
                    EditorConstruct::Decision
                }
                StatementKind::While { .. }
                | StatementKind::Repeat { .. }
                | StatementKind::For { .. } => EditorConstruct::Loop,
                StatementKind::Return(_) => EditorConstruct::Return,
                StatementKind::Expression(expression) => match &expression.kind {
                    ExpressionKind::Assign { .. } => EditorConstruct::Assignment,
                    ExpressionKind::Call { name, .. }
                        if matches!(name.as_str(), "escreva" | "escreval") =>
                    {
                        EditorConstruct::Output
                    }
                    ExpressionKind::Call { name, .. } if name == "leia" => EditorConstruct::Input,
                    ExpressionKind::Call { .. } => EditorConstruct::Call,
                    _ => EditorConstruct::Other,
                },
                _ => EditorConstruct::Other,
            };
            return Some(EditorLineAnalysis {
                line,
                column: statement.column,
                construct,
                name: match &statement.kind {
                    StatementKind::Write { newline, .. } => {
                        Some(if *newline { "escreval" } else { "escreva" }.to_owned())
                    }
                    StatementKind::Read(_) => Some("leia".to_owned()),
                    StatementKind::If { .. } => Some("se".to_owned()),
                    StatementKind::Choice { .. } => Some("escolha".to_owned()),
                    StatementKind::While { .. } => Some("enquanto".to_owned()),
                    StatementKind::Repeat { .. } => Some("repita".to_owned()),
                    StatementKind::For { variable, .. } => Some(format!("para {variable}")),
                    StatementKind::Expression(expression) => match &expression.kind {
                        ExpressionKind::Call { name, .. } => Some(name.clone()),
                        ExpressionKind::Assign { target, .. } => expression_name(target),
                        _ => None,
                    },
                    _ => None,
                },
                return_type: None,
                parameters: Vec::new(),
                variables: Vec::new(),
                call: match &statement.kind {
                    StatementKind::Expression(expression) => source_call(source, expression),
                    StatementKind::Read(_) => Some(EditorCall {
                        receiver: None,
                        member: "leia".to_owned(),
                        arguments: crate::call_arguments(
                            source,
                            line,
                            statement.column,
                        ),
                        library: None,
                    }),
                    _ => None,
                },
            });
        }

        let nested = match &statement.kind {
            StatementKind::If {
                then_branch,
                else_branch,
                ..
            } => analyze_statements(then_branch, source, line)
                .or_else(|| analyze_statements(else_branch, source, line)),
            StatementKind::Choice { cases, default, .. } => cases
                .iter()
                .find_map(|case| analyze_statements(&case.body, source, line))
                .or_else(|| analyze_statements(default, source, line)),
            StatementKind::While { body, .. } | StatementKind::For { body, .. } => {
                analyze_statements(body, source, line)
            }
            StatementKind::Repeat { body, .. } => analyze_statements(body, source, line),
            _ => None,
        };
        if nested.is_some() {
            return nested;
        }
    }
    None
}

fn source_call(
    source: &str,
    expression: &Expression,
) -> Option<EditorCall> {
    let ExpressionKind::Call { name, .. } = &expression.kind else {
        return None;
    };
    Some(EditorCall {
        receiver: None,
        member: name.clone(),
        arguments: crate::call_arguments(
            source,
            expression.line,
            expression.column,
        ),
        library: None,
    })
}

fn expression_name(expression: &Expression) -> Option<String> {
    match &expression.kind {
        ExpressionKind::Identifier(name) | ExpressionKind::Index { name, .. } => Some(name.clone()),
        _ => None,
    }
}

fn source_variable(variable: &Variable) -> EditorSymbol {
    EditorSymbol {
        name: variable.name.clone(),
        type_name: type_name(variable.data_type).to_owned(),
        is_constant: false,
        by_reference: false,
        dimensions: variable
            .dimensions
            .iter()
            .map(|dimension| EditorDimension {
                lower_bound: Some(dimension.lower),
                upper_bound: Some(dimension.upper),
            })
            .collect(),
        initializer: None,
    }
}

fn type_name(data_type: Type) -> &'static str {
    match data_type {
        Type::Integer => "inteiro",
        Type::Real => "real",
        Type::Character => "caractere",
        Type::Logical => "logico",
    }
}
