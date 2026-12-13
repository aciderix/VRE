//! Project files on disk.
//!
//! A writer holds an exclusive lock on a sidecar file while it reads, changes
//! and replaces a project, so concurrent edits are applied one after another
//! instead of silently overwriting each other. A long-lived editor remembers
//! the fingerprint of the bytes it loaded and refuses to save over a file
//! that changed since. Replacement is atomic: readers see the old or the new
//! file, never a partial one.
use crate::{Error, ErrorCode, Project, Result};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Largest project, VCL source or JSON input read from disk.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// How long a writer waits for another writer before reporting `busy`.
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// SHA-256 of the exact bytes of a stored file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
    pub fn hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// An exclusive advisory lock on `.NAME.vre-lock` beside the locked file.
/// Dropping the guard releases it; so does the operating system if the
/// process ends. The empty lock file stays in place on purpose: deleting it
/// could let two writers lock different files with the same name.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// Wait up to ten seconds for exclusive access to `path`.
pub fn lock(path: &Path) -> Result<Lock> {
    let name = path
        .file_name()
        .ok_or_else(|| Error::invalid("expected a file path").with_target(shown(path)))?;
    let sidecar = parent(path).join(format!(".{}.vre-lock", name.to_string_lossy()));
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&sidecar)
        .map_err(|e| Error::io(&sidecar, &e))?;
    let start = Instant::now();
    let mut pause = Duration::from_millis(2);
    loop {
        match file.try_lock() {
            Ok(()) => {
                let waited = start.elapsed();
                if waited > Duration::from_millis(2) {
                    tracing::debug!(target: "vre::storage", path = %path.display(),
                        waited_ms = waited.as_secs_f64() * 1000.0, "waited for project lock");
                }
                return Ok(Lock { _file: file });
            }
            Err(TryLockError::WouldBlock) if start.elapsed() < LOCK_TIMEOUT => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => {
                tracing::warn!(target: "vre::storage", path = %path.display(), "project lock busy");
                return Err(Error::new(
                    ErrorCode::Busy,
                    format!("{} is locked by another writer", path.display()),
                )
                .with_target(shown(path))
                .with_hint("retry once the other edit has finished"));
            }
            Err(TryLockError::Error(e)) => return Err(Error::io(&sidecar, &e)),
        }
    }
}

/// Read at most [`MAX_BYTES`] from a file.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
        .map_err(|e| Error::io(path, &e))?;
    if bytes.len() > MAX_BYTES {
        return Err(
            Error::limit(format!("{} exceeds 32 MiB", path.display())).with_target(shown(path))
        );
    }
    Ok(bytes)
}

/// Read and parse a JSON file of at most [`MAX_BYTES`].
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read_bytes(path)?)
        .map_err(|e| Error::invalid(format!("{}: {e}", path.display())).with_target(shown(path)))
}

/// Replace `path` by renaming a synced sibling file over it. A failure
/// before the rename leaves the previous file intact. On Unix the directory
/// is synced too, so a completed rename survives a crash.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let dir = parent(path);
    let (temp, mut file) = loop {
        let temp = dir.join(format!(
            ".vre-{}-{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        match File::create_new(&temp) {
            Ok(f) => break (temp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(path, &e)),
        }
    };
    let result = file
        .write_all(data)
        .and_then(|_| file.sync_all())
        .and_then(|_| {
            drop(file);
            std::fs::rename(&temp, path)
        });
    if let Err(e) = result {
        let _ = std::fs::remove_file(temp);
        return Err(Error::io(path, &e));
    }
    #[cfg(unix)]
    if let Ok(directory) = File::open(dir) {
        // Durability only: the rename itself has already succeeded.
        let _ = directory.sync_all();
    }
    Ok(())
}

/// A project file opened for editing. See the module documentation.
#[derive(Debug)]
pub struct ProjectFile {
    path: PathBuf,
    seen: Option<Fingerprint>,
}

impl ProjectFile {
    /// Read a VCL program or a saved project and remember its exact bytes.
    pub fn open(path: &Path) -> Result<(Self, Project)> {
        let bytes = read_bytes(path)?;
        let project = Project::from_bytes(&bytes)?;
        let file = Self {
            path: path.to_owned(),
            seen: Some(Fingerprint::of(&bytes)),
        };
        Ok((file, project))
    }

    /// Write a new project. Refuses to replace an existing file, even one
    /// created by another process an instant earlier.
    pub fn create(path: &Path, project: &Project) -> Result<Self> {
        let _lock = lock(path)?;
        if path.try_exists().map_err(|e| Error::io(path, &e))? {
            return Err(
                Error::exists(format!("refusing to replace {}", path.display()))
                    .with_target(shown(path)),
            );
        }
        let bytes = project.to_bytes()?;
        write_atomic(path, &bytes)?;
        Ok(Self {
            path: path.to_owned(),
            seen: Some(Fingerprint::of(&bytes)),
        })
    }

    /// Replace whatever is at `path`, as an explicit "save as" does.
    pub fn save_as(path: &Path, project: &Project) -> Result<Self> {
        let _lock = lock(path)?;
        let bytes = project.to_bytes()?;
        write_atomic(path, &bytes)?;
        Ok(Self {
            path: path.to_owned(),
            seen: Some(Fingerprint::of(&bytes)),
        })
    }

