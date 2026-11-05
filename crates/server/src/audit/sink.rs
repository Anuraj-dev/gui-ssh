//! The audit file: append-only, private (dir 0700, file 0600), one old file kept.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// When the file reaches this size the next line starts a fresh one.
pub const MAX_BYTES: u64 = 10 * 1024 * 1024;

pub const FILE_NAME: &str = "actions.jsonl";

/// `${XDG_STATE_HOME:-$HOME/.local/state}/gui-ssh/actions.jsonl`.
pub fn default_path() -> Result<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let state = var("XDG_STATE_HOME")
        .or_else(|| var("HOME").map(|home| home.join(".local").join("state")))
        .context("neither XDG_STATE_HOME nor HOME is set to an absolute path")?;
    Ok(state.join("gui-ssh").join(FILE_NAME))
}

/// The rotated-away file next to `path`: `actions.jsonl.1`.
pub fn old_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".1");
    path.with_file_name(name)
}

pub struct Sink {
    path: PathBuf,
    max_bytes: u64,
    file: Option<(File, u64)>,
}

impl Sink {
    pub fn new(path: PathBuf, max_bytes: u64) -> Self {
        Self { path, max_bytes, file: None }
    }

    /// Appends `line` and a newline. After a failure the file is reopened on the next call.
    pub fn append(&mut self, line: &str) -> Result<()> {
        let result = self.try_append(line);
        if result.is_err() {
            self.file = None;
        }
        result
    }

    fn try_append(&mut self, line: &str) -> Result<()> {
        if self.file.is_none() {
            self.file = Some(self.open()?);
        }
        let (file, size) = self.file.as_mut().expect("opened above");
        // One write, so a line is never split by a concurrent `gui-ssh log`.
        let data = format!("{line}\n");
        file.write_all(data.as_bytes()).with_context(|| format!("write {}", self.path.display()))?;
        *size += data.len() as u64;
        if *size >= self.max_bytes {
            self.rotate()?;
        }
        Ok(())
    }

    /// Moves the full file to `actions.jsonl.1` (replacing the previous one); the next line starts
    /// a new file.
    fn rotate(&mut self) -> Result<()> {
        self.file = None;
        fs::rename(&self.path, old_path(&self.path)).with_context(|| format!("rotate {}", self.path.display()))
    }

    fn open(&self) -> Result<(File, u64)> {
        if let Some(dir) = self.path.parent() {
            DirBuilder::new().recursive(true).mode(0o700).create(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&self.path)
            .with_context(|| format!("open {}", self.path.display()))?;
        let size = file.metadata().with_context(|| format!("stat {}", self.path.display()))?.len();
        Ok((file, size))
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn creates_a_private_file_in_a_private_directory() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("gui-ssh").join(FILE_NAME);
        let mut sink = Sink::new(path.clone(), MAX_BYTES);
        sink.append("{\"a\":1}").unwrap();
        sink.append("{\"a\":2}").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":1}\n{\"a\":2}\n");
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }

    #[test]
    fn appends_to_a_file_left_by_an_earlier_run() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(FILE_NAME);
        Sink::new(path.clone(), MAX_BYTES).append("one").unwrap();
        Sink::new(path.clone(), MAX_BYTES).append("two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
    }

    #[test]
    fn a_full_file_moves_to_dot_1_and_only_one_old_file_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(FILE_NAME);
        // Each "xxxx\n" line is 5 bytes; the file rotates once it holds 10.
        let mut sink = Sink::new(path.clone(), 10);
        for line in ["aaaa", "bbbb", "cccc", "dddd", "eeee"] {
            sink.append(line).unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "eeee\n");
        assert_eq!(fs::read_to_string(old_path(&path)).unwrap(), "cccc\ndddd\n", "the older rotation is replaced");
        let names: Vec<_> = fs::read_dir(root.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert_eq!(mode(&old_path(&path)), 0o600);
    }

    #[test]
    fn rotation_counts_what_an_earlier_run_already_wrote() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(FILE_NAME);
        fs::write(&path, "123456789\n").unwrap();
        let mut sink = Sink::new(path.clone(), 12);
        sink.append("ab").unwrap();
        assert!(old_path(&path).exists());
        assert!(!path.exists(), "the next line creates the fresh file");
    }

    #[test]
    fn a_failed_write_reopens_the_file_next_time() {
        let root = tempfile::tempdir().unwrap();
        let blocker = root.path().join("not-a-dir");
        fs::write(&blocker, "x").unwrap();
        let mut sink = Sink::new(blocker.join(FILE_NAME), MAX_BYTES);
        assert!(sink.append("lost").is_err());
        fs::remove_file(&blocker).unwrap();
        sink.append("kept").unwrap();
        assert_eq!(fs::read_to_string(root.path().join("not-a-dir").join(FILE_NAME)).unwrap(), "kept\n");
    }

    #[test]
    fn the_old_file_is_named_dot_1() {
        assert_eq!(old_path(Path::new("/s/gui-ssh/actions.jsonl")), Path::new("/s/gui-ssh/actions.jsonl.1"));
    }
}
