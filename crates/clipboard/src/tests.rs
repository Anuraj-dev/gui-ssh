//! The handle against a fake portal backend.

use super::*;

/// A backend that holds text like the portal would: `Set` makes it the selection, `Read` returns it.
fn fake_portal(backend: Backend) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut backend = backend;
        let mut held = String::new();
        while let Some(command) = backend.commands.recv().await {
            match command {
                Command::Set { text, done } => {
                    held = text;
                    backend.publish(vec!["text/plain;charset=utf-8".into(), "text/plain".into()], true);
                    let _ = done.send(Ok(()));
                }
                Command::Read { mime, done } => {
                    let _ = done.send(if mime.starts_with("text/plain") { Ok(held.clone().into_bytes()) } else { Err(ClipboardError::Empty) });
                }
            }
        }
    })
}

/// A backend with an app-owned selection that the test changes through `publish`.
fn app_copy(backend: &Backend, mimes: &[&str]) {
    backend.publish(mimes.iter().map(|m| (*m).to_owned()).collect(), false);
}

#[tokio::test]
async fn set_then_read_returns_the_same_text() {
    let (clipboard, backend) = channel();
    let _portal = fake_portal(backend);
    clipboard.set_text("héllo\nworld".into()).await.unwrap();
    assert_eq!(clipboard.read_text().await.unwrap(), "héllo\nworld");
    assert!(clipboard.offer().ours);
}

#[tokio::test]
async fn oversized_text_never_reaches_the_backend() {
    let (clipboard, mut backend) = channel();
    let big = "x".repeat(MAX_TEXT_BYTES + 1);
    assert!(matches!(clipboard.set_text(big).await, Err(ClipboardError::TooLarge { .. })));
    assert!(backend.commands.try_recv().is_err());
}

#[tokio::test]
async fn a_dropped_backend_means_unavailable() {
    let (clipboard, backend) = channel();
    drop(backend);
    assert_eq!(clipboard.set_text("a".into()).await, Err(ClipboardError::Unavailable));
}

#[tokio::test(start_paused = true)]
async fn a_silent_backend_times_out() {
    let (clipboard, _backend) = channel();
    assert_eq!(clipboard.set_text("a".into()).await, Err(ClipboardError::Timeout));
}

#[tokio::test]
async fn oversized_clipboard_text_is_refused_on_read() {
    let (clipboard, mut backend) = channel();
    app_copy(&backend, &["text/plain"]);
    let read = tokio::spawn({
        let clipboard = clipboard.clone();
        async move { clipboard.read_text().await }
    });
    let Some(Command::Read { done, .. }) = backend.commands.recv().await else { panic!("no read") };
    done.send(Ok(vec![b'a'; MAX_TEXT_BYTES + 1])).unwrap();
    assert!(matches!(read.await.unwrap(), Err(ClipboardError::TooLarge { .. })));
}

#[tokio::test]
async fn non_text_and_empty_clipboards_say_so() {
    let (clipboard, backend) = channel();
    assert_eq!(clipboard.read_text().await, Err(ClipboardError::Empty));
    app_copy(&backend, &["image/png"]);
    assert_eq!(clipboard.read_text().await, Err(ClipboardError::NoText(vec!["image/png".into()])));
}

#[tokio::test]
async fn invalid_utf8_is_refused() {
    let (clipboard, mut backend) = channel();
    app_copy(&backend, &["text/plain"]);
    let read = tokio::spawn({
        let clipboard = clipboard.clone();
        async move { clipboard.read_text().await }
    });
    let Some(Command::Read { done, .. }) = backend.commands.recv().await else { panic!("no read") };
    done.send(Ok(vec![0xff, 0xfe])).unwrap();
    assert_eq!(read.await.unwrap(), Err(ClipboardError::NotUtf8));
}

#[tokio::test(start_paused = true)]
async fn agent_cannot_read_what_the_human_copied_earlier() {
    let (clipboard, backend) = channel();
    app_copy(&backend, &["text/plain"]);
    let since = clipboard.seq();
    assert_eq!(clipboard.read_text_for_agent(since).await, Err(ClipboardError::Stale));
}

#[tokio::test(start_paused = true)]
async fn agent_reads_a_copy_that_lands_just_after_its_keys() {
    let (clipboard, mut backend) = channel();
    let since = clipboard.seq();
    let read = tokio::spawn({
        let clipboard = clipboard.clone();
        async move { clipboard.read_text_for_agent(since).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    app_copy(&backend, &["text/plain"]);
    let Some(Command::Read { done, .. }) = backend.commands.recv().await else { panic!("no read") };
    done.send(Ok(b"copied".to_vec())).unwrap();
    assert_eq!(read.await.unwrap().unwrap(), "copied");
}

#[tokio::test(start_paused = true)]
async fn agent_is_refused_a_password_manager_copy_even_when_fresh() {
    let (clipboard, backend) = channel();
    let since = clipboard.seq();
    app_copy(&backend, &["text/plain", PASSWORD_HINT]);
    assert_eq!(clipboard.read_text_for_agent(since).await, Err(ClipboardError::PasswordManager));
}

#[tokio::test(start_paused = true)]
async fn agent_reads_back_its_own_write_without_asking_the_target() {
    let (clipboard, backend) = channel();
    let _portal = fake_portal(backend);
    let since = clipboard.seq();
    clipboard.set_text("mine".into()).await.unwrap();
    assert_eq!(clipboard.read_text_for_agent(since).await.unwrap(), "mine");
}

#[tokio::test(start_paused = true)]
async fn wait_copy_ignores_our_writes_and_times_out_without_a_copy() {
    let (clipboard, backend) = channel();
    let _portal = fake_portal(backend);
    let since = clipboard.seq();
    clipboard.set_text("mine".into()).await.unwrap();
    assert_eq!(clipboard.wait_copy(since, Duration::from_millis(1500)).await, None);
}

#[tokio::test(start_paused = true)]
async fn wait_copy_returns_the_offer_of_a_later_copy() {
    let (clipboard, backend) = channel();
    let since = clipboard.seq();
    let waiting = tokio::spawn({
        let clipboard = clipboard.clone();
        async move { clipboard.wait_copy(since, Duration::from_millis(1500)).await }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    app_copy(&backend, &["text/plain"]);
    let offer = waiting.await.unwrap().unwrap();
    assert_eq!(offer.mimes, vec!["text/plain".to_owned()]);
}
