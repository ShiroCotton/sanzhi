//! Remembers the text around the cursor, so a hover is answered without reading the screen again.
//! A small picture around the cursor is read first. Bigger pieces around it follow while nothing else is asked.
//! After a scroll the known lines are found back in one quick picture, and only what is new is read.

use crate::screen::{self, *};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How much of the screen a picture shows. A letter that does not fit in one is read from the next.
#[derive(Clone, Copy, PartialEq)]
enum Size {
    /// The small picture around the cursor: about 0.08 seconds. A whole window takes 0.3 to 0.8 seconds per strip.
    Tile,
    /// A bigger piece, read ahead. Pieces overlap, so every line and word is whole in one of them.
    Piece,
    /// For letters as big as on a shop sign. Read with less detail, so it does not know the small text.
    Sign,
}
impl Size {
    fn points(self) -> (f64, f64) { match self { Size::Tile => (340.0, 64.0), Size::Piece => (600.0, 150.0), Size::Sign => (1200.0, 420.0) } }
    /// Pixels for each screen point.
    fn detail(self) -> f64 { if self == Size::Sign { 0.7 } else { 2.0 } }
}
const STEP: (f64, f64) = (480.0, 115.0);
/// Pieces to read ahead, as steps from the cursor. The closest first.
const AHEAD: [(f64, f64); 13] = [(0.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.0, -2.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 2.0), (0.0, -3.0), (1.0, -1.0), (-1.0, -1.0), (0.0, 3.0), (1.0, 1.0), (-1.0, 1.0)];
/// This close to the edge of a piece, a line can be cut.
const EDGE: f64 = 10.0;
/// How long after a scroll we look once more.
const SETTLE: Duration = Duration::from_millis(140);

/// `unit` is the size of one screen point in the unit of the places: 1 on the Mac, 1.5 on a Windows screen set to 150%.
#[derive(Clone, Copy)]
pub struct Req { pub kind: char, pub seq: u32, pub p: CGPoint, pub display: CGRect, pub id: u32, pub main: f64, pub hide: i32, pub unit: f64 }

/// `text`: normal text was seen, in any language. `print`: how the place looked.
/// `whole`: a place without a line is really empty. After a scroll some lines may not be found back.
struct Piece { rect: CGRect, lines: Vec<Line>, text: bool, print: Vec<u8>, size: Size, whole: bool, unit: f64 }
impl Piece {
    /// Something is here, but no text: a photo, or a letter that is too big for this picture.
    fn strange(&self) -> bool {
        let (lo, hi) = self.print.iter().fold((255, 0), |(lo, hi), &v| (v.min(lo), v.max(hi)));
        !self.text && hi.saturating_sub(lo) >= 16
    }
    /// The word at `p`, and true when it is at the side of this piece: then it may be half a word.
    fn word(&self, p: CGPoint, a: &CGRect) -> Option<((&Line, std::ops::Range<usize>, CGRect), bool)> {
        let (w, r, e) = (screen::word_under(&self.lines, p)?, &self.rect, 4.0 * self.unit);
        let half = (min_x(&w.2) < min_x(r) + e && min_x(r) > min_x(a)) || (max_x(&w.2) > max_x(r) - e && max_x(r) < max_x(a));
        Some((w, half))
    }
}

/// Distance from a point to the edge of a piece. The edge of the window does not count: nothing is cut there.
fn room(r: &CGRect, area: &CGRect, p: CGPoint) -> f64 {
    let d = |inside: f64, open: bool| if open || inside < 0.0 { inside } else { f64::INFINITY };
    d(p.x - min_x(r), min_x(r) > min_x(area)).min(d(max_x(r) - p.x, max_x(r) < max_x(area)))
        .min(d(p.y - min_y(r), min_y(r) > min_y(area))).min(d(max_y(r) - p.y, max_y(r) < max_y(area)))
}

