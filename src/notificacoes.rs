//! Somente dados do Centro de Notificações. Nenhum conteúdo é gravado em disco.
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
};
use windows::{
    ApplicationModel::AppDisplayInfo,
    Foundation::{AsyncStatus, IAsyncOperation, Size},
    Graphics::Imaging::*,
    Win32::System::WinRT::{
        RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED,
    },
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Fonte, UserNotificationListenerAccessStatus as Acesso,
        },
        NotificationKinds, UserNotification,
    },
};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, SYSTEMTIME},
    System::{SystemInformation::GetLocalTime, Time::*},
    UI::WindowsAndMessaging::*,
};

type Imagem = Arc<[u8]>;
#[derive(Default, Clone)]
struct Aviso {
    id: u32,
    instante: i64,
    dia: (u16, u16, u16),
    hora: String,
    app: String,
    titulo: String,
    imagem: Option<Imagem>,
}
type Lista = Arc<[Aviso]>;

fn local(instante: i64) -> Option<SYSTEMTIME> {
    let arquivo = FILETIME {
        dwLowDateTime: instante as u32,
        dwHighDateTime: (instante >> 32) as u32,
    };
    unsafe {
        let mut utc = std::mem::zeroed();
        let mut data = std::mem::zeroed();
        if FileTimeToSystemTime(&arquivo, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut data) == 0
        {
            return None;
        }
        Some(data)
    }
}
fn dia(t: SYSTEMTIME) -> (u16, u16, u16) {
    (t.wYear, t.wMonth, t.wDay)
}
fn logo(app: &AppDisplayInfo) -> windows::core::Result<Imagem> {
    let arquivo = app
        .GetLogo(Size {
            Width: 32.,
            Height: 32.,
        })?
        .OpenReadAsync()?
        .get()?;
    let decoder = BitmapDecoder::CreateAsync(&arquivo)?.get()?;
    let escala = BitmapTransform::new()?;
    escala.SetScaledWidth(32)?;
    escala.SetScaledHeight(32)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &escala,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .get()?
        .DetachPixelData()?;
    Ok(Arc::from(pixels.as_slice()))
}
fn titulo(n: &UserNotification) -> windows::core::Result<String> {
    let textos = n
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
        .GetTextElements()?;
    Ok(textos.GetAt(0)?.Text()?.to_string_lossy())
}

fn ler(fonte: &Fonte, anterior: &[Aviso]) -> Option<Lista> {
    if fonte.GetAccessStatus().ok()? != Acesso::Allowed {
        return None;
    }
    let dados = fonte
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?
        .get()
        .ok()?;
    let mut avisos: Vec<Aviso> = Vec::new();
    for i in 0..dados.Size().ok()? {
        let n = dados.GetAt(i).ok()?;
        let instante = n.CreationTime().ok()?.UniversalTime;
        let t = local(instante)?;
        let info = n.AppInfo().and_then(|a| a.DisplayInfo()).ok();
        let app = info
            .as_ref()
            .and_then(|a| a.DisplayName().ok())
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let imagem = info.as_ref().and_then(|a| {
            avisos
                .iter()
                .chain(anterior)
                .find(|r| !app.is_empty() && r.app == app)
                .map(|r| r.imagem.clone())
                .unwrap_or_else(|| logo(a).ok())
        });
        avisos.push(Aviso {
            id: n.Id().ok()?,
            instante,
            dia: dia(t),
            hora: format!("{:02}:{:02}", t.wHour, t.wMinute),
            app,
            titulo: titulo(&n).unwrap_or_default(),
            imagem,
        });
    }
    if fonte.GetAccessStatus().ok()? != Acesso::Allowed {
        return None;
    }
    avisos.sort_by(|a, b| a.app.cmp(&b.app).then(b.instante.cmp(&a.instante)));
    Some(avisos.into())
}

