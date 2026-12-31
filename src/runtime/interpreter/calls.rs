use super::*;

impl<'a> Interpreter<'a> {
    pub(super) fn call_routine(
        &mut self,
        name: &str,
        arguments: &[Expression],
        call: &Expression,
    ) -> Result<Value, Diagnostic> {
        let routine = self.routines.get(name).cloned().ok_or_else(|| {
            runtime_error(
                call,
                &format!("função ou procedimento desconhecido: '{name}'"),
            )
        })?;
        if arguments.len() != routine.parameters.len() {
            return Err(runtime_error(
                call,
                &format!(
                    "'{}' espera {} argumento(s), mas recebeu {}",
                    routine.name,
                    routine.parameters.len(),
                    arguments.len()
                ),
            ));
        }
        if self.call_depth >= self.options.max_call_depth.min(32) {
            return Err(runtime_error(
                call,
                &format!(
                    "profundidade máxima de chamadas ({}) excedida",
                    self.options.max_call_depth.min(32)
                ),
            ));
        }

        let mut prepared_parameters = Vec::with_capacity(arguments.len());
        let mut required_slots = 0_usize;
        for (parameter, argument) in routine.parameters.iter().zip(arguments) {
            let binding = if parameter.by_reference {
                let (binding, slots) = self.reference_argument(argument)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                if binding.data_type != parameter.data_type
                    || binding.dimensions != parameter.bounds
                {
                    return Err(runtime_error(
                        argument,
                        "o argumento de 'var' precisa ter o mesmo tipo e limites do parâmetro",
                    ));
                }
                (binding, slots)
            } else if parameter.dimensions > 0 {
                let ExpressionKind::Identifier(name) = &argument.kind else {
                    return Err(runtime_error(
                        argument,
                        "parâmetro de vetor precisa receber uma variável vetorial",
                    ));
                };
                let source = self.environment.lookup(name, argument)?;
                if source.data_type != parameter.data_type || source.dimensions != parameter.bounds
                {
                    return Err(runtime_error(
                        argument,
                        "o argumento de vetor precisa ter o mesmo tipo e limites do parâmetro",
                    ));
                }
                let slots = match &*source.value.borrow() {
                    Value::Array(array) => array.elements.len(),
                    _ => {
                        return Err(runtime_error(
                            argument,
                            "parâmetro de vetor precisa receber uma variável vetorial",
                        ));
                    }
                };
                required_slots = required_slots
                    .checked_add(slots)
                    .ok_or_else(|| runtime_error(call, "limite de variáveis excedido"))?;
                self.environment.check_additional_slots(
                    required_slots,
                    self.options.max_variable_slots,
                    call.line,
                    call.column,
                )?;
                let value = source.value.borrow().clone();
                (
                    Binding {
                        data_type: source.data_type,
                        dimensions: source.dimensions.clone(),
                        value: Rc::new(RefCell::new(deep_copy_value(value))),
                    },
                    slots,
                )
            } else {
                if let ExpressionKind::Identifier(name) = &argument.kind {
                    if let Ok(source) = self.environment.lookup(name, argument) {
                        if matches!(&*source.value.borrow(), Value::Array(_)) {
                            return Err(runtime_error(
                                argument,
                                "o vetor precisa ser passado a um parâmetro vetorial ou indexado",
                            ));
                        }
                    }
                }
                let value = self.evaluate(argument)?;
                if self.stopped {
                    return Ok(Value::Void);
                }
                let value = value
                    .coerce_to(parameter.data_type)
                    .map_err(|message| runtime_error(argument, &message))?;
                required_slots = required_slots
                    .checked_add(1)
                    .ok_or_else(|| runtime_error(call, "limite de variáveis excedido"))?;
                (
                    Binding {
                        data_type: parameter.data_type,
                        dimensions: Vec::new(),
                        value: Rc::new(RefCell::new(deep_copy_value(value))),
                    },
                    1,
                )
            };
            prepared_parameters.push((parameter.name.clone(), binding));
        }
        for local in &routine.locals {
            required_slots = required_slots
                .checked_add(variable_slots(local)?)
                .ok_or_else(|| runtime_error(call, "limite de variáveis excedido"))?;
        }
        self.environment.check_additional_slots(
            required_slots,
            self.options.max_variable_slots,
            call.line,
            call.column,
        )?;
        self.environment.push_scope();
        self.call_depth += 1;
        let caller_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        let result = (|| {
            for (name, (binding, slots)) in prepared_parameters {
                self.environment.insert_binding(
                    name,
                    binding,
                    slots,
                    self.options.max_variable_slots,
                    call.line,
                    call.column,
                )?;
            }
            for local in &routine.locals {
                self.environment
                    .declare(local, self.options.max_variable_slots)?;
            }
            match self.execute_statements(&routine.body)? {
                Flow::Normal => {
                    if routine.kind == RoutineKind::Function {
                        Err(Diagnostic::new(
                            DiagnosticKind::Runtime,
                            format!("a função '{}' terminou sem 'retorne'", routine.name),
                            routine.line,
                            routine.column,
                        ))
                    } else {
                        Ok(Value::Void)
                    }
                }
                Flow::Break(line, column) => Err(Diagnostic::new(
                    DiagnosticKind::Runtime,
                    "'interrompa' não pode sair de uma rotina",
                    line,
                    column,
                )),
                Flow::Stop => {
                    self.stopped = true;
                    Ok(Value::Void)
                }
                Flow::Return(value, line, column) => {
                    match (routine.kind, routine.return_type, value) {
                        (RoutineKind::Procedure, _, Value::Void) => Ok(Value::Void),
                        (RoutineKind::Procedure, _, _) => Err(Diagnostic::new(
                            DiagnosticKind::Runtime,
                            "procedimentos não podem retornar um valor",
                            line,
                            column,
                        )),
                        (RoutineKind::Function, Some(return_type), value) => {
                            value.coerce_to(return_type).map_err(|message| {
                                Diagnostic::new(DiagnosticKind::Runtime, message, line, column)
                            })
                        }
                        (RoutineKind::Function, None, _) => Err(Diagnostic::new(
                            DiagnosticKind::Runtime,
                            "função sem tipo de retorno",
                            line,
                            column,
                        )),
                    }
                }
            }
        })();
        self.environment.pop_scope();
        self.call_depth -= 1;
        self.loop_depth = caller_loop_depth;
        result
    }

