use super::*;

impl<'a> Interpreter<'a> {
    pub(super) fn write_formatted(
        &mut self,
        formatted: &FormattedExpression,
        statement: &Statement,
    ) -> Result<(), Diagnostic> {
        let value = self.evaluate(&formatted.expression)?;
        if self.stopped {
            return Ok(());
        }
        let width = formatted
            .width
            .as_ref()
            .map(|expression| self.evaluate_integer(expression))
            .transpose()?;
        let precision = formatted
            .precision
            .as_ref()
            .map(|expression| self.evaluate_integer(expression))
            .transpose()?;
        if self.stopped {
            return Ok(());
        }
        let text = crate::format::format_value(
            value,
            width,
            precision,
            self.options.max_string_bytes,
            &formatted.expression,
        )?;
        self.write_output(&text, statement)
    }

    pub(super) fn write_output(
        &mut self,
        text: &str,
        statement: &impl HasLocation,
    ) -> Result<(), Diagnostic> {
        let output_bytes = self
            .output_bytes
            .checked_add(text.len())
            .ok_or_else(|| runtime_error(statement, "limite de saída excedido"))?;
        if output_bytes > self.options.max_output_bytes {
            return Err(runtime_error(
                statement,
                &format!(
                    "programa excede o limite de saída ({} bytes)",
                    self.options.max_output_bytes
                ),
            ));
        }
        self.output_bytes = output_bytes;
        self.io.write(text);
        Ok(())
    }

    pub(super) fn read_into(&mut self, target: &Expression) -> Result<(), Diagnostic> {
        let (cell, data_type, variable_name) = match &target.kind {
            ExpressionKind::Index { name, indexes } => {
                let data_type = self.environment.lookup(name, target)?.data_type;
                let values = indexes
                    .iter()
                    .map(|index| self.evaluate_integer(index))
                    .collect::<Result<Vec<_>, _>>()?;
                if self.stopped {
                    return Ok(());
                }
                let cell = self
                    .environment
                    .index_cell(name, &values, target, indexes)?;
                let indices = values
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                (cell, data_type, format!("{name}[{indices}]"))
            }
            ExpressionKind::Identifier(name) => {
                let (cell, data_type) = self.locate_cell(target)?;
                (cell, data_type, name.clone())
            }
            _ => {
                return Err(runtime_error(
                    target,
                    "esperada uma variável para receber o valor",
                ));
            }
        };
        if self.stopped {
            return Ok(());
        }
        let prompt = InputPrompt {
            variable_name: variable_name.clone(),
            data_type: public_data_type(data_type),
        };
        let mut record_input = None;
        let (value, echo) = if let Some((minimum, maximum)) =
            self.random_range.filter(|_| data_type != Type::Logical)
        {
            (random_input(data_type, minimum, maximum, target)?, None)
        } else if self.data_index < self.data_lines.len() {
            let input = self.data_lines[self.data_index].clone();
            self.data_index += 1;
            (
                parse_input(&input, data_type)
                    .map_err(|message| runtime_error(target, &message))?,
                Some(input),
            )
        } else {
            let input = self.io.read_line(&prompt);
            if self.stop_polling && self.io.should_stop() {
                self.stopped = true;
                return Ok(());
            }
            let input = input.map_err(|message| {
                runtime_error(
                    target,
                    &format!("não foi possível ler a entrada: {message}"),
                )
            })?;
            let value = parse_input(&input, data_type)
                .map_err(|message| runtime_error(target, &message))?;
            if self.record_data {
                record_input = Some(input.clone());
            }
            (value, Some(input))
        };
        self.ensure_value_size(&value, target)?;
        if let Some(input) = record_input {
            let next_bytes = self
                .file_bytes
                .saturating_add(input.len())
                .saturating_add(1);
            if next_bytes > self.options.max_file_bytes {
                return Err(runtime_error(
                    target,
                    &format!(
                        "arquivo de dados excede o limite de {} bytes",
                        self.options.max_file_bytes
                    ),
                ));
            }
            let path = self.data_path.as_deref().unwrap_or_default();
            if !self.record_file_created {
                self.io.create_data_file(path).map_err(|message| {
                    runtime_error(
                        target,
                        &format!("não foi possível criar o arquivo de dados: {message}"),
                    )
                })?;
                self.record_file_created = true;
            }
            if self.stop_polling && self.io.should_stop() {
                self.stopped = true;
                return Ok(());
            }
            self.io
                .append_data_file_line(path, &input)
                .map_err(|message| {
                    runtime_error(
                        target,
                        &format!("não foi possível gravar o arquivo de dados: {message}"),
                    )
                })?;
            self.file_bytes = next_bytes;
        }
        *cell.borrow_mut() = value;
        if self.echo_input {
            if echo.is_some() || self.random_range.is_some() {
                let value = cell.borrow().clone();
                let text = crate::format::format_value(
                    value,
                    None,
                    None,
                    self.options.max_string_bytes,
                    target,
                )?;
                self.write_output(&text, target)?;
                self.write_output("\n", target)?;
            }
        }
        Ok(())
    }
}