/// What we know now. The hover thread only looks things up here, so it never waits for the text reader.
#[derive(Default)]
pub struct Known {
    area: Option<CGRect>,
    /// Newest first, signs last.
    pieces: Vec<Piece>,
    /// `moves` counts scrolls. When it differs from `placed`, the lines may be in the wrong place.
    pub moves: u32,
    placed: u32,
}
impl Known {
    pub fn word(&self, p: CGPoint) -> Option<(&Line, std::ops::Range<usize>, CGRect)> {
        let a = self.area?;
        if self.moves != self.placed || room(&a, &rect(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY), p) < 0.0 { return None }
        self.pieces.iter().filter(|c| room(&c.rect, &a, p) >= EDGE * c.unit).find_map(|c| c.word(p, &a).filter(|w| !w.1)).map(|w| w.0)
    }
    /// The newest picture of this size that shows what is around `p`.
    fn seen(&self, p: CGPoint, size: Size) -> Option<&Piece> {
        let a = self.area?;
        self.pieces.iter().find(|c| c.size == size && c.whole && room(&c.rect, &a, p) >= EDGE * c.unit && !c.word(p, &a).is_some_and(|w| w.1))
    }
    /// The screen changed here. Lines can still be right, but an empty place can not be trusted.
    fn doubt(&mut self, p: CGPoint) {
        self.moves += 1;
        for c in &mut self.pieces { if min_x(&c.rect) <= p.x && p.x <= max_x(&c.rect) && min_y(&c.rect) <= p.y && p.y <= max_y(&c.rect) { c.whole = false } }
    }
    /// The memory says that there is no word here.
    #[cfg(test)]
    pub fn empty(&self, p: CGPoint) -> bool { self.word(p).is_none() && [Size::Tile, Size::Piece].iter().any(|s| self.seen(p, *s).is_some()) }
    fn lines(&self) -> impl Iterator<Item = &Line> { self.pieces.iter().flat_map(|c| &c.lines) }
    /// The columns we know, from the top of the window to the bottom.
    fn columns(&self) -> Option<CGRect> {
        let a = self.area?;
        let u = self.pieces.iter().map(|c| c.rect).reduce(union)?;
        Some(rect(min_x(&u).max(min_x(&a)), min_y(&a), max_x(&u).min(max_x(&a)), max_y(&a)))
    }
}

#[derive(Default)]
pub struct Page { pub known: Arc<Mutex<Known>>, pub check_at: Option<Instant> }

fn same(a: &CGRect, b: &CGRect) -> bool { a.origin.x == b.origin.x && a.origin.y == b.origin.y && a.size.width == b.size.width && a.size.height == b.size.height }
fn inside(r: &CGRect, a: &CGRect) -> bool { same(&meet(*r, *a), r) }
fn mid(r: &CGRect) -> f64 { (min_y(r) + max_y(r)) / 2.0 }
fn times(s: (f64, f64), k: f64) -> (f64, f64) { (s.0 * k, s.1 * k) }
/// A rect of this size around a point, moved so that it stays inside the window.
fn around(p: CGPoint, size: (f64, f64), a: &CGRect) -> CGRect {
    let fit = |p: f64, s: f64, lo: f64, hi: f64| { let s = s.min(hi - lo); let x = (p - s / 2.0).floor().clamp(lo, hi - s); (x, x + s) };
    let ((x0, x1), (y0, y1)) = (fit(p.x, size.0, min_x(a), max_x(a)), fit(p.y, size.1, min_y(a), max_y(a)));
    rect(x0, y0, x1, y1)
}

/// Speed test only: what was read and how long it took, never the text.
pub fn clock() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64() % 10_000.0) }
pub fn trace(m: impl FnOnce() -> String) { if cfg!(any(windows, feature = "try")) && std::env::var_os("SANZHI_TRACE").is_some() { eprintln!("{:.3} {}", clock(), m()) } }

impl Page {
    pub fn lock(&self) -> MutexGuard<'_, Known> { self.known.lock().unwrap() }

