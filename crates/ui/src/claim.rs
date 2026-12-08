//! Keys a widget took for itself, so the app's own key listener leaves them
//! be.
//!
//! iced hands every key press to the app's listener whether or not a widget
//! captured it, with only a captured or ignored status. A focused text field
//! captures nearly every key, so the app can't tell "the search box used
//! Escape" from "an open menu closed on Escape" by that status alone. A
//! widget that owns a key outright (an open [`Dropdown`](crate::Dropdown)
//! menu: it is the topmost thing on screen) claims it here as it captures
//! it, and the listener asks with [`take`] before acting on the key.
//!
//! The runtime updates the widgets on a frame's events before it hands them
//! to listeners, so a frame with two presses has both claims in before the
//! first is looked at: claims are kept in order and matched by key, so one
//! press never uses up another's.

use std::collections::VecDeque;
use std::sync::Mutex;

use iced::keyboard::Key;

/// More claims than this waiting means nobody is listening for them (a
/// test, a window without the listener): the oldest go.
const MOST: usize = 16;

static CLAIMED: Mutex<VecDeque<Key>> = Mutex::new(VecDeque::new());

/// A widget captured `key` and owns it: the app does nothing with it.
pub fn claim(key: &Key) {
    let mut claimed = CLAIMED.lock().unwrap_or_else(|e| e.into_inner());
    if claimed.len() == MOST {
        claimed.pop_front();
    }
    claimed.push_back(key.clone());
}

/// Whether a widget claimed this press of `key`; the claim is used up.
pub fn take(key: &Key) -> bool {
    let mut claimed = CLAIMED.lock().unwrap_or_else(|e| e.into_inner());
    match claimed.iter().position(|k| k == key) {
        Some(at) => claimed.remove(at).is_some(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;

    #[test]
    fn a_claim_is_used_once_and_only_by_its_own_key() {
        // A key no other test claims, so tests running beside this one
        // can't take it.
        let key = Key::Named(Named::F24);
        assert!(!take(&key), "nothing claimed yet");
        claim(&key);
        assert!(!take(&Key::Named(Named::F23)), "another key's press");
        assert!(take(&key));
        assert!(!take(&key), "used up");
    }
}
