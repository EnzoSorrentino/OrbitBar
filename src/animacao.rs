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
