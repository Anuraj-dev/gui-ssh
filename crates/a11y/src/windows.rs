//! KWin window geometry. Wayland clients cannot know where they are on screen, so the
//! compositor is asked. The only API that exposes client geometry, pid and the window list is
//! KWin scripting: a throwaway script serialises `workspace.windowList()` and calls back over
//! D-Bus into a service this process owns (the mechanism kdotool uses).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use tokio::sync::{Mutex, oneshot};
use zbus::Connection;

const QUERY_TIMEOUT: Duration = Duration::from_secs(3);
const BRIDGE_PATH: &str = "/";
const BRIDGE_IFACE: &str = "org.guissh.Windows";

/// `[x, y, width, height]` in compositor logical pixels (fractional under fractional scaling).
pub type GeoRect = [f64; 4];

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KwinWindow {
    #[serde(rename = "cap", default)]
    pub caption: String,
    #[serde(default)]
    pub pid: Option<i64>,
    #[serde(rename = "cls", default)]
    pub class: String,
    #[serde(default)]
    pub active: bool,
    /// Menus, dropdowns and other popups; they have no AT-SPI frame of their own.
    #[serde(default)]
    pub popup: bool,
    /// The window content without server-side decoration or client-side shadow.
    pub client: GeoRect,
}

/// Receives the script's callback. One query is in flight at a time.
struct Bridge {
    reply: std::sync::Mutex<Option<oneshot::Sender<String>>>,
}

#[zbus::interface(name = "org.guissh.Windows")]
impl Bridge {
    fn result(&self, json: String) {
        if let Some(tx) = self.reply.lock().expect("bridge lock").take() {
            let _ = tx.send(json);
        }
    }
}

/// Asks KWin for its windows on demand.
pub struct KwinWindows {
    session: Connection,
    service: String,
    script_name: String,
    script_path: PathBuf,
    /// Serialises queries: the callback has no correlation id.
    query: Mutex<()>,
}

impl KwinWindows {
    /// Claims `org.guissh.Windows.p<pid>` on the session bus for the KWin script to call.
    pub async fn start(session: &Connection) -> Result<Self> {
        let pid = std::process::id();
        let service = format!("org.guissh.Windows.p{pid}");
        let bridge = Bridge { reply: std::sync::Mutex::new(None) };
        session.object_server().at(BRIDGE_PATH, bridge).await.context("serve the KWin callback")?;
        session.request_name(service.as_str()).await.with_context(|| format!("claim {service}"))?;
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        Ok(Self {
            session: session.clone(),
            script_name: format!("guissh-windows-{pid}"),
            script_path: dir.join(format!("gui-ssh-windows-{pid}.js")),
            service,
            query: Mutex::new(()),
        })
    }

    /// Every normal window and popup KWin knows, with its geometry.
    pub async fn list(&self) -> Result<Vec<KwinWindow>> {
        let _one_at_a_time = self.query.lock().await;
        let (tx, rx) = oneshot::channel();
        let bridge = self.session.object_server().interface::<_, Bridge>(BRIDGE_PATH).await?;
        *bridge.get().await.reply.lock().expect("bridge lock") = Some(tx);

        std::fs::write(&self.script_path, script(&self.service)).context("write the KWin query script")?;
        let outcome = self.run_script(rx).await;
        // Always unload, so a failed query leaves nothing running in the compositor.
        let _ = self.scripting("unloadScript", &(self.script_name.as_str(),)).await;
        let _ = std::fs::remove_file(&self.script_path);
        let windows = parse(&outcome?)?;
        tracing::debug!(?windows, "KWin windows");
        Ok(windows)
    }

    async fn run_script(&self, rx: oneshot::Receiver<String>) -> Result<String> {
        let _ = self.scripting("unloadScript", &(self.script_name.as_str(),)).await;
        let path = self.script_path.to_string_lossy();
        let id: i32 = self
            .scripting("loadScript", &(path.as_ref(), self.script_name.as_str()))
            .await
            .context("KWin loadScript (is this KDE Plasma?)")?
            .body()
            .deserialize()?;
        if id < 0 {
            bail!("KWin refused to load the window query script");
        }
        self.session
            .call_method(Some("org.kde.KWin"), format!("/Scripting/Script{id}"), Some("org.kde.kwin.Script"), "run", &())
            .await
            .context("run the KWin query script")?;
        tokio::time::timeout(QUERY_TIMEOUT, rx)
            .await
            .context("KWin did not answer the window query")?
            .context("window query dropped")
    }

    async fn scripting<B>(&self, method: &str, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.session
            .call_method(Some("org.kde.KWin"), "/Scripting", Some("org.kde.kwin.Scripting"), method, body)
            .await
    }
}

fn script(service: &str) -> String {
    format!(
        r#"var out = [];
workspace.windowList().forEach(function (w) {{
  var normal = w.normalWindow || w.dialog;
  var popup = w.popupWindow || w.dropdownMenu || w.popupMenu || w.comboBox;
  if (!(normal || popup)) return;
  var c = w.clientGeometry;
  out.push({{cap: w.caption, pid: w.pid, cls: w.resourceClass, active: w.active, popup: !!popup,
             client: [c.x, c.y, c.width, c.height]}});
}});
callDBus("{service}", "{BRIDGE_PATH}", "{BRIDGE_IFACE}", "Result", JSON.stringify(out));
"#
    )
}

fn parse(json: &str) -> Result<Vec<KwinWindow>> {
    serde_json::from_str(json).context("KWin window list was not the expected JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kwin_window_json_with_missing_fields() {
        let json = r#"[{"cap":"Calculator","pid":4242,"cls":"org.kde.kcalc","active":true,"popup":false,
            "client":[437,119.5,300,400]},{"client":[0,0,1,1]}]"#;
        let wins = parse(json).unwrap();
        assert_eq!(wins[0].caption, "Calculator");
        assert_eq!(wins[0].pid, Some(4242));
        assert_eq!(wins[0].client, [437.0, 119.5, 300.0, 400.0]);
        assert!(wins[0].active && !wins[1].active);
        assert_eq!(wins[1].pid, None);
    }

    #[test]
    fn script_calls_back_to_this_process_only() {
        let s = script("org.guissh.Windows.p7");
        assert!(s.contains(r#"callDBus("org.guissh.Windows.p7", "/", "org.guissh.Windows", "Result""#));
    }
}
