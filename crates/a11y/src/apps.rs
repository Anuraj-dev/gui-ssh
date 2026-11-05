//! The registry's applications and their toplevel windows (AT-SPI "frames").

use std::time::Duration;

use atspi::{CoordType, Interface, State};
use futures_util::future::join_all;
use zbus::Connection;
use zbus::fdo::DBusProxy;

use crate::anchor::Frame;
use crate::model::{IRect, ObjRef};
use crate::proxy;

const REGISTRY: &str = "org.a11y.atspi.Registry";
const REGISTRY_ROOT: &str = "/org/a11y/atspi/accessible/root";
/// One unresponsive application must not hold up the listing.
const PER_APP: Duration = Duration::from_millis(1500);

/// Every toplevel window of every registered application.
pub async fn frames(conn: &Connection) -> anyhow::Result<Vec<Frame>> {
    let registry = ObjRef { bus: REGISTRY.into(), path: REGISTRY_ROOT.into() };
    let apps = proxy::accessible(conn, &registry).await?.get_children().await?;
    let dbus = DBusProxy::new(conn).await?;
    let per_app = apps
        .iter()
        .filter(|a| !a.is_null())
        .filter_map(|a| Some(ObjRef { bus: a.name_as_str()?.to_owned(), path: a.path_as_str().to_owned() }))
        .map(|app| {
            let dbus = dbus.clone();
            async move { tokio::time::timeout(PER_APP, app_frames(conn, &dbus, app)).await.unwrap_or_default() }
        });
    Ok(join_all(per_app).await.into_iter().flatten().collect())
}

async fn app_frames(conn: &Connection, dbus: &DBusProxy<'_>, app: ObjRef) -> Vec<Frame> {
    let Ok(acc) = proxy::accessible(conn, &app).await else { return Vec::new() };
    let pid = match zbus::names::BusName::try_from(app.bus.as_str()) {
        Ok(name) => dbus.get_connection_unix_process_id(name).await.ok(),
        Err(_) => None,
    };
    let (name, kids) = tokio::join!(acc.name(), acc.get_children());
    let app_name = name.unwrap_or_default();
    let frames = kids.unwrap_or_default().into_iter().filter(|k| !k.is_null()).filter_map(|k| {
        Some(ObjRef { bus: k.name_as_str()?.to_owned(), path: k.path_as_str().to_owned() })
    });
    join_all(frames.map(|obj| frame(conn, obj, app_name.clone(), pid))).await.into_iter().flatten().collect()
}

async fn frame(conn: &Connection, obj: ObjRef, app_name: String, pid: Option<u32>) -> Option<Frame> {
    let acc = proxy::accessible(conn, &obj).await.ok()?;
    let (title, states, interfaces) = tokio::join!(acc.name(), acc.get_state(), acc.get_interfaces());
    let states = states.ok()?;
    if states.contains(State::Defunct) {
        return None;
    }
    let extents = if interfaces.unwrap_or_default().contains(Interface::Component) {
        let (x, y, width, height) = proxy::component(conn, &obj).await.ok()?.get_extents(CoordType::Window).await.ok()?;
        Some(IRect { x, y, width, height })
    } else {
        None
    };
    Some(Frame { obj, app_name, pid, title: title.unwrap_or_default(), states, extents })
}
