use std::cell::RefCell;
pub const ALTURA: f32 = 36.;
pub const PAINEL: f32 = 344.;
pub const EXTRA: f32 = 246.;
const INTERVALO: f32 = 6.;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modulo {
    Configurar,
    Apps,
    Midia,
    Notificacoes,
    Volume,
    Uso,
    Relogio,
}
#[derive(Clone, Copy, Debug)]
pub struct Capsula {
    pub modulo: Modulo,
    pub x: f32,
    pub largura: f32,
    pub compacta: f32,
    pub nivel: f32,
}
#[derive(Default, Clone)]
pub struct Layout {
    pub itens: Vec<Capsula>,
    pub escala: f32,
    pub base: f32,
    pub progresso: f32,
}
thread_local! {pub static ATUAL:RefCell<Layout>=RefCell::new(Layout::default());}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    Configurar,
    Atalho(usize),
    Aplicativos,
    App(usize),
    Tocar,
    Sistema,
    Notificacoes,
    Relogio,
    Uso,
}
pub fn largura_apps(n: usize) -> f32 {
    118. + 31. * n.min(8) as f32
}
impl Layout {
    #[cfg(test)]
    pub fn novo(w: i32, h: i32, midia: bool, uso: bool) -> Self {
        Self::expandido(w, h, midia, uso, 0.)
    }
    pub fn expandido(w: i32, h: i32, midia: bool, uso: bool, progresso: f32) -> Self {
        use Modulo::*;
        let painel = crate::painel::MODULO.get();
        let progresso = progresso.clamp(0., 1.);
        let mut itens = Vec::new();
        let mut total = 0.;
        let mut altura = 0_f32;
        let mut reserva = 0_f32;
        let mut compacta = 0.;

        let cfg = crate::config::atual();
        let avisos = crate::notificacoes::total().is_some_and(|n| n > 0);
        for nome in &cfg.ordem {
            if !cfg.ativos.contains(nome) {
                continue;
            }
            let (modulo, largura) = match nome.as_str() {
                "Apps" => (Apps, largura_apps(cfg.apps.len())),
                "Mídia" if midia => (Midia, 240.),
                "Notificações" if avisos => (Notificacoes, 88.),
                "Sistema" => (Volume, crate::sistema::largura()),
                "Uso" if uso => (Uso, crate::indicador::largura()),
                "Relógio" => (Relogio, if avisos { 142. } else { 114. }),
                _ => continue,
            };
            reserva = reserva.max(PAINEL - largura);
            compacta += largura;
            let original = largura;
            let animado = crate::painel::nivel(modulo);
            let nivel = if modulo == painel && progresso != animado.min(1.) {
                progresso
            } else {
                animado
            };
            altura = altura.max(nivel);
            let largura = largura + (PAINEL - largura) * nivel.min(1.);
            if total > 0. {
                total += INTERVALO;
            }
            itens.push(Capsula {
                modulo,
                x: total,
                largura,
                compacta: original,
                nivel,
            });
            total += largura;
        }
        if itens.is_empty() {
            total = 36.;
            itens.push(Capsula {
                modulo: Configurar,
                x: 0.,
                largura: total,
                compacta: total,
                nivel: 0.,
            });
        }
        // A escala permanece estável durante a expansão, inclusive em telas estreitas.
        let limite = compacta + reserva + (itens.len() - 1) as f32 * INTERVALO;
        let escala = (h as f32 / ALTURA).min(w as f32 / (limite.max(total) + 8.));
        let inicio = (w as f32 / escala - total) / 2.;
        for item in &mut itens {
            item.x += inicio;
        }
        Self {
            itens,
            escala,
            base: (EXTRA * altura * escala).round() / escala,
            progresso,
        }
    }
    pub fn alvo(&self, px: i32, py: i32) -> Option<Acao> {
        let x = px as f32 / self.escala;
        let y = py as f32 / self.escala - self.base;
        let c = self
            .itens
            .iter()
            .find(|c| x >= c.x && x < c.x + c.largura)?;
        if c.nivel > 0.1 && c.modulo != crate::painel::MODULO.get() {
            return None;
        }
        let local = x - c.x;
        let dx = local - local.clamp(18., c.largura - 18.);
        if dx * dx + (y - 18.).powi(2) > 324. {
            return None;
        }
        match c.modulo {
            Modulo::Configurar => Some(Acao::Configurar),
            Modulo::Apps => {
                let i = ((local - 112.) / 31.) as usize;
                Some(if (6.0..96.).contains(&local) && (5.0..31.).contains(&y) {
                    Acao::Atalho(((local - 6.) / 30.) as usize)
                } else if (112.0..c.largura - 6.).contains(&local) && (5.0..31.).contains(&y) {
                    Acao::App(i)
                } else {
                    Acao::Aplicativos
                })
            }
            Modulo::Midia => Some(Acao::Tocar),
            Modulo::Volume => Some(Acao::Sistema),
            Modulo::Notificacoes => Some(Acao::Notificacoes),
            Modulo::Relogio => Some(Acao::Relogio),
            Modulo::Uso => Some(Acao::Uso),
        }
    }
}
#[test]
fn escala_intervalos_e_centralizacao() {
    for h in [36, 45, 54] {
        for musica in [true, false] {
            let l = Layout::novo(1400, h, musica, true);
            let primeiro = l.itens[0].x;
            let fim = l.itens.last().unwrap();
            assert!(((primeiro + fim.x + fim.largura) * l.escala - 1400.).abs() < 1.1);
            assert_eq!(
                l.alvo(((primeiro + largura_apps(4) + 3.) * l.escala) as i32, h / 2),
                None
            );
            assert_eq!(
                l.alvo(((primeiro + 127.) * l.escala) as i32, h / 2),
                Some(Acao::App(0))
            );
            assert_eq!(l.itens.len(), if musica { 5 } else { 4 });
        }
    }
}

