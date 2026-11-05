//! The input thread. EIS emission blocks (it waits for the socket to be writable and for a
//! compositor roundtrip after every key or button), so it runs on one dedicated OS thread, never
//! on an async runtime. Callers queue requests on a channel and await a reply.
//!
//! The channel is the single FIFO for all callers (Viewer, Agent, the `act` subcommand): requests
//! run one at a time in the order they were queued, and a request is queued the moment
//! [`Worker::events`] is called, not when its future is first polled. That is what lets a `Drop`
//! queue releases it cannot await, and keeps those releases behind everything queued earlier.
//!
//! The thread exits when the last [`Worker`] handle is dropped.

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::mpsc;

use tokio::sync::oneshot;

use crate::eis::{Button, InputError};

/// One low-level input event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Absolute pointer motion in compositor logical coordinates.
    MoveTo { x: f32, y: f32 },
    Button { button: Button, pressed: bool },
    /// Wheel scroll in detents; positive `dy` scrolls down, positive `dx` scrolls right.
    Scroll { dx: i32, dy: i32 },
    /// Smooth scroll in logical pixels (trackpad-style).
    ScrollPixels { dx: f32, dy: f32 },
    Key { evdev: u32, pressed: bool },
}

/// Buttons and keys currently held down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Down {
    pub(crate) buttons: BTreeSet<Button>,
    pub(crate) keys: BTreeSet<u32>,
}

/// Where events go. The real implementation is the EIS socket; tests substitute their own.
pub(crate) trait Emit: Send + 'static {
    /// Sends one event and returns once the compositor has taken it. May block.
    fn emit(&mut self, event: Event) -> Result<(), InputError>;
    /// What the events emitted so far leave held.
    fn down(&self) -> Down;
}

enum Request {
    /// Emit in order; stop at the first error and release what the batch left held.
    Events(Vec<Event>),
    ReleaseAll,
}

struct Job {
    request: Request,
    reply: oneshot::Sender<Result<(), InputError>>,
}

/// Handle to the input thread. Cheap to clone.
#[derive(Clone)]
pub(crate) struct Worker {
    jobs: mpsc::Sender<Job>,
}

impl Worker {
    pub(crate) fn spawn(mut emitter: impl Emit) -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        std::thread::Builder::new().name("eis-input".into()).spawn(move || {
            // `recv` fails once every handle is gone and the queue is drained.
            while let Ok(Job { request, reply }) = queue.recv() {
                let result = match request {
                    Request::Events(events) => run_events(&mut emitter, events),
                    Request::ReleaseAll => {
                        let down = emitter.down();
                        release(&mut emitter, &down);
                        Ok(())
                    }
                };
                let _ = reply.send(result); // the caller may have stopped waiting
            }
        })?;
        Ok(Self { jobs })
    }

    /// Queues `events` as one request. The future resolves when the thread has emitted them all.
    pub(crate) fn events(&self, events: Vec<Event>) -> impl Future<Output = Result<(), InputError>> + use<> {
        self.submit(Request::Events(events))
    }

    /// Queues the release of every button and key currently held.
    pub(crate) fn release_all(&self) -> impl Future<Output = Result<(), InputError>> + use<> {
        self.submit(Request::ReleaseAll)
    }

    fn submit(&self, request: Request) -> impl Future<Output = Result<(), InputError>> + use<> {
        let (reply, answer) = oneshot::channel();
        // If the thread is gone the job, and with it `reply`, is dropped here and the future
        // resolves to `Stopped`.
        let _ = self.jobs.send(Job { request, reply });
        async move { answer.await.unwrap_or(Err(InputError::Stopped)) }
    }
}

fn run_events(emitter: &mut impl Emit, events: Vec<Event>) -> Result<(), InputError> {
    let before = emitter.down();
    for event in events {
        if let Err(e) = emitter.emit(event) {
            // Never leave a modifier or button held after an event failed part-way through. The
            // releases queue behind any bytes still unsent, so they go out in order.
            let after = emitter.down();
            release(
                emitter,
                &Down {
                    buttons: after.buttons.difference(&before.buttons).copied().collect(),
                    keys: after.keys.difference(&before.keys).copied().collect(),
                },
            );
            return Err(e);
        }
    }
    Ok(())
}

/// Best-effort release: buttons first, then keys, newest key code first.
fn release(emitter: &mut impl Emit, down: &Down) {
    for &button in &down.buttons {
        let _ = emitter.emit(Event::Button { button, pressed: false });
    }
    for &evdev in down.keys.iter().rev() {
        let _ = emitter.emit(Event::Key { evdev, pressed: false });
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
