use super::*;
use crate::model::STATE_LIMIT;
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::io::{Cursor, Seek, SeekFrom};
use std::ptr::null_mut;
use std::sync::Mutex;
use vst3::{Class, ComPtr, ComWrapper, Steinberg::Vst::*, Steinberg::*};
mod controller;
mod message;

struct Events(Vec<NoteEvent>);
impl Class for Events {
    type Interfaces = (IEventList,);
}
impl IEventListTrait for Events {
    unsafe fn getEventCount(&self) -> i32 {
        self.0.len() as i32
    }
    unsafe fn getEvent(&self, index: i32, dst: *mut Event) -> tresult {
        let Some(n) = self.0.get(index as usize) else {
            return kInvalidArgument;
        };
        if dst.is_null() {
            return kInvalidArgument;
        }
        let mut event: Event = std::mem::zeroed();
        event.sampleOffset = n.offset as i32;
        let channel = n.channel as i16;
        let pitch = n.key as i16;
        if n.velocity == 0 {
            event.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
            event.__field0.noteOff = NoteOffEvent {
                channel,
                pitch,
                velocity: 0.,
                noteId: -1,
                tuning: 0.,
            };
        } else {
            event.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
            event.__field0.noteOn = NoteOnEvent {
                channel,
                pitch,
                velocity: n.velocity as f32 / 127.,
                noteId: -1,
                tuning: 0.,
                length: 0,
            };
        }
        dst.write(event);
        kResultOk
    }
    unsafe fn addEvent(&self, _: *mut Event) -> tresult {
        kResultFalse
    }
}

struct Application;
impl Class for Application {
    type Interfaces = (IHostApplication,);
}
impl IHostApplicationTrait for Application {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        *name = [0; 128];
        for (c, v) in (*name).iter_mut().zip("Music Project".encode_utf16()) {
            *c = v;
        }
        kResultOk
    }
    unsafe fn createInstance(
        &self,
        cid: *mut TUID,
        iid: *mut TUID,
        obj: *mut *mut c_void,
    ) -> tresult {
        message::create(cid, iid, obj)
    }
}

