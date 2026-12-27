use crate::{config, uso};
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Data::Json::JsonObject,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Clone, Copy, Debug)]
struct Janela {
    usado: u32,
    minutos: Option<u64>,
    reinicio: Option<u64>,
}
type Limites = [Option<Janela>; 2];

fn agora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn interpretar(resultado: &JsonObject) -> Option<Limites> {
    let cota = match resultado.GetNamedObject(&"rateLimitsByLimitId".into()) {
        Ok(mapa) => mapa.GetNamedObject(&"codex".into()).ok()?,
        Err(_) => resultado.GetNamedObject(&"rateLimits".into()).ok()?,
    };
    if cota
        .GetNamedString(&"limitId".into())
        .is_ok_and(|id| id != "codex")
    {
        return None;
    }
    let ler = |nome: &str| {
        let dados = cota.GetNamedObject(&nome.into()).ok()?;
        let usado = dados.GetNamedNumber(&"usedPercent".into()).ok()?;
        if !(0.0..=100.0).contains(&usado) {
            return None;
        }
        let numero = |campo: &str| {
            dados
                .GetNamedNumber(&campo.into())
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)
                .map(|v| v as u64)
        };
        Some(Janela {
            usado: usado.round() as u32,
            minutos: numero("windowDurationMins").filter(|&v| v > 0),
            reinicio: numero("resetsAt"),
        })
    };
    Some([ler("primary"), ler("secondary")])
}

// O protocolo oficial só precisa da inicialização e da leitura dos limites.
// Não abrimos sessões, históricos ou arquivos de autenticação.
fn protocolo(mut entrada: impl Write, saida: impl Read) -> Option<Limites> {
    let mut linhas = BufReader::new(saida.take(1024 * 1024)).lines();
    let mut resposta = |id: f64| {
        for linha in linhas.by_ref() {
            let doc = JsonObject::Parse(&linha.ok()?.into()).ok()?;
            if doc.GetNamedNumber(&"id".into()).ok() == Some(id) {
                return doc.GetNamedObject(&"result".into()).ok();
            }
        }
        None
    };
    entrada.write_all(br#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"orbitbar","title":"OrbitBar","version":"0.3.0"}}}
"#).ok()?;
    resposta(1.)?;
    entrada
        .write_all(
            br#"{"method":"initialized","params":{}}
{"id":2,"method":"account/rateLimits/read"}
"#,
        )
        .ok()?;
    interpretar(&resposta(2.)?)
}

fn cli() -> Option<PathBuf> {
    let atual = std::env::current_dir().ok()?.canonicalize().ok()?;
    let caminhos = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&caminhos).filter(|p| p.is_absolute()) {
        let exe = dir.join("codex.exe");
        if exe.is_file() && dir.canonicalize().is_ok_and(|d| d != atual) {
            return Some(exe);
        }
    }
    // O desktop do Codex pode adicionar seu binário ao PATH apenas no terminal.
    let bin = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"OpenAI\Codex\bin");
    std::fs::read_dir(bin)
        .ok()?
        .flatten()
        .map(|item| item.path().join("codex.exe"))
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().ok().and_then(|m| m.modified().ok()))
}
fn consultar() -> Option<Limites> {
    let exe = cli()?;
    let mut filho = Command::new(&exe)
        .current_dir(exe.parent()?)
        .args(["app-server", "--stdio"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (tx, rx) = mpsc::channel();
    if let (Some(entrada), Some(saida)) = (filho.stdin.take(), filho.stdout.take()) {
        let _ = thread::Builder::new().spawn(move || unsafe {
            if RoInitialize(RO_INIT_MULTITHREADED).is_ok() {
                let resultado = protocolo(entrada, saida);
                RoUninitialize();
                let _ = tx.send(resultado);
            }
        });
    }
    let valor = rx.recv_timeout(Duration::from_secs(15)).ok().flatten();
    let _ = filho.kill();
    let _ = filho.wait();
    valor
}

#[derive(Default)]
struct Consulta {
    dados: Limites,
    inicio: Option<Instant>,
    pendente: Option<Receiver<Option<Limites>>>,
}
thread_local! {static CODEX:RefCell<Consulta>=RefCell::new(Consulta::default());}
pub fn atualizar() {
    let cfg = config::atual();
    CODEX.with(|c| {
        let mut c = c.borrow_mut();
        if cfg.uso != 2 || !cfg.ativos.iter().any(|m| m == "Uso") {
            c.dados = [None, None];
            c.inicio = None;
            return;
        }
        if let Some(p) = &c.pendente {
            c.dados = match p.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Some(dados)) => dados,
                _ => [None, None],
            };
            c.pendente = None;
            c.inicio = Some(Instant::now());
        }
        if c.inicio
            .is_some_and(|i| i.elapsed() < Duration::from_secs(300))
        {
            return;
        }
        c.inicio = Some(Instant::now());
        c.dados = [None, None];
        let (tx, rx) = mpsc::channel();
        c.pendente = Some(rx);
        let _ = thread::Builder::new().spawn(move || {
            let _ = tx.send(consultar());
        });
    });
}
fn vigentes() -> Limites {
    let data = agora();
    CODEX.with(|c| {
        c.borrow()
            .dados
            .map(|j| j.filter(|v| v.reinicio.is_none_or(|r| r > data)))
    })
}
pub fn valor() -> Option<u32> {
    let (cpu, ram) = uso::USO.get();
    match config::atual().uso {
        0 => cpu.map(|v| v as u32),
        1 => ram,
        2 => vigentes().into_iter().flatten().next().map(|j| j.usado),
        _ => None,
    }
}

#[test]
fn limites_reais_ou_ocultos() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let ler = |s: &str| interpretar(&JsonObject::Parse(&s.into()).unwrap());
        let limites=ler(r#"{"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":0,"windowDurationMins":300},"secondary":{"usedPercent":83}}}}"#).unwrap();
        assert_eq!(limites[0].unwrap().usado, 0);
        assert_eq!(limites[1].unwrap().usado, 83);
        assert!(ler(r#"{"rateLimits":{"primary":{"usedPercent":101}}}"#).unwrap()[0].is_none());
        assert!(ler(r#"{"rateLimits":{"limitId":"outro","primary":{"usedPercent":2}}}"#).is_none());
        assert!(ler(r#"{"rateLimitsByLimitId":{"outro":{}}}"#).is_none());
        RoUninitialize();
    }
}
