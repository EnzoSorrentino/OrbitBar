//! Interações no corpo das cápsulas, antes de encaminhar o clique aos controles.
use crate::{
    config,
    layout::{Acao, Layout, Modulo, ATUAL},
    painel,
};
use std::{cell::Cell, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT},
    Graphics::Gdi::{InvalidateRect, ScreenToClient},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const TIMER: usize = 6;
const SAIDA: u32 = 0x02a3;
#[derive(Clone, Copy)]
enum Previa {
    Espera(Modulo, Instant),
    Aberta(Modulo, Option<Instant>),
}
thread_local! {
    static PREVIA: Cell<Option<Previa>> = const { Cell::new(None) };
    static BLOQUEIO: Cell<Option<POINT>> = const { Cell::new(None) };
    static IGNORAR_SOLTURA: Cell<bool> = const { Cell::new(false) };
}

fn alvo(acao: Option<Acao>) -> Option<Modulo> {
    Some(match acao? {
        Acao::Aplicativos => Modulo::Apps,
        Acao::Tocar => Modulo::Midia,
        Acao::Sistema => Modulo::Volume,
        Acao::Notificacoes => Modulo::Notificacoes,
        Acao::Uso => Modulo::Uso,
        Acao::Relogio => Modulo::Relogio,
        Acao::App(_) | Acao::Atalho(_) | Acao::Configurar => return None,
    })
}
fn recolhido() -> bool {
    !painel::aberto() && painel::NIVEL.get() == 0.
}
unsafe fn parar(hwnd: HWND) {
    if PREVIA.take().is_some() {
        KillTimer(hwnd, TIMER);
    }
}
unsafe fn bloquear(hwnd: HWND) {
    parar(hwnd);
    let mut cursor = std::mem::zeroed::<POINT>();
    if GetCursorPos(&mut cursor) != 0 {
        BLOQUEIO.set(Some(cursor));
    }
}
unsafe fn apontar(hwnd: HWND, msg: u32, dados: LPARAM) {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN => {
            bloquear(hwnd);
            return;
        }
        SAIDA => {
            if matches!(PREVIA.get(), Some(Previa::Espera(..))) {
                parar(hwnd);
            }
            return;
        }
        WM_MOUSEMOVE if recolhido() => {}
        _ => return,
    }
    if !config::atual().expandir_ao_apontar || !GetCapture().is_null() {
        return;
    }
    if let Some(p) = BLOQUEIO.get() {
        let mut atual = std::mem::zeroed::<POINT>();
        if GetCursorPos(&mut atual) == 0 || ((p.x - atual.x).abs() < 7 && (p.y - atual.y).abs() < 7)
        {
            return;
        }
        BLOQUEIO.set(None);
    }
    let m = ATUAL.with(|l| {
        alvo(
            l.borrow()
                .alvo(dados as i16 as i32, (dados >> 16) as i16 as i32),
        )
    });
    if matches!(PREVIA.get(),Some(Previa::Espera(id,_)) if Some(id)==m) {
        return;
    }
    parar(hwnd);
    if let Some(id) = m {
        if SetTimer(hwnd, TIMER, 70, None) != 0 {
            PREVIA.set(Some(Previa::Espera(id, Instant::now())));
        }
    }
}

