//! Native title-bar drag strip.
//!
//! In full-bleed mode Kestrel hides the shell's top bar and the active service
//! WKWebView fills the window all the way to the top edge. HTML drag regions
//! can't sit above that native child view, so this module adds a transparent
//! NSView over the top 28 points of the window. Dragging it moves the window
//! (and double-clicking zooms it), and it is kept above every service view.

use crate::MAIN_WINDOW;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSEventMask, NSEventType, NSResponder, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use tauri::{AppHandle, Manager};

/// Height of the draggable strip in logical points. Matches the sidebar's
/// title-bar gap so the two line up.
const STRIP_HEIGHT: f64 = 28.0;

static VIEW: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static WANTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static DRAG_MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

struct DragState {
    start_mouse: Cell<NSPoint>,
    start_origin: Cell<NSPoint>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DragState]
    #[name = "KestrelDragStripView"]
    struct DragStripView;

    impl DragStripView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let Some(window) = self.window() else {
                return;
            };
            if event.clickCount() == 2 {
                window.zoom(None);
                return;
            }
            let ivars = self.ivars();
            ivars.start_mouse.set(NSEvent::mouseLocation());
            ivars.start_origin.set(window.frame().origin);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            let Some(window) = self.window() else {
                return;
            };
            let ivars = self.ivars();
            let mouse = NSEvent::mouseLocation();
            let start = ivars.start_mouse.get();
            let origin = ivars.start_origin.get();
            window.setFrameOrigin(NSPoint::new(
                origin.x + (mouse.x - start.x),
                origin.y + (mouse.y - start.y),
            ));
        }
    }
);

fn strip_frame(content: &NSView) -> NSRect {
    let bounds = content.bounds();
    let y = if content.isFlipped() {
        0.0
    } else {
        bounds.size.height - STRIP_HEIGHT
    };
    NSRect::new(
        NSPoint::new(0.0, y),
        NSSize::new(bounds.size.width, STRIP_HEIGHT),
    )
}

unsafe fn install_now(window: &tauri::Window) {
    if !VIEW.load(Ordering::SeqCst).is_null() {
        return;
    }
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ns_window = unsafe { &*(ptr as *const NSWindow) };
    let Some(content) = ns_window.contentView() else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    let frame = strip_frame(&content);
    let ivars = DragState {
        start_mouse: Cell::new(NSPoint::new(0.0, 0.0)),
        start_origin: Cell::new(NSPoint::new(0.0, 0.0)),
    };
    let alloc = DragStripView::alloc(mtm).set_ivars(ivars);
    let view: Retained<DragStripView> = unsafe { msg_send![super(alloc), initWithFrame: frame] };
    let mask = if content.isFlipped() {
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin
    } else {
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin
    };
    view.setAutoresizingMask(mask);
    view.setHidden(true);
    content.addSubview(&view);

    // Keep our own +1 retain for the process lifetime; AppKit keeps the view
    // alive as a subview as well.
    let raw = Retained::into_raw(view) as *mut c_void;
    VIEW.store(raw, Ordering::SeqCst);
}

unsafe fn apply_now(window: &tauri::Window) {
    let Ok(ptr) = window.ns_window() else {
        return;
    };
    let ns_window = unsafe { &*(ptr as *const NSWindow) };
    let Some(content) = ns_window.contentView() else {
        return;
    };
    let raw = VIEW.load(Ordering::SeqCst);
    if raw.is_null() {
        return;
    }
    let view = unsafe { &*(raw as *const NSView) };

    // Child WKWebViews are added on top of the content view as services start;
    // keep the strip above them.
    if let Some(parent) = view.superview() {
        view.removeFromSuperview();
        parent.addSubview(view);
    }
    view.setFrame(strip_frame(&content));

    let fullscreen = ns_window
        .styleMask()
        .contains(NSWindowStyleMask::FullScreen);
    view.setHidden(!WANTED.load(Ordering::SeqCst) || fullscreen);
}

unsafe fn apply_on_main(app: &AppHandle) {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    if VIEW.load(Ordering::SeqCst).is_null() {
        unsafe { install_now(&window) };
    }
    unsafe { apply_now(&window) };
}

/// Installs the strip (called during setup on the main thread). It starts
/// hidden until the shell enters full-bleed mode.
pub fn install(app: &AppHandle) {
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        unsafe { install_now(&window) };
    }
}

/// Shows or hides the strip and raises it above the current service view.
pub fn set_visible(app: &AppHandle, visible: bool) {
    WANTED.store(visible, Ordering::SeqCst);
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || unsafe {
        apply_on_main(&app);
    });
}

/// Re-raises and repositions the strip after a service view is added or the
/// window changes size/fullscreen state.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || unsafe {
        apply_on_main(&app);
    });
}

fn clear_drag_monitor() {
    DRAG_MONITOR.with(|slot| {
        if let Some(token) = slot.borrow_mut().take() {
            unsafe { NSEvent::removeMonitor(&token) };
        }
    });
}

/// Starts a manual window drag for the HTML drag regions (top bar, sidebar
/// header, empty sidebar space). AppKit's `performWindowDragWithEvent:` is
/// unreliable for web-initiated drags, so a local event monitor moves the
/// window frame directly until the mouse is released.
pub fn begin_drag(app: &AppHandle, double_click: bool) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || unsafe {
        let Some(window) = app.get_window(MAIN_WINDOW) else {
            return;
        };
        let Ok(ptr) = window.ns_window() else {
            return;
        };
        let ns_window = &*(ptr as *const NSWindow);
        if double_click {
            ns_window.zoom(None);
            return;
        }
        clear_drag_monitor();
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            return;
        }

        let start = NSEvent::mouseLocation();
        let origin = ns_window.frame().origin;
        let window_ptr = ptr as usize;
        let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let event_ref = event.as_ref();
            match event_ref.r#type() {
                NSEventType::LeftMouseUp => clear_drag_monitor(),
                NSEventType::LeftMouseDragged => {
                    let mouse = NSEvent::mouseLocation();
                    let window = &*(window_ptr as *const NSWindow);
                    window.setFrameOrigin(NSPoint::new(
                        origin.x + (mouse.x - start.x),
                        origin.y + (mouse.y - start.y),
                    ));
                }
                _ => {}
            }
            event.as_ptr()
        });
        let token = NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp,
            &block,
        );
        if let Some(token) = token {
            DRAG_MONITOR.with(|slot| *slot.borrow_mut() = Some(token));
        }
    });
}
