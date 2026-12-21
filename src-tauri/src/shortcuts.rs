//! Keyboard shortcut handling for Windows.
//!
//! Muda menu accelerators are not translated by Tao's Windows message loop, and
//! WebView2 child views otherwise consume keyboard shortcuts. Instead of a
//! global low-level keyboard hook (which also triggers Defender heuristics), we
//! listen to WebView2's per-controller `AcceleratorKeyPressed` event on every
//! service view and the main shell. Keys only fire while that WebView owns
//! focus, and handled shortcuts are marked Handled so pages never see them.

use crate::{commands, menu, MAIN_WEBVIEW};
use tauri::{AppHandle, Emitter, Manager, Webview};
use webview2_com::AcceleratorKeyPressedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_B, VK_CONTROL, VK_D, VK_H, VK_K, VK_MENU, VK_N, VK_OEM_4,
    VK_OEM_6, VK_R, VK_SHIFT,
};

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
        debug_log("attach callback");
        let controller = platform.controller();
        let app = app.clone();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            if unsafe { args.KeyEventKind(&mut kind) }.is_err()
                || !matches!(
                    kind,
                    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                )
            {
                return Ok(());
            }
            let mut virtual_key = 0u32;
            if unsafe { args.VirtualKey(&mut virtual_key) }.is_err() {
                return Ok(());
            }
            debug_log(&format!(
                "vk={} ctrl={} shift={} alt={}",
                virtual_key,
                key_down(VK_CONTROL),
                key_down(VK_SHIFT),
                key_down(VK_MENU)
            ));
            if handle_key(&app, virtual_key) {
                let _ = unsafe { args.SetHandled(true) };
            }
            Ok(())
        }));
        let mut token = 0i64;
        match unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) } {
            Ok(()) => debug_log("accelerator handler added"),
            Err(error) => {
                debug_log(&format!("accelerator handler failed: {error}"));
                eprintln!("kestrel: could not install WebView2 shortcut handler: {error}");
            }
        }
    });
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000) != 0
}

fn handle_key(app: &AppHandle, vk: u32) -> bool {
    if !key_down(VK_CONTROL)
        || key_down(VK_MENU)
        || key_down(windows::Win32::UI::Input::KeyboardAndMouse::VK_LWIN)
    {
        return false;
    }
    let shift = key_down(VK_SHIFT);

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
