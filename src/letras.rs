//! LRC em UTF-8 do próprio usuário. Os tempos abaixo são milissegundos.
#[derive(Default)]
struct Letra(Vec<(i64, String)>);

fn instante(tag: &str) -> Option<i64> {
    let (minutos, resto) = tag.split_once(':')?;
    let minutos = minutos.parse::<u32>().ok()?;
    let (segundos, ms) = if let Some((s, f)) = resto.split_once('.') {
        if !(1..=3).contains(&f.len()) || !f.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        (s, f.parse::<i64>().ok()? * 10i64.pow(3 - f.len() as u32))
    } else {
        (resto, 0)
    };
    let segundos = segundos.parse::<u8>().ok()?;
    (segundos < 60).then_some((minutos as i64 * 60 + segundos as i64) * 1000 + ms)
}

impl Letra {
    fn ler(texto: &str) -> Option<Self> {
        let mut itens = Vec::new();
        let mut ajuste = 0;
        for linha in texto.trim_start_matches('\u{feff}').lines() {
            let mut restante = linha.trim();
            if let Some(valor) = restante
                .strip_prefix("[offset:")
                .and_then(|s| s.strip_suffix(']'))
            {
                ajuste = valor.trim().parse::<i32>().ok()?;
                continue;
            }
            let mut tempos = Vec::new();
            while let Some((tag, resto)) =
                restante.strip_prefix('[').and_then(|s| s.split_once(']'))
            {
                let Some(ms) = instante(tag) else { break };
                tempos.push(ms);
                restante = resto.trim_start();
            }
            if tempos.is_empty() {
                continue;
            }
            // Limites para arquivos danificados, inclusive uma linha com muitos marcadores.
            if tempos.len() > 64 || itens.len() + tempos.len() > 16_384 || restante.len() > 1024 {
                return None;
            }
            for ms in tempos {
                itens.push((ms, restante.to_owned()));
            }
        }
        if !itens.iter().any(|(_, s)| !s.is_empty()) {
            return None;
        }
        // Um offset positivo antecipa a exibição.
        for (ms, _) in &mut itens {
            *ms -= ajuste as i64;
        }
        itens.sort_by_key(|(ms, _)| *ms);
        Some(Self(itens))
    }
    fn janela(&self, posicao: f64) -> [String; 3] {
        let ms = (posicao * 1000.).round() as i64;
        let proxima = self.0.partition_point(|(t, _)| *t <= ms);
        std::array::from_fn(|i| {
            (proxima + i)
                .checked_sub(2)
                .and_then(|n| self.0.get(n))
                .map(|(_, s)| s.clone())
                .unwrap_or_default()
        })
    }
}

#[test]
fn lrc_busca_livre_e_marcadores_repetidos() {
    let l = Letra::ler("\u{feff}[ar:Dado]\r\n[00:03.250][00:01.25]A\n[00:02.5]B\n[offset:+250]")
        .unwrap();
    assert_eq!(l.janela(0.), ["", "", "A"]);
    assert_eq!(l.janela(3.), ["B", "A", ""]);
    assert_eq!(l.janela(2.25), ["A", "B", "A"]);
    assert_eq!(l.janela(1.), ["", "A", "B"]);
}

#[test]
fn lrc_ignora_tempos_invalidos_e_respeita_pausas() {
    assert!(Letra::ler("[00:60.1]X\n[ar:X]\n[00:01]\n[00:01.ab]Y").is_none());
    let l = Letra::ler("[00:00]A\n[01:00]\n[01:02]B\n[offset:-100]").unwrap();
    assert_eq!(l.janela(60.1), ["A", "", "B"]);
}

use std::{
    cell::RefCell,
    fs::{self, File},
    io::Read,
    sync::{
        mpsc::{sync_channel, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

fn nome(artista: &str, titulo: &str) -> Option<String> {
    let titulo = titulo.trim();
    if titulo.is_empty() {
        return None;
    }
    let artista = artista.trim();
    let base = if artista.is_empty() {
        titulo.to_owned()
    } else {
        format!("{artista} - {titulo}")
    };
    let base = base.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "_");
    let mut base = base.trim_end_matches(['.', ' ']).to_owned();
    if base.is_empty() {
        return None;
    }
    let primeiro = base.split('.').next()?.trim_end().to_ascii_uppercase();
    let serial = primeiro
        .strip_prefix("COM")
        .or_else(|| primeiro.strip_prefix("LPT"));
    if matches!(
        primeiro.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || serial.is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
    {
        base.insert(0, '_');
    }
    base.push_str(".lrc");
    (base.encode_utf16().count() <= 255).then_some(base)
}
fn local(nome: &str) -> Option<Letra> {
    let pasta = std::env::current_exe().ok()?.with_file_name("letras");
    if !fs::symlink_metadata(&pasta).ok()?.is_dir() {
        return None;
    }
    let arquivo = pasta.join(nome);
    let meta = fs::symlink_metadata(&arquivo).ok()?;
    const MAX: u64 = 512 * 1024;
    if !meta.is_file() || meta.len() > MAX {
        return None;
    }
    let mut texto = String::new();
    File::open(arquivo)
        .ok()?
        .take(MAX + 1)
        .read_to_string(&mut texto)
        .ok()?;
    if texto.len() > MAX as usize {
        return None;
    }
    Letra::ler(&texto)
}

struct Cache {
    pedir: SyncSender<String>,
    resultado: Arc<Mutex<(String, Option<Letra>)>>,
    pedido: Option<(String, Instant)>,
}
impl Cache {
    fn iniciar() -> Self {
        let (pedir, fila) = sync_channel::<String>(1);
        let resultado = Arc::new(Mutex::new((String::new(), None)));
        let destino = resultado.clone();
        let _ = std::thread::Builder::new()
            .name("letras".into())
            .spawn(move || {
                while let Ok(nome) = fila.recv() {
                    let letra = local(&nome);
                    if let Ok(mut dados) = destino.lock() {
                        *dados = (nome, letra);
                    }
                }
            });
        Self {
            pedir,
            resultado,
            pedido: None,
        }
    }
    fn consultar(&mut self, nome: String, posicao: f64) -> Option<[String; 3]> {
        if self
            .pedido
            .as_ref()
            .is_none_or(|(n, t)| n != &nome || t.elapsed() >= Duration::from_secs(2))
            && self.pedir.try_send(nome.clone()).is_ok()
        {
            self.pedido = Some((nome.clone(), Instant::now()));
        }
        let dados = self.resultado.lock().ok()?;
        if dados.0 != nome {
            return None;
        }
        Some(dados.1.as_ref()?.janela(posicao))
    }
}
thread_local! {static CACHE:RefCell<Cache>=RefCell::new(Cache::iniciar());}

pub fn linhas(f: &crate::midia::Faixa) -> Option<[String; 3]> {
    let posicao = f.posicao.filter(|t| t.is_finite() && *t >= 0.)?;
    let arquivo = nome(&f.artista, &f.titulo)?;
    CACHE.with_borrow_mut(|c| c.consultar(arquivo, posicao))
}
#[test]
fn lrc_nome_local_sem_caminhos() {
    assert_eq!(nome("A", "B").as_deref(), Some("A - B.lrc"));
    assert_eq!(nome("", "CON").as_deref(), Some("_CON.lrc"));
    assert_eq!(nome("", r"A/B:C\D?").as_deref(), Some("A_B_C_D_.lrc"));
    assert!(nome("A", "").is_none());
    assert!(nome("", "..").is_none());
}
