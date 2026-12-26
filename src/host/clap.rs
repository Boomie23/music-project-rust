use super::*;
use crate::model::STATE_LIMIT;
use clap_sys::{
    audio_buffer::*,
    entry::*,
    events::*,
    ext::{audio_ports::*, gui::*, latency::*, note_ports::*, params::*, state::*},
    factory::plugin_factory::*,
    host::*,
    plugin::*,
    process::*,
    stream::*,
    version::*,
};
use libloading::Library;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::{null, null_mut};
use std::sync::atomic::AtomicBool;

struct Flags {
    callback: AtomicBool,
    restart: AtomicBool,
    closed: AtomicBool,
    size: AtomicU64,
}
// A plug-in can request a resize on any thread. Only the editor thread
// touches the native parent, and a disappearing editor never gets reused.
unsafe extern "C" fn resize(h: *const clap_host, w: u32, height: u32) -> bool {
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&height) {
        return false;
    }
    let flags = &*(*h).host_data.cast::<Flags>();
    flags
        .size
        .store((u64::from(w) << 32) | u64::from(height), Release);
    true
}
unsafe extern "C" fn closed(h: *const clap_host, _: bool) {
    (*(*h).host_data.cast::<Flags>())
        .closed
        .store(true, Release);
}
unsafe extern "C" fn decline(_: *const clap_host) -> bool {
    false
}
static GUI: clap_host_gui = clap_host_gui {
    resize_hints_changed: Some(wake),
    request_resize: Some(resize),
    request_show: Some(decline),
    request_hide: Some(decline),
    closed: Some(closed),
};
unsafe extern "C" fn extension(_: *const clap_host, id: *const c_char) -> *const c_void {
    if !id.is_null() && CStr::from_ptr(id) == CLAP_EXT_GUI {
        return std::ptr::addr_of!(GUI).cast();
    }
    null()
}
unsafe extern "C" fn wake(_: *const clap_host) {}
unsafe extern "C" fn callback(h: *const clap_host) {
    (*((*h).host_data as *const Flags))
        .callback
        .store(true, Release);
}
unsafe extern "C" fn restart(h: *const clap_host) {
    (*((*h).host_data as *const Flags))
        .restart
        .store(true, Release);
}
enum Musical {
    Note(clap_event_note),
    Midi(clap_event_midi),
}
impl Musical {
    fn new(e: NoteEvent, midi: bool) -> Self {
        let on = e.velocity != 0;
        let header = clap_event_header {
            time: e.offset as u32,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            flags: 0,
            size: std::mem::size_of::<clap_event_note>() as u32,
            type_: if on {
                CLAP_EVENT_NOTE_ON
            } else {
                CLAP_EVENT_NOTE_OFF
            },
        };
        if midi {
            Self::Midi(clap_event_midi {
                header: clap_event_header {
                    type_: CLAP_EVENT_MIDI,
                    size: std::mem::size_of::<clap_event_midi>() as u32,
                    ..header
                },
                port_index: 0,
                data: [
                    (if on { 0x90 } else { 0x80 }) | e.channel,
                    e.key,
                    e.velocity,
                ],
            })
        } else {
            Self::Note(clap_event_note {
                header,
                note_id: -1,
                port_index: 0,
                channel: e.channel as i16,
                key: e.key as i16,
                velocity: e.velocity as f64 / 127.,
            })
        }
    }
}
struct Input<'a> {
    values: &'a [clap_event_param_value],
    notes: &'a [Musical],
}
unsafe extern "C" fn size(list: *const clap_input_events) -> u32 {
    let data = &*(*list).ctx.cast::<Input>();
    (data.values.len() + data.notes.len()) as u32
}
unsafe extern "C" fn event(list: *const clap_input_events, index: u32) -> *const clap_event_header {
    let data = &*(*list).ctx.cast::<Input>();
    let i = index as usize;
    if let Some(v) = data.values.get(i) {
        return &v.header;
    }
    match data.notes.get(i - data.values.len()) {
        Some(Musical::Note(e)) => &e.header,
        Some(Musical::Midi(e)) => &e.header,
        None => null(),
    }
}
unsafe extern "C" fn push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
    false
}
unsafe extern "C" fn write(stream: *const clap_ostream, data: *const c_void, n: u64) -> i64 {
    let dst = &mut *((*stream).ctx as *mut Vec<u8>);
    if n == 0 {
        return 0;
    }
    if data.is_null() || n > (STATE_LIMIT - dst.len()) as u64 {
        return -1;
    }
    dst.extend_from_slice(std::slice::from_raw_parts(data.cast(), n as usize));
    n as i64
}
unsafe extern "C" fn read(stream: *const clap_istream, data: *mut c_void, n: u64) -> i64 {
    let src = &mut *((*stream).ctx as *mut &[u8]);
    let count = src.len().min(n as usize);
    if count == 0 {
        return 0;
    }
    if data.is_null() {
        return -1;
    }
    std::ptr::copy_nonoverlapping(src.as_ptr(), data.cast(), count);
    *src = &src[count..];
    count as i64
}

