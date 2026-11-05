//! The audit log's line format: one JSON object per Agent action, plus a `lagged` marker when
//! events were dropped before they could be written.

use gui_ssh_agent::{ActionKind, AgentEvent, Outcome};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct Action<'a> {
    ts: String,
    kind: ActionKind,
    outcome: Outcome,
    points: &'a [[f64; 2]],
    label: &'a str,
}

#[derive(Serialize)]
struct Lagged {
    ts: String,
    kind: &'static str,
    skipped: u64,
}

/// One line (no trailing newline) for an Agent action. The label is already cut by the overlay
/// code (typed text keeps 40 characters); nothing here widens it. `at_ms` is the daemon clock.
pub fn action(event: &AgentEvent) -> String {
    let line = Action { ts: rfc3339(event.at_ms), kind: event.kind, outcome: event.outcome, points: &event.points, label: &event.label };
    serde_json::to_string(&line).expect("an action line always serializes")
}

/// The marker written when this writer fell behind and `skipped` events were lost.
pub fn lagged(skipped: u64, at_ms: u64) -> String {
    serde_json::to_string(&Lagged { ts: rfc3339(at_ms), kind: "lagged", skipped }).expect("a lagged line always serializes")
}

/// A line as `gui-ssh log` reads it back. Unknown fields are ignored.
#[derive(Deserialize)]
pub struct Record {
    pub ts: String,
    pub kind: String,
    pub outcome: Option<String>,
    pub points: Option<Vec<[f64; 2]>>,
    pub label: Option<String>,
    pub skipped: Option<u64>,
}

/// Milliseconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SS.mmmZ` (UTC).
pub fn rfc3339(ms: u64) -> String {
    let (secs, millis) = (ms / 1000, ms % 1000);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Days since 1970-01-01 -> (year, month, day), proleptic Gregorian (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_rfc3339_utc_with_milliseconds() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
        // Leap day and the century rule.
        assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(rfc3339(4_107_542_399_999), "2100-02-28T23:59:59.999Z");
        assert_eq!(rfc3339(4_107_542_400_000), "2100-03-01T00:00:00.000Z");
    }

    #[test]
    fn an_action_line_has_the_documented_fields() {
        let event = AgentEvent {
            kind: ActionKind::LeftClick,
            outcome: Outcome::Refused,
            points: vec![[0.25, 0.5]],
            label: "left click".into(),
            at_ms: 1_700_000_000_123,
        };
        assert_eq!(
            action(&event),
            r#"{"ts":"2023-11-14T22:13:20.123Z","kind":"left_click","outcome":"refused","points":[[0.25,0.5]],"label":"left click"}"#
        );
    }

    #[test]
    fn a_line_never_contains_a_raw_newline() {
        let event = AgentEvent { kind: ActionKind::Type, outcome: Outcome::Done, points: vec![], label: "a\"b\\c\td".into(), at_ms: 0 };
        let line = action(&event);
        assert!(!line.contains('\n'));
        let back: Record = serde_json::from_str(&line).unwrap();
        assert_eq!(back.label.as_deref(), Some("a\"b\\c\td"));
    }

    #[test]
    fn the_lagged_marker_names_how_many_were_lost() {
        assert_eq!(lagged(36, 0), r#"{"ts":"1970-01-01T00:00:00.000Z","kind":"lagged","skipped":36}"#);
    }
}
