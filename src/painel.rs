use crate::layout::Modulo;
use std::{cell::Cell, time::Instant};
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

const DURACAO: f32 = 0.30;
// Resposta de uma mola amortecida. Normalizar o último quadro evita deriva.
fn mola(t: f32) -> f32 {
    let resposta = |s: f32| 1. - (-24. * s).exp() * ((20. * s).cos() + 1.2 * (20. * s).sin());
    resposta(t.clamp(0., DURACAO)) / resposta(DURACAO)
}
#[derive(Copy, Clone)]
struct Transicao {
    inicio: Instant,
    origem: [f32; 7],
    aberto: bool,
}
impl Transicao {
    fn niveis(self, segundos: f32, ativo: Modulo) -> [f32; 7] {
        let f = mola(segundos);
        std::array::from_fn(|i| {
            let alvo = if self.aberto && i == ativo as usize {
                1.
            } else {
                0.
            };
            if segundos >= DURACAO {
                alvo
            } else {
                (self.origem[i] + (alvo - self.origem[i]) * f).max(0.)
            }
        })
    }
}
thread_local! {
    pub static MODULO:Cell<Modulo>=const{Cell::new(Modulo::Midia)};
    static NIVEIS:Cell<[f32;7]>=const{Cell::new([0.;7])};
    static MOVIMENTO:Cell<Option<Transicao>>=const{Cell::new(None)};
    pub static NIVEL:Cell<f32>=const{Cell::new(0.)};
}

