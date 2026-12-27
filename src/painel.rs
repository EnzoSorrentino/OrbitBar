use std::{cell::Cell, time::Instant};
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

const DURACAO: f32 = 0.250;
#[derive(Copy, Clone)]
struct Transicao {
    inicio: Instant,
    origem: f32,
    aberto: bool,
}
impl Transicao {
    fn valor(self, segundos: f32) -> f32 {
        let destino = if self.aberto { 1. } else { 0. };
        let t = (segundos / DURACAO).clamp(0., 1.);
        self.origem + (destino - self.origem) * t * t * (3. - 2. * t)
    }
}
thread_local! {
    static MOVIMENTO:Cell<Option<Transicao>>=const{Cell::new(None)};
    pub static NIVEL:Cell<f32>=const{Cell::new(0.)};
}

pub fn aberto() -> bool {
    MOVIMENTO.get().is_some_and(|m| m.aberto)
}
pub unsafe fn mudar(hwnd: HWND, abrir: bool) {
    if aberto() == abrir {
        return;
    }
    MOVIMENTO.set(Some(Transicao {
        inicio: Instant::now(),
        origem: NIVEL.get(),
        aberto: abrir,
    }));
    if abrir {
        SetFocus(hwnd);
    }
    SetTimer(hwnd, 4, 15, None);
}
pub unsafe fn atualizar(hwnd: HWND) {
    if let Some(m) = MOVIMENTO.get() {
        let dt = m.inicio.elapsed().as_secs_f32();
        if dt >= DURACAO {
            KillTimer(hwnd, 4);
            NIVEL.set(if m.aberto { 1. } else { 0. });
            if !m.aberto {
                MOVIMENTO.set(None);
            }
        } else {
            NIVEL.set(m.valor(dt));
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
pub unsafe fn cancelar(hwnd: HWND) {
    MOVIMENTO.set(None);
    NIVEL.set(0.);
    KillTimer(hwnd, 4);
}

#[test]
fn reverte_sem_salto() {
    let mut m = Transicao {
        inicio: Instant::now(),
        origem: 0.,
        aberto: true,
    };
    assert_eq!(m.valor(0.25), 1.);
    m.origem = m.valor(0.125);
    m.aberto = false;
    assert_eq!(m.valor(0.), 0.5);
    assert_eq!(m.valor(0.25), 0.);
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
