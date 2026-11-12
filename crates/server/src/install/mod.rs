//! `gui-ssh install` / `uninstall`: put the daemon on a Target at user level, no root.

mod files;
mod grant;
mod paths;
mod render;
mod systemd;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use files::Change;
use grant::Grant;
use paths::{Paths, UNIT_NAME};

/// Write the four installed things; returns `(what, where, change)` rows for the summary.
fn write_all(
    paths: &Paths,
    exe: &Path,
    web_src: &Path,
) -> Result<Vec<(&'static str, PathBuf, Change)>> {
    // Validate the Viewer build before touching anything.
    let web = files::install_web(web_src, &paths.web_dir())?;
    let bin = files::install_binary(exe, &paths.bin())?;
    let desktop = files::write_text(&paths.desktop_file(), &render::desktop_file(&paths.bin()))?;
    let unit_text = render::unit_file(&paths.bin(), &paths.web_dir(), paths.home());
    let unit = files::write_text(&paths.unit_file(), &unit_text)?;
    Ok(vec![
        ("binary", paths.bin(), bin),
        ("viewer", paths.web_dir(), web),
        ("desktop file", paths.desktop_file(), desktop),
        ("systemd unit", paths.unit_file(), unit),
    ])
}

pub fn install(web_dir: &Path, enable: bool) -> Result<()> {
    let paths = Paths::from_env()?;
    let exe = std::env::current_exe().context("locate the running executable")?;
    let rows = write_all(&paths, &exe, web_dir)?;
    for (what, path, change) in &rows {
        println!("{:<13} {:<9} {}", what, change.label(), path.display());
    }

    systemd::daemon_reload()?;
    println!("systemd       reloaded");
    if enable {
        systemd::enable()?;
        println!("{UNIT_NAME} enabled (starts with the graphical session)");
    }
    if systemd::is_active() {
        systemd::restart()?;
        println!("{UNIT_NAME} was running: restarted to pick up the new install");
    }

    match grant::check() {
        Grant::Granted => println!("portal grant  present (remote-desktop for dev.anuraj.GuiSsh)"),
        Grant::Missing => print_grant_missing(None),
        Grant::Unknown(why) => print_grant_missing(Some(&why)),
    }
    print_host_checks();
    println!(
        "\nstart:  systemctl --user start gui-ssh\nlogs:   journalctl --user -u gui-ssh -f{}",
        if enable {
            ""
        } else {
            "\nautostart at login: re-run with --enable"
        }
    );
    Ok(())
}

fn print_grant_missing(unknown: Option<&str>) {
    match unknown {
        None => println!("\nportal grant  MISSING"),
        Some(why) => println!("\nportal grant  could not be checked ({why})"),
    }
    println!(
        "Without it the portal shows a consent dialog on the Target every time a session starts, \
         which blocks an unattended Agent. install does not grant it for you. Run once, as this \
         user on the Target's desktop session:\n\n{}\n\n\
         This grants only dev.anuraj.GuiSsh; never grant the empty app id, which would authorize \
         every unsandboxed process.",
        grant::set_command()
    );
}

/// Settings outside gui-ssh that keep the Target reachable. Read-only: fixes need root, so they
/// are printed for the user to run.
fn print_host_checks() {
    let report = match crate::hostcheck::run_local() {
        Ok(r) => r,
        Err(e) => {
            println!("\nhost checks   could not run ({e:#})");
            return;
        }
    };
    let warnings = report.warnings();
    if warnings.is_empty() {
        println!("host checks   ok (sshd, Wi-Fi power save, avahi)");
        return;
    }
    for (problem, fix) in warnings {
        println!("\nhost check    {problem}\n{fix}");
    }
}

pub fn uninstall() -> Result<()> {
    let paths = Paths::from_env()?;
    if paths.unit_file().exists() {
        systemd::stop_and_disable()?;
        println!("{UNIT_NAME} stopped and disabled");
    }
    for (what, path) in [
        ("systemd unit", paths.unit_file()),
        ("desktop file", paths.desktop_file()),
        ("viewer", paths.web_dir()),
        ("binary", paths.bin()),
    ] {
        let state = if files::remove(&path)? {
            "removed"
        } else {
            "absent"
        };
        println!("{:<13} {:<9} {}", what, state, path.display());
    }
    systemd::daemon_reload()?;
    println!("systemd       reloaded");
    println!(
        "\nKept: the auth token under ~/.config/gui-ssh/ and the portal grant. To revoke the grant:\n\n{}",
        grant::revoke_command()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn write_all_lays_out_files_and_is_idempotent() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(home.path().to_path_buf()), None, None).unwrap();
        let src = tempfile::tempdir().unwrap();
        let exe = src.path().join("gui-ssh");
        fs::write(&exe, b"bin").unwrap();
        let web = src.path().join("dist");
        fs::create_dir_all(&web).unwrap();
        fs::write(web.join("index.html"), "<html>").unwrap();

        let first = write_all(&paths, &exe, &web).unwrap();
        assert!(first.iter().all(|(_, _, c)| *c == Change::Created));
        let desktop = fs::read_to_string(paths.desktop_file()).unwrap();
        assert!(desktop.contains(&format!("Exec={}\n", paths.bin().display())));
        assert!(
            fs::read_to_string(paths.unit_file())
                .unwrap()
                .contains("ExecStart=%h/.local/bin/gui-ssh serve")
        );
        assert!(paths.web_dir().join("index.html").is_file());

        let second = write_all(&paths, &exe, &web).unwrap();
        for (what, _, c) in &second {
            // The Viewer tree is swapped wholesale each time; everything else is a no-op.
            if *what != "viewer" {
                assert_eq!(*c, Change::Unchanged, "{what}");
            }
        }
    }

    #[test]
    fn write_all_with_bad_web_dir_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(home.path().to_path_buf()), None, None).unwrap();
        let src = tempfile::tempdir().unwrap();
        let exe = src.path().join("gui-ssh");
        fs::write(&exe, b"bin").unwrap();
        assert!(write_all(&paths, &exe, &src.path().join("missing")).is_err());
        assert!(!paths.bin().exists());
        assert!(!paths.unit_file().exists());
    }
}