    /// Starts over when the cursor is in another window, or the window moved.
    pub fn enter(&mut self, q: &Req) -> bool {
        let mut a = q.display;
        if let Some(w) = screen::window_at(q.p, q.main, q.hide) { a = meet(a, w) }
        let a = rect(min_x(&a).ceil(), min_y(&a).ceil(), max_x(&a).floor(), max_y(&a).floor());
        if a.size.width < 20.0 * q.unit || a.size.height < 12.0 * q.unit { return false }
        let mut k = self.lock();
        if !k.area.is_some_and(|b| same(&a, &b)) { *k = Known { area: Some(a), moves: k.moves, placed: k.moves, pieces: vec![] } }
        true
    }

    /// Finds the known lines back after a scroll. One picture, no text reading. True when it had to look.
    pub fn refresh(&mut self, scr: &mut Screen, q: &Req) -> Result<bool, String> {
        let (a, s, old, moves) = {
            let mut k = self.lock();
            if k.moves == k.placed { return Ok(false) }
            (k.area, k.columns(), std::mem::take(&mut k.pieces), k.moves)
        };
        let t = Instant::now();
        let mut kept = vec![];
        if let (Some(a), Some(s)) = (a, s) && old.iter().any(|c| !c.lines.is_empty()) {
            let img = scr.picture(s, q.display, q.id, q.hide, 1.0)?;
            let Some(px) = Pixels::of(&img) else { return Err("no pixels".into()) };
            // The lines closest to the cursor tell how far this column moved.
            let far = |l: &Line| (mid(&l.rect) - q.p.y).abs() + (min_x(&l.rect) - q.p.x).max(q.p.x - max_x(&l.rect)).max(0.0) * 2.0;
            let mut close: Vec<&Line> = old.iter().flat_map(|c| &c.lines).filter(|l| l.chars.len() >= 4).collect();
            close.sort_by(|a, b| far(a).total_cmp(&far(b)));
            let mut steps: Vec<f64> = vec![];
            for l in close.into_iter().take(8) { if let Some(d) = px.moved(l, s) && !steps.contains(&d) { steps.push(d) } }
            if !steps.contains(&0.0) { steps.push(0.0) }
            let (mut all, mut found) = (0, 0);
            let went: Vec<Vec<Option<f64>>> = old.iter().map(|c| c.lines.iter().map(|l| steps.iter().copied().find(|&d| px.still(l, d, s))).collect()).collect();
            let ways: Vec<(CGRect, f64)> = old.iter().zip(&went).flat_map(|(c, w)| c.lines.iter().zip(w).filter_map(|(l, w)| Some((l.rect, (*w)?)))).collect();
            let still = |d: f64| d.abs() < 1.5;
            // The part of the window that scrolled, from its lowest line to its highest.
            let span = ways.iter().filter(|w| !still(w.1)).map(|(r, d)| union(*r, screen::shift(*r, *d))).reduce(union);
            let within = |r: &CGRect| span.is_some_and(|s| max_y(r) > min_y(&s) && min_y(r) < max_y(&s));
            for (mut c, went) in old.into_iter().zip(went) {
                all += c.lines.len();
                let along = |w: f64, d: f64| (w - d).abs() < 1.5;
                let count = |d: f64| went.iter().flatten().filter(|w| along(**w, d)).count();
                // A piece without any line that we can find back tells nothing about this place now.
                let Some(d) = went.iter().flatten().copied().max_by_key(|&d| count(d)) else { continue };
                // A line that did not come along leaves a place that we do not know, unless it left the window.
                c.whole &= c.lines.iter().zip(&went).all(|(l, w)| w.map_or(!inside(&screen::shift(l.rect, d), &a), |w| along(w, d)));
                // The same when the piece shows two columns and only one of them scrolls, like a list of chats next to a chat.
                // A title above the text that scrolls is no problem.
                c.whole &= !ways.iter().any(|(r, w)| !along(*w, d) && max_x(r) >= min_x(&c.rect) && max_x(&c.rect) >= min_x(r) && (!still(*w) || within(r)) && (!still(d) || within(&c.rect)));
                let mut w = went.iter();
                c.lines.retain_mut(|l| w.next().copied().flatten().map(|d| l.shift(d)).is_some());
                found += c.lines.len();
                // What left the window is forgotten, so the piece ends there. A line that was cut by the edge of the window was never read.
                if d != 0.0 {
                    let cut = EDGE * c.unit;
                    let end = |edge: bool| if edge { cut } else { 0.0 };
                    c.rect = rect(min_x(&c.rect), min_y(&c.rect) + end(min_y(&c.rect) <= min_y(&a)), max_x(&c.rect), max_y(&c.rect) - end(max_y(&c.rect) >= max_y(&a)));
                }
                c.rect = meet(screen::shift(c.rect, d), a);
                if c.rect.size.height > 0.0 { kept.push(c) }
            }
            trace(|| format!("refresh {found} of {all} lines, moves {steps:?}, {} ms", t.elapsed().as_millis()));
        }
        let mut k = self.lock();
        k.pieces = kept;
        k.placed = moves;
        drop(k);
        self.check_at = Some(Instant::now() + SETTLE);
        Ok(true)
    }

