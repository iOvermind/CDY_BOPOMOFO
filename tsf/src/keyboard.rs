// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Turning what a TSF key sink receives into the engine's `KeyEvent`, and the
//! lone-Shift tap that switches 中/英.

use cdy_bopomofo_engine::keys::{KeyEvent, VK_SHIFT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardState, ToUnicodeEx,
};

const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;

/// Reads the key for a key-sink call: `wparam` is the virtual key, `lparam` the
/// `WM_KEYDOWN`-style flags (scan code in bits 16-23).
pub fn read_key(wparam: usize, lparam: isize) -> KeyEvent {
    let vk = wparam as u32;
    let mut states = [0u8; 256];
    let mut buf = [0u16; 4];
    // SAFETY: plain Win32 calls on buffers we own. Flag 0x4 keeps dead-key state intact.
    let count = unsafe {
        if GetKeyboardState(&mut states).is_err() {
            states = [0; 256];
        }
        ToUnicodeEx(
            vk,
            scan_code(lparam),
            &states,
            &mut buf,
            0x4,
            GetKeyboardLayout(0),
        )
    };
    KeyEvent::with_states(vk, typed_char(count, &buf), states.to_vec())
}

/// The scan code carried in a key message's `lparam`.
fn scan_code(lparam: isize) -> u32 {
    ((lparam >> 16) & 0xFF) as u32
}

/// The character `ToUnicodeEx` produced, or 0 when it produced none, a dead key, or several.
fn typed_char(count: i32, buf: &[u16]) -> u32 {
    match (count, buf.first()) {
        (1, Some(&c)) => u32::from(c),
        _ => 0,
    }
}

fn is_shift(vk: u32) -> bool {
    matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

/// Tracks a Shift press with nothing else pressed before its release.
#[derive(Clone, Copy, Debug, Default)]
pub struct LoneShift {
    armed: bool,
}

impl LoneShift {
    /// Every key press goes through here (repeat calls for the same key are harmless).
    pub fn key_down(&mut self, k: &KeyEvent) {
        self.armed = is_shift(k.key_code) && !k.ctrl() && !k.alt();
    }

    /// Whether releasing `k` completes a lone Shift tap. Does not change state.
    pub fn is_tap(&self, k: &KeyEvent) -> bool {
        self.armed && is_shift(k.key_code) && !k.ctrl() && !k.alt()
    }

    /// Handles a key release; returns whether it completed a lone Shift tap.
    pub fn key_up(&mut self, k: &KeyEvent) -> bool {
        let tap = self.is_tap(k);
        self.armed = false;
        tap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cdy_bopomofo_engine::keys::VK_CONTROL;

    fn key(vk: u32) -> KeyEvent {
        KeyEvent::new(vk, 0)
    }

    #[test]
    fn lparam_scan_code_and_typed_char() {
        // 'A' key down: repeat 1, scan code 0x1E
        assert_eq!(scan_code(0x001E_0001), 0x1E);
        assert_eq!(scan_code(0xC11E_0001_u32 as i32 as isize), 0x1E);
        assert_eq!(typed_char(1, &['a' as u16, 0]), 'a' as u32);
        assert_eq!(typed_char(0, &[0x61, 0]), 0);
        assert_eq!(typed_char(-1, &[0x60, 0]), 0);
        assert_eq!(typed_char(2, &[0xD83D, 0xDE00]), 0);
    }

    #[test]
    fn lone_shift_tap_toggles_once() {
        let mut s = LoneShift::default();
        s.key_down(&key(VK_SHIFT));
        s.key_down(&key(VK_SHIFT)); // test + real key-down for the same press
        assert!(s.is_tap(&key(VK_SHIFT)));
        assert!(s.key_up(&key(VK_SHIFT)));
        assert!(!s.key_up(&key(VK_SHIFT)));
    }

    #[test]
    fn shift_combination_is_not_a_tap() {
        let mut s = LoneShift::default();
        s.key_down(&key(VK_SHIFT));
        s.key_down(&key(0x41).with_down(VK_SHIFT));
        assert!(!s.key_up(&key(VK_SHIFT)));
    }

    #[test]
    fn ctrl_shift_is_not_a_tap() {
        let mut s = LoneShift::default();
        s.key_down(&key(VK_SHIFT).with_down(VK_CONTROL));
        assert!(!s.key_up(&key(VK_SHIFT).with_down(VK_CONTROL)));
        s.key_down(&key(VK_LSHIFT));
        assert!(!s.key_up(&key(VK_RSHIFT).with_down(VK_CONTROL)));
    }

    #[test]
    fn left_and_right_shift_codes_count() {
        let mut s = LoneShift::default();
        s.key_down(&key(VK_RSHIFT));
        assert!(s.key_up(&key(VK_RSHIFT)));
    }
}
