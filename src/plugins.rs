//! Read-only Windows plug-in discovery. Never execute a candidate library.
//! The child owns directory traversal and all parsing of third-party files.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Debug)]
pub struct Candidate {
    pub path: String,
    pub format: String,
    pub issue: Option<String>,
}
#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Catalog {
    pub entries: Vec<Candidate>,
    pub skipped: usize,
    pub truncated: bool,
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes directory junctions as well as symlinks.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

struct Module(fs::File);
impl Module {
    fn read<const N: usize>(&mut self, offset: u64) -> Result<[u8; N], String> {
        let mut data = [0; N];
        self.0
            .seek(SeekFrom::Start(offset))
            .and_then(|_| self.0.read_exact(&mut data))
            .map_err(|_| "Truncated module".to_string())?;
        Ok(data)
    }
    fn word(&mut self, offset: u64) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.read(offset)?))
    }
    fn dword(&mut self, offset: u64) -> Result<u64, String> {
        Ok(u32::from_le_bytes(self.read(offset)?) as u64)
    }

    // Resolve only the named exports in a 64-bit Portable Executable.
    // Use u64 file offsets throughout so malformed 32-bit fields cannot wrap.
    fn inspect(&mut self, entry: &[u8]) -> Result<(), String> {
        if self.read::<2>(0)? != *b"MZ" {
            return Err("Not a Windows module".into());
        }
        let pe = self.dword(60)?;
        if self.read::<4>(pe)? != *b"PE\0\0" {
            return Err("Invalid PE signature".into());
        }
        if self.word(pe + 4)? != 0x8664 || self.word(pe + 24)? != 0x20b {
            return Err("Requires a Windows x64 build".into());
        }
        let count = self.word(pe + 6)? as u64;
        let size = self.word(pe + 20)? as u64;
        if !(1..=96).contains(&count) || size < 120 || self.word(pe + 22)? & 0x2000 == 0 {
            return Err("Invalid DLL header".into());
        }
        let header = pe + 24;
        let export = self.dword(header + 112)?;
        if self.dword(header + 108)? == 0 || export == 0 {
            return Err("No export directory".into());
        }
        let mut sections = Vec::new();
        for index in 0..count {
            let at = header + size + index * 40;
            sections.push((
                self.dword(at + 12)?,
                self.dword(at + 16)?,
                self.dword(at + 20)?,
            ));
        }
        let offset = |rva: u64, len: u64| {
            sections
                .iter()
                .find_map(|&(base, size, start)| {
                    if rva >= base && rva + len <= base + size {
                        Some(start + (rva - base))
                    } else {
                        None
                    }
                })
                .ok_or_else(|| "Invalid export address".to_string())
        };
        let dir = offset(export, 40)?;
        let names = self.dword(dir + 24)?;
        if names > 65536 {
            return Err("Too many named exports".into());
        }
        if names > 0 {
            let table = offset(self.dword(dir + 32)?, names * 4)?;
            // PE names are sorted. Inspect at most 17 names even in a large DLL.
            let (mut lo, mut hi) = (0, names);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let rva = self.dword(table + mid * 4)?;
                let mut name = Vec::with_capacity(entry.len() + 1);
                for i in 0..=entry.len() {
                    let [byte] = self.read::<1>(offset(rva + i as u64, 1)?)?;
                    if byte == 0 {
                        break;
                    }
                    name.push(byte);
                }
                match name.as_slice().cmp(entry) {
                    std::cmp::Ordering::Equal => return Ok(()),
                    std::cmp::Ordering::Less => lo = mid + 1,
                    std::cmp::Ordering::Greater => hi = mid,
                }
            }
        }
        Err(format!("Missing {}", String::from_utf8_lossy(entry)))
    }
}

fn probe(path: &Path, vst: bool, dir: bool) -> Result<(), String> {
    let mut binary = path.to_owned();
    if dir {
        if !vst {
            return Err("Expected a CLAP file".into());
        }
        for part in [
            std::ffi::OsStr::new("Contents"),
            std::ffi::OsStr::new("x86_64-win"),
            path.file_name().unwrap_or_default(),
        ] {
            binary.push(part);
            let meta =
                fs::symlink_metadata(&binary).map_err(|_| "Missing Windows x64 bundle module")?;
            if linked(&meta) {
                return Err("Skipped linked bundle path".into());
            }
        }
    }
    let file = fs::File::open(binary).map_err(|e| e.to_string())?;
    Module(file).inspect(if vst {
        b"GetPluginFactory"
    } else {
        b"clap_entry"
    })
}

pub fn discover(paths: Vec<PathBuf>) -> Catalog {
    let mut result = Catalog::default();
    let mut todo: Vec<_> = paths.into_iter().map(|p| (p, 0)).collect();
    let mut remaining = 50000;
    while let Some((path, depth)) = todo.pop() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            result.skipped += 1;
            continue;
        };
        if linked(&meta) {
            result.skipped += 1;
            continue;
        }
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        let vst = ext.eq_ignore_ascii_case("vst3");
        if vst || ext.eq_ignore_ascii_case("clap") {
            if result.entries.len() >= 4096 {
                result.truncated = true;
                break;
            }
            result.entries.push(Candidate {
                format: if vst { "VST3" } else { "CLAP" }.into(),
                path: path.to_string_lossy().into_owned(),
                issue: probe(&path, vst, meta.is_dir()).err(),
            });
        } else if meta.is_dir() {
            if depth >= 16 {
                result.truncated = true;
                continue;
            }
            let Ok(entries) = fs::read_dir(&path) else {
                result.skipped += 1;
                continue;
            };
            for item in entries {
                if remaining == 0 {
                    result.truncated = true;
                    break;
                }
                remaining -= 1;
                if let Ok(entry) = item {
                    todo.push((entry.path(), depth + 1));
                } else {
                    result.skipped += 1;
                }
            }
        }
    }
    result.entries.sort_by(|a, b| a.path.cmp(&b.path));
    result.entries.dedup_by(|a, b| a.path == b.path);
    result
}

pub fn scan(exe: &Path, paths: &[PathBuf], cancel: &AtomicBool) -> Result<Catalog, String> {
    if paths.is_empty() {
        return Err("Choose a folder to scan.".into());
    }
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .arg("--scan-plugins")
        .args(paths)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    // Drain concurrently so a catalog larger than the pipe cannot deadlock.
    let reader = std::thread::spawn(move || {
        let mut data = Vec::new();
        stdout
            .take(16 * 1024 * 1024)
            .read_to_end(&mut data)
            .map(|_| data)
    });
    let started = Instant::now();
    loop {
        let cancelled = cancel.load(Relaxed);
        if cancelled || started.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled {
                "Scan cancelled."
            } else {
                "Scan timed out."
            }
            .into());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("Scanner exited unexpectedly.".into()),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    }
    let bytes = reader
        .join()
        .map_err(|_| "Scanner reader stopped.")?
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|_| "Invalid or oversized scan results.".into())
}
