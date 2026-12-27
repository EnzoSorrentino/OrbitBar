use crate::{
    config, icones,
    janelas::{self, Janela},
    painel,
    render::Tela,
};
use std::{cell::RefCell, sync::Arc};
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

const BRANCO: u32 = 0xfffafafa;
const CINZA: u32 = 0xffb0b0b7;
const LINHAS: usize = 4;
const INICIO: f32 = 50.;
const ALTURA: f32 = 43.;

#[derive(Clone)]
struct Item {
    nome: String,
    caminho: String,
    janela: Option<Janela>,
    fixado: bool,
    icone: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Lista {
    fixados: Vec<String>,
    abertos: Vec<Janela>,
    aba_abertos: bool,
    pagina: usize,
    visiveis: Vec<Item>,
}
thread_local! {static LISTA:RefCell<Lista>=RefCell::new(Lista::default());}

impl Lista {
    fn total(&self) -> usize {
        if self.aba_abertos {
            self.abertos.len()
        } else {
            self.fixados.len()
        }
    }
    fn paginas(&self) -> usize {
        self.total().div_ceil(LINHAS).max(1)
    }

    // Extrai ícones apenas das linhas visíveis ao mudar de página.
    fn atualizar(&mut self) {
        self.pagina = self.pagina.min(self.paginas() - 1);
        let inicio = self.pagina * LINHAS;
        self.visiveis = (inicio..self.total().min(inicio + LINHAS))
            .map(|i| {
                let (nome, caminho, janela, fixado) = if self.aba_abertos {
                    let j = &self.abertos[i];
                    let fixado = self
                        .fixados
                        .iter()
                        .any(|p| janelas::mesmo_app(p, &j.caminho));
                    (j.nome.clone(), j.caminho.clone(), Some(j.clone()), fixado)
                } else {
                    let p = &self.fixados[i];
                    let janela = self
                        .abertos
                        .iter()
                        .find(|j| janelas::mesmo_app(p, &j.caminho))
                        .cloned();
                    (janelas::nome(p), p.clone(), janela, true)
                };
                let icone = if self.aba_abertos {
                    icones::extrair(&caminho)
                } else {
                    icones::pixels(i)
                };
                Item {
                    nome,
                    caminho,
                    janela,
                    fixado,
                    icone,
                }
            })
            .collect();
    }
}

pub fn preparar() {
    let fixados = config::atual().apps;
    let mut lista = Lista {
        aba_abertos: fixados.is_empty(),
        fixados,
        abertos: janelas::listar(),
        ..Default::default()
    };
    lista.atualizar();
    LISTA.with(|l| l.replace(lista));
}

pub fn desenhar(t: &Tela, acento: u32) {
    LISTA.with(|l| {
        let l = l.borrow();
        for (abertos, x, titulo, n) in [
            (false, 20., "Fixados", l.fixados.len()),
            (true, 140., "Abertos", l.abertos.len()),
        ] {
            let ativo = l.aba_abertos == abertos;
            let cor = if ativo { BRANCO } else { CINZA };
            t.texto(x, 10., 80., 30., titulo, 14., true, cor);
            t.texto(
                x + 65.,
                10.,
                40.,
                30.,
                &n.to_string(),
                12.,
                true,
                if ativo { acento } else { CINZA },
            );
            if ativo {
                t.caixa(x, 42., 56., 2., 1., acento);
            }
        }
        t.simbolo(297., 10., 32., 32., "\u{e70d}", 13., CINZA);
        if l.visiveis.is_empty() {
            let texto = if l.aba_abertos {
                "Nenhum aplicativo aberto"
            } else {
                "Nenhum aplicativo fixado"
            };
            t.texto(20., 112., 304., 36., texto, 14., true, BRANCO);
        }
        for (i, item) in l.visiveis.iter().enumerate() {
            let y = INICIO + i as f32 * ALTURA;
            if let Some(p) = &item.icone {
                t.imagem(20., y + 9., 25., p, 32, false);
            } else {
                t.simbolo(20., y, 25., ALTURA, "\u{e71d}", 17., CINZA);
            }
            t.texto(58., y, 231., ALTURA, &item.nome, 14., true, BRANCO);
            if l.aba_abertos && item.fixado {
                t.simbolo(295., y, 26., ALTURA, "\u{e718}", 13., acento);
            } else if !l.aba_abertos && item.janela.is_some() {
                t.caixa(305., y + 18., 7., 7., 3.5, acento);
            }
        }
        t.caixa(20., 223., 304., 1., 0., 0x28ffffff);
        t.texto(
            20.,
            226.,
            199.,
            30.,
            "Botão direito para fixar ou soltar",
            11.,
            false,
            CINZA,
        );
        if l.paginas() > 1 {
            if l.pagina > 0 {
                t.simbolo(218., 225., 30., 32., "\u{e76b}", 12., BRANCO);
            }
            let pag = format!("{} / {}", l.pagina + 1, l.paginas());
            t.texto(251., 225., 45., 32., &pag, 11., true, CINZA);
            if l.pagina + 1 < l.paginas() {
                t.simbolo(296., 225., 30., 32., "\u{e76c}", 12., BRANCO);
            }
        }
        t.caixa(151., 261., 42., 4., 2., 0xff727278);
    });
}

#[derive(Debug, PartialEq)]
enum Alvo {
    Aba(bool),
    Pagina(usize),
    Linha(usize),
    Fechar,
}
fn alvo(x: f32, y: f32, l: &Lista) -> Alvo {
    if (8.0..46.).contains(&y) && (12.0..246.).contains(&x) {
        return Alvo::Aba(x >= 130.);
    }
    if (12.0..332.).contains(&x) && (INICIO..INICIO + ALTURA * LINHAS as f32).contains(&y) {
        let i = ((y - INICIO) / ALTURA) as usize;
        if i + l.pagina * LINHAS < l.total() {
            return Alvo::Linha(i);
        }
    }
    if (225.0..257.).contains(&y) {
        if (218.0..248.).contains(&x) && l.pagina > 0 {
            return Alvo::Pagina(l.pagina - 1);
        }
        if (296.0..326.).contains(&x) && l.pagina + 1 < l.paginas() {
            return Alvo::Pagina(l.pagina + 1);
        }
    }
    Alvo::Fechar
}

#[test]
fn paginas_e_limites() {
    let mut l = Lista {
        fixados: vec![String::new(); 5],
        ..Default::default()
    };
    assert_eq!(l.paginas(), 2);
    assert_eq!(alvo(159., 20., &l), Alvo::Aba(true));
    assert_eq!(alvo(300., 240., &l), Alvo::Pagina(1));
    l.pagina = 1;
    assert_eq!(alvo(226., 240., &l), Alvo::Pagina(0));
    assert_eq!(alvo(80., 51., &l), Alvo::Linha(0));
    assert_eq!(alvo(80., 94., &l), Alvo::Fechar);
    assert_eq!(alvo(176., 267., &l), Alvo::Fechar);
}

pub unsafe fn clicar(hwnd: HWND, x: f32, y: f32, direito: bool) {
    let alvo = LISTA.with(|l| alvo(x, y, &l.borrow()));
    if direito && !matches!(alvo, Alvo::Linha(_)) {
        return;
    }
    match alvo {
        Alvo::Aba(abertos) => {
            let novas = if abertos {
                Some(janelas::listar())
            } else {
                None
            };
            LISTA.with(|l| {
                let mut l = l.borrow_mut();
                if let Some(novas) = novas {
                    l.abertos = novas;
                }
                l.aba_abertos = abertos;
                l.pagina = 0;
                l.atualizar();
            });
        }
        Alvo::Pagina(p) => LISTA.with(|l| {
            let mut l = l.borrow_mut();
            l.pagina = p;
            l.atualizar();
        }),
        Alvo::Linha(i) => {
            // Não manter o empréstimo durante menus ou chamadas ao gerenciador de janelas.
            let Some((item, abertos)) = LISTA.with(|l| {
                let l = l.borrow();
                l.visiveis.get(i).map(|item| (item.clone(), l.aba_abertos))
            }) else {
                return;
            };
            if direito {
                menu(hwnd, &item);
            } else {
                painel::mudar(hwnd, false);
                if abertos {
                    if let Some(j) = &item.janela {
                        janelas::ativar(j);
                    }
                } else {
                    janelas::abrir(hwnd, &item.caminho);
                }
            }
        }
        Alvo::Fechar => painel::mudar(hwnd, false),
    }
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

fn alterar(apps: &mut Vec<String>, caminho: &str, fixado: bool) -> bool {
    let pos = apps.iter().position(|p| janelas::mesmo_app(p, caminho));
    match (pos, fixado) {
        (Some(i), true) => {
            apps.remove(i);
        }
        (None, false) if apps.len() < 8 && !caminho.is_empty() => apps.push(caminho.to_owned()),
        _ => return false,
    }
    true
}

unsafe fn menu(hwnd: HWND, item: &Item) {
    let mut dados = config::atual();
    let (estado, rotulo) = if item.fixado {
        (MF_STRING, windows_sys::w!("Desafixar da barra"))
    } else if item.caminho.is_empty() {
        (MF_GRAYED, windows_sys::w!("Executável indisponível"))
    } else if dados.apps.len() >= 8 {
        (
            MF_GRAYED,
            windows_sys::w!("Limite de 8 aplicativos fixados"),
        )
    } else {
        (MF_STRING, windows_sys::w!("Fixar na barra"))
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(menu, estado, 1, rotulo);
    let mut pos = std::mem::zeroed();
    GetCursorPos(&mut pos);
    SetForegroundWindow(hwnd);
    let escolha = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pos.x,
        pos.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
    if escolha != 1 || !alterar(&mut dados.apps, &item.caminho, item.fixado) {
        return;
    }
    if config::salvar(&dados).is_err() {
        MessageBoxW(
            hwnd,
            windows_sys::w!("Não foi possível salvar os aplicativos fixados."),
            windows_sys::w!("OrbitBar"),
            MB_ICONWARNING,
        );
        return;
    }
    config::aplicar(dados);
    LISTA.with(|l| {
        let mut l = l.borrow_mut();
        l.fixados = config::atual().apps;
        l.atualizar();
    });
}

#[test]
fn fixacao_sem_duplicatas_e_com_limite() {
    let mut apps = vec![];
    assert!(!alterar(&mut apps, "", false));
    for i in 0..8 {
        assert!(alterar(&mut apps, &format!(r"C:\app{i}.exe"), false));
    }
    assert!(!alterar(&mut apps, r"C:\nono.exe", false));
    assert!(alterar(&mut apps, r"C:\APP0.exe", true));
    assert!(!alterar(&mut apps, r"C:\APP1.exe", false));
    assert_eq!(apps.len(), 7);
}
