//! The key that turns hover on and off. A single modifier key (Left Control) or a key combination.
//! Neither needs an extra macOS permission.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use std::ffi::c_void;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { Modifier(u16), Combo { code: u16, flags: u8 } }
pub const DEFAULT: Key = Key::Modifier(59);

const CMD: u8 = 1;
const SHIFT: u8 = 2;
const OPT: u8 = 4;
const CTRL: u8 = 8;

/// Key code, name, flag. Caps Lock is left out: it switches typing to capitals.
const MODIFIERS: &[(u16, &str, NSEventModifierFlags)] = &[
    (59, "Left ⌃ Control", NSEventModifierFlags::Control), (62, "Right ⌃ Control", NSEventModifierFlags::Control),
    (58, "Left ⌥ Option", NSEventModifierFlags::Option), (61, "Right ⌥ Option", NSEventModifierFlags::Option),
    (55, "Left ⌘ Command", NSEventModifierFlags::Command), (54, "Right ⌘ Command", NSEventModifierFlags::Command),
    (56, "Left ⇧ Shift", NSEventModifierFlags::Shift), (60, "Right ⇧ Shift", NSEventModifierFlags::Shift),
    (63, "fn", NSEventModifierFlags::Function),
];
const NAMED: &[(u16, &str)] = &[
    (122, "F1"), (120, "F2"), (99, "F3"), (118, "F4"), (96, "F5"), (97, "F6"), (98, "F7"), (100, "F8"), (101, "F9"), (109, "F10"), (103, "F11"), (111, "F12"),
    (105, "F13"), (107, "F14"), (113, "F15"), (106, "F16"), (64, "F17"), (79, "F18"), (80, "F19"), (90, "F20"),
    (49, "Space"), (36, "Return"), (48, "Tab"), (51, "Delete"), (123, "←"), (124, "→"), (125, "↓"), (126, "↑"),
];

fn flags_of(e: &NSEvent) -> u8 {
    let f = e.modifierFlags();
    [(NSEventModifierFlags::Command, CMD), (NSEventModifierFlags::Shift, SHIFT), (NSEventModifierFlags::Option, OPT), (NSEventModifierFlags::Control, CTRL)]
        .iter().filter(|x| f.contains(x.0)).map(|x| x.1).sum()
}

impl Key {
    /// A normal key needs ⌃, ⌥ or ⌘ with it, or that letter could not be typed any more. F keys work alone.
    pub fn from_press(e: &NSEvent) -> Option<(Key, String)> {
        let (code, flags) = (e.keyCode(), flags_of(e));
        let named = NAMED.iter().find(|n| n.0 == code).map(|n| n.1);
        if flags & !SHIFT == 0 && !named.is_some_and(|n| n.starts_with('F')) { return None }
        let name = named.map(String::from).or_else(|| e.charactersIgnoringModifiers().map(|s| s.to_string().to_uppercase()).filter(|s| !s.trim().is_empty()))?;
        let marks: String = [(CTRL, "⌃ "), (OPT, "⌥ "), (SHIFT, "⇧ "), (CMD, "⌘ ")].iter().filter(|m| flags & m.0 != 0).map(|m| m.1).collect();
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

fn count(t: CGEventType) -> u32 { CGEventSource::counter_for_event_type(CGEventSourceStateID::CombinedSessionState, t) }
/// macOS gives only the number of events, not which keys.
fn used() -> u64 { [CGEventType::KeyDown, CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::ScrollWheel].map(|t| count(t) as u64).iter().sum() }

/// Finds a short press of one modifier key alone. ⌃C or ⌃click does not count.
#[derive(Default)]
pub struct Tap { down: Option<(u16, Instant, u64)> }
impl Tap {
    pub fn see(&mut self, code: u16, flags: NSEventModifierFlags) -> Option<u16> {
        let Some(m) = MODIFIERS.iter().find(|m| m.0 == code) else { self.down = None; return None };
        let all = NSEventModifierFlags::Control | NSEventModifierFlags::Option | NSEventModifierFlags::Command | NSEventModifierFlags::Shift | NSEventModifierFlags::Function;
        let held = NSEventModifierFlags(flags.0 & all.0);
        if held == m.2 && self.down.is_none() { self.down = Some((code, Instant::now(), used())); return None }
        let d = self.down.take()?;
        (d.0 == code && held.0 == 0 && d.1.elapsed() < Duration::from_millis(500) && d.2 == used()).then_some(code)
    }
}

#[repr(C)]
struct HotKeyId { signature: u32, id: u32 }
#[repr(C)]
struct EventType { class: u32, kind: u32 }
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, f: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32, n: usize, types: *const EventType, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: HotKeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
}
extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 { crate::toggle(); 0 }

/// A key combination that macOS sends to us and to no other app.
pub struct HotKey(*mut c_void);
impl HotKey {
    pub fn new(k: Key) -> Option<Self> {
        let Key::Combo { code, flags } = k else { return None };
        static ONCE: std::sync::Once = std::sync::Once::new();
        unsafe {
            ONCE.call_once(|| { InstallEventHandler(GetApplicationEventTarget(), pressed, 1, &EventType { class: 0x6b657962, kind: 5 }, std::ptr::null_mut(), std::ptr::null_mut()); });
            let mut key = std::ptr::null_mut();
            // Carbon flags: ⌘ 1<<8, ⇧ 1<<9, ⌥ 1<<11, ⌃ 1<<12.
            let f = flags as u32;
            let mods = (f & 1) << 8 | (f >> 1 & 1) << 9 | (f >> 2 & 1) << 11 | (f >> 3 & 1) << 12;
            (RegisterEventHotKey(code as u32, mods, HotKeyId { signature: 0x73616e7a, id: 1 }, GetApplicationEventTarget(), 0, &mut key) == 0).then_some(HotKey(key))
        }
    }
}
impl Drop for HotKey { fn drop(&mut self) { unsafe { UnregisterEventHotKey(self.0); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tap_is_one_key_alone() {
        let (c, none) = (NSEventModifierFlags::Control, NSEventModifierFlags(0));
        let mut t = Tap::default();
        assert_eq!((t.see(59, c), t.see(59, none)), (None, Some(59)));
        // The right key gives its own code.
        assert_eq!((t.see(62, c), t.see(62, none)), (None, Some(62)));
        // ⌃ and ⌥ together, then released one by one.
        let both = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
        assert_eq!([t.see(59, c), t.see(58, both), t.see(58, c), t.see(59, none)].iter().flatten().count(), 0);
        // Held for long.
        t.see(59, c);
        std::thread::sleep(Duration::from_millis(520));
        assert_eq!(t.see(59, none), None);
    }
    #[test]
    fn the_key_survives_a_restart() {
        for k in [DEFAULT, Key::Modifier(63)] { let Key::Modifier(c) = k else { panic!() }; let (_, n) = Key::modifier(c).unwrap(); assert_eq!(Key::load(&k.save(&n)), Some((k, n))) }
        let k = Key::Combo { code: 46, flags: CTRL | OPT };
        assert_eq!(Key::load(&k.save("⌃ ⌥ M")), Some((k, "⌃ ⌥ M".into())));
        assert_eq!(Key::load(""), None);
    }
}
