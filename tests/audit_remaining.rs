use potoo_visualg_interpreter::{InputPrompt, RuntimeIo, execute};

#[derive(Default)]
struct Output(String);
impl RuntimeIo for Output {
    fn write(&mut self, text: &str) {
        self.0.push_str(text);
    }
    fn read_line(&mut self, _: &InputPrompt) -> Result<String, String> {
        Err("sem entrada".into())
    }
}

#[test]
fn promotes_numeric_assignments_and_exp() {
    let mut output = Output::default();
    execute("algoritmo \"a\"\nvar\nr: real\ninicio\nr <- 2\nescreval(r, \"|\", Exp(2, 3))\nfimalgoritmo", &mut output).unwrap();
    assert_eq!(output.0, " 2| 8\n");
    for value in ["\"2\"", "verdadeiro"] {
        let source = format!("algoritmo \"a\"\nvar\nr: real\ninicio\nr <- {value}\nfimalgoritmo");
        assert!(execute(&source, &mut Output::default()).is_err());
    }
}

#[test]
fn resolves_declared_symbols_before_builtins() {
    let source = "algoritmo \"a\"\nvar\npi: inteiro\nfuncao abs(x: inteiro): inteiro\ninicio\nretorne 99\nfimfuncao\ninicio\npi <- 7\nescreval(pi, \"|\", abs(-2))\nfimalgoritmo";
    let mut output = Output::default();
    execute(source, &mut output).unwrap();
    assert_eq!(output.0, " 7| 99\n");
}

#[test]
fn rejects_non_commands_and_procedures_in_expressions_before_effects() {
    for command in ["1 + 2", "x = 5", "escreval(p())"] {
        let source = format!(
            "algoritmo \"a\"\nvar\nx: inteiro\nprocedimento p()\ninicio\nescreva(\"efeito\")\nfimprocedimento\ninicio\n{command}\nfimalgoritmo"
        );
        let mut output = Output::default();
        assert!(execute(&source, &mut output).is_err(), "{command}");
        assert!(output.0.is_empty(), "{command}");
    }
    let mut output = Output::default();
    execute("algoritmo \"a\"\nprocedimento p()\ninicio\nescreva(\"ok\")\nfimprocedimento\ninicio\np()\nfimalgoritmo", &mut output).unwrap();
    assert_eq!(output.0, "ok");
}
