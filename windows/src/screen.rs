//! Takes a small picture around the cursor and finds the text in it.
//! The picture stays in memory for a moment and is never saved or sent.
//! Places are in pixels of the screen. Up is more, as on the Mac.

use crate::dict;
pub use crate::lines::*;
use crate::ocr::{Eye, Place, Shot, Text};
use crate::page::Known;
use rayon::prelude::*;
use rten::ThreadPool;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint { pub x: f64, pub y: f64 }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize { pub width: f64, pub height: f64 }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect { pub origin: CGPoint, pub size: CGSize }
impl CGPoint { pub fn new(x: f64, y: f64) -> Self { CGPoint { x, y } } }
impl CGSize { pub fn new(width: f64, height: f64) -> Self { CGSize { width, height } } }
impl CGRect { pub fn new(origin: CGPoint, size: CGSize) -> Self { CGRect { origin, size } } }

/// The text reader and the threads it may use.
pub struct Hands { pub eye: Arc<Eye>, pub pool: Arc<ThreadPool> }

pub type Data = Arc<Vec<u8>>;
/// A picture of a part of the screen, and who can read it.
/// `detail`: how closely to look for lines. 1 is every screen point.
pub struct Image { px: Data, w: usize, h: usize, unit: f64, detail: f64, hands: Arc<Hands> }
impl Pixels {
    pub fn of(i: &Image) -> Option<Self> { Some(Pixels { data: i.px.clone(), row: i.w * 4, w: i.w, h: i.h, unit: i.unit }) }
}

/// One big picture, to read many pieces from.
struct Sheet { area: CGRect, moves: u32, at: Instant, px: Vec<u8> }

pub struct Screen {
    hands: Arc<Hands>,
    known: Arc<Mutex<Known>>,
    pub unit: f64,
    /// Reading ahead takes one picture of all of this, and not one for every piece.
    pub all: Option<CGRect>,
    sheet: Option<Sheet>,
}

/// Our own windows that are visible now, and how often that changed.
static OURS: Mutex<Vec<(isize, CGRect)>> = Mutex::new(vec![]);
static CHANGES: AtomicU32 = AtomicU32::new(0);
/// Call this before a window of ours is shown or moved, and after it is hidden.
pub fn ours(window: isize, at: Option<CGRect>) {
    let mut o = OURS.lock().unwrap();
    o.retain(|w| w.0 != window);
    if let Some(r) = at { o.push((window, r)) }
    CHANGES.fetch_add(1, Relaxed);
}
fn on_top(a: CGRect) -> Vec<isize> {
    OURS.lock().unwrap().iter().filter(|w| { let m = meet(w.1, a); m.size.width > 0.0 && m.size.height > 0.0 }).map(|w| w.0).collect()
}

/// One picture at a time.
static CAMERA: Mutex<()> = Mutex::new(());
/// The pixels of a part of the screen, without our own windows. `with_ours` leaves them in.
fn picture_of(a: CGRect, with_ours: bool) -> Result<Vec<u8>, String> {
    let _one = CAMERA.lock().unwrap();
    for _ in 0..4 {
        let (n, mine) = (CHANGES.load(Relaxed), if with_ours { vec![] } else { on_top(a) });
        let px = system::without(&mine, || system::grab(a))?;
        // A card that came up in the meantime can be in this picture.
        if with_ours || n == CHANGES.load(Relaxed) || on_top(a).iter().all(|w| mine.contains(w)) { return Ok(px) }
    }
    Err("our own windows are in the way".into())
}

fn within(a: &CGRect, b: &CGRect) -> bool { min_x(a) >= min_x(b) && min_y(a) >= min_y(b) && max_x(a) <= max_x(b) && max_y(a) <= max_y(b) }

impl Screen {
    pub fn new(hands: Arc<Hands>, known: Arc<Mutex<Known>>) -> Self { Screen { hands, known, unit: 1.0, all: None, sheet: None } }

