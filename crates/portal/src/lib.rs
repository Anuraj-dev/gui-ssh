//! Opens one portal RemoteDesktop session with screen sharing on the live desktop.
//!
//! The KDE portal skips its consent dialog when the caller's app id is "mega-authorized":
//! PermissionStore table `kde-authorized`, id `remote-desktop`, entry `<app id>` = `["yes"]`.
//! gui-ssh registers itself as the host app [`APP_ID`] so that grant can be scoped to it
//! (see `docs/target-setup.md`). Without the grant the portal shows a dialog and [`Portal::open`]
//! waits up to [`START_TIMEOUT`] for someone at the Target to accept it.

mod clipboard;

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ashpd::desktop::remote_desktop::{
    ConnectToEISOptions, DeviceType, RemoteDesktop, SelectDevicesOptions,
};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, Session};
use ashpd::enumflags2::BitFlags;
use gui_ssh_clipboard::Clipboard;
use tokio::task::JoinHandle;

/// Host app id gui-ssh registers with xdg-desktop-portal; the PermissionStore grant names it.
pub const APP_ID: &str = "dev.anuraj.GuiSsh";

/// How long `Start` may wait (covers a consent dialog someone has to click).
pub const START_TIMEOUT: Duration = Duration::from_secs(60);

/// A started session. It ends when the process exits; call [`Portal::close`] to end it earlier.
pub struct Portal {
    session: Arc<Session<RemoteDesktop>>,
    /// Serves the clipboard; ends with the session.
    clipboard_task: Option<JoinHandle<()>>,
}

/// What the session grants: one screen stream and one input socket.
pub struct Granted {
    /// PipeWire remote that can see only this session's stream.
    pub pipewire_fd: OwnedFd,
    /// PipeWire node of the shared monitor.
    pub node_id: u32,
    /// Stream size the portal reports (logical pixels), if any.
    pub stream_size: Option<(i32, i32)>,
    /// Socket for libei input emulation.
    pub eis_fd: OwnedFd,
    /// The Target's text clipboard; `None` when the portal did not grant it (the daemon runs
    /// without clipboard sync).
    pub clipboard: Option<Clipboard>,
}

impl Portal {
    pub async fn open() -> Result<(Self, Granted)> {
        // Must precede every other portal call on this connection: the portal caches the
        // caller's app id on first contact.
        let app_id = ashpd::AppID::try_from(APP_ID).map_err(|e| anyhow!("app id: {e}"))?;
        if let Err(e) = ashpd::register_host_app(app_id).await {
            // Older portals lack the Registry; the grant must then name the empty app id.
            tracing::warn!("host app registration failed ({e}); portal will see an unknown app id");
        }

        let remote = RemoteDesktop::new().await.context("connect to RemoteDesktop portal")?;
        let screencast = Screencast::new().await.context("connect to ScreenCast portal")?;
        let session = Arc::new(remote.create_session(Default::default()).await.context("create session")?);

        // Optional: without it the session still works, just without clipboard sync.
        let clipboard = clipboard::start(session.clone()).await;

        remote
            .select_devices(
                &session,
                SelectDevicesOptions::default()
                    .set_devices(DeviceType::Keyboard | DeviceType::Pointer)
                    .set_persist_mode(PersistMode::DoNot),
            )
            .await
            .context("select devices")?;
        screencast
            .select_sources(
                &session,
                SelectSourcesOptions::default()
                    .set_cursor_mode(CursorMode::Embedded)
                    .set_sources(BitFlags::from(SourceType::Monitor))
                    .set_multiple(false),
            )
            .await
            .context("select sources")?;

        let started = tokio::time::timeout(
            START_TIMEOUT,
            remote.start(&session, None, Default::default()),
        )
        .await
        .map_err(|_| anyhow!("portal Start timed out after {START_TIMEOUT:?}: a consent dialog is probably waiting on the Target; see docs/target-setup.md to pre-grant {APP_ID}"))?
        .context("start session")?
        .response()
        .context("portal refused the session (dialog cancelled?)")?;

        let stream = started
            .streams()
            .first()
            .ok_or_else(|| anyhow!("portal started without a screen stream"))?
            .clone();
        if !started.devices().contains(DeviceType::Pointer | DeviceType::Keyboard) {
            bail!("portal granted devices {:?}; need pointer and keyboard", started.devices());
        }

        let (clipboard, clipboard_task) = match clipboard {
            Some((clipboard, task)) if started.is_clipboard_enabled() => {
                tracing::info!("clipboard sync on");
                (Some(clipboard), Some(task))
            }
            Some((_, task)) => {
                task.abort();
                tracing::warn!("portal started the session without clipboard access; clipboard sync is off");
                (None, None)
            }
            None => (None, None),
        };

        let pipewire_fd = screencast
            .open_pipe_wire_remote(&session, Default::default())
            .await
            .context("open PipeWire remote")?;
        let eis_fd = remote
            .connect_to_eis(&session, ConnectToEISOptions::default())
            .await
            .context("connect to EIS")?;

        tracing::info!(node = stream.pipe_wire_node_id(), size = ?stream.size(), "portal session started");
        let granted = Granted {
            pipewire_fd,
            node_id: stream.pipe_wire_node_id(),
            stream_size: stream.size(),
            eis_fd,
            clipboard,
        };
        Ok((Self { session, clipboard_task }, granted))
    }

    pub async fn close(self) -> Result<()> {
        if let Some(task) = &self.clipboard_task {
            task.abort();
        }
        self.session.close().await.context("close portal session")
    }
}
