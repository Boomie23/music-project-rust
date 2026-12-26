//! The editor instance lives entirely on the helper's main thread. A split
//! controller must be initialized and terminated independently of its DSP.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Handler(Mutex<BTreeMap<ParamID, ParamValue>>);
impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, _: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn endEdit(&self, _: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        if !(0.0..=1.0).contains(&value) {
            return kInvalidArgument;
        }
        let Ok(mut queue) = self.0.lock() else {
            return kResultFalse;
        };
        if queue.len() >= 4096 && !queue.contains_key(&id) {
            return kResultFalse;
        }
        queue.insert(id, value);
        kResultOk
    }
    unsafe fn restartComponent(&self, _: i32) -> tresult {
        kNotImplemented
    }
}

// One normalized value per edited control at the start of the next silent
// editor block. These host input queues are read-only to the processor.
struct Point(ParamID, ParamValue);
impl Class for Point {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Point {
    unsafe fn getParameterId(&self) -> ParamID {
        self.0
    }
    unsafe fn getPointCount(&self) -> i32 {
        1
    }
    unsafe fn getPoint(&self, n: i32, offset: *mut i32, out: *mut ParamValue) -> tresult {
        if n != 0 || offset.is_null() || out.is_null() {
            return kInvalidArgument;
        }
        *offset = 0;
        *out = self.1;
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, _: ParamValue, _: *mut i32) -> tresult {
        kNotImplemented
    }
}
pub(super) struct Changes(Vec<ComWrapper<Point>>);
impl Changes {
    pub(super) fn preset(values: &[EffectValue]) -> ComWrapper<Self> {
        ComWrapper::new(Self(
            values
                .iter()
                .map(|v| ComWrapper::new(Point(v.id, v.normalized)))
                .collect(),
        ))
    }
}
impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}
impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.0.len() as i32
    }
    unsafe fn getParameterData(&self, n: i32) -> *mut IParamValueQueue {
        self.0.get(n as usize).map_or(null_mut(), |p| {
            p.as_com_ref::<IParamValueQueue>().unwrap().as_ptr()
        })
    }
    unsafe fn addParameterData(&self, _: *const ParamID, _: *mut i32) -> *mut IParamValueQueue {
        null_mut()
    }
}

struct Frame(*mut c_void);
impl Class for Frame {
    type Interfaces = (IPlugFrame,);
}
impl IPlugFrameTrait for Frame {
    unsafe fn resizeView(&self, view: *mut IPlugView, size: *mut ViewRect) -> tresult {
        let (Some(view), Some(rect)) = (vst3::ComRef::from_raw(view), size.as_ref()) else {
            return kInvalidArgument;
        };
        let (w, h) = dimensions(rect);
        if !editor::Window::resize(self.0, w, h) {
            return kResultFalse;
        }
        view.onSize(size)
    }
}
fn dimensions(rect: &ViewRect) -> (u32, u32) {
    (
        rect.right.saturating_sub(rect.left) as u32,
        rect.bottom.saturating_sub(rect.top) as u32,
    )
}
struct Controller {
    edit: ComPtr<IEditController>,
    separate: bool,
    handler: ComWrapper<Handler>,
    connections: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
}
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            if let Some((a, b)) = self.connections.take() {
                b.disconnect(a.as_ptr());
                a.disconnect(b.as_ptr());
            }
            self.edit.setComponentHandler(null_mut());
            if self.separate {
                self.edit.terminate();
            }
        }
    }
}
impl Controller {
    unsafe fn open(instance: &Instance) -> Result<Self, String> {
        let c = &instance.component;
        let (edit, separate) = if let Some(ctrl) = c.cast::<IEditController>() {
            (ctrl, false)
        } else {
            let mut cid = [0; 16];
            let mut raw = null_mut();
            if c.getControllerClassId(&mut cid) != kResultOk
                || instance._factory.createInstance(
                    cid.as_ptr(),
                    IEditController_iid.as_ptr(),
                    &mut raw,
                ) != kResultOk
            {
                return Err("No VST3 editor controller".into());
            }
            let ctrl =
                ComPtr::<IEditController>::from_raw(raw.cast()).ok_or("Missing controller")?;
            if ctrl.initialize(
                instance
                    ._context
                    .as_com_ref::<IHostApplication>()
                    .unwrap()
                    .as_ptr()
                    .cast(),
            ) != kResultOk
            {
                return Err("Could not initialize VST3 controller".into());
            }
            (ctrl, true)
        };
        let mut controller = Self {
            edit,
            separate,
            handler: ComWrapper::new(Handler::default()),
            connections: None,
        };
        let edit = &controller.edit;
        if !processing_ok(
            edit.setComponentHandler(
                controller
                    .handler
                    .as_com_ref::<IComponentHandler>()
                    .unwrap()
                    .as_ptr(),
            ),
        ) {
            return Err("VST3 rejected the component handler".into());
        }
        if separate {
            if let (Some(a), Some(b)) = (
                c.cast::<IConnectionPoint>(),
                edit.cast::<IConnectionPoint>(),
            ) {
                if a.connect(b.as_ptr()) != kResultOk {
                    return Err("VST3 component connection failed".into());
                }
                if b.connect(a.as_ptr()) != kResultOk {
                    a.disconnect(b.as_ptr());
                    return Err("VST3 controller connection failed".into());
                }
                controller.connections = Some((a, b));
            }
            let state = &instance.info.effect.state;
            if !state.is_empty() {
                let reader =
                    ComWrapper::new(Stream(Mutex::new(Cursor::new(state.as_ref().clone()))));
                if !processing_ok(
                    edit.setComponentState(reader.as_com_ref::<IBStream>().unwrap().as_ptr()),
                ) {
                    return Err("VST3 controller rejected preset".into());
                }
            }
        }
        for value in instance.info.effect.parameters.iter() {
            edit.setParamNormalized(value.id, value.normalized);
        }
        Ok(controller)
    }

