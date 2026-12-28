//! Amostras do Windows. Leituras ausentes não viram medições de zero.
use std::{
    mem::zeroed,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Storage::FileSystem::GetDiskFreeSpaceExW,
    System::{
        Power::*,
        Threading::{GetActiveProcessorCount, ALL_PROCESSOR_GROUPS},
    },
};

#[derive(Clone, Default)]
pub struct Dados {
    pub mhz: Option<u32>,
    /// Entrada e saída, bytes/s nas interfaces físicas.
    pub rede: Option<(f64, f64)>,
    /// Leitura e escrita, bytes/s na unidade do Windows.
    pub disco: Option<(f64, f64)>,
    /// Usado e total em bytes.
    pub espaco: Option<(u64, u64)>,
    pub unidade: String,
}

fn frequencia() -> Option<u32> {
    unsafe {
        let n = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
        if n == 0 {
            return None;
        }
        let mut cpus: Vec<PROCESSOR_POWER_INFORMATION> = vec![zeroed(); n as usize];
        if CallNtPowerInformation(
            ProcessorInformation,
            null(),
            0,
            cpus.as_mut_ptr().cast(),
            std::mem::size_of_val(cpus.as_slice()).try_into().ok()?,
        ) != 0
        {
            return None;
        }
        // Média das frequências atuais informadas pelo sistema, sem supor turbo.
        let mut soma = 0u64;
        let mut quantidade = 0;
        for cpu in cpus.iter().filter(|c| c.CurrentMhz > 0) {
            soma += u64::from(cpu.CurrentMhz);
            quantidade += 1;
        }
        soma.checked_div(quantidade).map(|v| v as u32)
    }
}

fn unidade() -> Option<String> {
    let caminho = std::env::var("SystemRoot").ok()?;
    let disco = caminho.get(..2)?;
    (disco.as_bytes()[0].is_ascii_alphabetic() && disco.ends_with(':'))
        .then(|| disco.to_ascii_uppercase())
}

fn espaco(disco: &str) -> Option<(u64, u64)> {
    let caminho: Vec<_> = format!("{disco}\\").encode_utf16().chain([0]).collect();
    let (mut livre, mut total) = (0, 0);
    // Ambos os valores levam em conta as cotas do usuário.
    if unsafe { GetDiskFreeSpaceExW(caminho.as_ptr(), &mut livre, &mut total, null_mut()) } == 0
        || total == 0
    {
        return None;
    }
    Some((total.checked_sub(livre)?, total))
}

use std::collections::BTreeMap;
use windows_sys::Win32::NetworkManagement::{
    IpHelper::{FreeMibTable, GetIfTable2},
    Ndis::IfOperStatusUp,
};

type Contadores = BTreeMap<u64, (u64, u64)>;
fn interfaces() -> Option<Contadores> {
    unsafe {
        let mut tabela = null_mut();
        if GetIfTable2(&mut tabela) != 0 || tabela.is_null() {
            return None;
        }
        let linhas = std::slice::from_raw_parts(
            std::ptr::addr_of!((*tabela).Table)
                .cast::<windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(),
            (*tabela).NumEntries as usize,
        );
        // MIB_IF_ROW2.HardwareInterface é o primeiro bit. LUID elimina
        // repetições e evita somar VPN, loopback e adaptadores virtuais.
        let contadores = linhas
            .iter()
            .filter(|i| {
                i.OperStatus == IfOperStatusUp && i.InterfaceAndOperStatusFlags._bitfield & 1 != 0
            })
            .map(|i| (i.InterfaceLuid.Value, (i.InOctets, i.OutOctets)))
            .collect();
        FreeMibTable(tabela.cast());
        Some(contadores)
    }
}
fn taxas(antes: &Contadores, agora: &Contadores, segundos: f64) -> Option<(f64, f64)> {
    if agora.is_empty()
        || antes.len() != agora.len()
        || !segundos.is_finite()
        || segundos <= 0.
        || segundos > 5.
    {
        return None;
    }
    let (mut entrada, mut saida) = (0., 0.);
    for (id, &(rx, tx)) in agora {
        let &(rx0, tx0) = antes.get(id)?;
        entrada += rx.checked_sub(rx0)? as f64;
        saida += tx.checked_sub(tx0)? as f64;
    }
    Some((entrada / segundos, saida / segundos))
}
#[test]
fn trafego_por_intervalo_real() {
    let a = Contadores::from([(3, (23, 50)), (7, (100, 200))]);
    let b = Contadores::from([(3, (25, 70)), (7, (108, 260))]);
    assert_eq!(taxas(&a, &b, 2.), Some((5., 40.)));
    assert_eq!(taxas(&a, &a, 1.), Some((0., 0.)));
    assert_eq!(taxas(&b, &a, 1.), None);
    assert_eq!(taxas(&a, &b, 0.), None);
    assert_eq!(taxas(&a, &b, 30.), None);
    assert_eq!(
        taxas(&a, &Contadores::from([(8, (400, 400)), (3, (40, 70))]), 1.),
        None
    );
}

use windows_sys::Win32::System::Performance::*;
struct Disco {
    consulta: isize,
    leitura: isize,
    escrita: isize,
    ultima: Option<Instant>,
}
impl Drop for Disco {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.consulta);
        }
    }
}
impl Disco {
    fn abrir(unidade: &str) -> Option<Self> {
        let mut consulta = 0;
        if unsafe { PdhOpenQueryW(null(), 0, &mut consulta) } != 0 {
            return None;
        }
        let mut d = Self {
            consulta,
            leitura: 0,
            escrita: 0,
            ultima: None,
        };
        let contador = |nome: &str| {
            let caminho: Vec<_> = format!(r"\LogicalDisk({unidade})\Disk {nome} Bytes/sec")
                .encode_utf16()
                .chain([0])
                .collect();
            let mut id = 0;
            (unsafe { PdhAddEnglishCounterW(consulta, caminho.as_ptr(), 0, &mut id) } == 0)
                .then_some(id)
        };
        d.leitura = contador("Read")?;
        d.escrita = contador("Write")?;
        Some(d)
    }
    fn ler(&mut self) -> Result<Option<(f64, f64)>, ()> {
        if unsafe { PdhCollectQueryData(self.consulta) } != 0 {
            return Err(());
        }
        // Taxas PDH exigem uma amostra de referência.
        let agora = Instant::now();
        if self
            .ultima
            .replace(agora)
            .is_none_or(|t| agora.duration_since(t) > Duration::from_secs(5))
        {
            return Ok(None);
        }
        let valor = |id| unsafe {
            let mut dado: PDH_FMT_COUNTERVALUE = zeroed();
            if PdhGetFormattedCounterValue(id, PDH_FMT_DOUBLE, null_mut(), &mut dado) != 0
                || !matches!(dado.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA)
            {
                return Err(());
            }
            let n = dado.Anonymous.doubleValue;
            (n.is_finite() && n >= 0.).then_some(n).ok_or(())
        };
        Ok(Some((valor(self.leitura)?, valor(self.escrita)?)))
    }
}
