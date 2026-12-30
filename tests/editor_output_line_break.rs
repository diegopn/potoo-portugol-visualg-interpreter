use potoo_visualg_interpreter::editor_output_line_break;

#[test]
fn identifies_native_output_commands() {
    assert_eq!(editor_output_line_break("escreva"), Some(false));
    assert_eq!(editor_output_line_break("ESCREVAL"), Some(true));
    assert_eq!(editor_output_line_break("leia"), None);
}
