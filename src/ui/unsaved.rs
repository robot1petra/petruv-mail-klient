//! Intercept ordinary closes on the editor's own Reactor window. Never hold a
//! pointer to component state in native code or run a nested modal message loop.
use super::{Client, Command, ComponentContext, Rc};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Weak,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{WM_CLOSE, WM_NCDESTROY},
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Discard,
    Exit,
    Disconnect,
}

pub(super) struct Guard {
    pub dirty: Cell<bool>,
    pub installed: Cell<bool>,
    request: Box<dyn Fn()>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<HWND, Weak<Guard>>> = RefCell::default();
}

pub(super) fn watch(cx: &ComponentContext<Client>) -> Rc<Guard> {
    let sender = cx.sender();
    let guard = Rc::new(Guard {
        dirty: Cell::new(false),
        installed: Cell::new(false),
        request: Box::new(move || {
            let _ = sender.send(Command::UnsavedClose);
        }),
    });
    let weak = Rc::downgrade(&guard);
    // A rejected operation leaves installed false and the editor shows a warning.
    let _ = cx.run_window(move |window| {
        let hwnd = window.as_raw();
        if let Some(active) = weak.upgrade() {
            // SAFETY: Reactor supplies this live HWND on its owning UI thread.
            // The same callback and id update an existing subclass on reuse.
            if unsafe { SetWindowSubclass(hwnd, Some(on_message), 1, 0) } != 0 {
                WINDOWS.with_borrow_mut(|map| map.insert(hwnd, weak));
                active.installed.set(true);
            }
        }
        Command::Ignore
    });
    guard
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_CLOSE {
        let guard = WINDOWS.with_borrow(|map| map.get(&hwnd).and_then(Weak::upgrade));
        if let Some(guard) = guard.filter(|g| g.dirty.get()) {
            (guard.request)();
            return 0;
        }
    } else if msg == WM_NCDESTROY {
        WINDOWS.with_borrow_mut(|map| map.remove(&hwnd));
        // SAFETY: remove only our own registration while the window still exists.
        unsafe {
            RemoveWindowSubclass(hwnd, Some(on_message), id);
        }
    }
    // SAFETY: all unhandled messages retain the original arguments and ordering.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}
