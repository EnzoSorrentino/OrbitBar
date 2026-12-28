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

use std::{
    cell::RefCell,
    sync::{Arc, Weak},
    time::Instant,
};
struct Paleta {
    capa: Option<Weak<[u8]>>,
    extraida: Option<u32>,
    origem: u32,
    destino: u32,
    inicio: Instant,
}
impl Paleta {
    fn valor(&self, agora: Instant) -> u32 {
        let t = agora.saturating_duration_since(self.inicio).as_secs_f32() / 0.36;
        if t >= 1. || self.origem == self.destino {
            return self.destino;
        }
        misturar(self.origem, self.destino, t * t * (3. - 2. * t))
    }
    fn atualizar(&mut self, capa: Option<&Arc<[u8]>>, padrao: u32, agora: Instant) -> u32 {
        let mesma = match (&self.capa, capa) {
            (Some(anterior), Some(atual)) => anterior.ptr_eq(&Arc::downgrade(atual)),
            (None, None) => true,
            _ => false,
        };
        if !mesma {
            self.capa = capa.map(Arc::downgrade);
            self.extraida = capa.and_then(|pixels| extrair(pixels));
        }
        let alvo = self.extraida.unwrap_or(padrao);
        let atual = self.valor(agora);
        if self.destino != alvo {
            self.inicio = agora;
            self.origem = atual;
            self.destino = alvo;
        }
        atual
    }
}
thread_local! {
    static PALETA:RefCell<Option<Paleta>>=const{RefCell::new(None)};
}

pub fn cor(capa: Option<&Arc<[u8]>>, padrao: u32) -> u32 {
    PALETA.with(|cache| {
        let agora = Instant::now();
        let mut cache = cache.borrow_mut();
        let paleta = cache.get_or_insert_with(|| {
            let extraida = capa.and_then(|pixels| extrair(pixels));
            let destino = extraida.unwrap_or(padrao);
            Paleta {
                capa: capa.map(Arc::downgrade),
                extraida,
                origem: destino,
                destino,
                inicio: agora,
            }
        });
        paleta.atualizar(capa, padrao, agora)
    })
}

#[test]
fn troca_de_capa_preserva_continuidade_e_retorna_ao_tema() {
    use std::time::Duration;
    let t = Instant::now();
    let base = 0xff76edca;
    let mut paleta = Paleta {
        capa: None,
        extraida: None,
        origem: base,
        destino: base,
        inicio: t,
    };
    let vermelha: Arc<[u8]> = Arc::from([0, 0, 255, 255]);
    assert_eq!(paleta.atualizar(Some(&vermelha), base, t), base);
    let meio = t + Duration::from_millis(180);
    let parcial = paleta.atualizar(Some(&vermelha), base, meio);
    assert_ne!(parcial, base);
    assert_ne!(parcial, paleta.destino);
    assert_eq!(paleta.atualizar(None, base, meio), parcial);
    assert_eq!(paleta.valor(meio + Duration::from_millis(400)), base);
}
