//! One atomic snapshot per running editor. A separate lock survives file replacement.
//! An abnormal shutdown releases the OS lock but leaves the last complete snapshot.
use super::*;
use std::fs::{self, File};
use std::path::Path;
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const INTERVAL: Duration = Duration::from_secs(30);

struct Slot {
    path: PathBuf,
    lock: Option<File>,
}
impl Slot {
    fn claim(path: PathBuf) -> Result<Self, String> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(err)?;
        lock.try_lock().map_err(err)?;
        Ok(Self {
            path,
            lock: Some(lock),
        })
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.lock.take();
        if !self.path.exists() {
            let _ = fs::remove_file(self.path.with_extension("lock"));
        }
    }
}

pub(super) struct Recovery {
    slot: Slot,
    due: Option<Instant>,
    writer: Option<JoinHandle<Result<(), String>>>,
}
impl Recovery {
    pub fn open() -> Result<Self, String> {
        #[cfg(windows)]
        let home = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(not(windows))]
        let home = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
            .filter(|p| p.is_absolute());
        let home = home.ok_or("User data folder is unavailable")?;
        Self::new(&home.join("Music Project").join("Recovery"))
    }
    pub(super) fn new(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(err)?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_nanos();
        let path = dir.join(format!("snapshot-{time}-{}.music", std::process::id()));
        Ok(Self {
            slot: Slot::claim(path)?,
            due: None,
            writer: None,
        })
    }
    pub fn reserved(&self, path: &Path) -> bool {
        path.parent()
            .and_then(|dir| dir.canonicalize().ok())
            .is_some_and(|dir| {
                self.slot
                    .path
                    .parent()
                    .unwrap()
                    .canonicalize()
                    .is_ok_and(|base| base == dir)
            })
    }
    pub fn candidates(&self) -> Result<Vec<PathBuf>, String> {
        let mut files = vec![];
        for item in fs::read_dir(self.slot.path.parent().unwrap()).map_err(err)? {
            let item = item.map_err(err)?;
            let path = item.path();
            if !item.file_type().map_err(err)?.is_file()
                || !item.file_name().to_string_lossy().starts_with("snapshot-")
                || path.extension().is_none_or(|x| x != "music")
                || path == self.slot.path
                || Slot::claim(path.clone()).is_err()
            {
                continue;
            }
            let modified = item
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            files.push((modified, path));
        }
        files.sort();
        Ok(files.into_iter().map(|(_, path)| path).collect())
    }
    pub fn recover(&mut self, path: PathBuf) -> Result<Project, String> {
        #[cfg(windows)]
        if path.parent() != self.slot.path.parent()
            || !path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("snapshot-"))
            || path.extension().is_none_or(|s| s != "music")
            || !fs::symlink_metadata(&path).map_err(err)?.is_file()
        {
            return Err("Choose an available recovery snapshot.".into());
        }
        let slot = Slot::claim(path)?;
        let project = Project::load(&slot.path)?;
        // Opening a deferred snapshot can replace an active project. Only
        // retire its abandoned draft after validating and locking the target.
        #[cfg(not(windows))]
        self.finish()?;
        #[cfg(windows)]
        if let Err(e) = self.finish().and_then(|_| self.clear()) {
            self.changed();
            return Err(e);
        }
        self.slot = slot;
        Ok(project)
    }
    pub fn changed(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + INTERVAL);
    }
    pub fn poll(&mut self, project: &Project) -> Result<(), String> {
        if self.writer.as_ref().is_some_and(|job| job.is_finished()) {
            if let Err(e) = self.finish() {
                self.changed();
                return Err(e);
            }
        }
        if self.writer.is_none() && self.due.is_some_and(|when| Instant::now() >= when) {
            let file = self.slot.path.clone();
            let copy = project.clone();
            self.due = None;
            self.writer = Some(
                std::thread::Builder::new()
                    .name("recovery".into())
                    .spawn(move || copy.save(&file))
                    .map_err(err)?,
            );
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<(), String> {
        if let Some(writer) = self.writer.take() {
            writer.join().map_err(|_| "Recovery writer stopped")??;
        }
        Ok(())
    }
    pub fn clear(&mut self) -> Result<(), String> {
        self.due = None;
        // Never allow an outstanding write to resurrect a discarded or saved song.
        let result = self.finish();
        match fs::remove_file(&self.slot.path) {
            Ok(()) => result,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => result,
            Err(e) => Err(err(e)),
        }
    }
}
impl Drop for Recovery {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn failed_pending_write_during_restore_keeps_both_drafts_and_schedules_retry() {
        let dir = std::env::temp_dir().join(format!(
            "music-recovery-retry-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut current = Recovery::new(&dir).unwrap();
        let original = current.slot.path.clone();
        Project::demo().save(&original).unwrap();
        let other = dir.join("snapshot-earlier.music");
        Project::empty().save(&other).unwrap();
        current.writer = Some(std::thread::spawn(|| Err("Disk full".into())));
        assert_eq!(current.recover(other.clone()).unwrap_err(), "Disk full");
        assert_eq!(current.slot.path, original);
        assert!(current.due.is_some());
        assert_eq!(Project::load(&original).unwrap(), Project::demo());
        assert_eq!(current.candidates().unwrap(), vec![other.clone()]);
        assert_eq!(current.recover(other).unwrap(), Project::empty());
        assert!(!original.exists());
        assert!(current.due.is_none());
        current.clear().unwrap();
        drop(current);
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn only_abandoned_snapshots_are_offered_and_save_retires_pending_writes() {
        let dir = std::env::temp_dir().join(format!(
            "music-recovery-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut first = Recovery::new(&dir).unwrap();
        let mut second = Recovery::new(&dir).unwrap();
        let mut project = Project::demo();
        project.title = "Unsaved edits".into();
        first.changed();
        let due = first.due;
        first.changed();
        assert_eq!(first.due, due);
        first.poll(&project).unwrap();
        assert!(!first.slot.path.exists());
        first.due = Some(Instant::now());
        first.poll(&project).unwrap();
        first.finish().unwrap();
        assert!(second.candidates().unwrap().is_empty());
        drop(first);
        let path = second.candidates().unwrap().pop().unwrap();
        assert_eq!(second.recover(path).unwrap(), project);
        second.due = Some(Instant::now());
        second.poll(&Project::empty()).unwrap();
        second.clear().unwrap();
        drop(second);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir(dir).unwrap();
    }
}
