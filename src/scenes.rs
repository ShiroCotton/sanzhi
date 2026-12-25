//! What each panel looks like.

use crate::store::Saved;
use crate::ui::*;

pub struct Word { pub text: String, pub pinyin: String, pub meaning: String, pub parts: Vec<(String, String)> }

#[derive(Clone, PartialEq, Debug)]
pub enum Sentence { Off, Busy, Ready(String), NeedsDownload }

/// Empty space around a floating card, so its shadow is not cut off.
pub const EDGE: f64 = 26.0;
pub const HEAD: f64 = 54.0;
const W: f64 = 292.0;

/// The card: Shiro looks over the top of it. Returns the scene and the card's place in it.
pub fn popup(w: &Word, saved: bool, sentence: &Sentence) -> (Scene, Rect) {
    let (x, top) = (EDGE, HEAD + 4.0);
    let mut s = Scene::new(W + EDGE * 2.0, 0.0);
    s.items.push(Item::Pic { png: SHIRO, r: rect(x + W - 142.0, top - HEAD, 128.0, 128.0), clip: rect(x, 0.0, W, top + 2.0), radius: 0.0 });
    let card = s.items.len();
    s.card(rect(0.0, 0.0, 0.0, 0.0), 24.0);

    let mut y = top + 17.0;
    let room = W - 40.0 - 84.0;
    let mut big = text(36.0, INK).bold().hanzi();
    while big.size > 18.0 && width(&w.text, big) > room { big.size -= 2.0; }
    big.line = 44.0;
    s.text(x + 20.0, y, room + 4.0, &w.text, big);
    s.round_button(x + W - 20.0 - 82.0, y + 2.0, 38.0, Icon::Speaker, 0xF3F3F3, INK, Act::Speak);
    let (icon, bg) = if saved { (Icon::Check, GREEN) } else { (Icon::Plus, INK) };
    s.round_button(x + W - 20.0 - 38.0, y + 2.0, 38.0, icon, bg, WHITE, Act::Save);
    y += 45.0;
    y += s.text(x + 20.0, y, W - 40.0, &w.pinyin, text(17.0, GREY)) + 6.0;
    y += if w.meaning.is_empty() { s.text(x + 20.0, y, W - 40.0, "Not in the dictionary", text(15.0, GREY)) }
         else { s.text(x + 20.0, y, W - 40.0, &w.meaning, text(15.0, INK)) } + 14.0;

    if *sentence != Sentence::Off {
        let msg = match sentence { Sentence::Ready(t) => t.as_str(), Sentence::NeedsDownload => "English is not on this Mac yet. You download it once.", _ => "Reading the sentence…" };
        let st = text(14.0, INK);
        let h = height(msg, st, W - 14.0 - 28.0) + 20.0 + if *sentence == Sentence::NeedsDownload { 46.0 } else { 0.0 };
        s.fill(rect(x + 7.0, y, W - 14.0, h), 17.0, 0xFFF3CC);
        let t = s.text(x + 21.0, y + 10.0, W - 14.0 - 28.0, msg, st);
        if *sentence == Sentence::NeedsDownload { s.pill(rect(x + 21.0, y + 16.0 + t, 116.0, 34.0), "Download", INK, WHITE, Some(Act::Download)) }
        y += h + 7.0;
    }
    if !w.parts.is_empty() {
        let col = (W - 14.0 - 28.0 - 12.0) / 2.0;
        let st = text(12.0, 0x666666);
        let rows: Vec<f64> = w.parts.chunks(2).take(3)
            .map(|r| r.iter().map(|p| height(&p.1, st, col - 32.0).min(st.line * 2.0)).fold(28.0, f64::max)).collect();
        let h = rows.iter().sum::<f64>() + 8.0 * (rows.len() as f64 - 1.0) + 20.0;
        s.fill(rect(x + 7.0, y, W - 14.0, h), 17.0, SOFT);
        let mut ry = y + 10.0;
        for (r, rh) in w.parts.chunks(2).zip(&rows) {
            for (k, (c, m)) in r.iter().enumerate() {
                let cx = x + 21.0 + k as f64 * (col + 12.0);
                let mut cs = text(20.0, INK).hanzi();
                cs.line = 28.0;
                s.text(cx, ry + (rh - 28.0) / 2.0, 26.0, c, cs);
                let mh = height(m, st, col - 32.0).min(st.line * 2.0);
                s.items.push(Item::Text { r: rect(cx + 30.0, ry + (rh - mh) / 2.0, col - 32.0, mh), s: m.clone(), style: st });
            }
            ry += rh + 8.0;
        }
        y += h + 7.0;
    }
    let place = rect(x, top, W, y - top);
    if let Item::Fill { r, .. } = &mut s.items[card] { *r = place }
    s.size.height = y + EDGE;
    (s, place)
}

pub struct MenuState<'a> { pub key: &'a str, pub recording: bool, pub note: &'a str, pub on: bool, pub allowed: bool, pub today: usize, pub recent: &'a [(String, String, String)], pub due: usize, pub saved: usize }

