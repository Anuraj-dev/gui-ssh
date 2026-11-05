//! From walked nodes to the elements the Agent is shown: filtering (outline or role/name
//! search), clipping to the window, placing boxes in screenshot space, capping, issuing ids.

use gui_ssh_geometry::{Mapper, ShotRect};

use crate::anchor::Anchor;
use crate::ids::Store;
use crate::model::{Element, IRect, Node, state_words};
use crate::tree::document_order;

/// What the Agent asked for.
#[derive(Clone, Debug)]
pub enum Select {
    /// Controls in reading order; `include_text` adds labels, headings and the like.
    Outline { include_text: bool },
    /// Elements whose role and/or name contain the given text (case-insensitive), best first.
    Find { role: Option<String>, name: Option<String> },
}

/// Where the nodes sit, for placing boxes.
pub struct Placement {
    /// The window's own rectangle in WINDOW coordinates; boxes are clipped to it.
    pub clip: Option<IRect>,
    pub anchor: Option<Anchor>,
    pub mapper: Option<Mapper>,
}

pub struct Selection {
    pub elements: Vec<Element>,
    /// How many elements matched before the cap.
    pub matched: usize,
}

const NAME_CHARS: usize = 60;

pub fn select(nodes: &[Node], sel: &Select, place: &Placement, max: usize, store: &mut Store) -> Selection {
    let mut hits: Vec<(u8, usize, Option<ShotRect>)> = Vec::new();
    // The root is the window itself; it is the header, not an element.
    for i in document_order(nodes).into_iter().filter(|i| nodes[*i].parent.is_some()) {
        let node = &nodes[i];
        let rank = match sel {
            Select::Outline { include_text } => {
                u8::from(node.is_showing() && (node.is_interactive() || (*include_text && node.is_text())))
            }
            Select::Find { role, name } => match_rank(node, role.as_deref(), name.as_deref()),
        };
        if rank == 0 {
            continue;
        }
        if let Some(bbox) = place_box(node, place) {
            hits.push((rank, i, bbox));
        }
    }
    if matches!(sel, Select::Find { .. }) {
        // Best name match first, on-screen before off-screen; ties keep reading order.
        hits.sort_by_key(|(rank, i, _)| (std::cmp::Reverse(*rank), !nodes[*i].is_showing()));
    }
    let matched = hits.len();
    let elements = hits
        .into_iter()
        .take(max)
        .map(|(_, i, bbox)| {
            let n = &nodes[i];
            let name = display_name(&n.name);
            let id = store.issue(n.obj.clone(), n.role, n.name.clone(), bbox);
            Element { id, role: n.role.name().to_owned(), name, states: state_words(n.states), actions: n.actions.clone(), bbox }
        })
        .collect();
    Selection { elements, matched }
}

/// The element's box in screenshot pixels. Outer `None` drops the element (empty, scrolled
/// away, or off the screenshot); inner `None` keeps it but unplaced.
fn place_box(node: &Node, place: &Placement) -> Option<Option<ShotRect>> {
    let Some(extents) = node.extents else { return Some(None) };
    if !extents.has_area() {
        return None;
    }
    let visible = match place.clip {
        Some(clip) => extents.intersection(&clip)?,
        None => extents,
    };
    match (place.anchor, place.mapper) {
        (Some(anchor), Some(mapper)) => mapper.screen_rect_to_shot(anchor.to_screen(visible)).map(Some),
        _ => Some(None),
    }
}

/// 0 = no match; otherwise 3 exact name, 2 name prefix, 1 contains (a role-only query ranks 1).
fn match_rank(node: &Node, role: Option<&str>, name: Option<&str>) -> u8 {
    if let Some(role) = role
        && !node.role.name().to_lowercase().contains(&role.trim().to_lowercase())
    {
        return 0;
    }
    let Some(name) = name.map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()) else {
        return u8::from(role.is_some());
    };
    let have = node.name.trim().to_lowercase();
    if have == name {
        3
    } else if have.starts_with(&name) {
        2
    } else {
        u8::from(have.contains(&name))
    }
}

fn display_name(name: &str) -> String {
    let flat: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > NAME_CHARS {
        format!("{}…", flat.chars().take(NAME_CHARS).collect::<String>())
    } else {
        flat
    }
}

#[cfg(test)]
mod tests {
    use atspi::{Role, State, StateSet};
    use gui_ssh_geometry::{MAX_SHOT, ScreenRect, Size};

    use super::*;
    use crate::model::ObjRef;
    use crate::windows::KwinWindow;

    fn node(parent: Option<usize>, role: Role, name: &str, actions: &[&str], extents: Option<IRect>) -> Node {
        Node {
            obj: ObjRef { bus: ":1.9".into(), path: format!("/n/{name}") },
            parent,
            role,
            name: name.into(),
            states: StateSet::new(State::Showing | State::Enabled),
            actions: actions.iter().map(|a| (*a).to_owned()).collect(),
            extents,
        }
    }

