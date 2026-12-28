//! Séries locais por tempo real. Uma lacuna não equivale a uma leitura de zero.
use std::{cell::RefCell, collections::VecDeque, io::Read};
#[derive(Clone, Copy, Debug)]
pub struct Ponto {
    pub instante: u64,
    pub valor: f64,
    pub outro: Option<f64>,
}
#[derive(Default)]
struct Serie(VecDeque<Ponto>);
impl Serie {
    fn adicionar(&mut self, p: Ponto, janela: u64) {
        if !p.valor.is_finite() || p.valor < 0. || p.outro.is_some_and(|v| !v.is_finite() || v < 0.)
        {
            return;
        }
        if self.0.back().is_some_and(|a| a.instante > p.instante) {
            self.0.clear();
        }
        while self
            .0
            .front()
            .is_some_and(|a| p.instante - a.instante >= janela)
        {
            self.0.pop_front();
        }
        if self.0.back().is_some_and(|a| a.instante == p.instante) {
            self.0.pop_back();
        }
        self.0.push_back(p);
        while self.0.len() > 300 {
            self.0.pop_front();
        }
    }
}
pub const DIA: u64 = 86400;
pub fn janela(id: usize) -> u64 {
    if id == 2 {
        DIA
    } else {
        60
    }
}
thread_local! {static SERIES:RefCell<[Serie;6]>=RefCell::new(Default::default());}
pub fn registrar(id: usize, instante: u64, valor: f64, outro: Option<f64>) {
    SERIES.with_borrow_mut(|s| {
        s[id].adicionar(
            Ponto {
                instante,
                valor,
                outro,
            },
            janela(id),
        )
    });
}
pub fn pontos(id: usize, agora: u64) -> Vec<Ponto> {
    SERIES.with_borrow(|s| {
        s[id]
            .0
            .iter()
            .copied()
            .filter(|p| p.instante <= agora && agora - p.instante < janela(id))
            .collect()
    })
}
fn importar(texto: &str, agora: u64) -> Serie {
    let mut serie = Serie::default();
    for linha in texto.lines() {
        let Some((t, v)) = linha.split_once(',') else {
            continue;
        };
        let (Ok(instante), Ok(valor)) = (t.parse::<u64>(), v.parse::<u8>()) else {
            continue;
        };
        if instante <= agora && agora - instante < DIA && valor <= 100 {
            serie.adicionar(
                Ponto {
                    instante,
                    valor: valor.into(),
                    outro: None,
                },
                DIA,
            );
        }
    }
    serie
}
// Grava somente instante e percentual consumido, sem credenciais ou identificadores.
pub fn cota(agora: u64, valor: u32) {
    let Some(dir) = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("OrbitBar"))
    else {
        registrar(2, agora, valor.into(), None);
        return;
    };
    let arquivo = dir.join("codex-24h.csv");
    if pontos(2, agora).is_empty() {
        let mut texto = String::new();
        if let Ok(f) = std::fs::File::open(&arquivo) {
            if f.take(16384).read_to_string(&mut texto).is_ok() {
                SERIES.with_borrow_mut(|s| s[2] = importar(&texto, agora));
            }
        }
    }
    registrar(2, agora, valor.into(), None);
    let texto: String = pontos(2, agora)
        .iter()
        .map(|p| format!("{},{}\n", p.instante, p.valor))
        .collect();
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(arquivo, texto);
    }
}
#[test]
fn janela_real_sem_duplicar_segundos() {
    let mut s = Serie::default();
    for i in 0..=65 {
        s.adicionar(
            Ponto {
                instante: i,
                valor: 0.,
                outro: Some(1.),
            },
            60,
        );
    }
    s.adicionar(
        Ponto {
            instante: 65,
            valor: 2.,
            outro: None,
        },
        60,
    );
    assert_eq!(s.0.len(), 60);
    assert_eq!(s.0[0].instante, 6);
    assert_eq!(s.0[59].valor, 2.);
    s.adicionar(
        Ponto {
            instante: 200,
            valor: 0.,
            outro: None,
        },
        60,
    );
    assert_eq!(s.0.len(), 1);
}
#[test]
fn ignora_amostras_invalidas_expiradas_e_futuras() {
    let s = importar("1,10\n86400,101\n86401,15\n86403,20\ninválida", 86402);
    assert_eq!(s.0.len(), 1);
    assert_eq!(s.0[0].valor, 15.);
}
