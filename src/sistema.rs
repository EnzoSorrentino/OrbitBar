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
