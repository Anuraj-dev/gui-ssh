//! Getting events onto the EIS socket without outrunning the compositor.
//!
//! KWin hands a batch of events read in one go to clients out of order: each modifier change is
//! sent at once, the key events only after the batch, so `a` then Shift+`b` can reach the client
//! as Shift+`a`, `b`. So one event is outstanding at a time: every event is followed by an
//! `ei_connection.sync` whose reply says the compositor has read it. That also keeps the socket
//! from filling up in normal use; when it does fill anyway, the bytes stay queued in order and
//! [`flush_all`] waits for room.

use std::os::fd::BorrowedFd;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

/// Counts `ei_callback.done` replies so a sender can wait for its own.
#[derive(Default)]
pub(crate) struct Roundtrips {
    done: Mutex<u64>,
    changed: Condvar,
}

impl Roundtrips {
    pub(crate) fn finished(&self) {
        *self.done.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.changed.notify_all();
    }

    /// Waits until `ticket` replies have arrived. Returns false on timeout.
    pub(crate) fn wait(&self, ticket: u64, timeout: Duration) -> bool {
        let done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        let (_done, result) = self
            .changed
            .wait_timeout_while(done, timeout, |done| *done < ticket)
            .unwrap_or_else(|e| e.into_inner());
        !result.timed_out()
    }
}

/// Calls `flush` until it stops reporting a full socket, waiting for `fd` to become writable in
/// between. Returns `Err(EAGAIN)` only if the socket stays full for all of `budget`; unsent bytes
/// stay queued in order for the next flush.
pub(crate) fn flush_all(
    fd: BorrowedFd<'_>,
    budget: Duration,
    mut flush: impl FnMut() -> Result<(), Errno>,
) -> Result<(), Errno> {
    let deadline = Instant::now() + budget;
    loop {
        match flush() {
            Err(Errno::AGAIN) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(Errno::AGAIN);
                }
                let timeout = Timespec { tv_sec: left.as_secs() as _, tv_nsec: left.subsec_nanos() as _ };
                match poll(&mut [PollFd::from_borrowed_fd(fd, PollFlags::OUT)], Some(&timeout)) {
                    Ok(_) | Err(Errno::INTR) => {}
                    Err(e) => return Err(e),
                }
            }
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    #[test]
    fn a_full_socket_is_waited_out_and_every_byte_arrives_in_order() {
        let (writer, mut reader) = UnixStream::pair().unwrap();
        writer.set_nonblocking(true).unwrap();
        let sent: Vec<u8> = (0..2_000_000u32).map(|i| i as u8).collect();
        let mut offset = 0;
        let consumer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50)); // the socket fills meanwhile
            let mut got = Vec::new();
            reader.read_to_end(&mut got).unwrap();
            got
        });
        let result = flush_all(writer.as_fd(), Duration::from_secs(10), || {
            while offset < sent.len() {
                match (&writer).write(&sent[offset..]) {
                    Ok(n) => offset += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Err(Errno::AGAIN),
                    Err(e) => panic!("{e}"),
                }
            }
            Ok(())
        });
        assert_eq!(result, Ok(()));
        drop(writer);
        assert!(consumer.join().unwrap() == sent);
    }

    #[test]
    fn a_socket_that_stays_full_reports_again_after_the_budget() {
        let (writer, _reader) = UnixStream::pair().unwrap();
        let start = Instant::now();
        // poll says writable here, so this exercises the budget with a flush that never succeeds.
        let result = flush_all(writer.as_fd(), Duration::from_millis(20), || Err(Errno::AGAIN));
        assert_eq!(result, Err(Errno::AGAIN));
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn real_errors_are_not_retried() {
        let (writer, _reader) = UnixStream::pair().unwrap();
        let mut calls = 0;
        let result = flush_all(writer.as_fd(), Duration::from_secs(5), || {
            calls += 1;
            Err(Errno::PIPE)
        });
        assert_eq!((result, calls), (Err(Errno::PIPE), 1));
    }

    #[test]
    fn roundtrip_wait_ends_on_the_reply_or_the_timeout() {
        let trips = Arc::new(Roundtrips::default());
        assert!(!trips.wait(1, Duration::from_millis(5)));
        let replier = trips.clone();
        std::thread::spawn(move || replier.finished());
        assert!(trips.wait(1, Duration::from_secs(5)));
    }
}
