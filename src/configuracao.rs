//! Preferências locais. O rascunho só é devolvido ao confirmar.
use crate::{config::Config, render::{self,Tela}, tema};
use std::{cell::RefCell,mem::zeroed,ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*, Graphics::{Dwm::*,Gdi::*}, System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::Dialogs::*,HiDpi::*,WindowsAndMessaging::*}
};

const MAX_APPS:usize=8;
const L:f32=820.;
const H:f32=612.;
#[derive(Clone,Copy,Debug,PartialEq)]
enum Acao{Alternar(usize),Mover(bool,usize,bool),Excluir(usize),Adicionar,Tema(usize),Uso(usize),Salvar,Cancelar}
#[derive(Clone,Copy)]
struct Alvo(f32,f32,f32,f32,Acao);
struct Editor{
    dados:Config,
    alvos:Vec<Alvo>,
    foco:Option<Acao>,
    salvo:bool,
    escala:f32,
    aviso:Option<&'static str>,
}
impl Editor{
    fn localizar(&self,dados:LPARAM)->Option<Acao>{
        let x=dados as i16 as f32/self.escala;
        let y=(dados>>16)as i16 as f32/self.escala;
        self.alvos.iter().find(|&&Alvo(a,b,w,h,_)|x>=a&&x<a+w&&y>=b&&y<b+h).map(|r|r.4)
    }
    fn alterar(&mut self,a:Acao,arquivo:Option<String>){
        use Acao::*;
        self.aviso=None;
        let d=&mut self.dados;
        match a{
            Alternar(i)=>{
                let Some(nome)=d.ordem.get(i)else{return};
                if d.ativos.contains(nome){d.ativos.retain(|n|n!=nome);}else{d.ativos.push(nome.clone());}
            }
            Mover(app,i,sobe)=>{
                let v=if app{&mut d.apps}else{&mut d.ordem};
                let destino=if sobe{i.saturating_sub(1)}else{i+1};
                if i<v.len()&&destino<v.len(){v.swap(i,destino);}
            }
            Excluir(i)=>if i<d.apps.len(){d.apps.remove(i);},
            Adicionar=>if let Some(caminho)=arquivo{
                if !caminho.to_ascii_lowercase().ends_with(".exe"){self.aviso=Some("Escolha um programa .exe.");}
                else if d.apps.iter().any(|p|p.eq_ignore_ascii_case(&caminho)){self.aviso=Some("Este aplicativo já está fixado.");}
                else if d.apps.len()<MAX_APPS{d.apps.push(caminho);}
            },
            Tema(i)=>d.tema=i,
            Uso(i)=>d.uso=i,
            Salvar=>{
                let aparece=d.ativos.iter().any(|m|match m.as_str(){
                    "Apps"=>!d.apps.is_empty(),"Relógio"|"Sistema"=>true,"Uso"=>d.uso<2,_=>false
                });
                if aparece{self.salvo=true;}else{self.aviso=Some("Ative um módulo sempre disponível para acessar o menu.");}
            }
            Cancelar=>{}
        }
    }
}
thread_local!{static EDITOR:RefCell<Option<Editor>>=const{RefCell::new(None)};}
unsafe fn selecionar(hwnd:HWND)->Option<String>{
    let mut arquivo=vec![0u16;32768];
    let mut info:OPENFILENAMEW=zeroed();
    info.lStructSize=std::mem::size_of::<OPENFILENAMEW>()as u32;
    info.hwndOwner=hwnd;
    info.lpstrFile=arquivo.as_mut_ptr();
    info.nMaxFile=arquivo.len() as u32;
    info.lpstrTitle=windows_sys::w!("Escolher aplicativo");
    info.lpstrFilter=windows_sys::w!("Aplicativos (*.exe)\0*.exe\0");
    info.Flags=OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR|OFN_HIDEREADONLY|OFN_DONTADDTORECENT;
    if GetOpenFileNameW(&mut info)==0{return None;}
    String::from_utf16(&arquivo[..arquivo.iter().position(|&v|v==0)?]).ok()
}
