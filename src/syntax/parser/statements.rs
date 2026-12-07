use super::*;

impl Parser {
    pub(super) fn parse_statements_until(
        &mut self,
        stop_keywords: &[&str],
        depth: usize,
    ) -> Result<Vec<Statement>, Vec<Diagnostic>> {
        let mut statements = Vec::new();
        loop {
            self.skip_newlines();
            if self.at_eof() || stop_keywords.iter().any(|keyword| self.at_keyword(keyword)) {
                return Ok(statements);
            }
            statements.push(self.parse_statement(depth)?);
            self.finish_line()?;
        }
    }

    fn parse_statement(&mut self, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        let token = self.current().clone();
        if self.match_keyword("escreva") {
            let values = self.parse_formatted_list()?;
            return Ok(Statement {
                kind: StatementKind::Write {
                    newline: false,
                    values,
                },
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("escreval") {
            let values = self.parse_formatted_list()?;
            return Ok(Statement {
                kind: StatementKind::Write {
                    newline: true,
                    values,
                },
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("leia") {
            let expressions = self.parse_argument_list('(')?;
            return Ok(Statement {
                kind: StatementKind::Read(expressions),
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("se") {
            return self.parse_if(token, depth);
        }
        if self.match_keyword("escolha") {
            return self.parse_choice(token, depth);
        }
        if self.match_keyword("enquanto") {
            return self.parse_while(token, depth);
        }
        if self.match_keyword("repita") {
            return self.parse_repeat(token, depth);
        }
        if self.match_keyword("para") {
            return self.parse_for(token, depth);
        }
        if self.match_keyword("interrompa") {
            return Ok(Statement {
                kind: StatementKind::Break,
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("aleatorio") {
            return self.parse_random_command(token);
        }
        if self.match_keyword("timer") {
            let millis = if self.match_keyword("off") {
                None
            } else if self.match_keyword("on") {
                Some(500)
            } else if self.at_newline() || self.at_eof() {
                Some(500)
            } else {
                let (value, _) = self.parse_signed_integer()?;
                Some(value.clamp(0, 10_000) as u64)
            };
            return Ok(Statement {
                kind: StatementKind::Timer(millis),
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("pausa") {
            return Ok(Statement {
                kind: StatementKind::Pause,
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("debug") {
            let condition = self.parse_expression(0, depth + 1)?;
            return Ok(Statement {
                kind: StatementKind::Debug(condition),
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("eco") {
            let enabled = self.parse_on_off(&token)?;
            return Ok(Statement {
                kind: StatementKind::Echo(enabled),
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("cronometro") {
            let enabled = self.parse_on_off(&token)?;
            return Ok(Statement {
                kind: StatementKind::Chronometer(enabled),
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("limpatela") {
            return Ok(Statement {
                kind: StatementKind::ClearScreen,
                line: token.line,
                column: token.column,
            });
        }
        if self.match_keyword("retorne") {
            let value = if self.at_newline() || self.at_eof() {
                None
            } else {
                Some(self.parse_expression(0, depth + 1)?)
            };
            return Ok(Statement {
                kind: StatementKind::Return(value),
                line: token.line,
                column: token.column,
            });
        }

        let target_or_expression = self.parse_expression(0, depth + 1)?;
        let expression = if self.match_operator("<-") {
            if !matches!(
                &target_or_expression.kind,
                ExpressionKind::Identifier(_) | ExpressionKind::Index { .. }
            ) {
                return Err(vec![Diagnostic::new(
                    DiagnosticKind::Syntax,
                    "o lado esquerdo de '<-' precisa ser uma variável",
                    target_or_expression.line,
                    target_or_expression.column,
                )]);
            }
            let value = self.parse_expression(0, depth + 1)?;
            Expression {
                line: target_or_expression.line,
                column: target_or_expression.column,
                kind: ExpressionKind::Assign {
                    target: Box::new(target_or_expression),
                    value: Box::new(value),
                },
            }
        } else {
            target_or_expression
        };
        Ok(Statement {
            kind: StatementKind::Expression(expression),
            line: token.line,
            column: token.column,
        })
    }

    fn parse_if(&mut self, token: Token, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        if depth >= self.max_depth {
            return Err(vec![Diagnostic::new(
                DiagnosticKind::Syntax,
                format!(
                    "profundidade máxima de blocos ({}) excedida",
                    self.max_depth
                ),
                token.line,
                token.column,
            )]);
        }
        let condition = self.parse_expression(0, depth + 1)?;
        self.expect_keyword("entao")?;
        self.finish_line()?;
        let then_branch = self.parse_statements_until(&["senao", "fimse"], depth + 1)?;
        let else_branch = if self.match_keyword("senao") {
            self.finish_line()?;
            self.parse_statements_until(&["fimse"], depth + 1)?
        } else {
            Vec::new()
        };
        self.expect_keyword("fimse")?;
        Ok(Statement {
            kind: StatementKind::If {
                condition,
                then_branch,
                else_branch,
            },
            line: token.line,
            column: token.column,
        })
    }

    fn parse_choice(&mut self, token: Token, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        self.check_block_depth(&token, depth)?;
        let expression = self.parse_expression(0, depth + 1)?;
        self.finish_line()?;
        let mut cases = Vec::new();
        let mut default = Vec::new();
        loop {
            self.skip_newlines();
            if self.at_keyword("fimescolha") || self.at_eof() {
                break;
            }
            if self.match_keyword("caso") {
                let mut values = vec![self.parse_expression(0, depth + 1)?];
                while self.match_symbol(',') {
                    values.push(self.parse_expression(0, depth + 1)?);
                }
                self.finish_line()?;
                let body =
                    self.parse_statements_until(&["caso", "outrocaso", "fimescolha"], depth + 1)?;
                cases.push(ChoiceCase { values, body });
            } else if self.match_keyword("outrocaso") {
                self.finish_line()?;
                default = self.parse_statements_until(&["fimescolha"], depth + 1)?;
                self.skip_newlines();
                if !self.at_keyword("fimescolha") {
                    return self.error_current("'outrocaso' deve ser o último bloco de 'escolha'");
                }
                break;
            } else {
                return self.error_current("esperado 'caso', 'outrocaso' ou 'fimescolha'");
            }
        }
        self.expect_keyword("fimescolha")?;
        Ok(Statement {
            kind: StatementKind::Choice {
                expression,
                cases,
                default,
            },
            line: token.line,
            column: token.column,
        })
    }

    fn parse_while(&mut self, token: Token, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        self.check_block_depth(&token, depth)?;
        let condition = self.parse_expression(0, depth + 1)?;
        self.expect_keyword("faca")?;
        self.finish_line()?;
        let body = self.parse_statements_until(&["fimenquanto"], depth + 1)?;
        self.expect_keyword("fimenquanto")?;
        Ok(Statement {
            kind: StatementKind::While { condition, body },
            line: token.line,
            column: token.column,
        })
    }

    fn parse_repeat(&mut self, token: Token, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        self.check_block_depth(&token, depth)?;
        self.finish_line()?;
        let body = self.parse_statements_until(&["ate", "fimrepita"], depth + 1)?;
        let condition = if self.match_keyword("ate") {
            Some(self.parse_expression(0, depth + 1)?)
        } else {
            self.expect_keyword("fimrepita")?;
            None
        };
        Ok(Statement {
            kind: StatementKind::Repeat { body, condition },
            line: token.line,
            column: token.column,
        })
    }

    fn parse_for(&mut self, token: Token, depth: usize) -> Result<Statement, Vec<Diagnostic>> {
        self.check_block_depth(&token, depth)?;
        let (variable, _) = self.expect_identifier()?;
        self.expect_keyword("de")?;
        let start = self.parse_expression(0, depth + 1)?;
        self.expect_keyword("ate")?;
        let end = self.parse_expression(0, depth + 1)?;
        let step = if self.match_keyword("passo") {
            Some(self.parse_expression(0, depth + 1)?)
        } else {
            None
        };
        self.expect_keyword("faca")?;
        self.finish_line()?;
        let body = self.parse_statements_until(&["fimpara"], depth + 1)?;
        self.expect_keyword("fimpara")?;
        Ok(Statement {
            kind: StatementKind::For {
                variable,
                start,
                end,
                step,
                body,
            },
            line: token.line,
            column: token.column,
        })
    }

    fn check_block_depth(&self, token: &Token, depth: usize) -> Result<(), Vec<Diagnostic>> {
        if depth >= self.max_depth {
            return Err(vec![Diagnostic::new(
                DiagnosticKind::Syntax,
                format!(
                    "profundidade máxima de blocos ({}) excedida",
                    self.max_depth
                ),
                token.line,
                token.column,
            )]);
        }
        Ok(())
    }

    fn parse_on_off(&mut self, token: &Token) -> Result<bool, Vec<Diagnostic>> {
        if self.match_keyword("on") {
            Ok(true)
        } else if self.match_keyword("off") {
            Ok(false)
        } else {
            Err(vec![Diagnostic::new(
                DiagnosticKind::Syntax,
                "esperado 'on' ou 'off'",
                token.line,
                token.column,
            )])
        }
    }

    fn parse_random_command(&mut self, token: Token) -> Result<Statement, Vec<Diagnostic>> {
        let (enabled, minimum, maximum) = if self.match_keyword("off") {
            (
                false,
                NumericConstant::Integer(0),
                NumericConstant::Integer(100),
            )
        } else if self.match_keyword("on") || self.at_newline() || self.at_eof() {
            (
                true,
                NumericConstant::Integer(0),
                NumericConstant::Integer(100),
            )
        } else {
            let first = self.parse_signed_number()?;
            let (minimum, maximum) = if self.match_symbol(',') {
                let second = self.parse_signed_number()?;
                if first.compare(second).is_gt() {
                    (second, first)
                } else {
                    (first, second)
                }
            } else {
                let zero = NumericConstant::Integer(0);
                if first.compare(zero).is_gt() {
                    (zero, first)
                } else {
                    (first, zero)
                }
            };
            (true, minimum, maximum)
        };
        Ok(Statement {
            kind: StatementKind::Aleatorio {
                enabled,
                minimum,
                maximum,
            },
            line: token.line,
            column: token.column,
        })
    }

    fn parse_signed_number(&mut self) -> Result<NumericConstant, Vec<Diagnostic>> {
        let negative = if self.match_operator("-") {
            true
        } else {
            self.match_operator("+");
            false
        };
        let token = self.current().clone();
        let value = match token.kind {
            TokenKind::Integer(value) => NumericConstant::Integer(if negative {
                value.checked_neg().ok_or_else(|| {
                    vec![Diagnostic::new(
                        DiagnosticKind::Syntax,
                        "limite inteiro fora do intervalo permitido",
                        token.line,
                        token.column,
                    )]
                })?
            } else {
                value
            }),
            TokenKind::Real(value) => NumericConstant::Real(if negative { -value } else { value }),
            _ => return self.error_current("esperado um limite numérico constante para aleatorio"),
        };
        self.advance();
        Ok(value)
    }

    fn parse_formatted_list(&mut self) -> Result<Vec<FormattedExpression>, Vec<Diagnostic>> {
        self.expect_symbol('(')?;
        let mut values = vec![self.parse_formatted_expression(0)?];
        while self.match_symbol(',') {
            values.push(self.parse_formatted_expression(0)?);
        }
        self.expect_symbol(')')?;
        Ok(values)
    }

    fn parse_formatted_expression(
        &mut self,
        depth: usize,
    ) -> Result<FormattedExpression, Vec<Diagnostic>> {
        let expression = self.parse_expression(0, depth + 1)?;
        let width = if self.match_symbol(':') {
            Some(self.parse_expression(0, depth + 1)?)
        } else {
            None
        };
        let precision = if self.match_symbol(':') {
            Some(self.parse_expression(0, depth + 1)?)
        } else {
            None
        };
        Ok(FormattedExpression {
            expression,
            width,
            precision,
        })
    }
}
