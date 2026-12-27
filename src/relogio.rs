// Desafio: acrescente os segundos ao horário usando dois dígitos.
pub fn formatar(hora: u16, minuto: u16, segundo: u16) -> String {
    format!("{hora:02}:{minuto:02}:{segundo:02}")
}