/// King's panel under the menu bar.
pub fn menu(m: &MenuState) -> Scene {
    let (x, w) = (EDGE, 320.0);
    let mut s = Scene::new(w + EDGE * 2.0, 0.0);
    s.card(rect(0.0, 0.0, 0.0, 0.0), 26.0);
    let top = 6.0;
    s.fill(rect(x + 8.0, top + 8.0, w - 16.0, 80.0), 20.0, SOFT);
    s.king(x + 20.0, top + 20.0, 56.0);
    let (a, b) = match (m.allowed, m.on) { (false, _) => ("King is waiting", "Needs your OK first"), (_, true) => ("King is on duty", "Hover is on"), _ => ("King is resting", "Hover is off") };
    s.text(x + 88.0, top + 26.0, 150.0, a, text(16.0, INK).bold());
    s.text(x + 88.0, top + 49.0, 150.0, b, text(13.0, 0x666666));
    let mut y = top + 88.0;
    if m.allowed {
        let sw = rect(x + w - 20.0 - 50.0, top + 33.0, 50.0, 30.0);
        s.fill(sw, 15.0, if m.on { 0x4CD471 } else { 0xC9C9C9 });
        s.fill(rect(sw.origin.x + if m.on { 23.0 } else { 3.0 }, sw.origin.y + 3.0, 24.0, 24.0), 12.0, WHITE);
        s.buttons.push((rect(sw.origin.x - 8.0, sw.origin.y - 8.0, 66.0, 46.0), Act::Switch));
        y += 14.0;
        s.text(x + 24.0, y, 200.0, &m.today.to_string(), { let mut t = text(36.0, INK).bold(); t.line = 44.0; t });
        y += 43.0;
        y += s.text(x + 24.0, y, 260.0, if m.today == 1 { "word read today" } else { "words read today" }, text(14.0, GREY)) + 12.0;
        for (h, p, mean) in m.recent.iter().rev().take(3) {
            let mut hs = text(21.0, INK).hanzi();
            hs.line = 40.0;
            let hw = width(h, hs).clamp(54.0, 110.0);
            s.items.push(Item::Text { r: rect(x + 24.0, y, hw, 40.0), s: h.clone(), style: hs });
            let tx = x + 24.0 + hw + 10.0;
            let tw = x + w - 24.0 - tx;
            s.items.push(Item::Text { r: rect(tx, y + 1.0, tw, 20.0), s: p.clone(), style: text(14.0, INK).bold() });
            s.items.push(Item::Text { r: rect(tx, y + 21.0, tw, 18.0), s: if mean.is_empty() { "Not in the dictionary".into() } else { mean.clone() }, style: text(13.0, GREY) });
            y += 50.0;
        }
        // The on and off key. A click on it records a new one.
        y += 4.0;
        s.fill(rect(x + 16.0, y, w - 32.0, 0.5), 0.0, 0xE4E4E4);
        s.items.push(Item::Text { r: rect(x + 24.0, y + 20.0, 110.0, 20.0), s: "On / off key".into(), style: text(14.0, INK) });
        let label = if m.recording { "Press a key…" } else { m.key };
        let kw = (width(label, text(14.0, INK).bold()) + 28.0).min(170.0);
        let k = rect(x + w - 24.0 - kw, y + 13.0, kw, 34.0);
        s.fill(k, 17.0, if m.recording { 0xFFF3CC } else { 0xF3F3F3 });
        s.items.push(Item::Text { r: rect(k.origin.x, k.origin.y + 7.0, kw, 20.0), s: label.into(), style: text(14.0, INK).bold().center() });
        s.buttons.push((k, Act::Record));
        y += 60.0;
        if !m.note.is_empty() { y += s.text(x + 24.0, y - 6.0, w - 48.0, m.note, text(12.0, 0x8A5A00)) + 2.0 }
        let b = rect(x + 16.0, y, w - 32.0, 48.0);
        if m.due > 0 { s.pill(b, &if m.due == 1 { "Practice 1 word".into() } else { format!("Practice {} words", m.due) }, INK, WHITE, Some(Act::Practice)) }
        else { s.pill(b, if m.saved == 0 { "Save a word to practice" } else { "All caught up today" }, 0xF0F0F0, GREY, None) }
        y += 60.0;
    } else {
        y += 16.0;
        y += s.text(x + 24.0, y, w - 48.0, "Sanzhi reads the words under your cursor, so macOS asks for Screen Recording. The picture stays on this Mac and is never saved.", text(14.0, 0x444444)) + 16.0;
        s.pill(rect(x + 16.0, y, w - 32.0, 48.0), "Allow screen reading", INK, WHITE, Some(Act::Allow));
        y += 60.0;
    }
    s.text(x + 24.0, y, 220.0, HINT, text(12.0, GREY));
    let q = rect(x + w - 24.0 - 40.0, y - 8.0, 48.0, 34.0);
    s.text(q.origin.x, y, 40.0, "Quit", { let mut t = text(12.0, INK).bold(); t.center = true; t });
    s.buttons.push((q, Act::Quit));
    y += 32.0;
    if let Item::Fill { r, .. } = &mut s.items[0] { *r = rect(x, top, w, y - top) }
    s.size.height = y + EDGE;
    s
}

