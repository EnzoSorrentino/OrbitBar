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
unsafe fn executavel(pid: u32) -> Option<String> {
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if proc.is_null() {
        return None;
    }
    let mut nome = vec![0u16; 32768];
    let mut n = nome.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, 0, nome.as_mut_ptr(), &mut n);
    CloseHandle(proc);
    if ok == 0 {
        return None;
    }
    String::from_utf16(&nome[..n as usize])
        .ok()
        .filter(|s| !s.is_empty())
}

struct Grupo {
    nome: String,
    controles: Vec<ISimpleAudioVolume>,
}
type Grupos = BTreeMap<String, Grupo>;

// Várias sessões de um mesmo executável, como abas do navegador, compartilham o controle.
// O identificador inclui a saída física para impedir que um arraste atravesse dispositivos.
unsafe fn grupos(e: &IMMDeviceEnumerator) -> Result<Grupos> {
    let dispositivo = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let saida = identificar(&dispositivo)?;
    let manager: IAudioSessionManager2 = dispositivo.Activate(CLSCTX_ALL, None)?;
    let lista = manager.GetSessionEnumerator()?;
    let mut grupos = Grupos::new();
    for i in 0..lista.GetCount()? {
        let Ok(s) = lista.GetSession(i) else { continue };
        let Ok(estado) = s.GetState() else { continue };
        if estado == AudioSessionStateExpired {
            continue;
        }
        let (Ok(ctrl), Ok(volume)) = (
            s.cast::<IAudioSessionControl2>(),
            s.cast::<ISimpleAudioVolume>(),
        ) else {
            continue;
        };
        let (chave, nome) = if ctrl.IsSystemSoundsSession().0 == 0 {
            ("@sistema".into(), "Sons do sistema".into())
        } else {
            let Some(caminho) = ctrl.GetProcessId().ok().and_then(|p| executavel(p)) else {
                continue;
            };
            (caminho.to_lowercase(), crate::janelas::nome(&caminho))
        };
        grupos
            .entry(format!("{saida}|{chave}"))
            .or_insert_with(|| Grupo {
                nome,
                controles: Vec::new(),
            })
            .controles
            .push(volume);
    }
    Ok(grupos)
}
fn normalizar(v: f32) -> Option<f32> {
    v.is_finite().then(|| v.clamp(0., 1.))
}
// O nível de uma aplicação é o máximo das sessões válidas. Só está em mudo se todas estão.
fn resumir(valores: impl Iterator<Item = (f32, bool)>) -> Option<(f32, bool)> {
    valores
        .filter_map(|(v, m)| Some((normalizar(v)?, m)))
        .reduce(|a, b| (a.0.max(b.0), a.1 && b.1))
}
unsafe fn listar(grupos: &Grupos) -> Vec<App> {
    let mut apps: Vec<_> = grupos
        .iter()
        .filter_map(|(id, g)| {
            let (volume, mudo) =
                resumir(g.controles.iter().filter_map(|c| {
                    Some((c.GetMasterVolume().ok()?, c.GetMute().ok()?.as_bool()))
                }))?;
            Some(App {
                id: id.clone(),
                nome: g.nome.clone(),
                volume,
                mudo,
            })
        })
        .collect();
    apps.sort_by_key(|a| a.nome.to_lowercase());
    apps
}
#[test]
fn nivel_por_aplicativo() {
    assert_eq!(resumir([].into_iter()), None);
    assert_eq!(
        resumir([(0.4, false), (0.8, true)].into_iter()),
        Some((0.8, false))
    );
    assert_eq!(
        resumir([(f32::NAN, false), (0.3, true)].into_iter()),
        Some((0.3, true))
    );
    assert_eq!(normalizar(-1.), Some(0.));
    assert_eq!(normalizar(1.2), Some(1.));
}

pub unsafe fn opcoes(
    menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
) -> Vec<Box<dyn FnOnce()>> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let mut acoes: Vec<Box<dyn FnOnce()>> = Vec::new();
    let mut item = |texto: String, acao: Box<dyn FnOnce()>| {
        let rotulo: Vec<u16> = texto.replace('&', "&&").encode_utf16().chain([0]).collect();
        acoes.push(acao);
        AppendMenuW(menu, MF_STRING, 100 + acoes.len(), rotulo.as_ptr());
    };
    let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
    else {
        return acoes;
    };
    if let Ok((mic, _)) = entrada(&e) {
        let en = e.clone();
        item(
            if mic.mudo {
                "Ativar microfone"
            } else {
                "Silenciar microfone"
            }
            .into(),
            Box::new(move || {
                let _ = aplicar_microfone(&en, &mic);
            }),
        );
    }
    if let Ok(grupos) = grupos(&e) {
        for app in listar(&grupos) {
            let Some(g) = grupos.get(&app.id) else {
                continue;
            };
            for delta in [-0.05f32, 0.05] {
                let controles = g.controles.clone();
                item(
                    format!(
                        "{} · {:.0}%   {}",
                        app.nome,
                        100. * app.volume,
                        if delta < 0. { "−5%" } else { "+5%" }
                    ),
                    Box::new(move || {
                        for c in controles {
                            if let Ok(v) = c.GetMasterVolume() {
                                let _ = c.SetMasterVolume((v + delta).clamp(0., 1.), null());
                            }
                        }
                    }),
                );
            }
            let controles = g.controles.clone();
            item(
                format!(
                    "{} · {}",
                    app.nome,
                    if app.mudo { "Ativar som" } else { "Silenciar" }
                ),
                Box::new(move || {
                    for c in controles {
                        let _ = c.SetMute(!app.mudo, null());
                    }
                }),
            );
        }
    }
    acoes
}
pub fn dispositivos() -> Vec<String> {
    saidas()
        .map(|(lista, padrao)| {
            lista
                .into_iter()
                .map(|s| {
                    if Some(&s) == padrao.as_ref() {
                        format!("{s} · padrão")
                    } else {
                        s
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}