    /// A page can still move a little after the last scroll event. Looks once more, and finds the lines back when it did.
    pub fn check(&mut self, scr: &mut Screen, q: &Req) -> Result<bool, String> {
        self.check_at = None;
        let Some(s) = self.lock().columns() else { return Ok(false) };
        let img = scr.picture(s, q.display, q.id, q.hide, 1.0)?;
        let Some(px) = Pixels::of(&img) else { return Ok(false) };
        if self.lock().lines().all(|l| px.still(l, 0.0, s)) { return Ok(false) }
        self.lock().moves += 1;
        self.refresh(scr, q)
    }

    /// Reads one piece. True when a line under `p` was cut, so a bigger piece is needed.
    fn read(&mut self, scr: &mut Screen, q: &Req, s: CGRect, size: Size, may_stop: bool) -> Result<bool, String> {
        let (a, moves) = { let k = self.lock(); let Some(a) = k.area else { return Ok(false) }; (a, k.moves) };
        let at = Instant::now();
        let img = scr.picture(s, q.display, q.id, q.hide, size.detail())?;
        let shot = at.elapsed().as_millis();
        let (mut lines, other) = screen::lines(&img, s, may_stop)?;
        // One small letter alone can be a mistake in a photo.
        let text = other || lines.iter().any(|l| l.boxes.len() > 1 && l.rect.size.height < screen::BIG * q.unit);
        let mut cut_here = false;
        lines.retain(|l| {
            if size == Size::Sign && l.rect.size.height < screen::BIG * q.unit { return false }
            // Half a line is seen as a thin line a little away from the edge, so close to the edge counts as cut.
            let near = (l.rect.size.height * 0.25).max(2.0 * q.unit);
            let cut = (min_y(&l.rect) < min_y(&s) + near && min_y(&s) > min_y(&a)) || (max_y(&l.rect) > max_y(&s) - near && max_y(&s) < max_y(&a));
            cut_here |= cut && min_y(&l.rect) <= q.p.y && q.p.y <= max_y(&l.rect);
            !cut
        });
        // How a line looked is compared with sharp pictures later, so it must come from one too.
        if size == Size::Sign { for l in &mut lines { let r = meet(whole(&l.rect), a); l.print = screen::print_of(&*scr.picture(r, q.display, q.id, q.hide, 2.0)?, r) } }
        trace(|| format!("read {:.0}x{:.0} at {:.0},{:.0}: {} lines, picture {shot} ms, all {} ms", s.size.width, s.size.height, min_x(&s), min_y(&s), lines.len(), at.elapsed().as_millis()));
        let print = if size == Size::Sign { vec![] } else { screen::print_of(&img, s) };
        let mut k = self.lock();
        // The page moved or the window changed while we were reading: these places are wrong now.
        if k.moves != moves || k.placed != moves || !k.area.is_some_and(|b| same(&a, &b)) { return Ok(cut_here) }
        // A sign does not know the small text, so it does not replace the smaller pictures.
        k.pieces.retain(|c| !inside(&c.rect, &s) || size == Size::Sign && c.size != size);
        k.pieces.insert(0, Piece { rect: s, lines, text, print, size, whole: true, unit: q.unit });
        k.pieces.truncate(48);
        Ok(cut_here)
    }

