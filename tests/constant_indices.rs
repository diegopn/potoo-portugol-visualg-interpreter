use potoo_visualg_interpreter::constant_index_violations;

#[test]
fn checks_literal_indices_using_native_declarations() {
    let source = "algoritmo \"teste\"\nvar\ndados: vetor[1..3, 2..4] de inteiro\ninicio\nescreva(dados[0, 5])\nfimalgoritmo";
    let violations = constant_index_violations(source);
    assert_eq!(
        violations
            .iter()
            .map(|v| (v.index, v.lower_bound, v.upper_bound))
            .collect::<Vec<_>>(),
        [(0, 1, 3), (5, 2, 4)]
    );
    assert!(
        violations
            .iter()
            .all(|v| v.name == "dados" && v.line > 0 && v.column > 0)
    );
}

#[test]
fn incomplete_sources_and_non_indices_do_not_produce_findings() {
    assert!(constant_index_violations("dados[999]").is_empty());
    let source = "algoritmo \"teste\"\nvar\ndados: vetor[1..3, 2..4] de inteiro\ninicio\nescreva(dados[0, 5])\nfimalgoritmo";
    let valid = source
        .replace("dados[3][4]", "dados[1][1]")
        .replace("dados[0, 5]", "dados[1, 2]");
    assert!(constant_index_violations(&valid).is_empty());
}

#[test]
fn reports_the_original_case_of_a_case_insensitive_access() {
    let source = "algoritmo \"limites\"\nvar\ndados: vetor[2..5] de inteiro\ninicio\nescreval(DADOS[6])\nfimalgoritmo";
    let violations = constant_index_violations(source);
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert_eq!(violations[0].name, "DADOS");
    assert_eq!((violations[0].line, violations[0].column), (5, 10));
}
