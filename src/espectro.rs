//! Espectro da saída multimídia do Windows em modo compartilhado.
//! Só os níveis chegam à interface. As amostras vivem na janela curta da FFT.
use std::f32::consts::TAU;

const N: usize = 2048;
const LIMITES: [f32; 16] = [
    70., 100., 140., 200., 280., 400., 560., 800., 1120., 1600., 2240., 3200., 4500., 6400., 9000.,
    16000.,
];

struct Analise {
    janela: Vec<f32>,
    dados: Vec<f32>,
    pos: usize,
    bins: Vec<(f32, f32)>,
    faixas: Vec<usize>,
    anterior: [f32; 16],
}

impl Analise {
    fn nova(taxa: u32) -> Self {
        let janela = (0..N)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
            .collect();
        let faixas = (0..N / 2)
            .map(|i| {
                let hz = i as f32 * taxa as f32 / N as f32;
                LIMITES.partition_point(|limite| *limite < hz)
            })
            .collect();
        Self {
            janela,
            faixas,
            dados: vec![0.; N],
            pos: 0,
            bins: vec![(0., 0.); N],
            anterior: [0.; 16],
        }
    }

    fn amostra(&mut self, v: f32) {
        self.dados[self.pos] = if v.is_finite() { v.clamp(-1., 1.) } else { 0. };
        self.pos = (self.pos + 1) % N;
    }

    fn calcular(&mut self) -> [f32; 16] {
        // FFT radix-2 com janela de Hann para reduzir vazamento entre bandas.
        for i in 0..N {
            let j = i.reverse_bits() >> (usize::BITS - N.ilog2());
            self.bins[j] = (self.dados[(self.pos + i) % N] * self.janela[i], 0.);
        }
        let mut passo = 2;
        while passo <= N {
            let (s, c) = (-TAU / passo as f32).sin_cos();
            for grupo in self.bins.chunks_exact_mut(passo) {
                let (mut x, mut y) = (1., 0.);
                for i in 0..passo / 2 {
                    let (a, b) = grupo[i];
                    let (r, m) = grupo[i + passo / 2];
                    let (u, v) = (x * r - y * m, x * m + y * r);
                    grupo[i] = (a + u, b + v);
                    grupo[i + passo / 2] = (a - u, b - v);
                    (x, y) = (x * c - y * s, x * s + y * c);
                }
            }
            passo *= 2;
        }
        let mut potencias = [0f32; 16];
        for (&(x, y), &faixa) in self.bins.iter().zip(&self.faixas).skip(1) {
            if faixa >= 16 {
                break;
            }
            potencias[faixa] += x * x + y * y;
        }
        for (valor, p) in self.anterior.iter_mut().zip(potencias) {
            // Potência relativa a uma senoide de amplitude unitária, de -66 a 0 dB.
            let referencia = (N * N) as f32 * (3. / 32.);
            let db = 10. * (p / referencia).max(1e-10).log10();
            let novo = (1. + db / 66.).clamp(0., 1.);
            *valor = novo.max(*valor * 0.80);
        }
        self.anterior
    }
}

#[test]
fn silencio_e_amostras_invalidas_nao_criam_niveis() {
    let mut a = Analise::nova(48000);
    a.amostra(f32::NAN);
    a.amostra(f32::INFINITY);
    assert_eq!(a.calcular(), [0.; 16]);
}

#[test]
fn picos_em_bandas_distintas_e_decaimento() {
    for (taxa, hz, indice) in [(44100, 440., 6), (48000, 1000., 8), (48000, 7800., 14)] {
        let mut a = Analise::nova(taxa);
        for i in 0..N + 73 {
            a.amostra((TAU * hz * i as f32 / taxa as f32).sin());
        }
        let p = a.calcular();
        assert!(p.iter().all(|n| (0.0..=1.).contains(n)));
        assert!(p[indice] > 0.98);
        assert!(p.iter().all(|v| *v <= p[indice]));
        for _ in 0..N {
            a.amostra(0.);
        }
        let silencio = a.calcular();
        assert!(silencio[indice] < p[indice]);
    }
}
