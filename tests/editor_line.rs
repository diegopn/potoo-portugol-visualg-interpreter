use potoo_visualg_interpreter::{EditorConstruct as C, editor_line, parse};

#[test]
fn inspects_bounds_reference_parameters_and_nested_returns() {
    let source = r#"algoritmo "limites"
funcao soma(var dados: vetor[-2..1, 4..6] de inteiro): inteiro
var
  local: vetor[0..2] de inteiro
inicio
  se verdadeiro entao
    retorne dados[-2, 4]
  fimse
fimfuncao
inicio
  escreva(soma)
fimalgoritmo"#;
    let program = parse(source).expect("valid program");
    let function = editor_line(&program, source, 2).unwrap();
    assert_eq!(function.construct, C::Function);
    assert!(function.parameters[0].by_reference);
    assert_eq!(function.parameters[0].dimensions[0].lower_bound, Some(-2));
    assert_eq!(function.parameters[0].dimensions[1].upper_bound, Some(6));
    assert_eq!(
        editor_line(&program, source, 4).unwrap().variables[0].name,
        "local"
    );
    let returned = editor_line(&program, source, 7).unwrap();
    assert_eq!(returned.construct, C::Return);
    assert_eq!(returned.return_type.as_deref(), Some("inteiro"));
    assert!(editor_line(&program, source, 8).is_none());
}

#[test]
fn header_lookup_respects_comments_and_line_bounds() {
    let source = "// algoritmo falso\r\n  ALGORITMO \"ação\"\r\ninicio\r\nfimalgoritmo\r\n";
    let program = parse(source).expect("valid program");
    assert!(editor_line(&program, source, 0).is_none());
    assert!(editor_line(&program, source, 1).is_none());
    let header = editor_line(&program, source, 2).unwrap();
    assert_eq!((header.construct, header.column), (C::Program, 3));
    assert!(editor_line(&program, source, 6).is_none());
    let with_invalid_tail = format!("{source}@ \"incompleto");
    assert_eq!(
        editor_line(&program, &with_invalid_tail, 2)
            .unwrap()
            .construct,
        C::Program
    );
}
