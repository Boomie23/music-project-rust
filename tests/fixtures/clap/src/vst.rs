//! Test-only zero-input instrument. Output encodes velocity and MIDI channel.
use std::ffi::c_void;
use std::sync::Mutex;
use vst3::{Class, ComWrapper, Steinberg::Vst::*, Steinberg::*};

struct Probe(Mutex<[f32; 2]>);
impl Class for Probe {
    type Interfaces = (IComponent, IAudioProcessor);
}
impl IPluginBaseTrait for Probe {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult {
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        kResultOk
    }
}
impl IComponentTrait for Probe {
    unsafe fn getControllerClassId(&self, _: *mut TUID) -> tresult {
        kResultFalse
    }
    unsafe fn setIoMode(&self, _: IoMode) -> tresult {
        kResultOk
    }
    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        i32::from(matches!((media, dir), (0, 1) | (1, 0)))
    }
    unsafe fn getBusInfo(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: i32,
        bus: *mut BusInfo,
    ) -> tresult {
        if index != 0 || self.getBusCount(media, dir) == 0 {
            return kInvalidArgument;
        }
        (*bus).channelCount = if media == 0 { 2 } else { 16 };
        kResultOk
    }
    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }
    unsafe fn activateBus(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: i32,
        _: TBool,
    ) -> tresult {
        if index == 0 && self.getBusCount(media, dir) > 0 {
            kResultOk
        } else {
            kInvalidArgument
        }
    }
    unsafe fn setActive(&self, _: TBool) -> tresult {
        *self.0.lock().unwrap() = [0.; 2];
        kResultOk
    }
    unsafe fn setState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }
    unsafe fn getState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }
}
impl IAudioProcessorTrait for Probe {
    unsafe fn setBusArrangements(
        &self,
        _: *mut SpeakerArrangement,
        ni: i32,
        _: *mut SpeakerArrangement,
        no: i32,
    ) -> tresult {
        if ni == 0 && no == 1 {
            kResultOk
        } else {
            kResultFalse
        }
    }
    unsafe fn getBusArrangement(
        &self,
        _: BusDirection,
        _: i32,
        a: *mut SpeakerArrangement,
    ) -> tresult {
        *a = 3;
        kResultOk
    }
    unsafe fn canProcessSampleSize(&self, n: i32) -> tresult {
        if n == 0 {
            kResultOk
        } else {
            kResultFalse
        }
    }
    unsafe fn getLatencySamples(&self) -> u32 {
        0
    }
    unsafe fn setupProcessing(&self, _: *mut ProcessSetup) -> tresult {
        kResultOk
    }
    unsafe fn setProcessing(&self, _: TBool) -> tresult {
        kResultOk
    }
    unsafe fn getTailSamples(&self) -> u32 {
        0
    }
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        let b = &*data;
        if b.numInputs != 0 || b.numOutputs != 1 || b.inputEvents.is_null() {
            return kResultFalse;
        }
        let list = b.inputEvents;
        let mut state = self.0.lock().unwrap();
        let mut at = 0;
        let count = ((*(*list).vtbl).getEventCount)(list);
        for i in 0..b.numSamples {
            while at < count {
                let mut e: Event = std::mem::zeroed();
                if ((*(*list).vtbl).getEvent)(list, at, &mut e) != kResultOk {
                    return kResultFalse;
                }
                if e.sampleOffset > i {
                    break;
                }
                *state = if e.r#type == 0 {
                    [
                        e.__field0.noteOn.velocity,
                        e.__field0.noteOn.channel as f32 / 16.,
                    ]
                } else {
                    [0.; 2]
                };
                at += 1;
            }
            for ch in 0..2 {
                *(*(*b.outputs).__field0.channelBuffers32.add(ch)).add(i as usize) = state[ch];
            }
        }
        kResultOk
    }
}
struct Factory;
impl Class for Factory {
    type Interfaces = (IPluginFactory,);
}
impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, _: *mut PFactoryInfo) -> tresult {
        kNotImplemented
    }
    unsafe fn countClasses(&self) -> i32 {
        1
    }
    unsafe fn getClassInfo(&self, index: i32, dst: *mut PClassInfo) -> tresult {
        if index != 0 {
            return kInvalidArgument;
        }
        let mut info: PClassInfo = std::mem::zeroed();
        info.cid = [44; 16];
        for (a, b) in info.category.iter_mut().zip(b"Audio Module Class") {
            *a = *b as _;
        }
        for (a, b) in info.name.iter_mut().zip(b"Note test") {
            *a = *b as _;
        }
        dst.write(info);
        kResultOk
    }
    unsafe fn createInstance(&self, _: FIDString, id: FIDString, out: *mut *mut c_void) -> tresult {
        let p = ComWrapper::new(Probe(Mutex::new([0.; 2])))
            .to_com_ptr::<FUnknown>()
            .unwrap();
        let ptr = p.as_ptr();
        ((*(*ptr).vtbl).queryInterface)(ptr, id as *mut TUID, out)
    }
}
#[no_mangle]
pub extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .unwrap()
        .into_raw()
}
