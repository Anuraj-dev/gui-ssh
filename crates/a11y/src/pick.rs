//! Choosing which window a query is about.

use atspi::State;

use crate::anchor::{Frame, frame_for_kwin};
use crate::windows::KwinWindow;

/// Which window the Agent means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowSel {
    /// The focused window.
    Active,
    /// A window whose app name, title or class contains this text (case-insensitive).
    Named(String),
}

/// Index into `frames` of the chosen window.
pub fn pick(sel: &WindowSel, frames: &[Frame], kwin: Option<&[KwinWindow]>) -> Result<usize, String> {
    let index = match sel {
        WindowSel::Active => active(frames, kwin),
        WindowSel::Named(text) => named(text, frames, kwin),
    };
    index.ok_or_else(|| {
        let what = match sel {
            WindowSel::Active => "no active window with an accessibility tree".to_owned(),
            WindowSel::Named(t) => format!("no window matches \"{t}\""),
        };
        format!("{what}; windows: {}", titles(frames))
    })
}

fn active(frames: &[Frame], kwin: Option<&[KwinWindow]>) -> Option<usize> {
    let from_kwin = kwin
        .and_then(|w| w.iter().find(|w| w.active && !w.popup))
        .and_then(|w| frame_for_kwin(w, frames))
        .and_then(|f| frames.iter().position(|x| x.obj == f.obj));
    // Without KWin (or when its active window has no tree) toolkits still flag the focused frame.
    from_kwin.or_else(|| frames.iter().position(|f| f.states.contains(State::Active)))
}

fn named(text: &str, frames: &[Frame], kwin: Option<&[KwinWindow]>) -> Option<usize> {
    let want = text.trim().to_lowercase();
    if want.is_empty() {
        return None;
    }
    let mut hits: Vec<usize> = (0..frames.len())
        .filter(|i| frames[*i].app_name.to_lowercase().contains(&want) || frames[*i].title.to_lowercase().contains(&want))
        .collect();
    if hits.is_empty() {
        // The window class (org.kde.kcalc) is often the only handle an Agent knows.
        for win in kwin.unwrap_or_default().iter().filter(|w| w.class.to_lowercase().contains(&want)) {
            if let Some(f) = frame_for_kwin(win, frames).and_then(|f| frames.iter().position(|x| x.obj == f.obj)) {
                hits.push(f);
            }
        }
    }
    hits.sort_by_key(|i| (!frames[*i].states.contains(State::Active), !frames[*i].states.contains(State::Showing)));
    hits.first().copied()
}

fn titles(frames: &[Frame]) -> String {
    let mut list: Vec<String> = frames
        .iter()
        .filter(|f| !f.title.is_empty() || !f.app_name.is_empty())
        .map(|f| if f.title.is_empty() { f.app_name.clone() } else { format!("{} ({})", f.title, f.app_name) })
        .collect();
    list.truncate(12);
    list.join("; ")
}

#[cfg(test)]
mod tests {
    use atspi::StateSet;

    use super::*;
    use crate::model::ObjRef;

    fn frame(app: &str, title: &str, pid: u32, active: bool) -> Frame {
        Frame {
            obj: ObjRef { bus: format!(":1.{pid}"), path: format!("/{title}") },
            app_name: app.into(),
            pid: Some(pid),
            title: title.into(),
            states: if active { StateSet::new(State::Active | State::Showing) } else { StateSet::new(State::Showing) },
            extents: None,
        }
    }

    fn win(caption: &str, class: &str, pid: i64, active: bool) -> KwinWindow {
        KwinWindow { caption: caption.into(), pid: Some(pid), class: class.into(), active, popup: false, client: [0.0; 4] }
    }

    #[test]
    fn active_follows_kwin_then_falls_back_to_the_active_state() {
        let frames = [frame("konsole", "zsh", 1, true), frame("kcalc", "Calculator", 2, false)];
        let wins = [win("zsh", "konsole", 1, false), win("Calculator", "org.kde.kcalc", 2, true)];
        assert_eq!(pick(&WindowSel::Active, &frames, Some(&wins)), Ok(1), "KWin is authoritative");
        assert_eq!(pick(&WindowSel::Active, &frames, None), Ok(0), "toolkit Active state without KWin");
        assert!(pick(&WindowSel::Active, &[frame("a", "b", 3, false)], None).is_err());
    }

    #[test]
    fn named_matches_app_title_or_class_and_prefers_the_active_window() {
        let frames = [
            frame("konsole", "build", 1, false),
            frame("konsole", "zsh", 1, true),
            frame("kcalc", "Calculator", 2, false),
        ];
        let wins = [win("Calculator", "org.kde.kcalc", 2, false)];
        assert_eq!(pick(&WindowSel::Named("KONSOLE".into()), &frames, None), Ok(1));
        assert_eq!(pick(&WindowSel::Named("calculator".into()), &frames, None), Ok(2));
        assert_eq!(pick(&WindowSel::Named("org.kde".into()), &frames, Some(&wins)), Ok(2));
    }

    #[test]
    fn a_miss_lists_the_windows_that_exist() {
        let frames = [frame("kcalc", "Calculator", 2, false)];
        let err = pick(&WindowSel::Named("firefox".into()), &frames, None).unwrap_err();
        assert!(err.contains("firefox") && err.contains("Calculator (kcalc)"), "{err}");
        assert!(pick(&WindowSel::Named("  ".into()), &frames, None).is_err());
    }
}