struct Stream(Mutex<Cursor<Vec<u8>>>);
impl Class for Stream {
    type Interfaces = (IBStream,);
}
impl IBStreamTrait for Stream {
    unsafe fn read(&self, data: *mut c_void, n: i32, done: *mut i32) -> tresult {
        if !done.is_null() {
            *done = 0;
        }
        if n == 0 {
            return kResultOk;
        }
        if data.is_null() || n < 0 || n as usize > STATE_LIMIT {
            return kInvalidArgument;
        }
        let Ok(mut c) = self.0.lock() else {
            return kResultFalse;
        };
        let count = (n as usize).min(c.get_ref().len().saturating_sub(c.position() as usize));
        if count > 0 {
            std::ptr::copy_nonoverlapping(
                c.get_ref().as_ptr().add(c.position() as usize),
                data.cast(),
                count,
            );
            let next = c.position() + count as u64;
            c.set_position(next);
        }
        if !done.is_null() {
            *done = count as i32;
        }
        if count > 0 {
            kResultOk
        } else {
            kResultFalse
        }
    }
    unsafe fn write(&self, data: *mut c_void, n: i32, done: *mut i32) -> tresult {
        if !done.is_null() {
            *done = 0;
        }
        if n == 0 {
            return kResultOk;
        }
        let Ok(mut c) = self.0.lock() else {
            return kResultFalse;
        };
        if data.is_null() || n < 0 || c.position() + n as u64 > STATE_LIMIT as u64 {
            return kInvalidArgument;
        }
        if c.write_all(std::slice::from_raw_parts(data.cast(), n as usize))
            .is_err()
        {
            return kResultFalse;
        }
        if !done.is_null() {
            *done = n;
        }
        kResultOk
    }
    unsafe fn seek(&self, pos: i64, mode: i32, out: *mut i64) -> tresult {
        let Ok(mut c) = self.0.lock() else {
            return kResultFalse;
        };
        let base = match mode {
            0 => 0,
            1 => c.position() as i64,
            2 => c.get_ref().len() as i64,
            _ => return kInvalidArgument,
        };
        let Some(at) = base
            .checked_add(pos)
            .filter(|n| (0..=STATE_LIMIT as i64).contains(n))
        else {
            return kInvalidArgument;
        };
        if c.seek(SeekFrom::Start(at as u64)).is_err() {
            return kResultFalse;
        }
        if !out.is_null() {
            *out = at;
        }
        kResultOk
    }
    unsafe fn tell(&self, pos: *mut i64) -> tresult {
        if pos.is_null() {
            return kInvalidArgument;
        }
        self.seek(0, 1, pos)
    }
}
struct Module(Library);
#[cfg(windows)]
const EXIT: &[u8] = b"ExitDll\0";
#[cfg(target_os = "linux")]
const EXIT: &[u8] = b"ModuleExit\0";
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            if let Ok(exit) = self.0.get::<unsafe extern "system" fn() -> bool>(EXIT) {
                exit();
            }
        }
    }
}
struct Instance {
    instrument: bool,
    mono: bool,
    info: Info,
    changes: Option<ComWrapper<controller::Changes>>,
    pending: bool,
    processor: ComPtr<IAudioProcessor>,
    component: ComPtr<IComponent>,
    _context: ComWrapper<Application>,
    _factory: ComPtr<IPluginFactory>,
    active: bool,
    started: bool,
    // Last field so all COM releases finish before unloading the DLL.
    _module: Module,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            if self.started {
                self.processor.setProcessing(0);
            }
            if self.active {
                self.component.setActive(0);
            }
            self.component.terminate();
        }
    }
}
fn text(s: &[c_char]) -> String {
    String::from_utf8_lossy(
        &s.iter()
            .take_while(|&&v| v != 0)
            .map(|&v| v as u8)
            .collect::<Vec<_>>(),
    )
    .to_string()
}
// Project IDs have used the Windows COM byte order since the first host.
// The Linux factory receives its original, unmodified native class ID.
fn project_id(cid: TUID) -> String {
    let bytes = cid.map(|v| v as u8);
    #[cfg(target_os = "linux")]
    let bytes = {
        let mut b = bytes;
        b[..4].reverse();
        b[4..6].reverse();
        b[6..8].reverse();
        b
    };
    format!("VST3/{bytes:02x?}")
}

#[test]
fn factory_class_ids_use_the_existing_windows_project_format() {
    let id = vst3::uid(0x01234567, 0x89abcdef, 0x11223344, 0x55667788);
    assert_eq!(
        project_id(id),
        "VST3/[67, 45, 23, 01, ab, 89, ef, cd, 11, 22, 33, 44, 55, 66, 77, 88]"
    );
}

