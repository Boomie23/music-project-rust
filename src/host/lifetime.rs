//! Windows process lifetime and transport. A job controls cleanup only.
//! A trusted plug-in still runs with the user's permissions.
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle},
    process::Child,
    ptr::null,
};
use windows_sys::Win32::System::{Console::*, JobObjects::*};

pub(super) fn attach(child: &Child) -> io::Result<OwnedHandle> {
    // This unnamed job has a single, non-inheritable owner in the DAW.
    // Windows closes it even if the DAW exits without running destructors.
    unsafe {
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of_val(&info) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

pub(super) fn private_streams() -> io::Result<(File, File)> {
    // Do this in the single-threaded helper before loading the DLL. Keep
    // binary IPC separate from any console messages printed by a plug-in.
    let reader = io::stdin().as_handle().try_clone_to_owned()?;
    let writer = io::stdout().as_handle().try_clone_to_owned()?;
    for std_id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE] {
        let device = OpenOptions::new().read(true).write(true).open("NUL")?;
        if unsafe { SetStdHandle(std_id, device.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // The process now owns this standard handle for its remaining life.
        let _ = device.into_raw_handle();
    }
    Ok((File::from(reader), File::from(writer)))
}
