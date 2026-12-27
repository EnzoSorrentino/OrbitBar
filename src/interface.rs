use crate::relogio;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::SystemInformation::GetLocalTime,
};

const BLOCOS: [(i32, i32); 3] = [(0, 338), (352, 655), (669, 1000)];
const MENTA: u32 = 0xCAED76;
const BRANCO: u32 = 0xFDF9F5;
const CINZA: u32 = 0xC5B8AC;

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
            left: self.x(x) - 120,
            right: self.x(x) + 120,
            top: 0,
            bottom: self.h,
        };
        let t: Vec<u16> = valor.encode_utf16().collect();
        SetTextColor(self.dc, cor);
        DrawTextW(
            self.dc,
            t.as_ptr(),
            t.len() as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(self.dc, anterior);
        DeleteObject(fonte);
    }
}

pub unsafe fn pintar(hwnd: HWND) {
    let mut p: PAINTSTRUCT = std::mem::zeroed();
    let destino = BeginPaint(hwnd, &mut p);
    let mut r = std::mem::zeroed::<RECT>();
    GetClientRect(hwnd, &mut r);
    let (w, h) = (r.right, r.bottom);
    // Desenha em memória para evitar piscadas ao mudar o segundo.
    let dc = CreateCompatibleDC(destino);
    let bitmap = CreateCompatibleBitmap(destino, w, h);
    let anterior = SelectObject(dc, bitmap);
    let t = Tela { dc, w, h };
    SetBkMode(dc, TRANSPARENT as i32);
    FillRect(dc, &r, GetStockObject(BLACK_BRUSH));
    for (a, b) in BLOCOS {
        t.caixa(a, b, 0, 0x594B40);
        t.caixa(a + 1, b - 1, 1, 0x211C16);
    }
    t.caixa(9, 51, 8, MENTA);
    t.texto(30, "◎", 26, 0x241D10, false);
    let faixa = crate::midia::PLAYER.with(|p| p.ler());
    let nome = if faixa.titulo.is_empty() {
        "OrbitBar".into()
    } else {
        faixa.titulo.chars().take(8).collect::<String>()
    };
    t.texto(99, &nome, 14, BRANCO, false);
    t.texto(533, "\u{e995}", 12, CINZA, true);
    t.caixa(425, 469, 7, MENTA);
    let mut agora = std::mem::zeroed();
    GetLocalTime(&mut agora);
    let hora = relogio::formatar(agora.wHour, agora.wMinute, agora.wSecond);
    let data = relogio::data(agora.wDayOfWeek, agora.wDay, agora.wMonth);
    t.texto(703, "\u{e787}", 18, MENTA, true);
    t.texto(773, &data, 14, CINZA, false);
    t.texto(886, &hora, 21, BRANCO, false);
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWLP_USERDATA};
    let hover = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as i32;
    for &(x, icone) in crate::acoes::BOTOES {
        let ativo = hover == x;
        if ativo {
            t.caixa(
                x - 19,
                x + 19,
                9,
                if x == 970 { 0x544ACC } else { 0x584637 },
            );
        }
        t.texto(
            x,
            if x == 447 && faixa.tocando {
                "\u{e769}"
            } else {
                icone
            },
            if x == 970 { 13 } else { 19 },
            if x == 447 && !ativo {
                0x211C16
            } else if ativo {
                MENTA
            } else {
                BRANCO
            },
            true,
        );
    }
    BitBlt(destino, 0, 0, w, h, dc, 0, 0, SRCCOPY);
    SelectObject(dc, anterior);
    DeleteObject(bitmap);
    DeleteDC(dc);
    EndPaint(hwnd, &p);
}
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
