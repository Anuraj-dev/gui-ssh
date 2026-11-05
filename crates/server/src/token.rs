//! The shared secrets that gate `/ws` and `/mcp`: 32 random bytes as 64 lowercase hex chars, kept
//! in `${XDG_CONFIG_HOME:-$HOME/.config}/gui-ssh/` (files mode 0600, directory 0700). `token` is
//! the full secret; `watch-token` only opens a view-only `/ws`. Created when missing, never
//! regenerated when present.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

const TOKEN_BYTES: usize = 32;

/// Where the full token lives on this machine.
pub fn default_path() -> Result<PathBuf> {
    config_file("token")
}

/// Where the watch-only token lives: next to the full token.
pub fn watch_path() -> Result<PathBuf> {
    config_file("watch-token")
}

fn config_file(name: &str) -> Result<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let config = var("XDG_CONFIG_HOME")
        .or_else(|| var("HOME").map(|home| home.join(".config")))
        .context("neither XDG_CONFIG_HOME nor HOME is set to an absolute path")?;
    Ok(config.join("gui-ssh").join(name))
}

/// Reads the token at `path`, creating it first when the file does not exist.
pub fn load_or_create(path: &Path) -> Result<String> {
    if let Some(dir) = path.parent() {
        DirBuilder::new().recursive(true).mode(0o700).create(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    // `create_new` makes two racing first runs agree: the loser reads the winner's file.
    match OpenOptions::new().write(true).create_new(true).mode(0o600).open(path) {
        Ok(mut file) => {
            let token = generate()?;
            file.write_all(format!("{token}\n").as_bytes()).with_context(|| format!("write {}", path.display()))?;
            Ok(token)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => read(path),
        Err(e) => Err(e).with_context(|| format!("create {}", path.display())),
    }
}

fn read(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let token = text.trim();
    // Refuse rather than regenerate: replacing a token silently would lock out every client.
    if token.len() != TOKEN_BYTES * 2 || !token.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        bail!("{} is not a 64-character lowercase hex token; fix or delete it", path.display());
    }
    Ok(token.to_owned())
}

fn generate() -> Result<String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).context("read /dev/urandom")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gui-ssh-token-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_watch_token_lives_beside_the_full_token() {
        let (full, watch) = (default_path().unwrap(), watch_path().unwrap());
        assert_eq!(full.parent(), watch.parent());
        assert_eq!(watch.file_name().unwrap(), "watch-token");
    }

    #[test]
    fn creates_a_private_64_hex_token_file() {
        let root = temp_dir("create");
        let path = root.join("gui-ssh").join("token");
        let token = load_or_create(&path).unwrap();
        assert_eq!(token.len(), 64);
        assert!(token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{token}\n"));
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reuses_the_existing_token() {
        let root = temp_dir("reuse");
        let path = root.join("token");
        let first = load_or_create(&path).unwrap();
        assert_eq!(load_or_create(&path).unwrap(), first);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn two_files_get_different_tokens() {
        let root = temp_dir("distinct");
        let a = load_or_create(&root.join("a")).unwrap();
        let b = load_or_create(&root.join("b")).unwrap();
        assert_ne!(a, b);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_malformed_file_is_refused_not_replaced() {
        let root = temp_dir("bad");
        fs::create_dir_all(&root).unwrap();
        let path = root.join("token");
        fs::write(&path, "hunter2\n").unwrap();
        assert!(load_or_create(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "hunter2\n");
        fs::remove_dir_all(root).unwrap();
    }
}
