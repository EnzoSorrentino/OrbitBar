use std::{os::windows::ffi::OsStrExt, ptr::null_mut, sync::Arc};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
};

const LADO: i32 = 32;
const BYTES: usize = (LADO * LADO * 4) as usize;
type Imagem = Option<Arc<[u8]>>;
thread_local! {
    static ICONES:std::cell::RefCell<Vec<(String,Imagem)>>=const{std::cell::RefCell::new(Vec::new())};
}

/// Cada entrada acompanha o caminho do executável, inclusive após reordenação.
pub fn pixels(indice: usize) -> Imagem {
    let cfg = crate::config::atual();
    let nome = cfg.apps.get(indice)?;
    ICONES.with(|cache| {
        let mut lista = cache.borrow_mut();
        lista.truncate(cfg.apps.len());
        if let Some((anterior, imagem)) = lista.get(indice) {
            if anterior == nome {
                return imagem.clone();
            }
        }
        let imagem = extrair(nome);
        if lista.len() <= indice {
            lista.resize_with(indice + 1, Default::default);
        }
        lista[indice] = (nome.clone(), imagem.clone());
        imagem
    })
}
pub fn extrair(nome: &str) -> Imagem {
    let caminho = std::path::Path::new(nome);
    if !caminho.is_absolute() {
        return None;
    }
    let wide: Vec<u16> = caminho.as_os_str().encode_wide().chain([0]).collect();
    let mut icone = null_mut();
    unsafe {
        ExtractIconExW(wide.as_ptr(), 0, &mut icone, null_mut(), 1);
        if icone.is_null() {
            return None;
        }
        let resultado = rasterizar(icone);
        DestroyIcon(icone);
        resultado
    }
}

// O fundo preto já fornece os canais de cor pré-multiplicados. A diferença
// para o branco recupera a transparência inclusive em ícones com máscara.
fn compor(preto: &mut [u8], branco: &[u8]) {
    for (p, b) in preto.chunks_exact_mut(4).zip(branco.chunks_exact(4)) {
        let alfa = 255 - b[1].saturating_sub(p[1]);
        for canal in &mut p[..3] {
            *canal = (*canal).min(alfa);
        }
        p[3] = alfa;
    }
}

unsafe fn rasterizar(icone: HICON) -> Option<Arc<[u8]>> {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = LADO;
    info.bmiHeader.biHeight = -LADO;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let mapa = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if mapa.is_null() {
        DeleteDC(dc);
        return None;
    }

    let anterior = SelectObject(dc, mapa);
    let mut preto = [0u8; BYTES];
    let mut branco = [0u8; BYTES];
    let desenhar = |fundo: u8, saida: &mut [u8; BYTES]| {
        std::ptr::write_bytes(bits.cast::<u8>(), fundo, BYTES);
        let ok = DrawIconEx(dc, 0, 0, icone, LADO, LADO, 0, null_mut(), DI_NORMAL);
        if GdiFlush() == 0 || ok == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(bits.cast::<u8>(), saida.as_mut_ptr(), BYTES);
        true
    };
    let ok = !anterior.is_null()
        && !bits.is_null()
        && desenhar(0, &mut preto)
        && desenhar(255, &mut branco);
    if !anterior.is_null() {
        SelectObject(dc, anterior);
    }
    DeleteObject(mapa);
    DeleteDC(dc);
    if !ok {
        return None;
    }
    compor(&mut preto, &branco);
    Some(Arc::from(preto.as_slice()))
}

#[test]
fn recupera_alfa_de_icone() {
    let mut preto = [0, 0, 0, 0, 20, 40, 90, 0, 80, 0, 255, 0];
    let branco = [255, 255, 255, 0, 147, 167, 217, 0, 80, 0, 255, 0];
    compor(&mut preto, &branco);
    assert_eq!(preto, [0, 0, 0, 0, 20, 40, 90, 128, 80, 0, 255, 255]);
}
