//! An X11 parent for embedded Linux plug-in views. Each short-lived editor
//! helper has one parent, on its main thread. DSP sessions need no display.
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null;
use std::time::{Duration, Instant};
use x11_dl::xlib;

struct Parent {
    x: xlib::Xlib,
    display: *mut xlib::Display,
    id: xlib::Window,
    protocols: xlib::Atom,
    close: xlib::Atom,
}

thread_local! {
    static PARENT: RefCell<Option<Parent>> = const { RefCell::new(None) };
}

pub(super) struct Window(pub *mut c_void);

fn valid(w: u32, h: u32) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h)
}

impl Window {
    pub fn new(w: u32, h: u32) -> Result<Self, String> {
        if !valid(w, h) {
            return Err("Unsupported editor size".into());
        }
        let x = xlib::Xlib::open().map_err(|e| e.to_string())?;
        unsafe {
            let display = (x.XOpenDisplay)(null());
            if display.is_null() {
                return Err(
                    "Editor needs X11 or XWayland. Use Controls for a generic editor.".into(),
                );
            }
            let root = (x.XDefaultRootWindow)(display);
            let id = (x.XCreateSimpleWindow)(display, root, 0, 0, w, h, 0, 0, 0);
            let protocols = (x.XInternAtom)(display, c"WM_PROTOCOLS".as_ptr(), 0);
            let mut close = (x.XInternAtom)(display, c"WM_DELETE_WINDOW".as_ptr(), 0);
            if id == 0 || (x.XSetWMProtocols)(display, id, &mut close, 1) == 0 {
                (x.XCloseDisplay)(display);
                return Err("Could not create X11 editor window".into());
            }
            (x.XStoreName)(
                display,
                id,
                c"Music Project  /  Close to apply changes".as_ptr(),
            );
            (x.XSelectInput)(display, id, xlib::StructureNotifyMask);
            // The plug-in can use another X connection to access this ID.
            (x.XSync)(display, 0);
            PARENT.with(|slot| {
                slot.replace(Some(Parent {
                    x,
                    display,
                    id,
                    protocols,
                    close,
                }))
            });
            Ok(Self(id as *mut c_void))
        }
    }

    pub fn resize(handle: *mut c_void, w: u32, h: u32) -> bool {
        if !valid(w, h) {
            return false;
        }
        PARENT.with_borrow(|slot| {
            let Some(p) = slot else { return false };
            if p.id == 0 || p.id != handle as xlib::Window {
                return false;
            }
            unsafe {
                (p.x.XResizeWindow)(p.display, p.id, w, h);
                (p.x.XFlush)(p.display);
            }
            true
        })
    }

    pub fn pump(
        &self,
        hidden: bool,
        mut tick: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        if !hidden {
            PARENT.with_borrow(|slot| {
                if let Some(p) = slot {
                    unsafe {
                        (p.x.XMapRaised)(p.display, p.id);
                        (p.x.XFlush)(p.display);
                    }
                }
            });
        }
        let start = Instant::now();
        loop {
            let closed = PARENT.with_borrow_mut(|slot| {
                let Some(p) = slot else { return true };
                unsafe {
                    for _ in 0..128 {
                        if (p.x.XPending)(p.display) == 0 {
                            break;
                        }
                        let mut event = std::mem::zeroed::<xlib::XEvent>();
                        (p.x.XNextEvent)(p.display, &mut event);
                        match event.get_type() {
                            xlib::ClientMessage
                                if event.client_message.window == p.id
                                    && event.client_message.message_type == p.protocols
                                    && event.client_message.format == 32
                                    && event.client_message.data.get_long(0) as xlib::Atom
                                        == p.close =>
                            {
                                return true
                            }
                            xlib::DestroyNotify if event.destroy_window.window == p.id => {
                                p.id = 0;
                                return true;
                            }
                            _ => {}
                        }
                    }
                }
                false
            });
            if closed || !tick()? || hidden && start.elapsed() >= Duration::from_millis(250) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        PARENT.with(|slot| slot.take());
    }
}

impl Drop for Parent {
    fn drop(&mut self) {
        unsafe {
            if self.id != 0 {
                (self.x.XDestroyWindow)(self.display, self.id);
            }
            (self.x.XCloseDisplay)(self.display);
        }
    }
}
