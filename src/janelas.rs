use std::{
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

#[derive(Clone, Debug)]
pub struct Janela {
    pub hwnd: HWND,
    pub caminho: String,
    pub nome: String,
    pid: u32,
}

fn windows() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

// Aplicativos empacotados têm caminhos que mudam com a versão. Guarde o
// lançador estável que o Windows fornece para os atalhos padrão da barra.
fn normalizar(caminho: &str) -> String {
    let minusculas = caminho.to_lowercase();
    if minusculas.contains(r"\windowsapps\microsoft.windowscalculator_") {
        return windows()
            .join(r"System32\calc.exe")
            .to_string_lossy()
            .into_owned();
    }
    if minusculas.contains(r"\windowsapps\microsoft.windowsnotepad_") {
        return windows()
            .join(r"System32\notepad.exe")
            .to_string_lossy()
            .into_owned();
    }
    caminho.to_string()
}

pub fn mesmo_app(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && normalizar(a).to_lowercase() == normalizar(b).to_lowercase()
}

pub fn nome(caminho: &str) -> String {
    let base = Path::new(caminho)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    match base.to_lowercase().as_str() {
        "explorer" => "Explorador de Arquivos".into(),
        "notepad" => "Bloco de Notas".into(),
        "calc" | "calculatorapp" => "Calculadora".into(),
        "systemsettings" => "Configurações".into(),
        "code" => "Visual Studio Code".into(),
        "msedge" => "Microsoft Edge".into(),
        "chrome" => "Google Chrome".into(),
        "windowsterminal" => "Terminal".into(),
        _ => base.into_owned(),
    }
}

unsafe fn processo(pid: u32) -> String {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle.is_null() {
        return String::new();
    }
    let mut buffer = vec![0u16; 32768];
    let mut tam = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut tam);
    CloseHandle(handle);
    if ok == 0 {
        return String::new();
    }
    normalizar(&String::from_utf16_lossy(&buffer[..tam as usize]))
}

unsafe extern "system" fn janela(hwnd: HWND, dados: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 || hwnd == GetShellWindow() {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 || pid == GetCurrentProcessId() {
        return 1;
    }
    let estilo = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if estilo & WS_EX_APPWINDOW == 0
        && (estilo & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
            || !GetWindow(hwnd, GW_OWNER).is_null())
    {
        return 1;
    }
    let mut oculta = 0u32;
    DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        (&mut oculta as *mut u32).cast(),
        4,
    );
    if oculta != 0 {
        return 1;
    }
    let mut classe = [0; 256];
    let n = GetClassNameW(hwnd, classe.as_mut_ptr(), classe.len() as i32);
    let classe = String::from_utf16_lossy(&classe[..n as usize]);
    if matches!(
        classe.as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "MultitaskingViewFrame"
            | "XamlExplorerHostIslandWindow"
    ) {
        return 1;
    }
    let mut titulo = [0; 512];
    let n = GetWindowTextW(hwnd, titulo.as_mut_ptr(), titulo.len() as i32);
    if n == 0 {
        return 1;
    }
    let caminho = if classe == "ApplicationFrameWindow" {
        // O processo do quadro hospeda vários apps. Identifique o processo do conteúdo.
        let filho = FindWindowExW(
            hwnd,
            null_mut(),
            windows_sys::w!("Windows.UI.Core.CoreWindow"),
            std::ptr::null(),
        );
        let mut app = 0;
        if !filho.is_null() {
            GetWindowThreadProcessId(filho, &mut app);
        }
        if app == 0 || app == pid {
            String::new()
        } else {
            processo(app)
        }
    } else {
        processo(pid)
    };
    let nome = if caminho.is_empty() {
        String::from_utf16_lossy(&titulo[..n as usize])
    } else {
        nome(&caminho)
    };
    (*(dados as *mut Vec<Janela>)).push(Janela {
        hwnd,
        pid,
        caminho,
        nome,
    });
    1
}

pub fn listar() -> Vec<Janela> {
    let mut lista = Vec::new();
    unsafe {
        EnumWindows(Some(janela), (&mut lista as *mut Vec<Janela>) as LPARAM);
    }
    lista
}

#[test]
fn compara_caminhos_e_lancadores() {
    assert!(mesmo_app(r"C:\Teste\APP.exe", r"c:\teste\app.exe"));
    assert!(!mesmo_app(r"C:\A\app.exe", r"C:\B\app.exe"));
    assert!(!mesmo_app("", ""));
    assert!(mesmo_app(
        r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_123\CalculatorApp.exe",
        &windows().join(r"System32\calc.exe").to_string_lossy()
    ));
    assert_eq!(nome(r"C:\Windows\explorer.exe"), "Explorador de Arquivos");
}

// Uma janela pode fechar entre a abertura do painel e o clique.
pub fn ativar(j: &Janela) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(j.hwnd, &mut pid);
        if pid != j.pid || IsWindowVisible(j.hwnd) == 0 {
            return false;
        }
        if IsIconic(j.hwnd) != 0 {
            ShowWindowAsync(j.hwnd, SW_RESTORE);
        }
        SetForegroundWindow(j.hwnd) != 0
    }
}

pub fn abrir(hwnd: HWND, caminho: &str) {
    let caminho = normalizar(caminho);
    let arquivo = Path::new(&caminho);
    if !arquivo.is_absolute()
        || !arquivo
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return;
    }
    if let Some(j) = listar().iter().find(|j| mesmo_app(&j.caminho, &caminho)) {
        // A política de foco pode recusar o pedido. Não lance uma cópia nesse caso.
        ativar(j);
        return;
    }
    let mut app = std::process::Command::new(arquivo);
    let raiz = windows();
    if arquivo.as_os_str().eq_ignore_ascii_case(
        raiz.join(r"ImmersiveControlPanel\SystemSettings.exe")
            .as_os_str(),
    ) {
        app = std::process::Command::new(raiz.join("explorer.exe"));
        app.arg("ms-settings:");
    }
    if app.spawn().is_err() {
        unsafe {
            MessageBoxW(
                hwnd,
                windows_sys::w!("Aplicativo indisponível"),
                windows_sys::w!("OrbitBar"),
                MB_ICONWARNING,
            );
        }
    }
}

// Envie o atalho inteiro em uma única operação para evitar teclas intercaladas.
pub fn atalho(indice: usize) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let tecla = match indice {
        0 => None,
        1 => Some(VK_S),
        2 => Some(VK_TAB),
        _ => return,
    };
    let evento = |vk, soltar| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: (if soltar { KEYEVENTF_KEYUP } else { 0 })
                    | (if vk == VK_LWIN {
                        KEYEVENTF_EXTENDEDKEY
                    } else {
                        0
                    }),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut eventos = vec![evento(VK_LWIN, false)];
    if let Some(vk) = tecla {
        eventos.push(evento(vk, false));
        eventos.push(evento(vk, true));
    }
    eventos.push(evento(VK_LWIN, true));
    unsafe {
        if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|&vk| GetAsyncKeyState(vk as i32) < 0)
        {
            return;
        }
        SendInput(
            eventos.len() as u32,
            eventos.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}
