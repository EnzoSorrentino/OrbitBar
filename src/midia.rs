use std::{
    sync::{Arc, Mutex},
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
fn consultar(sessao: &Sessao, anterior: &Faixa) -> windows::core::Result<Faixa> {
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
    let tempo = tempo(sessao, &info, tocando);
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

#[derive(Clone, Copy)]
pub enum Comando {
    Anterior,
    Alternar,
    Proxima,
    Buscar(f64),
}
impl Tempo {
    fn destino(&self, f: f64) -> Option<i64> {
        let (a, b) = self.busca?;
        if !(0.0..=1.0).contains(&f) {
            return None;
        }
        let alvo = self
            .inicio
            .checked_add((self.tamanho as f64 * f).round() as i64)?;
        Some(alvo.clamp(a, b))
    }
}
#[test]
fn busca_limitada() {
    let mut t = Tempo {
        inicio: 100,
        tamanho: 1000,
        posicao: 0.,
        busca: Some((200, 900)),
    };
    assert_eq!(t.destino(0.), Some(200));
    assert_eq!(t.destino(0.5), Some(600));
    assert_eq!(t.destino(1.), Some(900));
    assert_eq!(t.destino(f64::NAN), None);
    t.busca = None;
    assert_eq!(t.destino(0.5), None);
}

fn executar(s: &Sessao, esperada: &Faixa, cmd: Comando) -> windows::core::Result<bool> {
    let dados = s.TryGetMediaPropertiesAsync()?.get()?;
    if dados.Title()?.to_string_lossy() != esperada.titulo
        || dados.Artist()?.to_string_lossy() != esperada.artista
    {
        return Ok(false);
    }
    let info = s.GetPlaybackInfo()?;
    let controles = info.Controls()?;
    let tocando = info.PlaybackStatus()? == Status::Playing;
    match cmd {
        Comando::Anterior if controles.IsPreviousEnabled()? => s.TrySkipPreviousAsync()?.get(),
        Comando::Proxima if controles.IsNextEnabled()? => s.TrySkipNextAsync()?.get(),
        Comando::Alternar if controles.IsPlayPauseToggleEnabled()? => {
            s.TryTogglePlayPauseAsync()?.get()
        }
        Comando::Alternar if tocando && controles.IsPauseEnabled()? => s.TryPauseAsync()?.get(),
        Comando::Alternar if !tocando && controles.IsPlayEnabled()? => s.TryPlayAsync()?.get(),
        Comando::Buscar(f) if controles.IsPlaybackPositionEnabled()? => {
            if let Some(alvo) = tempo(s, &info, tocando).and_then(|t| t.destino(f)) {
                return s.TryChangePlaybackPositionAsync(alvo)?.get();
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};

pub struct Player {
    atual: Arc<Mutex<(Faixa, u64)>>,
    fila: SyncSender<(u64, Comando)>,
}
pub fn enviar(c: Comando) {
    PLAYER.with(|p| {
        if let Ok(valor) = p.atual.lock() {
            if !valor.0.titulo.is_empty() {
                let _ = p.fila.try_send((valor.1, c));
            }
        }
    });
}

impl Player {
    pub fn iniciar() -> Self {
        let (fila, rx) = sync_channel(8);
        let player = Self {
            atual: Arc::default(),
            fila,
        };
        let atual = player.atual.clone();
        let _ = std::thread::Builder::new()
            .name("midia".into())
            .spawn(move || unsafe {
                if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                    return;
                }
                let mut manager = None;
                let mut sessao: Option<Sessao> = None;
                let mut faixa = Faixa::default();
                let mut revisao = 0u64;
                loop {
                    if manager.is_none() {
                        manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                    }
                    let nova = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
                    let mudou = nova != sessao;
                    sessao = nova;
                    let anterior = Faixa::default();
                    let proxima = sessao
                        .as_ref()
                        .and_then(|s| consultar(s, if mudou { &anterior } else { &faixa }).ok())
                        .unwrap_or_default();
                    // Ignorar cliques pendentes se o player ou a faixa tiver mudado.
                    if mudou || faixa.titulo != proxima.titulo || faixa.artista != proxima.artista {
                        revisao = revisao.wrapping_add(1);
                    }
                    faixa = proxima;
                    if let Ok(mut valor) = atual.lock() {
                        *valor = (faixa.clone(), revisao);
                    }
                    let pausa = Duration::from_secs(if manager.is_some() { 1 } else { 10 });
                    match rx.recv_timeout(pausa) {
                        Ok((id, cmd)) if id == revisao => {
                            if let Some(s) = sessao.as_ref() {
                                let _ = executar(s, &faixa, cmd);
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                        _ => {}
                    }
                }
                drop(sessao);
                drop(manager);
                RoUninitialize();
            });
        player
    }
    pub fn ler(&self) -> Faixa {
        self.atual.lock().map(|f| f.0.clone()).unwrap_or_default()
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