pub fn nivel(modulo: Modulo) -> f32 {
    NIVEIS.get()[modulo as usize]
}
pub unsafe fn expandir(hwnd: HWND, modulo: Modulo) {
    prever(hwnd, modulo);
    SetFocus(hwnd);
}
pub unsafe fn prever(hwnd: HWND, modulo: Modulo) {
    if MODULO.get() != modulo {
        cancelar_arraste();
        MODULO.set(modulo);
        MOVIMENTO.set(None);
        NIVEL.set(nivel(modulo));
    }
    if modulo == Modulo::Volume {
        crate::central::preparar();
    }
    if modulo == Modulo::Apps {
        crate::apps::preparar();
    }
    if modulo == Modulo::Relogio {
        crate::relogio::iniciar();
    }
    mudar(hwnd, true);
}
pub fn aberto() -> bool {
    MOVIMENTO.get().is_some_and(|m| m.aberto)
}
pub unsafe fn mudar(hwnd: HWND, abrir: bool) {
    if aberto() == abrir {
        return;
    }
    MOVIMENTO.set(Some(Transicao {
        inicio: Instant::now(),
        origem: NIVEIS.get(),
        aberto: abrir,
    }));
    if !abrir {
        cancelar_arraste();
    }
    SetTimer(hwnd, 4, 15, None);
}
pub unsafe fn atualizar(hwnd: HWND) {
    if let Some(m) = MOVIMENTO.get() {
        let dt = m.inicio.elapsed().as_secs_f32();
        let niveis = m.niveis(dt, MODULO.get());
        NIVEIS.set(niveis);
        NIVEL.set(nivel(MODULO.get()).min(1.));
        if dt >= DURACAO {
            KillTimer(hwnd, 4);
            NIVEL.set(if m.aberto { 1. } else { 0. });
            if !m.aberto {
                MOVIMENTO.set(None);
            }
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
pub unsafe fn cancelar(hwnd: HWND) {
    cancelar_arraste();
    MOVIMENTO.set(None);
    NIVEIS.set([0.; 7]);
    NIVEL.set(0.);
    KillTimer(hwnd, 4);
}

#[test]
fn reverte_sem_salto() {
    let mut m = Transicao {
        inicio: Instant::now(),
        origem: [0.; 7],
        aberto: true,
    };
    let a = Modulo::Apps;
    let b = Modulo::Uso;
    let nivel = m.niveis(0.09, a);
    assert!(nivel[a as usize] > 0.5);
    m.origem = nivel;
    assert_eq!(m.niveis(0., b), nivel);
    let meio = m.niveis(0.05, b);
    assert!(meio[a as usize] > 0. && meio[b as usize] > 0.);
    assert_eq!(m.niveis(DURACAO, b)[b as usize], 1.);
    m.aberto = false;
    assert_eq!(m.niveis(DURACAO, b), [0.; 7]);
    assert!((1.0..1.03).contains(&mola(0.16)));
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::{
    midia::{self, Comando, Faixa},
    render::Tela,
    volume,
};
const BRANCO: u32 = 0xfffafafa;
const CINZA: u32 = 0xffb0b0b7;
const CONTROLES: f32 = 174.;
const SOM: f32 = 225.;

fn tempo(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
fn trilho(t: &Tela, x: f32, y: f32, w: f32, v: f32, cor: u32, interativo: bool) {
    let fim = w * v.clamp(0., 1.);
    t.caixa(x, y - 2., w, 4., 2., 0xff39393e);
    t.caixa(x, y - 2., fim, 4., 2., cor);
    if interativo {
        t.caixa(x + fim - 4.5, y - 4.5, 9., 9., 4.5, BRANCO);
    }
}

fn selecionavel(f: &Faixa) -> bool {
    f.players.len() > 1 || f.selecionado.is_some()
}
unsafe fn selecionar(hwnd: HWND, f: &Faixa) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, nome) in std::iter::once("Automático")
        .chain(f.players.iter().map(String::as_str))
        .enumerate()
    {
        let texto: Vec<u16> = nome.replace('&', "&&").encode_utf16().chain([0]).collect();
        let marca = if i.checked_sub(1) == f.selecionado {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        AppendMenuW(menu, MF_STRING | marca, i + 1, texto.as_ptr());
    }
    let mut p = std::mem::zeroed();
    GetCursorPos(&mut p);
    let opcao = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_BOTTOMALIGN,
        p.x,
        p.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    DestroyMenu(menu);
    if opcao > 0 {
        midia::enviar_para(f, Comando::Selecionar((opcao as usize).checked_sub(2)));
    }
}
#[derive(Default)]
struct Troca {
    atual: Option<Faixa>,
    saida: Option<(Faixa, Instant)>,
}
impl Troca {
    fn preparar(&mut self, f: &Faixa, agora: Instant) -> bool {
        let mudou = self
            .atual
            .as_ref()
            .is_none_or(|a| a.titulo != f.titulo || a.artista != f.artista || a.player != f.player);
        if mudou {
            self.saida = self.atual.replace(f.clone()).map(|a| (a, agora));
        } else if let Some(atual) = &mut self.atual {
            atual.capa = f.capa.clone();
        }
        if self
            .saida
            .as_ref()
            .is_some_and(|(_, inicio)| agora.duration_since(*inicio).as_millis() >= 300)
        {
            self.saida = None;
        }
        self.saida.is_some()
    }
}
thread_local! {static TROCA:std::cell::RefCell<Troca>=Default::default();}
pub fn preparar_troca(f: Option<&Faixa>) -> bool {
    TROCA.with_borrow_mut(|estado| {
        if let Some(f) = f {
            estado.preparar(f, Instant::now())
        } else {
            *estado = Troca::default();
            false
        }
    })
}
pub fn transicao(t: &Tela, f: &Faixa, desenhar: impl Fn(&Faixa)) {
    TROCA.with_borrow(|estado| {
        if let Some((anterior, inicio)) = &estado.saida {
            let p = (inicio.elapsed().as_secs_f32() / 0.30).clamp(0., 1.);
            let a = p * p * (3. - 2. * p);
            t.grupo(-6. * a, 0., 1. - a, || desenhar(anterior));
            t.grupo(6. * (1. - a), 0., a, || desenhar(f));
        } else {
            desenhar(f);
        }
    });
}
#[test]
fn troca_so_com_nova_faixa() {
    let mut estado = Troca::default();
    let mut f = Faixa::default();
    let t = Instant::now();
    assert!(!estado.preparar(&f, t));
    f.posicao = Some(42.);
    assert!(!estado.preparar(&f, t));
    f.titulo = "B".into();
    assert!(estado.preparar(&f, t));
    assert!(!estado.preparar(&f, t + std::time::Duration::from_millis(300)));
}
thread_local! {static LETRA:Cell<bool>=const{Cell::new(false)};}
pub fn desenhar(t: &Tela, f: &Faixa, acento: u32) {
    t.caixa(151., 261., 42., 4., 2., 0xff727278);
    transicao(t, f, |f| {
        if let Some(capa) = &f.capa {
            t.imagem(20., 18., 82., capa, 192, false);
        } else {
            t.caixa(20., 18., 82., 82., 12., 0xff242429);
            t.simbolo(20., 18., 82., 82., "\u{e8d6}", 30., CINZA);
        }
    });
    let fonte = if f.player.is_empty() {
        "Mídia"
    } else {
        f.player.as_str()
    };
    t.caixa(
        118.,
        16.,
        6.,
        6.,
        3.,
        if f.tocando { acento } else { CINZA },
    );
    let largura = t.texto(130., 8., 103., 22., fonte, 12., true, acento);
    if selecionavel(f) {
        t.simbolo(133. + largura, 8., 16., 22., "\u{e70d}", 10., acento);
    }
    t.simbolo(299., 12., 32., 32., "\u{e70d}", 13., CINZA);
    let linhas = crate::letras::linhas(f);
    if linhas.is_some() {
        t.texto(
            255.,
            8.,
            43.,
            22.,
            "Letra",
            12.,
            true,
            if LETRA.get() { acento } else { CINZA },
        );
    }
    if let Some(linhas) = linhas.filter(|_| LETRA.get()) {
        for (i, l) in linhas.iter().enumerate() {
            let principal = i == 1;
            t.texto(
                118.,
                33. + i as f32 * 23.,
                205.,
                23.,
                l,
                if principal { 15. } else { 12. },
                principal,
                if principal { BRANCO } else { CINZA },
            );
        }
    } else {
        transicao(t, f, |f| {
            t.texto(
                118.,
                41.,
                206.,
                30.,
                if f.titulo.is_empty() {
                    "Sem título"
                } else {
                    &f.titulo
                },
                19.,
                true,
                BRANCO,
            );
            t.texto(118., 70., 206., 21., &f.artista, 14., false, CINZA);
        });
    }
    if let (Some(atual), Some(total)) = (f.posicao, f.duracao) {
        let atual = if ARRASTE.get() == Some(Alvo::Busca) {
            total * PREVIA.get() as f64
        } else {
            atual
        };
        trilho(
            t,
            22.,
            119.,
            300.,
            (atual / total) as f32,
            acento,
            f.permite_busca,
        );
        t.texto(22., 125., 90., 17., &tempo(atual), 11., false, CINZA);
        let fim = tempo(total);
        t.texto(
            322. - t.largura(&fim, 11.),
            125.,
            90.,
            17.,
            &fim,
            11.,
            false,
            CINZA,
        );
    }
    if let Some(bandas) = crate::espectro::niveis() {
        let base = if f.posicao.is_some() { 134. } else { 112. };
        for (i, v) in bandas.iter().enumerate() {
            let h = 2. + 12. * v;
            t.caixa(133. + i as f32 * 5., base - h / 2., 3., h, 1.5, acento);
        }
    }
    let y = linha(f);
    if let Some(ativo) = f.aleatorio {
        t.simbolo(
            27.,
            y - 20.,
            40.,
            40.,
            "\u{e8b1}",
            17.,
            if ativo { acento } else { CINZA },
        );
        if ativo {
            t.caixa(45., y + 14., 4., 4., 2., acento);
        }
    }
    if let Some(modo) = f.repetir {
        t.simbolo(
            277.,
            y - 20.,
            40.,
            40.,
            if modo == 1 { "\u{e8ed}" } else { "\u{e8ee}" },
            17.,
            if modo > 0 { acento } else { CINZA },
        );
        if modo > 0 {
            t.caixa(295., y + 14., 4., 4., 2., acento);
        }
    }
    if f.anterior {
        t.simbolo(89., y - 20., 40., 40., "\u{e892}", 20., BRANCO);
    }
    if f.alternar {
        t.caixa(149., y - 23., 46., 46., 23., BRANCO);
        t.simbolo(
            if f.tocando { 149. } else { 150. },
            y - 23.,
            46.,
            46.,
            if f.tocando { "\u{e769}" } else { "\u{e768}" },
            20.,
            0xff090909,
        );
    }
    if f.proxima {
        t.simbolo(215., y - 20., 40., 40., "\u{e893}", 20., BRANCO);
    }
    if let Some(v) = volume::ler() {
        let v = if ARRASTE.get() == Some(Alvo::Volume) {
            PREVIA.get()
        } else {
            v
        };
        t.simbolo(12., SOM - 16., 32., 32., "\u{e738}", 13., BRANCO);
        trilho(t, 52., SOM, 186., v, BRANCO, true);
        t.simbolo(244., SOM - 16., 32., 32., "\u{e710}", 13., BRANCO);
        t.texto(
            284.,
            SOM - 12.,
            48.,
            24.,
            &format!("{:.0}%", v * 100.),
            12.,
            true,
            CINZA,
        );
    }
}

fn linha(f: &Faixa) -> f32 {
    if f.posicao.is_some() {
        CONTROLES
    } else {
        150.
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Alvo {
    Letra,
    Aleatorio,
    Repetir,
    Player,
    Anterior,
    Alternar,
    Proxima,
    Busca,
    Volume,
    Menos,
    Mais,
    Fechar,
}
fn alvo(x: f32, y: f32, f: &Faixa, som: bool) -> Alvo {
    if (253.0..299.).contains(&x) && y < 36. && crate::letras::linhas(f).is_some() {
        return Alvo::Letra;
    }
    if (110.0..253.).contains(&x) && y < 36. && selecionavel(f) {
        return Alvo::Player;
    }
    if (y - linha(f)).abs() <= 23. {
        if (x - 47.).abs() < 21. && f.aleatorio.is_some() {
            return Alvo::Aleatorio;
        }
        if (x - 297.).abs() < 21. && f.repetir.is_some() {
            return Alvo::Repetir;
        }
        if (x - 109.).abs() < 22. && f.anterior {
            return Alvo::Anterior;
        }
        if (x - 172.).abs() < 24. && f.alternar {
            return Alvo::Alternar;
        }
        if (x - 235.).abs() < 22. && f.proxima {
            return Alvo::Proxima;
        }
    }
    if (y - 119.).abs() < 11. && (16.0..=328.).contains(&x) && f.permite_busca {
        return Alvo::Busca;
    }
    if som && (y - SOM).abs() < 16. {
        if (12.0..44.).contains(&x) {
            return Alvo::Menos;
        }
        if (44.0..244.).contains(&x) {
            return Alvo::Volume;
        }
        if (244.0..276.).contains(&x) {
            return Alvo::Mais;
        }
    }
    Alvo::Fechar
}
#[test]
fn controles_condicionais() {
    let mut f = Faixa::default();
    assert_eq!(alvo(30., 119., &f, true), Alvo::Fechar);
    f.permite_busca = true;
    assert_eq!(alvo(30., 119., &f, true), Alvo::Busca);
    assert_eq!(alvo(110., SOM, &f, true), Alvo::Volume);
    assert_eq!(alvo(110., SOM, &f, false), Alvo::Fechar);
    for y in 246..282 {
        for x in 52..292 {
            assert_eq!(alvo(x as f32, y as f32, &f, true), Alvo::Fechar);
        }
    }
    assert_eq!(tempo(3661.), "1:01:01");
}

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
thread_local! {
    static ARRASTE:Cell<Option<Alvo>>=const{Cell::new(None)};
    static PREVIA:Cell<f32>=const{Cell::new(0.)};
}
unsafe fn cancelar_arraste() {
    crate::sistema::soltar();
    if ARRASTE.take().is_some() {
        ReleaseCapture();
    }
}
pub fn soltar() {
    crate::sistema::soltar();
    ARRASTE.set(None);
}
fn fracao(x: f32, inicio: f32, tamanho: f32) -> f32 {
    ((x - inicio) / tamanho).clamp(0., 1.)
}
pub unsafe fn mouse(hwnd: HWND, msg: u32, dados: isize) -> bool {
    if !aberto() {
        return false;
    }
    let (x, y, largura, progresso) = crate::layout::ATUAL
        .with(|l| {
            let l = l.borrow();
            let c = l.itens.iter().find(|c| c.modulo == MODULO.get())?;
            Some((
                dados as i16 as f32 / l.escala - c.x,
                (dados >> 16) as i16 as f32 / l.escala,
                c.largura,
                l.progresso,
            ))
        })
        .unwrap_or_default();
    let dentro = (0.0..largura).contains(&x);
    if !dentro && ARRASTE.get().is_none() && !crate::sistema::arrastando() {
        if msg == WM_LBUTTONUP {
            mudar(hwnd, false);
        }
        return false;
    }
    if progresso < 1. || (nivel(MODULO.get()) - 1.).abs() > 0.005 {
        if msg == WM_LBUTTONUP {
            mudar(hwnd, false);
        }
        return true;
    }
    if MODULO.get() == Modulo::Volume {
        crate::sistema::mouse(hwnd, msg, x, y);
        return true;
    }
    if MODULO.get() != Modulo::Midia {
        if msg == WM_MOUSEMOVE {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
        }
        if msg == WM_LBUTTONUP {
            match MODULO.get() {
                Modulo::Apps => crate::apps::clicar(hwnd, x, y, false),
                Modulo::Relogio => crate::relogio::clicar(hwnd, x, y),
                Modulo::Uso => crate::indicador::clicar(hwnd, x, y),
                Modulo::Notificacoes => crate::notificacoes::clicar(hwnd, x, y),
                _ => mudar(hwnd, false),
            }
        }
        return true;
    }
    let f = midia::PLAYER.with(|p| p.ler());
    let alvo = ARRASTE
        .get()
        .unwrap_or_else(|| alvo(x, y, &f, volume::ler().is_some()));
    if msg == WM_LBUTTONDOWN && matches!(alvo, Alvo::Busca | Alvo::Volume) {
        SetCapture(hwnd);
        ARRASTE.set(Some(alvo));
    }
    if msg == WM_MOUSEMOVE {
        SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_HAND));
    }
    if let Some(tipo) = ARRASTE.get() {
        if tipo == Alvo::Volume {
            PREVIA.set(fracao(x, 52., 186.));
            volume::definir(PREVIA.get());
        } else {
            PREVIA.set(fracao(x, 22., 300.));
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    if msg == WM_LBUTTONUP {
        if ARRASTE.take().is_some() {
            ReleaseCapture();
        }
        match alvo {
            Alvo::Aleatorio => midia::enviar_para(&f, Comando::Aleatorio),
            Alvo::Repetir => midia::enviar_para(&f, Comando::Repetir),
            Alvo::Letra => LETRA.set(!LETRA.get()),
            Alvo::Player => selecionar(hwnd, &f),
            Alvo::Anterior => midia::enviar_para(&f, Comando::Anterior),
            Alvo::Alternar => midia::enviar_para(&f, Comando::Alternar),
            Alvo::Proxima => midia::enviar_para(&f, Comando::Proxima),
            Alvo::Busca => midia::enviar_para(&f, Comando::Buscar(fracao(x, 22., 300.) as f64)),
            Alvo::Menos => volume::ajustar(-0.02),
            Alvo::Mais => volume::ajustar(0.02),
            Alvo::Volume => {}
            Alvo::Fechar => mudar(hwnd, false),
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    true
}
#[test]
fn limites_de_arraste() {
    assert_eq!(fracao(-20., 52., 186.), 0.);
    assert_eq!(fracao(145., 52., 186.), 0.5);
    assert_eq!(fracao(400., 22., 300.), 1.);
}
pub unsafe fn contexto_apps(hwnd: HWND) -> bool {
    if !aberto() || MODULO.get() != Modulo::Apps || NIVEL.get() < 1. {
        return false;
    }
    let mut p = std::mem::zeroed();
    if GetCursorPos(&mut p) == 0
        || windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p) == 0
    {
        return false;
    }
    let pos = crate::layout::ATUAL.with(|l| {
        let l = l.borrow();
        let c = l.itens.iter().find(|c| c.modulo == Modulo::Apps)?;
        let x = p.x as f32 / l.escala - c.x;
        (0.0..c.largura)
            .contains(&x)
            .then_some((x, p.y as f32 / l.escala))
    });
    if let Some((x, y)) = pos {
        crate::apps::clicar(hwnd, x, y, true);
        true
    } else {
        false
    }
}
#[test]
fn troca_entre_paineis_sem_colisao() {
    use crate::layout::Layout;
    MODULO.set(Modulo::Relogio);
    let mut origem = [0.; 7];
    origem[Modulo::Apps as usize] = 1.;
    let m = Transicao {
        inicio: Instant::now(),
        origem,
        aberto: true,
    };
    for h in [36, 45, 54] {
        for n in 0..=30 {
            let niveis = m.niveis(n as f32 / 100., Modulo::Relogio);
            NIVEIS.set(niveis);
            let l = Layout::expandido(1200, h, true, true, nivel(Modulo::Relogio));
            for par in l.itens.windows(2) {
                assert!((par[1].x - par[0].x - par[0].largura - 6.).abs() < 0.01);
            }
            assert!(l.base > 100.);
            assert!(l.base < 254.);
            assert!(l
                .itens
                .iter()
                .all(|c| c.x >= 0. && (c.x + c.largura) * l.escala <= 1200.));
        }
    }
    MODULO.set(Modulo::Midia);
    NIVEIS.set([0.; 7]);
}
#[test]
fn opcoes_so_quando_suportadas() {
    let mut f = Faixa::default();
    assert_eq!(alvo(47., linha(&f), &f, false), Alvo::Fechar);
    assert_eq!(alvo(297., linha(&f), &f, false), Alvo::Fechar);
    f.aleatorio = Some(false);
    f.repetir = Some(0);
    f.players = vec!["A".into(), "B".into()];
    assert_eq!(alvo(130., 18., &f, false), Alvo::Player);
    assert_eq!(alvo(47., linha(&f), &f, false), Alvo::Aleatorio);
    assert_eq!(alvo(297., linha(&f), &f, false), Alvo::Repetir);
}
