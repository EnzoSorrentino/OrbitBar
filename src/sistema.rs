//! Leituras físicas do Windows em segundo plano, sem solicitar acesso a SSID ou alterar rádios.
use std::{
    cell::{Cell, RefCell},
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    Devices::{
        Enumeration::DeviceInformation,
        Radios::{Radio, RadioKind, RadioState},
    },
    Media::Devices::{AudioDeviceRole, MediaDevice},
    Networking::Connectivity::NetworkInformation,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Default, Clone)]
struct Estado {
    saida: Option<String>,
    wifi: Option<&'static str>,
    bluetooth: Option<&'static str>,
    bateria: Option<(u8, bool)>,
}

fn carga(flags: u8, nivel: u8) -> Option<(u8, bool)> {
    (flags & 128 == 0 && nivel <= 100).then_some((nivel, flags & 8 != 0))
}
fn bateria() -> Option<(u8, bool)> {
    let mut b: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut b) } == 0 {
        return None;
    }
    carga(b.BatteryFlag, b.BatteryLifePercent)
}
fn saida() -> windows::core::Result<String> {
    let id = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default)?;
    let dispositivo = DeviceInformation::CreateFromIdAsync(&id)?.get()?;
    Ok(dispositivo.Name()?.to_string_lossy())
}
fn radios(d: &mut Estado) -> windows::core::Result<()> {
    for radio in Radio::GetRadiosAsync()?.get()? {
        let campo = match radio.Kind() {
            Ok(RadioKind::Bluetooth) => &mut d.bluetooth,
            Ok(RadioKind::WiFi) => &mut d.wifi,
            _ => continue,
        };
        match radio.State() {
            Ok(RadioState::On) => *campo = Some("Ativado"),
            Ok(RadioState::Off | RadioState::Disabled) if campo.is_none() => {
                *campo = Some("Desativado")
            }
            _ => {}
        }
    }
    Ok(())
}
fn consultar(winrt: bool) -> Estado {
    let mut d = Estado {
        bateria: bateria(),
        ..Default::default()
    };
    if winrt {
        d.saida = saida().ok().filter(|s| !s.trim().is_empty());
        let _ = radios(&mut d);
        if NetworkInformation::GetInternetConnectionProfile()
            .and_then(|p| p.IsWlanConnectionProfile())
            .unwrap_or(false)
        {
            d.wifi = Some("Conectado");
        }
    }
    d
}

// O desenho solicita atualização só quando necessário. Sem consultas periódicas
// enquanto a barra está oculta. A fila limitada descarta solicitações duplicadas.
#[derive(Default)]
struct Cache {
    ultima: Option<Instant>,
    valor: Arc<Mutex<Option<(Instant, Estado)>>>,
    pedir: Option<SyncSender<()>>,
}
impl Cache {
    fn iniciar() -> Self {
        let (tx, rx) = sync_channel(1);
        let c = Self {
            pedir: Some(tx),
            ..Default::default()
        };
        let valor = c.valor.clone();
        let _ = std::thread::Builder::new()
            .name("sistema".into())
            .spawn(move || {
                let winrt = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
                while rx.recv().is_ok() {
                    let dados = consultar(winrt);
                    if let Ok(mut v) = valor.lock() {
                        *v = Some((Instant::now(), dados));
                    }
                }
                if winrt {
                    unsafe {
                        RoUninitialize();
                    }
                }
            });
        c
    }
    fn ler(&mut self) -> Estado {
        if self
            .ultima
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(4))
        {
            self.ultima = Some(Instant::now());
            if let Some(tx) = &self.pedir {
                let _ = tx.try_send(());
            }
        }
        self.valor
            .lock()
            .ok()
            .and_then(|v| {
                v.as_ref()
                    .filter(|(t, _)| t.elapsed() < Duration::from_secs(12))
                    .map(|(_, d)| d.clone())
            })
            .unwrap_or_default()
    }
}
thread_local! {
    static CACHE:RefCell<Cache>=RefCell::new(Cache::iniciar());
    static ARRASTE:Cell<Option<f32>>=const{Cell::new(None)};
}
fn ler() -> Estado {
    CACHE.with(|c| c.borrow_mut().ler())
}

#[test]
fn bateria_some_quando_ausente_ou_sem_leitura() {
    assert_eq!(carga(128, 100), None);
    assert_eq!(carga(255, 25), None);
    assert_eq!(carga(8, 255), None);
    assert_eq!(carga(9, 53), Some((53, true)));
    assert_eq!(carga(0, 0), Some((0, false)));
}