pub(super) fn load(path: &Path, request: &Request) -> Result<Box<dyn Processor>, String> {
    let binary = crate::plugins::module_path(path, true)?;
    // VST3 objects and callbacks never cross the process boundary.
    unsafe {
        let library = Library::new(binary).map_err(err)?;
        #[cfg(windows)]
        if let Ok(init) = library.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") {
            if !init() {
                return Err("VST3 InitDll failed".into());
            }
        }
        #[cfg(target_os = "linux")]
        let library = {
            // ModuleEntry expects the original dlopen handle. Restore its
            // owning wrapper immediately, including on initialization failure.
            let raw = libloading::os::unix::Library::from(library).into_raw();
            let library = Library::from(libloading::os::unix::Library::from_raw(raw));
            if let Ok(init) =
                library.get::<unsafe extern "C" fn(*mut c_void) -> bool>(b"ModuleEntry\0")
            {
                if !init(raw) {
                    return Err("VST3 ModuleEntry failed".into());
                }
            }
            library
        };
        let module = Module(library);
        let factory = ComPtr::from_raw(module
            .0
            .get::<unsafe extern "system" fn() -> *mut IPluginFactory>(b"GetPluginFactory\0")
            .map_err(err)?())
        .ok_or("Missing VST3 factory")?;
        let mut selected = None;
        for i in 0..factory.countClasses().min(1024) {
            let mut class: PClassInfo = std::mem::zeroed();
            if factory.getClassInfo(i, &mut class) != kResultOk
                || text(&class.category) != "Audio Module Class"
            {
                continue;
            }
            let id = project_id(class.cid);
            if request.effect.as_ref().is_some_and(|e| e.id != id) {
                continue;
            }
            selected = Some((class, id));
            break;
        }
        let (class, id) = selected.ok_or("No matching VST3 effect")?;
        let mut raw = null_mut();
        if factory.createInstance(class.cid.as_ptr(), IComponent_iid.as_ptr(), &mut raw)
            != kResultOk
        {
            return Err("VST3 rejected createInstance".into());
        }
        let component = ComPtr::<IComponent>::from_raw(raw.cast()).ok_or("No component")?;
        let processor = component
            .cast::<IAudioProcessor>()
            .ok_or("VST3 processor unavailable")?;
        let context = ComWrapper::new(Application);
        if component.initialize(
            context
                .as_com_ref::<IHostApplication>()
                .unwrap()
                .as_ptr()
                .cast(),
        ) != kResultOk
        {
            return Err("VST3 initialization failed".into());
        }
        let info = Info {
            effect: MasterEffect {
                id,
                name: text(&class.name),
                parameters: Arc::default(),
                state: Arc::default(),
                wet: 100,
                bypass: false,
            },
            latency: 0,
        };
        let mut plugin = Instance {
            instrument: request.instrument,
            mono: false,
            info,
            changes: None,
            pending: false,
            processor,
            component,
            _context: context,
            _factory: factory,
            _module: module,
            active: false,
            started: false,
        };
        let c = &plugin.component;
        let p = &plugin.processor;
        let snapshot = || -> Result<Option<Vec<u8>>, String> {
            let writer = ComWrapper::new(Stream(Mutex::new(Cursor::new(Vec::new()))));
            if c.getState(writer.as_com_ref::<IBStream>().unwrap().as_ptr()) != kResultOk {
                return Ok(None);
            }
            let bytes = writer.0.lock().map_err(err)?.get_ref().clone();
            Ok(Some(bytes))
        };
        let mut state = snapshot()?;
        if let Some(fx) = &request.effect {
            // Some stateless instruments serialize a sentinel which their
            // own reader rejects. A byte-identical fresh instance already
            // has the requested state. Never ignore a rejected changed preset.
            if !fx.state.is_empty() && state.as_ref() != Some(fx.state.as_ref()) {
                let reader = ComWrapper::new(Stream(Mutex::new(Cursor::new((*fx.state).clone()))));
                if c.setState(reader.as_com_ref::<IBStream>().unwrap().as_ptr()) != kResultOk {
                    return Err("VST3 state rejected".into());
                }
                state = snapshot()?;
            }
        }
        if let Some(bytes) = state {
            plugin.info.effect.state = Arc::new(bytes);
        }
        let inputs = i32::from(!request.instrument);
        if c.getBusCount(0, 0) != inputs
            || c.getBusCount(0, 1) != 1
            || p.canProcessSampleSize(0) != kResultOk
        {
            return Err("Requires one VST3 output and matching input layout (no audio input for instruments).".into());
        }
        if request.instrument && (c.getBusCount(1, 0) < 1 || c.activateBus(1, 0, 0, 1) != kResultOk)
        {
            return Err("VST3 event input unavailable".into());
        }
        // Prefer stereo. A fixed mono instrument may decline the change.
        // Always use the actual layout reported by the component.
        let (mut a, mut b) = (3, 3);
        p.setBusArrangements(
            if request.instrument {
                null_mut()
            } else {
                &mut a
            },
            inputs,
            &mut b,
            1,
        );
        for direction in [0, 1] {
            if direction == 0 && request.instrument {
                continue;
            }
            let mut bus: BusInfo = std::mem::zeroed();
            if c.getBusInfo(0, direction, 0, &mut bus) != kResultOk
                || !(bus.channelCount == 2
                    || request.instrument && direction == 1 && bus.channelCount == 1)
                || c.activateBus(0, direction, 0, 1) != kResultOk
            {
                return Err(
                    "Requires stereo VST3 effect buses or one mono/stereo instrument output".into(),
                );
            }
            plugin.mono = bus.channelCount == 1;
        }
        let mut setup = ProcessSetup {
            processMode: 0,
            symbolicSampleSize: 0,
            maxSamplesPerBlock: BLOCK as i32,
            sampleRate: request.rate as f64,
        };
        if p.setupProcessing(&mut setup) != kResultOk || c.setActive(1) != kResultOk {
            return Err("VST3 activation failed".into());
        }
        plugin.active = true;
        plugin.info.latency = p.getLatencySamples();
        plugin.info.check()?;
        if !processing_ok(p.setProcessing(1)) {
            return Err("VST3 refused processing".into());
        }
        plugin.started = true;
        Ok(Box::new(plugin))
    }
}
fn processing_ok(value: i32) -> bool {
    value == kResultOk || value == kNotImplemented
}
impl Processor for Instance {
    fn controls(&self) -> Result<Vec<Control>, String> {
        unsafe { controller::inspect(self) }
    }
    fn configure(&mut self, values: Arc<Vec<EffectValue>>, _: &[Control]) {
        self.changes = Some(controller::Changes::preset(&values));
        self.info.effect.parameters = values;
        self.pending = true;
    }
    fn edit(
        &mut self,
        hidden: bool,
        tick: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        unsafe {
            controller::show(self, hidden, tick)?;
            let writer = ComWrapper::new(Stream(Mutex::new(Cursor::new(Vec::new()))));
            if self
                .component
                .getState(writer.as_com_ref::<IBStream>().unwrap().as_ptr())
                != kResultOk
            {
                return Err("VST3 preset unavailable".into());
            }
            let data = writer.0.lock().map_err(err)?.get_ref().clone();
            Ok(data)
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
        let changes = if reset || self.pending {
            self.pending = false;
            self.changes.as_ref().map_or(null_mut(), |c| {
                c.as_com_ref::<IParameterChanges>().unwrap().as_ptr()
            })
        } else {
            null_mut()
        };
        self.run(input, reset, changes, notes)
    }
}
impl Instance {
    fn run(
        &mut self,
        input: &Audio,
        reset: bool,
        changes: *mut IParameterChanges,
        notes: &[NoteEvent],
    ) -> Result<Audio, String> {
        unsafe {
            if reset {
                self.processor.setProcessing(0);
                self.component.setActive(0);
                if self.component.setActive(1) != kResultOk
                    || !processing_ok(self.processor.setProcessing(1))
                {
                    return Err("VST3 reset failed".into());
                }
            }
            let mut src = [input.map(|a| a[0]), input.map(|a| a[1])];
            let mut dst = [[0f32; BLOCK]; 2];
            let mut a = src.each_mut().map(|ch| ch.as_mut_ptr());
            let mut b = dst.each_mut().map(|ch| ch.as_mut_ptr());
            let bus = |channels| AudioBusBuffers {
                numChannels: 2,
                silenceFlags: 0,
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: channels,
                },
            };
            let mut i = bus(a.as_mut_ptr());
            let mut o = bus(b.as_mut_ptr());
            if self.mono {
                o.numChannels = 1;
            }
            let events = self
                .instrument
                .then(|| ComWrapper::new(Events(notes.to_vec())));
            let mut block = ProcessData {
                processMode: 0,
                symbolicSampleSize: 0,
                numSamples: BLOCK as i32,
                numInputs: i32::from(!self.instrument),
                numOutputs: 1,
                inputs: if self.instrument { null_mut() } else { &mut i },
                outputs: &mut o,
                inputParameterChanges: changes,
                outputParameterChanges: null_mut(),
                inputEvents: events.as_ref().map_or(null_mut(), |e| {
                    e.as_com_ref::<IEventList>().unwrap().as_ptr()
                }),
                outputEvents: null_mut(),
                processContext: null_mut(),
            };
            if self.processor.process(&mut block) != kResultOk {
                return Err("VST3 processing error".into());
            }
            let right = usize::from(!self.mono);
            Ok(std::array::from_fn(|i| [dst[0][i], dst[right][i]]))
        }
    }
}
