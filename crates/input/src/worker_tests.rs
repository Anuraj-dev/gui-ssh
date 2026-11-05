use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::*;

/// Records every event in order, with the thread it ran on, and tracks what is held.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<Event>>>);

impl Log {
    fn events(&self) -> Vec<Event> {
        self.0.lock().unwrap().clone()
    }
}

/// The scroll event with this `dx` makes the fake fail after it has been recorded, the way the
/// real emitter fails after queueing an event's bytes.
const FAIL: Event = Event::Scroll { dx: 99, dy: 0 };

struct Fake {
    log: Log,
    down: Down,
    /// Blocks every emit until the test sends a unit, if set.
    gate: Option<mpsc::Receiver<()>>,
    /// Tells the test when the thread has dropped its emitter, i.e. exited.
    _exited: mpsc::Sender<()>,
    ran_on: Arc<Mutex<Vec<String>>>,
}

impl Emit for Fake {
    fn emit(&mut self, event: Event) -> Result<(), InputError> {
        if let Some(gate) = &self.gate {
            gate.recv().unwrap();
        }
        self.ran_on.lock().unwrap().push(std::thread::current().name().unwrap_or("").to_owned());
        self.log.0.lock().unwrap().push(event);
        match event {
            Event::Button { button, pressed: true } => drop(self.down.buttons.insert(button)),
            Event::Button { button, pressed: false } => drop(self.down.buttons.remove(&button)),
            Event::Key { evdev, pressed: true } => drop(self.down.keys.insert(evdev)),
            Event::Key { evdev, pressed: false } => drop(self.down.keys.remove(&evdev)),
            _ => {}
        }
        if event == FAIL { Err(InputError::CompositorBusy) } else { Ok(()) }
    }

    fn down(&self) -> Down {
        self.down.clone()
    }
}

struct Rig {
    worker: Worker,
    log: Log,
    exited: mpsc::Receiver<()>,
    ran_on: Arc<Mutex<Vec<String>>>,
}

fn rig(gate: Option<mpsc::Receiver<()>>) -> Rig {
    let (tx, exited) = mpsc::channel();
    let log = Log::default();
    let ran_on = Arc::new(Mutex::new(Vec::new()));
    let fake = Fake { log: log.clone(), down: Down::default(), gate, _exited: tx, ran_on: ran_on.clone() };
    Rig { worker: Worker::spawn(fake).unwrap(), log, exited, ran_on }
}

fn block_on<T>(f: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

fn key(evdev: u32, pressed: bool) -> Event {
    Event::Key { evdev, pressed }
}

fn click(pressed: bool) -> Event {
    Event::Button { button: Button::Left, pressed }
}

#[test]
fn events_from_every_clone_run_in_the_order_they_were_queued() {
    let r = rig(None);
    let other = r.worker.clone();
    let expected: Vec<Event> = (0..40).map(|i| Event::MoveTo { x: i as f32, y: 0.0 }).collect();
    // Queue everything first without awaiting, alternating handles, then wait for all.
    let pending: Vec<_> = expected
        .iter()
        .enumerate()
        .map(|(i, &e)| if i % 2 == 0 { r.worker.events(vec![e]) } else { other.events(vec![e]) })
        .collect();
    block_on(async {
        for p in pending {
            p.await.unwrap();
        }
    });
    assert_eq!(r.log.events(), expected);
}

#[test]
fn a_dropped_future_still_runs_its_events_in_order() {
    // This is how a `Drop` queues releases it cannot await.
    let r = rig(None);
    drop(r.worker.events(vec![key(30, true)]));
    drop(r.worker.events(vec![key(30, false)]));
    block_on(r.worker.events(vec![click(true)])).unwrap();
    assert_eq!(r.log.events(), [key(30, true), key(30, false), click(true)]);
}

#[test]
fn emission_runs_on_the_input_thread_and_the_future_waits_for_it() {
    let (open, gate) = mpsc::channel();
    let r = rig(Some(gate));
    block_on(async {
        let mut pending = Box::pin(r.worker.events(vec![key(30, true)]));
        // The gated emit cannot finish, so the future must stay pending while the runtime stays
        // free to time out. A slow machine cannot make this pass wrongly.
        assert!(tokio::time::timeout(Duration::from_millis(50), &mut pending).await.is_err());
        open.send(()).unwrap();
        pending.await.unwrap();
    });
    assert_eq!(*r.ran_on.lock().unwrap(), ["eis-input"]);
}

#[test]
fn an_error_reaches_the_caller_and_the_thread_keeps_serving() {
    let r = rig(None);
    let err = block_on(r.worker.events(vec![FAIL])).unwrap_err();
    assert!(matches!(err, InputError::CompositorBusy), "{err:?}");
    block_on(r.worker.events(vec![click(true)])).unwrap();
    assert_eq!(r.log.events(), [FAIL, click(true)]);
}

#[test]
fn a_failed_batch_stops_and_releases_what_it_pressed_but_not_what_was_held_before() {
    let r = rig(None);
    block_on(r.worker.events(vec![key(42, true)])).unwrap(); // held before the batch
    let batch = vec![key(29, true), click(true), FAIL, key(30, true)];
    let err = block_on(r.worker.events(batch)).unwrap_err();
    assert!(matches!(err, InputError::CompositorBusy), "{err:?}");
    assert_eq!(r.log.events(), [key(42, true), key(29, true), click(true), FAIL, click(false), key(29, false)]);
}

#[test]
fn release_all_releases_buttons_then_keys_newest_first() {
    let r = rig(None);
    block_on(r.worker.events(vec![key(29, true), key(30, true), click(true)])).unwrap();
    block_on(r.worker.release_all()).unwrap();
    assert_eq!(
        r.log.events()[3..],
        [click(false), key(30, false), key(29, false)],
    );
    block_on(r.worker.release_all()).unwrap();
    assert_eq!(r.log.events().len(), 6, "nothing left to release");
}

#[test]
fn the_thread_exits_when_the_last_handle_is_dropped() {
    let r = rig(None);
    let clone = r.worker.clone();
    drop(r.worker);
    block_on(clone.events(vec![click(true)])).unwrap();
    assert!(r.exited.try_recv().is_err(), "a handle is still alive");
    drop(clone);
    // `Disconnected` means the emitter, and so the thread, was dropped.
    assert_eq!(r.exited.recv_timeout(Duration::from_secs(10)), Err(mpsc::RecvTimeoutError::Disconnected));
}

#[test]
fn a_dead_thread_fails_requests_instead_of_hanging() {
    let panics = Arc::new(AtomicBool::new(false));
    struct Panics(Arc<AtomicBool>);
    impl Emit for Panics {
        fn emit(&mut self, _: Event) -> Result<(), InputError> {
            self.0.store(true, Ordering::SeqCst);
            panic!("emitter bug");
        }
        fn down(&self) -> Down {
            Down::default()
        }
    }
    let worker = Worker::spawn(Panics(panics.clone())).unwrap();
    let first = block_on(worker.events(vec![click(true)]));
    assert!(matches!(first, Err(InputError::Stopped)), "{first:?}");
    assert!(panics.load(Ordering::SeqCst));
    let later = block_on(worker.events(vec![click(true)]));
    assert!(matches!(later, Err(InputError::Stopped)), "{later:?}");
}
