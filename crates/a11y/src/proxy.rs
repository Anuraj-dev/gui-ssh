//! Proxy construction for objects on the accessibility bus. Property caching is off: the cache
//! subscribes to change signals per object, which a one-shot walk of thousands of nodes
//! should not pay for.

use anyhow::{Context, Result};
use atspi::proxy::accessible::AccessibleProxy;
use atspi::proxy::action::ActionProxy;
use atspi::proxy::component::ComponentProxy;
use atspi::proxy::text::TextProxy;
use zbus::Connection;
use zbus::proxy::CacheProperties;

use crate::model::ObjRef;

macro_rules! builder {
    ($name:ident, $proxy:ident) => {
        pub async fn $name(conn: &Connection, obj: &ObjRef) -> Result<$proxy<'static>> {
            $proxy::builder(conn)
                .destination(obj.bus.clone())?
                .path(obj.path.clone())?
                .cache_properties(CacheProperties::No)
                .build()
                .await
                .with_context(|| format!("proxy for {}{}", obj.bus, obj.path))
        }
    };
}

builder!(accessible, AccessibleProxy);
builder!(action, ActionProxy);
builder!(component, ComponentProxy);
builder!(text, TextProxy);

/// Machine names of an object's actions. `GetActions` is cheapest (one call), but some
/// toolkits (Firefox) fill its name slot with a key-binding triple like ";;"; those are
/// re-read one by one through `GetName`.
pub async fn action_names(action: &ActionProxy<'_>) -> Vec<String> {
    let mut names: Vec<String> = action.get_actions().await.map(|a| a.into_iter().map(|a| a.name).collect()).unwrap_or_default();
    for (i, name) in names.iter_mut().enumerate() {
        if !is_word(name)
            && let Ok(real) = action.get_name(i32::try_from(i).unwrap_or(0)).await
        {
            *name = real;
        }
    }
    names
}

fn is_word(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_binding_triples_are_not_action_names() {
        assert!(!is_word(";;") && !is_word(""));
        assert!(is_word("click") && is_word("Press"));
    }

    #[tokio::test]
    async fn obj_refs_with_odd_names_are_rejected_not_panicked() {
        // No bus here: building must fail cleanly on an invalid bus name before any I/O.
        let Ok(conn) = Connection::session().await else { return };
        let bad = ObjRef { bus: "not a bus name".into(), path: "/x".into() };
        assert!(accessible(&conn, &bad).await.is_err());
    }
}
