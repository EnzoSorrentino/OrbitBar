//! Desenho em DIPs no bitmap BGRA da janela em camadas.
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
};

const FORMATO: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

thread_local! {
    static CACHE:RefCell<Option<Tela>>=const{RefCell::new(None)};
}

pub struct Tela {
    fabrica: ID2D1Factory,
    escrita: IDWriteFactory,
    alvo: ID2D1DCRenderTarget,
    pincel: ID2D1SolidColorBrush,
    fontes: RefCell<HashMap<(u32, bool, bool), IDWriteTextFormat>>,
}

pub fn desenhar(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    w: i32,
    h: i32,
    escala: f32,
    f: impl FnOnce(&Tela),
) -> Result<()> {
    CACHE.with(|cache| unsafe {
        // Retira o alvo durante o desenho para evitar empréstimos em mensagens reentrantes.
        let tela = match cache.take() {
            Some(t) => t,
            None => Tela::nova()?,
        };
        let area = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        tela.alvo.BindDC(HDC(dc), &area)?;
        tela.alvo.SetDpi(96. * escala, 96. * escala);
        tela.alvo
            .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        tela.alvo.BeginDraw();
        tela.alvo.Clear(Some(&D2D1_COLOR_F::default()));
        f(&tela);
        // Só devolve o alvo ao cache quando a composição foi bem-sucedida.
        tela.alvo.EndDraw(None, None)?;
        cache.replace(Some(tela));
        Ok(())
    })
}

