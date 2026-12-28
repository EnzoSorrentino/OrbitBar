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

fn ler_brilho() -> Option<u8> {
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
        let ok = GetMonitorBrightness(fisico.hPhysicalMonitor, &mut min, &mut atual, &mut max);
        DestroyPhysicalMonitors(1, &fisico);
        if ok == 0 {
            None
        } else {
            percentual(min, atual, max)
        }
    }
}

struct Monitor {
    pedir: SyncSender<u64>,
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
                while let Ok(sessao) = entrada.recv() {
                    if enviar.send((sessao, ler_brilho())).is_err() {
                        break;
                    }
                }
            });
        Self {
            pedir,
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
        if agora >= self.proxima {
            let _ = self.pedir.try_send(sessao);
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