    /// Picture of `area`. `scale` is 2 when every small letter counts. The other values are for the Mac.
    pub fn picture(&mut self, area: CGRect, _display: CGRect, _id: u32, _hide: i32, scale: f64) -> Result<Box<Image>, String> {
        let (w, h) = (area.size.width as usize, area.size.height as usize);
        if w == 0 || h == 0 { return Err("nothing to look at".into()) }
        let px = match self.all {
            None => picture_of(area, false)?,
            Some(all) => {
                let moves = self.known.lock().unwrap().moves;
                if !self.sheet.as_ref().is_some_and(|s| s.moves == moves && s.at.elapsed() < Duration::from_secs(3) && within(&area, &s.area)) {
                    let big = union(all, area);
                    self.sheet = Some(Sheet { area: big, moves, at: Instant::now(), px: picture_of(big, false)? });
                }
                let s = self.sheet.as_ref().unwrap();
                let (row, x, y) = (s.area.size.width as usize * 4, (min_x(&area) - min_x(&s.area)) as usize * 4, (max_y(&s.area) - max_y(&area)) as usize);
                (y..y + h).flat_map(|y| &s.px[y * row + x..y * row + x + w * 4]).copied().collect()
            }
        };
        Ok(Box::new(Image { px: Arc::new(px), w, h, unit: self.unit, detail: (scale / 2.0).min(1.0), hands: self.hands.clone() }))
    }
    /// The picture as people see it, with our card in it.
    pub fn as_seen(&self, area: CGRect) -> Result<Image, String> {
        Ok(Image { px: Arc::new(picture_of(area, true)?), w: area.size.width as usize, h: area.size.height as usize, unit: self.unit, detail: 1.0, hands: self.hands.clone() })
    }
    /// Lets go of the big picture.
    pub fn forget(&mut self) { self.sheet = None }
}

pub fn window_at(p: CGPoint, _main: f64, _hide: i32) -> Option<CGRect> { system::window_at(p) }

/// Something more important is waiting: the word under the cursor goes first.
pub static WANTED: AtomicBool = AtomicBool::new(false);
pub fn stop() { WANTED.store(true, Relaxed) }

/// The lines with Chinese in a picture, and if there is other text too.
pub fn lines(img: &Image, area: CGRect, may_stop: bool) -> Result<(Vec<Line>, bool), String> {
    let stopped = || if may_stop && WANTED.load(Relaxed) { Err("stopped".to_string()) } else { Ok(()) };
    let (eye, pool, shot) = (&img.hands.eye, &img.hands.pool, Shot { px: &img.px, w: img.w, h: img.h });
    stopped()?;
    // A screen with small pixels does not need more work: the search for lines looks at screen points.
    let mut places = eye.find(shot, (img.detail / img.unit) as f32, pool)?;
    // With less detail only the big letters count.
    if img.detail < 1.0 { places.retain(|p| (p.y1 - p.y0) as f64 >= BIG * img.unit) }
    let read: Vec<Text> = pool.run(|| places.par_iter().map(|&p| { stopped()?; eye.read(shot, p, pool) }).collect::<Result<_, String>>())?;
    let px = Pixels::of(img);
    let (mut out, mut other) = (vec![], false);
    for t in read {
        let sure = t.sure.len() > 1 && t.sure.iter().sum::<f32>() / t.sure.len() as f32 >= 0.6;
        match line(t, area, img.unit) {
            Some(mut l) => { l.print = px.as_ref().map_or(vec![], |px| px.print(whole(&l.rect), area)); out.push(l) }
            None => other |= sure,
        }
    }
    Ok((out, other))
}