    /// Reads the text under the cursor, as fast as possible. A letter that is cut needs a bigger picture.
    fn near(&mut self, scr: &mut Screen, q: &Req) -> Result<(), String> {
        let Some(a) = self.lock().area else { return Ok(()) };
        for size in [Size::Tile, Size::Piece, Size::Sign] {
            if size != Size::Tile && self.lock().seen(q.p, size).is_some() { continue }
            if !self.read(scr, q, around(q.p, times(size.points(), q.unit), &a), size, false)? { break }
        }
        Ok(())
    }

    /// The word under the cursor still looks the same. None when we know no word there.
    fn unchanged(&self, scr: &mut Screen, q: &Req) -> Result<Option<bool>, String> {
        let (r, print) = {
            let k = self.lock();
            let (Some(a), Some((l, _, _))) = (k.area, k.word(q.p)) else { return Ok(None) };
            (meet(whole(&l.rect), a), l.print.clone())
        };
        let (most, mean) = screen::differ(&screen::print_of(&*scr.picture(r, q.display, q.id, q.hide, 2.0)?, r), &print);
        trace(|| format!("check most {most} mean {mean}"));
        Ok(Some(most < 24))
    }

    /// The small picture that saw no word here looks different now, as in a video.
    fn something_new(&self, scr: &mut Screen, q: &Req) -> Result<bool, String> {
        let Some((r, print)) = self.lock().seen(q.p, Size::Tile).map(|c| (c.rect, c.print.clone())) else { return Ok(false) };
        Ok(screen::differ(&screen::print_of(&*scr.picture(r, q.display, q.id, q.hide, 2.0)?, r), &print).0 >= 24)
    }

    /// Makes sure the text under the cursor is known and still on the screen.
    /// `sure`: the cursor rests here, so do not trust a big piece that saw nothing.
    pub fn look(&mut self, scr: &mut Screen, q: &Req, sure: bool) -> Result<(), String> {
        match self.unchanged(scr, q)? {
            Some(true) => Ok(()),
            Some(false) => {
                // Moved without a scroll, or a new colour. Find the lines back first, then read what is new.
                self.lock().moves += 1;
                self.refresh(scr, q)?;
                let found = self.lock().word(q.p).map(|(l, _, _)| l.rect);
                let (Some(r), Some(a)) = (found, self.lock().area) else { return self.near(scr, q) };
                // The same text, drawn a little differently. Remember how it looks now.
                let print = screen::print_of(&*scr.picture(meet(whole(&r), a), q.display, q.id, q.hide, 2.0)?, meet(whole(&r), a));
                for l in self.lock().pieces.iter_mut().flat_map(|c| &mut c.lines).filter(|l| same(&l.rect, &r)) { l.print = print.clone() }
                Ok(())
            }
            None => {
                let (tile, piece) = { let k = self.lock(); (k.seen(q.p, Size::Tile).is_some(), k.seen(q.p, Size::Piece).is_some()) };
                if !sure && (tile || piece) { return Ok(()) }
                if tile {
                    if !self.something_new(scr, q)? { return Ok(()) }
                    self.lock().doubt(q.p);
                    self.refresh(scr, q)?;
                }
                self.near(scr, q)
            }
        }
    }

    /// The text of some lines around the cursor, over the whole width of the window. For a whole sentence.
    pub fn wide(&mut self, scr: &mut Screen, q: &Req) -> Result<Vec<Line>, String> {
        let Some(a) = self.lock().area else { return Ok(vec![]) };
        let s = around(q.p, (a.size.width, 200.0 * q.unit), &a);
        Ok(screen::lines(&*scr.picture(s, q.display, q.id, q.hide, 2.0)?, s, false)?.0)
    }

