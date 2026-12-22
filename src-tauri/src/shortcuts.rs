//! Keyboard shortcut handling for Windows.
//!
//! Muda menu accelerators are not translated by Tao's Windows message loop, and
//! WebView2 child views otherwise consume keyboard shortcuts. Instead of a
//! global low-level keyboard hook (which also triggers Defender heuristics), we
//! listen to WebView2's per-controller `AcceleratorKeyPressed` event on every
//! service view and the main shell. Keys only fire while that WebView owns
//! focus, and handled shortcuts are marked Handled so pages never see them.

use crate::{commands, menu, MAIN_WEBVIEW};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Webview};
use webview2_com::AcceleratorKeyPressedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_B, VK_CONTROL, VK_D, VK_H, VK_K, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_N, VK_OEM_4, VK_OEM_6, VK_Q, VK_R, VK_RCONTROL, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_W,
};

const MOD_CTRL: u8 = 1;
const MOD_SHIFT: u8 = 2;
const MOD_ALT: u8 = 4;
const MOD_WIN: u8 = 8;

/// WebView2's accelerator event is also how synthetic key injection (for
/// example `WScript.Shell.SendKeys`) reaches us. Those events do not always
/// update the system async key state, so track modifier down/up events
/// ourselves and OR them with `GetAsyncKeyState` for real hardware input.
static SYNC_MODIFIERS: AtomicU8 = AtomicU8::new(0);
static LAST_MODIFIER_SYNC: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn debug_log(line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("C:\\Users\\Public\\KestrelTest\\shortcuts.log")
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Attach the shortcut listener to one Tauri webview (main shell or service).
pub fn attach(webview: &Webview) {
    let app = webview.app_handle().clone();
    let _ = webview.with_webview(move |platform| {
        debug_log("attach called");
        let controller = platform.controller();
        let app = app.clone();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            if unsafe { args.KeyEventKind(&mut kind) }.is_err() {
                return Ok(());
            }
            let mut virtual_key = 0u32;
            if unsafe { args.VirtualKey(&mut virtual_key) }.is_err() {
                return Ok(());
            }
            if matches!(
                kind,
                COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP
            ) {
                update_modifiers(virtual_key, false);
                return Ok(());
            }
            if !matches!(
                kind,
                COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
            ) {
                return Ok(());
            }
            if update_modifiers(virtual_key, true) {
                return Ok(());
            }
            debug_log(&format!(
                "key vk={} ctrl={} shift={} alt={}",
                virtual_key,
                ctrl_down(),
                shift_down(),
                alt_down()
            ));
            if handle_key(&app, virtual_key) {
                let _ = unsafe { args.SetHandled(true) };
            }
            Ok(())
        }));
        let mut token = 0i64;
        if let Err(error) = unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) } {
            eprintln!("kestrel: could not install WebView2 shortcut handler: {error}");
        }
    });
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000) != 0
}

fn update_modifiers(vk: u32, down: bool) -> bool {
    let flag = match VIRTUAL_KEY(vk as u16) {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CTRL,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
        VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT,
        VK_LWIN | VK_RWIN => MOD_WIN,
        _ => return false,
    };
    if down {
        SYNC_MODIFIERS.fetch_or(flag, Ordering::SeqCst);
    } else {
        SYNC_MODIFIERS.fetch_and(!flag, Ordering::SeqCst);
    }
    let lock = LAST_MODIFIER_SYNC.get_or_init(|| Mutex::new(None));
    if let Ok(mut last) = lock.lock() {
        *last = Some(Instant::now());
    }
    true
}

/// Tracked modifiers are only a fallback for synthetic input. If focus is lost
/// while Ctrl is held, the matching key-up may never arrive, so expire the
/// fallback once no physical modifier is down and the chord is not in flight.
fn tracked_modifiers() -> u8 {
    let bits = SYNC_MODIFIERS.load(Ordering::SeqCst);
    if bits == 0 {
        return 0;
    }
    if key_down(VK_CONTROL)
        || key_down(VK_SHIFT)
        || key_down(VK_MENU)
        || key_down(VK_LWIN)
        || key_down(VK_RWIN)
    {
        return bits;
    }
    let stale = LAST_MODIFIER_SYNC
        .get()
        .and_then(|lock| lock.lock().ok())
        .and_then(|last| *last)
        .is_none_or(|last| last.elapsed() > Duration::from_millis(750));
    if stale {
        SYNC_MODIFIERS.store(0, Ordering::SeqCst);
        0
    } else {
        bits
    }
}

fn ctrl_down() -> bool {
    key_down(VK_CONTROL) || (tracked_modifiers() & MOD_CTRL) != 0
}

fn shift_down() -> bool {
    key_down(VK_SHIFT) || (tracked_modifiers() & MOD_SHIFT) != 0
}

fn alt_down() -> bool {
    key_down(VK_MENU) || (tracked_modifiers() & MOD_ALT) != 0
}

fn win_down() -> bool {
    key_down(VK_LWIN) || key_down(VK_RWIN) || (tracked_modifiers() & MOD_WIN) != 0
}

fn handle_key(app: &AppHandle, vk: u32) -> bool {
    if !ctrl_down() || alt_down() || win_down() {
        return false;
    }
    let shift = shift_down();

    if (0x31..=0x39).contains(&vk) && !shift {
        menu::switch_to_index(app, (vk - 0x31) as usize);
        return true;
    }

    match VIRTUAL_KEY(vk as u16) {
        VK_R if !shift => {
            commands::reload_active(app);
            true
        }
        VK_OEM_4 if !shift => {
            commands::shortcut_back(app);
            true
        }
        VK_OEM_6 if !shift => {
            commands::shortcut_forward(app);
            true
        }
        VK_H if shift => {
            commands::shortcut_home(app);
            true
        }
        VK_K if !shift => {
            let _ = app.emit_to(MAIN_WEBVIEW, "quick-switch", ());
            true
        }
        VK_B if !shift => {
            let _ = app.emit_to(MAIN_WEBVIEW, "toggle-sidebar", ());
            true
        }
        VK_N if !shift => {
            let result = app.emit_to(MAIN_WEBVIEW, "add-service", ());
            debug_log(&format!("emit add-service: {result:?}"));
            true
        }
        VK_D if shift => {
            commands::toggle_global_dnd(app);
            true
        }
        VK_W if !shift => {
            if let Some(window) = app.get_window(crate::MAIN_WINDOW) {
                let _ = window.close();
            }
            true
        }
        VK_Q if !shift => {
            app.exit(0);
            true
        }
        _ => false,
    }
}
