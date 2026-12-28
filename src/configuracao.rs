//! Preferências locais. O rascunho só é devolvido ao confirmar.
use crate::{
    config::{Config, USOS},
    render::{self, Tela},
    tema,
};
use std::{cell::RefCell, mem::zeroed, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::Dialogs::*, HiDpi::*, WindowsAndMessaging::*},
};

const MAX_APPS: usize = 8;
const L: f32 = 820.;
const H: f32 = 612.;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Acao {
    Apontar,
    Alternar(usize),
    Mover(bool, usize, bool),
    Excluir(usize),
    Adicionar,
    Tema(usize),
    Uso(usize),
    Salvar,
    Cancelar,
}
#[derive(Clone, Copy)]
struct Alvo(f32, f32, f32, f32, Acao);
struct Editor {
    dados: Config,
    alvos: Vec<Alvo>,
    foco: Option<Acao>,
    salvo: bool,
    escala: f32,
    aviso: Option<&'static str>,
}
impl Editor {
    fn localizar(&self, dados: LPARAM) -> Option<Acao> {
        let x = dados as i16 as f32 / self.escala;
        let y = (dados >> 16) as i16 as f32 / self.escala;
        self.alvos
            .iter()
            .find(|&&Alvo(a, b, w, h, _)| x >= a && x < a + w && y >= b && y < b + h)
            .map(|r| r.4)
    }
    fn alterar(&mut self, a: Acao, arquivo: Option<String>) {
        use Acao::*;
        self.aviso = None;
        let d = &mut self.dados;
        match a {
            Apontar => d.expandir_ao_apontar = !d.expandir_ao_apontar,
            Alternar(i) => {
                let Some(nome) = d.ordem.get(i) else { return };
                if d.ativos.contains(nome) {
                    d.ativos.retain(|n| n != nome);
                } else {
                    d.ativos.push(nome.clone());
                }
            }
            Mover(app, i, sobe) => {
                let v = if app { &mut d.apps } else { &mut d.ordem };
                let destino = if sobe { i.saturating_sub(1) } else { i + 1 };
                if i < v.len() && destino < v.len() {
                    v.swap(i, destino);
                }
            }
            Excluir(i) => {
                if i < d.apps.len() {
                    d.apps.remove(i);
                }
            }
            Adicionar => {
                if let Some(caminho) = arquivo {
                    if !caminho.to_ascii_lowercase().ends_with(".exe") {
                        self.aviso = Some("Escolha um programa .exe.");
                    } else if d.apps.iter().any(|p| p.eq_ignore_ascii_case(&caminho)) {
                        self.aviso = Some("Este aplicativo já está fixado.");
                    } else if d.apps.len() < MAX_APPS {
                        d.apps.push(caminho);
                    }
                }
            }
            Tema(i) => d.tema = i,
            Uso(i) => {
                if let Some(pos) = d.indicadores.iter().position(|&n| n == i) {
                    if d.indicadores.len() == 1 {
                        self.aviso = Some("Escolha outro indicador antes de remover o último.");
                        return;
                    }
                    d.indicadores.remove(pos);
                } else {
                    d.indicadores.push(i);
                }
                d.uso = d.indicadores[0];
            }
            Salvar => self.salvo = true,
            Cancelar => {}
        }
    }
}
thread_local! {static EDITOR:RefCell<Option<Editor>>=const{RefCell::new(None)};}
unsafe fn selecionar(hwnd: HWND) -> Option<String> {
    let mut arquivo = vec![0u16; 32768];
    let mut info: OPENFILENAMEW = zeroed();
    info.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    info.hwndOwner = hwnd;
    info.lpstrFile = arquivo.as_mut_ptr();
    info.nMaxFile = arquivo.len() as u32;
    info.lpstrTitle = windows_sys::w!("Escolher aplicativo");
    info.lpstrFilter = windows_sys::w!("Aplicativos (*.exe)\0*.exe\0");
    info.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_DONTADDTORECENT;
    if GetOpenFileNameW(&mut info) == 0 {
        return None;
    }
    String::from_utf16(&arquivo[..arquivo.iter().position(|&v| v == 0)?]).ok()
}
const BRANCO: u32 = 0xfff6f7fa;
const CINZA: u32 = 0xffb1b6c1;
const MENTA: u32 = 0xff7aefce;
const FUNDO: u32 = 0xff101114;
const CARD: u32 = 0xff1b1d22;
const BOTAO: u32 = 0xff2a2d35;

