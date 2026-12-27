use std::{process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::layout::{Acao, ATUAL};
use windows_sys::Win32::System::SystemServices::*;
pub const BOTOES: [Acao; 9] = [
    Acao::App(0),
    Acao::App(1),
    Acao::App(2),
    Acao::App(3),
    Acao::Tocar,
    Acao::Menos,
    Acao::Mudo,
    Acao::Mais,
    Acao::Uso,
];
thread_local! {pub static RAM:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}

unsafe fn executar(hwnd: HWND, acao: Acao) {
    let comando = match acao {
        Acao::App(indice) => {
            let mut app = match indice {
                0 | 3 => Command::new("explorer.exe"),
                1 => Command::new("notepad.exe"),
                2 => Command::new("calc.exe"),
                _ => return,
            };
            if indice == 3 {
                app.arg("ms-settings:");
            }
            if app.spawn().is_err() {
                MessageBoxW(
                    hwnd,
                    windows_sys::w!("Aplicativo indisponível"),
                    windows_sys::w!("OrbitBar"),
                    MB_ICONWARNING,
                );
            }
            return;
        }
        Acao::Tocar => APPCOMMAND_MEDIA_PLAY_PAUSE,
        Acao::Menos => APPCOMMAND_VOLUME_DOWN,
        Acao::Mudo => APPCOMMAND_VOLUME_MUTE,
        Acao::Mais => APPCOMMAND_VOLUME_UP,
        Acao::Uso => {
            RAM.set(!RAM.get());
            InvalidateRect(hwnd, null_mut(), 0);
            return;
        }
    };
    DefWindowProcW(hwnd, WM_APPCOMMAND, hwnd as usize, (comando as isize) << 16);
}
pub unsafe fn menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    let ajustes = CreatePopupMenu();
    for (i, nome) in crate::tema::NOMES.iter().enumerate() {
        let nome: Vec<_> = format!("Tema · {nome}").encode_utf16().chain([0]).collect();
        AppendMenuW(ajustes, MF_STRING, 10 + i, nome.as_ptr());
    }
    AppendMenuW(ajustes, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(ajustes, MF_STRING, 20, windows_sys::w!("Exibir CPU"));
    AppendMenuW(ajustes, MF_STRING, 21, windows_sys::w!("Exibir RAM"));
    AppendMenuW(
        menu,
        MF_POPUP,
        ajustes as usize,
        windows_sys::w!("Configurar"),
    );
    if crate::midia::PLAYER.with(|p| !p.ler().titulo.is_empty()) {
        AppendMenuW(menu, MF_STRING, 2, windows_sys::w!("Faixa anterior"));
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
        2 | 3 => {
            let cmd = if escolha == 2 {
                APPCOMMAND_MEDIA_PREVIOUSTRACK
            } else {
                APPCOMMAND_MEDIA_NEXTTRACK
            };
            DefWindowProcW(hwnd, WM_APPCOMMAND, hwnd as usize, (cmd as isize) << 16);
        }
        10..=14 => crate::tema::escolher((escolha - 10) as usize),
        20 | 21 => RAM.set(escolha == 21),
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
            executar(hwnd, a);
        }
        return;
    }
    let id = alvo
        .and_then(|a| BOTOES.iter().position(|b| *b == a))
        .map_or(0, |i| i + 1);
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
