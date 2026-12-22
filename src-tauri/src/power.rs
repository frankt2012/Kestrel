//! Sleep, display, and session-lock hooks for the memory governor.
//!
//! macOS uses NSWorkspace notifications. Windows will use the native
//! power/session notifications; the non-macOS build currently keeps the same
//! public entry point with no-op behavior during the initial porting scaffold.

#[cfg(target_os = "macos")]
mod platform {
    use crate::governor::{self, PowerEvent};
    use block2::RcBlock;
    use objc2_app_kit::{
        NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
        NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
        NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    use std::ptr::NonNull;
    use tauri::AppHandle;

    /// Observes macOS sleep, display sleep, wake, and fast-user-switch events.
    pub fn install(app: AppHandle) {
        unsafe {
            let center = NSNotificationCenter::defaultCenter();
            for (name, event) in [
                (NSWorkspaceWillSleepNotification, PowerEvent::WillSleep),
                (NSWorkspaceDidWakeNotification, PowerEvent::DidWake),
                (
                    NSWorkspaceScreensDidSleepNotification,
                    PowerEvent::ScreensSleep,
                ),
                (
                    NSWorkspaceScreensDidWakeNotification,
                    PowerEvent::ScreensWake,
                ),
                (
                    NSWorkspaceSessionDidResignActiveNotification,
                    PowerEvent::SessionResign,
                ),
                (
                    NSWorkspaceSessionDidBecomeActiveNotification,
                    PowerEvent::SessionActive,
                ),
            ] {
                let app = app.clone();
                let block = RcBlock::new(move |_note: NonNull<NSNotification>| {
                    governor::handle_power_event(&app, event);
                });
                let token = center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    None,
                    None,
                    &block,
                );
                // The notification center retains the observer/block for the app
                // lifetime; no removal is needed.
                std::mem::forget(token);
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use crate::governor::{self, PowerEvent};
    use std::sync::mpsc::{self, Sender};
    use std::sync::OnceLock;
    use tauri::AppHandle;
    use windows::core::w;
    use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::{RegisterPowerSettingNotification, POWERBROADCAST_SETTING};
    use windows::Win32::System::RemoteDesktop::{
        WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
    };
    use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, HWND_MESSAGE, MSG, PBT_APMRESUMEAUTOMATIC,
        PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST,
        WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT,
        WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };

    static POWER_TX: OnceLock<Sender<PowerEvent>> = OnceLock::new();

    fn debug_log(line: &str) {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("C:\\Users\\Public\\KestrelTest\\power.log")
        {
            let _ = writeln!(file, "{line}");
        }
    }

    /// Observes Windows suspend/resume, display power, and session lock/unlock
    /// notifications on a dedicated message-only window. Governor work runs on
    /// a worker thread so WebView2 activation never happens on the UI thread.
    pub fn install(app: AppHandle) {
        let (tx, rx) = mpsc::channel::<PowerEvent>();
        if POWER_TX.set(tx).is_err() {
            return;
        }
        std::thread::Builder::new()
            .name("kestrel-power".into())
            .spawn(move || {
                for event in rx {
                    governor::handle_power_event(&app, event);
                }
            })
            .ok();

        std::thread::Builder::new()
            .name("kestrel-power-sink".into())
            .spawn(|| unsafe {
                let module = GetModuleHandleW(None).ok();
                let hinstance = module.map(|module| HINSTANCE(module.0)).unwrap_or_default();
                let class = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: hinstance,
                    lpszClassName: w!("KestrelPowerSink"),
                    ..Default::default()
                };
                let atom = RegisterClassW(&class);
                debug_log(&format!("register class atom={atom}"));
                let hwnd = match CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("KestrelPowerSink"),
                    w!("KestrelPowerSink"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    Some(hinstance),
                    None,
                ) {
                    Ok(hwnd) => hwnd,
                    Err(error) => {
                        debug_log(&format!("create window failed: {error}"));
                        eprintln!("kestrel: could not create power event window: {error}");
                        return;
                    }
                };
                debug_log(&format!("window hwnd={:?}", hwnd.0));

                match WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
                    Ok(()) => debug_log("session notification registered"),
                    Err(error) => {
                        debug_log(&format!("session notification failed: {error}"));
                        eprintln!("kestrel: could not register session notifications: {error}");
                    }
                }
                let display = RegisterPowerSettingNotification(
                    HANDLE(hwnd.0),
                    &GUID_CONSOLE_DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                );
                match display {
                    Ok(_) => debug_log("display power notification registered"),
                    Err(error) => {
                        debug_log(&format!("display power notification failed: {error}"));
                        eprintln!(
                            "kestrel: could not register display power notifications: {error}"
                        );
                    }
                }

                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            })
            .ok();
    }

    fn dispatch(event: PowerEvent) {
        if let Some(tx) = POWER_TX.get() {
            let _ = tx.send(event);
        }
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_POWERBROADCAST => {
                let event = wparam.0 as u32;
                if event == PBT_APMSUSPEND {
                    dispatch(PowerEvent::WillSleep);
                } else if event == PBT_APMRESUMEAUTOMATIC {
                    dispatch(PowerEvent::DidWake);
                } else if event == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
                    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                    if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && setting.DataLength >= 1
                    {
                        // 0 = display off, 1 = display on, 2 = dimmed.
                        if setting.Data[0] == 0 {
                            dispatch(PowerEvent::ScreensSleep);
                        } else {
                            dispatch(PowerEvent::ScreensWake);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_WTSSESSION_CHANGE => {
                match wparam.0 as u32 {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT => {
                        dispatch(PowerEvent::SessionResign);
                    }
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT => {
                        dispatch(PowerEvent::SessionActive);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use tauri::AppHandle;

    pub fn install(_app: AppHandle) {}
}

pub use platform::install;
