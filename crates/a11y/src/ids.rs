//! Snapshot-scoped element ids. AT-SPI has no durable identity (Qt and Firefox object paths are
//! per-instance), so the Agent gets short ids (`e1`, `e2`, ...) that live only until the next
//! snapshot of the same window. Numbers are never reused, so an old id cannot silently name a
//! different element; using one yields a stale-id error.

use std::collections::{HashMap, VecDeque};

use atspi::Role;

use gui_ssh_geometry::ShotRect;

use crate::model::ObjRef;

/// Windows whose ids are kept; the oldest snapshot is forgotten beyond this.
const MAX_WINDOWS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub obj: ObjRef,
    pub role: Role,
    pub name: String,
    /// The toplevel window this id was issued for.
    pub frame: ObjRef,
    /// Where the element was when issued; only a hint, since windows move.
    pub bbox: Option<ShotRect>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct StaleId(pub String);

impl std::fmt::Display for StaleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown or stale element id {}: ids last until the next ui_tree/ui_find of the same window; run one again", self.0)
    }
}

impl std::error::Error for StaleId {}

#[derive(Default)]
pub struct Store {
    next: u64,
    entries: HashMap<String, Entry>,
    /// Window key -> its ids, oldest window first.
    windows: VecDeque<(ObjRef, Vec<String>)>,
}

impl Store {
    /// Starts a snapshot of `window`: its previous ids stop resolving.
    pub fn begin(&mut self, window: &ObjRef) {
        if let Some(i) = self.windows.iter().position(|(w, _)| w == window) {
            let (_, old) = self.windows.remove(i).expect("position is in range");
            for id in old {
                self.entries.remove(&id);
            }
        }
        self.windows.push_back((window.clone(), Vec::new()));
        while self.windows.len() > MAX_WINDOWS {
            let (_, old) = self.windows.pop_front().expect("non-empty");
            for id in old {
                self.entries.remove(&id);
            }
        }
    }

    /// Issues an id in the snapshot most recently begun.
    pub fn issue(&mut self, obj: ObjRef, role: Role, name: String, bbox: Option<ShotRect>) -> String {
        self.next += 1;
        let id = format!("e{}", self.next);
        let (frame, ids) = self.windows.back_mut().expect("begin() before issue()");
        ids.push(id.clone());
        self.entries.insert(id.clone(), Entry { obj, role, name, frame: frame.clone(), bbox });
        id
    }

    pub fn get(&self, id: &str) -> Result<&Entry, StaleId> {
        self.entries.get(id.trim()).ok_or_else(|| StaleId(id.trim().to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(n: u32) -> ObjRef {
        ObjRef { bus: ":1.2".into(), path: format!("/o/{n}") }
    }

    fn issue(s: &mut Store, n: u32) -> String {
        s.issue(obj(n), Role::Button, format!("b{n}"), None)
    }

    fn win(name: &str) -> ObjRef {
        ObjRef { bus: ":1.3".into(), path: format!("/w/{name}") }
    }

    #[test]
    fn ids_count_up_and_resolve() {
        let mut s = Store::default();
        s.begin(&win("calc"));
        let (a, b) = (issue(&mut s, 1), issue(&mut s, 2));
        assert_eq!((a.as_str(), b.as_str()), ("e1", "e2"));
        assert_eq!(s.get("e2").unwrap().obj, obj(2));
        assert_eq!(s.get(" e1 ").unwrap().name, "b1");
    }

    #[test]
    fn a_new_snapshot_of_the_same_window_invalidates_its_old_ids_only() {
        let mut s = Store::default();
        s.begin(&win("calc"));
        let old = issue(&mut s, 1);
        s.begin(&win("konsole"));
        let other = issue(&mut s, 2);
        s.begin(&win("calc"));
        let fresh = issue(&mut s, 1);
        assert_eq!(s.get(&old), Err(StaleId(old.clone())));
        assert_ne!(old, fresh, "numbers are never reused");
        assert!(s.get(&other).is_ok(), "other windows keep their ids");
        assert!(s.get(&fresh).is_ok());
    }

    #[test]
    fn unknown_ids_are_stale_errors_with_a_hint() {
        let s = Store::default();
        let err = s.get("e99").unwrap_err().to_string();
        assert!(err.contains("e99") && err.contains("ui_tree"), "{err}");
    }

    #[test]
    fn only_recent_windows_are_remembered() {
        let mut s = Store::default();
        s.begin(&win("w0"));
        let first = issue(&mut s, 0);
        for i in 1..=MAX_WINDOWS {
            s.begin(&win(&format!("w{i}")));
            issue(&mut s, i as u32);
        }
        assert!(s.get(&first).is_err());
        assert_eq!(s.windows.len(), MAX_WINDOWS);
    }
}
