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
    pub players: Vec<String>,
    pub selecionado: Option<usize>,
    pub player: String,
    pub aleatorio: Option<bool>,
    pub repetir: Option<u8>,
    pub revisao: u64,
    pub(crate) relogio: Option<(std::time::Instant, f64)>,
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
    taxa: Option<f64>,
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
    let mut velocidade = None;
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
                velocidade = Some(taxa);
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
        taxa: velocidade,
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
        relogio: tempo
            .as_ref()
            .and_then(|t| t.taxa)
            .map(|taxa| (std::time::Instant::now(), taxa)),
        posicao: tempo.as_ref().map(|t| t.posicao),
        duracao: tempo.as_ref().map(|t| t.tamanho as f64 / TICKS),
        ..Default::default()
    };
    if let Some(c) = controles {
        if c.IsShuffleEnabled().unwrap_or(false) {
            faixa.aleatorio = info.IsShuffleActive().and_then(|v| v.Value()).ok();
        }
        if c.IsRepeatEnabled().unwrap_or(false) {
            faixa.repetir = info
                .AutoRepeatMode()
                .and_then(|v| v.Value())
                .ok()
                .and_then(modo);
        }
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

use windows::Media::MediaPlaybackAutoRepeatMode as Repeticao;
fn modo(m: Repeticao) -> Option<u8> {
    match m {
        Repeticao::None => Some(0),
        Repeticao::Track => Some(1),
        Repeticao::List => Some(2),
        _ => None,
    }
}
fn proximo(m: u8) -> Option<Repeticao> {
    match m {
        0 => Some(Repeticao::List),
        2 => Some(Repeticao::Track),
        1 => Some(Repeticao::None),
        _ => None,
    }
}
#[test]
fn repeticao_sem_modos_desconhecidos() {
    assert_eq!(modo(Repeticao(3)), None);
    assert_eq!(proximo(3), None);
    for (atual, novo) in [(0, 2), (2, 1), (1, 0)] {
        assert_eq!(proximo(atual).and_then(modo), Some(novo));
    }
}

#[derive(Clone, Copy)]
pub enum Comando {
    Aleatorio,
    Repetir,
    Selecionar(Option<usize>),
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
        taxa: None,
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
    if matches!(cmd, Comando::Alternar) && tocando != esperada.tocando {
        return Ok(false);
    }
    match cmd {
        Comando::Aleatorio if controles.IsShuffleEnabled()? => {
            let valor = info.IsShuffleActive()?.Value()?;
            if esperada.aleatorio != Some(valor) {
                return Ok(false);
            }
            s.TryChangeShuffleActiveAsync(!valor)?.get()
        }
        Comando::Repetir if controles.IsRepeatEnabled()? => {
            let atual = modo(info.AutoRepeatMode()?.Value()?);
            if atual != esperada.repetir {
                return Ok(false);
            }
            let Some(novo) = atual.and_then(proximo) else {
                return Ok(false);
            };
            s.TryChangeAutoRepeatModeAsync(novo)?.get()
        }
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

fn nome_simples(id: &str) -> String {
    let base = id.rsplit(['\\', '/']).next().unwrap_or("").trim();
    let base = base
        .split('!')
        .next()
        .unwrap_or("")
        .split('_')
        .next()
        .unwrap_or("");
    match base.to_lowercase().as_str() {
        "spotify" | "spotify.exe" | "spotifyab.spotifymusic" => "Spotify".into(),
        "chrome" | "chrome.exe" => "Google Chrome".into(),
        "msedge" | "msedge.exe" => "Microsoft Edge".into(),
        "firefox" | "firefox.exe" => "Firefox".into(),
        "" => "Reprodutor".into(),
        _ => base.strip_suffix(".exe").unwrap_or(base).into(),
    }
}
fn nome(s: &Sessao) -> String {
    let id = s.SourceAppUserModelId().unwrap_or_default();
    windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&id)
        .and_then(|app| app.DisplayInfo())
        .and_then(|d| d.DisplayName())
        .ok()
        .map(|v| v.to_string_lossy())
        .filter(|nome| !nome.trim().is_empty())
        .unwrap_or_else(|| nome_simples(&id.to_string_lossy()))
}

fn distinguir(nomes: &[String]) -> Vec<String> {
    nomes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if nomes.iter().filter(|m| *m == n).count() < 2 {
                n.clone()
            } else {
                let numero = nomes[..=i].iter().filter(|m| *m == n).count();
                format!("{n} · {numero}")
            }
        })
        .collect()
}

// O índice serve apenas à interface. A seleção persiste pela identidade da sessão,
// inclusive se duas abas do mesmo navegador tiverem o mesmo AppUserModelId.
fn escolher<T: PartialEq>(
    lista: &[T],
    fixa: Option<&T>,
    atual: Option<&T>,
) -> (Option<usize>, Option<usize>) {
    let indice = |s: &T| lista.iter().position(|v| v == s);
    let selecionado = fixa.and_then(indice);
    (
        selecionado,
        selecionado
            .or_else(|| atual.and_then(indice))
            .or_else(|| (!lista.is_empty()).then_some(0)),
    )
}
#[test]
fn identidade_nao_depende_de_ordem_ou_nome() {
    assert_eq!(escolher(&[1, 2], Some(&2), Some(&1)), (Some(1), Some(1)));
    assert_eq!(escolher(&[2, 1], Some(&2), Some(&1)), (Some(0), Some(0)));
    assert_eq!(escolher(&[1], Some(&2), Some(&1)), (None, Some(0)));
    assert_eq!(escolher::<i32>(&[], None, None), (None, None));
    assert_eq!(
        nome_simples("SpotifyAB.SpotifyMusic_abc!Spotify"),
        "Spotify"
    );
    assert_eq!(
        distinguir(&["A".into(), "B".into(), "A".into()]),
        ["A · 1", "B", "A · 2"]
    );
}