    fn flush(&self, instance: &mut Instance) -> Result<(), String> {
        let pending = std::mem::take(&mut *self.handler.0.lock().map_err(err)?);
        if pending.is_empty() {
            instance.process(&SILENCE, false)?;
            return Ok(());
        }
        let mut points = Vec::with_capacity(pending.len());
        for (id, value) in pending {
            unsafe {
                self.edit.setParamNormalized(id, value);
            }
            points.push(ComWrapper::new(Point(id, value)));
        }
        let changes = ComWrapper::new(Changes(points));
        instance.run(
            &SILENCE,
            false,
            changes.as_com_ref::<IParameterChanges>().unwrap().as_ptr(),
            &[],
        )?;
        Ok(())
    }
}

pub(super) unsafe fn inspect(instance: &Instance) -> Result<Vec<Control>, String> {
    use ParameterInfo_::ParameterFlags_::*;
    let controller = Controller::open(instance)?;
    let edit = &controller.edit;
    let mut list = Vec::new();
    for index in 0..edit.getParameterCount().min(8192) {
        let mut info: ParameterInfo = std::mem::zeroed();
        if edit.getParameterInfo(index, &mut info) != kResultOk
            || info.flags & (kIsBypass | kIsHidden | kIsProgramChange | kIsReadOnly) != 0
        {
            continue;
        }
        let n = info
            .title
            .iter()
            .position(|&x| x == 0)
            .unwrap_or(info.title.len());
        let c = Control {
            id: info.id,
            name: String::from_utf16_lossy(&info.title[..n]),
            value: edit.getParamNormalized(info.id),
            default: info.defaultNormalizedValue,
            min: 0.,
            max: 1.,
            steps: info.stepCount.max(0) as u32,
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
pub(super) unsafe fn show(
    instance: &mut Instance,
    hidden: bool,
    tick: &mut dyn FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let controller = Controller::open(instance)?;
    let view =
        ComPtr::from_raw(controller.edit.createView(c"editor".as_ptr())).ok_or("No VST3 editor")?;
    let mut rect: ViewRect = std::mem::zeroed();
    #[cfg(windows)]
    let platform = kPlatformTypeHWND;
    #[cfg(target_os = "linux")]
    let platform = kPlatformTypeX11EmbedWindowID;
    if view.isPlatformTypeSupported(platform) != kResultOk || view.getSize(&mut rect) != kResultOk {
        return Err("No compatible embedded VST3 view. Try Controls.".into());
    }
    let (w, h) = dimensions(&rect);
    let window = editor::Window::new(w, h)?;
    let frame = ComWrapper::new(Frame(window.0));
    view.setFrame(frame.as_com_ref::<IPlugFrame>().unwrap().as_ptr());
    if view.attached(window.0, platform) != kResultOk {
        view.setFrame(null_mut());
        return Err("VST3 editor failed to attach".into());
    }
    let result = window.pump(hidden, || {
        tick()?;
        controller.flush(instance)?;
        Ok(true)
    });
    view.removed();
    view.setFrame(null_mut());
    result?;
    controller.flush(instance)
}

#[test]
fn invalid_vst_edits_never_displace_the_latest_valid_value() {
    let handler = Handler::default();
    unsafe {
        assert_eq!(handler.performEdit(10, 0.2), kResultOk);
        assert_eq!(handler.performEdit(10, 0.7), kResultOk);
        for bad in [f64::NAN, -0.1, 1.01, f64::INFINITY] {
            assert_eq!(handler.performEdit(10, bad), kInvalidArgument);
        }
        let pending = handler.0.lock().unwrap();
        assert_eq!(pending.len(), 1);
        let changes = Changes(vec![ComWrapper::new(Point(10, pending[&10]))]);
        assert!(changes.getParameterData(-1).is_null());
        let point = vst3::ComRef::from_raw(changes.getParameterData(0)).unwrap();
        let (mut offset, mut value) = (-1, 0.);
        assert_eq!(point.getPoint(1, &mut offset, &mut value), kInvalidArgument);
        assert_eq!(point.getPoint(0, &mut offset, &mut value), kResultOk);
        assert_eq!((point.getParameterId(), offset, value), (10, 0, 0.7));
    }
}
