use potoo_visualg_interpreter::editor_declared_identifiers;

#[test]
fn completion_preserves_groups_parameters_and_incomplete_prefixes() {
    let complete = "algoritmo \"teste\"\nvar\n a, b: inteiro\nprocedimento mostrar(x: inteiro)\nvar\n y: inteiro\ninicio\n escreval(x)\nfimprocedimento\ninicio\n mostrar(a)\nfimalgoritmo";
    assert_eq!(
        editor_declared_identifiers(complete),
        ["a", "b", "mostrar", "x", "y"]
    );
    let incomplete = "algoritmo \"teste\"\nvar\na, b: inteiro\nc: ";
    assert_eq!(editor_declared_identifiers(incomplete), ["a", "b"]);
}

#[test]
fn completion_deduplicates_case_variants_in_source_order() {
    let source = "algoritmo \"teste\"\nvar\n Valor: inteiro\nprocedimento mostrar(valor: inteiro)\ninicio\n escreval(valor)\nfimprocedimento\ninicio\n mostrar(1)\nfimalgoritmo";
    assert_eq!(editor_declared_identifiers(source), ["valor", "mostrar"]);
}
