//! The accessibility service the Agent surface talks to: connect and enable, take a snapshot
//! of one window, act on or read an element by id, and re-locate an element for a click.

use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use gui_ssh_geometry::{Mapper, ShotRect};
use tokio::sync::Mutex;
use zbus::Connection;

use crate::actions::{self, Performed};
use crate::anchor::{Anchor, Frame, kwin_for_frame};
use crate::format::{self, Header};
use crate::ids::Store;
use crate::model::{Element, IRect};
use crate::pick::{WindowSel, pick};
use crate::select::{Placement, Select, select};
use crate::tree::{Limits, walk};
use crate::windows::{KwinWindow, KwinWindows};
use crate::{apps, bus, proxy};

/// What to look at and how.
#[derive(Clone, Debug)]
pub struct Query {
    pub window: WindowSel,
    pub select: Select,
    /// Most elements to return.
    pub max: usize,
}

/// An element that was just acted on.
pub struct Acted {
    pub performed: Performed,
    /// The element, for the Agent's message and the Viewer's log: e.g. `button`, `Seven`.
    pub role: &'static str,
    pub name: String,
    /// Where the element was when its id was issued (screenshot pixels), if it could be placed.
    pub bbox: Option<ShotRect>,
}

pub struct Report {
    /// The text the Agent reads.
    pub text: String,
    pub elements: Vec<Element>,
    pub nodes_walked: usize,
    pub elapsed_ms: u128,
}

/// The AT-SPI session: one connection to the accessibility bus plus KWin geometry.
pub struct A11y {
    a11y_bus: Connection,
    kwin: Option<KwinWindows>,
    store: Mutex<Store>,
}

impl A11y {
    /// Turns accessibility on if it is off (and says so), then connects.
    pub async fn connect() -> Result<Self> {
        Self::open(true).await
    }

    /// Connects only if accessibility is already on; changes nothing on the desktop.
    pub async fn connect_if_enabled() -> Result<Self> {
        Self::open(false).await
    }

    async fn open(enable: bool) -> Result<Self> {
        let session = Connection::session().await.context("connect to the session bus")?;
        if !enable && !bus::is_enabled(&session).await? {
            anyhow::bail!("accessibility is off (org.a11y.Status IsEnabled=false) and enabling was not requested");
        }
        if bus::ensure_enabled(&session).await? {
            tracing::info!("accessibility was off: set org.a11y.Status IsEnabled=true; apps started earlier may need a restart to appear");
        } else {
            tracing::info!("accessibility already enabled (org.a11y.Status IsEnabled=true)");
        }
        let a11y_bus = bus::connect_a11y(&session).await?;
        let kwin = match KwinWindows::start(&session).await {
            Ok(k) => Some(k),
            Err(e) => {
                tracing::warn!("no KWin window geometry, element boxes will be unavailable: {e:#}");
                None
            }
        };
        Ok(Self { a11y_bus, kwin, store: Mutex::default() })
    }

    /// Snapshots one window and returns the requested elements with fresh ids.
    pub async fn query(&self, q: Query, mapper: Option<Mapper>) -> Result<Report> {
        let started = Instant::now();
        let (frames, wins) = tokio::join!(apps::frames(&self.a11y_bus), self.kwin_windows());
        let frames = frames.context("list accessible windows (is accessibility enabled and the app running?)")?;
        let index = pick(&q.window, &frames, wins.as_deref()).map_err(|e| anyhow!(e))?;
        let frame = &frames[index];
        let kwin = wins.as_deref().and_then(|w| kwin_for_frame(frame, w));

        let (anchor, unplaced) = placement_for(frame, kwin, wins.is_some(), mapper.is_some());
        let clip = frame.extents.filter(IRect::has_area);
        let walked = walk(&self.a11y_bus, frame.obj.clone(), clip, Limits::default()).await;

        let place = Placement { clip, anchor, mapper };
        let selection = {
            let mut store = self.store.lock().await;
            store.begin(&frame.obj);
            select(&walked.nodes, &q.select, &place, q.max, &mut store)
        };
        let header = Header {
            app: &frame.app_name,
            title: &frame.title,
            bbox: window_box(&place, frame),
            unplaced,
            walked: walked.nodes.len(),
            walk: walked.truncated,
            matched: selection.matched,
        };
        let elapsed_ms = started.elapsed().as_millis();
        tracing::debug!(nodes = walked.nodes.len(), elapsed_ms, "accessibility snapshot");
        Ok(Report {
            text: format::render(&header, &selection.elements),
            elements: selection.elements,
            nodes_walked: walked.nodes.len(),
            elapsed_ms,
        })
    }

