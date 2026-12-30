use super::*;

impl Parser {
    pub(super) fn parse_declarations(
        &mut self,
        names_in_scope: &mut HashSet<String>,
        top_level: bool,
    ) -> Result<Vec<Variable>, Vec<Diagnostic>> {
        let mut declarations = Vec::new();
        loop {
            self.skip_newlines();
            if self.at_eof()
                || self.at_keyword("inicio")
                || (top_level
                    && (self.at_keyword("arquivo")
                        || self.at_keyword("procedimento")
                        || self.at_keyword("funcao")))
            {
                return Ok(declarations);
            }
            declarations.extend(self.parse_declaration_line(names_in_scope)?);
            self.finish_line()?;
        }
    }

    fn parse_declaration_line(
        &mut self,
        names_in_scope: &mut HashSet<String>,
    ) -> Result<Vec<Variable>, Vec<Diagnostic>> {
        let names = self.parse_name_list()?;
        self.expect_symbol(':')?;
        let (data_type, dimensions) = self.parse_type_specification()?;
        let mut variables = Vec::with_capacity(names.len());
        for (name, token) in names {
            if !names_in_scope.insert(name.clone()) {
                return Err(vec![Diagnostic::new(
                    DiagnosticKind::Syntax,
                    format!("nome duplicado no mesmo escopo: '{name}'"),
                    token.line,
                    token.column,
                )]);
            }
            variables.push(Variable {
                name,
                data_type,
                dimensions: dimensions.clone(),
                line: token.line,
                column: token.column,
            });
        }
        self.match_symbol(';');
        Ok(variables)
    }

    pub(super) fn parse_type_specification(
        &mut self,
    ) -> Result<(Type, Vec<ArrayDimension>), Vec<Diagnostic>> {
        let dimensions = if self.match_keyword("vetor") {
            self.expect_symbol('[')?;
            let mut dimensions = Vec::new();
            loop {
                let (lower, lower_token) = self.parse_signed_integer()?;
                self.expect_operator("..")?;
                let (upper, _) = self.parse_signed_integer()?;
                if lower >= upper {
                    return Err(vec![Diagnostic::new(
                        DiagnosticKind::Syntax,
                        "o limite final do vetor deve ser maior que o limite inicial",
                        lower_token.line,
                        lower_token.column,
                    )]);
                }
                dimensions.push(ArrayDimension { lower, upper });
                if !self.match_symbol(',') {
                    break;
                }
                if dimensions.len() >= 2 {
                    return self.error_current("vetores podem ter no máximo duas dimensões");
                }
            }
            self.expect_symbol(']')?;
            self.expect_keyword("de")?;
            dimensions
        } else {
            Vec::new()
        };
        let data_type = self.parse_scalar_type()?;
        Ok((data_type, dimensions))
    }

    pub(super) fn parse_scalar_type(&mut self) -> Result<Type, Vec<Diagnostic>> {
        let token = self.current().clone();
        let TokenKind::Identifier(name) = &token.kind else {
            return self.error_current("esperado um tipo: inteiro, real, caractere ou logico");
        };
        let data_type = match name.as_str() {
            "inteiro" => Type::Integer,
            "real" => Type::Real,
            "caractere" => Type::Character,
            "logico" => Type::Logical,
            _ => return self.error_current("tipo VisuAlg desconhecido"),
        };
        self.advance();
        Ok(data_type)
    }

    pub(super) fn parse_signed_integer(&mut self) -> Result<(i64, Token), Vec<Diagnostic>> {
        let negative = if self.match_operator("-") {
            true
        } else {
            self.match_operator("+");
            false
        };
        let token = self.current().clone();
        let value = match token.kind {
            TokenKind::Integer(value) => value,
            TokenKind::IntegerMinMagnitude if negative => {
                self.advance();
                return Ok((i64::MIN, token));
            }
            _ => return self.error_current("esperado um limite inteiro constante para o vetor"),
        };
        self.advance();
        let value = if negative {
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
        };
        Ok((value, token))
    }

    pub(super) fn parse_name_list(&mut self) -> Result<Vec<(String, Token)>, Vec<Diagnostic>> {
        let mut names = vec![self.expect_identifier()?];
        while self.match_symbol(',') {
            names.push(self.expect_identifier()?);
        }
        Ok(names)
    }
}
