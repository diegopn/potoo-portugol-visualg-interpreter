mod declarations;
mod expressions;
mod routines;
mod statements;

use std::collections::HashSet;

use crate::ast::{
    ArrayDimension, ChoiceCase, DataFileDeclaration, Expression, ExpressionKind,
    FormattedExpression, NumericConstant, Parameter, Program, Routine, RoutineKind, Statement,
    StatementKind, Type, Variable,
};
use crate::lexer::{Token, TokenKind, scan};
use crate::{Diagnostic, DiagnosticKind};

pub(crate) const WRITE_NAME: &str = "escreva";
pub(crate) const WRITELN_NAME: &str = "escreval";

/// Whether this output command appends a line break.
pub fn editor_output_line_break(name: &str) -> Option<bool> {
    if name.eq_ignore_ascii_case(WRITE_NAME) {
        Some(false)
    } else if name.eq_ignore_ascii_case(WRITELN_NAME) {
        Some(true)
    } else {
        None
    }
}

pub(crate) struct Parser {
    tokens: Vec<Token>,
    index: usize,
    pub(super) max_depth: usize,
    expression_nesting: usize,
    expression_operations: usize,
    debug_closers: Option<Vec<&'static str>>,
}

impl Parser {
    pub(crate) fn with_max_depth(tokens: Vec<Token>, max_depth: usize) -> Self {
        Self {
            tokens,
            index: 0,
            max_depth,
            expression_nesting: 0,
            expression_operations: 0,
            debug_closers: None,
        }
    }

    pub(crate) fn parse(mut self) -> Result<Program, Vec<Diagnostic>> {
        self.parse_program()
    }

    fn parse_program(&mut self) -> Result<Program, Vec<Diagnostic>> {
        self.skip_newlines();
        self.expect_keyword("algoritmo")?;
        match self.advance().kind {
            TokenKind::String(_) => {}
            _ => return self.error_previous("esperado o nome do algoritmo entre aspas"),
        }
        self.finish_line()?;

        let mut globals = Vec::new();
        let mut global_names = HashSet::new();
        let mut routines = Vec::new();
        let mut routine_names = HashSet::new();
        let mut arquivo = None;

        loop {
            self.skip_newlines();
            if self.at_keyword("inicio") {
                break;
            }
            if self.at_eof() {
                return self.error_current("esperado 'inicio' antes do fim do arquivo");
            }
            if self.match_keyword("var") {
                globals.extend(self.parse_declarations(&mut global_names, true)?);
            } else if self.match_keyword("arquivo") {
                if arquivo.is_some() {
                    return self.error_previous("a declaração 'arquivo' só pode aparecer uma vez");
                }
                let token = self.advance();
                let path = match token.kind {
                    TokenKind::String(path) => path,
                    _ => return self.error_previous("esperado o nome do arquivo entre aspas"),
                };
                arquivo = Some(DataFileDeclaration {
                    path,
                    line: token.line,
                    column: token.column,
                });
                self.finish_line()?;
            } else if self.at_keyword("procedimento") || self.at_keyword("funcao") {
                let routine = self.parse_routine()?;
                if !routine_names.insert(routine.name.clone()) {
                    return Err(vec![Diagnostic::new(
                        DiagnosticKind::Syntax,
                        format!("rotina duplicada: '{}'", routine.name),
                        routine.line,
                        routine.column,
                    )]);
                }
                routines.push(routine);
            } else {
                return self.error_current("esperado 'var', 'arquivo', uma rotina ou 'inicio'");
            }
        }

        self.expect_keyword("inicio")?;
        self.finish_line()?;
        let statements = self.parse_statements_until(&["fimalgoritmo"], 0)?;
        self.expect_debug_keyword("fimalgoritmo")?;

        Ok(Program {
            globals,
            arquivo,
            routines,
            statements,
        })
    }

    fn expect_identifier(&mut self) -> Result<(String, Token), Vec<Diagnostic>> {
        let token = self.current().clone();
        let TokenKind::Identifier(name) = &token.kind else {
            return self.error_current("esperado um identificador");
        };
        if is_reserved_word(name) {
            return self.error_current("palavra reservada não pode ser usada como identificador");
        }
        if name.chars().count() > 30 {
            return Err(vec![Diagnostic::new(
                DiagnosticKind::Syntax,
                "identificadores podem ter no máximo 30 caracteres",
                token.line,
                token.column,
            )]);
        }
        self.advance();
        Ok((name.clone(), token))
    }