    /// Runs an action (default: the first that is not "focus"). Fails with [`NoAction`] when the
    /// element has nothing to run, so a caller can fall back to a click.
    pub async fn act(&self, id: &str, action: Option<&str>) -> Result<Acted> {
        let entry = self.store.lock().await.get(id)?.clone();
        let performed = actions::do_action(&self.a11y_bus, &entry, action).await?;
        Ok(Acted { performed, role: entry.role.name(), name: entry.name, bbox: entry.bbox })
    }

    /// The element's role and name, for reporting a click that stands in for an action.
    pub async fn describe(&self, id: &str) -> Result<(&'static str, String)> {
        let store = self.store.lock().await;
        let entry = store.get(id)?;
        Ok((entry.role.name(), entry.name.clone()))
    }

    pub async fn text(&self, id: &str, max_chars: usize) -> Result<(String, bool)> {
        let entry = self.store.lock().await.get(id)?.clone();
        actions::read_text(&self.a11y_bus, &entry, max_chars).await
    }

    /// The element's current box in screenshot pixels, for a click. Re-measured, because the
    /// window may have moved since the snapshot.
    pub async fn locate(&self, id: &str, mapper: Mapper) -> Result<ShotRect> {
        let entry = self.store.lock().await.get(id)?.clone();
        let (frames, wins) = tokio::join!(apps::frames(&self.a11y_bus), self.kwin_windows());
        let frame = frames?.into_iter().find(|f| f.obj == entry.frame).ok_or_else(|| anyhow!("the window is gone; run ui_tree again"))?;
        let kwin = wins.as_deref().and_then(|w| kwin_for_frame(&frame, w)).ok_or_else(|| anyhow!("cannot place the element: no KWin geometry for its window"))?;
        let anchor = Anchor::new(frame.extents, kwin).map_err(|e| anyhow!("cannot place the element: {}", e.describe()))?;
        let (x, y, width, height) = proxy::component(&self.a11y_bus, &entry.obj)
            .await?
            .get_extents(atspi::CoordType::Window)
            .await
            .context("element has no extents")?;
        let extents = IRect { x, y, width, height };
        let visible = frame.extents.filter(IRect::has_area).map_or(Some(extents), |clip| extents.intersection(&clip));
        visible
            .filter(IRect::has_area)
            .and_then(|r| mapper.screen_rect_to_shot(anchor.to_screen(r)))
            .ok_or_else(|| anyhow!("the element is not visible on screen"))
    }

    async fn kwin_windows(&self) -> Option<Vec<KwinWindow>> {
        match self.kwin.as_ref()?.list().await {
            Ok(w) => Some(w),
            Err(e) => {
                tracing::warn!("KWin window query failed: {e:#}");
                None
            }
        }
    }
}

/// The anchor for a window, or the reason it cannot be placed.
fn placement_for(
    frame: &Frame,
    kwin: Option<&KwinWindow>,
    have_wins: bool,
    have_mapper: bool,
) -> (Option<Anchor>, Option<&'static str>) {
    if !have_mapper {
        return (None, Some("the screen size is not known yet"));
    }
    if !have_wins {
        return (None, Some("KWin window geometry unavailable"));
    }
    let Some(kwin) = kwin else { return (None, Some("no KWin window matches this window")) };
    match Anchor::new(frame.extents, kwin) {
        Ok(a) => (Some(a), None),
        Err(e) => (None, Some(e.describe())),
    }
}

fn window_box(place: &Placement, frame: &Frame) -> Option<ShotRect> {
    let extents = frame.extents.filter(IRect::has_area)?;
    place.mapper?.screen_rect_to_shot(place.anchor?.to_screen(extents))
}
