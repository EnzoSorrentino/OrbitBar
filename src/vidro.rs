use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{Controls::MARGINS, WindowsAndMessaging::*},
};

// Uma camada separada preserva o material do DWM sob o desenho GDI.
pub struct Vidro(pub HWND);
impl Drop for Vidro {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                DestroyWindow(self.0);
            }
        }
    }
}

pub unsafe fn criar(instancia: HINSTANCE, x: i32, y: i32, w: i32, h: i32) -> Vidro {
    let nome = windows_sys::w!("OrbitBar.Vidro");
    let classe = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: instancia,
        hbrBackground: GetStockObject(BLACK_BRUSH),
        lpszClassName: nome,
        ..std::mem::zeroed()
    };
    RegisterClassW(&classe);
    let janela = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        nome,
        null(),
        WS_POPUP | WS_DISABLED,
        x,
        y,
        w,
        h,
        null_mut(),
        null_mut(),
        instancia,
        null(),
    );
    if janela.is_null() {
        return Vidro(null_mut());
    }
    let fundo = Vidro(janela);
    let escuro = 1i32;
    let tipo = DWMSBT_TRANSIENTWINDOW;
    let margens = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    DwmSetWindowAttribute(
        janela,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&escuro as *const i32).cast(),
        4,
    );
    if DwmExtendFrameIntoClientArea(janela, &margens) < 0
        || DwmSetWindowAttribute(
            janela,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&tipo as *const i32).cast(),
            4,
        ) < 0
    {
        return Vidro(null_mut());
    }
    crate::interface::recortar(janela, w, h);
    ShowWindow(janela, SW_SHOWNOACTIVATE);
    fundo
}
