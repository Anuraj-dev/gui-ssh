//! Text of the desktop file and the systemd user unit.

use std::path::Path;

/// Quote a path for a desktop-entry `Exec=` value when it holds reserved characters.
fn exec_arg(path: &str) -> String {
    const RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";
    if !path.chars().any(|c| RESERVED.contains(c)) {
        return path.to_string();
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// `exec` must be absolute and exist: GIO ignores a desktop file whose Exec is not found, and the
/// portal then rejects the app id.
pub fn desktop_file(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=gui-ssh\nExec={}\nNoDisplay=true\n",
        exec_arg(&exec.to_string_lossy())
    )
}

/// systemd specifier form: `%h/rel` when under `home` (survives a moved home), else absolute.
fn unit_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rel) => format!("%h/{}", rel.to_string_lossy().replace('%', "%%")),
        Err(_) => path.to_string_lossy().replace('%', "%%"),
    }
}

pub fn unit_file(bin: &Path, web_dir: &Path, home: &Path) -> String {
    format!(
        "[Unit]\n\
         Description=gui-ssh daemon (Viewer and MCP for the live desktop)\n\
         After=graphical-session.target\n\
         PartOf=graphical-session.target\n\
         \n\
         [Service]\n\
         ExecStart={} serve --web-dir {}\n\
         Restart=on-failure\n\
         RestartSec=2\n\
         \n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        unit_path(bin, home),
        unit_path(web_dir, home)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_file_has_absolute_exec_and_no_display() {
        let text = desktop_file(Path::new("/home/u/.local/bin/gui-ssh"));
        assert!(text.contains("\nExec=/home/u/.local/bin/gui-ssh\n"));
        assert!(text.contains("\nNoDisplay=true\n"));
        assert!(text.starts_with("[Desktop Entry]\nType=Application\n"));
    }

    #[test]
    fn desktop_exec_quotes_reserved_characters() {
        let text = desktop_file(Path::new("/home/my user/$bin/gui-ssh"));
        assert!(
            text.contains("Exec=\"/home/my user/\\$bin/gui-ssh\"\n"),
            "{text}"
        );
    }

    #[test]
    fn unit_uses_home_specifier_under_home() {
        let text = unit_file(
            Path::new("/home/u/.local/bin/gui-ssh"),
            Path::new("/home/u/.local/share/gui-ssh/web"),
            Path::new("/home/u"),
        );
        assert!(text.contains(
            "ExecStart=%h/.local/bin/gui-ssh serve --web-dir %h/.local/share/gui-ssh/web\n"
        ));
        assert!(text.contains("Restart=on-failure\n"));
        assert!(text.contains("After=graphical-session.target\nPartOf=graphical-session.target\n"));
        assert!(text.ends_with("[Install]\nWantedBy=graphical-session.target\n"));
    }

    #[test]
    fn unit_uses_absolute_path_outside_home_and_escapes_percent() {
        let text = unit_file(
            Path::new("/home/u/.local/bin/gui-ssh"),
            Path::new("/data/100%/web"),
            Path::new("/home/u"),
        );
        assert!(text.contains("--web-dir /data/100%%/web\n"), "{text}");
    }
}
