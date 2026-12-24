//! A Win32 parent in a disposable editor process. The playback
//! host keeps its previous state until this editor returns a valid preset.
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

pub(super) struct Window(pub HWND);
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
impl Window {
    fn outer_size(w: u32, h: u32) -> Result<(i32, i32), String> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err("Unsupported editor size".into());
        }
        unsafe {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            };
            if AdjustWindowRectEx(&mut r, STYLE, 0, 0) == 0 {
                return Err("Could not size editor".into());
            }
            Ok((r.right - r.left, r.bottom - r.top))
        }
    }
    pub fn resize(hwnd: HWND, w: u32, h: u32) -> bool {
        let Ok((w, h)) = Self::outer_size(w, h) else {
            return false;
        };
        unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                w,
                h,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
        }
    }
    pub fn new(w: u32, h: u32) -> Result<Self, String> {
        let (w, h) = Self::outer_size(w, h)?;
        unsafe {
            let class: Vec<_> = "STATIC\0".encode_utf16().collect();
            let title: Vec<_> = "Music Project  /  Close to apply changes\0"
                .encode_utf16()
                .collect();
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                STYLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                w,
                h,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                return Err("Could not create editor window".into());
            }
            Ok(Self(hwnd))
        }
    }
    pub fn pump(
        &self,
        hidden: bool,
        mut tick: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        unsafe {
            if !hidden {
                ShowWindow(self.0, SW_SHOW);
            }
            let start = Instant::now();
            let mut msg: MSG = std::mem::zeroed();
            while IsWindow(self.0) != 0 {
                for _ in 0..128 {
                    if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                        break;
                    }
                    if msg.message == WM_QUIT || msg.hwnd == self.0 && msg.message == WM_CLOSE {
                        return Ok(());
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !tick()? || hidden && start.elapsed() >= Duration::from_millis(250) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        Ok(())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.0) != 0 {
                DestroyWindow(self.0);
            }
        }
    }
}
