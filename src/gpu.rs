//! Identifica a mesma GPU nas leituras DXGI, WDDM e PDH pelo LUID do adaptador.
use windows::Win32::Graphics::Dxgi::*;
use windows_sys::{Wdk::Graphics::Direct3D::*, Win32::Foundation::LUID};

#[derive(Clone, Debug)]
pub struct Dados {
    pub uso: Option<u32>,
    pub usada: Option<u64>,
    pub total: Option<u64>,
    pub temperatura: Option<u32>,
    pub nome: String,
}

struct Adaptador {
    luid: LUID,
    chave: String,
    nome: String,
    total: Option<u64>,
}
impl Adaptador {
    // Seleção estável para que as amostras do gráfico pertençam à mesma placa.
    fn principal() -> Option<Self> {
        let fabrica: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
        let d = (0..)
            .map_while(|i| unsafe { fabrica.EnumAdapters1(i).ok() })
            .filter_map(|a| unsafe { a.GetDesc1().ok() })
            .filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .max_by_key(|d| d.DedicatedVideoMemory)?;
        let luid = LUID {
            HighPart: d.AdapterLuid.HighPart,
            LowPart: d.AdapterLuid.LowPart,
        };
        let fim = d
            .Description
            .iter()
            .position(|&v| v == 0)
            .unwrap_or(d.Description.len());
        let nome = String::from_utf16_lossy(&d.Description[..fim]);
        let chave = format!("luid_0x{:08x}_0x{:08x}_phys_0", luid.HighPart, luid.LowPart);
        Some(Self {
            luid,
            chave,
            nome,
            total: (d.DedicatedVideoMemory > 0).then_some(d.DedicatedVideoMemory as u64),
        })
    }
    fn temperatura(&self) -> Option<u32> {
        let mut abrir = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: self.luid,
            hAdapter: 0,
        };
        unsafe {
            if D3DKMTOpenAdapterFromLuid(&mut abrir) < 0 {
                return None;
            }
            let mut dados: D3DKMT_ADAPTER_PERFDATA = std::mem::zeroed();
            let mut consulta = D3DKMT_QUERYADAPTERINFO {
                hAdapter: abrir.hAdapter,
                Type: KMTQAITYPE_ADAPTERPERFDATA,
                pPrivateDriverData: std::ptr::addr_of_mut!(dados).cast(),
                PrivateDriverDataSize: std::mem::size_of_val(&dados) as u32,
            };
            let status = D3DKMTQueryAdapterInfo(&mut consulta);
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: abrir.hAdapter,
            });
            // O WDDM usa décimos de °C. Muitos drivers sem sensor retornam zero.
            (status >= 0 && (1..=1500).contains(&dados.Temperature))
                .then(|| (dados.Temperature + 5) / 10)
        }
    }
}

use std::{
    collections::HashMap,
    ptr::{null, null_mut},
};
use windows_sys::Win32::System::Performance::*;

