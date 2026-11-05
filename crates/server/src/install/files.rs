//! Idempotent file operations for `install` and `uninstall`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// What a write did, so the summary can say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Created,
    Updated,
    Unchanged,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Change::Created => "created",
            Change::Updated => "updated",
            Change::Unchanged => "unchanged",
        }
    }
}

fn create_parent(path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .with_context(|| format!("{} has no parent", path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))
}

/// A sibling path for staging, so the final `rename` stays on one filesystem.
fn sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.{tag}.{}", std::process::id()))
}

/// Write `content` unless the file already holds it.
pub fn write_text(path: &Path, content: &str) -> Result<Change> {
    let existed = path.exists();
    if existed && fs::read(path).is_ok_and(|old| old == content.as_bytes()) {
        return Ok(Change::Unchanged);
    }
    create_parent(path)?;
    let tmp = sibling(path, "new");
    fs::write(&tmp, content).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("replace {}", path.display()))?;
    Ok(if existed {
        Change::Updated
    } else {
        Change::Created
    })
}

/// Copy the executable at `src` to `dst` through a temp file and rename, so a running daemon
/// keeps its old inode and is never half-written.
pub fn install_binary(src: &Path, dst: &Path) -> Result<Change> {
    let existed = dst.exists();
    if existed && fs::canonicalize(src)? == fs::canonicalize(dst)? {
        return Ok(Change::Unchanged);
    }
    if existed && same_bytes(src, dst)? {
        return Ok(Change::Unchanged);
    }
    create_parent(dst)?;
    let tmp = sibling(dst, "new");
    fs::copy(src, &tmp).with_context(|| format!("copy {} to {}", src.display(), tmp.display()))?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
    fs::rename(&tmp, dst).with_context(|| format!("replace {}", dst.display()))?;
    Ok(if existed {
        Change::Updated
    } else {
        Change::Created
    })
}

fn same_bytes(a: &Path, b: &Path) -> Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    Ok(fs::read(a)? == fs::read(b)?)
}

fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        // `metadata` follows symlinks, so linked assets are copied as real files.
        if fs::metadata(entry.path())?.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Replace `dst` with a copy of the Viewer build in `src`: copy to a sibling, then swap.
pub fn install_web(src: &Path, dst: &Path) -> Result<Change> {
    if !src.join("index.html").is_file() {
        bail!(
            "{} has no index.html; build the Viewer first (cd web && npm install && npm run build) \
             or pass --web-dir",
            src.display()
        );
    }
    let existed = dst.exists();
    create_parent(dst)?;
    let staged = sibling(dst, "new");
    let old = sibling(dst, "old");
    let _ = fs::remove_dir_all(&staged);
    let _ = fs::remove_dir_all(&old);
    copy_tree(src, &staged).with_context(|| format!("copy {}", src.display()))?;
    if existed {
        fs::rename(dst, &old).with_context(|| format!("move aside {}", dst.display()))?;
    }
    if let Err(e) = fs::rename(&staged, dst) {
        if existed {
            let _ = fs::rename(&old, dst);
        }
        return Err(e).with_context(|| format!("install {}", dst.display()));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(if existed {
        Change::Updated
    } else {
        Change::Created
    })
}

/// Remove a file or directory tree; returns whether anything was there.
pub fn remove(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path)?,
        Ok(_) => fs::remove_file(path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("stat {}", path.display())),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_text_reports_created_unchanged_updated() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a/b/x.txt");
        assert_eq!(write_text(&f, "one").unwrap(), Change::Created);
        assert_eq!(write_text(&f, "one").unwrap(), Change::Unchanged);
        assert_eq!(write_text(&f, "two").unwrap(), Change::Updated);
        assert_eq!(fs::read_to_string(&f).unwrap(), "two");
    }

    #[test]
    fn install_binary_copies_executable_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src-bin");
        fs::write(&src, b"binary-v1").unwrap();
        let dst = dir.path().join("bin/gui-ssh");
        assert_eq!(install_binary(&src, &dst).unwrap(), Change::Created);
        assert_eq!(
            fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(install_binary(&src, &dst).unwrap(), Change::Unchanged);
        fs::write(&src, b"binary-v2").unwrap();
        assert_eq!(install_binary(&src, &dst).unwrap(), Change::Updated);
        assert_eq!(fs::read(&dst).unwrap(), b"binary-v2");
        // Installing the installed binary onto itself is a no-op.
        assert_eq!(install_binary(&dst, &dst).unwrap(), Change::Unchanged);
        let leftovers: Vec<_> = fs::read_dir(dst.parent().unwrap()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temp files left behind");
    }

    #[test]
    fn install_web_requires_index_html() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("dist");
        fs::create_dir_all(&src).unwrap();
        let err = install_web(&src, &dir.path().join("web")).unwrap_err();
        assert!(err.to_string().contains("no index.html"), "{err}");
        assert!(!dir.path().join("web").exists());
    }

    #[test]
    fn install_web_replaces_whole_tree() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("dist");
        fs::create_dir_all(src.join("assets")).unwrap();
        fs::write(src.join("index.html"), "v1").unwrap();
        fs::write(src.join("assets/a.js"), "a").unwrap();
        let dst = dir.path().join("share/web");
        assert_eq!(install_web(&src, &dst).unwrap(), Change::Created);
        fs::remove_file(src.join("assets/a.js")).unwrap();
        fs::write(src.join("index.html"), "v2").unwrap();
        assert_eq!(install_web(&src, &dst).unwrap(), Change::Updated);
        assert_eq!(fs::read_to_string(dst.join("index.html")).unwrap(), "v2");
        assert!(!dst.join("assets/a.js").exists(), "stale file removed");
        assert_eq!(fs::read_dir(dst.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn remove_reports_presence() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("f");
        fs::write(&f, "x").unwrap();
        assert!(remove(&f).unwrap());
        assert!(!remove(&f).unwrap());
        fs::create_dir_all(dir.path().join("d/e")).unwrap();
        assert!(remove(&dir.path().join("d")).unwrap());
    }
}
