use super::*;
use crate::model::STATE_LIMIT;
use libloading::Library;
use std::ffi::{c_char, c_void};
use std::io::{Cursor, Seek, SeekFrom};
use std::ptr::null_mut;
use std::sync::Mutex;
use vst3::{Class, ComPtr, ComWrapper, Steinberg::Vst::*, Steinberg::*};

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
    unsafe fn createInstance(&self, _: *mut TUID, _: *mut TUID, obj: *mut *mut c_void) -> tresult {
        if !obj.is_null() {
            *obj = null_mut();
        }
        kNoInterface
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
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            if let Ok(exit) = self
                .0
                .get::<unsafe extern "system" fn() -> bool>(b"ExitDll\0")
            {
                exit();
            }
        }
    }
}
struct Instance {
    info: Info,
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
pub(super) fn load(path: &Path, request: &Request) -> Result<Box<dyn Processor>, String> {
    let binary = if path.is_dir() {
        path.join("Contents/x86_64-win")
            .join(path.file_name().ok_or("Invalid bundle")?)
    } else {
        path.to_path_buf()
    };
    // VST3 objects and callbacks never cross the process boundary.
    unsafe {
        let library = Library::new(binary).map_err(err)?;
        if let Ok(init) = library.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") {
            if !init() {
                return Err("VST3 InitDll failed".into());
            }
        }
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
            let id = format!("VST3/{:02x?}", class.cid.map(|v| v as u8));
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
                state: Arc::default(),
                wet: 100,
                bypass: false,
            },
            latency: 0,
        };
        let mut plugin = Instance {
            info,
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
        if let Some(fx) = &request.effect {
            if !fx.state.is_empty() {
                let reader = ComWrapper::new(Stream(Mutex::new(Cursor::new((*fx.state).clone()))));
                if c.setState(reader.as_com_ref::<IBStream>().unwrap().as_ptr()) != kResultOk {
                    return Err("VST3 state rejected".into());
                }
            }
        }
        let writer = ComWrapper::new(Stream(Mutex::new(Cursor::new(Vec::new()))));
        if c.getState(writer.as_com_ref::<IBStream>().unwrap().as_ptr()) == kResultOk {
            plugin.info.effect.state = Arc::new(writer.0.lock().map_err(err)?.get_ref().clone());
        }
        if c.getBusCount(0, 0) != 1
            || c.getBusCount(0, 1) != 1
            || p.canProcessSampleSize(0) != kResultOk
        {
            return Err("Requires a 32-bit stereo VST3 effect with one input and output".into());
        }
        // Stereo speaker mask = left | right. A fixed stereo processor
        // may decline a bus change and still expose the correct layout.
        let (mut a, mut b) = (3, 3);
        p.setBusArrangements(&mut a, 1, &mut b, 1);
        for direction in [0, 1] {
            let mut bus: BusInfo = std::mem::zeroed();
            if c.getBusInfo(0, direction, 0, &mut bus) != kResultOk
                || bus.channelCount != 2
                || c.activateBus(0, direction, 0, 1) != kResultOk
            {
                return Err("VST3 stereo bus unavailable".into());
            }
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
    fn edit(
        &mut self,
        hidden: bool,
        tick: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        unsafe {
            // Only a unified component/controller can share edited state
            // directly. Do not claim to save a detached controller's edits.
            let controller = self
                .component
                .cast::<IEditController>()
                .ok_or("Separate VST3 controller not supported yet")?;
            let view = ComPtr::from_raw(controller.createView(c"editor".as_ptr()))
                .ok_or("No VST3 editor")?;
            let mut rect: ViewRect = std::mem::zeroed();
            if view.isPlatformTypeSupported(kPlatformTypeHWND) != kResultOk
                || view.getSize(&mut rect) != kResultOk
            {
                return Err("VST3 editor requires an embedded Win32 view".into());
            }
            let window = editor::Window::new(
                rect.right.saturating_sub(rect.left) as u32,
                rect.bottom.saturating_sub(rect.top) as u32,
            )?;
            if view.attached(window.0, kPlatformTypeHWND) != kResultOk {
                return Err("VST3 editor failed to attach".into());
            }
            let result = window.pump(hidden, tick);
            view.removed();
            result?;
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
    fn process(&mut self, input: &Audio, reset: bool) -> Result<Audio, String> {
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
            let mut block = ProcessData {
                processMode: 0,
                symbolicSampleSize: 0,
                numSamples: BLOCK as i32,
                numInputs: 1,
                numOutputs: 1,
                inputs: &mut i,
                outputs: &mut o,
                inputParameterChanges: null_mut(),
                outputParameterChanges: null_mut(),
                inputEvents: null_mut(),
                outputEvents: null_mut(),
                processContext: null_mut(),
            };
            if self.processor.process(&mut block) != kResultOk {
                return Err("VST3 processing error".into());
            }
            Ok(std::array::from_fn(|i| [dst[0][i], dst[1][i]]))
        }
    }
}
