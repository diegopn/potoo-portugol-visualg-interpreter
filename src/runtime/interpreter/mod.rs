use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::ast::{
    Expression, ExpressionKind, FormattedExpression, NumericConstant, Program, Routine,
    RoutineKind, Statement, StatementKind, Type,
};
use crate::environment::{Binding, Environment, variable_slots};
use crate::value::{ArrayValue, Value};
use crate::{
    ControlAction, DataType, Diagnostic, DiagnosticKind, ExecutionEvent, ExecutionOptions,
    InputPrompt, PauseReason, RuntimeIo, SourceLocation, VariableSnapshot,
};

mod calls;
mod expressions;
mod input;
mod operators;
mod statements;

use operators::{apply_binary, apply_unary, checked_real, compare_values};

enum Flow {
    Normal,
    Return(Value, usize, usize),
    Break(usize, usize),
    Stop,
}

pub(crate) struct Interpreter<'a> {
    program: Program,
    routines: HashMap<String, Rc<Routine>>,
    environment: Environment,
    io: &'a mut dyn RuntimeIo,
    options: ExecutionOptions,
    debugging: bool,
    stop_polling: bool,
    steps: u64,
    output_bytes: usize,
    call_depth: usize,
    loop_depth: usize,
    random_range: Option<(NumericConstant, NumericConstant)>,
    data_path: Option<String>,
    data_lines: Vec<String>,
    data_index: usize,
    record_data: bool,
    file_bytes: usize,
    echo_input: bool,
    timer_millis: Option<u64>,
    total_wait_millis: u64,
    chronometer: Option<Instant>,
    step_next: bool,
    stopped: bool,
}

impl<'a> Interpreter<'a> {
    pub(crate) fn new(
        mut program: Program,
        io: &'a mut dyn RuntimeIo,
        options: ExecutionOptions,
    ) -> Self {
        let routines = std::mem::take(&mut program.routines)
            .into_iter()
            .map(|routine| (routine.name.clone(), Rc::new(routine)))
            .collect();
        let debugging = io.is_debugging();
        let stop_polling = io.stop_polling_enabled();
        Self {
            program,
            routines,
            environment: Environment::new(),
            io,
            options,
            debugging,
            stop_polling,
            steps: 0,
            output_bytes: 0,
            call_depth: 0,
            loop_depth: 0,
            random_range: None,
            data_path: None,
            data_lines: Vec::new(),
            data_index: 0,
            record_data: false,
            file_bytes: 0,
            echo_input: false,
            timer_millis: None,
            total_wait_millis: 0,
            chronometer: None,
            step_next: false,
            stopped: false,
        }
    }

    pub(crate) fn execute(mut self) -> Result<(), Vec<Diagnostic>> {
        let file_declaration = self.program.arquivo.clone();
        if let Some(declaration) = &file_declaration {
            let path = declaration.path.clone();
            self.data_path = Some(path.clone());
            let lines = self.io.read_data_file(&path).map_err(|message| {
                vec![Diagnostic::new(
                    DiagnosticKind::Runtime,
                    format!("não foi possível ler o arquivo de dados: {message}"),
                    declaration.line,
                    declaration.column,
                )]
            })?;
            if let Some(lines) = lines {
                self.file_bytes = lines.iter().fold(0_usize, |bytes, line| {
                    bytes.saturating_add(line.len().saturating_add(1))
                });
                if self.file_bytes > self.options.max_file_bytes {
                    return Err(vec![Diagnostic::new(
                        DiagnosticKind::Runtime,
                        format!(
                            "arquivo de dados excede o limite de {} bytes",
                            self.options.max_file_bytes
                        ),
                        declaration.line,
                        declaration.column,
                    )]);
                }
                self.data_lines = lines;
            } else {
                self.record_data = true;
            }
        }
        for variable in &self.program.globals {
            self.environment
                .declare(variable, self.options.max_variable_slots)
                .map_err(|diagnostic| vec![diagnostic])?;
        }
        if self.record_data {
            let declaration = file_declaration
                .as_ref()
                .expect("recording requires an arquivo declaration");
            self.io
                .create_data_file(&declaration.path)
                .map_err(|message| {
                    vec![Diagnostic::new(
                        DiagnosticKind::Runtime,
                        format!("não foi possível criar o arquivo de dados: {message}"),
                        declaration.line,
                        declaration.column,
                    )]
                })?;
        }
        let statements = std::mem::take(&mut self.program.statements);
        match self.execute_statements(&statements) {
            Ok(Flow::Normal) => Ok(()),
            Ok(Flow::Return(_, line, column)) => Err(vec![Diagnostic::new(
                DiagnosticKind::Runtime,
                "'retorne' não pode aparecer fora de uma função",
                line,
                column,
            )]),
            Ok(Flow::Break(line, column)) => Err(vec![Diagnostic::new(
                DiagnosticKind::Runtime,
                "'interrompa' só pode ser usado dentro de um laço",
                line,
                column,
            )]),
            Ok(Flow::Stop) => Ok(()),
            Err(diagnostic) => Err(vec![diagnostic]),
        }
    }
}

pub(crate) fn runtime_error(location: &impl HasLocation, message: &str) -> Diagnostic {
    Diagnostic::new(
        DiagnosticKind::Runtime,
        message,
        location.line(),
        location.column(),
    )
}

pub(crate) trait HasLocation {
    fn line(&self) -> usize;
    fn column(&self) -> usize;
}

impl HasLocation for Expression {
    fn line(&self) -> usize {
        self.line
    }
    fn column(&self) -> usize {
        self.column
    }
}

impl HasLocation for Statement {
    fn line(&self) -> usize {
        self.line
    }
    fn column(&self) -> usize {
        self.column
    }
}
