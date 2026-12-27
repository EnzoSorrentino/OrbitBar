use crate::relogio;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::SystemInformation::GetLocalTime,
};

const BLOCOS: [(i32, i32); 3] = [(0, 260), (271, 705), (716, 1000)];

pub unsafe fn recortar(hwnd: HWND, w: i32, h: i32) {
    let total = CreateRectRgn(0, 0, 0, 0);
    for (a, b) in BLOCOS {
        let parte = CreateRoundRectRgn(a * w / 1000, 0, b * w / 1000 + 1, h + 1, h, h);
        CombineRgn(total, total, parte, RGN_OR);
        DeleteObject(parte);
    }
    if SetWindowRgn(hwnd, total, 0) == 0 {
        DeleteObject(total);
    }
}

struct Tela {
    dc: HDC,
    w: i32,
    h: i32,
}
impl Tela {
    fn x(&self, x: i32) -> i32 {
        x * self.w / 1000
    }
    unsafe fn caixa(&self, a: i32, b: i32, top: i32, cor: u32) {
        let pincel = CreateSolidBrush(cor);
        let antigo = SelectObject(self.dc, pincel);
        let caneta = SelectObject(self.dc, GetStockObject(NULL_PEN));
        let d = self.h - 2 * top;
        RoundRect(
            self.dc,
            self.x(a),
            top,
            self.x(b) + 1,
            self.h - top + 1,
            d,
            d,
        );
        SelectObject(self.dc, caneta);
        SelectObject(self.dc, antigo);
        DeleteObject(pincel);
    }
    unsafe fn texto(&self, x: i32, valor: &str, tam: i32, cor: u32, icone: bool) {
        self.linha(x - 100, x + 100, 0, valor, tam, cor, icone, false);
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn linha(
        &self,
        a: i32,
        b: i32,
        y: i32,
        valor: &str,
        tam: i32,
        cor: u32,
        icone: bool,
        esquerda: bool,
    ) {
        let familia = if icone {
            windows_sys::w!("Segoe MDL2 Assets")
        } else {
            windows_sys::w!("Segoe UI")
        };
        let fonte = CreateFontW(
            -(tam * self.w.min(1100) / 1000).max(9),
            0,
            0,
            0,
            if icone { 400 } else { 600 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            familia,
        );
        let anterior = SelectObject(self.dc, fonte);
        let mut area = RECT {
            left: self.x(a),
            right: self.x(b),
            top: y,
            bottom: self.h + y,
        };
        let t: Vec<u16> = valor.encode_utf16().collect();

        let flags = (if esquerda {
            DT_LEFT | DT_END_ELLIPSIS
        } else {
            DT_CENTER
        }) | DT_VCENTER
            | DT_SINGLELINE
            | DT_NOPREFIX;
        // Mantém o texto legível quando a janela atrás da barra é clara.
        if TRANSPARENTE.get() && (!icone || (a + b) / 2 != 546) && (a + b) / 2 != 30 {
            SetTextColor(self.dc, 0x110d0a);
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let mut sombra = area;
                OffsetRect(&mut sombra, dx, dy);
                DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut sombra, flags);
            }
        }
        SetTextColor(self.dc, cor);
        DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut area, flags);
        SelectObject(self.dc, anterior);
        DeleteObject(fonte);
    }
}

thread_local! {pub static TRANSPARENTE: std::cell::Cell<bool> = const {std::cell::Cell::new(true)};}