use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};

pub struct Player {
    atual: Arc<Mutex<Faixa>>,
    fila: SyncSender<(u64, Comando)>,
}
pub fn enviar(c: Comando) {
    PLAYER.with(|p| enviar_para(&p.ler(), c));
}
pub fn enviar_para(f: &Faixa, c: Comando) {
    if !f.titulo.is_empty() || matches!(c, Comando::Selecionar(_)) {
        PLAYER.with(|p| {
            let _ = p.fila.try_send((f.revisao, c));
        });
    }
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
                let mut fixa: Option<Sessao> = None;
                let mut sessoes = Vec::<Sessao>::new();
                let mut nomes = vec![];
                loop {
                    if manager.is_none() {
                        manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                    }
                    let padrao = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
                    let mut lista: Vec<Sessao> = manager
                        .as_ref()
                        .and_then(|m| m.GetSessions().ok())
                        .map(|v| v.into_iter().collect())
                        .unwrap_or_default();
                    if lista.is_empty() {
                        lista.extend(padrao.iter().cloned());
                    }
                    let nova_lista = lista != sessoes;
                    if nova_lista {
                        nomes = distinguir(&lista.iter().map(nome).collect::<Vec<_>>());
                        sessoes = lista;
                    }
                    let (selecionado, preferida) =
                        escolher(&sessoes, fixa.as_ref(), padrao.as_ref());
                    if selecionado.is_none() {
                        fixa = None;
                    }
                    let anterior = Faixa::default();
                    let mut nova = None;
                    let mut proxima = Faixa::default();
                    // Em automático, ignore a sessão vazia do sistema se outra tem faixa.
                    for i in preferida.into_iter().chain(
                        (0..sessoes.len())
                            .filter(|i| selecionado.is_none() && Some(*i) != preferida),
                    ) {
                        let s = &sessoes[i];
                        let base = if sessao.as_ref() == Some(s) {
                            &faixa
                        } else {
                            &anterior
                        };
                        let mut dados = consultar(s, base).unwrap_or_default();
                        if dados.titulo.trim().is_empty() && selecionado.is_none() {
                            continue;
                        }
                        dados.player = nomes[i].clone();
                        proxima = dados;
                        nova = Some(s.clone());
                        break;
                    }
                    proxima.selecionado = selecionado;
                    proxima.players = nomes.clone();
                    if nova_lista
                        || nova != sessao
                        || faixa.selecionado != selecionado
                        || faixa.titulo != proxima.titulo
                        || faixa.artista != proxima.artista
                        || faixa.aleatorio != proxima.aleatorio
                        || faixa.repetir != proxima.repetir
                        || faixa.tocando != proxima.tocando
                    {
                        revisao = revisao.wrapping_add(1);
                    }
                    sessao = nova;
                    proxima.revisao = revisao;
                    faixa = proxima;
                    if let Ok(mut valor) = atual.lock() {
                        *valor = faixa.clone();
                    }
                    let pausa = Duration::from_secs(if manager.is_some() { 1 } else { 10 });
                    match rx.recv_timeout(pausa) {
                        Ok((id, cmd)) if id == revisao => {
                            if let Comando::Selecionar(indice) = cmd {
                                match indice {
                                    None => fixa = None,
                                    Some(i) if i < sessoes.len() => fixa = Some(sessoes[i].clone()),
                                    _ => {}
                                }
                            } else if let Some(s) = sessao.as_ref() {
                                let _ = executar(s, &faixa, cmd);
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                        _ => {}
                    }
                }
                drop(fixa);
                drop(sessoes);
                drop(sessao);
                drop(manager);
                RoUninitialize();
            });
        player
    }
    pub fn ler(&self) -> Faixa {
        let mut f = self.atual.lock().map(|f| f.clone()).unwrap_or_default();
        f.avancar(std::time::Instant::now());
        f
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
impl Faixa {
    fn avancar(&mut self, agora: std::time::Instant) {
        if let (true, Some((inicio, taxa)), Some(pos), Some(total)) =
            (self.tocando, self.relogio, self.posicao, self.duracao)
        {
            let dt = agora
                .saturating_duration_since(inicio)
                .as_secs_f64()
                .min(1.);
            self.posicao = Some((pos + taxa * dt).min(total));
        }
    }
}
#[test]
fn interpola_apenas_com_relogio_valido() {
    let t = std::time::Instant::now();
    let mut f = Faixa {
        posicao: Some(1.),
        duracao: Some(3.),
        tocando: true,
        ..Default::default()
    };
    f.avancar(t);
    assert_eq!(f.posicao, Some(1.));
    f.relogio = Some((t, 1.5));
    f.avancar(t + Duration::from_millis(500));
    assert_eq!(f.posicao, Some(1.75));
    f.tocando = false;
    f.avancar(t + Duration::from_secs(1));
    assert_eq!(f.posicao, Some(1.75));
}
