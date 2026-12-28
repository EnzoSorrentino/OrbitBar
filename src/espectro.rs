//! Espectro da saída multimídia do Windows em modo compartilhado.
//! Só os níveis chegam à interface. As amostras vivem na janela curta da FFT.
use std::f32::consts::TAU;

const N: usize = 2048;
const LIMITES: [f32; 16] = [
    70., 100., 140., 200., 280., 400., 560., 800., 1120., 1600., 2240., 3200., 4500., 6400., 9000.,
    16000.,
];

struct Analise {
    janela: Vec<f32>,
    dados: Vec<f32>,
    pos: usize,
    bins: Vec<(f32, f32)>,
    faixas: Vec<usize>,
    anterior: [f32; 16],
}

impl Analise {
    fn nova(taxa: u32) -> Self {
        let janela = (0..N)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
            .collect();
        let faixas = (0..N / 2)
            .map(|i| {
                let hz = i as f32 * taxa as f32 / N as f32;
                LIMITES.partition_point(|limite| *limite < hz)
            })
            .collect();
        Self {
            janela,
            faixas,
            dados: vec![0.; N],
            pos: 0,
            bins: vec![(0., 0.); N],
            anterior: [0.; 16],
        }
    }

    fn amostra(&mut self, v: f32) {
        self.dados[self.pos] = if v.is_finite() { v.clamp(-1., 1.) } else { 0. };
        self.pos = (self.pos + 1) % N;
    }

    fn calcular(&mut self) -> [f32; 16] {
        // FFT radix-2 com janela de Hann para reduzir vazamento entre bandas.
        for i in 0..N {
            let j = i.reverse_bits() >> (usize::BITS - N.ilog2());
            self.bins[j] = (self.dados[(self.pos + i) % N] * self.janela[i], 0.);
        }
        let mut passo = 2;
        while passo <= N {
            let (s, c) = (-TAU / passo as f32).sin_cos();
            for grupo in self.bins.chunks_exact_mut(passo) {
                let (mut x, mut y) = (1., 0.);
                for i in 0..passo / 2 {
                    let (a, b) = grupo[i];
                    let (r, m) = grupo[i + passo / 2];
                    let (u, v) = (x * r - y * m, x * m + y * r);
                    grupo[i] = (a + u, b + v);
                    grupo[i + passo / 2] = (a - u, b - v);
                    (x, y) = (x * c - y * s, x * s + y * c);
                }
            }
            passo *= 2;
        }
        let mut potencias = [0f32; 16];
        for (&(x, y), &faixa) in self.bins.iter().zip(&self.faixas).skip(1) {
            if faixa >= 16 {
                break;
            }
            potencias[faixa] += x * x + y * y;
        }
        for (valor, p) in self.anterior.iter_mut().zip(potencias) {
            // Potência relativa a uma senoide de amplitude unitária, de -66 a 0 dB.
            let referencia = (N * N) as f32 * (3. / 32.);
            let db = 10. * (p / referencia).max(1e-10).log10();
            let novo = (1. + db / 66.).clamp(0., 1.);
            *valor = novo.max(*valor * 0.80);
        }
        self.anterior
    }
}

#[test]
fn silencio_e_amostras_invalidas_nao_criam_niveis() {
    let mut a = Analise::nova(48000);
    a.amostra(f32::NAN);
    a.amostra(f32::INFINITY);
    assert_eq!(a.calcular(), [0.; 16]);
}

#[test]
fn picos_em_bandas_distintas_e_decaimento() {
    for (taxa, hz, indice) in [(44100, 440., 6), (48000, 1000., 8), (48000, 7800., 14)] {
        let mut a = Analise::nova(taxa);
        for i in 0..N + 73 {
            a.amostra((TAU * hz * i as f32 / taxa as f32).sin());
        }
        let p = a.calcular();
        assert!(p.iter().all(|n| (0.0..=1.).contains(n)));
        assert!(p[indice] > 0.98);
        assert!(p.iter().all(|v| *v <= p[indice]));
        for _ in 0..N {
            a.amostra(0.);
        }
        let silencio = a.calcular();
        assert!(silencio[indice] < p[indice]);
    }
}

use std::{
    cell::RefCell,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::GUID,
    Win32::{
        Media::Audio::{
            eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
            IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
            WAVEFORMATEXTENSIBLE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED,
        },
    },
};

#[derive(Clone, Copy)]
enum Amostra {
    Float,
    Pcm16,
    Pcm24,
    Pcm32,
}
impl Amostra {
    fn ler(self, b: &[u8]) -> f32 {
        match self {
            Self::Float => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Self::Pcm16 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.,
            Self::Pcm24 => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.,
            Self::Pcm32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2147483648.,
        }
    }
}

struct Formato {
    taxa: u32,
    amostra: Amostra,
    bytes: usize,
    bloco: usize,
}
impl Formato {
    // O ponteiro vem de GetMixFormat e é válido até CoTaskMemFree.
    unsafe fn ler(ptr: *const WAVEFORMATEX) -> Option<Self> {
        let formato = *ptr;
        let tipo = match formato.wFormatTag {
            0xfffe if formato.cbSize >= 22 => {
                let sub = (*ptr.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat;
                if sub == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71) {
                    3
                } else if sub == GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71) {
                    1
                } else {
                    return None;
                }
            }
            outro => outro,
        };
        let amostra = match (tipo, formato.wBitsPerSample) {
            (3, 32) => Amostra::Float,
            (1, 16) => Amostra::Pcm16,
            (1, 24) => Amostra::Pcm24,
            (1, 32) => Amostra::Pcm32,
            _ => return None,
        };
        let bytes = formato.wBitsPerSample as usize / 8;
        let bloco = formato.nBlockAlign as usize;
        let taxa = formato.nSamplesPerSec;
        if bloco == 0
            || bloco != bytes * formato.nChannels as usize
            || !(8000..=384000).contains(&taxa)
        {
            return None;
        }
        Some(Self {
            taxa,
            amostra,
            bytes,
            bloco,
        })
    }
}

