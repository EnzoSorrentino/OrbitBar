pub fn compacto(hora: u16, minuto: u16, semana: u16, dia: u16) -> (String, String) {
    let dias = ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];
    (
        format!("{hora:02}:{minuto:02}"),
        format!("{} {dia:02}", dias[semana as usize]),
    )
}
#[test]
fn abrevia_data() {
    assert_eq!(compacto(9, 3, 6, 1), ("09:03".into(), "sáb. 01".into()));
}
use crate::{notificacoes, render::Tela};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::{HWND, SYSTEMTIME},
    Graphics::Gdi::InvalidateRect,
    System::SystemInformation::GetLocalTime,
};
thread_local! {
    static DESLOCAMENTO:Cell<i32>=const{Cell::new(0)};
    static PAGINA:Cell<usize>=const{Cell::new(0)};
}
pub fn iniciar() {
    DESLOCAMENTO.set(0);
    PAGINA.set(0);
}
const MESES: [&str; 12] = [
    "Janeiro",
    "Fevereiro",
    "Março",
    "Abril",
    "Maio",
    "Junho",
    "Julho",
    "Agosto",
    "Setembro",
    "Outubro",
    "Novembro",
    "Dezembro",
];
fn calendario(ano: i32, mes: i32, delta: i32) -> (i32, usize, i32, i32) {
    let indice = ano * 12 + mes - 1 + delta;
    let a = indice.div_euclid(12);
    let m = indice.rem_euclid(12) as usize;
    let bissexto = a % 4 == 0 && (a % 100 != 0 || a % 400 == 0);
    let dias = [
        31,
        if bissexto { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][m];
    let anterior = a - 1;
    let ate_janeiro = 365 * anterior + anterior / 4 - anterior / 100 + anterior / 400;
    let no_ano =
        [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][m] + i32::from(m > 1 && bissexto);
    (a, m, dias, (ate_janeiro + no_ano + 1).rem_euclid(7))
}
pub fn desenhar(t: &Tela, acento: u32) {
    let mut hoje: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut hoje);
    }
    let (ano, mes, dias, inicio) =
        calendario(hoje.wYear.into(), hoje.wMonth.into(), DESLOCAMENTO.get());
    let branco = 0xfffafafa;
    let cinza = 0xffaaaab2;
    t.texto(
        20.,
        10.,
        186.,
        30.,
        &format!("{} {ano}", MESES[mes]),
        16.,
        true,
        branco,
    );
    t.texto(208., 10., 42., 30., "Hoje", 12., true, acento);
    t.simbolo(250., 10., 34., 30., "\u{e76b}", 12., branco);
    t.simbolo(292., 10., 34., 30., "\u{e76c}", 12., branco);
    let centro = |col: i32| 40. + 44. * col as f32;
    for (i, d) in ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"]
        .iter()
        .enumerate()
    {
        t.texto(
            centro(i as i32) - t.largura(d, 11.) / 2.,
            42.,
            39.,
            20.,
            d,
            11.,
            false,
            cinza,
        );
    }
    let msgs = notificacoes::hoje();
    let passo = if msgs.is_empty() { 32. } else { 23. };
    for dia in 1..=dias {
        let cel = inicio + dia - 1;
        let x = centro(cel % 7);
        let y = 64. + (cel / 7) as f32 * passo;
        let atual = DESLOCAMENTO.get() == 0 && dia == i32::from(hoje.wDay);
        if atual {
            t.caixa(x - 11., y, 22., 22., 11., 0xff1476cc);
        }
        let texto = dia.to_string();
        t.texto(
            x - t.largura(&texto, 12.) / 2.,
            y,
            31.,
            22.,
            &texto,
            12.,
            atual,
            branco,
        );
    }
    if !msgs.is_empty() {
        let pag = PAGINA.get().min((msgs.len() - 1) / 2);
        PAGINA.set(pag);
        t.caixa(20., 204., 304., 1., 0., 0xff343438);
        t.texto(
            20.,
            207.,
            228.,
            18.,
            &format!(
                "Hoje · {} {}",
                msgs.len(),
                if msgs.len() == 1 {
                    "notificação"
                } else {
                    "notificações"
                }
            ),
            11.,
            true,
            acento,
        );
        if pag > 0 {
            t.simbolo(253., 205., 32., 22., "\u{e76b}", 10., branco);
        }
        if (pag + 1) * 2 < msgs.len() {
            t.simbolo(294., 205., 32., 22., "\u{e76c}", 10., branco);
        }
        for (i, m) in msgs.iter().skip(pag * 2).take(2).enumerate() {
            t.texto(20., 225. + i as f32 * 17., 304., 17., m, 11., false, branco);
        }
    }
    t.caixa(151., 264., 42., 4., 2., 0xff727278);
}
pub unsafe fn clicar(hwnd: HWND, x: f32, y: f32) {
    if y < 43. && x >= 201. {
        let delta = match x {
            x if x < 248. => 0,
            x if x < 289. => DESLOCAMENTO.get() - 1,
            _ => DESLOCAMENTO.get() + 1,
        };
        DESLOCAMENTO.set(delta.clamp(-1200, 1200));
    } else if (205.0..227.).contains(&y) && x >= 250. && !notificacoes::hoje().is_empty() {
        PAGINA.set(if x < 289. {
            PAGINA.get().saturating_sub(1)
        } else {
            PAGINA.get() + 1
        });
    } else {
        crate::painel::mudar(hwnd, false);
    }
    InvalidateRect(hwnd, std::ptr::null(), 0);
}
#[test]
fn virada_ano_bissextos_e_semanas() {
    assert_eq!(calendario(2024, 1, 1), (2024, 1, 29, 4));
    assert_eq!(calendario(2026, 12, 1), (2027, 0, 31, 5));
    assert_eq!(calendario(2027, 1, -1), (2026, 11, 31, 2));
    assert_eq!(calendario(2100, 2, 0).2, 28);
    assert_eq!(calendario(2000, 2, 0).2, 29);
}
