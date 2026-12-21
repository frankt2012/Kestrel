//! Global low-level keyboard shortcut handling for Windows.
//!
//! Muda menu accelerators are not translated by Tao's Windows message loop, and
//! WebView2 child views otherwise consume keyboard shortcuts. The hook only
//! handles keys while a Kestrel window is foreground and delegates the actual
//! work to the same commands/menu paths as the macOS menu accelerators.

use crate::{commands, menu, MAIN_WEBVIEW};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_B, VK_CONTROL, VK_D, VK_H, VK_K, VK_MENU, VK_N, VK_OEM_4,
    VK_OEM_6, VK_R, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_SYSKEYDOWN,
};

static APP: OnceLock<AppHandle> = OnceLock::new();

fn debug_log(line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("C:\\Users\\Public\\KestrelTest\\shortcuts.log")
    {
        use std::io::Write;
        let _ = writeln!(file, "{line}");
    }
}

pub fn install(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::Builder::new()
        .name("kestrel-shortcuts".into())
        .spawn(|| unsafe {
            debug_log("install thread started");
            let module = GetModuleHandleW(None)
                .map(|module| HINSTANCE(module.0))
                .unwrap_or_default();
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(module), 0)
            {
                Ok(hook) => hook,
                Err(error) => {
                    debug_log(&format!("install failed: {error}"));
                    eprintln!("kestrel: could not install Windows keyboard shortcut hook: {error}");
                    return;
                }
            };
            debug_log("hook installed; entering loop");
            let mut message = MSG::default();
            loop {
                let result = GetMessageW(&mut message, None, 0, 0);
                debug_log(&format!(
                    "getmessage={} err={:?}",
                    result.0,
                    windows::core::Error::from_thread()
                ));
                if !result.as_bool() {
                    break;
                }
                let _ = TranslateMessage(&message);
                let _ = DispatchMessageW(&message);
            }
            debug_log("loop exited");
            let _ = UnhookWindowsHookEx(hook);
        })
        .ok();
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let keyboard = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let is_kestrel = foreground_is_kestrel();
        debug_log(&format!(
            "key {} foreground={} ctrl={} alt={} shift={}",
            keyboard.vkCode,
            is_kestrel,
            key_down(VK_CONTROL),
            key_down(VK_MENU),
            key_down(VK_SHIFT)
        ));
        if is_kestrel && handle_key(keyboard.vkCode) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn foreground_is_kestrel() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id as *mut u32));
    }
    process_id == std::process::id()
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000) != 0
}

fn handle_key(vk: u32) -> bool {
    let Some(app) = APP.get() else {
        return false;
    };
    if !key_down(VK_CONTROL)
        || key_down(VK_MENU)
        || key_down(windows::Win32::UI::Input::KeyboardAndMouse::VK_LWIN)
    {
        return false;
    }
    let shift = key_down(VK_SHIFT);

    if (0x31..=0x39).contains(&vk) && !shift {
        debug_log(&format!("dispatch switch index {}", vk - 0x31));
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
            let _ = app.emit_to(MAIN_WEBVIEW, "add-service", ());
            true
        }
        VK_D if shift => {
            commands::toggle_global_dnd(app);
            true
        }
        _ => false,
    }
}
