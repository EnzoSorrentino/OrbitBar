mod acoes;
mod animacao;
mod apps;
mod central;
mod conexoes;
mod config;
mod configuracao;
mod desktop;
mod espectro;
mod gestos;
mod gpu;
mod historico;
mod hud;
mod icones;
mod indicador;
mod interface;
mod janelas;
mod layout;
mod letras;
mod metricas;
mod midia;
mod mixer;
mod notificacoes;
mod painel;
mod paleta;
mod relogio;
mod render;
mod sistema;
mod tema;
mod uso;
mod volume;

use std::{io, mem::zeroed, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

// Respeita a área reservada pela barra de tarefas do Windows.
fn posicao(area: RECT, largura: i32, altura: i32, dpi: u32) -> (i32, i32, i32, i32) {
    let px = |n: i32| (n as f32 * dpi as f32 / 96.).round() as i32;
    let w = px(largura).clamp(1, area.right - area.left);
    let h = px(altura).clamp(1, area.bottom - area.top);
    let x = area.left + (area.right - area.left - w) / 2;
    let y = (area.bottom - h - px(8)).max(area.top);
    (x, y, w, h)
}

thread_local! {static MEDIDAS:std::cell::Cell<(i32,i32)>=const{std::cell::Cell::new((720,36))};}
unsafe fn posicionar(hwnd: HWND, dpi: u32) {
    let mut area: RECT = zeroed();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) != 0 {
        let (largura, altura) = MEDIDAS.get();
        let (x, y, w, h) = posicao(area, largura, altura, dpi);
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
        InvalidateRect(hwnd, null_mut(), 0);
    }
}

unsafe fn editar(mut dados: config::Config) -> Option<config::Config> {
    loop {
        dados = configuracao::abrir(dados)?;
        match config::salvar(&dados) {
            Ok(()) => return Some(dados),
            Err(e) => {
                let aviso: Vec<u16> = format!(
                    "Não foi possível salvar {}.\n{}\nVerifique a permissão de escrita.",
                    config::caminho().display(),
                    e
                )
                .encode_utf16()
                .chain([0])
                .collect();
                MessageBoxW(
                    null_mut(),
                    aviso.as_ptr(),
                    windows_sys::w!("OrbitBar"),
                    MB_ICONWARNING,
                );
            }
        }
    }
}
unsafe fn aplicar(hwnd: HWND, dados: config::Config) {
    painel::cancelar(hwnd);
    config::aplicar(dados);
    tema::carregar();
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    InvalidateRect(hwnd, null_mut(), 0);
}
/// Abre a barra até o usuário selecionar Fechar OrbitBar no menu.
pub fn abrir(largura: i32, altura: i32) -> io::Result<()> {
    unsafe {
        use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED};
        struct Apartamento;
        impl Drop for Apartamento {
            fn drop(&mut self) {
                unsafe { RoUninitialize() }
            }
        }
        let _winrt = RoInitialize(RO_INIT_SINGLETHREADED)
            .ok()
            .map(|_| Apartamento);
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Some(dados) = config::carregar().or_else(|| editar(config::Config::default())) else {
            return Ok(());
        };
        config::aplicar(dados);
        let largura = largura.max(1420);
        MEDIDAS.set((largura, altura));
        let mut area: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        let (x, y, w, h) = posicao(area, largura, altura, GetDpiForSystem());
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

        let janela = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            nome,
            nome,
            WS_POPUP,
            x,
            y,
            w,
            h,
            null_mut(),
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

        uso::atualizar();
        indicador::atualizar();
        notificacoes::atualizar();
        desktop::observar(janela);
        SetTimer(janela, 5, 200, None);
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
        n if n == WM_APP + 12 => {
            desktop::parar();
            ShowWindow(hwnd, SW_HIDE);
            if let Some(dados) = editar(config::atual()) {
                aplicar(hwnd, dados);
            }
            desktop::observar(hwnd);
        }
        desktop::MUDOU => desktop::atualizar(hwnd),
        WM_WINDOWPOSCHANGING => {
            // Um clique na barra não deve elevá-la acima de aplicativos
            // que ainda ocupam parte da área de trabalho.
            let pos = &mut *(dados as *mut WINDOWPOS);
            if pos.flags & SWP_NOZORDER == 0 {
                pos.hwndInsertAfter = HWND_BOTTOM;
            }
            return DefWindowProcW(hwnd, msg, tecla, dados);
        }
        WM_DPICHANGED => posicionar(hwnd, tecla as u16 as u32),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => posicionar(hwnd, GetDpiForWindow(hwnd)),
        WM_TIMER if tecla == 5 => {
            let antes = hud::ativo();
            hud::atualizar(IsWindowVisible(hwnd) != 0);
            if antes || hud::ativo() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_TIMER if tecla == 6 => gestos::timer(hwnd),
        WM_TIMER if tecla == 7 => {
            if IsWindowVisible(hwnd) == 0 {
                KillTimer(hwnd, 7);
            } else {
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_SHOWWINDOW if tecla == 0 => {
            gestos::cancelar(hwnd);
            hud::atualizar(false);
            espectro::atualizar(false);
            painel::cancelar(hwnd);
        }
        WM_TIMER if tecla == 4 => painel::atualizar(hwnd),
        WM_KEYDOWN if tecla == 27 => {
            gestos::cancelar(hwnd);
            painel::mudar(hwnd, false);
        }
        WM_ACTIVATE if tecla & 0xffff == 0 => painel::mudar(hwnd, false),
        WM_TIMER if tecla == 2 => animacao::atualizar(hwnd),
        WM_TIMER if tecla == 1 => {
            // Recupera a visibilidade após Win+D ou falha no gancho do Windows.
            desktop::atualizar(hwnd);
            uso::atualizar();
            indicador::atualizar();
            notificacoes::atualizar();
            if IsWindowVisible(hwnd) != 0 {
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        WM_KEYDOWN if tecla == 0x74 => {
            if let Some(dados) = config::carregar() {
                aplicar(hwnd, dados);
            }
        }
        WM_TIMER if tecla == 3 && IsWindowVisible(hwnd) != 0 => interface::batida(hwnd),
        WM_CONTEXTMENU => acoes::menu(hwnd),
        WM_PAINT => interface::pintar(hwnd),
        WM_CAPTURECHANGED => {
            gestos::cancelar(hwnd);
            painel::soltar();
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | 0x02a3
            if gestos::mouse(hwnd, msg, dados) => {}
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP if painel::mouse(hwnd, msg, dados) => {}
        WM_MOUSEMOVE | WM_LBUTTONUP | 0x02a3 => acoes::mouse(hwnd, msg, dados),

        WM_DESTROY => {
            espectro::atualizar(false);
            desktop::parar();
            KillTimer(hwnd, 1);
            KillTimer(hwnd, 2);
            KillTimer(hwnd, 3);
            for id in 5..=7 {
                KillTimer(hwnd, id);
            }
            gestos::cancelar(hwnd);
            painel::cancelar(hwnd);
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
    assert_eq!(posicao(area, 720, 36, 96), (600, 996, 720, 36));
    assert_eq!(posicao(area, 720, 36, 120), (510, 985, 900, 45));
    assert_eq!(posicao(area, 720, 36, 144), (420, 974, 1080, 54));
}
