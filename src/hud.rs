//! Leituras de brilho do monitor principal sem bloquear a thread de desenho.
use std::{
    sync::mpsc::{sync_channel, Receiver, SyncSender},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::POINT,
    Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY},
};

fn percentual(min: u32, atual: u32, max: u32) -> Option<u8> {
    if min >= max || !(min..=max).contains(&atual) {
        return None;
    }
    Some((100. * (atual - min) as f64 / (max - min) as f64).round() as u8)
}

fn nativo(min: u32, max: u32, nivel: f32) -> Option<u32> {
    if !nivel.is_finite() || min >= max {
        return None;
    }
    Some(min + (f64::from(nivel.clamp(0., 1.)) * f64::from(max - min)).round() as u32)
}

fn consultar_brilho(ajuste: Option<f32>) -> Option<u8> {
    unsafe {
        let tela = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut n = 0;
        // Não atribuir a leitura de uma tela espelhada ao grupo todo.
        if tela.is_null() || GetNumberOfPhysicalMonitorsFromHMONITOR(tela, &mut n) == 0 || n != 1 {
            return None;
        }
        let mut fisico: PHYSICAL_MONITOR = std::mem::zeroed();
        if GetPhysicalMonitorsFromHMONITOR(tela, 1, &mut fisico) == 0 {
            return None;
        }
        let (mut min, mut atual, mut max) = (0, 0, 0);
        let handle = fisico.hPhysicalMonitor;
        let mut ok = GetMonitorBrightness(handle, &mut min, &mut atual, &mut max);
        if ok != 0 && percentual(min, atual, max).is_some() {
            if let Some(alvo) = ajuste.and_then(|v| nativo(min, max, v)) {
                // Exibir apenas a leitura confirmada pelo monitor, mesmo se ele
                // rejeitar uma alteração por estar em HDR ou outro modo fixo.
                if alvo != atual && SetMonitorBrightness(handle, alvo) != 0 {
                    ok = GetMonitorBrightness(handle, &mut min, &mut atual, &mut max);
                }
            }
        }
        DestroyPhysicalMonitors(1, &fisico);
        if ok == 0 {
            None
        } else {
            percentual(min, atual, max)
        }
    }
}

struct Monitor {
    pedir: SyncSender<(u64, Option<f32>)>,
    pendente: Option<f32>,
    resposta: Receiver<(u64, Option<u8>)>,
    proxima: Instant,
}
impl Monitor {
    fn iniciar() -> Self {
        let (pedir, entrada) = sync_channel(1);
        let (enviar, resposta) = sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("brilho".into())
            .spawn(move || {
                while let Ok((sessao, ajuste)) = entrada.recv() {
                    if enviar.send((sessao, consultar_brilho(ajuste))).is_err() {
                        break;
                    }
                }
            });
        Self {
            pedir,
            pendente: None,
            resposta,
            proxima: Instant::now(),
        }
    }

    fn atualizar(&mut self, sessao: u64, agora: Instant, anterior: Option<u8>) -> Option<u8> {
        let mut valor = anterior;
        while let Ok((origem, amostra)) = self.resposta.try_recv() {
            if origem == sessao {
                valor = amostra;
                // Não insistir em uma tela sem suporte a DDC/CI.
                if valor.is_none() {
                    self.proxima = agora + Duration::from_secs(30);
                }
            }
        }
        if valor.is_none() {
            self.pendente = None;
        }
        if self.pendente.is_some() || agora >= self.proxima {
            if self.pedir.try_send((sessao, self.pendente)).is_ok() {
                self.pendente = None;
            }
            self.proxima = agora + Duration::from_millis(500);
        }
        valor
    }
}

#[test]
fn normaliza_brilho_do_monitor() {
    assert_eq!(percentual(10, 60, 110), Some(50));
    assert_eq!(percentual(0, 0, 100), Some(0));
    assert_eq!(percentual(0, 255, 255), Some(100));
    assert_eq!(percentual(0, 0, 0), None);
    assert_eq!(percentual(5, 4, 99), None);
    assert_eq!(percentual(0, 101, 100), None);
}

#[test]
fn alvo_respeita_limites_do_dispositivo() {
    assert_eq!(nativo(10, 110, 0.5), Some(60));
    assert_eq!(nativo(10, 110, -1.), Some(10));
    assert_eq!(nativo(10, 110, 1.8), Some(110));
    assert_eq!(nativo(0, 255, 0.5), Some(128));
    assert_eq!(nativo(5, 5, 0.), None);
    assert_eq!(nativo(0, 100, f32::NAN), None);
}

use crate::{render::Tela, volume};
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Leitura {
    Som(u8, bool),
    Brilho(u8),
}

