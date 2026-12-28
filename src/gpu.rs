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