// GDI grava BGR. A composição do Windows exige alfa pré-multiplicado.
const CHAVE: u32 = 0x010203;
fn compor(pixels: &mut [u32]) {
    for pixel in pixels {
        // Alfa mínimo mantém a área clicável mesmo entre os traços dos ícones.
        *pixel = if *pixel == CHAVE {
            0x01000000
        } else {
            *pixel | 0xff000000
        };
    }
}
#[test]
fn fundo_invisivel_e_conteudo_opaco() {
    let mut linha = [CHAVE, 0, 0x123456, 0xff010203];
    compor(&mut linha);
    assert_eq!(linha, [0x01000000, 0xff000000, 0xff123456, 0xff010203]);
}
pub unsafe fn pintar(hwnd: HWND) {
    let mut p: PAINTSTRUCT = std::mem::zeroed();
    let destino = BeginPaint(hwnd, &mut p);
    let mut r = std::mem::zeroed::<RECT>();
    GetClientRect(hwnd, &mut r);
    let (w, h) = (r.right, r.bottom);
    // Desenha em memória para evitar piscadas ao mudar o segundo.
    let dc = CreateCompatibleDC(destino);
    let transparente = TRANSPARENTE.get();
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
    let tema = crate::tema::ATUAL.get();
    let t = Tela { dc, w, h };
    SetBkMode(dc, TRANSPARENT as i32);
    if transparente {
        std::slice::from_raw_parts_mut(bits.cast::<u32>(), w as usize * h as usize).fill(CHAVE);
    } else {
        FillRect(dc, &r, GetStockObject(BLACK_BRUSH));
        for (a, b) in BLOCOS {
            t.caixa(a, b, 0, 0x594B40);
            t.caixa(a + 1, b - 1, 1, tema.fundo);
        }
    }
    t.caixa(9, 51, 8, tema.destaque);
    t.texto(30, "◎", 26, 0x241D10, false);
    let faixa = crate::midia::PLAYER.with(|p| p.ler());

    let (nome, artista) = if faixa.titulo.is_empty() {
        ("Sem reprodução", "Controles de mídia")
    } else {
        (faixa.titulo.as_str(), faixa.artista.as_str())
    };
    if let Some(pixels) = faixa.capa.as_ref().filter(|p| p.len() == 48 * 48 * 4) {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 48;
        info.bmiHeader.biHeight = -48;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let lado = t.x(38).min(h - 8);
        let nivel = SaveDC(dc);
        let x = t.x(306) - lado / 2;
        let y = (h - lado) / 2;
        let recorte = CreateRoundRectRgn(x, y, x + lado + 1, y + lado + 1, 12, 12);
        SelectClipRgn(dc, recorte);
        StretchDIBits(
            dc,
            x,
            y,
            lado,
            lado,
            0,
            0,
            48,
            48,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        RestoreDC(dc, nivel);
        DeleteObject(recorte);
    } else {
        t.texto(306, "\u{e8d6}", 21, tema.destaque, true);
    }
    t.linha(335, 476, -9, nome, 15, tema.texto, false, true);
    t.linha(335, 476, 10, artista, 12, tema.suave, false, true);
    t.caixa(526, 566, 9, tema.destaque);
    let mut agora = std::mem::zeroed();
    GetLocalTime(&mut agora);
    let (cpu, ram) = crate::uso::USO.get();
    for (y, nome, valor) in [(-9, "CPU", cpu), (10, "RAM", ram.map(u64::from))] {
        t.linha(731, 772, y, nome, 12, tema.suave, false, false);
        let valor = valor.map_or_else(|| "—".into(), |p| format!("{p}%"));
        t.linha(774, 824, y, &valor, 14, tema.texto, false, false);
    }
    let hora = relogio::formatar(agora.wHour, agora.wMinute, agora.wSecond);
    let data = relogio::data(agora.wDayOfWeek, agora.wDay, agora.wMonth);

    t.linha(830, 949, -9, &hora, 19, tema.texto, false, false);
    t.linha(830, 949, 11, &data, 12, tema.destaque, false, false);
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWLP_USERDATA};
    let hover = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
    for (i, &(x, icone)) in crate::acoes::BOTOES.iter().enumerate() {
        let nivel = crate::animacao::nivel(i);
        let ativo = hover == x;
        if nivel > 0 {
            t.caixa(
                x - 19,
                x + 19,
                12 - 3 * nivel / 100,
                crate::animacao::misturar(
                    if x == 546 { tema.destaque } else { tema.fundo },
                    if x == 970 { 0x544ACC } else { 0x584637 },
                    nivel,
                ),
            );
        }
        let imagem = crate::icones::obter(x);
        if !imagem.is_null() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL};
            let lado = t.x(26 + 5 * nivel / 100).min(h - 6);
            if DrawIconEx(
                dc,
                t.x(x) - lado / 2,
                (h - lado) / 2,
                imagem,
                lado,
                lado,
                0,
                std::ptr::null_mut(),
                DI_NORMAL,
            ) != 0
            {
                continue;
            }
        }
        t.texto(
            x,
            if x == 546 && faixa.tocando {
                "\u{e769}"
            } else {
                icone
            },
            if x == 970 { 13 } else { 19 } + nivel * 3 / 100,
            if x == 546 && !ativo {
                tema.fundo
            } else if ativo {
                tema.destaque
            } else {
                tema.texto
            },
            true,
        );
    }
    if transparente {
        use windows_sys::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};
        GdiFlush();
        compor(std::slice::from_raw_parts_mut(
            bits.cast::<u32>(),
            w as usize * h as usize,
        ));
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            std::ptr::null_mut(),
            std::ptr::null(),
            &SIZE { cx: w, cy: h },
            dc,
            &POINT { x: 0, y: 0 },
            0,
            &blend,
            ULW_ALPHA,
        );
    } else {
        BitBlt(destino, 0, 0, w, h, dc, 0, 0, SRCCOPY);
    }
    SelectObject(dc, anterior);
    DeleteObject(bitmap);
    DeleteDC(dc);
    EndPaint(hwnd, &p);
}
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