struct Instance {
    instrument: bool,
    mono: bool,
    midi: bool,
    notes: Vec<Musical>,
    values: Vec<clap_event_param_value>,
    pending: bool,
    plugin: *const clap_plugin,
    entry: *const clap_plugin_entry,
    _host: Box<clap_host>,
    flags: Box<Flags>,
    info: Info,
    frames: i64,
    rate: u32,
    active: bool,
    started: bool,
    _library: Library,
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            if let Some(p) = self.plugin.as_ref() {
                if self.started {
                    if let Some(f) = p.stop_processing {
                        f(p);
                    }
                }
                if self.active {
                    if let Some(f) = p.deactivate {
                        f(p);
                    }
                }
                if let Some(f) = p.destroy {
                    f(p);
                }
            }
            if let Some(f) = (*self.entry).deinit {
                f();
            }
        }
    }
}

pub(super) fn load(path: &Path, request: &Request) -> Result<Box<dyn Processor>, String> {
    let location =
        CString::new(path.to_str().ok_or("CLAP requires a Unicode path")?).map_err(err)?;
    let flags = Box::new(Flags {
        callback: false.into(),
        restart: false.into(),
        closed: false.into(),
        size: 0.into(),
    });
    let host = Box::new(clap_host {
        clap_version: CLAP_VERSION,
        host_data: std::ptr::from_ref(&*flags).cast_mut().cast(),
        name: c"Music Project".as_ptr(),
        vendor: c"Music Project".as_ptr(),
        url: c"https://localhost".as_ptr(),
        version: concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast(),
        get_extension: Some(extension),
        request_restart: Some(restart),
        request_process: Some(wake),
        request_callback: Some(callback),
    });
    // All foreign pointers remain in this child. The library and host live
    // through stop, deactivate, destroy and entry deinitialization.
    unsafe {
        let library = Library::new(path).map_err(err)?;
        let entry = (*library
            .get::<*const clap_plugin_entry>(b"clap_entry\0")
            .map_err(err)?)
        .as_ref()
        .ok_or("Missing CLAP entry")?;
        if !clap_version_is_compatible(entry.clap_version)
            || !entry.init.ok_or("Missing CLAP init")?(location.as_ptr())
        {
            return Err("CLAP initialization failed".into());
        }
        let mut instance = Instance {
            instrument: request.instrument,
            mono: false,
            midi: false,
            notes: Vec::with_capacity(MAX_EVENTS),
            values: Vec::new(),
            pending: false,
            plugin: null(),
            entry,
            _host: host,
            flags,
            info: Info {
                effect: MasterEffect {
                    id: String::new(),
                    parameters: Arc::default(),
                    name: String::new(),
                    wet: 100,
                    bypass: false,
                    state: Arc::default(),
                },
                latency: 0,
            },
            active: false,
            started: false,
            frames: 0,
            rate: request.rate,
            _library: library,
        };
        let factory =
            (entry.get_factory.ok_or("Missing CLAP factory")?(CLAP_PLUGIN_FACTORY_ID.as_ptr())
                as *const clap_plugin_factory)
                .as_ref()
                .ok_or("Missing CLAP factory")?;
        let count = factory.get_plugin_count.ok_or("Missing plug-in count")?(factory);
        let mut selected = None;
        for i in 0..count.min(1024) {
            let Some(desc) = factory
                .get_plugin_descriptor
                .ok_or("Missing descriptor function")?(factory, i)
            .as_ref() else {
                continue;
            };
            if desc.id.is_null() || desc.name.is_null() {
                continue;
            }
            let id = format!("CLAP/{}", CStr::from_ptr(desc.id).to_string_lossy());
            if request.effect.as_ref().is_some_and(|e| e.id != id) {
                continue;
            }
            if request.effect.is_none() && !desc.features.is_null() {
                let mut instrument = false;
                for j in 0..128 {
                    let feature = *desc.features.add(j);
                    if feature.is_null() {
                        break;
                    }
                    if CStr::from_ptr(feature) == c"instrument" {
                        instrument = true;
                        break;
                    }
                }
                if instrument != request.instrument {
                    continue;
                }
            }
            selected = Some((desc, id));
            break;
        }
        let (desc, id) = selected.ok_or("No matching CLAP plug-in for that role")?;
        let name = CStr::from_ptr(desc.name).to_string_lossy().to_string();
        let p = factory.create_plugin.ok_or("Missing create_plugin")?(
            factory,
            &*instance._host,
            desc.id,
        )
        .as_ref()
        .ok_or("CLAP creation failed")?;
        instance.plugin = p;
        if !p.init.ok_or("Missing plug-in init")?(p) {
            return Err("CLAP plug-in rejected initialization".into());
        }
        let ext = p.get_extension.ok_or("Missing extension API")?;
        let state = ext(p, CLAP_EXT_STATE.as_ptr())
            .cast::<clap_plugin_state>()
            .as_ref();
        let mut bytes = Vec::new();
        if let Some(saved) = &request.effect {
            if !saved.state.is_empty() {
                let mut src = saved.state.as_slice();
                let stream = clap_istream {
                    ctx: std::ptr::from_mut(&mut src).cast(),
                    read: Some(read),
                };
                if !state.and_then(|s| s.load).ok_or("CLAP state unavailable")?(p, &stream) {
                    return Err("CLAP state rejected".into());
                }
            }
        }
        if let Some(save) = state.and_then(|s| s.save) {
            let stream = clap_ostream {
                ctx: std::ptr::from_mut(&mut bytes).cast(),
                write: Some(write),
            };
            if !save(p, &stream) {
                return Err("Could not save CLAP state".into());
            }
        }
        instance.info = Info {
            effect: MasterEffect {
                id,
                name,
                parameters: Arc::default(),
                state: Arc::new(bytes),
                wet: 100,
                bypass: false,
            },
            latency: 0,
        };
        instance.activate(false)?;
        Ok(Box::new(instance))
    }
}
impl Instance {
    unsafe fn activate(&mut self, restart: bool) -> Result<(), String> {
        let p = &*self.plugin;
        let ext = p.get_extension.ok_or("Missing CLAP extensions")?;
        if restart {
            p.stop_processing.ok_or("Missing stop_processing")?(p);
            self.started = false;
            p.deactivate.ok_or("Missing deactivate")?(p);
            self.active = false;
        }
        // The API permits reset() to request a full reactivation. Recheck
        // the buses and latency before touching any existing audio buffers.
        self.flags.restart.store(false, Release);
        let ports = ext(p, CLAP_EXT_AUDIO_PORTS.as_ptr())
            .cast::<clap_plugin_audio_ports>()
            .as_ref()
            .ok_or("CLAP has no audio ports")?;
        for input in [true, false] {
            if input && self.instrument {
                if ports.count.ok_or("Missing port count")?(p, true) != 0 {
                    return Err("Choose an instrument with no audio input.".into());
                }
                let notes = ext(p, CLAP_EXT_NOTE_PORTS.as_ptr())
                    .cast::<clap_plugin_note_ports>()
                    .as_ref()
                    .ok_or("Missing CLAP note ports")?;
                let mut info: clap_note_port_info = std::mem::zeroed();
                if notes.count.ok_or("No note port count")?(p, true) == 0
                    || !notes.get.ok_or("No note port info")?(p, 0, true, &mut info)
                    || info.supported_dialects & (CLAP_NOTE_DIALECT_CLAP | CLAP_NOTE_DIALECT_MIDI)
                        == 0
                {
                    return Err("The first input must accept CLAP or MIDI notes.".into());
                }
                self.midi = info.supported_dialects & CLAP_NOTE_DIALECT_CLAP == 0;
                continue;
            }
            let mut bus: clap_audio_port_info = std::mem::zeroed();
            if ports.count.ok_or("Missing port count")?(p, input) != 1
                || !ports.get.ok_or("No port info")?(p, 0, input, &mut bus)
                || !(bus.channel_count == 2 || self.instrument && !input && bus.channel_count == 1)
            {
                return Err(
                    "Requires stereo effect buses or one mono/stereo instrument output".into(),
                );
            }
            self.mono = bus.channel_count == 1;
        }
        if !p.activate.ok_or("Missing activate")?(p, self.rate as f64, 1, BLOCK as u32) {
            return Err("CLAP activation failed".into());
        }
        self.active = true;
        let latency = ext(p, CLAP_EXT_LATENCY.as_ptr())
            .cast::<clap_plugin_latency>()
            .as_ref()
            .and_then(|s| s.get)
            .map_or(0, |f| f(p));
        if restart && self.info.latency != latency {
            return Err("Latency changed. Reconnect this effect.".into());
        }
        self.info.latency = latency;
        self.info.check()?;
        if !p.start_processing.ok_or("Missing start_processing")?(p) {
            return Err("CLAP refused processing".into());
        }
        self.started = true;
        Ok(())
    }
}
impl Processor for Instance {
    fn controls(&self) -> Result<Vec<Control>, String> {
        unsafe {
            let p = &*self.plugin;
            let ext = p.get_extension.ok_or("Missing CLAP extensions")?;
            let Some(params) = ext(p, CLAP_EXT_PARAMS.as_ptr())
                .cast::<clap_plugin_params>()
                .as_ref()
            else {
                return Ok(Vec::new());
            };
            let mut list = Vec::new();
            for index in 0..params.count.ok_or("Missing CLAP parameter count")?(p).min(8192) {
                let mut info: clap_param_info = std::mem::zeroed();
                let mut current = 0.;
                if !params.get_info.ok_or("Missing CLAP parameter info")?(p, index, &mut info)
                    || info.flags
                        & (CLAP_PARAM_IS_HIDDEN | CLAP_PARAM_IS_READONLY | CLAP_PARAM_IS_BYPASS)
                        != 0
                    || !params.get_value.ok_or("Missing CLAP parameter value")?(
                        p,
                        info.id,
                        &mut current,
                    )
                {
                    continue;
                }
                let span = info.max_value - info.min_value;
                let name: Vec<u8> = info
                    .name
                    .iter()
                    .take_while(|&&v| v != 0)
                    .map(|&v| v as u8)
                    .collect();
                let c = Control {
                    id: info.id,
                    name: String::from_utf8_lossy(&name).into_owned(),
                    value: (current - info.min_value) / span,
                    default: (info.default_value - info.min_value) / span,
                    min: info.min_value,
                    max: info.max_value,
                    steps: if info.flags & CLAP_PARAM_IS_STEPPED != 0 {
                        span as u32
                    } else {
                        0
                    },
                };
                if c.valid() {
                    list.push(c);
                }
                if list.len() == CONTROL_LIMIT {
                    break;
                }
            }
            Ok(list)
        }
    }
    fn configure(&mut self, values: Arc<Vec<EffectValue>>, controls: &[Control]) {
        self.values = values
            .iter()
            .map(|v| {
                let c = controls
                    .iter()
                    .find(|c| c.id == v.id)
                    .expect("validated effect control");
                let value = c.min + (c.max - c.min) * c.snap(v.normalized);
                clap_event_param_value {
                    header: clap_event_header {
                        size: std::mem::size_of::<clap_event_param_value>() as u32,
                        time: 0,
                        space_id: CLAP_CORE_EVENT_SPACE_ID,
                        type_: CLAP_EVENT_PARAM_VALUE,
                        flags: 0,
                    },
                    param_id: v.id,
                    cookie: null_mut(),
                    note_id: -1,
                    port_index: -1,
                    channel: -1,
                    key: -1,
                    value: if c.steps > 0 { value.round() } else { value },
                }
            })
            .collect();
        self.info.effect.parameters = values;
        self.pending = true;
    }
    fn edit(
        &mut self,
        hidden: bool,
        tick: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        unsafe {
            let p = &*self.plugin;
            let ext = p.get_extension.ok_or("Missing CLAP extensions")?;
            let gui = ext(p, CLAP_EXT_GUI.as_ptr())
                .cast::<clap_plugin_gui>()
                .as_ref()
                .ok_or("No CLAP editor")?;
            let save = ext(p, CLAP_EXT_STATE.as_ptr())
                .cast::<clap_plugin_state>()
                .as_ref()
                .and_then(|s| s.save)
                .ok_or("Editor needs CLAP state support")?;
            #[cfg(windows)]
            let api = CLAP_WINDOW_API_WIN32.as_ptr();
            #[cfg(target_os = "linux")]
            let api = CLAP_WINDOW_API_X11.as_ptr();
            let destroy = gui.destroy.ok_or("No GUI destructor")?;
            if !gui.is_api_supported.ok_or("No GUI API")?(p, api, false)
                || !gui.create.ok_or("No GUI factory")?(p, api, false)
            {
                return Err("No compatible embedded CLAP editor. Try Controls.".into());
            }
            let mut parent = None;
            let result = (|| -> Result<(), String> {
                let (mut width, mut height) = (0, 0);
                if !gui.get_size.ok_or("No editor size")?(p, &mut width, &mut height) {
                    return Err("Could not read editor size".into());
                }
                let window = parent.insert(editor::Window::new(width, height)?);
                let target = clap_window {
                    api,
                    #[cfg(windows)]
                    specific: clap_window_handle { win32: window.0 },
                    #[cfg(target_os = "linux")]
                    specific: clap_window_handle { x11: window.0 as _ },
                };
                if !gui.set_parent.ok_or("No parent support")?(p, &target)
                    || !gui.show.ok_or("No editor window")?(p)
                {
                    return Err("Could not attach CLAP editor".into());
                }
                window.pump(hidden, || {
                    tick()?;
                    if self.flags.closed.load(Acquire) {
                        return Ok(false);
                    }
                    let size = self.flags.size.swap(0, AcqRel);
                    if size != 0
                        && !editor::Window::resize(window.0, (size >> 32) as u32, size as u32)
                    {
                        return Err("CLAP resize failed".into());
                    }
                    self.process(&SILENCE, false)?;
                    Ok(true)
                })
            })();
            if let Some(hide) = gui.hide.filter(|_| !self.flags.closed.load(Acquire)) {
                hide(p);
            }
            destroy(p);
            result?;
            let mut bytes = Vec::new();
            let stream = clap_ostream {
                ctx: std::ptr::from_mut(&mut bytes).cast(),
                write: Some(write),
            };
            if !save(p, &stream) {
                return Err("Could not capture edited CLAP state".into());
            }
            Ok(bytes)
        }
    }
    fn info(&self) -> &Info {
        &self.info
    }
    fn process_notes(
        &mut self,
        input: &Audio,
        reset: bool,
        notes: &[NoteEvent],
    ) -> Result<Audio, String> {
        unsafe {
            let p = &*self.plugin;
            if self.flags.callback.swap(false, AcqRel) {
                if let Some(f) = p.on_main_thread {
                    f(p);
                }
            }
            if reset {
                if let Some(f) = p.reset {
                    f(p);
                }
            }
            if self.flags.restart.load(Acquire) {
                self.activate(true)?;
                self.pending = true;
            }
            let mut src = [input.map(|a| a[0]), input.map(|a| a[1])];
            let mut dst = [[0f32; BLOCK]; 2];
            let mut a = src.each_mut().map(|ch| ch.as_mut_ptr());
            let mut b = dst.each_mut().map(|ch| ch.as_mut_ptr());
            let bus = |data32| clap_audio_buffer {
                data32,
                data64: null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            self.notes.clear();
            self.notes
                .extend(notes.iter().map(|&e| Musical::new(e, self.midi)));
            let mut events = Input {
                values: if self.pending || reset {
                    &self.values
                } else {
                    &[]
                },
                notes: &self.notes,
            };
            self.pending = false;
            let in_events = clap_input_events {
                ctx: std::ptr::from_mut(&mut events).cast(),
                size: Some(size),
                get: Some(event),
            };
            let out_events = clap_output_events {
                ctx: null_mut(),
                try_push: Some(push),
            };
            let input = bus(a.as_mut_ptr());
            let mut output = bus(b.as_mut_ptr());
            if self.mono {
                output.channel_count = 1;
            }
            let block = clap_process {
                steady_time: self.frames,
                frames_count: BLOCK as u32,
                transport: null(),
                audio_inputs: if self.instrument { null() } else { &input },
                audio_outputs: &mut output,
                audio_inputs_count: u32::from(!self.instrument),
                audio_outputs_count: 1,
                in_events: &in_events,
                out_events: &out_events,
            };
            if p.process.ok_or("Missing process")?(p, &block) == CLAP_PROCESS_ERROR {
                return Err("CLAP processing error".into());
            }
            self.frames += BLOCK as i64;
            let right = usize::from(!self.mono);
            Ok(std::array::from_fn(|i| [dst[0][i], dst[right][i]]))
        }
    }
}
