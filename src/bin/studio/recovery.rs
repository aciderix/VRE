//! An opt-in snapshot independent of the source project and manual saves.
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use vre_core::{Project, Result};

pub(super) fn paths(
    args: impl IntoIterator<Item = OsString>,
) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
    let mut args = args.into_iter();
    let mut input = None;
    let mut recovery = None;
    while let Some(arg) = args.next() {
        if arg == "--recovery" && recovery.is_none() {
            recovery = Some(PathBuf::from(
                args.next().ok_or("--recovery needs a new file path")?,
            ));
        } else if arg.to_string_lossy().starts_with("--") || input.is_some() {
            return Err("Usage: studio [PROJECT] [--recovery NEW_FILE]".into());
        } else {
            input = Some(PathBuf::from(arg));
        }
    }
    Ok((input, recovery))
}

pub(super) struct Recovery {
    pub path: PathBuf,
    pub failure: Option<String>,
}

impl Recovery {
    /// Claim the path with exclusive creation. A crash during initialization
    /// leaves the source untouched and precedes any user edits.
    pub fn start(path: PathBuf, project: &Project) -> Result<Self> {
        let bytes = serde_json::to_vec(project).map_err(|e| e.to_string())?;
        let mut file=fs::File::create_new(&path).map_err(|e|format!(
            "Cannot create recovery file {}: {e}. Open an earlier snapshot as PROJECT and choose a new --recovery path.",path.display()))?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            failure: None,
        })
    }

    /// Keep a session from replacing a file that someone else has changed.
    /// On failure keep editing in memory and leave the last snapshot untouched.
    pub fn checkpoint(&mut self, old: &Project, new: &Project) {
        if self.failure.is_none() {
            self.failure = self.replace(old, new).err().map(|e| e.to_string());
        }
    }

    fn replace(&self, old: &Project, new: &Project) -> Result<()> {
        let meta = fs::symlink_metadata(&self.path).map_err(|e| e.to_string())?;
        let expected = serde_json::to_vec(old).map_err(|e| e.to_string())?;
        if !meta.is_file()
            || meta.len() != expected.len() as u64
            || fs::read(&self.path).map_err(|e| e.to_string())? != expected
        {
            return Err(vre_core::Error::new(
                vre_core::ErrorCode::Conflict,
                "Recovery path changed outside Studio",
            ));
        }
        new.save(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_snapshot_tracks_commits_and_detects_replacement() {
        let path = std::env::temp_dir().join(format!(
            "vre-recovery-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut studio = crate::Studio::new(vre::relic().unwrap()).unwrap();
        studio.recovery = Some(Recovery::start(path.clone(), &studio.current.project).unwrap());
        assert!(Recovery::start(path.clone(), &studio.current.project).is_err());
        let reload = || Project::load(&path).unwrap();
        studio.key = "jewel".into();
        studio.value = "0.015".into();
        studio.stage().unwrap();
        assert_eq!(reload().revision(), 0);
        studio.finish_preview(true);
        assert!(studio.unsaved);
        assert_eq!(reload().document().parameters["jewel"], 0.015);
        studio.history(Project::undo).unwrap();
        assert!(reload().can_redo());
        studio.history(Project::redo).unwrap();
        assert_eq!(reload().revision(), 3);
        assert_eq!(reload().document(), studio.current.project.document());
        fs::write(&path, "external changes").unwrap();
        studio.history(Project::undo).unwrap();
        assert!(studio.recovery.unwrap().failure.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external changes");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn recovery_needs_exactly_one_destination() {
        let parse = |args: &[&str]| paths(args.iter().map(OsString::from));
        assert!(parse(&["input", "--recovery"]).is_err());
        assert!(parse(&["--recovery", "a", "--recovery", "b"]).is_err());
        assert_eq!(
            parse(&["--recovery", "out", "in"]).unwrap(),
            (Some("in".into()), Some("out".into()))
        );
        assert_eq!(parse(&[]).unwrap(), (None, None));
    }
}
