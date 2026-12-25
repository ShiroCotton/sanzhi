//! Lines of text and where they are on the screen. The same on every system.

use crate::dict;
use crate::screen::{CGPoint, CGRect, CGSize, Data, Image};
use std::ops::Range;

/// One line of text. Rects are in screen points, origin at the bottom left.
pub struct Line {
    pub chars: Vec<char>,
    pub rect: CGRect,
    pub boxes: Vec<(usize, CGRect)>,
    /// How the line looked, to see later if the text is still there.
    pub print: Vec<u8>,
    /// The size of one screen point in the unit of the rects.
    pub unit: f64,
}

pub fn min_x(r: &CGRect) -> f64 { r.origin.x }
pub fn max_x(r: &CGRect) -> f64 { r.origin.x + r.size.width }
pub fn min_y(r: &CGRect) -> f64 { r.origin.y }
pub fn max_y(r: &CGRect) -> f64 { r.origin.y + r.size.height }
fn mid(r: &CGRect) -> CGPoint { CGPoint::new(min_x(r) + r.size.width / 2.0, min_y(r) + r.size.height / 2.0) }
pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> CGRect { CGRect::new(CGPoint::new(x0, y0), CGSize::new(x1 - x0, y1 - y0)) }
pub fn union(a: CGRect, b: CGRect) -> CGRect { rect(min_x(&a).min(min_x(&b)), min_y(&a).min(min_y(&b)), max_x(&a).max(max_x(&b)), max_y(&a).max(max_y(&b))) }
pub fn meet(a: CGRect, b: CGRect) -> CGRect { rect(min_x(&a).max(min_x(&b)), min_y(&a).max(min_y(&b)), max_x(&a).min(max_x(&b)), max_y(&a).min(max_y(&b))) }

/// The rect in whole points, so a later picture of it has exactly the same pixels.
pub fn whole(r: &CGRect) -> CGRect { rect(min_x(r).floor(), min_y(r).floor(), max_x(r).ceil(), max_y(r).ceil()) }

/// A line this high has big letters, in points.
pub const BIG: f64 = 40.0;

/// The pixels of a picture. `unit` is the size of one screen point in the unit of the rects.
pub struct Pixels { pub data: Data, pub row: usize, pub w: usize, pub h: usize, pub unit: f64 }
impl Pixels {
    /// Average brightness of each block of 4 by 4 points of `r`, inside a picture of `area`.
    /// Two pictures of the same text can differ by a tiny bit per pixel, so the pixels themselves can not be compared.
    fn blocks(&self, r: CGRect, area: CGRect, mut each: impl FnMut(u8) -> bool) {
        let r = meet(r, area);
        let k = self.w as f64 / area.size.width;
        let step = (4.0 * k * self.unit).round().max(1.0) as usize;
        let at = |v: f64, max: usize| ((v * k).max(0.0) as usize).min(max);
        let (x0, x1) = (at(min_x(&r) - min_x(&area), self.w), at(max_x(&r) - min_x(&area), self.w));
        let (y0, y1) = (at(max_y(&area) - max_y(&r), self.h), at(max_y(&area) - min_y(&r), self.h));
        let b: &[u8] = &self.data;
        for y in (y0..y1).step_by(step) {
            for x in (x0..x1).step_by(step) {
                let (mut sum, mut n) = (0u32, 0u32);
                for yy in y..(y + step).min(y1) {
                    for c in b[yy * self.row + x * 4..yy * self.row + (x + step).min(x1) * 4].chunks_exact(4) { sum += c[0] as u32 + c[1] as u32 * 2 + c[2] as u32; n += 4 }
                }
                if !each((sum / n.max(1)) as u8) { return }
            }
        }
    }
    pub fn print(&self, r: CGRect, area: CGRect) -> Vec<u8> {
        let mut out = vec![];
        self.blocks(r, area, |v| { out.push(v); true });
        out
    }
    /// How much `r` differs from a print. None when it is something else.
    fn like(&self, r: CGRect, area: CGRect, print: &[u8]) -> Option<u32> {
        if min_y(&r) < min_y(&area) || max_y(&r) > max_y(&area) || print.is_empty() { return None }
        let (mut i, mut sum, mut ok) = (0, 0u32, true);
        self.blocks(r, area, |v| {
            let d = print.get(i).map_or(255, |p| p.abs_diff(v));
            i += 1;
            sum += d as u32;
            ok = d < 48;
            ok
        });
        (ok && i == print.len()).then_some(sum)
    }
    /// How far a line moved up or down, in points, when it is still in the picture.
    pub fn moved(&self, l: &Line, area: CGRect) -> Option<f64> {
        let r = whole(&l.rect);
        let (lo, hi) = ((min_y(&area) - min_y(&r)) as i32, (max_y(&area) - max_y(&r)) as i32);
        (lo..=hi).filter_map(|d| Some((self.like(shift(r, d as f64), area, &l.print)?, d))).min_by_key(|x| (x.0, x.1.abs())).map(|x| x.1 as f64)
    }
    pub fn still(&self, l: &Line, d: f64, area: CGRect) -> bool { self.like(shift(whole(&l.rect), d), area, &l.print).is_some() }
}
pub fn shift(r: CGRect, d: f64) -> CGRect { CGRect::new(CGPoint::new(min_x(&r), min_y(&r) + d), r.size) }
pub fn print_of(img: &Image, area: CGRect) -> Vec<u8> { Pixels::of(img).map_or(vec![], |p| p.print(area, area)) }