#[test]
fn expansao_mantem_centro_e_intervalos() {
    for h in [36, 45, 54] {
        let w = h * 24;
        let original = Layout::novo(w, h, true, true).itens[1];
        for n in 0..=10 {
            let l = Layout::expandido(w, h, true, true, n as f32 / 10.);
            let musica = l.itens[1];
            assert!(
                (musica.x + musica.largura / 2. - original.x - original.largura / 2.).abs() < 1.
            );
            assert!((l.itens[2].x - musica.x - musica.largura - 6.).abs() < 0.01);
            assert_eq!(
                l.alvo(
                    ((musica.x + 50.) * l.escala) as i32,
                    (l.base * l.escala) as i32 + h / 2
                ),
                Some(Acao::Tocar)
            );
        }
    }
}

#[test]
fn aplica_ordem_e_mantem_acesso_ao_menu() {
    let mut c = crate::config::Config::default();
    c.ordem.reverse();
    c.ativos = vec!["Relógio".into(), "Sistema".into()];
    crate::config::aplicar(c.clone());
    let l = Layout::novo(960, 36, true, true);
    assert_eq!(l.itens[0].modulo, Modulo::Relogio);
    assert_eq!(l.itens.len(), 2);
    c.ativos = vec!["Notificações".into()];
    crate::config::aplicar(c);
    assert_eq!(
        Layout::novo(960, 36, false, false).itens[0].modulo,
        Modulo::Configurar
    );
    crate::config::aplicar(Default::default());
}
#[test]
fn atalhos_e_separador_sem_fixados() {
    let mut cfg = crate::config::Config::default();
    cfg.apps.clear();
    crate::config::aplicar(cfg);
    for h in [36, 45, 54] {
        let l = Layout::novo(1200, h, false, true);
        let clicar = |x: f32| l.alvo(((l.itens[0].x + x) * l.escala).round() as i32, h / 2);
        for i in 0..3 {
            assert_eq!(clicar(21. + 30. * i as f32), Some(Acao::Atalho(i)));
        }
        assert_eq!(clicar(104.), Some(Acao::Aplicativos));
    }
    crate::config::aplicar(Default::default());
}
#[test]
fn expande_apps_sem_midia_e_sem_mudar_escala() {
    crate::painel::MODULO.set(Modulo::Apps);
    for n in [0, 4, 8] {
        let mut cfg = crate::config::Config::default();
        cfg.apps.resize(n, String::new());
        cfg.ativos.retain(|s| s != "Mídia");
        crate::config::aplicar(cfg);
        for h in [36, 45, 54] {
            let l = Layout::novo(800, h, false, true);
            for i in 0..=10 {
                let p = Layout::expandido(800, h, false, true, i as f32 / 10.);
                assert!((l.escala - p.escala).abs() < 0.001);
                assert_eq!(p.itens[0].modulo, Modulo::Apps);
                assert!(p.itens[0].x > 0.);
                if i == 10 {
                    assert_eq!(p.itens[0].largura, PAINEL);
                    assert!((p.base - EXTRA).abs() < 1.);
                }
            }
        }
    }
    crate::config::aplicar(Default::default());
    crate::painel::MODULO.set(Modulo::Midia);
}