pub unsafe fn timer(hwnd: HWND) {
    let Some(estado) = PREVIA.get() else {
        return;
    };
    let mut p = std::mem::zeroed::<POINT>();
    let dentro = IsWindowVisible(hwnd) != 0
        && GetCursorPos(&mut p) != 0
        && WindowFromPoint(p) == hwnd
        && ScreenToClient(hwnd, &mut p) != 0;
    match estado {
        Previa::Espera(id, inicio) => {
            if !dentro
                || !recolhido()
                || !GetCapture().is_null()
                || !config::atual().expandir_ao_apontar
                || ATUAL.with(|l| alvo(l.borrow().alvo(p.x, p.y))) != Some(id)
            {
                parar(hwnd);
            } else if inicio.elapsed().as_millis() >= 400 {
                PREVIA.set(Some(Previa::Aberta(id, None)));
                painel::prever(hwnd, id);
            }
        }
        Previa::Aberta(id, saida) => {
            if !painel::aberto() || painel::MODULO.get() != id {
                bloquear(hwnd);
                return;
            }
            // A prévia não retira o foco da área de trabalho.
            if GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
                bloquear(hwnd);
                painel::mudar(hwnd, false);
                return;
            }
            if painel::NIVEL.get() < 1. {
                return;
            }
            let sobre = dentro
                && ATUAL.with(|l| {
                    let l = l.borrow();
                    let x = p.x as f32 / l.escala;
                    l.itens
                        .iter()
                        .any(|c| c.modulo == id && (c.x..c.x + c.largura).contains(&x))
                });
            if sobre {
                PREVIA.set(Some(Previa::Aberta(id, None)));
            } else if let Some(t) = saida {
                if t.elapsed().as_millis() >= 200 {
                    bloquear(hwnd);
                    painel::mudar(hwnd, false);
                }
            } else {
                PREVIA.set(Some(Previa::Aberta(id, Some(Instant::now()))));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Arraste {
    origem: Modulo,
    x: f32,
    y: f32,
    movendo: bool,
    destino: Option<(Modulo, bool)>,
}
thread_local! {static ARRASTE:Cell<Option<Arraste>>=const{Cell::new(None)};}

fn nome(m: Modulo) -> &'static str {
    match m {
        Modulo::Apps => "Apps",
        Modulo::Midia => "Mídia",
        Modulo::Notificacoes => "Notificações",
        Modulo::Volume => "Sistema",
        Modulo::Relogio => "Relógio",
        Modulo::Uso => "Uso",
        Modulo::Configurar => "",
    }
}

// Só desloca o módulo arrastado. Os demais, inclusive os ocultos, mantêm a ordem relativa.
fn mover(ordem: &mut Vec<String>, origem: Modulo, alvo: Modulo, depois: bool) -> bool {
    let Some(de) = ordem.iter().position(|s| s == nome(origem)) else {
        return false;
    };
    let Some(para) = ordem.iter().position(|s| s == nome(alvo)) else {
        return false;
    };
    if de == para {
        return false;
    }
    let indice = para + usize::from(depois) - usize::from(de < para);
    if de == indice {
        return false;
    }
    let item = ordem.remove(de);
    ordem.insert(indice, item);
    true
}
fn insercao(l: &Layout, origem: Modulo, x: f32, y: f32) -> Option<(Modulo, bool)> {
    if (y - 18.).abs() > 38. || !l.itens.iter().any(|c| c.modulo == origem) {
        return None;
    }
    let (primeiro, ultimo) = (l.itens.first()?, l.itens.last()?);
    if x < primeiro.x - 36. || x > ultimo.x + ultimo.largura + 36. {
        return None;
    }
    let pos = l
        .itens
        .iter()
        .position(|c| x < c.x + c.largura / 2.)
        .unwrap_or(l.itens.len());
    let de = l.itens.iter().position(|c| c.modulo == origem)?;
    if pos == de || pos == de + 1 {
        return None;
    }
    if pos < de {
        Some((l.itens[pos].modulo, false))
    } else {
        Some((l.itens[pos - 1].modulo, true))
    }
}

pub unsafe fn mouse(hwnd: HWND, msg: u32, dados: LPARAM) -> bool {
    apontar(hwnd, msg, dados);
    if msg == WM_LBUTTONDOWN {
        IGNORAR_SOLTURA.set(false);
    } else if msg == WM_LBUTTONUP && IGNORAR_SOLTURA.take() {
        return true;
    }
    let px = dados as i16 as i32;
    let py = (dados >> 16) as i16 as i32;
    if msg == WM_LBUTTONDOWN && recolhido() {
        let inicio = ATUAL.with(|l| {
            let l = l.borrow();
            if l.itens.len() < 2 || l.alvo(px, py).is_none() {
                return None;
            }
            let x = px as f32 / l.escala;
            let y = py as f32 / l.escala - l.base;
            let origem = l
                .itens
                .iter()
                .find(|c| (c.x..c.x + c.largura).contains(&x))?
                .modulo;
            Some(Arraste {
                origem,
                x,
                y,
                movendo: false,
                destino: None,
            })
        });
        if let Some(inicio) = inicio {
            SetCapture(hwnd);
            if GetCapture() == hwnd {
                ARRASTE.set(Some(inicio));
            }
        }
        return false;
    }
    let Some(mut gesto) = ARRASTE.get() else {
        return false;
    };
    if !matches!(msg, WM_LBUTTONUP | WM_MOUSEMOVE) {
        return false;
    }
    ATUAL.with(|l| {
        let l = l.borrow();
        let x = px as f32 / l.escala;
        let y = py as f32 / l.escala - l.base;
        gesto.movendo |= (x - gesto.x).abs().max((y - gesto.y).abs()) >= 7.;
        if gesto.movendo {
            gesto.destino = insercao(&l, gesto.origem, x, y);
        }
    });
    if msg == WM_MOUSEMOVE {
        if gesto.movendo {
            SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
            if gesto.destino != destino() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
        ARRASTE.set(Some(gesto));
        return gesto.movendo;
    }
    cancelar(hwnd);
    IGNORAR_SOLTURA.set(false);
    if let Some((alvo, depois)) = gesto.destino {
        let mut cfg = config::atual();
        if mover(&mut cfg.ordem, gesto.origem, alvo, depois) {
            if config::salvar(&cfg).is_ok() {
                config::aplicar(cfg);
                InvalidateRect(hwnd, null_mut(), 0);
            } else {
                MessageBoxW(
                    hwnd,
                    windows_sys::w!("Não foi possível salvar a nova ordem em orbitbar.ini."),
                    windows_sys::w!("OrbitBar"),
                    MB_ICONWARNING,
                );
            }
        }
    }
    gesto.movendo
}
pub unsafe fn cancelar(hwnd: HWND) {
    bloquear(hwnd);
    if ARRASTE.take().is_some() {
        IGNORAR_SOLTURA.set(true);
        if GetCapture() == hwnd {
            ReleaseCapture();
        }
        InvalidateRect(hwnd, null_mut(), 0);
    }
}
pub fn destino() -> Option<(Modulo, bool)> {
    ARRASTE.get().and_then(|g| g.destino)
}

#[test]
fn arrasta_sem_perder_ocultos() {
    let mut ordem = config::Config::default().ordem;
    assert!(mover(&mut ordem, Modulo::Relogio, Modulo::Apps, false));
    assert_eq!(ordem[0], "Relógio");
    assert!(mover(&mut ordem, Modulo::Relogio, Modulo::Uso, true));
    assert_eq!(ordem, config::Config::default().ordem);
    assert!(!mover(&mut ordem, Modulo::Apps, Modulo::Midia, false));
    assert!(!mover(&mut ordem, Modulo::Apps, Modulo::Apps, true));
}
#[test]
fn arraste_exige_cruzar_o_centro_e_soltar_na_barra() {
    let l = Layout::novo(1400, 36, false, true);
    let a = l.itens[0];
    let b = l.itens[1];
    assert_eq!(insercao(&l, a.modulo, b.x + 1., 18.), None);
    assert_eq!(
        insercao(&l, a.modulo, b.x + b.largura - 1., 18.),
        Some((b.modulo, true))
    );
    assert_eq!(insercao(&l, b.modulo, a.x, 18.), Some((a.modulo, false)));
    assert_eq!(insercao(&l, b.modulo, a.x, -100.), None);
}

#[test]
fn somente_corpo_de_apps_aceita_previa() {
    assert_eq!(alvo(Some(Acao::App(0))), None);
    assert_eq!(alvo(Some(Acao::Atalho(1))), None);
    assert_eq!(alvo(Some(Acao::Aplicativos)), Some(Modulo::Apps));
    assert_eq!(alvo(Some(Acao::Configurar)), None);
}
