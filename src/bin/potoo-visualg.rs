use std::{
    fs,
    io::{self, BufRead, BufWriter, Write},
    process::ExitCode,
};

use potoo_visualg_interpreter::RuntimeIo;

struct ConsoleIo<W: Write>(BufWriter<W>, Option<io::Error>);

impl<W: Write> ConsoleIo<W> {
    fn flush_output(&mut self) -> io::Result<()> {
        if let Some(error) = self.1.take() {
            return Err(error);
        }
        self.0.flush()
    }
}

impl<W: Write> RuntimeIo for ConsoleIo<W> {
    fn write(&mut self, text: &str) {
        if self.1.is_none() {
            self.1 = self.0.write_all(text.as_bytes()).err();
        }
    }

    fn stop_polling_enabled(&self) -> bool {
        false
    }

    fn read_line(
        &mut self,
        prompt: &potoo_visualg_interpreter::InputPrompt,
    ) -> Result<String, String> {
        self.flush_output().map_err(|error| error.to_string())?;
        eprint!("{}: ", prompt.variable_name);
        read_console_line()
    }
}

fn read_console_line() -> Result<String, String> {
    let mut input = String::new();
    if io::stdin()
        .lock()
        .read_line(&mut input)
        .map_err(|error| error.to_string())?
        == 0
    {
        return Err("standard input is closed".to_owned());
    }
    Ok(input.trim_end_matches(['\r', '\n']).to_owned())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os();
    let program = arguments.next().unwrap_or_default();
    let Some(source_path) = arguments.next() else {
        eprintln!(
            "Usage: {} <source-file>",
            std::path::Path::new(&program).display()
        );
        return ExitCode::FAILURE;
    };
    if arguments.next().is_some() {
        eprintln!(
            "Usage: {} <source-file>",
            std::path::Path::new(&program).display()
        );
        return ExitCode::FAILURE;
    }

    let source = match fs::read_to_string(&source_path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!(
                "cannot read {}: {error}",
                std::path::Path::new(&source_path).display()
            );
            return ExitCode::FAILURE;
        }
    };

    let stdout = io::stdout();
    let mut console = ConsoleIo(BufWriter::new(stdout.lock()), None);
    let execution = potoo_visualg_interpreter::execute(&source, &mut console);
    if let Err(error) = console.flush_output() {
        eprintln!("cannot flush standard output: {error}");
        return ExitCode::FAILURE;
    }

    match execution {
        Ok(_) => ExitCode::SUCCESS,
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprintln!("{diagnostic}");
            }
            ExitCode::FAILURE
        }
    }
}