pub enum Card<'a> { Ask(&'a Saved), Answer(&'a Saved), Done(usize) }

/// Practice with Cotton. `at` counts from 1.
pub fn practice(c: Card, at: usize, total: usize) -> Scene {
    let (w, h) = (372.0, 540.0);
    let mut s = Scene::new(w, h);
    s.fill(rect(0.0, 0.0, w, h), 0.0, PAGE);
    let top = 152.0;
    s.items.push(Item::Pic { png: COTTON, r: rect((w - 236.0) / 2.0, top - 112.0, 236.0, 236.0), clip: rect(0.0, 0.0, w, top + 2.0), radius: 0.0 });
    s.card(rect(24.0, top, w - 48.0, 338.0), 28.0);
    let (x, iw) = (44.0, w - 88.0);
    let button = rect(x, top + 266.0, iw, 52.0);
    match c {
        Card::Done(n) => {
            s.text(x, top + 92.0, iw, "Good job!", { let mut t = text(34.0, INK).bold().center(); t.line = 44.0; t });
            let msg = if n == 1 { "1 word practiced. It comes back when it is time to see it again.".to_string() } else { format!("{n} words practiced. Each one comes back when it is time to see it again.") };
            s.text(x + 10.0, top + 142.0, iw - 20.0, &msg, text(16.0, GREY).center());
            s.pill(button, "Close", INK, WHITE, Some(Act::Close));
        }
        Card::Ask(v) | Card::Answer(v) => {
            s.text(x, top + 20.0, iw, &format!("{at} of {total}"), text(14.0, GREY).center());
            s.fill(rect(x, top + 50.0, iw, 6.0), 3.0, 0xEDEDED);
            s.fill(rect(x, top + 50.0, (iw * at as f64 / total as f64).max(6.0), 6.0), 3.0, 0x4A90F0);
            let mut big = text(56.0, INK).bold().hanzi().center();
            while big.size > 24.0 && width(&v.text, big) > iw { big.size -= 4.0 }
            big.line = 70.0;
            if matches!(c, Card::Ask(_)) {
                s.text(x, top + 104.0, iw, &v.text, big);
                s.text(x, top + 178.0, iw, "Do you remember this one?", text(16.0, GREY).center());
                s.pill(button, "Show answer", INK, WHITE, Some(Act::Show));
            } else {
                s.text(x, top + 76.0, iw, &v.text, big);
                s.text(x, top + 148.0, iw, &v.pinyin, text(20.0, GREY).center());
                let m = if v.meaning.is_empty() { "Not in the dictionary" } else { &v.meaning };
                s.text(x, top + 180.0, iw, m, text(17.0, INK).center());
                s.round_button(w - 24.0 - 20.0 - 38.0, top + 68.0, 38.0, Icon::Speaker, 0xF3F3F3, INK, Act::Speak);
                let half = (iw - 8.0) / 2.0;
                s.pill(rect(x, button.origin.y, half, 52.0), "Again", 0xF3F3F3, INK, Some(Act::Again));
                s.pill(rect(x + half + 8.0, button.origin.y, half, 52.0), "Got it", INK, WHITE, Some(Act::GotIt));
            }
        }
    }
    s
}

pub fn highlight(w: f64, h: f64) -> Scene {
    let mut s = Scene::new(w, h);
    s.items.push(Item::Fill { r: rect(0.0, 0.0, w, h), radius: 5.0, color: 0xFFC800, alpha: 0.30, shadow: false });
    s
}

pub fn status_icon(d: f64) -> Scene { let mut s = Scene::new(d, d); s.king(0.0, 0.0, d); s }

/// App icon: the three dogs side by side.
#[cfg(feature = "try")]
pub fn app_icon(s: &mut Scene, [shiro, cotton, king]: [&'static [u8]; 3]) {
    let tile = rect(100.0, 100.0, 824.0, 824.0);
    s.fill(tile, 186.0, 0xFFE9A8);
    let dog = |s: &mut Scene, png, x: f64, y: f64, w: f64| s.items.push(Item::Pic { png, r: rect(x, y, w, w), clip: tile, radius: 186.0 });
    dog(s, cotton, 70.0, 330.0, 520.0);
    dog(s, king, 400.0, 270.0, 620.0);
    dog(s, shiro, 180.0, 470.0, 640.0);
}

/// Small note beside the cursor after the on/off key.
pub fn toast(on: bool) -> Scene {
    let label = if on { "Hover on" } else { "Hover off" };
    let st = text(14.0, INK).bold();
    let w = 34.0 + width(label, st) + 24.0;
    let mut s = Scene::new(w + EDGE * 2.0, 36.0 + EDGE * 2.0);
    s.card(rect(EDGE, EDGE, w, 36.0), 18.0);
    s.king(EDGE + 5.0, EDGE + 5.0, 26.0);
    s.items.push(Item::Text { r: rect(EDGE + 39.0, EDGE + 8.0, w - 44.0, 20.0), s: label.into(), style: st });
    s
}
