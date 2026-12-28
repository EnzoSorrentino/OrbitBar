use crate::tema::NOMES;
use std::{
    cell::RefCell,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const MODULOS: [&str; 6] = ["Apps", "Mídia", "Notificações", "Sistema", "Uso", "Relógio"];
pub const USOS: [&str; 6] = ["CPU", "RAM", "Codex", "GPU", "Rede", "Disco"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub ordem: Vec<String>,
    pub ativos: Vec<String>,
    pub apps: Vec<String>,
    pub tema: usize,
    pub uso: usize,
    pub indicadores: Vec<usize>,
    pub expandir_ao_apontar: bool,
}

impl Default for Config {
    fn default() -> Self {
        let raiz = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let apps = [
            "explorer.exe",
            r"System32\notepad.exe",
            r"System32\calc.exe",
            r"ImmersiveControlPanel\SystemSettings.exe",
        ]
        .map(|nome| raiz.join(nome).to_string_lossy().into_owned())
        .to_vec();
        let ordem = MODULOS.map(String::from).to_vec();
        Self {
            ativos: ordem.clone(),
            ordem,
            apps,
            tema: 0,
            uso: 0,
            indicadores: vec![0],
            expandir_ao_apontar: false,
        }
    }
}

thread_local! { static ATUAL:RefCell<Config>=RefCell::new(Config::default()); }
pub fn atual() -> Config {
    ATUAL.with(|c| c.borrow().clone())
}
pub fn aplicar(c: Config) {
    ATUAL.with(|slot| slot.replace(c));
}

pub fn caminho() -> PathBuf {
    // Em MSIX a pasta de instalação é somente leitura.
    if windows::ApplicationModel::Package::Current().is_ok() {
        if let Ok(pasta) = windows::Storage::ApplicationData::Current()
            .and_then(|a| a.LocalFolder())
            .and_then(|f| f.Path())
        {
            return PathBuf::from(pasta.to_string_lossy()).join("orbitbar.ini");
        }
    }
    std::env::current_exe()
        .map(|p| p.with_file_name("orbitbar.ini"))
        .unwrap_or_else(|_| "orbitbar.ini".into())
}

fn modulos(valor: &str) -> Vec<String> {
    let mut lista = Vec::new();
    for item in valor.split(',').map(str::trim) {
        if let Some(nome) = MODULOS
            .iter()
            .find(|nome| nome.to_lowercase() == item.to_lowercase())
        {
            let nome = nome.to_string();
            if !lista.contains(&nome) {
                lista.push(nome);
            }
        }
    }
    lista
}

fn executavel(nome: &str) -> bool {
    let p = Path::new(nome);
    !nome.chars().any(char::is_control)
        && p.is_absolute()
        && p.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

fn chave_app(chave: &str) -> Option<usize> {
    chave.strip_prefix("app.")?.parse().ok()
}

fn indicador(s: &str) -> Option<usize> {
    USOS.iter()
        .position(|nome| nome.eq_ignore_ascii_case(s.trim()))
}

fn ler(texto: &str) -> Option<Config> {
    let mut c = Config::default();
    let mut concluido = false;
    let mut lista = std::collections::BTreeMap::new();
    let mut fixados = false;
    let mut indicadores = Vec::new();
    for linha in texto.trim_start_matches('\u{feff}').lines() {
        let Some((k, v)) = linha.split_once('=') else {
            continue;
        };
        let valor = v.trim();
        let chave = k.trim().to_ascii_lowercase();
        match chave.as_str() {
            "configurado" => concluido = valor == "1",
            "expandir_ao_apontar" => c.expandir_ao_apontar = valor == "1",
            "tema" => {
                c.tema = NOMES
                    .iter()
                    .position(|s| s.to_lowercase() == valor.to_lowercase())
                    .unwrap_or(0)
            }
            "uso" => c.uso = indicador(valor).unwrap_or(0),
            "indicadores" => {
                indicadores.clear();
                for i in valor.split(',').filter_map(indicador) {
                    if !indicadores.contains(&i) {
                        indicadores.push(i);
                    }
                }
            }
            "ordem" => {
                let mut ordem = modulos(valor);
                for nome in MODULOS.map(String::from) {
                    if !ordem.contains(&nome) {
                        ordem.push(nome);
                    }
                }
                c.ordem = ordem;
            }
            "ativos" => c.ativos = modulos(valor),
            "fixados" => fixados = true,
            _ => {
                if let Some(i) = chave_app(&chave) {
                    fixados = true;
                    if executavel(valor) {
                        lista.insert(i, valor.to_owned());
                    }
                }
            }
        }
    }
    // O formato antigo tinha apenas "uso". A ordem da lista define a prioridade.
    if indicadores.is_empty() {
        indicadores.push(c.uso);
    }
    c.uso = indicadores[0];
    c.indicadores = indicadores;
    if fixados {
        let mut vistos = std::collections::HashSet::new();
        c.apps = lista
            .into_values()
            .filter(|s| vistos.insert(s.to_lowercase()))
            .take(8)
            .collect();
    }
    concluido.then_some(c)
}

pub fn carregar() -> Option<Config> {
    ler(&fs::read_to_string(caminho()).ok()?)
}

fn escrever(c: &Config, antigo: &str) -> io::Result<String> {
    let invalido = || io::Error::new(io::ErrorKind::InvalidInput, "Preferências inválidas");
    if c.ordem.len() != MODULOS.len()
        || !MODULOS
            .iter()
            .all(|n| c.ordem.iter().any(|m| m.as_str() == *n))
        || c.ativos.iter().any(|m| !c.ordem.contains(m))
        || c.indicadores.first() != Some(&c.uso)
        || c.indicadores.len() > USOS.len()
        || c.indicadores
            .iter()
            .enumerate()
            .any(|(p, i)| *i >= USOS.len() || c.indicadores[..p].contains(i))
        || c.apps.len() > 8
        || !c.apps.iter().all(|s| executavel(s))
    {
        return Err(invalido());
    }
    let tema = NOMES.get(c.tema).ok_or_else(invalido)?;
    let uso = USOS.get(c.uso).ok_or_else(invalido)?;
    let indicadores = c
        .indicadores
        .iter()
        .map(|&i| USOS[i])
        .collect::<Vec<_>>()
        .join(",");
    let mut linhas = vec![
        "configurado=1".to_owned(),
        format!("tema={tema}"),
        format!("uso={uso}"),
        format!("indicadores={indicadores}"),
        format!("expandir_ao_apontar={}", u8::from(c.expandir_ao_apontar)),
        format!("ordem={}", c.ordem.join(",")),
        format!("ativos={}", c.ativos.join(",")),
        format!("fixados={}", c.apps.len()),
    ];
    for (i, nome) in c.apps.iter().enumerate() {
        linhas.push(format!("app.{i}={nome}"));
    }
    // Preserva cores, comentários e opções externas, sem duplicar chaves gerenciadas.
    for linha in antigo.trim_start_matches('\u{feff}').lines() {
        if let Some((k, _)) = linha.split_once('=') {
            let chave = k.trim().to_ascii_lowercase();
            if matches!(
                chave.as_str(),
                "configurado"
                    | "tema"
                    | "uso"
                    | "indicadores"
                    | "ordem"
                    | "ativos"
                    | "fixados"
                    | "expandir_ao_apontar"
            ) || chave_app(&chave).is_some()
            {
                continue;
            }
        }
        linhas.push(linha.to_owned());
    }
    Ok(linhas.join("\r\n") + "\r\n")
}

pub fn salvar(c: &Config) -> io::Result<()> {
    let destino = caminho();
    let antigo = match fs::read_to_string(&destino) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let texto = escrever(c, &antigo)?;
    let temporario = destino.with_extension(format!("ini.{}.tmp", std::process::id()));
    let mut arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporario)?;
    let resultado = arquivo
        .write_all(texto.as_bytes())
        .and_then(|_| arquivo.sync_all());
    drop(arquivo);
    let resultado = resultado.and_then(|_| fs::rename(&temporario, &destino));
    if resultado.is_err() {
        let _ = fs::remove_file(&temporario);
    }
    resultado
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn migracao_e_persistencia() {
        let antigo = "tema=Preto\nfundo=#171717\n; comentário";
        assert!(ler(antigo).is_none());
        let mut c = Config::default();
        c.ordem.swap(0, 5);
        c.ativos.remove(2);
        c.apps = vec![r"C:\Meus Apps\á=b.exe".into()];
        c.tema = 3;
        c.uso = 2;
        c.indicadores = vec![2];
        assert!(!ler("configurado=1").unwrap().expandir_ao_apontar);
        c.expandir_ao_apontar = true;
        let texto = escrever(&c, antigo).unwrap();
        assert_eq!(ler(&texto).unwrap(), c);
        assert!(texto.contains("fundo=#171717"));
        assert_eq!(escrever(&c, &texto).unwrap(), texto);
        c.apps.clear();
        assert_eq!(ler(&escrever(&c, &texto).unwrap()).unwrap(), c);
    }
    #[test]
    fn indicadores_migram_e_preservam_ordem() {
        for adicional in ["", "indicadores=,invalido"] {
            let c = ler(&format!("configurado=1\nuso=RAM\n{adicional}")).unwrap();
            assert_eq!(c.indicadores, vec![1]);
            assert_eq!(c.uso, 1);
        }
        let antigo = "configurado=1\nindicadores=GPU, rede, CPU, GPU, X,disco,Codex,RAM\nuso=CPU";
        let c = ler(antigo).unwrap();
        assert_eq!(c.indicadores, vec![3, 4, 0, 5, 2, 1]);
        assert_eq!(c.uso, 3);
        let salvo = escrever(&c, antigo).unwrap();
        assert_eq!(salvo.matches("indicadores=").count(), 1);
        assert!(salvo.contains("uso=GPU"));
        assert_eq!(ler(&salvo).unwrap(), c);
    }
    #[test]
    fn rejeita_indicadores_invalidos() {
        for indicadores in [vec![], vec![0, 0], vec![0, 6], vec![1]] {
            let c = Config {
                indicadores,
                ..Config::default()
            };
            assert!(escrever(&c, "").is_err());
        }
    }
    #[test]
    fn normaliza_listas() {
        let mut t =
            String::from("configurado=1\nordem=Uso,Uso,xyz\nativos=Uso,Uso\napp.0=relativo.exe\n");
        for i in 1..=10 {
            t.push_str(&format!("app.{i}=C:\\a{i}.exe\n"));
        }
        let c = ler(&t).unwrap();
        assert_eq!(c.ordem.len(), 6);
        assert_eq!(c.ordem[0], "Uso");
        assert_eq!(c.ativos, vec!["Uso"]);
        assert_eq!(c.apps.len(), 8);
        assert_eq!(c.apps[0], r"C:\a1.exe");
    }
}