    fn expect_debug_keyword(&mut self, keyword: &'static str) -> Result<Token, Vec<Diagnostic>> {
        if self.at_eof()
            && let Some(closers) = &mut self.debug_closers
        {
            closers.push(keyword);
            return Ok(self.current().clone());
        }
        self.expect_keyword(keyword)
    }

    fn expect_keyword(&mut self, keyword: &str) -> Result<Token, Vec<Diagnostic>> {
        if self.at_keyword(keyword) {
            Ok(self.advance())
        } else {
            self.error_current(&format!("esperado '{keyword}'"))
        }
    }

    fn match_keyword(&mut self, keyword: &str) -> bool {
        if self.at_keyword(keyword) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(name) if name == keyword)
    }

    fn expect_symbol(&mut self, symbol: char) -> Result<Token, Vec<Diagnostic>> {
        if self.match_symbol(symbol) {
            Ok(self.previous().clone())
        } else {
            self.error_current(&format!("esperado '{symbol}'"))
        }
    }

    fn match_symbol(&mut self, symbol: char) -> bool {
        if self.current().kind == TokenKind::Symbol(symbol) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_operator(&mut self, operator: &str) -> Result<Token, Vec<Diagnostic>> {
        if self.match_operator(operator) {
            Ok(self.previous().clone())
        } else {
            self.error_current(&format!("esperado '{operator}'"))
        }
    }

    fn match_operator(&mut self, operator: &str) -> bool {
        if matches!(&self.current().kind, TokenKind::Operator(value) if value == operator) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn finish_line(&mut self) -> Result<(), Vec<Diagnostic>> {
        if matches!(self.current().kind, TokenKind::Newline) {
            self.skip_newlines();
            return Ok(());
        }
        if self.at_eof() {
            return Ok(());
        }
        self.error_current("esperado o fim da linha")
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn at_newline(&self) -> bool {
        matches!(self.current().kind, TokenKind::Newline)
    }

    fn at_eof(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }

    fn current(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.index.saturating_sub(1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.current().clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.index += 1;
        }
        token
    }

    fn error_current<T>(&self, message: &str) -> Result<T, Vec<Diagnostic>> {
        let token = self.current();
        Err(vec![Diagnostic::new(
            DiagnosticKind::Syntax,
            message,
            token.line,
            token.column,
        )])
    }

    fn error_previous<T>(&self, message: &str) -> Result<T, Vec<Diagnostic>> {
        let token = self.previous();
        Err(vec![Diagnostic::new(
            DiagnosticKind::Syntax,
            message,
            token.line,
            token.column,
        )])
    }
}

/// Reserved words recognized by the parser.
pub const LANGUAGE_KEYWORDS: &[&str] = &[
    "algoritmo",
    "var",
    "arquivo",
    "inicio",
    "fimalgoritmo",
    "procedimento",
    "fimprocedimento",
    "funcao",
    "fimfuncao",
    "se",
    "entao",
    "senao",
    "fimse",
    "escolha",
    "caso",
    "outrocaso",
    "fimescolha",
    "enquanto",
    "faca",
    "fimenquanto",
    "repita",
    "ate",
    "fimrepita",
    "para",
    "passo",
    "fimpara",
    "interrompa",
    "aleatorio",
    "timer",
    "pausa",
    "debug",
    "eco",
    "cronometro",
    "limpatela",
    WRITE_NAME,
    WRITELN_NAME,
    "leia",
    "inteiro",
    "real",
    "caractere",
    "logico",
    "vetor",
    "de",
    "retorne",
    "verdadeiro",
    "falso",
    "e",
    "ou",
    "xou",
    "nao",
    "mod",
];

fn is_reserved_word(name: &str) -> bool {
    LANGUAGE_KEYWORDS.contains(&name)
}

pub(crate) fn parse(source: &str, max_depth: usize) -> Result<Program, Vec<Diagnostic>> {
    Parser::with_max_depth(scan(source)?, max_depth).parse()
}

pub(crate) fn complete_debug_prefix(source: &str, max_depth: usize) -> Option<String> {
    let mut parser = Parser::with_max_depth(scan(source).ok()?, max_depth);
    parser.debug_closers = Some(Vec::new());
    parser.parse_program().ok()?;
    let closers = parser.debug_closers?;
    let completed = if closers.is_empty() {
        source.to_owned()
    } else {
        format!("{source}\n{}", closers.join("\n"))
    };
    parse(&completed, max_depth).ok()?;
    Some(completed)
}

#[cfg(test)]
mod tests {
    use crate::ast::{ExpressionKind, NumericConstant, RoutineKind, StatementKind, Type};
    use crate::lexer::scan;
    use crate::{Diagnostic, DiagnosticKind};

    use super::{Parser, parse};

    fn parse_default(source: &str) -> Result<crate::ast::Program, Vec<Diagnostic>> {
        Parser::with_max_depth(scan(source)?, 128).parse()
    }

    #[test]
    fn parses_existing_visualg_sample_and_algorithm_sections() {
        let program = parse_default(include_str!("../../tests/fixtures/visualg-voting.alg"))
            .expect("the IDE sample should parse");

        assert_eq!(program.globals.len(), 1);
        assert_eq!(program.globals[0].name, "idade");
        assert_eq!(program.globals[0].data_type, Type::Integer);
        assert!(matches!(
            &program.statements[0].kind,
            StatementKind::Write { .. }
        ));
        assert!(matches!(
            &program.statements[1].kind,
            StatementKind::Read(_)
        ));
        let StatementKind::If {
            condition,
            then_branch,
            else_branch,
        } = &program.statements[2].kind
        else {
            panic!("the third statement should be a conditional");
        };
        assert!(matches!(&condition.kind, ExpressionKind::Binary { .. }));
        assert_eq!(then_branch.len(), 1);
        assert_eq!(else_branch.len(), 1);
    }

    #[test]
    fn parses_routines_and_one_or_two_dimensional_bounds() {
        let source = r#"algoritmo "matriz"
var
  dados: vetor[2..4, 0..1] de inteiro
procedimento troca(a, b: inteiro; var alvo: real)
var
  temporaria: caractere
inicio
  escreva(a)
fimprocedimento
funcao maior(x: inteiro): logico
inicio
  retorne x > 0
fimfuncao
inicio
  escreval(dados[2, 0])
fimalgoritmo
"#;
        let program = parse_default(source).expect("routine declarations should parse");

        assert_eq!(program.globals[0].dimensions.len(), 2);
        assert_eq!(program.globals[0].dimensions[0].lower, 2);
        assert_eq!(program.globals[0].dimensions[0].upper, 4);
        assert_eq!(program.globals[0].dimensions[1].lower, 0);
        assert_eq!(program.globals[0].dimensions[1].upper, 1);
        assert_eq!(program.routines.len(), 2);
        assert_eq!(program.routines[0].kind, RoutineKind::Procedure);
        assert_eq!(program.routines[0].parameters.len(), 3);
        assert!(program.routines[0].parameters[2].by_reference);
        assert_eq!(program.routines[0].locals[0].data_type, Type::Character);
        assert_eq!(program.routines[1].kind, RoutineKind::Function);
        assert_eq!(program.routines[1].return_type, Some(Type::Logical));
    }

    #[test]
    fn preserves_declaration_routine_and_nested_statement_locations() {
        let source = r#"algoritmo "posicoes"
var
  total: inteiro
funcao somar(valor: inteiro): inteiro
var
  local: inteiro
inicio
  se verdadeiro entao
    retorne valor + 1
  fimse
  retorne 0
fimfuncao
inicio
  escreva(somar(total))
fimalgoritmo
"#;
        let program = parse_default(source).expect("the nested routine should parse");

        assert_eq!((program.globals[0].line, program.globals[0].column), (3, 3));
        assert_eq!(
            (program.routines[0].line, program.routines[0].column),
            (4, 8)
        );
        assert_eq!(
            (
                program.routines[0].locals[0].line,
                program.routines[0].locals[0].column
            ),
            (6, 3)
        );
        assert_eq!(
            (
                program.routines[0].body[0].line,
                program.routines[0].body[0].column
            ),
            (8, 3)
        );
        assert_eq!(
            (program.statements[0].line, program.statements[0].column),
            (14, 3)
        );
    }

    #[test]
    fn reports_malformed_endings_duplicate_names_and_invalid_bounds() {
        let missing_end = parse_default("algoritmo \"x\"\ninicio\nfimse\n");
        assert!(
            missing_end
                .expect_err("a missing algorithm terminator should fail")
                .iter()
                .any(|diagnostic| diagnostic.kind == DiagnosticKind::Syntax)
        );

        let duplicate =
            parse_default("algoritmo \"x\"\nvar\na: inteiro\na: real\ninicio\nfimalgoritmo\n");
        assert!(
            duplicate
                .expect_err("duplicate declarations should fail")
                .iter()
                .any(|diagnostic| diagnostic.message.contains("duplic"))
        );

        let invalid_bounds = parse_default(
            "algoritmo \"x\"\nvar\na: vetor[5..1] de inteiro\ninicio\nfimalgoritmo\n",
        );
        let diagnostics = invalid_bounds.expect_err("reversed bounds should fail");
        assert_eq!(diagnostics[0].kind, DiagnosticKind::Syntax);
        assert_eq!((diagnostics[0].line, diagnostics[0].column), (3, 10));
    }

    #[test]
    fn rejects_parser_nesting_over_128() {
        let mut source = String::from("algoritmo \"fundo\"\ninicio\n");
        for _ in 0..129 {
            source.push_str("se verdadeiro entao\n");
        }
        source.push_str("escreval(1)\n");
        for _ in 0..129 {
            source.push_str("fimse\n");
        }
        source.push_str("fimalgoritmo\n");

        let diagnostics = parse_default(&source).expect_err("over-nested blocks should fail");
        assert_eq!(diagnostics[0].kind, DiagnosticKind::Syntax);
        assert!(diagnostics[0].message.contains("profundidade"));
    }

    #[test]
    fn parses_arquivo_declaration_and_preserves_the_declared_path() {
        let program = parse(
            "algoritmo \"x\"\nvar\na: inteiro\narquivo \"dados.txt\"\ninicio\nfimalgoritmo\n",
            128,
        )
        .expect("the data-file directive should parse");
        assert_eq!(
            program
                .arquivo
                .as_ref()
                .map(|arquivo| arquivo.path.as_str()),
            Some("dados.txt")
        );
    }

    #[test]
    fn sorts_the_endpoints_of_single_value_random_ranges() {
        let program = parse(
            "algoritmo \"aleatorio\"\ninicio\naleatorio -3\nfimalgoritmo\n",
            128,
        )
        .expect("a single negative maximum should form a valid range");
        let StatementKind::Aleatorio {
            enabled,
            minimum,
            maximum,
        } = program.statements[0].kind
        else {
            panic!("expected an aleatorio statement");
        };

        assert!(enabled);
        assert_eq!(
            (minimum, maximum),
            (NumericConstant::Integer(-3), NumericConstant::Integer(0))
        );
    }

    #[test]
    fn enforces_classic_identifier_spelling_and_length() {
        let valid_name = format!("a_{}", "b".repeat(28));
        let valid_source = format!(
            "algoritmo \"identificadores\"\nvar\n{valid_name}: inteiro\ninicio\nfimalgoritmo\n"
        );
        parse(&valid_source, 128).expect("30-character identifiers may contain underscores");

        let long_source = format!(
            "algoritmo \"identificadores\"\nvar\n{}: inteiro\ninicio\nfimalgoritmo\n",
            "a".repeat(31)
        );
        let long_error = parse(&long_source, 128)
            .expect_err("identifiers longer than 30 characters must be rejected");
        assert_eq!(long_error[0].kind, DiagnosticKind::Syntax);
        assert_eq!((long_error[0].line, long_error[0].column), (3, 1));

        let invalid_source =
            "algoritmo \"identificadores\"\nvar\n_invalido: inteiro\ninicio\nfimalgoritmo\n";
        let invalid_error =
            parse(invalid_source, 128).expect_err("identifiers must start with a letter");
        assert_eq!(invalid_error[0].kind, DiagnosticKind::Lexical);
        assert_eq!((invalid_error[0].line, invalid_error[0].column), (3, 1));
    }
}