#[derive(Default)]
struct Estado {
    som: Option<(u8, bool)>,
    brilho: Option<u8>,
    ultima: Option<(Leitura, Instant)>,
}
const DURACAO: Duration = Duration::from_millis(1500);
impl Estado {
    fn observar(&mut self, som: Option<(u8, bool)>, brilho: Option<u8>, agora: Instant) {
        let evento = if let Some((valor, mudo)) = som.filter(|s| self.som.is_some_and(|v| v != *s))
        {
            Some(Leitura::Som(valor, mudo))
        } else {
            brilho
                .filter(|b| self.brilho.is_some_and(|v| v != *b))
                .map(Leitura::Brilho)
        };
        self.som = som;
        self.brilho = brilho;
        if let Some(e) = evento {
            self.ultima = Some((e, agora));
        } else if let Some((e, t)) = self.ultima {
            let ausente = match e {
                Leitura::Som(..) => som.is_none(),
                Leitura::Brilho(_) => brilho.is_none(),
            };
            if ausente || agora.duration_since(t) >= DURACAO {
                self.ultima = None;
            }
        }
    }
}

#[derive(Default)]
struct Hud {
    monitor: Option<Monitor>,
    visivel: bool,
    sessao: u64,
    estado: Estado,
}

thread_local! {static HUD:RefCell<Hud>=RefCell::new(Hud::default());}

pub fn brilho() -> Option<f32> {
    HUD.with_borrow(|h| h.estado.brilho.map(|b| b as f32 / 100.))
}

/// O estado de economia pode existir mesmo sem bateria em versões recentes do Windows.
pub fn economia() -> Option<bool> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut estado: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut estado) } == 0 {
        return None;
    }
    match estado.SystemStatusFlag {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[test]
#[ignore = "Consulta o monitor principal e o estado de energia sem alterar o sistema"]
fn diagnostico_brilho_e_energia() {
    let leitura = consultar_brilho(None);
    println!(
        "Brilho DDC/CI em % {leitura:?}, economia de energia {:?}",
        economia()
    );
    assert!(leitura.is_none_or(|valor| valor <= 100));
}

/// Consolida o arraste em um único ajuste por ciclo de leitura (200 ms).
pub fn definir_brilho(n: f32) {
    HUD.with_borrow_mut(|h| {
        if n.is_finite() && h.visivel && h.estado.brilho.is_some() {
            if let Some(m) = &mut h.monitor {
                m.pendente = Some(n.clamp(0., 1.));
            }
        }
    });
}

pub fn atualizar(visivel: bool) {
    HUD.with_borrow_mut(|h| {
        if !visivel {
            if let Some(m) = &mut h.monitor {
                m.pendente = None;
            }
            h.visivel = false;
            h.estado = Estado::default();
            return;
        }
        if !h.visivel {
            h.sessao = h.sessao.wrapping_add(1);
            h.visivel = true;
        }
        let agora = Instant::now();
        let brilho = h.monitor.get_or_insert_with(Monitor::iniciar).atualizar(
            h.sessao,
            agora,
            h.estado.brilho,
        );
        let som = volume::ler()
            .zip(volume::silenciado())
            .map(|(v, m)| ((v * 100.).round() as u8, m));
        h.estado.observar(som, brilho, agora);
    });
}
pub fn ativo() -> bool {
    HUD.with_borrow(|h| h.estado.ultima.is_some())
}

pub fn desenhar(t: &Tela, x: f32, y: f32, acento: u32) {
    let Some((tipo, inicio)) = HUD.with_borrow(|h| h.estado.ultima) else {
        return;
    };
    let tempo = inicio.elapsed().as_secs_f32();
    let alfa = ((DURACAO.as_secs_f32() - tempo) / 0.30).clamp(0., 1.);
    let (icone, valor, mudo) = match tipo {
        Leitura::Som(v, true) => ("\u{e74f}", v, true),
        Leitura::Som(v, false) => ("\u{e995}", v, false),
        Leitura::Brilho(v) => ("\u{e706}", v, false),
    };
    const BRANCO: u32 = 0xfffafafa;
    t.grupo(x, y + 4. * (1. - alfa), alfa, || {
        t.caixa(0., 0., 166., 36., 18., 0xf509090b);
        t.simbolo(6., 0., 30., 36., icone, 15., BRANCO);
        t.caixa(40., 16., 76., 4., 2., 0xff404047);
        if valor > 0 {
            t.caixa(
                40.,
                16.,
                76. * valor as f32 / 100.,
                4.,
                2.,
                if mudo { 0xff888892 } else { acento },
            );
        }
        let texto = format!("{valor}%");
        t.texto(
            154. - t.largura(&texto, 12.),
            0.,
            43.,
            36.,
            &texto,
            12.,
            true,
            BRANCO,
        );
    });
}

#[test]
fn apenas_mudancas_de_leituras_validas_geram_aviso() {
    let mut h = Estado::default();
    let agora = Instant::now();
    h.observar(Some((40, false)), Some(80), agora);
    assert!(h.ultima.is_none());
    h.observar(Some((40, true)), Some(80), agora);
    assert_eq!(h.ultima, Some((Leitura::Som(40, true), agora)));
    h.observar(Some((40, true)), Some(70), agora);
    assert_eq!(h.ultima, Some((Leitura::Brilho(70), agora)));
    h.observar(None, None, agora);
    assert!(h.ultima.is_none());
    h.observar(Some((25, false)), Some(30), agora);
    assert!(h.ultima.is_none());
    h.observar(Some((26, false)), Some(30), agora);
    assert_eq!(h.ultima, Some((Leitura::Som(26, false), agora)));
    h.observar(Some((26, false)), Some(30), agora + DURACAO);
    assert!(h.ultima.is_none());
}
