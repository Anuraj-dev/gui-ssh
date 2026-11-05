//! Bounded breadth-first walk of one window's accessibility tree. Tree walks cost one D-Bus
//! round trip per property per node and toolkits expose no bulk `Cache`, so the walk is
//! level-parallel, prunes what cannot be on screen, and stops at hard node/depth/time limits.

use std::sync::Arc;
use std::time::Duration;

use atspi::{CoordType, Interface, State};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};
use zbus::Connection;

use crate::model::{IRect, Node, ObjRef};
use crate::proxy;

/// Calls in flight at once; zbus pipelines them over one socket.
const CONCURRENCY: usize = 48;
/// A hung application must not stall the walk for D-Bus's 25 s default.
const PER_NODE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: u32,
    pub max_nodes: usize,
    pub budget: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_depth: 30, max_nodes: 4000, budget: Duration::from_secs(8) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truncation {
    Nodes,
    Depth,
    Time,
}

pub struct Walk {
    /// Breadth-first; `nodes[0]` is the root. `parent` indexes into this vector.
    pub nodes: Vec<Node>,
    pub truncated: Option<Truncation>,
}

/// Walks `root`'s subtree. `clip` is the window rectangle in WINDOW coordinates: subtrees that
/// lie wholly outside it (scrolled away) are not entered.
pub async fn walk(conn: &Connection, root: ObjRef, clip: Option<IRect>, limits: Limits) -> Walk {
    let deadline = Instant::now() + limits.budget;
    let mut nodes: Vec<Node> = Vec::new();
    let mut truncated = None;
    let mut frontier = vec![(root, None::<usize>)];
    let mut depth = 0;
    while !frontier.is_empty() {
        let room = limits.max_nodes.saturating_sub(nodes.len());
        if frontier.len() > room {
            frontier.truncate(room);
            truncated = Some(Truncation::Nodes);
        }
        if frontier.is_empty() {
            break;
        }
        let (fetched, in_time) = fetch_level(conn, &frontier, deadline).await;
        if !in_time {
            truncated = Some(Truncation::Time);
        }
        let mut next = Vec::new();
        for ((_, parent), item) in frontier.iter().zip(fetched) {
            let Some((node, children)) = item else { continue };
            let index = nodes.len();
            let enter = parent.is_none() || descend(&node, clip);
            let has_children = !children.is_empty();
            nodes.push(Node { parent: *parent, ..node });
            if enter && has_children {
                if depth < limits.max_depth {
                    next.extend(children.into_iter().map(|c| (c, Some(index))));
                } else {
                    truncated = truncated.or(Some(Truncation::Depth));
                }
            }
        }
        if !in_time {
            break;
        }
        frontier = next;
        depth += 1;
    }
    Walk { nodes, truncated }
}

type Fetched = Option<(Node, Vec<ObjRef>)>;

/// Fetches one level concurrently; returns results in frontier order and whether it finished
/// before the deadline.
async fn fetch_level(conn: &Connection, frontier: &[(ObjRef, Option<usize>)], deadline: Instant) -> (Vec<Fetched>, bool) {
    let mut results: Vec<Fetched> = vec![None; frontier.len()];
    // Spawned tasks own their inputs, which keeps these futures provably `Send` for the MCP
    // handlers (borrowing closures inside a stream trip rustc's higher-ranked `Send` check).
    let permits = Arc::new(Semaphore::new(CONCURRENCY));
    let mut tasks = JoinSet::new();
    for (i, (obj, _)) in frontier.iter().enumerate() {
        let (conn, obj, permits) = (conn.clone(), obj.clone(), Arc::clone(&permits));
        tasks.spawn(async move {
            let _permit = permits.acquire_owned().await.ok();
            (i, timeout(PER_NODE, fetch(&conn, &obj)).await.ok().flatten())
        });
    }
    loop {
        match timeout_at(deadline, tasks.join_next()).await {
            Ok(Some(Ok((i, item)))) => results[i] = item,
            Ok(Some(Err(_))) => {}
            Ok(None) => return (results, true),
            Err(_) => return (results, false), // dropping `tasks` aborts what is still running
        }
    }
}