impl Editor {
    fn desenhar(&mut self, t: &Tela) {
        use Acao::*;
        self.alvos.clear();
        let d = &self.dados;
        let foco = self.foco;
        let mut botao = |x: f32, y: f32, w: f32, h: f32, a: Acao, s: &str, selecionado: bool| {
            self.alvos.push(Alvo(x, y, w, h, a));
            let bg = match (selecionado, foco == Some(a)) {
                (true, true) => 0xffafffe5,
                (true, false) => MENTA,
                (false, true) => 0xff414550,
                _ => BOTAO,
            };
            t.caixa(x, y, w, h, 8., bg);
            let cor = if selecionado { FUNDO } else { BRANCO };
            if s.starts_with('\u{e000}') || s.chars().next().is_some_and(|c| c >= '\u{e000}') {
                t.simbolo(x, y, w, h, s, 12., cor);
            } else {
                let tamanho = if h > 34. { 14. } else { 13. };
                t.texto(
                    x + ((w - t.largura(s, tamanho)) / 2.).max(2.),
                    y,
                    w - 3.,
                    h,
                    s,
                    tamanho,
                    false,
                    cor,
                );
            }
        };
        t.caixa(0., 0., L, H, 0., FUNDO);
        t.anel(44., 40., 12., 1., MENTA);
        t.caixa(40., 36., 8., 8., 4., MENTA);
        t.texto(68., 18., 300., 44., "OrbitBar", 26., true, BRANCO);
        t.texto(
            196.,
            24.,
            360.,
            34.,
            "Personalize sua barra",
            15.,
            false,
            CINZA,
        );
        t.caixa(28., 77., 362., 320., 18., CARD);
        let ativo = d.expandir_ao_apontar;
        t.caixa(
            511.,
            21.,
            281.,
            38.,
            19.,
            if foco == Some(Apontar) { BOTAO } else { CARD },
        );
        t.caixa(
            526.,
            30.,
            34.,
            19.,
            9.5,
            if ativo { MENTA } else { 0xff555963 },
        );
        t.caixa(if ativo { 544. } else { 529. }, 33., 13., 13., 6.5, BRANCO);
        t.texto(
            572.,
            21.,
            213.,
            38.,
            "Expandir ao passar o mouse",
            14.,
            false,
            if ativo { BRANCO } else { CINZA },
        );
        t.caixa(406., 77., 386., 320., 18., CARD);
        t.texto(48., 90., 300., 30., "Módulos", 17., true, BRANCO);
        t.texto(
            48.,
            119.,
            330.,
            21.,
            "Reordene aqui ou arraste as cápsulas na barra.",
            13.,
            false,
            CINZA,
        );
        for (i, nome) in d.ordem.iter().enumerate() {
            let y = 149. + 40. * i as f32;
            let ativo = d.ativos.contains(nome);
            let a = Alternar(i);
            t.caixa(
                44.,
                y,
                234.,
                33.,
                8.,
                if foco == Some(a) { BOTAO } else { CARD },
            );
            t.caixa(
                49.,
                y + 7.,
                34.,
                19.,
                9.5,
                if ativo { MENTA } else { 0xff555963 },
            );
            t.caixa(
                if ativo { 67. } else { 52. },
                y + 10.,
                13.,
                13.,
                6.5,
                if ativo { FUNDO } else { BRANCO },
            );
            t.texto(
                96.,
                y,
                180.,
                33.,
                nome,
                14.,
                false,
                if ativo { BRANCO } else { CINZA },
            );
            if i > 0 {
                botao(
                    302.,
                    y + 2.,
                    30.,
                    29.,
                    Mover(false, i, true),
                    "\u{e70e}",
                    false,
                );
            }
            if i + 1 < d.ordem.len() {
                botao(
                    340.,
                    y + 2.,
                    30.,
                    29.,
                    Mover(false, i, false),
                    "\u{e70d}",
                    false,
                );
            }
        }
        t.texto(
            426.,
            90.,
            205.,
            30.,
            "Aplicativos fixados",
            17.,
            true,
            BRANCO,
        );
        if d.apps.len() < MAX_APPS {
            botao(668., 90., 104., 30., Adicionar, "+ Adicionar", false);
        }
        t.texto(
            426.,
            119.,
            338.,
            21.,
            &format!("{} de {MAX_APPS} atalhos", d.apps.len()),
            13.,
            false,
            CINZA,
        );
        if d.apps.is_empty() {
            t.texto(
                426.,
                170.,
                340.,
                30.,
                "Adicione seu primeiro aplicativo.",
                14.,
                false,
                CINZA,
            );
        }
        for (i, app) in d.apps.iter().take(MAX_APPS).enumerate() {
            let y = 145. + 31. * i as f32;
            let nome = std::path::Path::new(app)
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or(app);
            t.texto(426., y, 220., 28., nome, 14., false, BRANCO);
            if i > 0 {
                botao(667., y, 29., 26., Mover(true, i, true), "\u{e70e}", false);
            }
            if i + 1 < d.apps.len() {
                botao(702., y, 29., 26., Mover(true, i, false), "\u{e70d}", false);
            }
            botao(743., y, 29., 26., Excluir(i), "\u{e711}", false);
        }
        t.caixa(28., 412., 362., 104., 18., CARD);
        t.texto(46., 418., 180., 27., "Tema", 15., true, BRANCO);
        t.texto(
            46.,
            442.,
            320.,
            20.,
            "Escolha uma paleta para as cápsulas.",
            13.,
            false,
            CINZA,
        );
        for (i, n) in tema::NOMES.iter().enumerate() {
            botao(
                44. + i as f32 * 67.,
                468.,
                62.,
                34.,
                Tema(i),
                n,
                d.tema == i,
            );
        }
        t.caixa(406., 412., 386., 104., 18., CARD);
        t.texto(
            424.,
            418.,
            250.,
            27.,
            "Indicadores de uso",
            15.,
            true,
            BRANCO,
        );
        t.texto(
            424.,
            442.,
            352.,
            20.,
            "Selecione um ou mais na ordem de exibição.",
            13.,
            false,
            CINZA,
        );
        for (i, n) in USOS.iter().enumerate() {
            botao(
                422. + i as f32 * 60.,
                468.,
                54.,
                34.,
                Uso(i),
                n,
                d.indicadores.contains(&i),
            );
        }
        t.texto(
            28.,
            519.,
            770.,
            29.,
            "Notificações exigem permissão no pacote MSIX. O indicador do Codex requer o CLI conectado.",
            13.,
            false,
            CINZA,
        );
        if let Some(msg) = self.aviso {
            t.texto(28., 550., 430., 40., msg, 13., false, 0xffffac85);
        }
        botao(482., 551., 100., 40., Cancelar, "Cancelar", false);
        botao(596., 551., 196., 40., Salvar, "Salvar e abrir barra", true);
        self.alvos.push(Alvo(511., 21., 281., 38., Apontar));
        for (i, _) in d.ordem.iter().enumerate() {
            self.alvos
                .push(Alvo(44., 149. + 40. * i as f32, 234., 33., Alternar(i)));
        }
    }
}
#[test]
fn indicadores_no_rascunho_respeitam_ordem_e_minimo() {
    let mut e = Editor {
        dados: Config::default(),
        alvos: vec![],
        foco: None,
        salvo: false,
        escala: 1.,
        aviso: None,
    };
    e.alterar(Acao::Uso(0), None);
    assert!(e.aviso.is_some());
    assert_eq!(e.dados.indicadores, vec![0]);
    for i in [4, 1, 0, 5, 2, 3, 0] {
        e.alterar(Acao::Uso(i), None);
    }
    assert!(e.aviso.is_none());
    assert_eq!(e.dados.indicadores, vec![4, 1, 5, 2, 3, 0]);
    assert_eq!(e.dados.uso, 4);
}
unsafe extern "system" fn evento(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut r = zeroed();
            GetClientRect(hwnd, &mut r);
            EDITOR.with(|e| {
                if let Some(editor) = e.borrow_mut().as_mut() {
                    editor.escala = (r.right as f32 / L).min(r.bottom as f32 / H);
                    let _ = render::desenhar(dc, r.right, r.bottom, editor.escala, |t| {
                        editor.desenhar(t)
                    });
                }
            });
            EndPaint(hwnd, &ps);
        }
        WM_ERASEBKGND => return 1,
        WM_CLOSE => {
            DestroyWindow(hwnd);
        }
        WM_KEYDOWN if w == 27 => {
            DestroyWindow(hwnd);
        }
        WM_MOUSEMOVE | WM_LBUTTONUP | WM_KEYDOWN => {
            let alvo = EDITOR.with(|e| e.borrow().as_ref().and_then(|ed| ed.localizar(l)));
            if msg == WM_MOUSEMOVE {
                if alvo.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
                EDITOR.with(|e| {
                    if let Some(editor) = e.borrow_mut().as_mut() {
                        if editor.foco != alvo {
                            editor.foco = alvo;
                            InvalidateRect(hwnd, null_mut(), 0);
                        }
                    }
                });
            } else {
                let a = if msg == WM_KEYDOWN {
                    if w != 13 {
                        return 0;
                    }
                    Acao::Salvar
                } else if let Some(a) = alvo {
                    a
                } else {
                    return 0;
                };
                let arquivo = if a == Acao::Adicionar {
                    selecionar(hwnd)
                } else {
                    None
                };
                let fim = EDITOR.with(|e| {
                    let mut e = e.borrow_mut();
                    let Some(editor) = e.as_mut() else {
                        return false;
                    };
                    editor.alterar(a, arquivo);
                    editor.salvo || a == Acao::Cancelar
                });
                if fim {
                    DestroyWindow(hwnd);
                } else {
                    InvalidateRect(hwnd, null_mut(), 0);
                }
            }
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

pub fn abrir(dados: Config) -> Option<Config> {
    if EDITOR.with(|e| e.borrow().is_some()) {
        return None;
    }
    unsafe {
        let instancia = GetModuleHandleW(null_mut());
        let nome = windows_sys::w!("OrbitBar.Preferencias");
        let classe = WNDCLASSW {
            lpfnWndProc: Some(evento),
            hInstance: instancia,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: nome,
            ..zeroed()
        };
        RegisterClassW(&classe);
        let mut area: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
            return None;
        }
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let escala = (GetDpiForSystem() as f32 / 96.)
            .min((w - 50) as f32 / L)
            .min((h - 96) as f32 / H);
        let estilo = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: (L * escala).round() as i32,
            bottom: (H * escala).round() as i32,
        };
        AdjustWindowRectExForDpi(&mut r, estilo, 0, 0, GetDpiForSystem());
        let (cx, cy) = (r.right - r.left, r.bottom - r.top);
        let hwnd = CreateWindowExW(
            0,
            nome,
            windows_sys::w!("OrbitBar · Configurações"),
            estilo,
            area.left + (w - cx) / 2,
            area.top + (h - cy) / 2,
            cx,
            cy,
            null_mut(),
            null_mut(),
            instancia,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        let escuro = 1i32;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&escuro as *const i32).cast(),
            4,
        );
        EDITOR.with(|e| {
            e.replace(Some(Editor {
                dados,
                alvos: Vec::new(),
                foco: None,
                salvo: false,
                escala,
                aviso: None,
            }))
        });
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let mut msg: MSG = zeroed();
        while IsWindow(hwnd) != 0 {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                DestroyWindow(hwnd);
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        EDITOR.with(|e| e.take().filter(|s| s.salvo).map(|s| s.dados))
    }
}
