//! Messages travel between the component, controller and editor in the
//! helper. VST3 borrows attribute data until the next mutation or release.
use super::*;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use IAttributeList_::AttrID;

pub(super) unsafe fn create(cid: *mut TUID, iid: *mut TUID, out: *mut *mut c_void) -> tresult {
    if out.is_null() || cid.is_null() || iid.is_null() {
        return kInvalidArgument;
    }
    *out = null_mut();
    if *cid != *iid {
        return kNoInterface;
    }
    if *cid == IMessage_iid {
        let msg = ComWrapper::new(Message {
            name: Mutex::default(),
            attributes: ComWrapper::new(Attributes::default()),
        });
        *out = msg.to_com_ptr::<IMessage>().unwrap().into_raw().cast();
    } else if *cid == IAttributeList_iid {
        *out = ComWrapper::new(Attributes::default())
            .to_com_ptr::<IAttributeList>()
            .unwrap()
            .into_raw()
            .cast();
    } else {
        return kNoInterface;
    }
    kResultOk
}

struct Message {
    name: Mutex<CString>,
    attributes: ComWrapper<Attributes>,
}
impl Class for Message {
    type Interfaces = (IMessage,);
}
impl IMessageTrait for Message {
    unsafe fn getMessageID(&self) -> FIDString {
        self.name
            .lock()
            .map_or(std::ptr::null(), |name| name.as_ptr())
    }
    unsafe fn setMessageID(&self, id: FIDString) {
        if let Ok(mut name) = self.name.lock() {
            *name = if id.is_null() {
                CString::default()
            } else {
                CStr::from_ptr(id).to_owned()
            };
        }
    }
    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        self.attributes
            .as_com_ref::<IAttributeList>()
            .unwrap()
            .as_ptr()
    }
}
enum Value {
    Number(i64),
    Float(f64),
    Text(Vec<u16>),
    Data(Vec<u8>),
}
impl Value {
    fn len(&self) -> usize {
        match self {
            Self::Text(s) => s.len() * 2,
            Self::Data(b) => b.len(),
            _ => 8,
        }
    }
}
#[derive(Default)]
struct Attributes(Mutex<BTreeMap<Vec<u8>, Value>>);
impl Class for Attributes {
    type Interfaces = (IAttributeList,);
}
impl Attributes {
    unsafe fn set(&self, id: AttrID, value: Value) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        let key = CStr::from_ptr(id).to_bytes();
        let Ok(mut attrs) = self.0.lock() else {
            return kResultFalse;
        };
        let total: usize = attrs
            .iter()
            .filter(|(k, _)| k.as_slice() != key)
            .map(|(k, v)| k.len() + v.len())
            .sum();
        if key.len() > 1024
            || total + key.len() + value.len() > STATE_LIMIT
            || (attrs.len() >= 1024 && !attrs.contains_key(key))
        {
            return kResultFalse;
        }
        attrs.insert(key.to_vec(), value);
        kResultOk
    }
    unsafe fn get(&self, id: AttrID, read: impl FnOnce(&Value) -> bool) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        let Ok(attrs) = self.0.lock() else {
            return kResultFalse;
        };
        if attrs.get(CStr::from_ptr(id).to_bytes()).is_some_and(read) {
            kResultOk
        } else {
            kResultFalse
        }
    }
}
impl IAttributeListTrait for Attributes {
    unsafe fn setInt(&self, id: AttrID, value: i64) -> tresult {
        self.set(id, Value::Number(value))
    }
    unsafe fn getInt(&self, id: AttrID, out: *mut i64) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        self.get(id, |v| {
            if let Value::Number(n) = v {
                *out = *n;
                true
            } else {
                false
            }
        })
    }
    unsafe fn setFloat(&self, id: AttrID, value: f64) -> tresult {
        self.set(id, Value::Float(value))
    }
    unsafe fn getFloat(&self, id: AttrID, out: *mut f64) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        self.get(id, |v| {
            if let Value::Float(n) = v {
                *out = *n;
                true
            } else {
                false
            }
        })
    }
    unsafe fn setString(&self, id: AttrID, s: *const TChar) -> tresult {
        if s.is_null() {
            return kInvalidArgument;
        }
        for n in 0..STATE_LIMIT / 2 {
            if *s.add(n) == 0 {
                return self.set(id, Value::Text(std::slice::from_raw_parts(s, n).to_vec()));
            }
        }
        kInvalidArgument
    }
    unsafe fn getString(&self, id: AttrID, out: *mut TChar, bytes: u32) -> tresult {
        if out.is_null() || bytes < 2 {
            return kInvalidArgument;
        }
        self.get(id, |v| {
            let Value::Text(s) = v else {
                return false;
            };
            let count = s.len().min(bytes as usize / 2 - 1);
            std::ptr::copy_nonoverlapping(s.as_ptr(), out, count);
            *out.add(count) = 0;
            count == s.len()
        })
    }
    unsafe fn setBinary(&self, id: AttrID, data: *const c_void, bytes: u32) -> tresult {
        let len = bytes as usize;
        if len > STATE_LIMIT || data.is_null() && len > 0 {
            return kInvalidArgument;
        }
        let data = if len == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(data.cast(), len).to_vec()
        };
        self.set(id, Value::Data(data))
    }
    unsafe fn getBinary(&self, id: AttrID, out: *mut *const c_void, bytes: *mut u32) -> tresult {
        if out.is_null() || bytes.is_null() {
            return kInvalidArgument;
        }
        self.get(id, |v| {
            let Value::Data(data) = v else {
                return false;
            };
            *out = data.as_ptr().cast();
            *bytes = data.len() as u32;
            true
        })
    }
}

#[test]
fn message_attributes_copy_binary_and_bound_utf16_writes() {
    unsafe {
        let mut raw = null_mut();
        let mut class = IMessage_iid;
        let mut interface = IMessage_iid;
        assert_eq!(create(&mut class, &mut interface, &mut raw), kResultOk);
        let message = ComPtr::<IMessage>::from_raw(raw.cast()).unwrap();
        message.setMessageID(c"parameter".as_ptr());
        assert_eq!(CStr::from_ptr(message.getMessageID()), c"parameter");
        let attrs = vst3::ComRef::from_raw(message.getAttributes()).unwrap();
        let key = c"name".as_ptr();
        let string = [0x3b1, 0x3b2, 0];
        assert_eq!(attrs.setString(key, string.as_ptr()), kResultOk);
        let mut out = [55; 4];
        assert_eq!(attrs.getString(key, out.as_mut_ptr(), 4), kResultFalse);
        assert_eq!(out, [0x3b1, 0, 55, 55]);
        assert_eq!(attrs.getString(key, out.as_mut_ptr(), 6), kResultOk);
        assert_eq!(out, [0x3b1, 0x3b2, 0, 55]);
        let mut bin = [1u8, 0, 255];
        assert_eq!(attrs.setBinary(key, bin.as_ptr().cast(), 3), kResultOk);
        bin.fill(0);
        let mut data = std::ptr::null();
        let mut len = 0;
        assert_eq!(attrs.getBinary(key, &mut data, &mut len), kResultOk);
        assert_eq!(len, 3);
        assert_eq!(
            std::slice::from_raw_parts(data.cast::<u8>(), 3),
            [1, 0, 255]
        );
        assert_eq!(attrs.getInt(key, &mut 0), kResultFalse);
        assert_eq!(attrs.setBinary(key, std::ptr::null(), 1), kInvalidArgument);
        assert_eq!(
            attrs.setBinary(key, bin.as_ptr().cast(), u32::MAX),
            kInvalidArgument
        );
    }
}
