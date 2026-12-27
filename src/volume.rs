//! Volume da saída multimídia padrão. Todas as chamadas COM ficam na mesma thread.
use std::{
    ptr::null,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::Win32::{
    Media::Audio::{
        eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
        MMDeviceEnumerator,
    },
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    },
};

enum Comando {
    Definir(f32),
    Ajustar(f32),
    Mudo,
}

struct Saida {
    enviar: Sender<Comando>,
    nivel: Arc<Mutex<Option<(f32, bool)>>>,
}

thread_local! { static SAIDA: Saida = Saida::iniciar(); }

impl Saida {
    fn iniciar() -> Self {
        let (enviar, receber) = channel();
        let nivel = Arc::new(Mutex::new(None));
        let leitura = Arc::clone(&nivel);
        let _ = std::thread::Builder::new()
            .name("volume".into())
            .spawn(move || unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                let mut enumerador: Option<IMMDeviceEnumerator> = None;
                let mut pendente = None;
                loop {
                    if enumerador.is_none() {
                        enumerador = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
                    }
                    // Consulte a saída novamente após a troca de fones ou de monitor.
                    let comandos = pendente.take().into_iter().chain(receber.try_iter());
                    let resultado = enumerador
                        .as_ref()
                        .and_then(|e| consultar(e, comandos).ok());
                    if resultado.is_none() {
                        enumerador = None;
                    }
                    if let Ok(mut valor) = leitura.lock() {
                        *valor = resultado;
                    }
                    match receber.recv_timeout(Duration::from_millis(500)) {
                        Ok(c) => pendente = Some(c),
                        Err(RecvTimeoutError::Timeout) => (),
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                drop(enumerador);
                CoUninitialize();
            });
        Self { enviar, nivel }
    }
}

fn normalizar(nivel: f32) -> Option<f32> {
    nivel.is_finite().then(|| nivel.clamp(0., 1.))
}

// Agrupa movimentos sucessivos do slider para evitar reproduzir posições antigas.
unsafe fn consultar(
    enumerador: &IMMDeviceEnumerator,
    comandos: impl Iterator<Item = Comando>,
) -> windows::core::Result<(f32, bool)> {
    let saida = enumerador.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let volume: IAudioEndpointVolume = saida.Activate(CLSCTX_ALL, None)?;
    let mut nivel = volume.GetMasterVolumeLevelScalar()?;
    let mut alterar = false;
    let mut alternar_mudo = false;
    for comando in comandos {
        match comando {
            Comando::Definir(valor) => {
                nivel = valor;
                alterar = true;
            }
            Comando::Ajustar(delta) => {
                nivel = (nivel + delta).clamp(0., 1.);
                alterar = true;
            }
            Comando::Mudo => alternar_mudo = !alternar_mudo,
        }
    }
    if alterar {
        volume.SetMasterVolumeLevelScalar(nivel, null())?;
        nivel = volume.GetMasterVolumeLevelScalar()?;
    }
    if alternar_mudo {
        volume.SetMute(!volume.GetMute()?.as_bool(), null())?;
    }
    Ok((nivel, volume.GetMute()?.as_bool()))
}

/// A primeira leitura pode ficar indisponível até o Core Audio responder.
pub fn ler() -> Option<f32> {
    SAIDA.with(|s| s.nivel.lock().ok().and_then(|v| *v).map(|v| v.0))
}

pub fn silenciado() -> Option<bool> {
    SAIDA.with(|s| s.nivel.lock().ok().and_then(|v| *v).map(|v| v.1))
}

fn enviar(comando: Comando) {
    SAIDA.with(|s| {
        let _ = s.enviar.send(comando);
    });
}

pub fn definir(nivel: f32) {
    if let Some(valor) = normalizar(nivel) {
        enviar(Comando::Definir(valor));
    }
}

pub fn ajustar(delta: f32) {
    if delta.is_finite() {
        enviar(Comando::Ajustar(delta));
    }
}

pub fn mudo() {
    enviar(Comando::Mudo);
}

#[test]
fn limites_do_slider_sem_tocar_no_dispositivo() {
    assert_eq!(normalizar(-0.5), Some(0.));
    assert_eq!(normalizar(1.1), Some(1.));
    assert_eq!(normalizar(0.45), Some(0.45));
    assert_eq!(normalizar(f32::NAN), None);
}
