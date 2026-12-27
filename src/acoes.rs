use std::{process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const BOTOES: &[(i32, &str)] = &[
    (86, "\u{e838}"),
    (132, "\u{e70f}"),
    (178, "\u{e8ef}"),
    (224, "\u{e713}"),
    (500, "\u{e892}"),
    (546, "\u{e768}"),
    (592, "\u{e893}"),
    (636, "\u{e738}"),
    (677, "\u{e710}"),
    (970, "\u{e711}"),
];

fn alvo(x: i32) -> i32 {
    if (9..=51).contains(&x) {
        return 30;
    }
    BOTOES
        .iter()
        .find(|(centro, _)| (x - centro).abs() <= 20)
        .map_or(0, |b| b.0)
}
pub unsafe fn mouse(hwnd: HWND, msg: u32, dados: LPARAM) {
    let mut area = std::mem::zeroed::<RECT>();
    GetClientRect(hwnd, &mut area);
    let x = (dados as i16 as i32) * 1000 / area.right.max(1);
    let id = if msg == 0x02a3 { 0 } else { alvo(x) };
    if msg == WM_LBUTTONUP {
        if id == 30 {
            crate::tema::alternar();
            InvalidateRect(hwnd, null_mut(), 0);
            return;
        }
        // Encaminha o comando à sessão de mídia ativa do Windows.
        let comando = match id {
            500 => APPCOMMAND_MEDIA_PREVIOUSTRACK,
            546 => APPCOMMAND_MEDIA_PLAY_PAUSE,
            592 => APPCOMMAND_MEDIA_NEXTTRACK,
            636 => APPCOMMAND_VOLUME_DOWN,
            677 => APPCOMMAND_VOLUME_UP,
            _ => 0,
        };
        if comando != 0 {
            DefWindowProcW(hwnd, WM_APPCOMMAND, hwnd as usize, (comando as isize) << 16);
            return;
        }
        let app = match id {
            86 => "explorer.exe",
            132 => "notepad.exe",
            178 => "calc.exe",
            224 => "explorer.exe",
            970 => {
                DestroyWindow(hwnd);
                return;
            }
            _ => return,
        };
        let mut comando = Command::new(app);
        if id == 224 {
            comando.arg("ms-settings:");
        }
        if comando.spawn().is_err() {
            MessageBoxW(
                hwnd,
                windows_sys::w!("Aplicativo indisponível"),
                windows_sys::w!("OrbitBar"),
                MB_ICONWARNING,
            );
        }
        return;
    }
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

#[test]
fn cliques() {
    assert_eq!(alvo(86), 86);
    assert_eq!(alvo(270), 0);
    assert_eq!(alvo(546), 546);
    assert_eq!(alvo(970), 970);
}
use windows_sys::Win32::System::SystemServices::*;
