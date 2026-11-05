//! Wayland screen coordinates for AT-SPI elements.
//!
//! `GetExtents(SCREEN)` is wrong on Wayland (Qt and GTK4 report window-relative numbers). What
//! is reliable is each element's WINDOW-relative extents plus where the compositor put the
//! window, so:
//!
//! `screen(el) = kwin.clientGeometry.xy + (WINDOW(el).xy - WINDOW(toplevel frame).xy)`
//!
//! The toplevel's own origin is subtracted because some toolkits (Firefox, CSD shadows) count
//! from a buffer origin that is not the client area. When the sizes disagree the pairing is
//! suspect and no coordinates are given at all: a missing box beats a wrong one.

use atspi::{State, StateSet};
use gui_ssh_geometry::ScreenRect;

use crate::model::{IRect, ObjRef};
use crate::windows::KwinWindow;

/// Window sizes may differ by this many logical pixels (fractional geometry rounds).
const SIZE_TOLERANCE: f64 = 4.0;

/// A toplevel window as AT-SPI describes it.
#[derive(Clone, Debug)]
pub struct Frame {
    pub obj: ObjRef,
    pub app_name: String,
    pub pid: Option<u32>,
    pub title: String,
    pub states: StateSet,
    /// WINDOW-relative extents of the frame itself.
    pub extents: Option<IRect>,
}

/// Maps WINDOW-relative element rectangles into compositor logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    dx: f64,
    dy: f64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AnchorError {
    NoFrameExtents,
    SizeMismatch,
}

impl AnchorError {
    pub fn describe(&self) -> &'static str {
        match self {
            Self::NoFrameExtents => "the window reports no size",
            Self::SizeMismatch => "AT-SPI and KWin disagree on the window size",
        }
    }
}

impl Anchor {
    pub fn new(frame: Option<IRect>, kwin: &KwinWindow) -> Result<Self, AnchorError> {
        let frame = frame.filter(IRect::has_area).ok_or(AnchorError::NoFrameExtents)?;
        let [cx, cy, cw, ch] = kwin.client;
        if (f64::from(frame.width) - cw).abs() > SIZE_TOLERANCE || (f64::from(frame.height) - ch).abs() > SIZE_TOLERANCE {
            return Err(AnchorError::SizeMismatch);
        }
        Ok(Self { dx: cx - f64::from(frame.x), dy: cy - f64::from(frame.y) })
    }

    pub fn to_screen(self, r: IRect) -> ScreenRect {
        ScreenRect {
            x: f64::from(r.x) + self.dx,
            y: f64::from(r.y) + self.dy,
            width: f64::from(r.width),
            height: f64::from(r.height),
        }
    }
}

/// How well a KWin window fits an AT-SPI frame: 0 = not at all. Same pid is required when both
/// pids are known; titles then rank candidates.
fn score(frame: &Frame, win: &KwinWindow) -> u32 {
    if win.popup {
        return 0;
    }
    let pid_ok = match (frame.pid, win.pid) {
        (Some(a), Some(b)) => i64::from(a) == b,
        _ => false,
    };
    let (title, caption) = (frame.title.to_lowercase(), win.caption.to_lowercase());
    let title_match = if title.is_empty() || caption.is_empty() {
        0
    } else if title == caption {
        3
    } else if caption.contains(&title) || title.contains(&caption) {
        2
    } else {
        0
    };
    match (pid_ok, title_match) {
        (true, t) => 10 + t + u32::from(win.active) + u32::from(frame.states.contains(State::Active)),
        // Sandboxed apps may report another pid; an exact title is then the only evidence.
        (false, 3) if frame.pid.is_none() || win.pid.is_none() || win.pid == Some(0) => 3,
        _ => 0,
    }
}

/// The KWin window that is `frame`, if one fits well enough.
pub fn kwin_for_frame<'a>(frame: &Frame, wins: &'a [KwinWindow]) -> Option<&'a KwinWindow> {
    wins.iter().map(|w| (score(frame, w), w)).filter(|(s, _)| *s > 0).max_by_key(|(s, _)| *s).map(|(_, w)| w)
}

