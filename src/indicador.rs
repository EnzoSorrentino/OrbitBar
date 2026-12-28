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
    entrada.write_all(br#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"orbitbar","title":"OrbitBar","version":"0.5.0-alpha.2"}}}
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
fn atualizar_codex() {
    let cfg = config::atual();
    CODEX.with(|c| {
        let mut c = c.borrow_mut();
        if !cfg.indicadores.contains(&2) || !cfg.ativos.iter().any(|m| m == "Uso") {
            c.dados = [None, None];
            c.inicio = None;
            c.pendente = None;
            return;
        }
        if let Some(p) = &c.pendente {
            c.dados = match p.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Some(dados)) => dados,
                _ => [None, None],
            };
            if let Some(j) = c
                .dados
                .iter()
                .flatten()
                .find(|j| j.reinicio.is_none_or(|v| v > agora()))
            {
                crate::historico::cota(agora(), j.usado);
            }
            c.pendente = None;
            c.inicio = Some(Instant::now());
        }
        if c.inicio
            .is_some_and(|i| i.elapsed() < Duration::from_secs(300))
        {
            return;
        }
        // A amostra ainda válida continua visível enquanto a atualização está em curso.
        c.inicio = Some(Instant::now());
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
use crate::{gpu, historico, metricas};
use std::cell::Cell;
#[derive(Default)]
struct Amostra {
    sistema: metricas::Dados,
    placa: Option<gpu::Dados>,
    valores: [Option<(f64, Option<f64>)>; 6],
}
thread_local! {
    static ATUAL:RefCell<Amostra>=RefCell::new(Default::default());
    static ABA:Cell<usize>=const{Cell::new(0)};
}
pub fn atualizar() {
    atualizar_codex();
    let cfg = config::atual();
    if !cfg.ativos.iter().any(|m| m == "Uso") {
        ATUAL.replace(Amostra::default());
        return;
    }
    let mut a = Amostra::default();
    if cfg.indicadores.iter().any(|i| matches!(i, 0 | 4 | 5)) {
        metricas::atualizar();
        a.sistema = metricas::dados();
    }
    if cfg.indicadores.contains(&3) {
        gpu::atualizar();
        a.placa = gpu::dados();
    }
    let (cpu, ram) = uso::USO.get();
    let par = |(v, b): (f64, f64)| (v, Some(b));
    let taxa = |v: u32| (v as f64, None);
    a.valores = [
        cpu.map(|n| taxa(n as u32)),
        ram.map(taxa),
        vigentes()
            .into_iter()
            .flatten()
            .next()
            .map(|j| taxa(j.usado)),
        a.placa.as_ref().and_then(|p| p.uso).map(taxa),
        a.sistema.rede.map(par),
        a.sistema.disco.map(par),
    ];
    let instante = agora();
    for i in cfg.indicadores {
        if i != 2 {
            if let Some((v, b)) = a.valores[i] {
                historico::registrar(i, instante, v, b);
            }
        }
    }
    ATUAL.replace(a);
}
fn disponiveis(a: &Amostra) -> Vec<usize> {
    config::atual()
        .indicadores
        .into_iter()
        .filter(|&i| a.valores[i].is_some())
        .collect()
}
pub fn visivel() -> bool {
    ATUAL.with_borrow(|a| !disponiveis(a).is_empty())
}
fn tamanho(id: usize) -> f32 {
    if id >= 4 {
        114.
    } else {
        98.
    }
}
pub fn largura() -> f32 {
    ATUAL.with_borrow(|a| {
        disponiveis(a)
            .into_iter()
            .map(tamanho)
            .sum::<f32>()
            .max(98.)
    })
}
pub fn apontar(mut local: f32) {
    ATUAL.with_borrow(|a| {
        for i in disponiveis(a) {
            local -= tamanho(i);
            if local < 0. {
                ABA.set(i);
                break;
            }
        }
    });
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

use crate::render::Tela;
use windows_sys::Win32::Foundation::HWND;

fn periodo(min: u64) -> String {
    if min % 1440 == 0 {
        format!("{} d", min / 1440)
    } else if min % 60 == 0 {
        format!("{} h", min / 60)
    } else {
        format!("{} min", min)
    }
}

fn memoria(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / 1073741824.).replace('.', ",")
}
pub fn desenhar(t: &Tela, acento: u32) {
    const BRANCO: u32 = 0xfffafafa;
    const CINZA: u32 = 0xffb0b0b7;
    t.caixa(151., 261., 42., 4., 2., 0xff727278);
    t.simbolo(299., 12., 32., 32., "\u{e70d}", 13., CINZA);
    let modo = config::atual().uso;
    let Some(v) = valor() else {
        return;
    };
    let (nome, legenda) = match modo {
        0 => ("Processador", "CPU em uso"),
        1 => ("Memória física", "RAM em uso"),
        _ => ("Limites do Codex", "Cota usada"),
    };
    t.texto(22., 12., 265., 32., nome, 18., true, BRANCO);
    t.anel(66., 100., 41., 1., 0xff38383e);
    t.anel(66., 100., 41., v as f32 / 100., acento);
    let valor = format!("{v}%");
    t.texto(
        66. - t.largura(&valor, 19.) / 2.,
        82.,
        80.,
        36.,
        &valor,
        19.,
        true,
        BRANCO,
    );
    t.texto(129., 73., 190., 27., legenda, 16., true, BRANCO);
    t.texto(
        129.,
        101.,
        190.,
        22.,
        if modo == 2 {
            "Conta do Codex CLI"
        } else {
            "Neste computador"
        },
        13.,
        false,
        CINZA,
    );
    let linha = |i: u32, k: &str, v: &str| {
        let y = 154. + (i as f32) * 32.;
        let largura = t.largura(v, 13.) + 5.;
        t.texto(22., y, 290. - largura, 26., k, 13., false, CINZA);
        t.texto(322. - largura, y, largura, 26., v, 13., true, BRANCO);
    };
    match modo {
        0 => {
            let mut info = unsafe { std::mem::zeroed() };
            unsafe {
                windows_sys::Win32::System::SystemInformation::GetNativeSystemInfo(&mut info)
            };
            linha(
                0,
                "Processadores lógicos",
                &info.dwNumberOfProcessors.to_string(),
            );
            linha(1, "Tempo ocioso", &format!("{}%", 100 - v));
        }
        1 => {
            if let Some((total, livre)) = uso::MEMORIA.get() {
                linha(0, "Em uso", &memoria(total.saturating_sub(livre)));
                linha(1, "Disponível", &memoria(livre));
                linha(2, "Total", &memoria(total));
            }
        }
        _ => {
            for (i, j) in vigentes().iter().enumerate() {
                if let Some(j) = j {
                    let nome = j
                        .minutos
                        .map(|m| format!("Período de {}", periodo(m)))
                        .unwrap_or_else(|| {
                            if i == 0 {
                                "Principal".into()
                            } else {
                                "Secundária".into()
                            }
                        });
                    let mut detalhe = format!("{}%", j.usado);
                    if let Some(r) = j.reinicio {
                        let min = r.saturating_sub(agora()).div_ceil(60);
                        detalhe.push_str(&format!(" · renova em {}h{:02}", min / 60, min % 60));
                    }
                    linha(i as u32, &nome, &detalhe);
                }
            }
            linha(2, "Atualização", "A cada 5 min");
        }
    }
}

pub unsafe fn clicar(hwnd: HWND, _x: f32, _y: f32) {
    crate::painel::mudar(hwnd, false);
}

#[test]
fn unidades_em_portugues() {
    assert_eq!(periodo(300), "5 h");
    assert_eq!(periodo(10080), "7 d");
    assert_eq!(memoria(1610612736), "1,5 GiB");
}
