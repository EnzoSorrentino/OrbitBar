use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn item(m: HMENU, id: usize, n: &str) {
    AppendMenuW(
        m,
        if id == 0 { MF_GRAYED } else { MF_STRING },
        id,
        wide(n).as_ptr(),
    );
}
#[derive(Default, Clone)]
struct Listas {
    saidas: Vec<String>,
    redes: Vec<String>,
    bluetooth: Vec<String>,
}
static LISTAS: std::sync::Mutex<Option<Listas>> = std::sync::Mutex::new(None);
static OCUPADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn preparar() {
    use std::sync::atomic::Ordering;
    if OCUPADO.swap(true, Ordering::AcqRel) {
        return;
    }
    if std::thread::Builder::new()
        .name("central-dispositivos".into())
        .spawn(|| {
            use windows::Win32::System::WinRT::*;
            if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
                let novas = Listas {
                    saidas: crate::mixer::dispositivos(),
                    redes: crate::conexoes::listar(),
                    bluetooth: crate::conexoes::bluetooth(),
                };
                if let Ok(mut slot) = LISTAS.lock() {
                    *slot = Some(novas);
                }
                unsafe {
                    RoUninitialize();
                }
            }
            OCUPADO.store(false, Ordering::Release);
        })
        .is_err()
    {
        OCUPADO.store(false, Ordering::Release);
    }
}
pub unsafe fn abrir(hwnd: HWND, grupo: usize) {
    let listas = LISTAS
        .lock()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default();
    preparar();
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let mut acoes = Vec::new();
    match grupo {
        0 => {
            acoes = crate::mixer::opcoes(menu);
            item(menu, 1, "Mixer do Windows…");
        }
        1 => {
            for nome in listas.saidas {
                item(menu, 0, &nome);
            }
            item(menu, 2, "Escolher saída no Windows…");
        }
        2 => {
            for nome in listas.redes {
                item(menu, 0, &nome);
            }
            item(menu, 3, "Gerenciar redes Wi-Fi…");
        }
        3 => {
            for nome in listas.bluetooth {
                item(menu, 0, &nome);
            }
            item(menu, 4, "Gerenciar Bluetooth…");
        }
        4 => {
            if let Some(v) = crate::hud::brilho() {
                item(menu, 0, &format!("Brilho atual · {:.0}%", 100. * v));
                for n in 0..=10 {
                    item(menu, 20 + n, &format!("Brilho · {}%", 10 * n));
                }
            }
            item(menu, 5, "Energia no Windows…");
            item(menu, 7, "Tela no Windows…");
        }
        _ => item(menu, 6, "Abrir Não Perturbe e notificações…"),
    }
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    ) as usize;
    DestroyMenu(menu);
    if let Some(pos) = id.checked_sub(101) {
        if pos < acoes.len() {
            acoes.swap_remove(pos)();
        }
        return;
    }
    if (20..=30).contains(&id) {
        crate::hud::definir_brilho((id - 20) as f32 / 10.);
        return;
    }
    let uri = match id {
        1 => "ms-settings:apps-volume",
        2 => "ms-settings:sound",
        3 => "ms-settings:network-wifi",
        4 => "ms-settings:bluetooth",
        5 => "ms-settings:powersleep",
        6 => "ms-settings:notifications",
        7 => "ms-settings:display",
        _ => return,
    };
    crate::painel::mudar(hwnd, false);
    if ShellExecuteW(
        hwnd,
        windows_sys::w!("open"),
        wide(uri).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as isize
        <= 32
    {
        MessageBoxW(
            null_mut(),
            windows_sys::w!("Não foi possível abrir as configurações."),
            windows_sys::w!("OrbitBar"),
            MB_ICONWARNING,
        );
    }
}
