use std::{process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use crate::layout::{Acao, ATUAL};
use crate::{
    midia::{self, Comando},
    painel, volume,
};
pub const NUM_BOTOES: usize = 37;

fn indice(acao: Acao) -> Option<usize> {
    match acao {
        Acao::App(i) if i < 32 => Some(i),
        Acao::App(_) => None,
        Acao::Tocar => Some(32),
        Acao::Menos => Some(33),
        Acao::Mudo => Some(34),
        Acao::Mais => Some(35),
        Acao::Uso => Some(36),
    }
}
#[test]
fn hover_sem_colisao() {
    assert_eq!(indice(Acao::App(31)), Some(31));
    assert_eq!(indice(Acao::App(32)), None);
    assert_eq!(indice(Acao::Menos), Some(33));
}
thread_local! {pub static RAM:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}

unsafe fn executar(hwnd: HWND, acao: Acao) {
    match acao {
        Acao::App(indice) => {
            let cfg = crate::config::atual();
            let Some(caminho) = cfg.apps.get(indice) else {
                return;
            };
            let caminho = std::path::Path::new(caminho);
            if !caminho.is_absolute()
                || !caminho
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                return;
            }
            let mut app = Command::new(caminho);
            if let Some(raiz) = std::env::var_os("SystemRoot") {
                let raiz = std::path::PathBuf::from(raiz);
                if caminho.as_os_str().eq_ignore_ascii_case(
                    raiz.join(r"ImmersiveControlPanel\SystemSettings.exe")
                        .as_os_str(),
                ) {
                    app = Command::new(raiz.join("explorer.exe"));
                    app.arg("ms-settings:");
                }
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
        Acao::Tocar => painel::mudar(hwnd, true),
        Acao::Menos => volume::ajustar(-0.02),
        Acao::Mudo => volume::mudo(),
        Acao::Mais => volume::ajustar(0.02),
        Acao::Uso => {
            RAM.set(!RAM.get());
            InvalidateRect(hwnd, null_mut(), 0);
            return;
        }
    };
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
