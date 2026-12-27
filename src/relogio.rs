pub fn compacto(hora: u16, minuto: u16, semana: u16, dia: u16) -> (String, String) {
    let dias = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];
    (
        format!("{hora:02}:{minuto:02}"),
        format!("{} {dia:02}", dias[semana as usize]),
    )
}
#[test]
fn abrevia_data() {
    assert_eq!(compacto(9, 3, 6, 1), ("09:03".into(), "sáb. 01".into()));
}
