use windows_sys::Win32::{Foundation::*,Graphics::Gdi::InvalidateRect,UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*}};
use std::{ptr::null_mut,process::Command};

pub const BOTOES:&[(i32,&str)]=&[
 (165,"\u{e8b7}"),(210,"\u{e70f}"),(255,"\u{e8ef}"),(300,"\u{e8a5}"),
 (970,"\u{e711}")];

fn alvo(x:i32)->i32{
    BOTOES.iter().find(|(centro,_)|(x-centro).abs()<=20).map_or(0,|b|b.0)
}
pub unsafe fn mouse(hwnd:HWND,msg:u32,dados:LPARAM){
    let mut area=std::mem::zeroed::<RECT>();
    GetClientRect(hwnd,&mut area);
    let x=(dados as i16 as i32)*1000/area.right.max(1);
    let id=if msg==0x02a3 {0}else{alvo(x)};
    if msg==WM_LBUTTONUP{
        let app=match id{
            165=>"explorer.exe",210=>"notepad.exe",255=>"calc.exe",300=>"mspaint.exe",
            970=>{DestroyWindow(hwnd);return;},
            _=>return,
        };
        if Command::new(app).spawn().is_err(){
            MessageBoxW(hwnd,windows_sys::w!("Aplicativo indisponível"),windows_sys::w!("OrbitBar"),MB_ICONWARNING);
        }
        return;
    }
    if id!=0{SetCursor(LoadCursorW(null_mut(),IDC_HAND));}
    if GetWindowLongPtrW(hwnd,GWLP_USERDATA)!=id as isize{
        SetWindowLongPtrW(hwnd,GWLP_USERDATA,id as isize);
        InvalidateRect(hwnd,null_mut(),0);
        if id!=0{
            let mut evento=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>() as u32,dwFlags:TME_LEAVE,hwndTrack:hwnd,dwHoverTime:0};
            TrackMouseEvent(&mut evento);
        }
    }
}

#[test]
fn cliques(){
    assert_eq!(alvo(165),165);
    assert_eq!(alvo(345),0);
    assert_eq!(alvo(970),970);
}
