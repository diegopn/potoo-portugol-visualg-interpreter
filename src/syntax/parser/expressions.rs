use super::*;

impl Parser {
    pub(super) fn parse_argument_list(
        &mut self,
        opening: char,
    ) -> Result<Vec<Expression>, Vec<Diagnostic>> {
        if !self.match_symbol(opening) {
            return self.error_current("esperado '(' antes da lista de argumentos");
        }
        let mut arguments = Vec::new();
        if self.match_symbol(')') {
            return self.error_previous("a lista de variáveis não pode estar vazia");
        }
        loop {
            arguments.push(self.parse_expression(0, 1)?);
            if self.match_symbol(')') {
                break;
            }
            self.expect_symbol(',')?;
        }
        Ok(arguments)
    }

    pub(super) fn parse_expression(
        &mut self,
        minimum_precedence: u8,
        depth: usize,
    ) -> Result<Expression, Vec<Diagnostic>> {
        if self.expression_nesting == 0 {
            self.expression_operations = 0;
        }
        self.expression_nesting += 1;
        let result = self.parse_expression_inner(minimum_precedence, depth);
        self.expression_nesting -= 1;
        result
    }

    fn parse_expression_inner(
        &mut self,
        minimum_precedence: u8,
        depth: usize,
    ) -> Result<Expression, Vec<Diagnostic>> {
        self.check_depth(depth)?;
        let mut left = self.parse_prefix(depth)?;
        loop {
            let Some((operator, precedence, right_associative)) = self.current_infix() else {
                break;
            };
            if precedence < minimum_precedence {
                break;
            }
            if self.expression_operations >= self.max_depth.min(128) {
                return self.error_current("expressão excede o limite de operações");
            }
            self.expression_operations += 1;
            self.advance();
            let next_minimum = if right_associative {
                precedence
            } else {
                precedence + 1
            };
            if matches!(&self.current().kind, TokenKind::Operator(op) if op == "+" || op == "-") {
                return self
                    .error_current("use parênteses ao aplicar sinal após um operador binário, por exemplo 3 + (-2)");
            }
            let right = self.parse_expression(next_minimum, depth + 1)?;
            let location = (left.line, left.column);
            let kind = ExpressionKind::Binary {
                left: Box::new(left),
                operator,
                right: Box::new(right),
            };
            left = Expression {
                kind,
                line: location.0,
                column: location.1,
            };
        }
        Ok(left)
    }

    fn parse_prefix(&mut self, depth: usize) -> Result<Expression, Vec<Diagnostic>> {
        let token = self.current().clone();
        let unary_operator = match &token.kind {
            TokenKind::Operator(operator) if matches!(operator.as_str(), "+" | "-") => {
                Some(operator.clone())
            }
            TokenKind::Identifier(operator) if operator == "nao" => Some(operator.clone()),
            _ => None,
        };
        if let Some(operator) = unary_operator {
            self.advance();
            if operator == "-" && self.current().kind == TokenKind::IntegerMinMagnitude {
                self.advance();
                return Ok(Expression {
                    kind: ExpressionKind::Integer(i64::MIN),
                    line: token.line,
                    column: token.column,
                });
            }
            let operand = self.parse_expression(7, depth + 1)?;
            return Ok(Expression {
                kind: ExpressionKind::Unary {
                    operator,
                    operand: Box::new(operand),
                },
                line: token.line,
                column: token.column,
            });
        }

        match token.kind {
            TokenKind::Integer(value) => {
                self.advance();
                Ok(Expression {
                    kind: ExpressionKind::Integer(value),
                    line: token.line,
                    column: token.column,
                })
            }
            TokenKind::Real(value) => {
                self.advance();
                Ok(Expression {
                    kind: ExpressionKind::Real(value),
                    line: token.line,
                    column: token.column,
                })
            }
            TokenKind::String(value) => {
                self.advance();
                Ok(Expression {
                    kind: ExpressionKind::String(value),
                    line: token.line,
                    column: token.column,
                })
            }
            TokenKind::Symbol('(') => {
                self.advance();
                let expression = self.parse_expression(0, depth + 1)?;
                self.expect_symbol(')')?;
                Ok(expression)
            }
            TokenKind::Identifier(name) if name == "verdadeiro" || name == "falso" => {
                self.advance();
                Ok(Expression {
                    kind: ExpressionKind::Logical(name == "verdadeiro"),
                    line: token.line,
                    column: token.column,
                })
            }
            TokenKind::Identifier(name) if !is_reserved_word(&name) => {
                self.advance();
                if self.match_symbol('(') {
                    let mut arguments = Vec::new();
                    if !self.match_symbol(')') {
                        loop {
                            arguments.push(self.parse_expression(0, depth + 1)?);
                            if self.match_symbol(')') {
                                break;
                            }
                            self.expect_symbol(',')?;
                        }
                    }
                    Ok(Expression {
                        kind: ExpressionKind::Call { name, arguments },
                        line: token.line,
                        column: token.column,
                    })
                } else if self.match_symbol('[') {
                    let mut indexes = Vec::new();
                    loop {
                        indexes.push(self.parse_expression(0, depth + 1)?);
                        if self.match_symbol(']') {
                            break;
                        }
                        self.expect_symbol(',')?;
                    }
                    Ok(Expression {
                        kind: ExpressionKind::Index { name, indexes },
                        line: token.line,
                        column: token.column,
                    })
                } else {
                    Ok(Expression {
                        kind: ExpressionKind::Identifier(name),
                        line: token.line,
                        column: token.column,
                    })
                }
            }
            _ => self.error_current("esperada uma expressão"),
        }
    }

    fn current_infix(&self) -> Option<(String, u8, bool)> {
        let (operator, precedence, right_associative) = match &self.current().kind {
            TokenKind::Operator(operator) => match operator.as_str() {
                "=" | "<>" | "<" | "<=" | ">" | ">=" => (operator.as_str(), 3, false),
                "+" | "-" => (operator.as_str(), 4, false),
                "*" | "/" | "\\" | "%" => (operator.as_str(), 5, false),
                "^" => (operator.as_str(), 6, true),
                _ => return None,
            },
            TokenKind::Identifier(operator) => match operator.as_str() {
                "ou" | "xou" => (operator.as_str(), 1, false),
                "e" => (operator.as_str(), 2, false),
                "mod" => (operator.as_str(), 5, false),
                _ => return None,
            },
            _ => return None,
        };
        Some((operator.to_owned(), precedence, right_associative))
    }

    fn check_depth(&self, depth: usize) -> Result<(), Vec<Diagnostic>> {
        if depth > self.max_depth.min(128) {
            return self.error_current(&format!(
                "profundidade máxima de análise ({}) excedida",
                self.max_depth
            ));
        }
        Ok(())
    }
}