    /// Save only if the file still holds the bytes this session loaded or
    /// last saved. Otherwise report a `conflict` and leave the file alone.
    pub fn save(&mut self, project: &Project) -> Result<()> {
        let _lock = lock(&self.path)?;
        let current = match read_bytes(&self.path) {
            Ok(bytes) => Some(Fingerprint::of(&bytes)),
            Err(error) if error.code == ErrorCode::NotFound => None,
            Err(error) => return Err(error),
        };
        if current != self.seen {
            tracing::warn!(target: "vre::storage", path = %self.path.display(), "save conflict");
            return Err(Error::new(
                ErrorCode::Conflict,
                format!("{} changed after it was read", self.path.display()),
            )
            .with_target(shown(&self.path))
            .with_hint("reload the project, then repeat the change"));
        }
        let bytes = project.to_bytes()?;
        write_atomic(&self.path, &bytes)?;
        self.seen = Some(Fingerprint::of(&bytes));
        Ok(())
    }

    /// Read, change and save under one lock, so concurrent writers queue
    /// instead of overwriting each other. Nothing is written when `edit`
    /// fails or records no journal event. Reviews and rejected repair passes
    /// are recorded without a new revision, so the journal decides.
    pub fn update<T>(path: &Path, edit: impl FnOnce(&mut Project) -> Result<T>) -> Result<T> {
        let _lock = lock(path)?;
        let mut project = Project::from_bytes(&read_bytes(path)?)?;
        let before = project.revision();
        let events = project.event_count();
        let result = edit(&mut project)?;
        if project.event_count() != events {
            write_atomic(path, &project.to_bytes()?)?;
            tracing::info!(target: "vre::storage", path = %path.display(),
                from = before, to = project.revision(), "project updated");
        }
        Ok(result)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    fn temp(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vre-storage-{label}-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);

    fn project() -> Project {
        let doc: Document = serde_json::from_value(serde_json::json!({
            "version":1,"id":"lantern","name":"Lantern","brief":"",
            "parameters":{"height":0.2},
            "parts":[{"id":"body","name":"Body","shape":{"kind":"lathe","segments":12,
                "profile":[[0,0],[0.05,0],[0.05,{"param":"height"}],[0,{"param":"height"}]]}}]
        }))
        .unwrap();
        Project::new(doc).unwrap()
    }

    #[test]
    fn create_refuses_existing_files_and_save_detects_outside_changes() {
        let dir = temp("conflict");
        let path = dir.join("p.vre");
        let mut file = ProjectFile::create(&path, &project()).unwrap();
        let again = ProjectFile::create(&path, &project()).unwrap_err();
        assert_eq!(again.code, ErrorCode::AlreadyExists);
        let mut edited = project();
        edited.set("height", 0.3).unwrap();
        file.save(&edited).unwrap();
        // Another writer changes the file.
        ProjectFile::update(&path, |p| p.set("height", 0.4)).unwrap();
        edited.set("height", 0.5).unwrap();
        let conflict = file.save(&edited).unwrap_err();
        assert_eq!(conflict.code, ErrorCode::Conflict);
        let (_, stored) = ProjectFile::open(&path).unwrap();
        assert_eq!(stored.document().parameters["height"].value, 0.4);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn updates_are_saved_when_they_record_an_event_even_without_a_new_revision() {
        use crate::review::{Feature, Standard, Submission};
        let dir = temp("events");
        let path = dir.join("p.vre");
        ProjectFile::create(&path, &project()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        // Nothing recorded, nothing written.
        ProjectFile::update(&path, |_| Ok(())).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let camera = crate::Camera::default();
        ProjectFile::update(&path, |p| {
            p.record_review(Submission {
                revision: 0,
                reference_id: "sketch".into(),
                standard: Standard::Delivery,
                cameras: [camera.clone(), crate::Camera { yaw: 90., ..camera }],
                features: vec![Feature {
                    name: "lantern".into(),
                    parts: vec![],
                    defining_detail: false,
                    ratings: Default::default(),
                }],
                unseen: vec![],
                accept: true,
                passes: 1,
            })
            .map(|_| ())
        })
        .unwrap();
        let (_, stored) = ProjectFile::open(&path).unwrap();
        assert_eq!(stored.revision(), 0);
        assert_eq!(stored.reviews().len(), 1);
        assert!(stored.baseline().is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_serializes_concurrent_writers_without_losing_edits() {
        let dir = temp("queue");
        let path = dir.join("p.vre");
        ProjectFile::create(&path, &project()).unwrap();
        std::thread::scope(|scope| {
            for i in 0..8 {
                let path = &path;
                scope.spawn(move || {
                    ProjectFile::update(path, |p| p.set("height", 0.1 + i as f32 * 0.01)).unwrap()
                });
            }
        });
        let (_, stored) = ProjectFile::open(&path).unwrap();
        assert_eq!(stored.revision(), 8);
        assert_eq!(stored.history().count(), 9);
        // A failed edit writes nothing.
        let before = std::fs::read(&path).unwrap();
        assert!(ProjectFile::update(&path, |p| p.set("missing", 1.0)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_held_lock_reports_busy_without_blocking_forever() {
        let dir = temp("busy");
        let path = dir.join("p.vre");
        let held = lock(&path).unwrap();
        let sidecar = dir.join(".p.vre.vre-lock");
        assert!(sidecar.exists());
        // A second handle in the same process contends like another process.
        let other = File::options().write(true).open(&sidecar).unwrap();
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        drop(held);
        assert!(other.try_lock().is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_are_bounded_and_missing_files_are_not_found() {
        let dir = temp("read");
        let missing = read_bytes(&dir.join("absent.json")).unwrap_err();
        assert_eq!(missing.code, ErrorCode::NotFound);
        let path = dir.join("bad.json");
        std::fs::write(&path, "{").unwrap();
        let parse = read_json::<serde_json::Value>(&path).unwrap_err();
        assert_eq!(parse.code, ErrorCode::InvalidInput);
        assert_eq!(Fingerprint::of(b"").hex().len(), 64);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
