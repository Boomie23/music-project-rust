//! Protect the helper protocol from plug-in console output and reap orphan hosts.
use std::{
    fs::{File, OpenOptions},
    io,
    os::fd::{AsFd, AsRawFd},
    time::Duration,
};

pub(super) const OWNER: &str = "MUSIC_PROJECT_HOST_OWNER";

pub(super) fn private_streams() -> io::Result<(File, File)> {
    let owner = std::env::var(OWNER)
        .ok()
        .and_then(|id| id.parse::<libc::pid_t>().ok())
        .filter(|&id| id > 0 && id == unsafe { libc::getppid() })
        .ok_or_else(|| io::Error::other("Missing DAW parent process"))?;

    // Duplicate the original pipes with close-on-exec before loading native
    // code. A plug-in is then free to use ordinary stdin/stdout.
    let reader = io::stdin().as_fd().try_clone_to_owned()?;
    let writer = io::stdout().as_fd().try_clone_to_owned()?;
    let null = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")?;
    for fd in [libc::STDIN_FILENO, libc::STDOUT_FILENO] {
        if unsafe { libc::dup2(null.as_raw_fd(), fd) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }

    // Linux parent-death signals follow the specific spawning thread. Our
    // setup thread normally exits once the live host is ready. Watch the
    // parent process instead, even while a plug-in is stuck in a destructor.
    std::thread::Builder::new()
        .name("host-owner".into())
        .spawn(move || loop {
            if unsafe { libc::getppid() } != owner {
                unsafe { libc::_exit(1) }
            }
            std::thread::sleep(Duration::from_millis(100));
        })?;
    Ok((File::from(reader), File::from(writer)))
}