impl Tela {
    /// Transforma só o grupo desenhado, sem alterar a posição da janela.
    pub fn grupo(&self, x: f32, y: f32, opacidade: f32, desenhar: impl FnOnce()) {
        if opacidade <= 0.0 {
            return;
        }
        unsafe {
            let mut original = Matrix3x2::default();
            self.alvo.GetTransform(&mut original);
            let mut m = original;
            m.M31 += x;
            m.M32 += y;
            self.alvo.SetTransform(&m);
            let anterior = self.pincel.GetOpacity();
            self.pincel.SetOpacity(anterior * opacidade.clamp(0., 1.));
            desenhar();
            self.pincel.SetOpacity(anterior);
            self.alvo.SetTransform(&original);
        }
    }
    fn nova() -> Result<Self> {
        unsafe {
            let fabrica: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let escrita: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let alvo = fabrica.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: FORMATO,
                ..Default::default()
            })?;
            let pincel = alvo.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            Ok(Self {
                fabrica,
                escrita,
                alvo,
                pincel,
                fontes: RefCell::default(),
            })
        }
    }
    fn cor(&self, argb: u32) -> &ID2D1SolidColorBrush {
        let canal = |n: u32| ((argb >> n) & 255) as f32 / 255.;
        unsafe {
            self.pincel.SetColor(&D2D1_COLOR_F {
                r: canal(16),
                g: canal(8),
                b: canal(0),
                a: canal(24),
            });
        }
        &self.pincel
    }

    pub fn linha(&self, a: (f32, f32), b: (f32, f32), espessura: f32, cor: u32) {
        unsafe {
            self.alvo.DrawLine(
                D2D_POINT_2F { x: a.0, y: a.1 },
                D2D_POINT_2F { x: b.0, y: b.1 },
                self.cor(cor),
                espessura,
                None,
            );
        }
    }
    pub fn caixa(&self, x: f32, y: f32, w: f32, h: f32, raio: f32, cor: u32) {
        if w <= 0. || h <= 0. {
            return;
        }
        let forma = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: raio,
            radiusY: raio,
        };
        unsafe {
            self.alvo.FillRoundedRectangle(&forma, self.cor(cor));
        }
    }

    /// Luz difusa da capa, recortada pelo mesmo contorno da cápsula.
    pub fn halo(&self, x: f32, y: f32, w: f32, h: f32, cor: u32, nivel: f32) {
        let [_, r, g, b] = cor.to_be_bytes();
        let tom = |a: f32| D2D1_COLOR_F {
            r: r as f32 / 255.,
            g: g as f32 / 255.,
            b: b as f32 / 255.,
            a,
        };
        let pontos = [
            D2D1_GRADIENT_STOP {
                position: 0.,
                color: tom(0.26),
            },
            D2D1_GRADIENT_STOP {
                position: 1.,
                color: tom(0.),
            },
        ];
        unsafe {
            let Ok(cores) = self.alvo.CreateGradientStopCollection(
                &pontos,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) else {
                return;
            };
            let prop = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F {
                    x: x + 55.,
                    y: y + 40.,
                },
                gradientOriginOffset: Default::default(),
                radiusX: w * 0.91,
                radiusY: h * 0.76,
            };
            let Ok(luz) = self.alvo.CreateRadialGradientBrush(&prop, None, &cores) else {
                return;
            };
            luz.SetOpacity(self.pincel.GetOpacity() * nivel.clamp(0., 1.));
            let raio = 18. + 6. * nivel;
            self.alvo.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    radiusX: raio,
                    radiusY: raio,
                },
                &luz,
            );
        }
    }
    fn fonte(&self, tam: f32, negrito: bool, simbolo: bool) -> Result<IDWriteTextFormat> {
        let chave = (tam.to_bits(), negrito, simbolo);
        if let Some(fonte) = self.fontes.borrow().get(&chave) {
            return Ok(fonte.clone());
        }
        unsafe {
            let familia = if simbolo {
                w!("Segoe MDL2 Assets")
            } else {
                w!("Segoe UI")
            };
            let peso = if negrito {
                DWRITE_FONT_WEIGHT_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let fonte = self.escrita.CreateTextFormat(
                familia,
                None,
                peso,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                tam,
                w!("pt-BR"),
            )?;
            fonte.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fonte.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let fim = self.escrita.CreateEllipsisTrimmingSign(&fonte)?;
            fonte.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &fim,
            )?;
            self.fontes.borrow_mut().insert(chave, fonte.clone());
            Ok(fonte)
        }
    }

    pub fn largura(&self, valor: &str, tam: f32) -> f32 {
        if valor.is_empty() {
            return 0.;
        }
        let Ok(fonte) = self.fonte(tam, false, false) else {
            return 0.;
        };
        let texto: Vec<_> = valor.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.escrita.CreateTextLayout(&texto, &fonte, 4096., 36.) else {
                return 0.;
            };
            let mut medidas = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut medidas).is_ok() {
                medidas.width.ceil()
            } else {
                0.
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn texto(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        valor: &str,
        tam: f32,
        negrito: bool,
        cor: u32,
    ) -> f32 {
        if w <= 0. || h <= 0. || valor.is_empty() {
            return 0.;
        }
        let simbolo = valor
            .chars()
            .all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c));
        let Ok(fonte) = self.fonte(tam, negrito, simbolo) else {
            return 0.;
        };
        let texto: Vec<_> = valor.replace(['\r', '\n'], " ").encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.escrita.CreateTextLayout(&texto, &fonte, w, h) else {
                return 0.;
            };
            let mut medidas = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut medidas).is_err() {
                return 0.;
            }
            self.alvo.DrawTextLayout(
                D2D_POINT_2F { x, y },
                &layout,
                self.cor(cor),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            medidas.widthIncludingTrailingWhitespace.min(w)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn simbolo(&self, x: f32, y: f32, w: f32, h: f32, valor: &str, tam: f32, cor: u32) {
        let Ok(fonte) = self.fonte(tam, false, true) else {
            return;
        };
        let texto: Vec<_> = valor.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.escrita.CreateTextLayout(&texto, &fonte, w, h) else {
                return;
            };
            if layout
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)
                .is_ok()
            {
                self.alvo.DrawTextLayout(
                    D2D_POINT_2F { x, y },
                    &layout,
                    self.cor(cor),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }

    pub fn imagem(&self, x: f32, y: f32, lado: f32, pixels: &[u8], origem: u32, redonda: bool) {
        if lado <= 0.
            || origem == 0
            || origem > 16384
            || pixels.len() != (origem * origem * 4) as usize
        {
            return;
        }
        unsafe {
            let Ok(bitmap) = self.alvo.CreateBitmap(
                D2D_SIZE_U {
                    width: origem,
                    height: origem,
                },
                Some(pixels.as_ptr().cast()),
                origem * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: FORMATO,
                    dpiX: 96.,
                    dpiY: 96.,
                },
            ) else {
                return;
            };
            if redonda || lado > 40. {
                let Ok(pincel) = self.alvo.CreateBitmapBrush(&bitmap, None, None) else {
                    return;
                };
                let s = lado / origem as f32;
                pincel.SetTransform(&Matrix3x2 {
                    M11: s,
                    M22: s,
                    M31: x,
                    M32: y,
                    ..Default::default()
                });
                pincel.SetOpacity(self.pincel.GetOpacity());
                if !redonda {
                    self.alvo.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: x,
                                top: y,
                                right: x + lado,
                                bottom: y + lado,
                            },
                            radiusX: 12.,
                            radiusY: 12.,
                        },
                        &pincel,
                    );
                    return;
                }
                let r = lado / 2.;
                self.alvo.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: x + r, y: y + r },
                        radiusX: r,
                        radiusY: r,
                    },
                    &pincel,
                );
            } else {
                let area = D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + lado,
                    bottom: y + lado,
                };
                self.alvo.DrawBitmap(
                    &bitmap,
                    Some(&area),
                    self.pincel.GetOpacity(),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }

    /// Desenha um arco a partir das 12 horas no sentido horário.
    pub fn anel(&self, x: f32, y: f32, raio: f32, fracao: f32, cor: u32) {
        if raio <= 0. || fracao <= 0. || !fracao.is_finite() {
            return;
        }
        unsafe {
            if fracao >= 1. {
                let elipse = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x, y },
                    radiusX: raio,
                    radiusY: raio,
                };
                self.alvo.DrawEllipse(&elipse, self.cor(cor), 2.2, None);
                return;
            }
            let Ok(arco) = self.fabrica.CreatePathGeometry() else {
                return;
            };
            let Ok(traco) = arco.Open() else {
                return;
            };
            let (sen, cos) = (fracao * std::f32::consts::TAU).sin_cos();
            traco.BeginFigure(D2D_POINT_2F { x, y: y - raio }, D2D1_FIGURE_BEGIN_HOLLOW);
            traco.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F {
                    x: x + raio * sen,
                    y: y - raio * cos,
                },
                size: D2D_SIZE_F {
                    width: raio,
                    height: raio,
                },
                rotationAngle: 0.,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if fracao > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            traco.EndFigure(D2D1_FIGURE_END_OPEN);
            if traco.Close().is_ok() {
                self.alvo.DrawGeometry(&arco, self.cor(cor), 2.2, None);
            }
        }
    }
}
