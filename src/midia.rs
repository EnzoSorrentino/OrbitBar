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
    pub capa: Option<Arc<[u8]>>,
}

fn imagem(
    stream: windows::Storage::Streams::IRandomAccessStreamReference,
) -> windows::core::Result<Arc<[u8]>> {
    use windows::Graphics::Imaging::*;
    let arquivo = stream.OpenReadAsync()?.get()?;
    let decoder = BitmapDecoder::CreateAsync(&arquivo)?.get()?;
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(192)?;
    transform.SetScaledHeight(192)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .get()?
        .DetachPixelData()?;
    Ok(Arc::from(pixels.as_slice()))
}

fn consultar(manager: &Manager, anterior: &Faixa) -> windows::core::Result<Faixa> {
    let sessao = manager.GetCurrentSession()?;
    let dados = sessao.TryGetMediaPropertiesAsync()?.get()?;
    let titulo = dados.Title()?.to_string_lossy();
    let artista = dados.Artist()?.to_string_lossy();
    let capa =
        if anterior.titulo == titulo && anterior.artista == artista && anterior.capa.is_some() {
            anterior.capa.clone()
        } else {
            dados.Thumbnail().and_then(imagem).ok()
        };
    Ok(Faixa {
        titulo,
        capa,
        artista,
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
                    let anterior = atual.lock().map(|v| v.clone()).unwrap_or_default();
                    let faixa = manager
                        .as_ref()
                        .and_then(|m| consultar(m, &anterior).ok())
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

#[test]
fn capa_bmp_em_memoria() -> windows::core::Result<()> {
    use windows::core::Interface;
    use windows::Storage::Streams::*;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let resultado = (|| {
        let arquivo = InMemoryRandomAccessStream::new()?;
        let escritor = DataWriter::CreateDataWriter(&arquivo.GetOutputStreamAt(0)?)?;
        // BMP 1x1, 24 bits, um pixel azul, verde e vermelho em ordem BGR.
        let mut bmp = [0u8; 58];
        bmp[..2].copy_from_slice(b"BM");
        for (i, v) in [
            (2, 58),
            (10, 54),
            (14, 40),
            (18, 1),
            (22, 1),
            (26, 1),
            (28, 24),
            (34, 4),
            (54, 32),
            (55, 64),
            (56, 128),
        ] {
            bmp[i] = v;
        }
        escritor.WriteBytes(&bmp)?;
        escritor.StoreAsync()?.get()?;
        escritor.DetachStream()?;
        arquivo.Seek(0)?;
        let origem = RandomAccessStreamReference::CreateFromStream(&arquivo)?;
        let pixels = imagem(origem.cast()?)?;
        assert_eq!(pixels.len(), 192 * 192 * 4);
        assert_eq!(&pixels[..3], &[32, 64, 128]);
        Ok(())
    })();
    unsafe {
        RoUninitialize();
    }
    resultado
}
