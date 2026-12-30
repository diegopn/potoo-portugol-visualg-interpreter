use potoo_visualg_interpreter::{editor_expression, editor_line, parse};
#[test]
fn loop_inspection() {
    let s = "algoritmo \"aula\"\nvar\nidade: inteiro\ninicio\nenquanto idade > (-1) faca\n idade <- idade - 1\nfimenquanto\nfimalgoritmo";
    let p = parse(s).unwrap();
    let l = editor_line(&p, s, 5);
    let e = editor_expression(s, 5, 1);
    assert!(l.is_some(), "{l:?} {e:?}");
    assert!(e.is_some(), "{l:?} {e:?}");
}
