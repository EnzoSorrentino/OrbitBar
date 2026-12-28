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
    entrada.write_all(br#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"orbitbar","title":"OrbitBar","version":"0.5.0-alpha.3"}}}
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
const BRANCO: u32 = 0xfffafafa;
const CINZA: u32 = 0xffb1b1ba;
fn velocidade(mut v: f64) -> String {
    let mut unidade = "B/s";
    for u in ["KB/s", "MB/s", "GB/s", "TB/s"] {
        if v < 1000. {
            break;
        }
        v /= 1000.;
        unidade = u;
    }
    if v >= 10. || unidade == "B/s" {
        format!("{v:.0} {unidade}")
    } else {
        format!("{v:.1} {unidade}").replace('.', ",")
    }
}
fn resumo(id: usize, v: f64) -> String {
    if id >= 4 {
        velocidade(v)
    } else {
        format!("{v:.0}%")
    }
}
pub fn compacto(t: &Tela, mut x: f32, branco: u32, acento: u32) {
    ATUAL.with_borrow(|a| {
        for (pos, id) in disponiveis(a).into_iter().enumerate() {
            let Some((valor, _)) = a.valores[id] else {
                continue;
            };
            if pos > 0 {
                t.caixa(x, 10., 1., 16., 0., 0x55acacb8);
            }
            if id < 4 {
                t.anel(x + 17., 18., 6., 1., 0xff53535b);
                t.anel(x + 17., 18., 6., valor as f32 / 100., acento);
                let label = if id == 2 { "</>" } else { config::USOS[id] };
                t.texto(x + 28., 0., 27., 36., label, 10., true, CINZA);
                t.texto(x + 55., 0., 42., 36., &resumo(id, valor), 12., true, branco);
            } else {
                t.texto(
                    x + 9.,
                    0.,
                    35.,
                    36.,
                    if id == 4 { "Rede" } else { "Disco" },
                    11.,
                    true,
                    acento,
                );
                t.texto(x + 44., 0., 68., 36., &velocidade(valor), 11., true, branco);
            }
            x += tamanho(id);
        }
    });
}
fn segunda_cor(acento: u32) -> u32 {
    let [_, r, g, b] = acento.to_be_bytes();
    if b > g && b > r {
        0xff72e8c1
    } else {
        0xffc4bbff
    }
}
fn grafico(t: &Tela, id: usize, acento: u32) {
    let fim = agora();
    let janela = historico::janela(id);
    let pontos = historico::pontos(id, fim);
    let max = if id < 4 {
        100.
    } else {
        pontos
            .iter()
            .fold(1_f64, |m, p| m.max(p.valor).max(p.outro.unwrap_or(0.)))
            * 1.07
    };
    for y in [92., 118., 144.] {
        t.caixa(21., y, 302., 1., 0., 0x383f4650);
    }
    for segunda in [true, false] {
        let cor = if segunda { segunda_cor(acento) } else { acento };
        let mut ant = None;
        for p in &pontos {
            let Some(v) = (if segunda { p.outro } else { Some(p.valor) }) else {
                continue;
            };
            let x = 322. - 300. * (fim - p.instante) as f32 / (janela - 1) as f32;
            let y = 144. - 52. * (v / max).clamp(0., 1.) as f32;
            if let Some((instante, origem)) = ant {
                if p.instante - instante <= if id == 2 { 610 } else { 2 } {
                    t.linha(origem, (x, y), 1.8, cor);
                }
            }
            t.caixa(x - 1., y - 1., 2., 2., 1., cor);
            ant = Some((p.instante, (x, y)));
        }
        if let Some((_, (x, y))) = ant {
            t.caixa(x - 2.5, y - 2.5, 5., 5., 2.5, cor);
        }
    }
    t.texto(
        21.,
        147.,
        140.,
        17.,
        if id == 2 { "24 h · neste PC" } else { "60 s" },
        10.,
        false,
        CINZA,
    );
    let escala = if id >= 4 {
        format!("0 – {}", velocidade(max))
    } else {
        "0 – 100%".to_owned()
    };
    t.texto(
        172. - t.largura(&escala, 10.) / 2.,
        147.,
        122.,
        17.,
        &escala,
        10.,
        false,
        CINZA,
    );
    t.texto(289., 147., 42., 17., "Agora", 10., false, CINZA);
}
pub fn desenhar(t: &Tela, acento: u32) {
    ATUAL.with_borrow(|a| {
        let ids = disponiveis(a);
        let Some(&primeiro) = ids.first() else { return };
        let id = if ids.contains(&ABA.get()) {
            ABA.get()
        } else {
            primeiro
        };
        ABA.set(id);
        let Some((v, outro)) = a.valores[id] else {
            return;
        };
        let largura = (276. / ids.len() as f32).min(68.);
        for (pos, i) in ids.iter().enumerate() {
            let x = 17. + pos as f32 * largura;
            let nome = config::USOS[*i];
            let ativo = id == *i;
            if ativo {
                t.caixa(x, 13., largura - 2., 25., 12., 0x23ffffff);
            }
            let centro = x + (largura - 2.) * 0.5;
            t.texto(
                centro - t.largura(nome, 11.) / 2. - 1.,
                13.,
                49.,
                25.,
                nome,
                11.,
                true,
                if ativo { acento } else { CINZA },
            );
        }
        t.simbolo(297., 9., 34., 32., "\u{e70d}", 13., CINZA);
        let nome = [
            "Processador",
            "Memória física",
            "Cota usada",
            "Processador gráfico",
            "Rede · entrada",
            "Disco · leitura",
        ][id];
        let numero = resumo(id, v);
        let w = t.largura(&numero, 21.) + 9.;
        t.texto(21., 46., 292. - w, 36., nome, 15., true, BRANCO);
        t.texto(324. - w, 46., w, 36., &numero, 21., true, acento);
        grafico(t, id, acento);
        let mut n = 0;
        let mut linha = |chave: &str, valor: String, cor: u32| {
            let y = 169. + n as f32 * 27.;
            n += 1;
            let w = (t.largura(&valor, 12.) + 8.).min(208.);
            t.texto(22., y, 293. - w, 24., chave, 12., false, CINZA);
            t.texto(324. - w, y, w, 24., &valor, 12., true, cor);
        };
        match id {
            0 => {
                if let Some(m) = a.sistema.mhz {
                    linha("Frequência média", format!("{m} MHz"), BRANCO);
                }
                let mut info = unsafe { std::mem::zeroed() };
                unsafe {
                    windows_sys::Win32::System::SystemInformation::GetNativeSystemInfo(&mut info)
                };
                linha(
                    "Processadores lógicos",
                    info.dwNumberOfProcessors.to_string(),
                    BRANCO,
                );
                linha("Tempo ocioso", format!("{:.0}%", 100. - v), BRANCO);
            }
            1 => {
                if let Some((total, livre)) = uso::MEMORIA.get() {
                    linha("Em uso", memoria(total.saturating_sub(livre)), BRANCO);
                    linha("Disponível", memoria(livre), BRANCO);
                    linha("Total", memoria(total), BRANCO);
                }
            }
            2 => {
                for (i, j) in vigentes().into_iter().enumerate() {
                    if let Some(j) = j {
                        let k = j.minutos.map(periodo).unwrap_or_else(|| {
                            if i == 0 {
                                "Principal".into()
                            } else {
                                "Secundária".into()
                            }
                        });
                        let mut texto = format!("{}%", j.usado);
                        if let Some(r) = j.reinicio {
                            let m = r.saturating_sub(agora()).div_ceil(60);
                            texto.push_str(&format!(" · renova em {}h{:02}", m / 60, m % 60));
                        }
                        linha(&k, texto, BRANCO);
                    }
                }
                linha("Atualização", "A cada 5 min".into(), BRANCO);
            }
            3 => {
                if let Some(p) = &a.placa {
                    if !p.nome.is_empty() {
                        linha("GPU", p.nome.clone(), BRANCO);
                    }
                    if let Some(u) = p.usada {
                        let mut texto = memoria(u);
                        if let Some(total) = p.total {
                            texto.push_str(&format!(" / {}", memoria(total)));
                        }
                        linha("VRAM", texto, BRANCO);
                    }
                    if let Some(g) = p.temperatura {
                        linha("Temperatura", format!("{g} °C"), BRANCO);
                    }
                }
            }
            _ => {
                linha(
                    if id == 4 { "Recebimento" } else { "Leitura" },
                    velocidade(v),
                    acento,
                );
                if let Some(b) = outro {
                    linha(
                        if id == 4 { "Envio" } else { "Gravação" },
                        velocidade(b),
                        segunda_cor(acento),
                    );
                }
                if id == 5 {
                    if let Some((usado, total)) = a.sistema.espaco {
                        linha(
                            &format!("Uso em {}", a.sistema.unidade),
                            format!("{} / {}", memoria(usado), memoria(total)),
                            BRANCO,
                        );
                    }
                } else {
                    linha("Tráfego", "Interfaces físicas".into(), BRANCO);
                }
            }
        }
        t.caixa(151., 262., 42., 4., 2., 0xff727278);
    });
}
fn selecionar_aba(x: f32) -> bool {
    let ids = ATUAL.with_borrow(disponiveis);
    if let Some(i) = ids.get(((x - 17.) / (276. / ids.len() as f32).min(68.)) as usize) {
        ABA.set(*i);
        return true;
    }
    false
}
pub unsafe fn clicar(hwnd: HWND, x: f32, y: f32) {
    if (9.0..43.).contains(&y) && (17.0..293.).contains(&x) && selecionar_aba(x) {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
    } else {
        crate::painel::mudar(hwnd, false);
    }
}
#[test]
fn taxas_em_unidades_decimais() {
    assert_eq!(velocidade(0.), "0 B/s");
    assert_eq!(velocidade(1250.), "1,2 KB/s");
    assert_eq!(velocidade(2500000.), "2,5 MB/s");
}
#[test]
fn unidades_em_portugues() {
    assert_eq!(periodo(300), "5 h");
    assert_eq!(periodo(10080), "7 d");
    assert_eq!(memoria(1610612736), "1,5 GiB");
}
#[test]
fn clique_respeita_ordem_e_fontes_ausentes() {
    let mut c = config::Config::default();
    c.indicadores = vec![3, 4, 0, 1];
    config::aplicar(c);
    let mut a = Amostra::default();
    a.valores[4] = Some((1000., Some(200.)));
    a.valores[0] = Some((0., None));
    a.valores[1] = Some((50., None));
    ATUAL.replace(a);
    assert_eq!(largura(), 310.);
    for (x, id) in [(1., 4), (113., 4), (114., 0), (212., 1)] {
        apontar(x);
        assert_eq!(ABA.get(), id);
    }
    ATUAL.replace(Default::default());
    config::aplicar(Default::default());
    ABA.set(0);
}
#[test]
#[ignore = "Exercita os contadores e o Direct2D deste computador"]
fn diagnostico_dos_paineis() {
    use windows_sys::Win32::Graphics::Gdi::*;
    let cfg = config::Config {
        indicadores: vec![0, 1, 3, 4, 5],
        ..Default::default()
    };
    config::aplicar(cfg);
    for _ in 0..4 {
        uso::atualizar();
        atualizar();
        std::thread::sleep(Duration::from_secs(1));
    }
    let ids = ATUAL.with_borrow(disponiveis);
    println!(
        "Abas com dados reais: {:?}",
        ids.iter().map(|i| config::USOS[*i]).collect::<Vec<_>>()
    );
    assert!(ids.contains(&1));
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        assert!(!dc.is_null());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 516;
        info.bmiHeader.biHeight = -423;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(
            dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        assert!(!bmp.is_null());
        let antigo = SelectObject(dc, bmp);
        for (pos, &id) in ids.iter().enumerate() {
            let x = 17. + (pos as f32 + 0.5) * (276. / ids.len() as f32).min(68.);
            selecionar_aba(x);
            assert_eq!(ABA.get(), id);
            for escala in [1., 1.25, 1.5] {
                crate::render::desenhar(dc, 516, 423, escala, |t| desenhar(t, 0xff76edca)).unwrap();
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), 516 * 423);
                assert!(
                    pixels[(89. * escala) as usize * 516..(147. * escala) as usize * 516]
                        .iter()
                        .any(|p| p >> 24 > 180)
                );
            }
        }
        SelectObject(dc, antigo);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
    config::aplicar(Default::default());
}
