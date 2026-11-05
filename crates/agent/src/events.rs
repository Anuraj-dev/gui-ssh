//! What the Agent just did, as typed events the Viewers can draw. One [`AgentEvent`] per Agent
//! action, emitted when the action ends, so `outcome` is final.
//!
//! Points are fractions (0..=1) of the whole frame, so a Viewer needs no knowledge of screenshot
//! scaling or the Target's resolution.

use std::time::{SystemTime, UNIX_EPOCH};

use gui_ssh_clipboard::ClipboardError;
use gui_ssh_control::HumanHasControl;
use gui_ssh_geometry::Size;
use serde::Serialize;
use tokio::sync::broadcast;

use crate::actions::ScrollDirection;
use gui_ssh_input::Button;

/// Typed text longer than this is cut in the label.
const LABEL_TEXT_CHARS: usize = 40;
/// Events a slow Viewer may fall behind by before it skips ahead.
const BACKLOG: usize = 64;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    MouseMove,
    LeftClick,
    RightClick,
    DoubleClick,
    Drag,
    Type,
    Key,
    Scroll,
    Screenshot,
    Zoom,
    ClipboardRead,
    ClipboardWrite,
    /// An accessibility action (`DoAction`) on a UI element, not a pointer event.
    UiAct,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    /// The human has control, so the input was not sent; or a clipboard rule withheld the text.
    Refused,
    /// Anything else, e.g. a coordinate outside the screenshot.
    Failed,
}

