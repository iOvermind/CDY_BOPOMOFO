// CDY_BOPOMOFO
// Copyright (c) 2026 Overmind / CDY_BOPOMOFO Project
// Licensed under the PolyForm Noncommercial License 1.0.0 (see LICENSE)

//! Key events: Windows virtual-key code, typed character, and the 256-byte
//! keyboard state (as from `GetKeyboardState`).

pub const VK_BACK: u32 = 0x08;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_CAPITAL: u32 = 0x14;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_NUMPAD0: u32 = 0x60;
pub const VK_NUMPAD9: u32 = 0x69;

/// A key press or release.
#[derive(Clone, Debug, Default)]
pub struct KeyEvent {
    pub key_code: u32,
    pub char_code: u32,
    key_states: Vec<u8>,
}

impl KeyEvent {
    /// Builds a key event with the full keyboard state
    /// (bit 0x80 = key down, bit 0x01 = toggled).
    pub fn with_states(key_code: u32, char_code: u32, key_states: Vec<u8>) -> Self {
        Self {
            key_code,
            char_code,
            key_states,
        }
    }

    /// Builds a key event with no modifiers held.
    pub fn new(key_code: u32, char_code: u32) -> Self {
        Self::with_states(key_code, char_code, vec![0; 256])
    }

    /// Returns a copy with the given virtual key marked as held down.
    pub fn with_down(mut self, vk: u32) -> Self {
        if let Some(s) = self.key_states.get_mut(vk as usize) {
            *s |= 0x80;
        }
        self
    }

    /// Returns a copy with the given virtual key marked as toggled (e.g. Caps Lock).
    pub fn with_toggled(mut self, vk: u32) -> Self {
        if let Some(s) = self.key_states.get_mut(vk as usize) {
            *s |= 0x01;
        }
        self
    }

    pub fn is_down(&self, vk: u32) -> bool {
        self.key_states
            .get(vk as usize)
            .is_some_and(|s| s & 0x80 != 0)
    }

    pub fn is_toggled(&self, vk: u32) -> bool {
        self.key_states
            .get(vk as usize)
            .is_some_and(|s| s & 0x01 != 0)
    }

    pub fn shift(&self) -> bool {
        self.is_down(VK_SHIFT)
    }

    pub fn ctrl(&self) -> bool {
        self.is_down(VK_CONTROL)
    }

    pub fn alt(&self) -> bool {
        self.is_down(VK_MENU)
    }

    pub fn caps_lock(&self) -> bool {
        self.is_toggled(VK_CAPITAL)
    }

    pub fn is_modifier(&self) -> bool {
        matches!(
            self.key_code,
            VK_SHIFT | VK_CONTROL | VK_MENU | VK_CAPITAL | 0xA0..=0xA5 | 0x5B | 0x5C
        )
    }

    /// The character printed on the key of a US keyboard, without Shift.
    ///
    /// Bopomofo layouts are defined on physical keys, so this is derived from the
    /// virtual key code instead of `char_code` (which changes with Shift/Caps Lock).
    pub fn base_char(&self) -> Option<char> {
        let c = match self.key_code {
            0x30..=0x39 => char::from_u32(self.key_code)?,
            0x41..=0x5A => char::from_u32(self.key_code + 0x20)?,
            0xBA => ';',
            0xBB => '=',
            0xBC => ',',
            0xBD => '-',
            0xBE => '.',
            0xBF => '/',
            0xC0 => '`',
            0xDB => '[',
            0xDC => '\\',
            0xDD => ']',
            0xDE => '\'',
            _ => return None,
        };
        Some(c)
    }

    /// The character this key would type in the application, if printable.
    pub fn printable_char(&self) -> Option<char> {
        if self.char_code > 0x1F && self.char_code != 0x7F {
            char::from_u32(self.char_code)
        } else {
            None
        }
    }

    /// The digit of a number key on the main row (without Shift) or the number pad.
    pub fn digit(&self) -> Option<u8> {
        match self.key_code {
            0x30..=0x39 if !self.shift() => Some((self.key_code - 0x30) as u8),
            VK_NUMPAD0..=VK_NUMPAD9 => Some((self.key_code - VK_NUMPAD0) as u8),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_key_states() {
        let mut states = vec![0; 256];
        states[VK_SHIFT as usize] = 0x80;
        states[VK_CAPITAL as usize] = 0x01;
        let k = KeyEvent::with_states(0x41, 65, states);
        assert!(k.shift());
        assert!(k.caps_lock());
        assert!(!k.ctrl());
        assert_eq!(k.base_char(), Some('a'));
    }

    #[test]
    fn digits_on_the_main_row_and_number_pad() {
        assert_eq!(KeyEvent::new(0x31, '1' as u32).digit(), Some(1));
        assert_eq!(KeyEvent::new(0x30, '0' as u32).digit(), Some(0));
        assert_eq!(KeyEvent::new(0x69, '9' as u32).digit(), Some(9));
        assert_eq!(KeyEvent::new(0x60, '0' as u32).digit(), Some(0));
        assert_eq!(KeyEvent::new(0x41, 'a' as u32).digit(), None);
        assert_eq!(
            KeyEvent::new(0x31, '!' as u32).with_down(VK_SHIFT).digit(),
            None
        );
    }
}
