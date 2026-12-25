//! The key that turns hover on and off: one key alone (Left Ctrl), or a key combination.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { Modifier(u16), Combo { code: u16, flags: u8 } }
pub const DEFAULT: (Key, &str) = (Key::Modifier(0xA2), "Left Ctrl");

pub const WIN: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;
pub const CTRL: u8 = 8;

/// Windows key codes. The Windows key is left out: pressed alone it opens Start.
const MODIFIERS: &[(u16, &str)] = &[(0xA2, "Left Ctrl"), (0xA3, "Right Ctrl"), (0xA4, "Left Alt"), (0xA5, "Right Alt"), (0xA0, "Left Shift"), (0xA1, "Right Shift")];
const NAMED: &[(u16, &str)] = &[
    (0x20, "Space"), (0x0D, "Enter"), (0x09, "Tab"), (0x08, "Backspace"), (0x2E, "Delete"), (0x2D, "Insert"), (0x24, "Home"), (0x23, "End"), (0x21, "Page Up"), (0x22, "Page Down"),
    (0x25, "←"), (0x27, "→"), (0x28, "↓"), (0x26, "↑"),
];

impl Key {
    /// A normal key needs Ctrl, Alt or Win with it, or that letter could not be typed any more. F keys work alone.
    pub fn from_press(code: u16, flags: u8, letter: Option<char>) -> Option<(Key, String)> {
        let f = (0x70..=0x87).contains(&code);
        if flags & !SHIFT == 0 && !f { return None }
        let name = if f { format!("F{}", code - 0x6F) } else {
            NAMED.iter().find(|n| n.0 == code).map(|n| n.1.to_string()).or(letter.filter(|c| !c.is_whitespace() && !c.is_control()).map(|c| c.to_uppercase().collect()))?
        };
        let marks: String = [(CTRL, "Ctrl + "), (ALT, "Alt + "), (SHIFT, "Shift + "), (WIN, "Win + ")].iter().filter(|m| flags & m.0 != 0).map(|m| m.1).collect();
        Some((Key::Combo { code, flags }, marks + &name))
    }
    pub fn modifier(code: u16) -> Option<(Key, String)> { MODIFIERS.iter().find(|m| m.0 == code).map(|m| (Key::Modifier(code), m.1.to_string())) }

    pub fn save(self, name: &str) -> String {
        match self { Key::Modifier(c) => format!("modifier\t{c}\t0\t{name}"), Key::Combo { code, flags } => format!("combo\t{code}\t{flags}\t{name}") }
    }
    pub fn load(s: &str) -> Option<(Key, String)> {
        let f: Vec<&str> = s.trim_end().split('\t').collect();
        let (code, flags) = (f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?);
        match f[0] { "modifier" => Key::modifier(code), "combo" => Some((Key::Combo { code, flags }, f.get(3)?.to_string())), _ => None }
    }
}

/// Windows says only Ctrl, Alt or Shift. This tells the left one from the right one.
pub fn side(code: u16, make: u16, extended: bool) -> u16 {
    match code {
        0x11 => if extended { 0xA3 } else { 0xA2 },
        0x12 => if extended { 0xA5 } else { 0xA4 },
        0x10 => if make == 0x36 { 0xA1 } else { 0xA0 },
        c => c,
    }
}

/// Finds a short press of one key like Ctrl alone. Ctrl+C or Ctrl+click does not count.
/// It only remembers which key is down now.
#[derive(Default)]
pub struct Tap { held: u16, since: Option<Instant> }
impl Tap {
    /// `down` tells if a key is really down now: while the screen is locked, nobody tells us that a key went up.
    pub fn see(&mut self, code: u16, pressed: bool, down: impl Fn(u16) -> bool) -> Option<u16> {
        if pressed {
            // The key repeats while it is held.
            if code == self.held { return None }
            if self.held != 0 && !down(self.held) { self.held = 0 }
            self.since = (self.held == 0 && Key::modifier(code).is_some()).then(Instant::now);
            if self.held == 0 { self.held = code }
            return None;
        }
        let since = self.since.take();
        if code != self.held { return None }
        self.held = 0;
        since.is_some_and(|t| t.elapsed() < Duration::from_millis(500)).then_some(code)
    }
    /// The mouse was used while the key was down.
    pub fn spoil(&mut self) { self.since = None }
    pub fn waits(&self) -> bool { self.since.is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tap_is_one_key_alone() {
        let (yes, no) = (|_: u16| true, |_: u16| false);
        let mut t = Tap::default();
        assert_eq!((t.see(0xA2, true, yes), t.see(0xA2, false, yes)), (None, Some(0xA2)));
        // Ctrl+C.
        assert_eq!([t.see(0xA2, true, yes), t.see(0x43, true, yes), t.see(0x43, false, yes), t.see(0xA2, false, yes)].iter().flatten().count(), 0);
        // Ctrl and the mouse wheel. The key repeats while it is held.
        t.see(0xA2, true, yes);
        t.spoil();
        t.see(0xA2, true, yes);
        assert_eq!(t.see(0xA2, false, yes), None);
        // The screen was locked with Win+L, and nobody said that these keys went up.
        t.see(0x5B, true, yes);
        t.see(0x4C, true, yes);
        assert_eq!((t.see(0xA2, true, no), t.see(0xA2, false, no)), (None, Some(0xA2)));
        // Held for long.
        t.see(0xA2, true, yes);
        std::thread::sleep(Duration::from_millis(520));
        assert_eq!(t.see(0xA2, false, yes), None);
    }
    #[test]
    fn the_key_survives_a_restart() {
        assert_eq!(Key::load(&DEFAULT.0.save(DEFAULT.1)), Some((DEFAULT.0, DEFAULT.1.into())));
        let (k, n) = Key::from_press(0x4D, CTRL | ALT, Some('m')).unwrap();
        assert_eq!((n.as_str(), Key::load(&k.save(&n))), ("Ctrl + Alt + M", Some((k, n.clone()))));
        assert_eq!(Key::from_press(0x71, 0, None).unwrap().1, "F2");
        assert_eq!((Key::from_press(0x53, 0, Some('s')), Key::load("")), (None, None));
    }
}
