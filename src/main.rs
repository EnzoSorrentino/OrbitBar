#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::io::Result<()> {
    let largura = 840;
    let altura = 36;
    let visivel = true;

    if visivel {
        println!("OrbitBar v{} iniciando!", env!("CARGO_PKG_VERSION"));
        orbitbar::abrir(largura, altura)?;
    }
    Ok(())
}