enum Pedido {
    Atualizar,
    Limpar(Lista),
}
struct Canal {
    tx: SyncSender<Pedido>,
    lista: Arc<Mutex<Option<Lista>>>,
}
impl Canal {
    fn iniciar() -> Self {
        let (tx, rx) = sync_channel(2);
        let lista = Arc::new(Mutex::new(None));
        let destino = lista.clone();
        let _ = std::thread::Builder::new()
            .name("notificações".into())
            .spawn(move || {
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let mut anterior: Option<Lista> = None;
                while let Ok(pedido) = rx.recv() {
                    anterior = Fonte::Current().ok().and_then(|f| {
                        if let Pedido::Limpar(itens) = pedido {
                            // Preserva notificações recebidas depois do clique.
                            for aviso in itens.iter() {
                                if f.GetNotification(aviso.id)
                                    .and_then(|a| a.CreationTime())
                                    .is_ok_and(|d| d.UniversalTime == aviso.instante)
                                {
                                    let _ = f.RemoveNotification(aviso.id);
                                }
                            }
                        }
                        ler(&f, anterior.as_deref().unwrap_or_default())
                    });
                    if let Ok(mut l) = destino.lock() {
                        *l = anterior.clone();
                    }
                }
                unsafe {
                    RoUninitialize();
                }
            });
        Self { tx, lista }
    }
}
thread_local! {
    static CANAL:Canal=Canal::iniciar();
    static PAGINA:Cell<usize>=const{Cell::new(0)};
    static PEDIDO:RefCell<Option<IAsyncOperation<Acesso>>>=const{RefCell::new(None)};
    static CICLO:Cell<u32>=const{Cell::new(0)};
}
fn lista() -> Option<Lista> {
    CANAL.with(|c| c.lista.lock().ok()?.clone())
}
pub fn total() -> Option<usize> {
    lista().map(|a| a.len())
}
pub fn hoje() -> Vec<String> {
    let mut data = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut data);
    }
    let Some(itens) = lista() else {
        return vec![];
    };
    let mut recentes: Vec<_> = itens.iter().filter(|a| a.dia == dia(data)).collect();
    recentes.sort_by_key(|a| std::cmp::Reverse(a.instante));
    recentes
        .iter()
        .map(|a| {
            format!(
                "{}  {}",
                a.hora,
                if a.titulo.is_empty() {
                    &a.app
                } else {
                    &a.titulo
                }
            )
        })
        .collect()
}

fn indisponivel() {
    unsafe {
        MessageBoxW(null_mut(),windows_sys::w!("O Windows não liberou as notificações. O acesso exige permissão e pode depender da instalação com a capacidade de ler notificações. A lista permanecerá oculta."),windows_sys::w!("OrbitBar"),MB_ICONINFORMATION);
    }
}
// RequestAccessAsync deve começar na thread da interface. O timer observa a conclusão.
pub fn solicitar() {
    if PEDIDO.with(|p| p.borrow().is_some()) {
        return;
    }
    if unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_err() {
        indisponivel();
        return;
    }
    match Fonte::Current().and_then(|f| f.RequestAccessAsync()) {
        Ok(p) => PEDIDO.with(|slot| *slot.borrow_mut() = Some(p)),
        Err(_) => {
            unsafe {
                RoUninitialize();
            }
            indisponivel();
        }
    }
}

pub fn atualizar() {
    if let Some(p) = PEDIDO.with(|slot| slot.take()) {
        if p.Status().ok() == Some(AsyncStatus::Started) {
            PEDIDO.with(|slot| *slot.borrow_mut() = Some(p));
            return;
        }
        let permitido = p.GetResults().ok() == Some(Acesso::Allowed);
        drop(p);
        unsafe {
            RoUninitialize();
        }
        if !permitido {
            indisponivel();
        }
        CICLO.set(0);
    }
    if CICLO.get() == 0 {
        CANAL.with(|c| {
            let _ = c.tx.try_send(Pedido::Atualizar);
        });
    }
    CICLO.set((CICLO.get() + 1) % 4);
}
