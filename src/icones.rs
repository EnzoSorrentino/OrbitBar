use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::Win32::UI::{Shell::ExtractIconExW, WindowsAndMessaging::*};

struct Icones([HICON; 4]);
impl Drop for Icones {
    fn drop(&mut self) {
        for &i in &self.0 {
            if !i.is_null() {
                unsafe {
                    DestroyIcon(i);
                }
            }
        }
    }
}
thread_local! {
    static ICONES:Icones=Icones([
        extrair("explorer.exe"),extrair("System32/notepad.exe"),
        extrair("System32/calc.exe"),extrair("ImmersiveControlPanel/SystemSettings.exe")
    ]);
}
fn extrair(nome: &str) -> HICON {
    let Some(raiz) = std::env::var_os("SystemRoot") else {
        return null_mut();
    };
    let caminho = std::path::PathBuf::from(raiz).join(nome.replace('/', "\\"));
    let wide: Vec<u16> = caminho.as_os_str().encode_wide().chain([0]).collect();
    let mut icone = null_mut();
    unsafe {
        ExtractIconExW(wide.as_ptr(), 0, &mut icone, null_mut(), 1);
    }
    icone
}
pub fn obter(x: i32) -> HICON {
    let i = match x {
        86 => 0,
        132 => 1,
        178 => 2,
        224 => 3,
        _ => return null_mut(),
    };
    ICONES.with(|icones| icones.0[i])
}
