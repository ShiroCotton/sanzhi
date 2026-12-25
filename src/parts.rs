//! What a panel is made of: a list of items plus the areas you can click. The same on every system.

use crate::ui::{Point, Rect, Size, height};

pub static SHIRO: &[u8] = include_bytes!("../assets/shiro.png");
pub static COTTON: &[u8] = include_bytes!("../assets/cotton.png");
pub static KING: &[u8] = include_bytes!("../assets/king.png");

pub const INK: u32 = 0x0A0A0A;
pub const GREY: u32 = 0x6B6B6B;
pub const PAGE: u32 = 0xF1F1F1;
pub const SOFT: u32 = 0xF5F5F5;
pub const WHITE: u32 = 0xFFFFFF;
pub const GREEN: u32 = 0x2FA84F;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Speak, Save, Switch, Practice, Quit, Allow, Download, Show, Again, GotIt, Close, Record }

#[derive(Clone, Copy, PartialEq)]
pub enum Icon { Speaker, Plus, Check }

#[derive(Clone, Copy)]
pub struct Style { pub size: f64, pub bold: bool, pub color: u32, pub hanzi: bool, pub center: bool, pub line: f64 }
pub fn text(size: f64, color: u32) -> Style { Style { size, bold: false, color, hanzi: false, center: false, line: (size * 1.4).round() } }
impl Style {
    pub fn bold(mut self) -> Self { self.bold = true; self }
    pub fn hanzi(mut self) -> Self { self.hanzi = true; self }
    pub fn center(mut self) -> Self { self.center = true; self }
}

pub enum Item {
    Fill { r: Rect, radius: f64, color: u32, alpha: f64, shadow: bool },
    Text { r: Rect, s: String, style: Style },
    /// A picture. `clip` keeps only the part inside that rect, with that corner radius.
    Pic { png: &'static [u8], r: Rect, clip: Rect, radius: f64 },
    Icon { icon: Icon, c: Point, color: u32 },
}

#[derive(Default)]
pub struct Scene { pub size: Size, pub items: Vec<Item>, pub buttons: Vec<(Rect, Act)> }

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(Point::new(x, y), Size::new(w, h)) }
pub fn inside(r: Rect, p: Point) -> bool {
    p.x >= r.origin.x && p.x < r.origin.x + r.size.width && p.y >= r.origin.y && p.y < r.origin.y + r.size.height
}

/// A cursor that stood still for longer than this many milliseconds was at rest.
pub const RESTED: f64 = 60.0;
/// The cursor goes from the place where it rested to the open card, so the words it passes stay closed.
/// A hand that follows a line of text goes up or down a little too.
pub fn to_card(above: bool, from: Point, p: Point) -> bool { (if above { p.y - from.y } else { from.y - p.y }) > (p.x - from.x).abs() * 0.25 }

impl Scene {
    pub fn new(w: f64, h: f64) -> Self { Scene { size: Size::new(w, h), ..Default::default() } }
    pub fn fill(&mut self, r: Rect, radius: f64, color: u32) { self.items.push(Item::Fill { r, radius, color, alpha: 1.0, shadow: false }) }
    pub fn card(&mut self, r: Rect, radius: f64) { self.items.push(Item::Fill { r, radius, color: WHITE, alpha: 1.0, shadow: true }) }
    /// Draws text inside a width and returns its height.
    pub fn text(&mut self, x: f64, y: f64, w: f64, s: &str, style: Style) -> f64 {
        let h = height(s, style, w);
        self.items.push(Item::Text { r: rect(x, y, w, h), s: s.into(), style });
        h
    }
    pub fn round_button(&mut self, x: f64, y: f64, d: f64, icon: Icon, bg: u32, fg: u32, act: Act) {
        let r = rect(x, y, d, d);
        self.fill(r, d / 2.0, bg);
        self.items.push(Item::Icon { icon, c: Point::new(x + d / 2.0, y + d / 2.0), color: fg });
        self.buttons.push((r, act));
    }
    pub fn pill(&mut self, r: Rect, s: &str, bg: u32, fg: u32, act: Option<Act>) {
        self.fill(r, r.size.height / 2.0, bg);
        let st = text(15.0, fg).bold().center();
        self.text(r.origin.x, r.origin.y + (r.size.height - st.line) / 2.0, r.size.width, s, st);
        if let Some(a) = act { self.buttons.push((r, a)) }
    }
    /// A dog's face in a coloured circle.
    pub fn king(&mut self, x: f64, y: f64, d: f64) {
        self.fill(rect(x, y, d, d), d / 2.0, 0xCFE3FF);
        let w = d * 1.75;
        self.items.push(Item::Pic { png: KING, r: rect(x + d * 0.5 - 0.49 * w, y + d * 0.5 - 0.2 * w, w, w), clip: rect(x, y, d, d), radius: d / 2.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_way_to_a_button_is_not_the_way_along_the_line() {
        let from = Point::new(500.0, 300.0);
        // The + button is 218 points to the right and 100 points up or down.
        assert!(to_card(true, from, Point::new(527.0, 312.0)) && to_card(false, from, Point::new(527.0, 288.0)));
        assert!(!to_card(true, from, Point::new(530.0, 303.0)) && !to_card(false, from, Point::new(470.0, 298.0)));
        // The other way, to the next line.
        assert!(!to_card(true, from, Point::new(505.0, 280.0)));
    }
}