fn random_input(
    data_type: Type,
    minimum: NumericConstant,
    maximum: NumericConstant,
    expression: &Expression,
) -> Result<Value, Diagnostic> {
    match data_type {
        Type::Integer => {
            let lower = integer_bound(minimum, true).ok_or_else(|| {
                runtime_error(expression, "limite de aleatorio fora do intervalo inteiro")
            })?;
            let upper = integer_bound(maximum, false).ok_or_else(|| {
                runtime_error(expression, "limite de aleatorio fora do intervalo inteiro")
            })?;
            if lower > upper {
                return Err(runtime_error(
                    expression,
                    "a faixa de aleatorio não contém um valor inteiro",
                ));
            }
            Ok(Value::Integer(crate::builtins::random_integer(
                lower, upper,
            )))
        }
        Type::Real => {
            let minimum = minimum.as_real();
            let maximum = maximum.as_real();
            let unit = crate::builtins::random_unit();
            let value = if minimum < 0.0 && maximum > 0.0 {
                minimum * (1.0 - unit) + maximum * unit
            } else {
                minimum + (maximum - minimum) * unit
            };
            checked_real(value, expression)
        }
        Type::Character => {
            let text = (0..5)
                .map(|_| (b'A' + (crate::builtins::random_unit() * 26.0) as u8) as char)
                .collect();
            Ok(Value::Text(text))
        }
        Type::Logical => Ok(Value::Logical(false)),
    }
}

fn integer_bound(value: NumericConstant, lower: bool) -> Option<i64> {
    match value {
        NumericConstant::Integer(value) => Some(value),
        NumericConstant::Real(value) => {
            let value = if lower { value.ceil() } else { value.floor() };
            if value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
                None
            } else {
                Some(value as i64)
            }
        }
    }
}

fn parse_input(input: &str, data_type: Type) -> Result<Value, String> {
    let trimmed = input.trim();
    match data_type {
        Type::Integer => trimmed
            .parse::<i64>()
            .map(Value::Integer)
            .map_err(|_| format!("'{input}' não é um valor inteiro válido")),
        Type::Real => {
            let normalized = if trimmed.contains(',') && !trimmed.contains('.') {
                trimmed.replace(',', ".")
            } else {
                trimmed.to_owned()
            };
            normalized
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .map(Value::Real)
                .ok_or_else(|| format!("'{input}' não é um valor real válido"))
        }
        Type::Character => Ok(Value::Text(input.to_owned())),
        Type::Logical => match trimmed.to_lowercase().as_str() {
            "verdadeiro" => Ok(Value::Logical(true)),
            "falso" => Ok(Value::Logical(false)),
            _ => Err(format!("'{input}' não é um valor lógico válido")),
        },
    }
}

fn public_data_type(data_type: Type) -> DataType {
    match data_type {
        Type::Integer => DataType::Integer,
        Type::Real => DataType::Real,
        Type::Character => DataType::Character,
        Type::Logical => DataType::Logical,
    }
}
