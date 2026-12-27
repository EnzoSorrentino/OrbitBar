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
    Volume,
    Uso,
    Relogio,
}
#[derive(Clone, Copy, Debug)]
pub struct Capsula {
    pub modulo: Modulo,
    pub x: f32,
    pub largura: f32,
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
    App(usize),
    Tocar,
    Menos,
    Mudo,
    Mais,
    Uso,
}
impl Layout {
    #[cfg(test)]
    pub fn novo(w: i32, h: i32, midia: bool, uso: bool) -> Self {
        Self::expandido(w, h, midia, uso, 0.)
    }
    pub fn expandido(w: i32, h: i32, midia: bool, uso: bool, progresso: f32) -> Self {
        use Modulo::*;
        let progresso = if midia { progresso.clamp(0., 1.) } else { 0. };
        let mut itens = Vec::new();
        let mut total = 0.;

        let cfg = crate::config::atual();
        for nome in &cfg.ordem {
            if !cfg.ativos.contains(nome) {
                continue;
            }
            let (modulo, largura) = match nome.as_str() {
                "Apps" if !cfg.apps.is_empty() => (Apps, 12. + 31. * cfg.apps.len().min(8) as f32),
                "Mídia" if midia => (Midia, 240. + (PAINEL - 240.) * progresso),
                "Sistema" => (Volume, 94.),
                "Uso" if uso && cfg.uso != 2 => (Uso, 100.),
                "Relógio" => (Relogio, 114.),
                _ => continue,
            };
            if total > 0. {
                total += INTERVALO;
            }
            itens.push(Capsula {
                modulo,
                x: total,
                largura,
            });
            total += largura;
        }
        if itens.is_empty() {
            total = 36.;
            itens.push(Capsula {
                modulo: Configurar,
                x: 0.,
                largura: total,
            });
        }
        let escala = (h as f32 / ALTURA).min(w as f32 / total);
        let inicio = ((w as f32 - total * escala) / 2.).round() / escala;
        for item in &mut itens {
            item.x += inicio;
        }
        Self {
            itens,
            escala,
            base: (EXTRA * progresso * escala).round() / escala,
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
        let local = x - c.x;
        let dx = local - local.clamp(18., c.largura - 18.);
        if dx * dx + (y - 18.).powi(2) > 324. {
            return None;
        }
        match c.modulo {
            Modulo::Configurar => Some(Acao::Configurar),
            Modulo::Apps if (6.0..c.largura - 6.).contains(&local) => {
                Some(Acao::App(((local - 6.) / 31.) as usize))
            }
            Modulo::Midia => Some(Acao::Tocar),
            Modulo::Volume => Some(if local < 32. {
                Acao::Menos
            } else if local < 62. {
                Acao::Mudo
            } else {
                Acao::Mais
            }),
            Modulo::Uso => Some(Acao::Uso),
            _ => None,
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
            assert_eq!(l.alvo(((primeiro + 139.) * l.escala) as i32, h / 2), None);
            assert_eq!(
                l.alvo(((primeiro + 22.) * l.escala) as i32, h / 2),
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
