//! Where `install` puts things. Resolved from an injected environment so tests never see the real home.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

/// Portal app id; also the desktop file's basename.
pub const APP_ID: &str = "dev.anuraj.GuiSsh";
pub const UNIT_NAME: &str = "gui-ssh.service";

/// Absolute install locations for one user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    home: PathBuf,
    data: PathBuf,
    config: PathBuf,
}

impl Paths {
    /// `xdg_*` values that are empty or relative are ignored, as the XDG spec requires.
    pub fn resolve(
        home: Option<PathBuf>,
        xdg_data: Option<PathBuf>,
        xdg_config: Option<PathBuf>,
    ) -> Result<Self> {
        let home = home
            .filter(|h| h.is_absolute())
            .ok_or_else(|| anyhow!("HOME is not set to an absolute path"))?;
        let abs = |v: Option<PathBuf>| v.filter(|p| p.is_absolute());
        let data = abs(xdg_data).unwrap_or_else(|| home.join(".local/share"));
        let config = abs(xdg_config).unwrap_or_else(|| home.join(".config"));
        Ok(Self { home, data, config })
    }

    pub fn from_env() -> Result<Self> {
        Self::resolve(
            std::env::var_os("HOME").map(PathBuf::from),
            std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        )
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The binary lives in `~/.local/bin` regardless of XDG (there is no XDG variable for it).
    pub fn bin(&self) -> PathBuf {
        self.home.join(".local/bin/gui-ssh")
    }

    pub fn web_dir(&self) -> PathBuf {
        self.data.join("gui-ssh/web")
    }

    pub fn desktop_file(&self) -> PathBuf {
        self.data.join(format!("applications/{APP_ID}.desktop"))
    }

    pub fn unit_file(&self) -> PathBuf {
        self.config.join(format!("systemd/user/{UNIT_NAME}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Option<PathBuf> {
        Some(PathBuf::from(s))
    }

    #[test]
    fn defaults_under_home() {
        let paths = Paths::resolve(p("/home/u"), None, None).unwrap();
        assert_eq!(paths.bin(), PathBuf::from("/home/u/.local/bin/gui-ssh"));
        assert_eq!(
            paths.web_dir(),
            PathBuf::from("/home/u/.local/share/gui-ssh/web")
        );
        assert_eq!(
            paths.desktop_file(),
            PathBuf::from("/home/u/.local/share/applications/dev.anuraj.GuiSsh.desktop")
        );
        assert_eq!(
            paths.unit_file(),
            PathBuf::from("/home/u/.config/systemd/user/gui-ssh.service")
        );
    }

    #[test]
    fn xdg_overrides_apply_but_bin_stays_in_home() {
        let paths = Paths::resolve(p("/home/u"), p("/d"), p("/c")).unwrap();
        assert_eq!(paths.bin(), PathBuf::from("/home/u/.local/bin/gui-ssh"));
        assert_eq!(paths.web_dir(), PathBuf::from("/d/gui-ssh/web"));
        assert_eq!(
            paths.desktop_file(),
            PathBuf::from("/d/applications/dev.anuraj.GuiSsh.desktop")
        );
        assert_eq!(
            paths.unit_file(),
            PathBuf::from("/c/systemd/user/gui-ssh.service")
        );
    }

    #[test]
    fn relative_or_empty_xdg_is_ignored() {
        let paths = Paths::resolve(p("/home/u"), p("rel"), p("")).unwrap();
        assert_eq!(
            paths.web_dir(),
            PathBuf::from("/home/u/.local/share/gui-ssh/web")
        );
        assert_eq!(
            paths.unit_file(),
            PathBuf::from("/home/u/.config/systemd/user/gui-ssh.service")
        );
    }

    #[test]
    fn missing_or_relative_home_is_an_error() {
        assert!(Paths::resolve(None, None, None).is_err());
        assert!(Paths::resolve(p("home"), None, None).is_err());
    }
}
