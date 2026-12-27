use std::{process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const BOTOES: &[(i32, &str)] = &[
    (165, "\u{e838}"),
    (210, "\u{e70f}"),
    (255, "\u{e8ef}"),
    (300, "\u{e713}"),
    (390, "\u{e892}"),
    (447, "\u{e768}"),
    (504, "\u{e893}"),
    (557, "\u{e738}"),
    (611, "\u{e710}"),
    (970, "\u{e711}"),
];

fn alvo(x: i32) -> i32 {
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
        // Encaminha o comando à sessão de mídia ativa do Windows.
        let comando = match id {
            390 => APPCOMMAND_MEDIA_PREVIOUSTRACK,
            447 => APPCOMMAND_MEDIA_PLAY_PAUSE,
            504 => APPCOMMAND_MEDIA_NEXTTRACK,
            557 => APPCOMMAND_VOLUME_DOWN,
            611 => APPCOMMAND_VOLUME_UP,
            _ => 0,
        };
        if comando != 0 {
            DefWindowProcW(hwnd, WM_APPCOMMAND, hwnd as usize, (comando as isize) << 16);
            return;
        }
        let app = match id {
            165 => "explorer.exe",
            210 => "notepad.exe",
            255 => "calc.exe",
            300 => "explorer.exe",
            970 => {
                DestroyWindow(hwnd);
                return;
            }
            _ => return,
        };
        let mut comando = Command::new(app);
        if id == 300 {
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
    assert_eq!(alvo(165), 165);
    assert_eq!(alvo(345), 0);
    assert_eq!(alvo(447), 447);
    assert_eq!(alvo(970), 970);
}
use windows_sys::Win32::System::SystemServices::*;
