//! Painel de áudio. Nenhuma amostra de captura é aberta: o microfone só usa o controle de mudo.
use std::{collections::BTreeMap, ptr::null};
use windows::{
    core::{Interface, Result},
    Devices::Enumeration::{DeviceClass, DeviceInformation},
    Media::Devices::{AudioDeviceRole, MediaDevice},
    Win32::{
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::{
            Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
    },
};
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};

#[derive(Clone)]
pub struct App {
    pub id: String,
    pub nome: String,
    pub volume: f32,
    pub mudo: bool,
}
#[derive(Clone, Default)]
pub struct Dados {
    pub apps: Vec<App>,
    pub saidas: Vec<String>,
    pub padrao: Option<String>,
    pub microfone: Option<bool>,
}

fn saidas() -> Result<(Vec<String>, Option<String>)> {
    let padrao = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default).ok();
    let lista = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::AudioRender)?.get()?;
    let mut nomes = Vec::new();
    let mut atual = None;
    for d in lista {
        if !d.IsEnabled().unwrap_or(false) {
            continue;
        }
        let (Ok(nome), Ok(id)) = (d.Name(), d.Id()) else {
            continue;
        };
        let nome = nome.to_string_lossy();
        if nome.trim().is_empty() {
            continue;
        }
        let mut rotulo = nome.clone();
        let mut n = 1;
        while nomes.contains(&rotulo) {
            n += 1;
            rotulo = format!("{nome} · {n}");
        }
        if padrao.as_ref() == Some(&id) {
            atual = Some(rotulo.clone());
        }
        nomes.push(rotulo);
    }
    nomes.sort_by_key(|n| (Some(n) != atual.as_ref(), n.to_lowercase()));
    Ok((nomes, atual))
}

unsafe fn identificar(dispositivo: &IMMDevice) -> Result<String> {
    let id = dispositivo.GetId()?;
    let nome = id.to_string();
    CoTaskMemFree(Some(id.0.cast()));
    Ok(nome?)
}

#[derive(Clone)]
struct Entrada {
    id: String,
    mudo: bool,
}
unsafe fn entrada(e: &IMMDeviceEnumerator) -> Result<(Entrada, IAudioEndpointVolume)> {
    let dispositivo = e.GetDefaultAudioEndpoint(eCapture, eMultimedia)?;
    let endpoint: IAudioEndpointVolume = dispositivo.Activate(CLSCTX_ALL, None)?;
    let estado = Entrada {
        id: identificar(&dispositivo)?,
        mudo: endpoint.GetMute()?.as_bool(),
    };
    Ok((estado, endpoint))
}

// Não dessilenciar outro microfone se o Windows tiver trocado o dispositivo após a pintura.
unsafe fn aplicar_microfone(e: &IMMDeviceEnumerator, anterior: &Entrada) -> Result<()> {
    let (atual, endpoint) = entrada(e)?;
    if atual.id == anterior.id && atual.mudo == anterior.mudo {
        endpoint.SetMute(!atual.mudo, null())?;
    }
    Ok(())
}
