use crate::{
    animacao,
    layout::{self, Layout, Modulo},
    midia::Faixa,
    render::{self, Tela},
    tema,
};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::SystemInformation::GetLocalTime,
    UI::WindowsAndMessaging::*,
};
thread_local! {
    static ANIMANDO:Cell<bool>=const{Cell::new(false)};
}
pub unsafe fn batida(hwnd: HWND) {
    InvalidateRect(hwnd, std::ptr::null(), 0);
}
fn argb(bgr: u32) -> u32 {
    0xff000000 | (bgr.swap_bytes() >> 8)
}

fn quadro(
    entrada: &animacao::Entrada,
    t: &Tela,
    l: &Layout,
    faixa: &Faixa,
    valor: Option<u32>,
    ram: bool,
    agora: SYSTEMTIME,
) {
    let cores = tema::ATUAL.get();
    let branco = argb(cores.texto);
    let cinza = argb(cores.suave);
    let destaque = argb(cores.destaque);
    let saida = (1. - entrada.fase * 3.).max(0.);
    for &(centro, largura) in &entrada.saindo {
        let altura = 36. * saida;
        t.grupo(0., l.base, saida, || {
            t.caixa(
                centro - largura * saida / 2.,
                36. - altura,
                largura * saida,
                altura,
                altura / 2.,
                argb(cores.fundo) & 0xf5ffffff,
            )
        });
    }
    for c in &l.itens {
        let x = c.x;
        let opacidade = entrada.alfa(c.modulo);
        t.grupo(0., 8. * (1. - opacidade), opacidade, || {
            let expandindo = c.nivel > 0.;
            let destaque = if c.modulo == Modulo::Midia {
                crate::paleta::cor(faixa.capa.as_ref(), destaque)
            } else {
                destaque
            };
            let fundo = argb(cores.fundo) & 0xf5ffffff;
            let fundo = if c.modulo == Modulo::Midia && faixa.capa.is_some() {
                crate::paleta::fundo(fundo, destaque)
            } else {
                fundo
            };
            let n = crate::config::atual().apps.len();
            let compacta = c.compacta;
            let altura = 36. + (layout::EXTRA * c.nivel * l.escala).round() / l.escala;
            let y = l.base + 36. - altura;
            t.caixa(
                x,
                y,
                c.largura,
                altura,
                18. + if expandindo { 6. * c.nivel } else { 0. },
                fundo,
            );
            if expandindo && c.modulo == Modulo::Midia && faixa.capa.is_some() {
                t.halo(x, y, c.largura, altura, destaque, c.nivel);
            }
            if expandindo && c.nivel > 0.94 {
                let fade = (c.nivel - 0.94) / 0.06;
                t.grupo(
                    x + (c.largura - layout::PAINEL) * 0.5,
                    y + (altura - (layout::ALTURA + layout::EXTRA)) * 0.5,
                    fade,
                    || match c.modulo {
                        Modulo::Apps => crate::apps::desenhar(t, destaque),
                        Modulo::Relogio => crate::relogio::desenhar(t, destaque),
                        Modulo::Uso => crate::indicador::desenhar(t, destaque),
                        Modulo::Volume => crate::sistema::desenhar(t, destaque),
                        Modulo::Notificacoes => crate::notificacoes::desenhar(t, destaque),
                        Modulo::Midia => crate::painel::desenhar(t, faixa, destaque),
                        Modulo::Configurar => {}
                    },
                );
            }
            let alfa = if expandindo { 1. - c.nivel * 3. } else { 1. };
            t.grupo(
                if expandindo {
                    (c.largura - compacta) * 0.5
                } else {
                    0.
                },
                l.base,
                alfa,
                || {
                    match c.modulo {
                        Modulo::Configurar => t.simbolo(x, 0., 36., 36., "\u{e713}", 16., branco),
                        Modulo::Apps => {
                            for k in 0..4 {
                                t.caixa(
                                    x + 14. + (k % 2) as f32 * 8.,
                                    11. + (k / 2) as f32 * 8.,
                                    6.5,
                                    6.5,
                                    1.,
                                    0xff59b7ff,
                                );
                            }
                            t.simbolo(x + 36., 0., 30., 36., "\u{e721}", 14., branco);
                            t.caixa(x + 77., 11., 11., 10., 2., cinza);
                            t.caixa(x + 73., 14., 12., 10., 2., branco);
                            t.caixa(x + 74.4, 15.4, 9.2, 7.2, 1., argb(cores.fundo));
                            if n > 0 {
                                t.caixa(x + 103.5, 10., 1., 16., 0.5, 0x65aaaaae);
                            }
                            for i in 0..n {
                                let centro = x + 127.5 + i as f32 * 31.;
                                let lado = 21. + animacao::nivel(i) as f32 * 0.025;
                                if let Some(p) = crate::icones::pixels(i) {
                                    t.imagem(
                                        centro - lado / 2.,
                                        18. - lado / 2.,
                                        lado,
                                        &p,
                                        32,
                                        false,
                                    );
                                } else {
                                    t.simbolo(centro - 12., 0., 24., 36., "\u{e71d}", 16., branco);
                                }
                            }
                        }
                        Modulo::Midia => {
                            crate::painel::transicao(t, faixa, |faixa| {
                                if let Some(p) = &faixa.capa {
                                    t.imagem(x + 7., 6., 24., p, 192, true);
                                } else {
                                    t.simbolo(x + 7., 0., 24., 36., "\u{e8d6}", 16., cinza);
                                }
                                let limite = if faixa.artista.is_empty() {
                                    166.
                                } else {
                                    161. - t.largura(&faixa.artista, 12.).clamp(28., 65.)
                                };
                                let largura = t.texto(
                                    x + 38.,
                                    0.,
                                    limite,
                                    36.,
                                    if faixa.titulo.is_empty() {
                                        &faixa.player
                                    } else {
                                        &faixa.titulo
                                    },
                                    12.,
                                    true,
                                    branco,
                                );
                                t.texto(
                                    x + 44. + largura,
                                    0.,
                                    161. - largura,
                                    36.,
                                    &faixa.artista,
                                    12.,
                                    false,
                                    cinza,
                                );
                            });
                            if let Some(bandas) = crate::espectro::niveis() {
                                for (i, grupo) in bandas.chunks(3).enumerate() {
                                    let h = 2. + grupo.iter().copied().fold(0_f32, f32::max) * 15.;
                                    t.caixa(
                                        x + 209. + i as f32 * 3.4,
                                        18. - h / 2.,
                                        2.,
                                        h,
                                        1.,
                                        destaque,
                                    );
                                }
                            }
                        }
                        Modulo::Volume => crate::sistema::compacto(t, x, branco),
                        Modulo::Notificacoes => crate::notificacoes::compacto(t, x, branco),
                        Modulo::Uso => {
                            if let Some(v) = valor {
                                if crate::config::atual().uso == 2 {
                                    t.texto(x + 9., 0., 26., 36., "</>", 12., true, branco);
                                } else if ram {
                                    // Módulo de memória com três chips e contatos.
                                    t.caixa(x + 10., 13., 17., 9., 1.5, branco);
                                    for k in 0..3 {
                                        t.caixa(
                                            x + 12. + k as f32 * 5.,
                                            15.,
                                            3.,
                                            5.,
                                            0.5,
                                            argb(cores.fundo),
                                        );
                                    }
                                    for k in 0..6 {
                                        t.caixa(
                                            x + 12. + k as f32 * 2.5,
                                            22.,
                                            1.3,
                                            1.5,
                                            0.,
                                            branco,
                                        );
                                    }
                                } else {
                                    t.simbolo(x + 8., 0., 20., 36., "\u{e950}", 15., branco);
                                }
                                t.anel(x + 44., 18., 7., 1., 0xff49494c);
                                t.anel(x + 44., 18., 7., v as f32 / 100., destaque);
                                t.texto(x + 59., 0., 39., 36., &format!("{v}%"), 12., true, branco);
                            }
                        }
                        Modulo::Relogio => {
                            let (hora, data) = crate::relogio::compacto(
                                agora.wHour,
                                agora.wMinute,
                                agora.wDayOfWeek,
                                agora.wDay,
                            );
                            t.texto(x + 13., 0., 39., 36., &hora, 12., true, branco);
                            t.texto(x + 57., 0., 54., 36., &data, 12., false, cinza);
                            if let Some(n) = crate::notificacoes::total().filter(|n| *n > 0) {
                                let texto = if n > 99 {
                                    "99+".to_owned()
                                } else {
                                    n.to_string()
                                };
                                t.caixa(x + 111., 8., 20., 20., 10., 0xff1674cb);
                                t.texto(
                                    x + 120.5 - t.largura(&texto, 9.) / 2.,
                                    8.,
                                    22.,
                                    20.,
                                    &texto,
                                    9.,
                                    true,
                                    branco,
                                );
                            }
                        }
                    }
                },
            );
        });
    }
}
#[cfg(test)]
fn conteudo(t: &Tela, l: &Layout, faixa: &Faixa, valor: Option<u32>, ram: bool, agora: SYSTEMTIME) {
    quadro(&Default::default(), t, l, faixa, valor, ram, agora);
}
pub unsafe fn pintar(hwnd: HWND) {
    let mut p: PAINTSTRUCT = std::mem::zeroed();
    let destino = BeginPaint(hwnd, &mut p);
    let mut r = std::mem::zeroed::<RECT>();
    GetWindowRect(hwnd, &mut r);
    let w = r.right - r.left;
    let compacta = (crate::MEDIDAS.get().1 as f32
        * windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) as f32
        / 96.)
        .round() as i32;
    if w <= 0 || compacta <= 0 {
        EndPaint(hwnd, &p);
        return;
    }
    let faixa = crate::midia::PLAYER.with(|p| p.ler());
    let cfg = crate::config::atual();
    let musica = cfg.ativos.iter().any(|m| m == "Mídia")
        && (!faixa.titulo.trim().is_empty() || faixa.selecionado.is_some());
    let visivel = IsWindowVisible(hwnd) != 0;
    crate::espectro::atualizar(visivel && musica && faixa.tocando);
    let trocando = crate::painel::preparar_troca((visivel && musica).then_some(&faixa));
    let ativo = visivel
        && musica
        && (faixa.tocando
            || trocando
            || (crate::painel::aberto() && crate::painel::MODULO.get() == Modulo::Midia));
    if ativo != ANIMANDO.get() {
        if ativo {
            SetTimer(hwnd, 3, 33, None);
        } else {
            KillTimer(hwnd, 3);
        }
        ANIMANDO.set(ativo);
    }
    let ram = cfg.uso == 1;
    let valor = crate::indicador::valor();
    let montar = || {
        Layout::expandido(
            w,
            compacta,
            musica,
            valor.is_some(),
            crate::painel::NIVEL.get(),
        )
    };
    let mut l = montar();
    if (crate::painel::aberto() || l.progresso > 0.)
        && !l
            .itens
            .iter()
            .any(|c| c.modulo == crate::painel::MODULO.get())
    {
        crate::painel::cancelar(hwnd);
        l = montar();
    }
    let entrada = animacao::fluxo(&mut l);
    let aviso = crate::hud::ativo() && l.base == 0. && !crate::painel::aberto();
    if aviso {
        l.base = 44.;
    }
    if aviso || entrada.animando {
        SetTimer(hwnd, 7, 16, None);
    } else {
        KillTimer(hwnd, 7);
    }
    let h = compacta + (l.escala * l.base).round() as i32;
    let destino_tela = POINT {
        x: r.left,
        y: r.bottom - h,
    };

    // Desenha em memória para evitar piscadas ao mudar o segundo.
    let dc = CreateCompatibleDC(destino);

    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(
        dc,
        &info,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if bitmap.is_null() || bits.is_null() || w <= 0 || h <= 0 {
        DeleteObject(bitmap);
        DeleteDC(dc);
        EndPaint(hwnd, &p);
        return;
    }
    let anterior = SelectObject(dc, bitmap);
    let mut agora = std::mem::zeroed();
    GetLocalTime(&mut agora);
    if render::desenhar(dc, w, h, l.escala, |t| {
        quadro(&entrada, t, &l, &faixa, valor, ram, agora);
        let acento = argb(tema::ATUAL.get().destaque);
        if aviso {
            crate::hud::desenhar(t, (w as f32 / l.escala - 166.) * 0.5, 0., acento);
        }
        if let Some((id, depois)) = crate::gestos::destino() {
            if let Some(c) = l.itens.iter().find(|c| c.modulo == id) {
                let x = if depois {
                    c.x + c.largura + 3.
                } else {
                    c.x - 3.
                };
                t.caixa(x - 1., l.base + 6., 2., 24., 1., acento);
            }
        }
    })
    .is_ok()
    {
        layout::ATUAL.with(|anterior| anterior.replace(l));
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            std::ptr::null_mut(),
            &destino_tela,
            &SIZE { cx: w, cy: h },
            dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
    }
    SelectObject(dc, anterior);
    DeleteObject(bitmap);
    DeleteDC(dc);
    EndPaint(hwnd, &p);
}