    pub(super) fn reference_argument(
        &mut self,
        expression: &Expression,
    ) -> Result<(Binding, usize), Diagnostic> {
        match &expression.kind {
            ExpressionKind::Identifier(name) => {
                let binding = self.environment.lookup(name, expression)?;
                Ok((binding.clone(), 0))
            }
            ExpressionKind::Index { name, indexes } => {
                let original = self.environment.lookup(name, expression)?.clone();
                let values = indexes
                    .iter()
                    .map(|index| self.evaluate_integer(index))
                    .collect::<Result<Vec<_>, _>>()?;
                if self.stopped {
                    return Ok((original, 0));
                }
                let cell = self
                    .environment
                    .index_cell(name, &values, expression, indexes)?;
                Ok((
                    Binding {
                        data_type: original.data_type,
                        dimensions: Vec::new(),
                        value: cell,
                    },
                    0,
                ))
            }
            _ => Err(runtime_error(
                expression,
                "argumento 'var' precisa ser uma variável",
            )),
        }
    }
}

fn deep_copy_value(value: Value) -> Value {
    match value {
        Value::Array(array) => Value::Array(ArrayValue {
            dimensions: array.dimensions,
            elements: array
                .elements
                .into_iter()
                .map(|cell| Rc::new(RefCell::new(deep_copy_value(cell.borrow().clone()))))
                .collect(),
        }),
        value => value,
    }
}
