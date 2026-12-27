pub fn formatar(hora: u16, minuto: u16, segundo: u16) -> String {
    format!("{hora:02}:{minuto:02}:{segundo:02}")
}

pub fn data(semana: u16, dia: u16, mes: u16) -> String {
    let dias = ["DOM", "SEG", "TER", "QUA", "QUI", "SEX", "SÁB"];
    let meses = [
        "JAN", "FEV", "MAR", "ABR", "MAI", "JUN", "JUL", "AGO", "SET", "OUT", "NOV", "DEZ",
    ];
    format!(
        "{}  {dia:02} {}",
        dias[semana as usize],
        meses[mes as usize - 1]
    )
}

#[test]
fn formatos() {
    assert_eq!(formatar(0, 3, 7), "00:03:07");
    assert_eq!(data(6, 26, 12), "SÁB  26 DEZ");
}