struct Contadores {
    consulta: isize,
    motores: Option<isize>,
    memoria: Option<isize>,
    anterior: bool,
}
impl Drop for Contadores {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.consulta);
        }
    }
}
impl Contadores {
    fn abrir() -> Option<Self> {
        let mut consulta = 0;
        if unsafe { PdhOpenQueryW(null(), 0, &mut consulta) } != 0 {
            return None;
        }
        let adicionar = |nome: &str| {
            let chave: Vec<_> = nome.encode_utf16().chain([0]).collect();
            let mut h = 0;
            (unsafe { PdhAddEnglishCounterW(consulta, chave.as_ptr(), 0, &mut h) } == 0)
                .then_some(h)
        };
        Some(Self {
            consulta,
            motores: adicionar(r"\GPU Engine(*)\Utilization Percentage"),
            memoria: adicionar(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            anterior: false,
        })
    }
    fn ler(&mut self, chave: &str) -> (Option<u32>, Option<u64>) {
        let previa = self.anterior;
        self.anterior = unsafe { PdhCollectQueryData(self.consulta) == 0 };
        if !self.anterior {
            return (None, None);
        }
        let uso = if previa {
            self.motores
                .and_then(amostras)
                .and_then(|dados| ocupacao(chave, dados))
        } else {
            None
        };
        let memoria = self.memoria.and_then(amostras).and_then(|itens| {
            itens
                .into_iter()
                .find(|(nome, _)| nome == chave)
                .map(|(_, v)| v as u64)
        });
        (uso, memoria)
    }
}

fn amostras(contador: isize) -> Option<Vec<(String, f64)>> {
    let (mut bytes, mut n) = (0, 0);
    unsafe {
        if PdhGetFormattedCounterArrayW(contador, PDH_FMT_DOUBLE, &mut bytes, &mut n, null_mut())
            != PDH_MORE_DATA
        {
            return None;
        }
        // Instâncias de processos podem surgir entre a consulta de tamanho e a leitura.
        for _ in 0..3 {
            if !(1..=16 * 1024 * 1024).contains(&bytes) {
                return None;
            }
            let mut memoria = vec![0u64; (bytes as usize).div_ceil(8)];
            let ptr = memoria.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let status =
                PdhGetFormattedCounterArrayW(contador, PDH_FMT_DOUBLE, &mut bytes, &mut n, ptr);
            if status == PDH_MORE_DATA {
                continue;
            }
            if status != 0
                || n as usize
                    > memoria.len() * 8 / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
            {
                return None;
            }
            let itens = std::slice::from_raw_parts(ptr, n as usize);
            return Some(
                itens
                    .iter()
                    .filter_map(|item| {
                        if item.szName.is_null()
                            || !matches!(
                                item.FmtValue.CStatus,
                                PDH_CSTATUS_NEW_DATA | PDH_CSTATUS_VALID_DATA
                            )
                        {
                            return None;
                        }
                        let valor = item.FmtValue.Anonymous.doubleValue;
                        if !valor.is_finite() || valor < 0. {
                            return None;
                        }
                        let nome = windows::core::PWSTR(item.szName).to_string().ok()?;
                        Some((nome.to_ascii_lowercase(), valor))
                    })
                    .collect(),
            );
        }
    }
    None
}

// O Gerenciador de Tarefas representa a GPU pelo motor mais ocupado.
// Somar motores independentes inflaria o percentual quando trabalham em paralelo.
fn ocupacao(chave: &str, itens: Vec<(String, f64)>) -> Option<u32> {
    let mut motores = HashMap::<u32, f64>::new();
    for (nome, v) in itens {
        let Some((_, id)) = nome.split_once("_luid_") else {
            continue;
        };
        let Some(sufixo) = id.strip_prefix(chave.strip_prefix("luid_")?) else {
            continue;
        };
        let Some(motor) = sufixo
            .strip_prefix("_eng_")
            .and_then(|s| s.split('_').next())
            .and_then(|s| s.parse().ok())
        else {
            continue;
        };
        *motores.entry(motor).or_default() += v;
    }
    motores
        .into_values()
        .reduce(f64::max)
        .map(|v| v.round().min(100.) as u32)
}

#[test]
fn separa_placas_e_motores() {
    let id = "luid_0x00000000_0x00000001_phys_0";
    let uma = |pid: u32, motor: u32, v: f64| (format!("pid_{pid}_{id}_eng_{motor}_engtype_3d"), v);
    assert_eq!(ocupacao(id, vec![]), None);
    assert_eq!(ocupacao(id, vec![uma(1, 0, 0.)]), Some(0));
    assert_eq!(
        ocupacao(
            id,
            vec![
                uma(1, 0, 13.),
                uma(2, 0, 24.),
                uma(2, 1, 30.),
                (
                    "pid_1_luid_0x00000000_0x00000002_phys_0_eng_0_engtype_3d".into(),
                    80.
                )
            ]
        ),
        Some(37)
    );
}

use std::{
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
struct Coleta {
    adaptador: Adaptador,
    contadores: Option<Contadores>,
}
impl Coleta {
    fn ler(&mut self) -> Dados {
        let a = &self.adaptador;
        let (uso, usada) = self
            .contadores
            .as_mut()
            .map(|c| c.ler(&a.chave))
            .unwrap_or_default();
        Dados {
            nome: a.nome.clone(),
            uso,
            total: a.total,
            usada,
            temperatura: a.temperatura(),
        }
    }
}
struct Canal {
    tx: SyncSender<()>,
    ultima: Arc<Mutex<Option<(Instant, Dados)>>>,
}
impl Canal {
    fn criar() -> Self {
        let (tx, rx) = sync_channel(1);
        let ultima = Arc::new(Mutex::new(None));
        let destino = ultima.clone();
        let _ = std::thread::Builder::new()
            .name("gpu".into())
            .spawn(move || {
                let mut estado = None;
                let mut tentativa = None;
                let mut anterior = None;
                while rx.recv().is_ok() {
                    let agora = Instant::now();
                    let retomou =
                        anterior.is_some_and(|t| agora.duration_since(t) > Duration::from_secs(3));
                    if retomou
                        || tentativa
                            .is_none_or(|t| agora.duration_since(t) >= Duration::from_secs(30))
                    {
                        // Mantém as duas amostras do PDH se o adaptador não mudou.
                        let novo = Adaptador::principal();
                        if retomou
                            || novo.as_ref().map(|a| &a.chave)
                                != estado.as_ref().map(|c: &Coleta| &c.adaptador.chave)
                        {
                            estado = novo.map(|adaptador| Coleta {
                                adaptador,
                                contadores: Contadores::abrir(),
                            });
                        }
                        tentativa = Some(agora);
                    }
                    anterior = Some(agora);
                    let amostra = estado.as_mut().map(|c| (agora, c.ler()));
                    if let Ok(mut dados) = destino.lock() {
                        *dados = amostra;
                    }
                }
            });
        Self { tx, ultima }
    }
}
thread_local! {static CANAL:Canal=Canal::criar();}
pub fn atualizar() {
    CANAL.with(|c| {
        let _ = c.tx.try_send(());
    });
}
pub fn dados() -> Option<Dados> {
    CANAL.with(|c| {
        let ultima = c.ultima.lock().ok()?;
        let (quando, amostra) = ultima.as_ref()?;
        (quando.elapsed() < Duration::from_secs(3)).then(|| amostra.clone())
    })
}
#[test]
#[ignore = "diagnóstico local do driver de vídeo e dos contadores Windows"]
fn diagnostico_gpu() {
    for _ in 0..4 {
        atualizar();
        std::thread::sleep(Duration::from_secs(1));
        println!("GPU: {:?}", dados());
    }
}
