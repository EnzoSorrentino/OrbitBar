use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::layout::{Acao, ATUAL};
use crate::{
    midia::{self, Comando},
    painel,
};
pub const NUM_BOTOES: usize = 37;

fn indice(acao: Acao) -> Option<usize> {
    match acao {
        Acao::Configurar => None,
        Acao::Atalho(i) => Some(8 + i),
        Acao::Aplicativos => Some(11),
        Acao::App(i) if i < 32 => Some(i),
        Acao::App(_) => None,
        Acao::Tocar => Some(32),
        Acao::Sistema => Some(33),
        Acao::Notificacoes => Some(34),
        Acao::Relogio => Some(35),
        Acao::Uso => Some(36),
    }
}
#[test]
fn hover_sem_colisao() {
    assert_eq!(indice(Acao::App(31)), Some(31));
    assert_eq!(indice(Acao::App(32)), None);
    assert_eq!(indice(Acao::Sistema), Some(33));
}
unsafe fn executar(hwnd: HWND, acao: Acao) {
    match acao {
        Acao::Configurar => {
            PostMessageW(hwnd, WM_APP + 12, 0, 0);
        }
        Acao::Atalho(i) => crate::janelas::atalho(i),
        Acao::Aplicativos => painel::expandir(hwnd, crate::layout::Modulo::Apps),
        Acao::App(indice) => {
            if let Some(caminho) = crate::config::atual().apps.get(indice) {
                crate::janelas::abrir(hwnd, caminho);
            }
        }
        Acao::Tocar => painel::expandir(hwnd, crate::layout::Modulo::Midia),
        Acao::Sistema => painel::expandir(hwnd, crate::layout::Modulo::Volume),
        Acao::Relogio => painel::expandir(hwnd, crate::layout::Modulo::Relogio),
        Acao::Notificacoes => painel::expandir(hwnd, crate::layout::Modulo::Notificacoes),
        Acao::Uso => painel::expandir(hwnd, crate::layout::Modulo::Uso),
    };
}
pub unsafe fn menu(hwnd: HWND) {
    if painel::contexto_apps(hwnd) {
        return;
    }
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, 4, windows_sys::w!("Configurar"));
    if crate::notificacoes::disponivel() && crate::notificacoes::total().is_none() {
        AppendMenuW(
            menu,
            MF_STRING,
            5,
            windows_sys::w!("Permitir notificações…"),
        );
    }
    let f = midia::PLAYER.with(|p| p.ler());
    if f.anterior {
        AppendMenuW(menu, MF_STRING, 2, windows_sys::w!("Faixa anterior"));
    }
    if f.proxima {
        AppendMenuW(menu, MF_STRING, 3, windows_sys::w!("Próxima faixa"));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(menu, MF_STRING, 1, windows_sys::w!("Fechar OrbitBar"));
    let mut pos = std::mem::zeroed();
    GetCursorPos(&mut pos);
    SetForegroundWindow(hwnd);
    let escolha = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pos.x,
        pos.y,
        0,
        hwnd,
        null_mut(),
    );
    DestroyMenu(menu);
    match escolha {
        1 => {
            DestroyWindow(hwnd);
            return;
        }
        2 => midia::enviar(Comando::Anterior),
        3 => midia::enviar(Comando::Proxima),
        5 => crate::notificacoes::solicitar(),
        4 => {
            PostMessageW(hwnd, WM_APP + 12, 0, 0);
        }
        _ => return,
    }
    InvalidateRect(hwnd, null_mut(), 0);
}
pub unsafe fn mouse(hwnd: HWND, msg: u32, dados: LPARAM) {
    let alvo = if msg == 0x02a3 {
        None
    } else {
        ATUAL.with(|l| {
            l.borrow()
                .alvo(dados as i16 as i32, (dados >> 16) as i16 as i32)
        })
    };
    if msg == WM_LBUTTONUP {
        if let Some(a) = alvo {
            if a == Acao::Uso {
                ATUAL.with_borrow(|l| {
                    if let Some(c) = l
                        .itens
                        .iter()
                        .find(|c| c.modulo == crate::layout::Modulo::Uso)
                    {
                        crate::indicador::apontar(dados as i16 as f32 / l.escala - c.x);
                    }
                });
            }
            executar(hwnd, a);
        }
        return;
    }
    let id = alvo.and_then(indice).map_or(0, |i| i + 1);
    if id != 0 {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
    }
    if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != id as isize {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, id as isize);
        InvalidateRect(hwnd, null_mut(), 0);
        SetTimer(hwnd, 2, 16, None);
        if id != 0 {
            let mut evento = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut evento);
        }
    }
}
