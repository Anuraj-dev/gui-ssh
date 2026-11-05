//! The text the Agent reads: a one-line window header, one line per element, and a footer
//! that says when the answer was cut and how to narrow it.

use std::fmt::Write;

use gui_ssh_geometry::ShotRect;

use crate::model::Element;
use crate::tree::Truncation;

/// Hard ceiling on the text of one result, whatever the element cap says.
const MAX_CHARS: usize = 16_000;

pub struct Header<'a> {
    pub app: &'a str,
    pub title: &'a str,
    pub bbox: Option<ShotRect>,
    /// Why `bbox` (and element boxes) are missing.
    pub unplaced: Option<&'a str>,
    pub walked: usize,
    pub walk: Option<Truncation>,
    pub matched: usize,
}

pub fn render(header: &Header, elements: &[Element]) -> String {
    let mut out = String::new();
    let _ = write!(out, "window \"{}\"", header.title);
    if !header.app.is_empty() && header.app != header.title {
        let _ = write!(out, " ({})", header.app);
    }
    match (header.bbox, header.unplaced) {
        (Some(b), _) => {
            let _ = write!(out, " {}", bbox_text(&b));
        }
        (None, Some(why)) => {
            let _ = write!(out, " no boxes: {why}");
        }
        (None, None) => {}
    }
    let _ = writeln!(out, " | {} nodes walked, {} elements", header.walked, header.matched);

    let mut shown = 0;
    for e in elements {
        let line = element_line(e);
        if out.len() + line.len() > MAX_CHARS {
            break;
        }
        out.push_str(&line);
        shown += 1;
    }
    if shown < header.matched {
        let _ = writeln!(
            out,
            "showing {shown} of {}: narrow with ui_find (role/name) or another app",
            header.matched
        );
    }
    match header.walk {
        Some(Truncation::Nodes) => out.push_str("walk stopped at the node limit; the tree is larger than shown\n"),
        Some(Truncation::Depth) => out.push_str("walk stopped at the depth limit; deeper content is not shown\n"),
        Some(Truncation::Time) => out.push_str("walk ran out of time; the result may be incomplete\n"),
        None => {}
    }
    out
}

fn element_line(e: &Element) -> String {
    let mut line = format!("{} {} \"{}\"", e.id, e.role, e.name);
    if !e.states.is_empty() {
        let _ = write!(line, " {{{}}}", e.states.join(","));
    }
    if !e.actions.is_empty() {
        let _ = write!(line, " [{}]", e.actions.join(","));
    }
    match &e.bbox {
        Some(b) => {
            let _ = write!(line, " {}", bbox_text(b));
        }
        None => line.push_str(" no-box"),
    }
    line.push('\n');
    line
}

/// `x,y WxH` in screenshot pixels.
fn bbox_text(b: &ShotRect) -> String {
    format!("{},{} {}x{}", b.x, b.y, b.width, b.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &str, name: &str, bbox: Option<ShotRect>) -> Element {
        Element {
            id: id.into(),
            role: "button".into(),
            name: name.into(),
            states: vec![],
            actions: vec!["Press".into()],
            bbox,
        }
    }

    fn header(matched: usize) -> Header<'static> {
        Header {
            app: "kcalc",
            title: "Calculator",
            bbox: Some(ShotRect { x: 83, y: 41, width: 250, height: 333 }),
            unplaced: None,
            walked: 64,
            walk: None,
            matched,
        }
    }

    #[test]
    fn lines_are_compact_and_carry_what_the_agent_needs() {
        let mut seven = el("e1", "Seven", Some(ShotRect { x: 93, y: 141, width: 51, height: 31 }));
        seven.states = vec!["focused"];
        let text = render(&header(2), &[seven, el("e2", "Add", None)]);
        assert_eq!(
            text,
            "window \"Calculator\" (kcalc) 83,41 250x333 | 64 nodes walked, 2 elements\n\
             e1 button \"Seven\" {focused} [Press] 93,141 51x31\n\
             e2 button \"Add\" [Press] no-box\n"
        );
    }

    #[test]
    fn cut_results_say_so_and_how_to_narrow() {
        let mut h = header(5);
        h.walk = Some(Truncation::Time);
        let text = render(&h, &[el("e1", "Seven", None)]);
        assert!(text.contains("showing 1 of 5: narrow with ui_find"), "{text}");
        assert!(text.contains("ran out of time"));
    }

    #[test]
    fn unplaced_windows_explain_why() {
        let mut h = header(0);
        h.bbox = None;
        h.unplaced = Some("AT-SPI and KWin disagree on the window size");
        assert!(render(&h, &[]).starts_with("window \"Calculator\" (kcalc) no boxes: AT-SPI and KWin disagree"));
    }

    #[test]
    fn output_is_capped_in_characters() {
        let many: Vec<_> = (0..2000).map(|i| el(&format!("e{i}"), &"n".repeat(50), None)).collect();
        let text = render(&header(many.len()), &many);
        assert!(text.len() < MAX_CHARS + 200, "{}", text.len());
        assert!(text.contains("narrow with ui_find"));
    }
}
