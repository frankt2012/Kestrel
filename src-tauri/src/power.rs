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

#[cfg(not(target_os = "macos"))]
mod platform {
    use tauri::AppHandle;

    pub fn install(_app: AppHandle) {}
}

pub use platform::install;
