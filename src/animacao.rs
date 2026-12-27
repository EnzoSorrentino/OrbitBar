use crate::acoes::BOTOES;
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

thread_local! {static NIVEIS:RefCell<[u8;BOTOES.len()]>=const{RefCell::new([0;BOTOES.len()])};}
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
        for (nivel, (x, _)) in lista.borrow_mut().iter_mut().zip(BOTOES) {
            *nivel = passo(*nivel, *x == alvo);
            animando |= *nivel != 0 && *nivel != 9;
        }
    });
    if !animando {
        KillTimer(hwnd, 2);
    }
    InvalidateRect(hwnd, std::ptr::null(), 0);
}
pub fn nivel(i: usize) -> i32 {
    let n = NIVEIS.with(|v| v.borrow()[i]) as i32;
    // Interpolação suave com início e fim sem saltos.
    n * n * (27 - 2 * n) * 100 / 729
}
pub fn misturar(a: u32, b: u32, p: i32) -> u32 {
    let mut cor = 0;
    for shift in [0, 8, 16] {
        cor |= ((((a >> shift) & 255) * (100 - p as u32) + ((b >> shift) & 255) * p as u32) / 100)
            << shift;
    }
    cor
}
#[test]
fn limites() {
    assert_eq!(passo(9, true), 9);
    assert_eq!(passo(0, false), 0);
    assert_eq!(misturar(0x010101, 0xabcdef, 100), 0xabcdef);
}
