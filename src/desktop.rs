//! A OrbitBar só aparece enquanto a área de trabalho ou a própria barra tem foco.
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::InvalidateRect,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

pub const MUDOU: u32 = WM_APP + 13;
thread_local! {
    static OBSERVADOR: Cell<(HWND, HWINEVENTHOOK)> = const { Cell::new((null_mut(), null_mut())) };
}

fn classe_do_desktop(nome: &[u16]) -> bool {
    nome.iter().copied().eq("Progman".encode_utf16())
        || nome.iter().copied().eq("WorkerW".encode_utf16())
}

unsafe fn no_desktop(barra: HWND) -> bool {
    let frente = GetForegroundWindow();
    if frente.is_null() {
        return false;
    }
    if frente == barra || frente == GetShellWindow() {
        return true;
    }
    // Dependendo da versão do Explorer, a janela que recebe o clique
    // no papel de parede é uma WorkerW, não a retornada por GetShellWindow.
    let mut nome = [0; 32];
    let tamanho = GetClassNameW(frente, nome.as_mut_ptr(), nome.len() as i32);
    classe_do_desktop(&nome[..tamanho as usize])
}

unsafe extern "system" fn mudou(
    origem: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // Fora do contexto do aplicativo observado. Não muda a janela durante
    // a entrega do evento e consulta o foco atual ao tratar a mensagem.
    let (barra, ativo) = OBSERVADOR.get();
    if origem == ativo && !barra.is_null() {
        PostMessageW(barra, MUDOU, 0, 0);
    }
}

pub unsafe fn observar(barra: HWND) {
    let hook = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        null_mut(),
        Some(mudou),
        0,
        0,
        WINEVENT_OUTOFCONTEXT,
    );
    OBSERVADOR.set((barra, hook));
    atualizar(barra);
}

pub unsafe fn parar() {
    let (_, hook) = OBSERVADOR.replace((null_mut(), null_mut()));
    if !hook.is_null() {
        UnhookWinEvent(hook);
    }
}

pub unsafe fn atualizar(barra: HWND) {
    // O diálogo Configurar mantém o loop de mensagens da barra rodando.
    if OBSERVADOR.get().0 != barra {
        return;
    }
    let visivel = IsWindowVisible(barra) != 0;
    if !no_desktop(barra) {
        if visivel {
            crate::painel::cancelar(barra);
            ShowWindow(barra, SW_HIDE);
        }
    } else if !visivel || IsIconic(barra) != 0 {
        if IsIconic(barra) != 0 {
            ShowWindow(barra, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(
            barra,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(barra, null_mut(), 0);
    }
}

#[test]
fn distingue_desktop_de_explorador_e_outros_apps() {
    for (classe, esperado) in [
        ("WorkerW", true),
        ("Progman", true),
        ("CabinetWClass", false),
        ("Shell_TrayWnd", false),
        ("WorkerWExtra", false),
        ("", false),
    ] {
        assert_eq!(
            classe_do_desktop(&classe.encode_utf16().collect::<Vec<_>>()),
            esperado
        );
    }
}