    const fn r(x: i32, y: i32, width: i32, height: i32) -> IRect {
        IRect { x, y, width, height }
    }

    /// A 300x400 window at logical (100,50) on a 1536x864 screen shown as 1280x720.
    fn placement() -> Placement {
        let kwin = KwinWindow {
            caption: "Calculator".into(),
            pid: Some(1),
            class: String::new(),
            active: true,
            popup: false,
            client: [100.0, 50.0, 300.0, 400.0],
        };
        let screen = ScreenRect { x: 0.0, y: 0.0, width: 1536.0, height: 864.0 };
        Placement {
            clip: Some(r(0, 0, 300, 400)),
            anchor: Some(Anchor::new(Some(r(0, 0, 300, 400)), &kwin).unwrap()),
            mapper: Some(Mapper::new(Size::new(1920, 1080), screen, MAX_SHOT)),
        }
    }

    fn calc() -> Vec<Node> {
        vec![
            node(None, Role::Frame, "Calculator", &[], Some(r(0, 0, 300, 400))),
            node(Some(0), Role::Panel, "", &["SetFocus"], Some(r(0, 0, 300, 400))),
            node(Some(1), Role::Button, "Seven", &["Press", "SetFocus"], Some(r(12, 120, 60, 36))),
            node(Some(1), Role::Button, "Add", &["Press"], Some(r(150, 120, 60, 36))),
            node(Some(1), Role::Label, "Result", &[], Some(r(10, 10, 280, 40))),
            node(Some(1), Role::Button, "Hidden", &["Press"], Some(r(0, 0, 0, 0))),
            node(Some(1), Role::Button, "Scrolled away", &["Press"], Some(r(0, 900, 60, 36))),
            node(Some(1), Role::Button, "Sevenfold", &["Press"], None),
        ]
    }

    #[test]
    fn outline_lists_controls_in_reading_order_without_noise() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let s = select(&calc(), &Select::Outline { include_text: false }, &placement(), 100, &mut store);
        let names: Vec<_> = s.elements.iter().map(|e| e.name.as_str()).collect();
        // Panel (only SetFocus), Label (text off), zero-size and scrolled-away buttons are out.
        assert_eq!(names, ["Seven", "Add", "Sevenfold"]);
        assert_eq!(s.matched, 3);
        assert_eq!(s.elements[0].id, "e1");
        assert_eq!(s.elements[0].role, "button");
    }

    #[test]
    fn boxes_land_in_screenshot_space() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let s = select(&calc(), &Select::Outline { include_text: false }, &placement(), 100, &mut store);
        // Seven: logical (112,170) 60x36 -> x 112*0.8333=93.33->93 .. 172*0.8333=143.3->144.
        assert_eq!(s.elements[0].bbox, Some(ShotRect { x: 93, y: 141, width: 51, height: 31 }));
        assert_eq!(s.elements[2].bbox, None, "no extents means no box, never a guessed one");
    }

    #[test]
    fn without_an_anchor_elements_are_kept_but_unplaced() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let place = Placement { anchor: None, ..placement() };
        let s = select(&calc(), &Select::Outline { include_text: false }, &place, 100, &mut store);
        assert_eq!(s.elements.len(), 3);
        assert!(s.elements.iter().all(|e| e.bbox.is_none()));
    }

    #[test]
    fn include_text_adds_labels() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let s = select(&calc(), &Select::Outline { include_text: true }, &placement(), 100, &mut store);
        assert!(s.elements.iter().any(|e| e.name == "Result"));
    }

    #[test]
    fn find_ranks_exact_before_prefix_before_substring() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let find = Select::Find { role: Some("button".into()), name: Some("SEVEN".into()) };
        let s = select(&calc(), &find, &placement(), 10, &mut store);
        let names: Vec<_> = s.elements.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Seven", "Sevenfold"]);
        let by_role_only = Select::Find { role: Some("label".into()), name: None };
        assert_eq!(select(&calc(), &by_role_only, &placement(), 10, &mut store).elements.len(), 1);
    }

    #[test]
    fn cap_limits_elements_but_reports_the_full_match_count() {
        let mut store = Store::default();
        store.begin(&ObjRef { bus: ":1.9".into(), path: "/w".into() });
        let s = select(&calc(), &Select::Outline { include_text: false }, &placement(), 2, &mut store);
        assert_eq!((s.elements.len(), s.matched), (2, 3));
        // Ids are issued only for what is shown, so a stale lookup of a dropped one fails.
        assert!(store.get("e3").is_err());
    }

    #[test]
    fn long_names_are_flattened_and_cut() {
        assert_eq!(display_name("a\n  b"), "a b");
        let cut = display_name(&"x".repeat(100));
        assert_eq!(cut.chars().count(), NAME_CHARS + 1);
    }
}
