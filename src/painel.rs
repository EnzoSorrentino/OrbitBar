use std::{cell::Cell, time::Instant};
use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*,
};

const DURACAO: f32 = 0.250;
#[derive(Copy, Clone)]
struct Transicao {
    inicio: Instant,
    origem: f32,
    aberto: bool,
}
impl Transicao {
    fn valor(self, segundos: f32) -> f32 {
        let destino = if self.aberto { 1. } else { 0. };
        let t = (segundos / DURACAO).clamp(0., 1.);
        self.origem + (destino - self.origem) * t * t * (3. - 2. * t)
    }
}
thread_local! {
    static MOVIMENTO:Cell<Option<Transicao>>=const{Cell::new(None)};
    pub static NIVEL:Cell<f32>=const{Cell::new(0.)};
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
        origem: NIVEL.get(),
        aberto: abrir,
    }));
    if abrir {
        SetFocus(hwnd);
    }
    SetTimer(hwnd, 4, 15, None);
}
pub unsafe fn atualizar(hwnd: HWND) {
    if let Some(m) = MOVIMENTO.get() {
        let dt = m.inicio.elapsed().as_secs_f32();
        if dt >= DURACAO {
            KillTimer(hwnd, 4);
            NIVEL.set(if m.aberto { 1. } else { 0. });
            if !m.aberto {
                MOVIMENTO.set(None);
            }
        } else {
            NIVEL.set(m.valor(dt));
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
pub unsafe fn cancelar(hwnd: HWND) {
    MOVIMENTO.set(None);
    NIVEL.set(0.);
    KillTimer(hwnd, 4);
}

#[test]
fn reverte_sem_salto() {
    let mut m = Transicao {
        inicio: Instant::now(),
        origem: 0.,
        aberto: true,
    };
    assert_eq!(m.valor(0.25), 1.);
    m.origem = m.valor(0.125);
    m.aberto = false;
    assert_eq!(m.valor(0.), 0.5);
    assert_eq!(m.valor(0.25), 0.);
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

pub fn desenhar(t: &Tela, f: &Faixa, acento: u32) {
    if let Some(capa) = &f.capa {
        t.imagem(20., 18., 82., capa, 192, false);
    } else {
        t.caixa(20., 18., 82., 82., 12., 0xff242429);
        t.simbolo(20., 18., 82., 82., "\u{e8d6}", 30., CINZA);
    }
    t.texto(
        118.,
        20.,
        164.,
        17.,
        if f.tocando { "REPRODUZINDO" } else { "AGORA" },
        10.,
        true,
        acento,
    );
    t.simbolo(299., 12., 32., 32., "\u{e70d}", 13., CINZA);
    t.texto(118., 41., 206., 30., &f.titulo, 19., true, BRANCO);
    t.texto(118., 70., 206., 21., &f.artista, 14., false, CINZA);
    if let (Some(atual), Some(total)) = (f.posicao, f.duracao) {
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
    let y = linha(f);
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
    if (y - linha(f)).abs() <= 23. {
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
    assert_eq!(tempo(3661.), "1:01:01");
}