unsafe fn id(saida: &IMMDevice) -> Option<String> {
    let p = saida.GetId().ok()?;
    let nome = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    nome
}
type Medidor = Arc<Mutex<Option<[f32; 16]>>>;
const QUADRO: Duration = Duration::from_millis(33);
fn aguardar(fim: &Receiver<()>, tempo: Duration) -> bool {
    matches!(fim.recv_timeout(tempo), Err(RecvTimeoutError::Timeout))
}

// Sempre eRender + LOOPBACK: acompanha apenas a saída padrão, sem tocar no microfone.
unsafe fn escutar(fim: &Receiver<()>, medidor: &Medidor) -> Option<()> {
    let dispositivos: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
    let padrao = || {
        dispositivos
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
    };
    let saida = padrao()?;
    let nome = id(&saida)?;
    let cliente: IAudioClient = saida.Activate(CLSCTX_ALL, None).ok()?;
    let ptr = cliente.GetMixFormat().ok()?;
    if ptr.is_null() {
        return None;
    }
    let formato = Formato::ler(ptr).and_then(|f| {
        cliente
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                1_500_000,
                0,
                ptr,
                None,
            )
            .ok()?;
        Some(f)
    });
    CoTaskMemFree(Some(ptr.cast()));
    let f = formato?;
    let captura: IAudioCaptureClient = cliente.GetService().ok()?;
    let mut analise = Analise::nova(f.taxa);
    cliente.Start().ok()?;
    let mut verificar = Instant::now();
    let mut ultima = None;
    while aguardar(fim, QUADRO) {
        if verificar.elapsed() >= Duration::from_secs(1) {
            if id(&padrao()?)? != nome {
                return None;
            }
            verificar = Instant::now();
        }
        let mut novos = false;
        while captura.GetNextPacketSize().ok()? > 0 {
            let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
            captura
                .GetBuffer(&mut p, &mut n, &mut flags, None, None)
                .ok()?;
            if n == 0 {
                break;
            }
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                for _ in 0..n {
                    analise.amostra(0.);
                }
            } else if !p.is_null() {
                let dados = std::slice::from_raw_parts(p, f.bloco * n as usize);
                for instante in dados.chunks_exact(f.bloco) {
                    let soma = instante
                        .chunks_exact(f.bytes)
                        .map(|b| f.amostra.ler(b))
                        .sum::<f32>();
                    analise.amostra(soma / (f.bloco / f.bytes) as f32);
                }
            } else {
                let _ = captura.ReleaseBuffer(n);
                return None;
            }
            captura.ReleaseBuffer(n).ok()?;
            novos = true;
        }
        if novos {
            ultima = Some(Instant::now());
            let niveis = analise.calcular();
            *medidor.lock().ok()? = Some(niveis);
        } else if ultima.is_some_and(|t| t.elapsed() > Duration::from_millis(120)) {
            *medidor.lock().ok()? = None;
            ultima = None;
            analise.dados.fill(0.);
            analise.anterior.fill(0.);
        }
    }
    let _ = cliente.Stop();
    Some(())
}

struct Ativo {
    _encerrar: Sender<()>,
    medidor: Medidor,
}
impl Ativo {
    fn iniciar() -> Option<Self> {
        let (tx, rx) = channel();
        let medidor = Medidor::default();
        let destino = medidor.clone();
        std::thread::Builder::new()
            .name("espectro".into())
            .spawn(move || unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                while escutar(&rx, &destino).is_none() {
                    if let Ok(mut v) = destino.lock() {
                        *v = None;
                    }
                    if !aguardar(&rx, Duration::from_secs(1)) {
                        break;
                    }
                }
                CoUninitialize();
            })
            .ok()?;
        Some(Self {
            _encerrar: tx,
            medidor,
        })
    }
}
thread_local! {static AUDIO:RefCell<Option<Ativo>>=const{RefCell::new(None)};}
pub fn atualizar(ativo: bool) {
    AUDIO.with_borrow_mut(|a| {
        if !ativo {
            *a = None;
        } else if a.is_none() {
            *a = Ativo::iniciar();
        }
    });
}
pub fn niveis() -> Option<[f32; 16]> {
    AUDIO.with_borrow(|a| *a.as_ref()?.medidor.lock().ok()?)
}

#[test]
fn amostras_pcm_e_float() {
    assert_eq!(Amostra::Pcm16.ler(&[0, 128]), -1.);
    assert_eq!(Amostra::Pcm24.ler(&[0, 0, 64]), 0.5);
    assert_eq!(Amostra::Pcm32.ler(&[0, 0, 0, 128]), -1.);
    assert_eq!(Amostra::Float.ler(&0.25f32.to_le_bytes()), 0.25);
    atualizar(false);
    assert!(niveis().is_none());
}
