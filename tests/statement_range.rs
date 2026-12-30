use potoo_visualg_interpreter::statement_range;

fn selected(source: &str, line: usize, column: usize) -> Option<&str> {
    statement_range(source, line, column).map(|range| &source[range])
}

#[test]
fn selects_invalid_tokens_after_unicode_with_universal_line_endings() {
    let source = "algoritmo \"ação\"\r\ninicio\r  ação @\rfimalgoritmo";
    assert_eq!(selected(source, 3, 8), Some("ação @"));
    assert_eq!(selected(source, 4, 1), Some("fimalgoritmo"));
}

#[test]
fn groups_multiline_expressions_while_ignoring_doubled_quotes_and_comments() {
    let source = "escreval(\"fimse \"\"// literal fimpara\"\"\") // fimse\n escreval(\r\n  1 +\r\n  @\r\n )\r\nfimalgoritmo";
    assert_eq!(
        selected(source, 1, 15),
        Some("escreval(\"fimse \"\"// literal fimpara\"\"\")")
    );
    assert_eq!(
        selected(source, 4, 3),
        Some("escreval(\r\n  1 +\r\n  @\r\n )")
    );
    assert_eq!(selected(source, 6, 1), Some("fimalgoritmo"));
}

#[test]
fn rejects_unbalanced_expressions_without_hiding_later_valid_lines() {
    assert_eq!(selected("escreval(\n @\n", 2, 2), None);
    assert_eq!(
        selected("@\nescreval(\"ação\")", 2, 5),
        Some("escreval(\"ação\")")
    );
    assert_eq!(selected("inicio", 0, 1), None);
}
