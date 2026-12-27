use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{SystemInformation::*, Threading::GetSystemTimes},
};
thread_local! {
    pub static MEMORIA: Cell<Option<(u64,u64)>>=const{Cell::new(None)};
    static ULTIMO: Cell<Option<(u64,u64)>>=const {Cell::new(None)};
    pub static USO:Cell<(Option<u64>,Option<u32>)>=const {Cell::new((None,None))};
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn percentual((total, ocioso): (u64, u64), (antes, livre): (u64, u64)) -> Option<u64> {
    let delta = total.checked_sub(antes)?;
    let inativo = ocioso.checked_sub(livre)?;
    (delta > 0).then(|| delta.saturating_sub(inativo) * 100 / delta)
}
pub fn atualizar() {
    unsafe {
        let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
        mem.dwLength = std::mem::size_of_val(&mem) as u32;
        let ram = (GlobalMemoryStatusEx(&mut mem) != 0).then_some(mem.dwMemoryLoad);
        MEMORIA.set(ram.map(|_| (mem.ullTotalPhys, mem.ullAvailPhys)));
        let mut a = std::mem::zeroed();
        let mut b = std::mem::zeroed();
        let mut c = std::mem::zeroed();
        let cpu = if GetSystemTimes(&mut a, &mut b, &mut c) != 0 {
            let agora = (ticks(b) + ticks(c), ticks(a));
            ULTIMO
                .with(|u| u.replace(Some(agora)))
                .and_then(|antes| percentual(agora, antes))
        } else {
            None
        };
        USO.set((cpu, ram));
    }
}
#[test]
fn delta_de_cpu() {
    assert_eq!(percentual((300, 130), (100, 80)), Some(75));
    assert_eq!(percentual((1, 1), (1, 1)), None);
}
