//! Hale: ekranın ışığını LED şeride taşıyan küçük uygulama.
//! Bu dosya pencereyi, tepsi simgesini ve Windows olaylarını yönetir.
#![windows_subsystem = "windows"]

mod capture;
mod config;
mod engine;
mod gfx;
mod icon;
mod layout;
mod serial;
mod ui;
mod update;

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use ui::{Action, Ui};

const CLASS: PCWSTR = w!("HaleWindow");
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;
const WM_UPDATE: u32 = WM_APP + 3;
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// Arayüze erişim. Windows bir çağrının içinden yeni mesaj yollarsa atlanır.
fn with_ui<T>(f: impl FnOnce(&mut Ui) -> T) -> Option<T> {
    UI.with(|u| u.try_borrow_mut().ok()?.as_mut().map(f))
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Zaten çalışıyorsa onun penceresini göster.
        let _single = CreateMutexW(None, false, w!("Hale.Single"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(CLASS, None) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(h, WM_SHOW, None, None);
            }
            return Ok(());
        }

        let screens = capture::screens();
        let rects: Vec<_> = screens.iter().map(|s| s.rect).collect();
        let (mut cfg, placed) = config::Config::load(&rects, capture::size_mm);
        // Eski kayıtta yalnızca ekranın sırası var; kimliği eklenir.
        if let Some(s) = screens.get(cfg.monitor).filter(|s| cfg.monitor_id.is_empty() && !s.id.is_empty()) {
            cfg.monitor_id.clone_from(&s.id);
            cfg.save();
        }
        engine::init(cfg.clone());

        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            hIcon: make_icon(32)?,
            hIconSm: make_icon(16)?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        });

        let dpi = GetDpiForSystem() as f32;
        let (pw, ph) = pixel_size(dpi);
        let x = (GetSystemMetrics(SM_CXSCREEN) - pw as i32) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - ph as i32) / 2;
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            CLASS,
            w!("Hale"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            pw as i32,
            ph as i32,
            None,
            None,
            inst,
            None,
        )?;

        UI.with(|u| *u.borrow_mut() = Some(Ui::new(hwnd, cfg, (pw, ph, dpi), autostart_enabled(), !placed)));
        tray(hwnd, NIM_ADD);
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );

        update::watch(hwnd, WM_UPDATE);
        let motor = std::thread::spawn(engine::run);
        if !std::env::args().any(|a| a == "--tray") {
            show(hwnd);
        }

        let mut msg = MSG::default();
        'app: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'app;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                let _ = WaitMessage(); // gizliyken arayüz hiç işlemci harcamaz
            } else if !with_ui(Ui::frame).unwrap_or(false) {
                MsgWaitForMultipleObjects(None, false, 8, QS_ALLINPUT);
            }
        }
        engine::shared().quit = true;
        let _ = motor.join();
        Ok(())
    }
}

fn pixel_size(dpi: f32) -> (u32, u32) {
    let s = dpi / 96.0;
    ((ui::W * s).round() as u32, (ui::H * s).round() as u32)
}

unsafe fn show(hwnd: HWND) {
    let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
    let _ = SetForegroundWindow(hwnd);
    with_ui(Ui::invalidate);
}

unsafe fn make_icon(n: i32) -> Result<HICON> {
    let px = icon::pixels(n as usize);
    let mask = vec![0u8; (n * n) as usize];
    CreateIcon(None, n, n, 1, 32, mask.as_ptr(), px.as_ptr())
}

unsafe fn tray(hwnd: HWND, op: NOTIFY_ICON_MESSAGE) {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        ..Default::default()
    };
    if op == NIM_ADD {
        d.hIcon = make_icon(GetSystemMetrics(SM_CXSMICON)).unwrap_or_default();
    }
    for (to, c) in d.szTip.iter_mut().zip("Hale".encode_utf16()) {
        *to = c;
    }
    let _ = Shell_NotifyIconW(op, &d);
    if op == NIM_ADD {
        let _ = DestroyIcon(d.hIcon);
    }
}

/// Tepside bir kerelik haber; üzerine tıklanınca `NIN_BALLOONUSERCLICK` gelir.
unsafe fn announce(hwnd: HWND, version: &str) {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_RESPECT_QUIET_TIME,
        ..Default::default()
    };
    let title = format!("Hale {version} çıktı");
    for (to, c) in d.szInfoTitle.iter_mut().zip(title.encode_utf16()) {
        *to = c;
    }
    for (to, c) in d.szInfo.iter_mut().zip("İndirme sayfasını açmak için tıkla.".encode_utf16()) {
        *to = c;
    }
    let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
}

unsafe fn tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let on = with_ui(|u| u.cfg.on).unwrap_or(true);
    let new = engine::shared().update.clone();
    if let update::Update::New(v) = new {
        let _ = AppendMenuW(menu, MF_STRING, 4, &HSTRING::from(format!("Hale {v} çıktı, indir")));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    }
    let _ = AppendMenuW(menu, MF_STRING, 1, w!("Hale'yi göster"));
    let _ = AppendMenuW(menu, MF_STRING, 2, if on { w!("Işıkları kapat") } else { w!("Işıkları aç") });
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, 3, w!("Çıkış"));
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(hwnd);
    let pick = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
    match pick.0 {
        1 => show(hwnd),
        2 => {
            with_ui(Ui::toggle_power);
        }
        3 => {
            let _ = DestroyWindow(hwnd);
        }
        4 => update::act(),
        _ => {}
    }
}

