use std::cell::Cell;

#[derive(Clone, Copy)]
pub struct Tema {
    pub destaque: u32,
    pub fundo: u32,
    pub texto: u32,
    pub suave: u32,
}

const CORES: [Tema; 4] = [
    Tema {
        destaque: 0xcaed76,
        fundo: 0x211c16,
        texto: 0xfdf9f5,
        suave: 0xc5b8ac,
    },
    Tema {
        destaque: 0xffb6ca,
        fundo: 0x361f24,
        texto: 0xfff6fc,
        suave: 0xe5c7d2,
    },
    Tema {
        destaque: 0x70b5ff,
        fundo: 0x171823,
        texto: 0xf4faff,
        suave: 0xbcc9dc,
    },
    Tema {
        destaque: 0xffce87,
        fundo: 0x341d0b,
        texto: 0xfffaf0,
        suave: 0xeed3ae,
    },
];
thread_local! {
    static INDICE:Cell<usize>=const{Cell::new(0)};
    pub static ATUAL:Cell<Tema>=const{Cell::new(CORES[0])};
}

fn personalizar(mut tema: Tema, arquivo: &str) -> Tema {
    for linha in arquivo.lines() {
        let Some((campo, valor)) = linha.split_once('=') else {
            continue;
        };
        let hex = valor.trim().trim_start_matches('#');
        if hex.len() != 6 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(rgb) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        let cor = rgb.swap_bytes() >> 8;
        match campo.trim() {
            "destaque" => tema.destaque = cor,
            "fundo" => tema.fundo = cor,
            "texto" => tema.texto = cor,
            "suave" => tema.suave = cor,
            _ => {}
        }
    }
    tema
}
pub fn carregar() {
    INDICE.set(0);
    let arquivo = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::read_to_string(p.with_file_name("orbitbar.ini")).ok())
        .unwrap_or_default();
    ATUAL.set(personalizar(CORES[0], &arquivo));
}
pub fn alternar() {
    let i = (INDICE.get() + 1) % CORES.len();
    if i == 0 {
        carregar()
    } else {
        INDICE.set(i);
        ATUAL.set(CORES[i]);
    }
}
#[test]
fn converte_rgb_e_ignora_erros() {
    let t = personalizar(CORES[0], "destaque=#FFAA11\nfundo=teste");
    assert_eq!(t.destaque, 0x11aaff);
    assert_eq!(t.fundo, CORES[0].fundo);
}
