//! Isolated test effect. Two samples of latency, preset gain and deliberate
//! failure modes. Never registered, installed or shipped by the DAW.
mod vst;
use clap_sys::{
    entry::*,
    events::*,
    ext::note_ports::*,
    ext::{audio_ports::*, latency::*, state::*},
    factory::plugin_factory::*,
    host::*,
    plugin::*,
    process::*,
    stream::*,
    version::*,
};
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

static MODE: AtomicU8 = AtomicU8::new(0);
struct Effect {
    gain: u8,
    history: [[f32; 2]; 2],
}
unsafe fn effect<'a>(p: *const clap_plugin) -> &'a mut Effect {
    &mut *((*p).plugin_data.cast())
}
unsafe extern "C" fn init(path: *const c_char) -> bool {
    let path = CStr::from_ptr(path).to_bytes();
    MODE.store(
        if path.ends_with(b"notes.clap") {
            5
        } else if path.ends_with(b"midi.clap") {
            6
        } else if path.ends_with(b"exit.clap") {
            1
        } else if path.ends_with(b"stall.clap") {
            2
        } else if path.ends_with(b"noisy.clap") {
            println!("Loading the diagnostic test plug-in");
            3
        } else if path.ends_with(b"hold.clap") {
            4
        } else {
            0
        },
        Relaxed,
    );
    true
}
unsafe extern "C" fn bye() {}
unsafe extern "C" fn factory(id: *const c_char) -> *const c_void {
    if CStr::from_ptr(id) == CLAP_PLUGIN_FACTORY_ID {
        (&FACTORY as *const clap_plugin_factory).cast()
    } else {
        null()
    }
}
#[no_mangle]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(init),
    deinit: Some(bye),
    get_factory: Some(factory),
};
static DESC: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: c"local.tests.delay".as_ptr(),
    name: c"Test delay".as_ptr(),
    vendor: c"Local".as_ptr(),
    url: null(),
    manual_url: null(),
    support_url: null(),
    version: c"1".as_ptr(),
    description: null(),
    features: null(),
};
unsafe extern "C" fn count(_: *const clap_plugin_factory) -> u32 {
    1
}
unsafe extern "C" fn desc(_: *const clap_plugin_factory, _: u32) -> *const clap_plugin_descriptor {
    &DESC
}
unsafe extern "C" fn create(
    _: *const clap_plugin_factory,
    _: *const clap_host,
    _: *const c_char,
) -> *const clap_plugin {
    let data = Box::new(Effect {
        gain: 50,
        history: [[0.; 2]; 2],
    });
    Box::into_raw(Box::new(clap_plugin {
        desc: &DESC,
        plugin_data: Box::into_raw(data).cast(),
        init: Some(ok),
        destroy: Some(destroy),
        activate: Some(activate),
        deactivate: Some(noop),
        start_processing: Some(ok),
        stop_processing: Some(noop),
        reset: Some(reset),
        process: Some(process),
        get_extension: Some(ext),
        on_main_thread: None,
    }))
}
static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(count),
    get_plugin_descriptor: Some(desc),
    create_plugin: Some(create),
};
unsafe extern "C" fn ok(_: *const clap_plugin) -> bool {
    true
}
unsafe extern "C" fn noop(_: *const clap_plugin) {}
unsafe extern "C" fn activate(_: *const clap_plugin, _: f64, _: u32, _: u32) -> bool {
    true
}
unsafe extern "C" fn reset(p: *const clap_plugin) {
    effect(p).history = [[0.; 2]; 2];
}
unsafe extern "C" fn destroy(p: *const clap_plugin) {
    if MODE.load(Relaxed) == 4 {
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    drop(Box::from_raw((*p).plugin_data.cast::<Effect>()));
    drop(Box::from_raw(p.cast_mut()));
}
unsafe extern "C" fn process(p: *const clap_plugin, b: *const clap_process) -> i32 {
    match MODE.load(Relaxed) {
        1 => std::process::exit(36),
        2 => std::thread::sleep(std::time::Duration::from_secs(60)),
        3 => println!("Processing audio"),
        _ => {}
    }
    let s = effect(p);
    if MODE.load(Relaxed) >= 5 {
        let list = &*(*b).in_events;
        let count = list.size.unwrap()(list);
        let mut next = 0;
        for i in 0..(*b).frames_count {
            while next < count {
                let event = list.get.unwrap()(list, next);
                if (*event).time > i {
                    break;
                }
                match (*event).type_ {
                    CLAP_EVENT_NOTE_ON => {
                        let e = &*event.cast::<clap_event_note>();
                        s.history[0] = [e.velocity as f32, e.channel as f32 / 16.];
                    }
                    CLAP_EVENT_NOTE_OFF => s.history[0] = [0.; 2],
                    CLAP_EVENT_MIDI => {
                        let e = &*event.cast::<clap_event_midi>();
                        s.history[0] = if e.data[0] & 240 == 144 {
                            [e.data[2] as f32 / 127., (e.data[0] & 15) as f32 / 16.]
                        } else {
                            [0.; 2]
                        };
                    }
                    _ => {}
                }
                next += 1;
            }
            for ch in 0..2 {
                *(*(*(*b).audio_outputs).data32.add(ch)).add(i as usize) = s.history[0][ch];
            }
        }
        return CLAP_PROCESS_CONTINUE;
    }
    for i in 0..(*b).frames_count as usize {
        for ch in 0..2 {
            let x = *(*(*(*b).audio_inputs).data32.add(ch)).add(i);
            // Preset byte 255 is a test-only hard clip, making insert order audible.
            let delayed = s.history[0][ch];
            *(*(*(*b).audio_outputs).data32.add(ch)).add(i) = if s.gain == 255 {
                delayed.clamp(-0.25, 0.25)
            } else {
                delayed * (s.gain as f32 / 100.)
            };
            s.history[0][ch] = s.history[1][ch];
            s.history[1][ch] = x;
        }
    }
    CLAP_PROCESS_CONTINUE
}
unsafe extern "C" fn save(p: *const clap_plugin, w: *const clap_ostream) -> bool {
    (*w).write.unwrap()(w, std::ptr::addr_of!(effect(p).gain).cast(), 1) == 1
}
unsafe extern "C" fn load(p: *const clap_plugin, r: *const clap_istream) -> bool {
    (*r).read.unwrap()(r, std::ptr::addr_of_mut!(effect(p).gain).cast(), 1) == 1
}
unsafe extern "C" fn delay(_: *const clap_plugin) -> u32 {
    if MODE.load(Relaxed) >= 5 {
        0
    } else {
        2
    }
}
unsafe extern "C" fn ports(_: *const clap_plugin, input: bool) -> u32 {
    u32::from(!input || MODE.load(Relaxed) < 5)
}
unsafe extern "C" fn note_count(_: *const clap_plugin, input: bool) -> u32 {
    u32::from(input)
}
unsafe extern "C" fn note_info(
    _: *const clap_plugin,
    _: u32,
    _: bool,
    info: *mut clap_note_port_info,
) -> bool {
    (*info).supported_dialects = if MODE.load(Relaxed) == 5 {
        CLAP_NOTE_DIALECT_CLAP
    } else {
        CLAP_NOTE_DIALECT_MIDI
    };
    true
}
static NOTES: clap_plugin_note_ports = clap_plugin_note_ports {
    count: Some(note_count),
    get: Some(note_info),
};
unsafe extern "C" fn info(
    _: *const clap_plugin,
    _: u32,
    _: bool,
    p: *mut clap_audio_port_info,
) -> bool {
    (*p).channel_count = 2;
    true
}
static PORTS: clap_plugin_audio_ports = clap_plugin_audio_ports {
    count: Some(ports),
    get: Some(info),
};
static LATENCY: clap_plugin_latency = clap_plugin_latency { get: Some(delay) };
static STATE: clap_plugin_state = clap_plugin_state {
    save: Some(save),
    load: Some(load),
};
unsafe extern "C" fn ext(_: *const clap_plugin, id: *const c_char) -> *const c_void {
    let id = CStr::from_ptr(id);
    if id == CLAP_EXT_NOTE_PORTS && MODE.load(Relaxed) >= 5 {
        std::ptr::addr_of!(NOTES).cast()
    } else if id == CLAP_EXT_GUI {
        std::ptr::addr_of!(GUI).cast()
    } else if id == CLAP_EXT_AUDIO_PORTS {
        std::ptr::addr_of!(PORTS).cast()
    } else if id == CLAP_EXT_STATE {
        std::ptr::addr_of!(STATE).cast()
    } else if id == CLAP_EXT_LATENCY {
        std::ptr::addr_of!(LATENCY).cast()
    } else {
        null()
    }
}

use clap_sys::ext::gui::*;
unsafe extern "C" fn api(_: *const clap_plugin, id: *const c_char, floating: bool) -> bool {
    let api = if cfg!(target_os = "linux") {
        CLAP_WINDOW_API_X11
    } else {
        CLAP_WINDOW_API_WIN32
    };
    !floating && CStr::from_ptr(id) == api
}
unsafe extern "C" fn gui_size(_: *const clap_plugin, w: *mut u32, h: *mut u32) -> bool {
    *w = 200;
    *h = 100;
    true
}
#[cfg(target_os = "linux")]
unsafe extern "C" fn parent(p: *const clap_plugin, w: *const clap_window) -> bool {
    use std::ffi::c_ulong;
    #[link(name = "X11")]
    extern "C" {
        fn XOpenDisplay(name: *const c_char) -> *mut c_void;
        fn XCreateSimpleWindow(
            display: *mut c_void,
            parent: c_ulong,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            border: u32,
            foreground: c_ulong,
            background: c_ulong,
        ) -> c_ulong;
        fn XSync(display: *mut c_void, discard: i32) -> i32;
        fn XDestroyWindow(display: *mut c_void, id: c_ulong) -> i32;
        fn XCloseDisplay(display: *mut c_void) -> i32;
    }
    let display = XOpenDisplay(null());
    if display.is_null() {
        return false;
    }
    let child = XCreateSimpleWindow(display, (*w).specific.x11, 0, 0, 180, 60, 0, 0, 0);
    XSync(display, 0);
    if child != 0 {
        XDestroyWindow(display, child);
    }
    XCloseDisplay(display);
    effect(p).gain = 75;
    child != 0
}
#[cfg(not(target_os = "linux"))]
unsafe extern "C" fn parent(p: *const clap_plugin, w: *const clap_window) -> bool {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let hwnd = (*w).specific.win32;
    if IsWindow(hwnd) == 0 {
        return false;
    }
    let class: Vec<_> = "STATIC\0".encode_utf16().collect();
    let label: Vec<_> = "Test gain 75%\0".encode_utf16().collect();
    let child = CreateWindowExW(
        0,
        class.as_ptr(),
        label.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        0,
        0,
        180,
        60,
        hwnd,
        null_mut(),
        null_mut(),
        null_mut(),
    );
    if child.is_null() || GetParent(child) != hwnd {
        return false;
    }
    effect(p).gain = 75;
    true
}
static GUI: clap_plugin_gui = clap_plugin_gui {
    is_api_supported: Some(api),
    create: Some(api),
    destroy: Some(noop),
    set_scale: None,
    get_size: Some(gui_size),
    can_resize: None,
    get_resize_hints: None,
    adjust_size: None,
    set_size: None,
    set_parent: Some(parent),
    set_transient: None,
    suggest_title: None,
    show: Some(ok),
    hide: Some(ok),
    get_preferred_api: None,
};
