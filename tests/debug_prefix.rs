use potoo_visualg_interpreter::{complete_debug_prefix, parse};

#[test]
fn closes_only_safe_scopes_and_rechecks_the_result() {
    let prefix = "algoritmo \"teste\"\ninicio\n se verdadeiro entao\n  escreval(\"antes\")";
    assert!(parse(prefix).is_err());
    let completed = complete_debug_prefix(prefix).expect("conditional and main can be closed");
    assert!(completed.starts_with(prefix));
    assert!(parse(&completed).is_ok(), "{completed}");
}

#[test]
fn rejects_open_loops_routines_and_expressions() {
    for prefix in [
        "algoritmo \"teste\"\ninicio\n enquanto verdadeiro faca\n escreval(\"x\")",
        "algoritmo \"teste\"\nvar\ni: inteiro\ninicio\n para i de 1 ate 2 faca\n escreval(\"x\")",
        "algoritmo \"teste\"\ninicio\n repita\n escreval(\"x\")",
        "algoritmo \"teste\"\nprocedimento f()\ninicio\n escreval(\"x\")",
        "algoritmo \"teste\"\ninicio\n escreval(1 +",
        "algoritmo \"teste\"\ninicio\n escreval(\"x\") @",
    ] {
        assert!(complete_debug_prefix(prefix).is_none(), "{prefix}");
    }
}

#[test]
fn keeps_completed_loops_without_synthesizing_a_loop_end() {
    let prefix = "algoritmo \"teste\"\ninicio\n enquanto falso faca\n escreval(\"x\")\n fimenquanto\n escreval(\"y\")";
    let completed = complete_debug_prefix(prefix).expect("completed loop is valid");
    assert!(completed.starts_with(prefix));
    assert!(parse(&completed).is_ok(), "{completed}");
}
