use super::*;

impl<'a> Interpreter<'a> {
    pub(super) fn evaluate(&mut self, expression: &Expression) -> Result<Value, Diagnostic> {
        if self.stopped {
            return Ok(Value::Void);
        }
        match &expression.kind {
            ExpressionKind::Integer(value) => Ok(Value::Integer(*value)),
            ExpressionKind::Real(value) => Ok(Value::Real(*value)),
            ExpressionKind::String(value) => {
                self.ensure_string_size(value, expression)?;
                Ok(Value::Text(value.clone()))
            }
            ExpressionKind::Logical(value) => Ok(Value::Logical(*value)),
            ExpressionKind::Identifier(name) => {
                if let Ok(binding) = self.environment.lookup(name, expression) {
                    return Ok(binding.value.borrow().clone());
                }
                if let Some(routine) = self.routines.get(name)
                    && routine.parameters.is_empty()
                {
                    if routine.kind == RoutineKind::Procedure {
                        return Err(runtime_error(expression, "procedimento não produz valor"));
                    }
                    return self.call_routine(name, &[], expression);
                }
                if matches!(name.as_str(), "pi" | "rand") {
                    return crate::builtins::call(
                        name,
                        Vec::new(),
                        expression,
                        self.options.max_string_bytes,
                    );
                }
                self.environment
                    .lookup(name, expression)
                    .map(|binding| binding.value.borrow().clone())
            }
            ExpressionKind::Unary { operator, operand } => {
                let value = self.evaluate(operand)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                apply_unary(operator, value, expression)
            }
            ExpressionKind::Binary { .. } => self.evaluate_binary_chain(expression),
            ExpressionKind::Assign { target, value } => {
                let value = self.evaluate(value)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                let (cell, data_type) = self.locate_cell(target)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                let value = match (value, data_type) {
                    (Value::Integer(number), Type::Real) => Value::Real(number as f64),
                    (value, _) => value,
                };
                let value = value
                    .coerce_to(data_type)
                    .map_err(|message| runtime_error(target.as_ref(), &message))?;
                self.ensure_value_size(&value, expression)?;
                *cell.borrow_mut() = value.clone();
                Ok(value)
            }
            ExpressionKind::Call { name, arguments } => {
                if let Some(routine) = self.routines.get(name) {
                    if routine.kind == RoutineKind::Procedure {
                        return Err(runtime_error(expression, "procedimento não produz valor"));
                    }
                    return self.call_routine(name, arguments, expression);
                }
                if crate::builtins::contains(name) {
                    let mut values = Vec::with_capacity(arguments.len());
                    for argument in arguments {
                        values.push(self.evaluate(argument)?);
                        if self.stopped {
                            return Ok(Value::Void);
                        }
                    }
                    return crate::builtins::call(
                        name,
                        values,
                        expression,
                        self.options.max_string_bytes,
                    );
                }
                self.call_routine(name, arguments, expression)
            }
            ExpressionKind::Index { .. } => {
                let (cell, _) = self.locate_cell(expression)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                Ok(cell.borrow().clone())
            }
        }
    }

    pub(super) fn evaluate_binary_chain(
        &mut self,
        expression: &Expression,
    ) -> Result<Value, Diagnostic> {
        let ExpressionKind::Binary {
            left,
            operator,
            right,
        } = &expression.kind
        else {
            unreachable!("binary chain requires a binary expression")
        };
        let outer = (expression, left.as_ref(), operator.as_str(), right.as_ref());
        let mut nodes = Vec::new();
        let mut current = left.as_ref();
        while let ExpressionKind::Binary {
            left,
            operator,
            right,
        } = &current.kind
        {
            nodes.push((current, left.as_ref(), operator.as_str(), right.as_ref()));
            current = left;
        }

        let mut value = self.evaluate(current)?;
        if self.stopped {
            return Ok(Value::Void);
        }
        for (node, left, operator, right) in nodes.into_iter().rev().chain(std::iter::once(outer)) {
            if self.stopped {
                return Ok(Value::Void);
            }
            if operator == "e" {
                let Value::Logical(left_value) = value else {
                    return Err(runtime_error(left, "o operador 'e' exige valores lógicos"));
                };
                if !left_value {
                    value = Value::Logical(false);
                    continue;
                }
            } else if operator == "ou" {
                let Value::Logical(left_value) = value else {
                    return Err(runtime_error(left, "o operador 'ou' exige valores lógicos"));
                };
                if left_value {
                    value = Value::Logical(true);
                    continue;
                }
            }
            let right_value = self.evaluate(right)?;
            if self.stopped {
                return Ok(Value::Void);
            }
            value = apply_binary(
                value,
                operator,
                right_value,
                node,
                self.options.max_string_bytes,
            )?;
        }
        Ok(value)
    }

    pub(super) fn locate_cell(
        &mut self,
        expression: &Expression,
    ) -> Result<(Rc<RefCell<Value>>, Type), Diagnostic> {
        match &expression.kind {
            ExpressionKind::Identifier(name) => {
                let binding = self.environment.lookup(name, expression)?;
                if matches!(&*binding.value.borrow(), Value::Array(_)) {
                    return Err(runtime_error(
                        expression,
                        &format!("o vetor '{name}' exige índice"),
                    ));
                }
                Ok((binding.value.clone(), binding.data_type))
            }
            ExpressionKind::Index { name, indexes } => {
                let binding = self.environment.lookup(name, expression)?;
                let (value, data_type) = (binding.value.clone(), binding.data_type);
                let index_values = indexes
                    .iter()
                    .map(|index| self.evaluate_integer(index))
                    .collect::<Result<Vec<_>, _>>()?;
                if self.stopped {
                    return Ok((value, data_type));
                }
                if indexes.is_empty() {
                    return Err(runtime_error(expression, "esperado índice do vetor"));
                }
                let cell = self
                    .environment
                    .index_cell(name, &index_values, expression, indexes)?;
                Ok((cell, data_type))
            }
            _ => Err(runtime_error(
                expression,
                "esperada uma variável para receber o valor",
            )),
        }
    }

    pub(super) fn evaluate_integer(&mut self, expression: &Expression) -> Result<i64, Diagnostic> {
        if self.stopped {
            return Ok(0);
        }
        let value = self.evaluate(expression)?;
        if self.stopped {
            return Ok(0);
        }
        match value {
            Value::Integer(value) => Ok(value),
            value => Err(runtime_error(
                expression,
                &format!("esperado inteiro, recebido {}", value.type_name()),
            )),
        }
    }

    pub(super) fn ensure_value_size(
        &self,
        value: &Value,
        expression: &Expression,
    ) -> Result<(), Diagnostic> {
        if let Value::Text(text) = value {
            self.ensure_string_size(text, expression)?;
        }
        Ok(())
    }

    pub(super) fn ensure_string_size(
        &self,
        text: &str,
        expression: &Expression,
    ) -> Result<(), Diagnostic> {
        if text.len() > self.options.max_string_bytes {
            return Err(runtime_error(
                expression,
                &format!(
                    "texto excede o limite de {} bytes",
                    self.options.max_string_bytes
                ),
            ));
        }
        Ok(())
    }
}
