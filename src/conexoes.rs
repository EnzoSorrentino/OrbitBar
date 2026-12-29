//! Redes conhecidas pelo Windows, sem varredura ativa ou solicitação de localização.
use std::{
    cmp::Reverse,
    ptr::{addr_of, null, null_mut},
};
use windows::Security::Authorization::AppCapabilityAccess::{
    AppCapability, AppCapabilityAccessStatus,
};
use windows_sys::Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*};

#[derive(Clone)]
pub struct Rede {
    pub nome: String,
    pub sinal: u32,
    pub conectada: bool,
}
struct Cliente(HANDLE);
impl Drop for Cliente {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, null());
        }
    }
}
struct Lista<T>(*mut T);
impl<T> Drop for Lista<T> {
    fn drop(&mut self) {
        unsafe {
            WlanFreeMemory(self.0.cast());
        }
    }
}

fn rotulo(s: &str) -> Option<String> {
    let nome: String = s.chars().filter(|c| !c.is_control()).collect();
    (!nome.trim().is_empty()).then_some(nome)
}

fn ordenar(redes: &mut Vec<Rede>) {
    redes.sort_by_key(|r| (Reverse(r.conectada), Reverse(r.sinal)));
    let mut vistos = std::collections::HashSet::new();
    redes.retain(|r| vistos.insert(r.nome.clone()));
}

fn permitido() -> bool {
    AppCapability::Create(&"wiFiControl".into())
        .and_then(|c| c.CheckAccess())
        .ok()
        == Some(AppCapabilityAccessStatus::Allowed)
}
fn redes() -> Option<Vec<Rede>> {
    // CheckAccess não pede consentimento. Sem ele, o próprio WLAN pode abrir o diálogo.
    if !permitido() {
        return None;
    }
    let mut resultado = Vec::new();
    let mut leu = false;
    unsafe {
        let mut handle = null_mut();
        if WlanOpenHandle(2, null(), &mut 0, &mut handle) != 0 || handle.is_null() {
            return None;
        }
        let cliente = Cliente(handle);
        let mut p = null_mut();
        if WlanEnumInterfaces(cliente.0, null(), &mut p) != 0 || p.is_null() {
            return None;
        }
        let lista = Lista(p);
        // Estruturas WLAN terminam em arrays de tamanho variável alocados pelo serviço.
        let interfaces = std::slice::from_raw_parts(
            addr_of!((*lista.0).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>(),
            (*lista.0).dwNumberOfItems as usize,
        );
        for iface in interfaces {
            let mut q = null_mut();
            if WlanGetAvailableNetworkList(cliente.0, &iface.InterfaceGuid, 0, null(), &mut q) != 0
                || q.is_null()
            {
                continue;
            }
            leu = true;
            let dados = Lista(q);
            let entradas = std::slice::from_raw_parts(
                addr_of!((*dados.0).Network).cast::<WLAN_AVAILABLE_NETWORK>(),
                (*dados.0).dwNumberOfItems as usize,
            );
            for item in entradas {
                let ssid = &item.dot11Ssid;
                let Some(bytes) = ssid.ucSSID.get(..ssid.uSSIDLength as usize) else {
                    continue;
                };
                let Some(nome) = rotulo(&String::from_utf8_lossy(bytes)) else {
                    continue;
                };
                if item.wlanSignalQuality <= 100 {
                    resultado.push(Rede {
                        nome,
                        sinal: item.wlanSignalQuality,
                        conectada: item.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    });
                }
            }
        }
    }
    ordenar(&mut resultado);
    (leu && permitido()).then_some(resultado)
}

#[test]
fn prioridade_e_nomes_de_redes() {
    let rede = |nome: &str, sinal, conectada| Rede {
        nome: nome.into(),
        sinal,
        conectada,
    };
    let mut lista = vec![
        rede("A", 95, false),
        rede("B", 17, false),
        rede("A", 42, true),
        rede("B", 99, false),
    ];
    ordenar(&mut lista);
    assert_eq!(lista.len(), 2);
    assert!(lista[0].conectada);
    assert_eq!(lista[0].sinal, 42);
    assert_eq!(lista[1].sinal, 99);
    assert_eq!(rotulo(" \n\0"), None);
}

pub fn listar() -> Vec<String> {
    redes()
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            format!(
                "{} · {}%{}",
                r.nome,
                r.sinal,
                if r.conectada { " · conectada" } else { "" }
            )
        })
        .collect()
}
pub fn bluetooth() -> Vec<String> {
    use windows::Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
    };
    let mut nomes = Vec::new();
    for filtro in [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        ),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        ),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(lista) = DeviceInformation::FindAllAsyncAqsFilter(&filtro).and_then(|op| op.get())
        {
            for d in lista {
                if let Ok(nome) = d.Name() {
                    let s = nome.to_string_lossy();
                    if !s.is_empty() && !nomes.contains(&s) {
                        nomes.push(s);
                    }
                }
            }
        }
    }
    nomes
}
