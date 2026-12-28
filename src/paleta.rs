//! Paleta da capa de mídia. Canais de entrada em BGRA, saída em ARGB.
fn misturar(base: u32, alvo: u32, peso: f32) -> u32 {
    let mut cor = base.to_be_bytes();
    let outro = alvo.to_be_bytes();
    for i in 1..4 {
        let v = f32::from(cor[i]);
        cor[i] = (v + (f32::from(outro[i]) - v) * peso).round() as u8;
    }
    u32::from_be_bytes(cor)
}

pub fn fundo(fundo: u32, acento: u32) -> u32 {
    misturar(fundo, acento, 0.095)
}

fn luminancia(cor: u32) -> f32 {
    let [_, r, g, b] = cor.to_be_bytes();
    let linear = |c: u8| {
        let v = f32::from(c) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn extrair(pixels: &[u8]) -> Option<u32> {
    // Agrupar por matiz evita misturar cores complementares em cinza.
    let mut tons = [[0f32; 4]; 24];
    for p in pixels.chunks_exact(4) {
        if p[3] < 80 {
            continue;
        }
        let canal = |v: u8| (f32::from(v) / f32::from(p[3])).min(1.);
        let (r, g, b) = (canal(p[2]), canal(p[1]), canal(p[0]));
        let max = r.max(g).max(b);
        let c = max - r.min(g).min(b);
        if c < 0.08 {
            continue;
        }
        let matiz = if max == r {
            (g - b) / c
        } else if max == g {
            2. + (b - r) / c
        } else {
            4. + (r - g) / c
        };
        let grupo = (matiz * 4.).round().rem_euclid(24.) as usize;
        let peso = c * f32::from(p[3]);
        for (soma, canal) in tons[grupo].iter_mut().zip([1., r, g, b]) {
            *soma += peso * canal;
        }
    }
    let [peso, r, g, b] = tons.into_iter().max_by(|a, b| a[0].total_cmp(&b[0]))?;
    if peso <= 0. {
        return None;
    }
    // Normalizar o brilho preserva o matiz. Clarear até ter contraste nos temas escuros.
    let maior = r.max(g).max(b);
    let canal = |v: f32| (v * 245. / maior).round() as u8;
    let rgb = u32::from_be_bytes([255, canal(r), canal(g), canal(b)]);
    (0..=20)
        .map(|i| misturar(rgb, 0xffffffff, i as f32 / 20.))
        .find(|&v| luminancia(v) >= 0.40)
}

#[test]
fn distingue_bgra_ignora_neutros_e_preserva_alpha() {
    assert_eq!(extrair(&[12, 12, 12, 255, 255, 0, 0, 0]), None);
    let cor = extrair(&[0, 0, 120, 128, 220, 220, 220, 255]).unwrap();
    let [a, r, g, b] = cor.to_be_bytes();
    assert_eq!(a, 255);
    assert!(r > g && r > b);
    assert_eq!(fundo(0xf5080808, cor) >> 24, 0xf5);
}
#[test]
fn contraste_nos_temas_escuros() {
    for p in [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [20, 50, 30, 255],
    ] {
        let v = extrair(&p).unwrap();
        for tema in [0xff080808, 0xff161c21, 0xff241f36, 0xff231817, 0xff0b1d34] {
            let contraste = (luminancia(v) + 0.05) / (luminancia(fundo(tema, v)) + 0.05);
            assert!(contraste >= 4.5);
        }
    }
}
