//! The portal Clipboard interface on the RemoteDesktop session: serves `gui-ssh-clipboard`
//! commands and reports who owns the Target's selection.
//!
//! The portal must be asked for the clipboard before `Start`, and the answer comes back in the
//! `Start` response (see [`Feed::request`] and `Portal::open`). Without it every command fails
//! and the daemon runs without clipboard.

use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use ashpd::desktop::Session;
use ashpd::desktop::clipboard::{Clipboard as ClipboardPortal, SelectionOwnerChanged, SetSelectionOptions};
use ashpd::desktop::remote_desktop::RemoteDesktop;
use futures_util::{Stream, StreamExt, pin_mut};
use gui_ssh_clipboard::{Backend, ClipboardError, Command, MAX_TEXT_BYTES, TEXT_MIMES};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::pipe;
use gui_ssh_clipboard::Clipboard;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// A read or write through a pipe that the other app never services must not hang forever.
const PIPE_TIMEOUT: Duration = Duration::from_secs(3);

type Rd = Session<RemoteDesktop>;

/// Subscribes to the portal's clipboard signals and asks for clipboard access on `session`, then
/// serves the returned handle. Returns `None` (with a warning) if the portal has no clipboard.
///
/// Call before the session's `Start`: the portal only grants the clipboard if asked first, and the
/// signal streams must exist before then so the first selection change is not missed. The caller
/// aborts the task if `Start` reports that the clipboard was not granted.
pub(crate) async fn start(session: Arc<Rd>) -> Option<(Clipboard, JoinHandle<()>)> {
    let (clipboard, backend) = gui_ssh_clipboard::channel();
    let (ready_tx, ready_rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        // The streams borrow the proxy, so both live in this task.
        let portal = match ClipboardPortal::new().await.context("connect to Clipboard portal") {
            Ok(portal) => Arc::new(portal),
            Err(e) => return drop(ready_tx.send(Err(e))),
        };
        let setup = async {
            let owner_changed = portal.receive_selection_owner_changed::<RemoteDesktop>().await.context("subscribe to SelectionOwnerChanged")?;
            let transfers = portal.receive_selection_transfer::<RemoteDesktop>().await.context("subscribe to SelectionTransfer")?;
            portal.request(&session, Default::default()).await.context("RequestClipboard")?;
            anyhow::Ok((owner_changed, transfers))
        };
        match setup.await {
            Ok((owner_changed, transfers)) => {
                let _ = ready_tx.send(Ok(()));
                run(portal.clone(), &session, backend, owner_changed, transfers).await;
            }
            Err(e) => drop(ready_tx.send(Err(e))),
        }
    });
    match ready_rx.await {
        Ok(Ok(())) => Some((clipboard, task)),
        Ok(Err(e)) => {
            tracing::warn!("clipboard unavailable: {e:#}");
            None
        }
        Err(_) => {
            tracing::warn!("clipboard unavailable: setup task ended early");
            None
        }
    }
}

/// Whether a signal's session is ours. The portal addresses these signals to the session's
/// creator, so this is a guard, not a filter; `Session` hides its path, so compare the `Debug` form.
fn ours(ours: &Rd, signal: &Rd) -> bool {
    format!("{ours:?}") == format!("{signal:?}")
}

async fn run(
    portal: Arc<ClipboardPortal>,
    session: &Arc<Rd>,
    mut backend: Backend,
    owner_changed: impl Stream<Item = (Rd, SelectionOwnerChanged)>,
    transfers: impl Stream<Item = (Rd, String, u32)>,
) {
    pin_mut!(owner_changed, transfers);
    // The text a paste in another app is served from: the last `Set`.
    let held: Arc<Mutex<Option<String>>> = Arc::default();
    loop {
        tokio::select! {
            command = backend.commands.recv() => match command {
                None => break,
                Some(Command::Set { text, done }) => {
                    *held.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
                    let result = portal.set_selection(session, SetSelectionOptions::default().set_mime_types(&TEXT_MIMES)).await;
                    let result = result.map_err(|e| ClipboardError::Portal(format!("SetSelection: {e}")));
                    if result.is_ok() {
                        backend.publish(TEXT_MIMES.iter().map(|m| (*m).to_owned()).collect(), true);
                    }
                    let _ = done.send(result);
                }
                Some(Command::Read { mime, done }) => {
                    let (portal, session) = (portal.clone(), session.clone());
                    tokio::spawn(async move {
                        let _ = done.send(read(&portal, &session, mime).await);
                    });
                }
            },
            Some((signal_session, changed)) = owner_changed.next() => {
                let ours = ours(session, &signal_session);
                tracing::debug!(ours, mimes = ?changed.mime_types(), owner = ?changed.session_is_owner(), "clipboard owner changed");
                if ours {
                    backend.publish(changed.mime_types().to_vec(), changed.session_is_owner().unwrap_or(false));
                }
            },
            Some((signal_session, mime, serial)) = transfers.next() => {
                let ours = ours(session, &signal_session);
                tracing::debug!(ours, %mime, serial, "clipboard transfer requested");
                if ours {
                    let (portal, session, held) = (portal.clone(), session.clone(), held.clone());
                    tokio::spawn(async move { transfer(&portal, &session, &held, &mime, serial).await });
                }
            },
        }
    }
}

/// Answers another app's paste: hands it our text through the pipe the portal opens.
async fn transfer(portal: &ClipboardPortal, session: &Rd, held: &Mutex<Option<String>>, mime: &str, serial: u32) {
    let text = held.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|_| TEXT_MIMES.contains(&mime));
    let sent = async {
        let fd: OwnedFd = portal.selection_write(session, serial).await.context("SelectionWrite")?.into();
        let Some(text) = text else { anyhow::bail!("asked for {mime}, which we do not hold") };
        write_all(fd, text.into_bytes()).await
    }
    .await;
    if let Err(e) = &sent {
        tracing::warn!("clipboard transfer failed: {e:#}");
    }
    if let Err(e) = portal.selection_write_done(session, serial, sent.is_ok()).await {
        tracing::warn!("SelectionWriteDone failed: {e}");
    }
}

async fn write_all(fd: OwnedFd, bytes: Vec<u8>) -> Result<()> {
    let mut sink = pipe::Sender::from_owned_fd(fd).context("clipboard write fd is not a pipe")?;
    tokio::time::timeout(PIPE_TIMEOUT, async {
        sink.write_all(&bytes).await?;
        sink.shutdown().await
    })
    .await
    .context("the receiving app did not read the clipboard in time")?
    .context("write clipboard text")
}

/// Reads the selection as `mime`, at most the size cap plus one byte (so the caller can see it
/// was too large). The whole exchange has one deadline: KDE may never answer a read of a format
/// the owner does not offer.
async fn read(portal: &ClipboardPortal, session: &Rd, mime: &str) -> Result<Vec<u8>, ClipboardError> {
    let portal_err = |what: &str, e: &dyn std::fmt::Display| ClipboardError::Portal(format!("{what}: {e}"));
    tokio::time::timeout(PIPE_TIMEOUT, async {
        let fd: OwnedFd = portal.selection_read(session, mime).await.map_err(|e| portal_err("SelectionRead", &e))?.into();
        let mut source = pipe::Receiver::from_owned_fd(fd).map_err(|e| portal_err("clipboard read fd", &e))?;
        let mut bytes = Vec::new();
        (&mut source).take(MAX_TEXT_BYTES as u64 + 1).read_to_end(&mut bytes).await.map_err(|e| portal_err("read clipboard", &e))?;
        Ok(bytes)
    })
    .await
    .map_err(|_| ClipboardError::Timeout)?
}