    /// Reads one more piece close to the cursor. False when nothing is left to read.
    pub fn ahead(&mut self, scr: &mut Screen, q: &Req) -> bool {
        let next = {
            let k = self.lock();
            let Some(a) = k.area else { return false };
            if k.moves != k.placed { return false }
            let strange = |s| k.seen(q.p, s).map(Piece::strange);
            // The cursor rests on something without text. The letters may be too big, as on a photo of a shop.
            if q.kind == 'H' && strange(Size::Piece) == Some(true) && strange(Size::Tile) != Some(false) && k.seen(q.p, Size::Sign).is_none() {
                Some((around(q.p, times(Size::Sign.points(), q.unit), &a), Size::Sign))
            } else { AHEAD.iter().find_map(|(x, y)| {
                let c = CGPoint::new(q.p.x + x * STEP.0 * q.unit, q.p.y + y * STEP.1 * q.unit);
                if room(&a, &rect(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY), c) < 0.0 { return None }
                let s = around(c, times(Size::Piece.points(), q.unit), &a);
                let unread = (0..20).filter(|i| {
                    let p = CGPoint::new(min_x(&s) + s.size.width * (0.14 + 0.18 * (i % 5) as f64), min_y(&s) + s.size.height * (0.16 + 0.225 * (i / 5) as f64));
                    k.seen(p, Size::Piece).is_none()
                }).count();
                (unread >= 5).then_some((s, Size::Piece))
            }) }
        };
        // An error here means that something more important came in.
        next.is_some_and(|(s, size)| self.read(scr, q, s, size, true).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(t: &str, x: f64, y: f64) -> Line {
        let chars: Vec<char> = t.chars().collect();
        let boxes = (0..chars.len()).map(|i| (i, rect(x + i as f64 * 16.0, y, x + i as f64 * 16.0 + 16.0, y + 20.0))).collect();
        Line { rect: rect(x, y, x + chars.len() as f64 * 16.0, y + 20.0), chars, boxes, print: vec![], unit: 1.0 }
    }
    fn known(pieces: Vec<Piece>) -> Known { Known { area: Some(rect(0.0, 0.0, 1600.0, 1000.0)), pieces, moves: 0, placed: 0 } }
    fn piece(r: CGRect, lines: Vec<Line>, size: Size) -> Piece { Piece { rect: r, lines, text: true, print: vec![], size, whole: true, unit: 1.0 } }

    #[test]
    fn half_a_word_at_the_side_is_not_used() {
        // The small piece starts in the middle of 公园. The big one has the whole word.
        let small = piece(rect(416.0, 100.0, 716.0, 164.0), vec![line("园里散步", 416.0, 120.0)], Size::Tile);
        let big = piece(rect(200.0, 60.0, 800.0, 210.0), vec![line("公园里散步", 400.0, 120.0)], Size::Piece);
        // Alone, the small one does not say that there is no word.
        let p = CGPoint::new(427.0, 130.0);
        let mut k = known(vec![small]);
        assert!(k.word(p).is_none() && !k.empty(p));
        k.pieces.push(big);
        let (l, r, _) = k.word(p).unwrap();
        assert_eq!(l.chars[r].iter().collect::<String>(), "公园");
    }
    #[test]
    fn a_scroll_hides_everything_until_it_is_found_back() {
        let mut k = known(vec![piece(rect(200.0, 60.0, 800.0, 210.0), vec![line("公园里散步", 400.0, 120.0)], Size::Piece)]);
        assert!(k.word(CGPoint::new(408.0, 130.0)).is_some());
        k.moves += 1;
        assert!(k.word(CGPoint::new(408.0, 130.0)).is_none());
    }
    #[test]
    fn a_picture_stays_inside_the_window() {
        let a = rect(100.0, 100.0, 900.0, 700.0);
        assert!(same(&around(CGPoint::new(110.0, 690.0), Size::Tile.points(), &a), &rect(100.0, 636.0, 440.0, 700.0)));
        assert_eq!(around(CGPoint::new(500.0, 400.0), (2000.0, 150.0), &a).size.width, 800.0);
    }
}
