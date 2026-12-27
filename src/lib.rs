mod acoes;
mod animacao;
mod icones;
mod interface;
mod midia;
mod relogio;
mod tema;
mod uso;
mod vidro;

use std::{io, mem::zeroed, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

// Respeita a área reservada pela barra de tarefas do Windows.
fn posicao(area: RECT, largura: i32, altura: i32) -> (i32, i32, i32, i32) {
    let w = largura.clamp(1, area.right - area.left);
    let h = altura.clamp(1, area.bottom - area.top);
    let x = area.left + (area.right - area.left - w) / 2;
    let y = (area.bottom - h - 12).max(area.top);
    (x, y, w, h)
}

/// Abre a barra até o usuário clicar no X ou pressionar Esc.
pub fn abrir(largura: i32, altura: i32) -> io::Result<()> {
    unsafe {
        let mut area: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        let (x, y, w, h) = posicao(area, largura, altura);
        let nome = windows_sys::w!("OrbitBar");
        let instancia = GetModuleHandleW(null_mut());
        let classe = WNDCLASSW {
            lpfnWndProc: Some(evento),
            hInstance: instancia,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: nome,
            ..zeroed()
        };
        if RegisterClassW(&classe) == 0 {
            return Err(io::Error::last_os_error());
        }
        let transparente = std::env::var_os("ORBITBAR_VIDRO").is_none();
        interface::TRANSPARENTE.set(transparente);
        let fundo = if transparente {
            vidro::Vidro(null_mut())
        } else {
            vidro::criar(instancia, x, y, w, h)
        };
        let janela = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST,
            nome,
            nome,
            WS_POPUP,
            x,
            y,
            w,
            h,
            fundo.0,
            null_mut(),
            instancia,
            null_mut(),
        );
        if janela.is_null() {
            let erro = io::Error::last_os_error();
            UnregisterClassW(nome, instancia);
            return Err(erro);
        }
        tema::carregar();
        interface::recortar(janela, w, h);
        if !transparente {
            SetLayeredWindowAttributes(
                janela,
                0,
                if fundo.0.is_null() { 235 } else { 204 },
                LWA_ALPHA,
            );
        }
        uso::atualizar();
        ShowWindow(janela, SW_SHOW);
        if SetTimer(janela, 1, 1000, None) == 0 {
            DestroyWindow(janela);
            UnregisterClassW(nome, instancia);
            return Err(io::Error::other("Não foi possível iniciar o relógio"));
        }
        // Aguarda eventos sem consumir CPU em um loop de consultas.
        let mut msg: MSG = zeroed();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error()),
                0 => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        UnregisterClassW(nome, instancia);
        Ok(())
    }
}

unsafe extern "system" fn evento(hwnd: HWND, msg: u32, tecla: WPARAM, dados: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if tecla == 2 => animacao::atualizar(hwnd),
        WM_TIMER if tecla == 1 => {
            uso::atualizar();
            InvalidateRect(hwnd, null_mut(), 0);
        }
        WM_KEYDOWN if tecla == 0x74 => {
            tema::carregar();
            InvalidateRect(hwnd, null_mut(), 0);
        }
        WM_PAINT => interface::pintar(hwnd),
        WM_MOUSEMOVE | WM_LBUTTONUP | 0x02a3 => acoes::mouse(hwnd, msg, dados),
        WM_KEYDOWN if tecla == 27 => {
            DestroyWindow(hwnd);
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            KillTimer(hwnd, 2);
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, tecla, dados),
    }
    0
}

#[test]
fn centraliza_e_respeita_a_area_util() {
    let area = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    assert_eq!(posicao(area, 1200, 48), (360, 980, 1200, 48));
    assert_eq!(posicao(area, 2400, 48), (0, 980, 1920, 48));
}