use crate::{render::Tela, volume};

const BRANCO: u32 = 0xfffafafa;
const CINZA: u32 = 0xffb0b0b7;
const SOM_Y: f32 = 68.;
const SOM_X: f32 = 60.;
const TRILHO: f32 = 210.;

fn som() -> &'static str {
    if volume::silenciado() == Some(true) {
        "\u{e74f}"
    } else {
        "\u{e995}"
    }
}
fn icone_saida(nome: &str) -> &'static str {
    let n = nome.to_lowercase();
    if ["fone", "headset", "headphone", "earbud", "earphone"]
        .iter()
        .any(|s| n.contains(s))
    {
        "\u{e7f6}"
    } else {
        "\u{e7f5}"
    }
}

#[derive(Default)]
struct Faixa {
    dados: Estado,
    audio: bool,
}
impl Faixa {
    fn largura(&self) -> f32 {
        let n =
            self.dados.wifi.is_some() as u8 + self.audio as u8 + self.dados.saida.is_some() as u8;
        (16. + 28. * n as f32
            + if self.dados.bateria.is_some() {
                66.
            } else {
                0.
            })
        .max(48.)
    }
}

// O layout e a pintura usam a mesma captura se o hardware mudar no meio do quadro.
thread_local! {static FAIXA:RefCell<Faixa>=RefCell::new(Faixa::default());}
pub fn largura() -> f32 {
    let f = Faixa {
        dados: ler(),
        audio: volume::ler().is_some(),
    };
    let w = f.largura();
    FAIXA.with(|a| a.replace(f));
    w
}

pub fn compacto(t: &Tela, x: f32, branco: u32) {
    FAIXA.with(|f| {
        let f = f.borrow();
        let d = &f.dados;
        let mut px = x + (f.largura() - 28.) / 2.;
        if f.largura() > 48. {
            px = x + 8.;
        }
        for (icone, apagado) in [
            (d.wifi.map(|_| "\u{e701}"), d.wifi == Some("Desativado")),
            (f.audio.then(som), false),
            (d.saida.as_deref().map(icone_saida), false),
        ] {
            if let Some(glifo) = icone {
                t.simbolo(
                    px,
                    0.,
                    28.,
                    36.,
                    glifo,
                    15.,
                    if apagado { CINZA } else { branco },
                );
                px += 28.;
            }
        }
        if let Some((nivel, _)) = d.bateria {
            t.caixa(px + 3., 13., 19., 10., 2., 0xff64646b);
            t.caixa(px + 23., 16., 2., 4., 1., 0xffabaeb2);
            if nivel > 0 {
                t.caixa(px + 4., 14., 17. * nivel as f32 / 100., 8., 1., branco);
            }
            t.texto(
                px + 29.,
                0.,
                37.,
                36.,
                &format!("{nivel}%"),
                12.,
                true,
                branco,
            );
        } else if !f.audio && d.wifi.is_none() && d.saida.is_none() {
            t.simbolo(px, 0., 28., 36., "\u{e713}", 15., branco);
        }
    });
}

