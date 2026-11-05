//! The two buses: the session bus (where `org.a11y.Bus` and KWin live) and the private
//! accessibility bus that carries the AT-SPI traffic.

use anyhow::{Context, Result};
use atspi::proxy::bus::{BusProxy, StatusProxy};
use zbus::Connection;

/// Whether toolkits are told to expose accessibility, as read from `org.a11y.Status`.
pub async fn is_enabled(session: &Connection) -> Result<bool> {
    let status = StatusProxy::new(session).await.context("org.a11y.Bus is not on the session bus")?;
    Ok(status.is_enabled().await?)
}

/// Sets `org.a11y.Status IsEnabled=true` when it is not already. Returns whether it changed.
/// The property persists (dconf `toolkit-accessibility`), and running Qt/GTK apps register
/// with the bus within a moment; some start only once launched after the flip.
pub async fn ensure_enabled(session: &Connection) -> Result<bool> {
    if is_enabled(session).await? {
        return Ok(false);
    }
    StatusProxy::new(session).await?.set_is_enabled(true).await.context("set org.a11y.Status IsEnabled")?;
    Ok(true)
}

/// Connects to the private accessibility bus named by `org.a11y.Bus.GetAddress`.
pub async fn connect_a11y(session: &Connection) -> Result<Connection> {
    let address = BusProxy::new(session).await?.get_address().await.context("org.a11y.Bus GetAddress")?;
    let address: zbus::address::Address = address.as_str().try_into().context("bad accessibility bus address")?;
    zbus::connection::Builder::address(address)?
        .build()
        .await
        .context("connect to the accessibility bus")
}