#[test]
fn composicao_em_tres_escalas() {
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        assert!(!dc.is_null());
        for (h, w) in [36, 45, 54]
            .into_iter()
            .flat_map(|h| [(h, h * 20), (h, h * 40)])
        {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let mapa = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            assert!(!mapa.is_null());
            let anterior = SelectObject(dc, mapa);
            for musica in [true, false] {
                let l = Layout::novo(w, h, musica, true);
                let mut agora = std::mem::zeroed();
                GetLocalTime(&mut agora);
                crate::uso::atualizar();
                let memoria = crate::uso::USO.get().1;
                let mut faixa = Faixa::default();
                if musica {
                    faixa.titulo = "Teste de truncamento de um título muito extenso".into();
                    faixa.artista = "Teste de truncamento de artista".into();
                }
                render::desenhar(dc, w, h, l.escala, |t| {
                    conteudo(t, &l, &faixa, memoria, true, agora)
                })
                .unwrap();
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
                let alfa = |x: f32, y: i32| pixels[(y * w + (x * l.escala) as i32) as usize] >> 24;
                let centro = (18. * l.escala) as i32;
                for c in &l.itens {
                    assert_eq!(alfa(c.x, 0), 0);
                    assert!(alfa(c.x + 4., centro) >= 240);
                    assert_eq!(alfa(c.x + c.largura + 2., centro), 0);
                }
                assert!(pixels.iter().any(|p| (1..230).contains(&(p >> 24))));
                assert!(pixels.iter().any(|p| (p & 0xffffff) == 0xffffff));
            }
            SelectObject(dc, anterior);
            DeleteObject(mapa);
        }
        DeleteDC(dc);
    }
}
#[test]
fn paineis_sem_midia_em_tres_escalas() {
    validar_paineis(false)
}
#[test]
fn painel_de_midia_em_tres_escalas() {
    validar_paineis(true)
}
#[cfg(test)]
fn validar_paineis(midia: bool) {
    unsafe {
        let mut cfg = crate::config::Config::default();
        cfg.uso = 1;
        if !midia {
            cfg.ativos.retain(|m| m != "Mídia");
        }
        let faixa = Faixa {
            titulo: "Teste de título extenso para conferir o recorte".into(),
            artista: "Artista".into(),
            player: "Player".into(),
            players: vec!["A".into(), "B".into()],
            capa: Some(vec![40u8, 120, 230, 255].repeat(192 * 192).into()),
            repetir: Some(1),
            aleatorio: Some(true),
            alternar: true,
            ..Default::default()
        };
        crate::config::aplicar(cfg);
        crate::uso::atualizar();
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        assert!(!dc.is_null());
        let mut agora = std::mem::zeroed();
        GetLocalTime(&mut agora);
        for altura in [36, 45, 54] {
            let w = altura * 40;
            let h = altura * 8;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            assert!(!bitmap.is_null());
            let ant = SelectObject(dc, bitmap);
            let modulos: &[Modulo] = if midia {
                &[Modulo::Midia]
            } else {
                &[Modulo::Volume, Modulo::Relogio, Modulo::Uso]
            };
            for &modulo in modulos {
                crate::painel::MODULO.set(modulo);
                let l = Layout::expandido(w, altura, midia, true, 1.);
                let c = l.itens.iter().find(|c| c.modulo == modulo).unwrap();
                assert_eq!(c.largura, layout::PAINEL);
                render::desenhar(dc, w, h, l.escala, |t| {
                    conteudo(t, &l, &faixa, crate::indicador::valor(), true, agora)
                })
                .unwrap();
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
                let pixel = |x: f32, y: f32| {
                    pixels[((y * l.escala) as i32 * w + ((c.x + x) * l.escala) as i32) as usize]
                };
                if midia {
                    assert_eq!(pixel(60., 50.) & 0xffffff, 0xe67828);
                    assert_ne!(pixel(10., 60.), pixel(10., 215.));
                }
                assert_eq!(pixel(-3., 80.) >> 24, 0);
                assert!(pixel(170., 80.) >> 24 >= 240);
                assert!(pixels[..(w * altura * 2) as usize]
                    .iter()
                    .any(|p| p & 0xffffff == 0xfafafa));
            }
            SelectObject(dc, ant);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        crate::painel::MODULO.set(Modulo::Midia);
        crate::config::aplicar(Default::default());
    }
}
