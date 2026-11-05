//! Steps 2-3: the `ssh -L` forward and the wait until it answers.

use std::net::Ipv4Addr;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

pub fn tunnel_args(host: &str, local: u16, remote: u16) -> Vec<String> {
    [
        "-N",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "ServerAliveInterval=15",
        "-L",
        &format!("{local}:127.0.0.1:{remote}"),
        host,
    ]
    .map(String::from)
    .to_vec()
}

/// A busy local port is an error, never a silent fallback: the MCP registration depends on a
/// stable URL.
pub async fn ensure_port_free(port: u16) -> Result<()> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        Ok(_) => Ok(()),
        Err(e) => bail!("local port {port} is not available ({e}): pick another with --local-port"),
    }
}

/// The running `ssh -N -L` child. Dropping it kills ssh.
pub struct Tunnel {
    child: Child,
    stderr: Option<JoinHandle<String>>,
}

impl Tunnel {
    pub fn spawn(host: &str, local: u16, remote: u16) -> Result<Self> {
        let mut child = Command::new("ssh")
            .args(tunnel_args(host, local, remote))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("could not run `ssh` (is OpenSSH installed and on PATH?)")?;
        let mut pipe = child.stderr.take().context("ssh stderr was not captured")?;
        let stderr = tokio::spawn(async move {
            let mut buf = String::new();
            let _ = pipe.read_to_string(&mut buf).await;
            buf
        });
        Ok(Self {
            child,
            stderr: Some(stderr),
        })
    }

    /// Resolves when ssh exits, with its status and stderr. Cancel-safe until it resolves.
    pub async fn exited(&mut self) -> Result<(ExitStatus, String)> {
        let status = self.child.wait().await.context("waiting for ssh")?;
        let stderr = match self.stderr.take() {
            Some(task) => task.await.unwrap_or_default(),
            None => String::new(),
        };
        Ok((status, stderr))
    }
}

/// Poll `probe` every `interval` until it succeeds or `timeout` passes. True when it succeeded.
pub async fn wait_ready<F, Fut>(mut probe: F, timeout: Duration, interval: Duration) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if probe().await {
            return true;
        }
        if tokio::time::Instant::now() + interval >= deadline {
            return false;
        }
        tokio::time::sleep(interval).await;
    }
}

/// True when `GET /` on the local port gets an HTTP response. A forward whose far end is not
/// listening yet accepts, then closes: that is "not ready".
pub async fn http_probe(port: u16) -> bool {
    let attempt = async {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
        let req = format!("GET / HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.ok()?;
        let mut head = [0u8; 5];
        s.read_exact(&mut head).await.ok()?;
        (&head == b"HTTP/").then_some(())
    };
    matches!(
        tokio::time::timeout(Duration::from_secs(2), attempt).await,
        Ok(Some(()))
    )
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn tunnel_args_forward_local_to_remote_loopback() {
        let args = tunnel_args("fedora-kde", 9000, 7878);
        assert_eq!(
            args.join(" "),
            "-N -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -L 9000:127.0.0.1:7878 fedora-kde"
        );
    }

    #[tokio::test]
    async fn wait_ready_returns_once_the_probe_succeeds() {
        let calls = AtomicUsize::new(0);
        let ok = wait_ready(
            || async { calls.fetch_add(1, Ordering::SeqCst) >= 2 },
            Duration::from_secs(2),
            Duration::from_millis(5),
        )
        .await;
        assert!(ok);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn wait_ready_gives_up_at_the_timeout() {
        let ok = wait_ready(
            || async { false },
            Duration::from_millis(40),
            Duration::from_millis(10),
        )
        .await;
        assert!(!ok);
    }

    #[tokio::test]
    async fn busy_port_is_reported_with_the_flag_to_use() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = l.local_addr().unwrap().port();
        let err = ensure_port_free(port).await.unwrap_err().to_string();
        assert!(err.contains("--local-port"), "{err}");
        drop(l);
        ensure_port_free(port).await.unwrap();
    }

    async fn serve_once(reply: &'static [u8]) -> u16 {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = [0u8; 256];
            let _ = s.read(&mut buf).await;
            let _ = s.write_all(reply).await;
        });
        port
    }

    #[tokio::test]
    async fn http_probe_accepts_http_and_rejects_a_dead_far_end() {
        assert!(
            http_probe(serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await).await
        );
        // A forward to nothing: accepts, then closes without a response.
        assert!(!http_probe(serve_once(b"").await).await);
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        assert!(!http_probe(port).await);
    }
}
