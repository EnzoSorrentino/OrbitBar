use crate::acoes::NUM_BOTOES;
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

thread_local! {static NIVEIS:RefCell<[u8;NUM_BOTOES]>=const{RefCell::new([0;NUM_BOTOES])};}
fn passo(n: u8, ativo: bool) -> u8 {
    if ativo {
        (n + 1).min(9)
    } else {
        n.saturating_sub(1)
    }
}

pub unsafe fn atualizar(hwnd: HWND) {
    let alvo = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
    let mut animando = false;
    NIVEIS.with(|lista| {
        for (i, nivel) in lista.borrow_mut().iter_mut().enumerate() {
            *nivel = passo(*nivel, i as i32 + 1 == alvo);
            animando |= *nivel != 0 && *nivel != 9;
        }
    });
    if !animando {
        KillTimer(hwnd, 2);
    }
    InvalidateRect(hwnd, std::ptr::null(), 0);
}
pub fn nivel(i: usize) -> i32 {
    let n = NIVEIS.with(|v| v.borrow().get(i).copied().unwrap_or(0)) as i32;
    // Interpolação suave com início e fim sem saltos.
    n * n * (27 - 2 * n) * 100 / 729
}
#[test]
fn limites() {
    assert_eq!(passo(9, true), 9);
    assert_eq!(passo(0, false), 0);
}
use crate::layout::{Layout, Modulo};
use std::time::Instant;
#[derive(Default)]
struct Fluxo {
    anterior: Layout,
    inicio: Option<Instant>,
}
thread_local! {static FLUXO:RefCell<Fluxo>=RefCell::new(Fluxo::default());}
#[derive(Default)]
pub struct Entrada {
    novos: Vec<Modulo>,
    pub saindo: Vec<(f32, f32)>,
    pub fase: f32,
    pub animando: bool,
}
impl Entrada {
    pub fn alfa(&self, id: Modulo) -> f32 {
        if self.novos.contains(&id) {
            suave((self.fase - 0.45) / 0.55)
        } else {
            1.
        }
    }
}
fn suave(p: f32) -> f32 {
    let t = p.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn mudou(a: &Layout, b: &Layout) -> bool {
    !a.itens
        .iter()
        .map(|c| c.modulo)
        .eq(b.itens.iter().map(|c| c.modulo))
}
pub fn fluxo(l: &mut Layout) -> Entrada {
    FLUXO.with_borrow_mut(|f| {
        crate::layout::ATUAL.with_borrow(|anterior| {
            if mudou(anterior, l) {
                f.anterior = anterior.clone();
                f.inicio = Some(Instant::now());
            }
        });
        let Some(t) = f.inicio else {
            return Entrada::default();
        };
        let fase = t.elapsed().as_secs_f32() / 0.28;
        if fase >= 1. || l.base > 0. || crate::painel::aberto() {
            f.inicio = None;
            return Entrada::default();
        }
        let mut quadro = Entrada {
            fase,
            animando: true,
            ..Default::default()
        };
        let antes = &f.anterior;
        let fator = antes.escala / l.escala;
        for c in &mut l.itens {
            if let Some(ant) = antes.itens.iter().find(|a| a.modulo == c.modulo) {
                let origem = ant.x * fator;
                c.x = origem + (c.x - origem) * suave((fase - 0.10) / 0.72);
            } else {
                quadro.novos.push(c.modulo);
            }
        }
        for c in &antes.itens {
            if !l.itens.iter().any(|a| a.modulo == c.modulo) {
                quadro
                    .saindo
                    .push(((c.x + c.largura / 2.) * fator, c.largura * fator));
            }
        }
        quadro
    })
}
#[test]
fn entrada_suave_e_seletiva() {
    let mut q = Entrada {
        novos: vec![Modulo::Midia],
        ..Default::default()
    };
    assert_eq!(q.alfa(Modulo::Midia), 0.);
    assert_eq!(q.alfa(Modulo::Uso), 1.);
    q.fase = 1.;
    assert_eq!(q.alfa(Modulo::Midia), 1.);
    assert_eq!(suave(0.5), 0.5);
}