pub fn desenhar(t: &Tela, acento: u32) {
    let d = ler();
    t.texto(
        21.,
        12.,
        210.,
        26.,
        "Central de controle",
        17.,
        true,
        BRANCO,
    );
    t.simbolo(299., 10., 32., 32., "\u{e70d}", 13., CINZA);

    if let Some(n) = ARRASTE.get().or_else(volume::ler) {
        let w = n * TRILHO;
        t.simbolo(14., SOM_Y - 16., 32., 32., som(), 17., BRANCO);
        t.caixa(SOM_X, SOM_Y - 2., TRILHO, 4., 2., 0xff49494f);
        if w > 0. {
            t.caixa(SOM_X, SOM_Y - 2., w, 4., 2., acento);
        }
        t.caixa(SOM_X + w - 5., SOM_Y - 5., 10., 10., 5., BRANCO);
        t.texto(
            284.,
            SOM_Y - 14.,
            48.,
            28.,
            &format!("{:.0}%", n * 100.),
            13.,
            true,
            BRANCO,
        );
    }
    for (i, nome) in [
        "Mixer e microfone",
        "Saída de áudio",
        "Wi-Fi",
        "Bluetooth",
        "Energia e tela",
        "Não Perturbe",
    ]
    .iter()
    .enumerate()
    {
        let x = 18. + (i % 2) as f32 * 155.;
        let y = 92. + (i / 2) as f32 * 54.;
        t.caixa(x, y, 150., 49., 10., 0xff202125);
        t.texto(x + 11., y + 3., 131., 23., nome, 13., true, BRANCO);
        let detalhe = match i {
            0 => "Volume por aplicativo".into(),
            1 => d.saida.clone().unwrap_or_else(|| "Escolher saída".into()),
            2 => d.wifi.unwrap_or("Redes disponíveis").into(),
            3 => d.bluetooth.unwrap_or("Dispositivos").into(),
            4 => {
                if let Some((n, _)) = d.bateria {
                    format!("Bateria · {n}%")
                } else if let Some(b) = crate::hud::brilho() {
                    format!("Brilho · {:.0}%", 100. * b)
                } else if crate::hud::economia() == Some(true) {
                    "Economia ativada".into()
                } else {
                    "Ajustes de energia".into()
                }
            }
            _ => "Notificações".into(),
        };
        t.texto(x + 11., y + 23., 131., 21., &detalhe, 11., false, CINZA);
    }
    t.caixa(151., 261., 42., 4., 2., 0xff727278);
}

#[test]
fn largura_do_sistema_acompanha_dispositivos() {
    let mut f = Faixa::default();
    assert_eq!(f.largura(), 48.);
    f.audio = true;
    f.dados.saida = Some("USB".into());
    assert_eq!(f.largura(), 72.);
    f.dados.wifi = Some("Ativado");
    f.dados.bateria = Some((100, false));
    assert_eq!(f.largura(), 166.);
}

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::InvalidateRect,
    UI::{
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};
pub fn arrastando() -> bool {
    ARRASTE.get().is_some()
}
pub fn soltar() {
    if ARRASTE.take().is_some() {
        unsafe {
            ReleaseCapture();
        }
    }
}
fn fracao(x: f32) -> f32 {
    ((x - SOM_X) / TRILHO).clamp(0., 1.)
}

fn grupo_em(x: f32, y: f32) -> Option<usize> {
    (0..6).find(|i| {
        let a = 18. + (i % 2) as f32 * 155.;
        let b = 92. + (i / 2) as f32 * 54.;
        (a..a + 150.).contains(&x) && (b..b + 49.).contains(&y)
    })
}
#[test]
fn alvos_da_central() {
    assert_eq!(grupo_em(20., 100.), Some(0));
    assert_eq!(grupo_em(200., 213.), Some(5));
    assert_eq!(grupo_em(170., 100.), None);
}
pub unsafe fn mouse(hwnd: HWND, msg: u32, x: f32, y: f32) {
    let audio = volume::ler().is_some();
    let trilho =
        audio && (SOM_Y - y).abs() <= 16. && (SOM_X - 8. ..=SOM_X + TRILHO + 8.).contains(&x);
    if msg == WM_LBUTTONDOWN && trilho {
        SetCapture(hwnd);
        if GetCapture() == hwnd {
            ARRASTE.set(Some(fracao(x)));
        }
    }
    if arrastando() {
        let v = fracao(x);
        ARRASTE.set(Some(v));
        volume::definir(v);
        if msg == WM_LBUTTONUP {
            soltar();
        }
        InvalidateRect(hwnd, null_mut(), 0);
        return;
    }
    let mudo = audio && (SOM_Y - y).abs() <= 16. && (11.0..48.).contains(&x);
    let grupo = grupo_em(x, y);
    let fechar = y >= 255. || (y < 44. && x > 285.);
    if msg == WM_MOUSEMOVE && (mudo || grupo.is_some() || fechar || trilho) {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
    }
    if msg == WM_LBUTTONUP {
        if mudo {
            volume::mudo();
        } else if let Some(g) = grupo {
            crate::central::abrir(hwnd, g);
        } else if fechar {
            crate::painel::mudar(hwnd, false);
        }
        InvalidateRect(hwnd, null_mut(), 0);
    }
}

#[test]
fn arraste_do_sistema_respeita_os_limites() {
    assert_eq!(fracao(-100.), 0.);
    assert_eq!(fracao(SOM_X + TRILHO * 0.5), 0.5);
    assert_eq!(fracao(500.), 1.);
}