impl Outcome {
    pub fn of<T>(result: &anyhow::Result<T>) -> Self {
        match result {
            Ok(_) => Self::Done,
            Err(e) if e.is::<HumanHasControl>() || e.downcast_ref::<ClipboardError>().is_some_and(ClipboardError::is_refusal) => {
                Self::Refused
            }
            Err(_) => Self::Failed,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct AgentEvent {
    pub kind: ActionKind,
    pub outcome: Outcome,
    /// Where it happened: one point, or start and end for a drag; none for keys and observations.
    pub points: Vec<[f64; 2]>,
    pub label: String,
    /// Daemon wall clock, ms since the Unix epoch. Viewers order by arrival and age by their own
    /// clock, since the Target's clock may differ.
    pub at_ms: u64,
}

/// An Agent action, described by its arguments. Coordinates are screenshot pixels.
#[derive(Clone, Copy, Debug)]
pub enum Action<'a> {
    MouseMove([i64; 2]),
    Click(Button, [i64; 2], u32),
    Drag { from: [i64; 2], to: [i64; 2] },
    Type(&'a str),
    Key(&'a str),
    Scroll { at: [i64; 2], direction: ScrollDirection, amount: u32 },
    Screenshot,
    Zoom,
    /// Never labelled with what was read.
    ClipboardRead,
    /// Labelled with a short preview of the text.
    ClipboardWrite(&'a str),
    /// `at` is the element's centre in screenshot pixels, when it could be placed.
    Ui { at: Option<[i64; 2]>, label: &'a str },
}

impl Action<'_> {
    /// `shot` is the screenshot size the coordinates refer to; without it no points are given.
    pub fn event(&self, shot: Option<Size>, outcome: Outcome, at_ms: u64) -> AgentEvent {
        let norm = |p: &[i64; 2]| shot.map(|s| normalize(*p, s));
        let (kind, points, label) = match self {
            Self::MouseMove(at) => (ActionKind::MouseMove, vec![norm(at)], "move".to_owned()),
            Self::Click(Button::Right, at, _) => (ActionKind::RightClick, vec![norm(at)], "right click".to_owned()),
            Self::Click(_, at, n) if *n >= 2 => (ActionKind::DoubleClick, vec![norm(at)], "double click".to_owned()),
            // No Agent tool middle-clicks, so any other button reads as a left click.
            Self::Click(_, at, _) => (ActionKind::LeftClick, vec![norm(at)], "left click".to_owned()),
            Self::Drag { from, to } => (ActionKind::Drag, vec![norm(from), norm(to)], "drag".to_owned()),
            Self::Type(text) => (ActionKind::Type, vec![], typed_label(text)),
            Self::Key(spec) => (ActionKind::Key, vec![], (*spec).to_owned()),
            Self::Scroll { at, direction, amount } => {
                (ActionKind::Scroll, vec![norm(at)], format!("scroll {} ×{amount}", direction_word(*direction)))
            }
            Self::Screenshot => (ActionKind::Screenshot, vec![], "screenshot".to_owned()),
            Self::Zoom => (ActionKind::Zoom, vec![], "zoom".to_owned()),
            Self::ClipboardRead => (ActionKind::ClipboardRead, vec![], "read clipboard".to_owned()),
            Self::ClipboardWrite(text) => {
                (ActionKind::ClipboardWrite, vec![], format!("write clipboard: {}", preview(text)))
            }
            Self::Ui { at, label } => (ActionKind::UiAct, at.map_or_else(Vec::new, |p| vec![norm(&p)]), (*label).to_owned()),
        };
        let points = points.into_iter().collect::<Option<Vec<_>>>().unwrap_or_default();
        AgentEvent { kind, outcome, points, label, at_ms }
    }
}

/// Screenshot pixel (its centre) -> fraction of the frame, clamped to 0..=1.
fn normalize(p: [i64; 2], shot: Size) -> [f64; 2] {
    let axis = |v: i64, len: u32| ((v as f64 + 0.5) / f64::from(len.max(1))).clamp(0.0, 1.0);
    [axis(p[0], shot.width), axis(p[1], shot.height)]
}

/// The first 40 characters of `text`; longer text gets `…(N chars)`. Newlines show as `⏎`.
fn typed_label(text: &str) -> String {
    let total = text.chars().count();
    let shown: String = text.chars().take(LABEL_TEXT_CHARS).map(|c| if c == '\n' { '⏎' } else { c }).collect();
    if total > LABEL_TEXT_CHARS { format!("{shown}…({total} chars)") } else { shown }
}

/// The first 20 characters of clipboard text on one line; more is only counted. The label goes to
/// every Viewer and may be logged, so it carries as little of the text as is useful.
fn preview(text: &str) -> String {
    const CHARS: usize = 20;
    let total = text.chars().count();
    let shown: String = text.chars().take(CHARS).map(|c| if c.is_control() { ' ' } else { c }).collect();
    if total > CHARS { format!("{shown}…({total} chars)") } else { shown }
}

fn direction_word(d: ScrollDirection) -> &'static str {
    match d {
        ScrollDirection::Up => "up",
        ScrollDirection::Down => "down",
        ScrollDirection::Left => "left",
        ScrollDirection::Right => "right",
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Broadcast of [`AgentEvent`]s to every connected Viewer. Cheap to clone; clones share one channel.
#[derive(Clone, Debug)]
pub struct Activity {
    tx: broadcast::Sender<AgentEvent>,
}

impl Default for Activity {
    fn default() -> Self {
        Self { tx: broadcast::channel(BACKLOG).0 }
    }
}

impl Activity {
    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.tx.subscribe()
    }

    /// Whether anyone is listening, so callers can skip building events nobody reads.
    pub fn has_listeners(&self) -> bool {
        self.tx.receiver_count() > 0
    }

    pub fn emit(&self, event: AgentEvent) {
        // No Viewer connected is the normal case for `gui-ssh act`.
        let _ = self.tx.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOT: Size = Size::new(1280, 720);

    fn ev(action: Action, outcome: Outcome) -> AgentEvent {
        action.event(Some(SHOT), outcome, 5)
    }

    #[test]
    fn click_points_are_pixel_centres_as_fractions_of_the_frame() {
        let e = ev(Action::Click(Button::Left, [640, 360], 1), Outcome::Done);
        assert_eq!(e.kind, ActionKind::LeftClick);
        assert_eq!(e.points, vec![[640.5 / 1280.0, 360.5 / 720.0]]);
        let corner = ev(Action::MouseMove([1279, 719]), Outcome::Done);
        assert!(corner.points[0].iter().all(|v| *v < 1.0 && *v > 0.99));
    }

    #[test]
    fn out_of_range_points_are_clamped_for_failed_actions() {
        let e = ev(Action::MouseMove([-50, 99999]), Outcome::Failed);
        assert_eq!(e.points, vec![[0.0, 1.0]]);
    }

    #[test]
    fn click_kinds_follow_button_and_count() {
        let kind = |button, count| ev(Action::Click(button, [0, 0], count), Outcome::Done).kind;
        assert_eq!(kind(Button::Left, 1), ActionKind::LeftClick);
        assert_eq!(kind(Button::Right, 1), ActionKind::RightClick);
        assert_eq!(kind(Button::Left, 2), ActionKind::DoubleClick);
    }

    #[test]
    fn drag_has_start_and_end() {
        let e = ev(Action::Drag { from: [0, 0], to: [1279, 719] }, Outcome::Done);
        assert_eq!(e.points.len(), 2);
        assert!(e.points[0][0] < 0.01 && e.points[1][0] > 0.99);
    }

    #[test]
    fn typed_text_label_keeps_40_chars_then_counts_the_rest() {
        assert_eq!(ev(Action::Type("hello"), Outcome::Done).label, "hello");
        let forty = "a".repeat(40);
        assert_eq!(typed_label(&forty), forty, "exactly 40 is not cut");
        let long = format!("{forty}bcd");
        assert_eq!(typed_label(&long), format!("{forty}…(43 chars)"));
        // Counts characters, not bytes, and never splits one.
        assert_eq!(typed_label(&"é".repeat(41)), format!("{}…(41 chars)", "é".repeat(40)));
        assert_eq!(typed_label("a\nb"), "a⏎b");
    }

    #[test]
    fn keys_and_observations_have_no_points() {
        assert!(ev(Action::Key("ctrl+s"), Outcome::Done).points.is_empty());
        assert_eq!(ev(Action::Key("ctrl+s"), Outcome::Done).label, "ctrl+s");
        assert!(ev(Action::Screenshot, Outcome::Done).points.is_empty());
    }

    #[test]
    fn without_a_frame_size_there_are_no_points() {
        let e = Action::Drag { from: [1, 1], to: [2, 2] }.event(None, Outcome::Refused, 0);
        assert!(e.points.is_empty());
    }

    #[test]
    fn ui_action_marks_the_element_centre_when_it_was_placed() {
        let placed = ev(Action::Ui { at: Some([640, 360]), label: "Press \"Seven\"" }, Outcome::Done);
        assert_eq!((placed.kind, placed.label.as_str()), (ActionKind::UiAct, "Press \"Seven\""));
        assert_eq!(placed.points, vec![[640.5 / 1280.0, 360.5 / 720.0]]);
        assert!(ev(Action::Ui { at: None, label: "x" }, Outcome::Failed).points.is_empty());
        assert_eq!(serde_json::to_string(&placed.kind).unwrap(), "\"ui_act\"");
    }

    #[test]
    fn scroll_label_names_direction_and_amount() {
        let e = ev(Action::Scroll { at: [10, 10], direction: ScrollDirection::Down, amount: 3 }, Outcome::Done);
        assert_eq!((e.kind, e.label.as_str()), (ActionKind::Scroll, "scroll down ×3"));
    }

    #[test]
    fn event_serializes_as_snake_case_json() {
        let e = Action::Click(Button::Right, [0, 0], 1).event(Some(Size::new(2, 2)), Outcome::Refused, 9);
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"kind":"right_click","outcome":"refused","points":[[0.25,0.25]],"label":"right click","at_ms":9}"#
        );
    }

    #[test]
    fn only_the_takeover_error_counts_as_refused() {
        assert_eq!(Outcome::of(&Ok(())), Outcome::Done);
        // The action layer converts with `?`, so the error arrives wrapped in anyhow.
        let refused: anyhow::Result<()> = Err(HumanHasControl.into());
        assert_eq!(Outcome::of(&refused), Outcome::Refused);
        assert_eq!(Outcome::of(&Err::<(), _>(anyhow::anyhow!("outside the screenshot"))), Outcome::Failed);
    }

    #[test]
    fn clipboard_write_label_is_a_short_preview_and_read_has_none() {
        let write = ev(Action::ClipboardWrite("hunter2\nsecond line that is long"), Outcome::Done);
        assert_eq!((write.kind, write.label.as_str()), (ActionKind::ClipboardWrite, "write clipboard: hunter2 second line …(32 chars)"));
        assert_eq!(ev(Action::ClipboardWrite("short"), Outcome::Done).label, "write clipboard: short");
        let read = ev(Action::ClipboardRead, Outcome::Refused);
        assert_eq!((read.kind, read.label.as_str(), read.points.len()), (ActionKind::ClipboardRead, "read clipboard", 0));
    }

    #[test]
    fn clipboard_rules_count_as_refused_but_clipboard_failures_do_not() {
        let refused: anyhow::Result<()> = Err(ClipboardError::PasswordManager.into());
        assert_eq!(Outcome::of(&refused), Outcome::Refused);
        let stale: anyhow::Result<()> = Err(ClipboardError::Stale.into());
        assert_eq!(Outcome::of(&stale), Outcome::Refused);
        let failed: anyhow::Result<()> = Err(ClipboardError::Empty.into());
        assert_eq!(Outcome::of(&failed), Outcome::Failed);
    }

    #[test]
    fn viewers_receive_emitted_events() {
        let activity = Activity::default();
        assert!(!activity.has_listeners());
        let mut rx = activity.subscribe();
        assert!(activity.has_listeners());
        activity.emit(ev(Action::Screenshot, Outcome::Done));
        assert_eq!(rx.try_recv().unwrap().kind, ActionKind::Screenshot);
    }
}
