//! The portal's pre-grant for remote desktop access (no consent dialog). Read-only here: `install`
//! never sets it, it only checks and prints the command for the user to run.

use std::process::Command;

use super::paths::APP_ID;

const STORE: &[&str] = &[
    "--session",
    "-d",
    "org.freedesktop.impl.portal.PermissionStore",
    "-o",
    "/org/freedesktop/impl/portal/PermissionStore",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Grant {
    Granted,
    /// The store answered, and this app id has no `yes`.
    Missing,
    /// The store could not be queried (no gdbus, no session bus); carries the reason.
    Unknown(String),
}

pub fn set_command() -> String {
    format!(
        "gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \\\n  \
         -o /org/freedesktop/impl/portal/PermissionStore \\\n  \
         -m org.freedesktop.impl.portal.PermissionStore.SetPermission \\\n  \
         kde-authorized true remote-desktop {APP_ID} \"['yes']\""
    )
}

pub fn revoke_command() -> String {
    format!(
        "gdbus call --session -d org.freedesktop.impl.portal.PermissionStore \\\n  \
         -o /org/freedesktop/impl/portal/PermissionStore \\\n  \
         -m org.freedesktop.impl.portal.PermissionStore.DeletePermission \\\n  \
         kde-authorized remote-desktop {APP_ID}"
    )
}

pub fn check() -> Grant {
    let out = Command::new("gdbus")
        .arg("call")
        .args(STORE)
        .args(["-m", "org.freedesktop.impl.portal.PermissionStore.Lookup"])
        .args(["kde-authorized", "remote-desktop"])
        .output();
    let out = match out {
        Ok(o) => o,
        Err(e) => return Grant::Unknown(format!("cannot run gdbus: {e}")),
    };
    classify(
        out.status.success(),
        &String::from_utf8_lossy(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
    )
}

/// `stdout` looks like `({'dev.anuraj.GuiSsh': ['yes']}, <@ay []>)`.
fn classify(ok: bool, stdout: &str, stderr: &str) -> Grant {
    if !ok {
        // A table or entry that was never written is reported as NotFound: that is "missing".
        if stderr.contains("NotFound") || stderr.contains("No entry") {
            return Grant::Missing;
        }
        return Grant::Unknown(stderr.trim().to_string());
    }
    if has_yes(stdout) {
        Grant::Granted
    } else {
        Grant::Missing
    }
}

fn has_yes(stdout: &str) -> bool {
    let key = format!("'{APP_ID}':");
    let Some(at) = stdout.find(&key) else {
        return false;
    };
    let rest = &stdout[at + key.len()..];
    let Some(list) = rest
        .split_once('[')
        .and_then(|(_, r)| r.split_once(']'))
        .map(|(l, _)| l)
    else {
        return false;
    };
    list.split(',').any(|p| p.trim() == "'yes'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn granted_when_app_has_yes() {
        let out = "({'dev.anuraj.GuiSsh': ['yes']}, <@ay []>)\n";
        assert_eq!(classify(true, out, ""), Grant::Granted);
    }

    #[test]
    fn granted_among_other_apps() {
        let out = "({'org.other': ['no'], 'dev.anuraj.GuiSsh': ['yes']}, <byte 0x00>)";
        assert_eq!(classify(true, out, ""), Grant::Granted);
    }

    #[test]
    fn missing_when_absent_no_or_similar_id() {
        assert_eq!(classify(true, "({}, <@ay []>)", ""), Grant::Missing);
        assert_eq!(
            classify(true, "({'dev.anuraj.GuiSsh': ['no']}, <@ay []>)", ""),
            Grant::Missing
        );
        assert_eq!(
            classify(true, "({'dev.anuraj.GuiSsh2': ['yes']}, <@ay []>)", ""),
            Grant::Missing
        );
        // A `yes` belonging to a later app must not count.
        assert_eq!(
            classify(
                true,
                "({'dev.anuraj.GuiSsh': ['no'], 'x': ['yes']}, <@ay []>)",
                ""
            ),
            Grant::Missing
        );
    }

    #[test]
    fn not_found_error_is_missing_other_errors_unknown() {
        let nf = "Error: GDBus.Error:org.freedesktop.portal.Error.NotFound: Table not found";
        assert_eq!(classify(false, "", nf), Grant::Missing);
        assert_eq!(
            classify(false, "", "Error connecting: no bus\n"),
            Grant::Unknown("Error connecting: no bus".into())
        );
    }

    #[test]
    fn commands_name_only_this_app_id() {
        assert!(
            set_command()
                .contains("kde-authorized true remote-desktop dev.anuraj.GuiSsh \"['yes']\"")
        );
        assert!(revoke_command().ends_with("kde-authorized remote-desktop dev.anuraj.GuiSsh"));
    }
}
