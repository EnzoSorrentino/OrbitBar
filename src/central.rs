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
unsafe fn sub(m: HMENU, n: &str) -> HMENU {
    let s = CreatePopupMenu();
    AppendMenuW(m, MF_POPUP, s as usize, wide(n).as_ptr());
    s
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
pub unsafe fn abrir(hwnd: HWND) {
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
    let audio = sub(menu, "Mixer e microfone");
    let mut acoes = crate::mixer::opcoes(audio);
    item(audio, 1, "Abrir mixer do Windows…");
    let saidas = sub(menu, "Saída de áudio");
    for s in listas.saidas {
        item(saidas, 0, &s);
    }
    item(saidas, 2, "Escolher saída no Windows…");
    let wifi = sub(menu, "Wi-Fi");
    for s in listas.redes {
        item(wifi, 0, &s);
    }
    item(wifi, 3, "Gerenciar redes…");
    let bt = sub(menu, "Bluetooth");
    for s in listas.bluetooth {
        item(bt, 0, &s);
    }
    item(bt, 4, "Gerenciar dispositivos…");
    if let Some(v) = crate::hud::brilho() {
        let luz = sub(menu, &format!("Brilho · {:.0}%", v * 100.));
        for n in 0..=10 {
            item(luz, 20 + n, &format!("{}%", n * 10));
        }
    }
    if let Some(e) = crate::hud::economia() {
        item(
            menu,
            5,
            if e {
                "Economia de energia · ativada…"
            } else {
                "Economia de energia · desativada…"
            },
        );
    } else {
        item(menu, 5, "Energia…");
    }
    item(menu, 6, "Não Perturbe e notificações…");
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