/// The AT-SPI frame that is `win`; used to start from KWin's active window.
pub fn frame_for_kwin<'a>(win: &KwinWindow, frames: &'a [Frame]) -> Option<&'a Frame> {
    frames.iter().map(|f| (score(f, win), f)).filter(|(s, _)| *s > 0).max_by_key(|(s, _)| *s).map(|(_, f)| f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(caption: &str, pid: i64, client: [f64; 4], active: bool) -> KwinWindow {
        KwinWindow { caption: caption.into(), pid: Some(pid), class: String::new(), active, popup: false, client }
    }

    fn frame(title: &str, pid: u32, extents: IRect) -> Frame {
        Frame {
            obj: ObjRef { bus: ":1.5".into(), path: "/f".into() },
            app_name: "app".into(),
            pid: Some(pid),
            title: title.into(),
            states: StateSet::empty(),
            extents: Some(extents),
        }
    }

    const fn r(x: i32, y: i32, width: i32, height: i32) -> IRect {
        IRect { x, y, width, height }
    }

    #[test]
    fn qt_window_origin_is_the_kwin_client_origin() {
        // Konsole: frame at WINDOW (0,0,911,552); KWin client at (437,119). Element at (10,20).
        let a = Anchor::new(Some(r(0, 0, 911, 552)), &win("k", 1, [437.0, 119.0, 911.0, 552.0], true)).unwrap();
        let s = a.to_screen(r(10, 20, 100, 30));
        assert_eq!((s.x, s.y, s.width, s.height), (447.0, 139.0, 100.0, 30.0));
    }

    #[test]
    fn csd_shadow_offset_is_subtracted() {
        // Firefox: frame WINDOW extents start at (26,23); client at (128,43). A link at WINDOW
        // (126,123) is 100,100 inside the client area.
        let a = Anchor::new(Some(r(26, 23, 1280, 776)), &win("f", 1, [128.0, 43.0, 1280.0, 776.8], true)).unwrap();
        let s = a.to_screen(r(126, 123, 50, 20));
        assert_eq!((s.x, s.y), (228.0, 143.0));
    }

    #[test]
    fn fractional_kwin_geometry_is_kept() {
        let a = Anchor::new(Some(r(0, 0, 980, 640)), &win("g", 1, [278.4, 112.8, 980.0, 640.0], true)).unwrap();
        assert_eq!(a.to_screen(r(0, 0, 1, 1)).x, 278.4);
    }

    #[test]
    fn size_disagreement_refuses_coordinates() {
        let err = Anchor::new(Some(r(0, 0, 800, 600)), &win("w", 1, [0.0, 0.0, 900.0, 600.0], true));
        assert_eq!(err, Err(AnchorError::SizeMismatch));
        assert_eq!(Anchor::new(Some(r(0, 0, 0, 0)), &win("w", 1, [0.0, 0.0, 9.0, 9.0], true)), Err(AnchorError::NoFrameExtents));
        assert_eq!(Anchor::new(None, &win("w", 1, [0.0, 0.0, 9.0, 9.0], true)), Err(AnchorError::NoFrameExtents));
    }

    #[test]
    fn frames_pair_with_windows_by_pid_then_title() {
        let wins = [
            win("Notes - Kate", 10, [0.0; 4], false),
            win("Settings", 20, [0.0; 4], false),
            win("Calculator", 20, [0.0; 4], true),
        ];
        let f = frame("Calculator", 20, r(0, 0, 1, 1));
        assert_eq!(kwin_for_frame(&f, &wins).unwrap().caption, "Calculator");
        let sloppy = frame("Calc", 20, r(0, 0, 1, 1));
        assert_eq!(kwin_for_frame(&sloppy, &wins).unwrap().caption, "Calculator");
        // Same pid, no title overlap: the active window wins over the inactive one.
        let untitled = frame("", 20, r(0, 0, 1, 1));
        assert_eq!(kwin_for_frame(&untitled, &wins).unwrap().caption, "Calculator");
        // Another process never matches by pid.
        assert!(kwin_for_frame(&frame("Calculator", 99, r(0, 0, 1, 1)), &wins).is_none());
    }

    #[test]
    fn popups_never_pair_with_a_frame_and_active_window_finds_its_frame() {
        let mut popup = win("Calculator", 20, [0.0; 4], false);
        popup.popup = true;
        assert!(kwin_for_frame(&frame("Calculator", 20, r(0, 0, 1, 1)), &[popup]).is_none());
        let frames = [frame("Other", 5, r(0, 0, 1, 1)), frame("Calculator", 20, r(0, 0, 1, 1))];
        assert_eq!(frame_for_kwin(&win("Calculator", 20, [0.0; 4], true), &frames).unwrap().title, "Calculator");
        assert!(frame_for_kwin(&win("Ghost", 77, [0.0; 4], true), &frames).is_none());
    }
}