fn autostart_enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Hale"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

fn set_autostart(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let cmd = HSTRING::from(format!("\"{}\" --tray", exe.display()));
            let bytes = (cmd.len() as u32 + 1) * 2;
            let data = cmd.as_ptr() as *const c_void;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Hale"), REG_SZ.0, Some(data), bytes);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Hale"));
        }
    }
}

unsafe fn run(hwnd: HWND, action: Option<Action>) {
    match action {
        Some(Action::Hide) => {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        Some(Action::Autostart(on)) => set_autostart(on),
        Some(Action::Update) => update::act(),
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let raw = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    let dip = |p: POINT| (p.x as f32 / scale, p.y as f32 / scale);
    let client = |mut p: POINT| {
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p);
        dip(p)
    };

    match msg {
        WM_NCHITTEST => {
            let (x, y) = client(raw);
            let drag = y < ui::HEADER && x < ui::BUTTONS_X;
            return LRESULT(if drag { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_LBUTTONDOWN => {
            SetCapture(hwnd);
            run(hwnd, with_ui(|u| u.mouse_down(dip(raw))));
        }
        WM_LBUTTONUP => {
            let action = with_ui(|u| u.mouse_up(dip(raw)));
            let _ = ReleaseCapture();
            run(hwnd, action);
        }
        WM_CAPTURECHANGED => {
            // Alt+Tab vb. yakalamayı kestiyse basılı kalmasın.
            run(hwnd, with_ui(|u| u.mouse_up((-1.0, -1.0))));
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
            with_ui(|u| u.mouse_move(dip(raw)));
        }
        WM_MOUSELEAVE => {
            with_ui(Ui::mouse_leave);
        }
        WM_MOUSEWHEEL => {
            let notches = (wp.0 >> 16) as i16 as f32 / 120.0;
            with_ui(|u| u.wheel(client(raw), notches));
        }
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_ESCAPE => {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            VK_SPACE if lp.0 & (1 << 30) == 0 => {
                with_ui(Ui::toggle_power);
            }
            _ => {}
        },
        // Pencere görünmüyorken şeritte yerleşim renkleri kalmasın.
        WM_SHOWWINDOW if wp.0 == 0 => {
            with_ui(Ui::hidden);
        }
        WM_SIZE if wp.0 as u32 == SIZE_MINIMIZED => {
            with_ui(Ui::hidden);
        }
        // Pencere sürüklenirken Windows kendi döngüsünü çalıştırır; çizimi zamanlayıcı sürdürür.
        WM_ENTERSIZEMOVE => {
            SetTimer(hwnd, 1, 10, None);
        }
        WM_EXITSIZEMOVE => {
            let _ = KillTimer(hwnd, 1);
        }
        WM_TIMER => {
            with_ui(Ui::frame);
        }
        WM_DPICHANGED => {
            let dpi = (wp.0 & 0xFFFF) as f32;
            let (w, h) = pixel_size(dpi);
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, w as i32, h as i32, SWP_NOZORDER | SWP_NOACTIVATE);
            with_ui(|u| u.resize((w, h, dpi)));
        }
        // Kurulum ve kaldırma wParam = 1 ile tamamen kapattırır (tools\setup.iss).
        WM_CLOSE if wp.0 == 1 => {
            let _ = DestroyWindow(hwnd);
        }
        WM_CLOSE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        WM_SHOW => show(hwnd),
        WM_UPDATE => {
            if let Some(v) = with_ui(Ui::news).flatten() {
                announce(hwnd, &v);
            }
        }
        WM_TRAY => match lp.0 as u32 {
            WM_LBUTTONUP => {
                if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    show(hwnd);
                }
            }
            WM_RBUTTONUP => tray_menu(hwnd),
            NIN_BALLOONUSERCLICK => update::act(),
            _ => {}
        },
        WM_WTSSESSION_CHANGE => match wp.0 as u32 {
            WTS_SESSION_LOCK => engine::shared().locked = true,
            WTS_SESSION_UNLOCK => engine::shared().locked = false,
            _ => {}
        },
        WM_POWERBROADCAST => {
            match wp.0 as u32 {
                PBT_APMSUSPEND => {
                    engine::shared().asleep = true;
                    std::thread::sleep(std::time::Duration::from_millis(600)); // sönmesine vakit tanı
                }
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => engine::shared().asleep = false,
                PBT_POWERSETTINGCHANGE if lp.0 != 0 => {
                    let s = &*(lp.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        engine::shared().screen_off = s.Data[0] == 0;
                    }
                }
                _ => {}
            }
            return LRESULT(1);
        }
        WM_ENDSESSION if wp.0 != 0 => {
            engine::shared().quit = true;
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        WM_DESTROY => {
            tray(hwnd, NIM_DELETE);
            PostQuitMessage(0);
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => tray(hwnd, NIM_ADD),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}
