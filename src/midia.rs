use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

#[derive(Default, Clone)]
pub struct Faixa {
    pub titulo: String,
    pub artista: String,
    pub tocando: bool,
}

fn consultar(manager: &Manager) -> windows::core::Result<Faixa> {
    let sessao = manager.GetCurrentSession()?;
    let dados = sessao.TryGetMediaPropertiesAsync()?.get()?;
    Ok(Faixa {
        titulo: dados.Title()?.to_string_lossy(),
        artista: dados.Artist()?.to_string_lossy(),
        tocando: sessao.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
    })
}

#[derive(Default)]
pub struct Player {
    atual: Arc<Mutex<Faixa>>,
    parar: Arc<AtomicBool>,
}

impl Player {
    pub fn iniciar() -> Self {
        let player = Self::default();
        let atual = player.atual.clone();
        let parar = player.parar.clone();
        let _ = std::thread::Builder::new()
            .name("midia".into())
            .spawn(move || unsafe {
                if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                    return;
                }
                let mut manager = None;
                while !parar.load(Ordering::Relaxed) {
                    if manager.is_none() {
                        manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                    }
                    let faixa = manager
                        .as_ref()
                        .and_then(|m| consultar(m).ok())
                        .unwrap_or_default();
                    if let Ok(mut valor) = atual.lock() {
                        *valor = faixa;
                    }
                    std::thread::sleep(Duration::from_secs(if manager.is_some() { 1 } else { 10 }));
                }
                drop(manager);
                RoUninitialize();
            });
        player
    }
    pub fn ler(&self) -> Faixa {
        self.atual.lock().map(|f| f.clone()).unwrap_or_default()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}
thread_local! {pub static PLAYER:Player=Player::iniciar();}
