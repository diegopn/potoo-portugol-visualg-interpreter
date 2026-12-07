use super::*;

impl Parser {
    pub(super) fn parse_routine(&mut self) -> Result<Routine, Vec<Diagnostic>> {
        let token = self.advance();
        let (kind, end_keyword) = match token.kind {
            TokenKind::Identifier(name) if name == "procedimento" => {
                (RoutineKind::Procedure, "fimprocedimento")
            }
            TokenKind::Identifier(name) if name == "funcao" => (RoutineKind::Function, "fimfuncao"),
            _ => unreachable!("only routine declarations enter this function"),
        };
        let (name, name_token) = self.expect_identifier()?;
        let parameters = self.parse_parameters()?;
        let return_type = if kind == RoutineKind::Function && self.match_symbol(':') {
            Some(self.parse_scalar_type()?)
        } else {
            None
        };
        if kind == RoutineKind::Function && return_type.is_none() {
            return self.error_current("a função precisa declarar o tipo do resultado");
        }
        if kind == RoutineKind::Procedure && return_type.is_some() {
            return self.error_current("um procedimento não declara tipo de retorno");
        }
        self.finish_line()?;

        let mut local_names = parameters
            .iter()
            .map(|parameter| parameter.name.clone())
            .collect::<HashSet<_>>();
        let mut locals = Vec::new();
        while self.match_keyword("var") {
            locals.extend(self.parse_declarations(&mut local_names, false)?);
        }
        self.expect_keyword("inicio")?;
        self.finish_line()?;
        let body = self.parse_statements_until(&[end_keyword], 0)?;
        self.expect_keyword(end_keyword)?;
        self.finish_line()?;

        Ok(Routine {
            name,
            kind,
            parameters,
            return_type,
            locals,
            body,
            line: token.line,
            column: name_token.column,
        })
    }

    fn parse_parameters(&mut self) -> Result<Vec<Parameter>, Vec<Diagnostic>> {
        if !self.match_symbol('(') {
            return Ok(Vec::new());
        }
        let mut parameters = Vec::new();
        if self.match_symbol(')') {
            return Ok(parameters);
        }
        loop {
            let by_reference = self.match_keyword("var");
            let names = self.parse_name_list()?;
            self.expect_symbol(':')?;
            let (data_type, dimensions) = self.parse_type_specification()?;
            for (name, token) in names {
                if parameters
                    .iter()
                    .any(|parameter: &Parameter| parameter.name == name)
                {
                    return Err(vec![Diagnostic::new(
                        DiagnosticKind::Syntax,
                        format!("parâmetro duplicado: '{name}'"),
                        token.line,
                        token.column,
                    )]);
                }
                parameters.push(Parameter {
                    name,
                    data_type,
                    by_reference,
                    dimensions: dimensions.len(),
                    bounds: dimensions.clone(),
                });
            }
            if self.match_symbol(')') {
                break;
            }
            self.expect_symbol(';')?;
        }
        Ok(parameters)
    }
}
