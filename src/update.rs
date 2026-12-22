//! Güncelleme denetimi: GitHub'daki son sürümün numarasına bakar, yenisi varsa
//! haber verir. Kendisi hiçbir şey indirmez; indirme sayfasını kullanıcı açar.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

use crate::engine::shared;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const HOST: PCWSTR = w!("github.com");
const PATH: PCWSTR = w!("/Carl00-mpeek/Hale/releases/latest");
const PAGE: PCWSTR = w!("https://github.com/Carl00-mpeek/Hale/releases/latest");

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Oturum açılırken ağ henüz hazır olmayabilir.
const RETRY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, PartialEq, Debug)]
pub enum Update {
    Checking,
    Current,
    /// Yeni sürümün numarası.
    New(String),
    Failed,
}

/// Açılışta ve günde bir denetler. Yeni sürüm bulununca pencereye `msg` yollar.
pub fn watch(hwnd: HWND, msg: u32) {
    let hwnd = hwnd.0 as usize;
    std::thread::spawn(move || loop {
        let found = check();
        if matches!(found, Update::New(_)) {
            let _ = unsafe { PostMessageW(HWND(hwnd as *mut c_void), msg, WPARAM(0), LPARAM(0)) };
        }
        std::thread::sleep(if found == Update::Failed { RETRY } else { DAY });
    });
}

/// Kullanıcı bastı: yeni sürüm varsa sayfasını açar, yoksa yeniden denetler.
pub fn act() {
    let now = shared().update.clone();
    match now {
        Update::New(_) => unsafe {
            ShellExecuteW(None, w!("open"), PAGE, None, None, SW_SHOWNORMAL);
        },
        Update::Checking => {}
        _ => {
            set(Update::Checking);
            std::thread::spawn(check);
        }
    }
}

/// Bu denetimin sonucu. Bulunmuş yeni sürüm, sonraki denetim başarısız olsa da ekranda kalır.
fn check() -> Update {
    let known = matches!(shared().update, Update::New(_));
    if !known {
        set(Update::Checking);
    }
    let found = match (unsafe { latest() }, parse(VERSION)) {
        (Some(new), Some(own)) if new > own => Update::New(new.map(|n| n.to_string()).join(".")),
        (Some(_), _) => Update::Current,
        _ => Update::Failed,
    };
    if !(known && found == Update::Failed) {
        set(found.clone());
    }
    found
}

fn set(update: Update) {
    let mut s = shared();
    if s.update != update {
        s.update = update;
        s.seq += 1;
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Option<Handle> {
        (!h.is_null()).then_some(Handle(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// `releases/latest` son sürümün sayfasına yönlendirir; numara o adresin sonundadır.
unsafe fn latest() -> Option<[u32; 3]> {
    let session = Handle::new(WinHttpOpen(w!("Hale"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
    WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 10_000).ok()?;
    let host = Handle::new(WinHttpConnect(session.0, HOST, 443, 0))?;
    let req = Handle::new(WinHttpOpenRequest(host.0, w!("HEAD"), PATH, None, None, null(), WINHTTP_FLAG_SECURE))?;
    let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
    WinHttpSetOption(Some(req.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).ok()?;
    WinHttpSendRequest(req.0, None, None, 0, 0, 0).ok()?;
    WinHttpReceiveResponse(req.0, null_mut()).ok()?;

    let mut buf = [0u16; 512];
    let mut bytes = size_of_val(&buf) as u32;
    WinHttpQueryHeaders(req.0, WINHTTP_QUERY_LOCATION, None, Some(buf.as_mut_ptr().cast()), &mut bytes, null_mut())
        .ok()?;
    from_url(&String::from_utf16_lossy(&buf[..bytes as usize / 2]))
}

fn from_url(url: &str) -> Option<[u32; 3]> {
    parse(url.rsplit_once("/releases/tag/v")?.1)
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let url = |v: &str| from_url(&format!("https://github.com/Carl00-mpeek/Hale/releases/tag/{v}"));
        assert_eq!(url("v1.0.3"), Some([1, 0, 3]));
        assert!(url("v1.1.0") > url("v1.0.9"));
        assert!(url("v10.0.0") > url("v9.9.9"));
        for bad in ["1.0.3", "v1.0", "v1.0.3.1", "v1.0.x", "v"] {
            assert_eq!(url(bad), None);
        }
        assert_eq!(from_url("https://github.com/Carl00-mpeek/Hale/releases"), None); // hiç yayın yok
        assert!(parse(VERSION).is_some());
    }
}
