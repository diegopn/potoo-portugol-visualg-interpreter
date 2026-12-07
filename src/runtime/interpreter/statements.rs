use super::*;

impl<'a> Interpreter<'a> {
    pub(super) fn execute_statements(
        &mut self,
        statements: &[Statement],
    ) -> Result<Flow, Diagnostic> {
        for statement in statements {
            match self.execute_statement(statement)? {
                Flow::Normal => {}
                flow @ (Flow::Return(_, _, _) | Flow::Break(_, _) | Flow::Stop) => return Ok(flow),
            }
        }
        Ok(Flow::Normal)
    }

    pub(super) fn execute_statement(&mut self, statement: &Statement) -> Result<Flow, Diagnostic> {
        if self.stopped {
            return Ok(Flow::Stop);
        }
        self.tick(statement)?;
        if self.stopped {
            return Ok(Flow::Stop);
        }
        if self.before_statement(statement)? {
            return Ok(Flow::Stop);
        }
        match &statement.kind {
            StatementKind::Write { newline, values } => {
                for formatted in values {
                    self.write_formatted(formatted, statement)?;
                    if self.stopped {
                        return Ok(Flow::Stop);
                    }
                }
                if *newline && !self.stopped {
                    self.write_output("\n", statement)?;
                }
                Ok(Flow::Normal)
            }
            StatementKind::Read(expressions) => {
                for expression in expressions {
                    self.read_into(expression)?;
                    if self.stopped {
                        return Ok(Flow::Stop);
                    }
                }
                Ok(Flow::Normal)
            }
            StatementKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let value = self.evaluate(condition)?;
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                let Value::Logical(condition_value) = value else {
                    return Err(runtime_error(
                        condition,
                        "a condição de 'se' precisa ser lógica",
                    ));
                };
                if condition_value {
                    self.execute_statements(then_branch)
                } else {
                    self.execute_statements(else_branch)
                }
            }
            StatementKind::Choice {
                expression,
                cases,
                default,
            } => {
                let selected = self.evaluate(expression)?;
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                for case in cases {
                    for value in &case.values {
                        let candidate = self.evaluate(value)?;
                        if self.stopped {
                            return Ok(Flow::Stop);
                        }
                        if matches!(
                            compare_values(selected.clone(), "=", candidate, expression)?,
                            Value::Logical(true)
                        ) {
                            return self.execute_statements(&case.body);
                        }
                    }
                }
                self.execute_statements(default)
            }
            StatementKind::While { condition, body } => {
                let mut first_iteration = true;
                loop {
                    if !first_iteration {
                        self.tick(statement)?;
                        if self.stopped || self.before_statement(statement)? {
                            return Ok(Flow::Stop);
                        }
                    }
                    first_iteration = false;
                    let condition_value = self.evaluate(condition)?;
                    if self.stopped {
                        return Ok(Flow::Stop);
                    }
                    match condition_value {
                        Value::Logical(true) => {}
                        Value::Logical(false) => break,
                        _ => {
                            return Err(runtime_error(
                                condition,
                                "a condição de 'enquanto' precisa ser lógica",
                            ));
                        }
                    }
                    self.loop_depth += 1;
                    let result = self.execute_statements(body);
                    self.loop_depth -= 1;
                    match result? {
                        Flow::Normal => {}
                        Flow::Break(_, _) => break,
                        Flow::Stop => return Ok(Flow::Stop),
                        flow @ Flow::Return(_, _, _) => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }
            StatementKind::Repeat { body, condition } => {
                let mut first_iteration = true;
                loop {
                    if !first_iteration {
                        self.tick(statement)?;
                        if self.stopped || self.before_statement(statement)? {
                            return Ok(Flow::Stop);
                        }
                    }
                    first_iteration = false;
                    self.loop_depth += 1;
                    let result = self.execute_statements(body);
                    self.loop_depth -= 1;
                    match result? {
                        Flow::Normal => {}
                        Flow::Break(_, _) => break,
                        Flow::Stop => return Ok(Flow::Stop),
                        flow @ Flow::Return(_, _, _) => return Ok(flow),
                    }
                    if let Some(condition) = condition {
                        let condition_value = self.evaluate(condition)?;
                        if self.stopped {
                            return Ok(Flow::Stop);
                        }
                        match condition_value {
                            Value::Logical(true) => break,
                            Value::Logical(false) => {}
                            _ => {
                                return Err(runtime_error(
                                    condition,
                                    "a condição de 'ate' precisa ser lógica",
                                ));
                            }
                        }
                    }
                }
                Ok(Flow::Normal)
            }
            StatementKind::For {
                variable,
                start,
                end,
                step,
                body,
            } => {
                let start = self.evaluate_integer(start)?;
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                let end = self.evaluate_integer(end)?;
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                let step = match step {
                    Some(step) => self.evaluate_integer(step)?,
                    None => 1,
                };
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                if step == 0 {
                    return Err(runtime_error(
                        statement,
                        "o passo de 'para' não pode ser zero",
                    ));
                }
                let target = Expression {
                    kind: ExpressionKind::Identifier(variable.clone()),
                    line: statement.line,
                    column: statement.column,
                };
                let (cell, data_type) = self.locate_cell(&target)?;
                if data_type != Type::Integer {
                    return Err(runtime_error(
                        &target,
                        "a variável de 'para' precisa ser inteira",
                    ));
                }
                *cell.borrow_mut() = Value::Integer(start);
                let mut first_iteration = true;
                loop {
                    if !first_iteration {
                        self.tick(statement)?;
                        if self.stopped || self.before_statement(statement)? {
                            return Ok(Flow::Stop);
                        }
                    }
                    first_iteration = false;
                    let value = {
                        let current = cell.borrow();
                        let Value::Integer(value) = &*current else {
                            unreachable!("a para counter is checked to be inteiro before the loop")
                        };
                        *value
                    };
                    if !(if step > 0 { value <= end } else { value >= end }) {
                        break;
                    }
                    self.loop_depth += 1;
                    let result = self.execute_statements(body);
                    self.loop_depth -= 1;
                    match result? {
                        Flow::Normal => {}
                        Flow::Break(_, _) => break,
                        Flow::Stop => return Ok(Flow::Stop),
                        flow @ Flow::Return(_, _, _) => return Ok(flow),
                    }
                    let next_value = {
                        let current = cell.borrow();
                        let Value::Integer(value) = &*current else {
                            unreachable!("the para counter keeps its declared integer type")
                        };
                        value.checked_add(step)
                    };
                    let Some(next_value) = next_value else {
                        break;
                    };
                    *cell.borrow_mut() = Value::Integer(next_value);
                }
                Ok(Flow::Normal)
            }
            StatementKind::Break => {
                if self.loop_depth == 0 {
                    return Err(runtime_error(
                        statement,
                        "'interrompa' só pode ser usado dentro de um laço",
                    ));
                }
                Ok(Flow::Break(statement.line, statement.column))
            }
            StatementKind::Return(value) => {
                let value = match value {
                    Some(expression) => self.evaluate(expression)?,
                    None => Value::Void,
                };
                if self.stopped {
                    return Ok(Flow::Stop);
                }
                Ok(Flow::Return(value, statement.line, statement.column))
            }
            StatementKind::Expression(expression) => {
                self.evaluate(expression)?;
                if self.stopped {
                    Ok(Flow::Stop)
                } else {
                    Ok(Flow::Normal)
                }
            }
            StatementKind::Aleatorio {
                enabled,
                minimum,
                maximum,
            } => {
                self.random_range = enabled.then_some((*minimum, *maximum));
                Ok(Flow::Normal)
            }
            StatementKind::Timer(millis) => {
                self.timer_millis = *millis;
                Ok(Flow::Normal)
            }
            StatementKind::Pause | StatementKind::Debug(_) => Ok(Flow::Normal),
            StatementKind::Echo(enabled) => {
                self.echo_input = *enabled;
                Ok(Flow::Normal)
            }
            StatementKind::Chronometer(enabled) => {
                if *enabled {
                    self.chronometer = Some(Instant::now());
                    self.write_output("Cronômetro iniciado.\n", statement)?;
                } else if let Some(start) = self.chronometer.take() {
                    let elapsed = start.elapsed();
                    let seconds = elapsed.as_secs();
                    let millis = elapsed.subsec_millis();
                    self.write_output(&format!("Cronômetro terminado. Tempo decorrido: {seconds} segundo(s) e {millis} ms\n"), statement)?;
                }
                Ok(Flow::Normal)
            }
            StatementKind::ClearScreen => {
                self.io.clear_screen();
                Ok(Flow::Normal)
            }
        }
    }

    pub(super) fn before_statement(&mut self, statement: &Statement) -> Result<bool, Diagnostic> {
        if let Some(millis) = self.timer_millis {
            self.io.on_line_changed(statement.line);
            let total = self.total_wait_millis.saturating_add(millis);
            if total > self.options.max_wait_millis {
                return Err(runtime_error(
                    statement,
                    &format!(
                        "programa excede o limite total de espera ({} ms)",
                        self.options.max_wait_millis
                    ),
                ));
            }
            self.total_wait_millis = total;
            self.io
                .wait(Duration::from_millis(millis))
                .map_err(|message| {
                    runtime_error(statement, &format!("falha durante 'timer': {message}"))
                })?;
        }
        let pause_reason = match &statement.kind {
            StatementKind::Pause => Some(PauseReason::Pause),
            StatementKind::Debug(condition) => {
                let value = self.evaluate(condition)?;
                if self.stopped {
                    return Ok(true);
                }
                match value {
                    Value::Logical(true) => Some(PauseReason::Debug),
                    Value::Logical(false) => None,
                    _ => {
                        return Err(runtime_error(
                            condition,
                            "a condição de 'debug' precisa ser lógica",
                        ));
                    }
                }
            }
            _ => None,
        };
        if self.stopped {
            return Ok(true);
        }
        let step_pause = self.step_next;
        if self.debugging || pause_reason.is_some() || step_pause {
            let event = ExecutionEvent {
                location: SourceLocation {
                    line: statement.line,
                    column: statement.column,
                },
                variables: self
                    .environment
                    .snapshot()
                    .into_iter()
                    .map(|(name, value)| VariableSnapshot { name, value })
                    .collect(),
                pause_reason: pause_reason.or(step_pause.then_some(PauseReason::Step)),
            };
            let action = self.io.on_execution_event(&event).map_err(|message| {
                runtime_error(
                    statement,
                    &format!("falha no controle de execução: {message}"),
                )
            })?;
            match action {
                ControlAction::Continue => self.step_next = false,
                ControlAction::Step => self.step_next = true,
                ControlAction::Stop => {
                    self.stopped = true;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn tick(&mut self, statement: &Statement) -> Result<(), Diagnostic> {
        if self.stop_polling && self.io.should_stop() {
            self.stopped = true;
            return Ok(());
        }
        self.steps = self.steps.saturating_add(1);
        if self.steps > self.options.max_steps {
            return Err(runtime_error(
                statement,
                &format!(
                    "programa excedeu o limite de passos ({})",
                    self.options.max_steps
                ),
            ));
        }
        Ok(())
    }
}