/// Showing subtrees that intersect the window are worth entering; everything else is
/// scrolled away, collapsed, or hidden. Nodes with no usable extents are entered.
fn descend(node: &Node, clip: Option<IRect>) -> bool {
    if !node.is_showing() {
        return false;
    }
    match (node.extents.filter(IRect::has_area), clip) {
        (Some(e), Some(c)) => e.intersection(&c).is_some(),
        _ => true,
    }
}

/// One node's properties and child references. `None` for defunct or unreachable objects.
pub(crate) async fn fetch(conn: &Connection, obj: &ObjRef) -> Fetched {
    let acc = proxy::accessible(conn, obj).await.ok()?;
    let (name, role, states, interfaces, kids) =
        tokio::join!(acc.name(), acc.get_role(), acc.get_state(), acc.get_interfaces(), acc.get_children());
    let (role, states) = (role.ok()?, states.ok()?);
    if states.contains(State::Defunct) {
        return None;
    }
    let interfaces = interfaces.unwrap_or_default();
    let (extents, actions) = tokio::join!(
        async {
            if !interfaces.contains(Interface::Component) {
                return None;
            }
            let (x, y, width, height) = proxy::component(conn, obj).await.ok()?.get_extents(CoordType::Window).await.ok()?;
            Some(IRect { x, y, width, height })
        },
        async {
            if !interfaces.contains(Interface::Action) {
                return Vec::new();
            }
            let Ok(action) = proxy::action(conn, obj).await else { return Vec::new() };
            proxy::action_names(&action).await
        }
    );
    let children = kids
        .unwrap_or_default()
        .iter()
        .filter(|c| !c.is_null())
        .filter_map(|c| Some(ObjRef { bus: c.name_as_str()?.to_owned(), path: c.path_as_str().to_owned() }))
        .collect();
    let node = Node {
        obj: obj.clone(),
        parent: None,
        role,
        name: name.unwrap_or_default(),
        states,
        actions,
        extents,
    };
    Some((node, children))
}

/// Indices of `nodes` in document order (depth-first, siblings as the toolkit lists them).
pub fn document_order(nodes: &[Node]) -> Vec<usize> {
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        match n.parent {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    let mut order = Vec::with_capacity(nodes.len());
    let mut stack: Vec<usize> = roots.into_iter().rev().collect();
    while let Some(i) = stack.pop() {
        order.push(i);
        stack.extend(children[i].iter().rev());
    }
    order
}

#[cfg(test)]
mod tests {
    use atspi::{Role, StateSet};

    use super::*;

    fn node(parent: Option<usize>, showing: bool, extents: Option<IRect>) -> Node {
        Node {
            obj: ObjRef { bus: ":1.1".into(), path: "/n".into() },
            parent,
            role: Role::Panel,
            name: String::new(),
            states: if showing { StateSet::new(State::Showing) } else { StateSet::empty() },
            actions: vec![],
            extents,
        }
    }

    const fn r(x: i32, y: i32, width: i32, height: i32) -> IRect {
        IRect { x, y, width, height }
    }

    #[test]
    fn pruning_skips_hidden_and_scrolled_away_subtrees() {
        let win = Some(r(0, 0, 800, 600));
        assert!(descend(&node(None, true, Some(r(10, 10, 50, 50))), win));
        assert!(!descend(&node(None, false, Some(r(10, 10, 50, 50))), win), "not showing");
        assert!(!descend(&node(None, true, Some(r(0, 900, 50, 50))), win), "below the window");
        assert!(!descend(&node(None, true, Some(r(-80, 0, 50, 50))), win), "left of the window");
        assert!(descend(&node(None, true, Some(r(-1, -1, -1, -1))), win), "unknown extents are entered");
        assert!(descend(&node(None, true, None), win));
        assert!(descend(&node(None, true, Some(r(790, 590, 50, 50))), win), "partly visible");
    }

    #[test]
    fn document_order_is_depth_first_in_sibling_order() {
        // 0 -> [1, 2]; 1 -> [3]; breadth-first storage order is 0,1,2,3.
        let nodes = vec![
            node(None, true, None),
            node(Some(0), true, None),
            node(Some(0), true, None),
            node(Some(1), true, None),
        ];
        assert_eq!(document_order(&nodes), vec![0, 1, 3, 2]);
    }
}