/// The reader only knows the middle of each character. This finds how big the characters are and where each one is.
fn line(t: Text, area: CGRect, unit: f64) -> Option<Line> {
    let han: Vec<bool> = t.chars.iter().map(|&c| dict::is_han(c)).collect();
    let sure: Vec<f32> = t.sure.iter().zip(&han).filter(|x| *x.1).map(|x| *x.0).collect();
    // A pattern in a photo can look like a character, but then the reader is not sure.
    if sure.is_empty() || sure.iter().sum::<f32>() / (sure.len() as f32) < 0.5 { return None }
    let Place { x0, y0, x1, y1 } = t.place;
    let tall = (y1 - y0) as f64;
    let mut at: Vec<f64> = t.at.iter().map(|&x| x as f64).collect();
    // Chinese characters next to each other are all equally wide, so together they tell the size and correct each other.
    let (mut size, mut longest, mut i) = (tall / 1.18, 2, 0);
    while i < han.len() {
        let mut j = i;
        while j < han.len() && han[j] { j += 1 }
        let n = j - i;
        if n >= 3 {
            let (mx, mi) = (at[i..j].iter().sum::<f64>() / n as f64, (n - 1) as f64 / 2.0);
            let step = (0..n).map(|k| (k as f64 - mi) * (at[i + k] - mx)).sum::<f64>() / (0..n).map(|k| (k as f64 - mi).powi(2)).sum::<f64>();
            let fit = |k: usize| mx + (k as f64 - mi) * step;
            if step > tall / 1.45 && step < tall / 0.9 && (0..n).all(|k| (at[i + k] - fit(k)).abs() < step * 0.35) {
                for k in 0..n { at[i + k] = fit(k) }
                if n > longest { (size, longest) = (step, n) }
            }
        }
        i = j.max(i + 1);
    }
    // The model sees a character a little late.
    let (left, top) = (min_x(&area) - size * 0.075, max_y(&area));
    let (mid, half) = (top - (y0 + y1) as f64 / 2.0, size * 0.56);
    let boxes = han.iter().enumerate().filter(|h| *h.1).map(|(k, _)| (k, rect(left + at[k] - size / 2.0, mid - half, left + at[k] + size / 2.0, mid + half))).collect();
    Some(Line { rect: rect(min_x(&area) + x0 as f64, mid - half, min_x(&area) + x1 as f64, mid + half), chars: t.chars, boxes, print: vec![], unit })
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::{Dwm::*, Gdi::*};
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// A bitmap in memory that Windows can draw on. Blue, green, red, alpha; the top line first.
    pub struct Bitmap { pub dc: HDC, map: HBITMAP, old: HGDIOBJ, pub bits: *mut u8, pub w: i32, pub h: i32 }
    impl Bitmap {
        pub fn new(w: i32, h: i32) -> Result<Self, String> {
            unsafe {
                let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
                let mut bits = std::ptr::null_mut();
                let map = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| e.to_string())?;
                let dc = CreateCompatibleDC(None);
                Ok(Bitmap { dc, old: SelectObject(dc, map.into()), map, bits: bits as _, w, h })
            }
        }
        pub fn bytes(&self) -> &[u8] { unsafe { let _ = GdiFlush(); std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) } }
    }
    impl Drop for Bitmap { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.map.into()); let _ = DeleteDC(self.dc); } } }

    pub fn grab(a: CGRect) -> Result<Vec<u8>, String> {
        let b = Bitmap::new(a.size.width as i32, a.size.height as i32)?;
        unsafe {
            let screen = GetDC(None);
            let done = BitBlt(b.dc, 0, 0, b.w, b.h, Some(screen), a.origin.x as i32, -max_y(&a) as i32, SRCCOPY);
            ReleaseDC(None, screen);
            done.map_err(|e| e.to_string())?;
        }
        Ok(b.bytes().to_vec())
    }

    /// Windows leaves these windows out of every picture for as long as `f` runs. On the monitor they stay visible.
    pub fn without<R>(windows: &[isize], f: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
        let set = |w: &isize, how| unsafe { SetWindowDisplayAffinity(HWND(*w as _), how) };
        let hidden = windows.iter().all(|w| set(w, WDA_EXCLUDEFROMCAPTURE).is_ok() || unsafe { !IsWindow(Some(HWND(*w as _))).as_bool() });
        let r = if hidden { f() } else { Err("a card is in the way".into()) };
        for w in windows { let _ = set(w, WDA_NONE); }
        r
    }

    /// Frame of the front window under a point, so text of a window beside it is not mixed in.
    pub fn window_at(p: CGPoint) -> Option<CGRect> {
        let at = POINT { x: p.x.floor() as i32, y: -p.y.ceil() as i32 };
        let ours = |w: HWND| unsafe { let mut id = 0; GetWindowThreadProcessId(w, Some(&mut id)); id == std::process::id() };
        let frame = |w: HWND| unsafe {
            let mut r = RECT::default();
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() { GetWindowRect(w, &mut r).ok()? }
            Some(rect(r.left as f64, -r.bottom as f64, r.right as f64, -r.top as f64))
        };
        unsafe {
            let w = GetAncestor(WindowFromPoint(at), GA_ROOT);
            if !w.is_invalid() && !ours(w) { return frame(w) }
            // Our own card is on top. Look for the window under it.
            let mut next = GetTopWindow(None).ok();
            while let Some(w) = next {
                let see_through = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
                if IsWindowVisible(w).as_bool() && !see_through && !ours(w) && let Some(r) = frame(w) && min_x(&r) <= p.x && p.x < max_x(&r) && min_y(&r) <= p.y && p.y < max_y(&r) {
                    let mut away = 0u32;
                    let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut away as *mut _ as _, 4);
                    if away == 0 { return Some(r) }
                }
                next = GetWindow(w, GW_HWNDNEXT).ok();
            }
            None
        }
    }
}
#[cfg(windows)]
pub use system::Bitmap;

/// For tests on another system: a made-up screen of 1600 by 1000 with its top left corner at 0, 0.
#[cfg(not(windows))]
pub mod system {
    use super::*;
    pub static MADE_UP: Mutex<(usize, Vec<u8>)> = Mutex::new((0, vec![]));
    pub fn grab(a: CGRect) -> Result<Vec<u8>, String> {
        let s = MADE_UP.lock().unwrap();
        let (x, y, w, h) = (min_x(&a) as usize, -max_y(&a) as usize, a.size.width as usize, a.size.height as usize);
        Ok((y..y + h).flat_map(|y| &s.1[(y * s.0 + x) * 4..(y * s.0 + x + w) * 4]).copied().collect())
    }
    pub fn without<R>(_: &[isize], f: impl FnOnce() -> Result<R, String>) -> Result<R, String> { f() }
    pub fn window_at(_: CGPoint) -> Option<CGRect> { None }
}
