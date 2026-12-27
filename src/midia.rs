use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Sessao,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackInfo as Info,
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
    pub posicao: Option<f64>,
    pub duracao: Option<f64>,
    pub permite_busca: bool,
    pub anterior: bool,
    pub proxima: bool,
    pub alternar: bool,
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

// WinRT expressa instantes e intervalos em unidades de 100 ns.
const TICKS: f64 = 10_000_000.;
struct Tempo {
    inicio: i64,
    tamanho: i64,
    posicao: f64,
    busca: Option<(i64, i64)>,
}

fn intervalo(inicio: i64, fim: i64, posicao: i64) -> Option<(i64, f64)> {
    let tamanho = fim.checked_sub(inicio)?;
    if tamanho <= 0 || !(inicio..=fim).contains(&posicao) {
        return None;
    }
    Some((tamanho, (posicao - inicio) as f64 / TICKS))
}

fn tempo(sessao: &Sessao, info: &Info, tocando: bool) -> Option<Tempo> {
    let linha = sessao.GetTimelineProperties().ok()?;
    let inicio = linha.StartTime().ok()?.Duration;
    let fim = linha.EndTime().ok()?.Duration;
    let (tamanho, mut posicao) = intervalo(inicio, fim, linha.Position().ok()?.Duration)?;
    // Só extrapola quando o player fornece taxa, instante e reprodução ativa.
    if tocando {
        if let (Ok(data), Ok(taxa), Ok(agora)) = (
            linha.LastUpdatedTime(),
            info.PlaybackRate().and_then(|r| r.Value()),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH),
        ) {
            let atraso =
                agora.as_secs_f64() - (data.UniversalTime as f64 / TICKS - 11_644_473_600.);
            if taxa.is_finite()
                && taxa > 0.
                && (0.0..=tamanho as f64 / TICKS / taxa).contains(&atraso)
            {
                posicao = (posicao + atraso * taxa).min(tamanho as f64 / TICKS);
            }
        }
    }
    let busca = linha
        .MinSeekTime()
        .ok()
        .zip(linha.MaxSeekTime().ok())
        .map(|(a, b)| (a.Duration.max(inicio), b.Duration.min(fim)))
        .filter(|(a, b)| b > a);
    Some(Tempo {
        inicio,
        tamanho,
        posicao,
        busca,
    })
}
#[test]
fn tempos_validos() {
    assert_eq!(
        intervalo(100, 20_000_100, 10_000_100),
        Some((20_000_000, 1.0))
    );
    assert_eq!(intervalo(0, 0, 0), None);
    assert_eq!(intervalo(0, 15, 16), None);
    assert_eq!(intervalo(i64::MIN, i64::MAX, 0), None);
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
    let info = sessao.GetPlaybackInfo()?;
    let tocando = info.PlaybackStatus()? == Status::Playing;
    let tempo = tempo(&sessao, &info, tocando);
    let controles = info.Controls().ok();
    let mut faixa = Faixa {
        titulo,
        capa,
        artista,
        tocando,
        posicao: tempo.as_ref().map(|t| t.posicao),
        duracao: tempo.as_ref().map(|t| t.tamanho as f64 / TICKS),
        ..Default::default()
    };
    if let Some(c) = controles {
        faixa.anterior = c.IsPreviousEnabled().unwrap_or(false);
        faixa.proxima = c.IsNextEnabled().unwrap_or(false);
        faixa.permite_busca = c.IsPlaybackPositionEnabled().unwrap_or(false)
            && tempo.is_some_and(|t| t.busca.is_some());
        faixa.alternar = c.IsPlayPauseToggleEnabled().unwrap_or(false)
            || (if tocando {
                c.IsPauseEnabled()
            } else {
                c.IsPlayEnabled()
            })
            .unwrap_or(false);
    }
    Ok(faixa)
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