/// Largest and average difference between two prints. Different sizes count as fully different.
pub fn differ(a: &[u8], b: &[u8]) -> (u8, u32) {
    if a.len() != b.len() || a.is_empty() { return (255, 255) }
    let d = || a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (d().max().unwrap_or(0), d().map(u32::from).sum::<u32>() / a.len() as u32)
}

impl Line {
    pub fn shift(&mut self, d: f64) {
        self.rect = shift(self.rect, d);
        for b in &mut self.boxes { b.1 = shift(b.1, d) }
    }
    fn has(&self, p: CGPoint) -> bool {
        let (r, u) = (&self.rect, self.unit);
        min_x(r) - 2.0 * u <= p.x && p.x <= max_x(r) + 2.0 * u && min_y(r) - 3.0 * u <= p.y && p.y <= max_y(r) + 3.0 * u
    }
    /// The character under a point. Boxes can be half a character off after punctuation, so the nearest one counts.
    fn char_at(&self, p: CGPoint) -> Option<usize> {
        let far = |b: &CGRect| (mid(b).x - p.x).abs();
        let (k, b) = self.boxes.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1)))?;
        (far(b) <= self.rect.size.height * 0.75).then_some(*k)
    }
}

pub fn word_under(lines: &[Line], p: CGPoint) -> Option<(&Line, Range<usize>, CGRect)> {
    let l = lines.iter().find(|l| l.has(p))?;
    let r = dict::word_at(&l.chars, l.char_at(p)?)?;
    let b = l.boxes.iter().filter(|(k, _)| r.contains(k)).map(|b| b.1).reduce(union)?;
    Some((l, r, b))
}

/// The whole sentence around a word, also when it runs over several lines.
pub fn sentence(all: &[Line], p: CGPoint) -> Option<String> {
    // Only this column: other text beside it must not get in between.
    let me = all.iter().find(|l| l.has(p))?.rect;
    let mut lines: Vec<&Line> = all.iter().filter(|l| (min_x(&l.rect) - min_x(&me)).abs() < me.size.height * 3.0).collect();
    lines.sort_by(|a, b| mid(&b.rect).y.total_cmp(&mid(&a.rect).y));
    let home = lines.iter().position(|l| l.has(p))?;
    let at = lines[home].char_at(p)?;
    let follows = |a: &Line, b: &Line| {
        let (ha, hb) = (a.rect.size.height, b.rect.size.height);
        ha.max(hb) < ha.min(hb) * 1.4 && min_y(&a.rect) - max_y(&b.rect) < ha.min(hb) * 1.1
            && (min_x(&a.rect) - min_x(&b.rect)).abs() < ha.min(hb) * 3.0
    };
    let (mut first, mut last) = (home, home);
    while first > 0 && follows(lines[first - 1], lines[first]) { first -= 1 }
    while last + 1 < lines.len() && follows(lines[last], lines[last + 1]) { last += 1 }
    let (mut text, mut pos) = (vec![], 0);
    for (k, l) in lines.iter().enumerate().take(last + 1).skip(first) {
        if k == home { pos = text.len() + at }
        text.extend_from_slice(&l.chars);
    }
    let stop = |c: char| "。！？!?；;".contains(c);
    let (mut a, mut b) = (pos, pos);
    while a > 0 && !stop(text[a - 1]) { a -= 1 }
    while b + 1 < text.len() && !stop(text[b]) { b += 1 }
    Some(text[a..=b].iter().collect::<String>().trim().to_string())
}
