//! Pure clipboard rules: which offered format is text, what a size cap allows, and when the Agent
//! may read what the Target's clipboard holds.

use crate::{ClipboardError, Offer};

/// Largest text moved in either direction.
pub const MAX_TEXT_BYTES: usize = 1 << 20;

/// KDE (Klipper, KeePassXC, Bitwarden, ...) adds this format to a copy that holds a secret.
pub const PASSWORD_HINT: &str = "x-kde-passwordManagerHint";

/// Text formats, in the order we ask for them and the order we offer them.
pub const TEXT_MIMES: [&str; 2] = ["text/plain;charset=utf-8", "text/plain"];

/// The text format to read from an offer, if it has one.
pub fn text_mime(mimes: &[String]) -> Option<&'static str> {
    TEXT_MIMES.into_iter().find(|wanted| mimes.iter().any(|m| m.eq_ignore_ascii_case(wanted)))
}

/// Whether the owner marked this copy as a secret. The portal does not filter it out.
pub fn is_secret(mimes: &[String]) -> bool {
    mimes.iter().any(|m| m.eq_ignore_ascii_case(PASSWORD_HINT))
}

pub fn check_size(bytes: usize) -> Result<(), ClipboardError> {
    if bytes > MAX_TEXT_BYTES {
        return Err(ClipboardError::TooLarge { bytes, max: MAX_TEXT_BYTES });
    }
    Ok(())
}

/// What an Agent read of `offer` needs, given `since`, the offer sequence number when the Agent
/// last sent input. `Ok(true)` means the text is the Agent's own write and can be returned
/// without asking the Target; `Ok(false)` means read it from the Target.
///
/// The Agent only sees clipboard content its own action produced: a copy made after its last
/// input (fresh), or text it wrote itself. Whatever the human copied earlier stays hidden, and a
/// password manager's copy is never shown.
pub fn agent_may_read(offer: &Offer, since: u64) -> Result<bool, ClipboardError> {
    if offer.ours {
        return Ok(true);
    }
    if is_secret(&offer.mimes) {
        return Err(ClipboardError::PasswordManager);
    }
    if offer.seq <= since {
        return Err(ClipboardError::Stale);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mimes(list: &[&str]) -> Vec<String> {
        list.iter().map(|m| (*m).to_owned()).collect()
    }

    fn offer(seq: u64, list: &[&str], ours: bool) -> Offer {
        Offer { seq, mimes: mimes(list), ours }
    }

    #[test]
    fn prefers_utf8_text_then_plain() {
        assert_eq!(text_mime(&mimes(&["text/plain", "text/plain;charset=utf-8"])), Some("text/plain;charset=utf-8"));
        assert_eq!(text_mime(&mimes(&["image/png", "text/plain"])), Some("text/plain"));
        assert_eq!(text_mime(&mimes(&["image/png", "text/html"])), None);
        assert_eq!(text_mime(&[]), None);
    }

    #[test]
    fn spots_the_password_manager_hint() {
        assert!(is_secret(&mimes(&["text/plain", "x-kde-passwordManagerHint"])));
        assert!(is_secret(&mimes(&["X-KDE-PasswordManagerHint"])));
        assert!(!is_secret(&mimes(&["text/plain"])));
    }

    #[test]
    fn size_cap_is_inclusive() {
        assert!(check_size(MAX_TEXT_BYTES).is_ok());
        assert!(matches!(check_size(MAX_TEXT_BYTES + 1), Err(ClipboardError::TooLarge { .. })));
    }

    #[test]
    fn agent_reads_a_copy_made_after_its_last_input() {
        assert_eq!(agent_may_read(&offer(5, &["text/plain"], false), 4), Ok(false));
    }

    #[test]
    fn agent_cannot_read_what_was_copied_before_its_last_input() {
        assert_eq!(agent_may_read(&offer(4, &["text/plain"], false), 4), Err(ClipboardError::Stale));
    }

    #[test]
    fn agent_never_reads_a_password_manager_copy() {
        let secret = offer(9, &["text/plain", PASSWORD_HINT], false);
        assert_eq!(agent_may_read(&secret, 1), Err(ClipboardError::PasswordManager));
    }

    #[test]
    fn agent_always_reads_its_own_write() {
        assert_eq!(agent_may_read(&offer(2, &["text/plain"], true), 7), Ok(true));
    }
}
