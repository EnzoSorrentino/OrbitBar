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
                // Sem identidade de pacote não há capacidade declarada. Não faça consultas periódicas.
                if windows::ApplicationModel::Package::Current().is_err() {
                    unsafe {
                        RoUninitialize();
                    }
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

use crate::render::Tela;
const BRANCO: u32 = 0xfffafafa;
const CINZA: u32 = 0xffb0b0b7;
const LINHAS: usize = 4;

pub fn disponivel() -> bool {
    unsafe {
        if RoInitialize(RO_INIT_SINGLETHREADED).is_err() {
            return false;
        }
        let suportado =
            windows::ApplicationModel::Package::Current().is_ok() && Fonte::Current().is_ok();
        RoUninitialize();
        suportado
    }
}
fn icone(t: &Tela, x: f32, y: f32, lado: f32, a: &Aviso) {
    if let Some(img) = &a.imagem {
        t.imagem(x, y, lado, img, 32, true);
    } else if let Some(letra) = a.app.chars().next() {
        t.caixa(x, y, lado, lado, lado / 2., 0xff333338);
        t.texto(
            x + lado * 0.25,
            y,
            lado * 0.72,
            lado,
            &letra.to_uppercase().to_string(),
            lado * 0.56,
            true,
            BRANCO,
        );
    } else {
        t.simbolo(x, y, lado, lado, "\u{ea8f}", 14., CINZA);
    }
}

pub fn compacto(t: &Tela, x: f32, branco: u32) {
    let Some(itens) = lista() else {
        return;
    };
    let mut anterior = None;
    let mut n = 0;
    for a in itens.iter() {
        if anterior == Some(&a.app) {
            continue;
        }
        icone(t, x + 9. + 13. * n as f32, 8., 20., a);
        anterior = Some(&a.app);
        n += 1;
        if n == 3 {
            break;
        }
    }
    t.texto(
        x + 58.,
        0.,
        28.,
        36.,
        &itens.len().to_string(),
        12.,
        true,
        branco,
    );
}
fn paginas(n: usize) -> (usize, usize) {
    let total = n.div_ceil(LINHAS).max(1);
    (PAGINA.get().min(total - 1), total)
}
pub fn desenhar(t: &Tela, acento: u32) {
    let Some(itens) = lista() else {
        return;
    };
    let (p, total) = paginas(itens.len());
    t.texto(20., 12., 203., 30., "Notificações", 18., true, BRANCO);
    if !itens.is_empty() {
        t.texto(229., 12., 60., 30., "Limpar", 13., true, acento);
    }
    t.simbolo(299., 12., 32., 32., "\u{e70d}", 13., CINZA);
    for (i, a) in itens.iter().skip(p * LINHAS).take(LINHAS).enumerate() {
        let y = 49. + i as f32 * 44.;
        icone(t, 20., y + 7., 28., a);
        t.texto(59., y, 207., 19., &a.app, 12., true, acento);
        t.texto(282., y, 48., 19., &a.hora, 11., false, CINZA);
        t.texto(59., y + 17., 264., 22., &a.titulo, 13., false, BRANCO);
    }
    if total > 1 {
        if p > 0 {
            t.simbolo(93., 224., 32., 32., "\u{e76b}", 13., BRANCO);
        }
        if p + 1 < total {
            t.simbolo(219., 224., 32., 32., "\u{e76c}", 13., BRANCO);
        }
        let rotulo = format!("{} / {}", p + 1, total);
        t.texto(
            172. - t.largura(&rotulo, 12.) / 2.,
            224.,
            90.,
            32.,
            &rotulo,
            12.,
            false,
            CINZA,
        );
    }
    t.caixa(151., 261., 42., 4., 2., 0xff727278);
}

pub unsafe fn clicar(hwnd: HWND, x: f32, y: f32) {
    let Some(itens) = lista() else {
        crate::painel::mudar(hwnd, false);
        return;
    };
    let (p, total) = paginas(itens.len());
    if (221.0..292.).contains(&x) && (8.0..46.).contains(&y) && !itens.is_empty() {
        if MessageBoxW(
            hwnd,
            windows_sys::w!(
                "Remover da Central de Notificações do Windows todas as notificações listadas?"
            ),
            windows_sys::w!("OrbitBar"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) == IDYES
        {
            CANAL.with(|c| {
                let _ = c.tx.try_send(Pedido::Limpar(itens));
            });
            PAGINA.set(0);
        }
    } else if (224.0..256.).contains(&y) && (93.0..125.).contains(&x) && p > 0 {
        PAGINA.set(p - 1);
    } else if (224.0..256.).contains(&y) && (219.0..251.).contains(&x) && p + 1 < total {
        PAGINA.set(p + 1);
    } else if y >= 256. || (x >= 292. && y < 48.) {
        PAGINA.set(0);
        crate::painel::mudar(hwnd, false);
    }
    windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
}

#[test]
fn pagina_regride_ao_dispensar_avisos() {
    PAGINA.set(2);
    assert_eq!(paginas(10), (2, 3));
    assert_eq!(paginas(8), (1, 2));
    assert_eq!(paginas(0), (0, 1));
    PAGINA.set(0);
}
