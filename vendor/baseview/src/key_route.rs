//! Whether a key message goes to the window or on to the host, decided once per press.
//!
//! The Windows keyboard hook takes key messages addressed to baseview windows before the host's
//! message loop can, because some hosts (Ableton Live in particular) would otherwise keep them.
//! Messages the handler did not use go on to the host. The decision is kept apart from the hook
//! so it can be tested on every platform, and so a window handler can route its own events the
//! same way.

use std::collections::HashMap;
use std::hash::Hash;

/// The kind of key message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMessage {
    /// The first key-down of a press (`WM_KEYDOWN` or `WM_SYSKEYDOWN`).
    Down,
    /// An auto-repeated key-down.
    Repeat,
    /// `WM_KEYUP` or `WM_SYSKEYUP`.
    Up,
    /// `WM_CHAR` or `WM_SYSCHAR`.
    Char,
}

/// Remembers, per key, where each press went, so its repeats and its key-up follow it.
#[derive(Debug, Clone)]
pub struct KeyRoute<K> {
    to_host: HashMap<K, bool>,
}

impl<K> Default for KeyRoute<K> {
    fn default() -> Self {
        Self { to_host: HashMap::new() }
    }
}

impl<K: Eq + Hash> KeyRoute<K> {
    /// Whether the message goes on to the host. `decide` answers that for a new press and is
    /// asked only then: on a key-down, or on a repeat of a press this route never saw.
    ///
    /// Repeats and the key-up go where the press went, whatever the window's state is by then,
    /// so neither side is left with a stuck or doubled key. A key-up of a press this route
    /// never saw (or forgot in `clear`) stays with the window. Characters stay with the window:
    /// the hook only sees those the window's own key-downs produced.
    pub fn to_host(&mut self, message: KeyMessage, key: K, decide: impl FnOnce() -> bool) -> bool {
        match message {
            KeyMessage::Down => {
                let to_host = decide();
                self.to_host.insert(key, to_host);
                to_host
            }
            KeyMessage::Repeat => *self.to_host.entry(key).or_insert_with(decide),
            KeyMessage::Up => self.to_host.remove(&key).unwrap_or(false),
            KeyMessage::Char => false,
        }
    }

    /// Forgets every press, for when the window loses focus: the key-ups of keys still held
    /// then go to whatever window has focus.
    pub fn clear(&mut self) {
        self.to_host.clear();
    }
}

/// The Windows keyboard hook's decisions, from the raw message values, kept here so they are
/// tested on every platform. The hook and the window procedure call these and nothing else.
pub mod win32 {
    use super::{KeyMessage, KeyRoute};
    use crate::EventStatus;

    pub const WM_KILLFOCUS: u32 = 0x0008;
    pub const WM_KEYDOWN: u32 = 0x0100;
    pub const WM_KEYUP: u32 = 0x0101;
    pub const WM_CHAR: u32 = 0x0102;
    pub const WM_SYSKEYDOWN: u32 = 0x0104;
    pub const WM_SYSKEYUP: u32 = 0x0105;
    pub const WM_SYSCHAR: u32 = 0x0106;

    /// Which key message `message` is, or `None` for one the hook leaves alone. Bit 30 of a
    /// key-down's lParam is set when the key was already down: an auto-repeat.
    pub fn key_message(message: u32, lparam: isize) -> Option<KeyMessage> {
        let repeat = lparam & 0x4000_0000 != 0;
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN if repeat => Some(KeyMessage::Repeat),
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(KeyMessage::Down),
            WM_KEYUP | WM_SYSKEYUP => Some(KeyMessage::Up),
            WM_CHAR | WM_SYSCHAR => Some(KeyMessage::Char),
            _ => None,
        }
    }

    /// Whether the hook passes a key message (virtual-key code `wparam`) on to the host, given
    /// the status the window's handler returned for it: a new press goes when it was ignored.
    pub fn to_host(
        route: &mut KeyRoute<u8>, kind: KeyMessage, wparam: usize, status: Option<EventStatus>,
    ) -> bool {
        route.to_host(kind, wparam as u8, || status == Some(EventStatus::Ignored))
    }

    /// The route's part in a message the window procedure gets: losing focus forgets held keys,
    /// so a key-up that arrives later is not forwarded to the host.
    pub fn window_message(route: &mut KeyRoute<u8>, message: u32) {
        if message == WM_KILLFOCUS {
            route.clear();
        }
    }
}
