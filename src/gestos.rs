//! Interações no corpo das cápsulas, antes de encaminhar o clique aos controles.
use crate::{
    config,
    layout::{Acao, Layout, Modulo, ATUAL},
    painel,
};
use std::{cell::Cell, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT},
    Graphics::Gdi::{InvalidateRect, ScreenToClient},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const TIMER: usize = 6;
const SAIDA: u32 = 0x02a3;
#[derive(Clone, Copy)]
enum Previa {
    Espera(Modulo, Instant),
    Aberta(Modulo, Option<Instant>),
}
thread_local! {
    static PREVIA: Cell<Option<Previa>> = const { Cell::new(None) };
    static BLOQUEIO: Cell<Option<POINT>> = const { Cell::new(None) };
}

fn alvo(acao: Option<Acao>) -> Option<Modulo> {
    Some(match acao? {
        Acao::Aplicativos => Modulo::Apps,
        Acao::Tocar => Modulo::Midia,
        Acao::Sistema => Modulo::Volume,
        Acao::Notificacoes => Modulo::Notificacoes,
        Acao::Uso => Modulo::Uso,
        Acao::Relogio => Modulo::Relogio,
        Acao::App(_) | Acao::Atalho(_) | Acao::Configurar => return None,
    })
}
fn recolhido() -> bool {
    !painel::aberto() && painel::NIVEL.get() == 0.
}
unsafe fn parar(hwnd: HWND) {
    if PREVIA.take().is_some() {
        KillTimer(hwnd, TIMER);
    }
}
unsafe fn bloquear(hwnd: HWND) {
    parar(hwnd);
    let mut cursor = std::mem::zeroed::<POINT>();
    if GetCursorPos(&mut cursor) != 0 {
        BLOQUEIO.set(Some(cursor));
    }
}
unsafe fn apontar(hwnd: HWND, msg: u32, dados: LPARAM) {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN => {
            bloquear(hwnd);
            return;
        }
        SAIDA => {
            if matches!(PREVIA.get(), Some(Previa::Espera(..))) {
                parar(hwnd);
            }
            return;
        }
        WM_MOUSEMOVE if recolhido() => {}
        _ => return,
    }
    if !config::atual().expandir_ao_apontar || !GetCapture().is_null() {
        return;
    }
    if let Some(p) = BLOQUEIO.get() {
        let mut atual = std::mem::zeroed::<POINT>();
        if GetCursorPos(&mut atual) == 0 || ((p.x - atual.x).abs() < 7 && (p.y - atual.y).abs() < 7)
        {
            return;
        }
        BLOQUEIO.set(None);
    }
    let m = ATUAL.with(|l| {
        alvo(
            l.borrow()
                .alvo(dados as i16 as i32, (dados >> 16) as i16 as i32),
        )
    });
    if matches!(PREVIA.get(),Some(Previa::Espera(id,_)) if Some(id)==m) {
        return;
    }
    parar(hwnd);
    if let Some(id) = m {
        if SetTimer(hwnd, TIMER, 70, None) != 0 {
            PREVIA.set(Some(Previa::Espera(id, Instant::now())));
        }
    }
}

pub unsafe fn timer(hwnd: HWND) {
    let Some(estado) = PREVIA.get() else {
        return;
    };
    let mut p = std::mem::zeroed::<POINT>();
    let dentro = IsWindowVisible(hwnd) != 0
        && GetCursorPos(&mut p) != 0
        && WindowFromPoint(p) == hwnd
        && ScreenToClient(hwnd, &mut p) != 0;
    match estado {
        Previa::Espera(id, inicio) => {
            if !dentro
                || !recolhido()
                || !GetCapture().is_null()
                || !config::atual().expandir_ao_apontar
                || ATUAL.with(|l| alvo(l.borrow().alvo(p.x, p.y))) != Some(id)
            {
                parar(hwnd);
            } else if inicio.elapsed().as_millis() >= 400 {
                PREVIA.set(Some(Previa::Aberta(id, None)));
                painel::prever(hwnd, id);
            }
        }
        Previa::Aberta(id, saida) => {
            if !painel::aberto() || painel::MODULO.get() != id {
                bloquear(hwnd);
                return;
            }
            if painel::NIVEL.get() < 1. {
                return;
            }
            let sobre = dentro
                && ATUAL.with(|l| {
                    let l = l.borrow();
                    let x = p.x as f32 / l.escala;
                    l.itens
                        .iter()
                        .any(|c| c.modulo == id && (c.x..c.x + c.largura).contains(&x))
                });
            if sobre {
                PREVIA.set(Some(Previa::Aberta(id, None)));
            } else if let Some(t) = saida {
                if t.elapsed().as_millis() >= 200 {
                    bloquear(hwnd);
                    painel::mudar(hwnd, false);
                }
            } else {
                PREVIA.set(Some(Previa::Aberta(id, Some(Instant::now()))));
            }
        }
    }
}

pub unsafe fn mouse(hwnd: HWND, msg: u32, dados: LPARAM) -> bool {
    apontar(hwnd, msg, dados);
    false
}
pub unsafe fn cancelar(hwnd: HWND) {
    bloquear(hwnd);
}
pub fn destino() -> Option<(Modulo, bool)> {
    None
}

#[test]
fn somente_corpo_de_apps_aceita_previa() {
    assert_eq!(alvo(Some(Acao::App(0))), None);
    assert_eq!(alvo(Some(Acao::Atalho(1))), None);
    assert_eq!(alvo(Some(Acao::Aplicativos)), Some(Modulo::Apps));
    assert_eq!(alvo(Some(Acao::Configurar)), None);
}
