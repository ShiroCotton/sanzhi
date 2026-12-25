//! Reads the screen in threads of its own, so the card never waits.
//! One thread reads the word under the cursor. Another one reads the text around it ahead, with less priority.
//! Nobody is asked for a word that is known already: the app looks that up itself.

use crate::dict;
use crate::lines::{Line, Pixels, max_x, max_y, meet, min_x, min_y, rect, whole, word_under};
use crate::ocr::Eye;
use crate::page::{Known, Page, Req, trace};
use crate::scenes::Word;
use crate::screen::{self, CGPoint, CGRect, Hands, Screen};
use rten::ThreadPool;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Without a question for this long, the reader stops and its memory is free.
const IDLE: Duration = Duration::from_secs(600);
/// How often we look if the text under an open card is still there.
const WATCH: Duration = Duration::from_millis(100);

/// A word, its place and the place of its whole line.
pub struct Found { pub word: Word, pub at: CGRect, pub line: CGRect }
pub enum Say {
    /// The answer to request number `seq`: the word there, compared with the screen just now.
    Word(u32, Found),
    Nothing(u32),
    /// More was read.
    More,
    /// The text under the open card is gone.
    Moved,
}
enum Job { Read(Req), Watch(Option<Req>) }

pub struct Reader { known: Arc<Mutex<Known>>, jobs: Sender<Job>, pub said: Receiver<Say> }

/// The word under a point, from memory only.
fn word(k: &Known, p: CGPoint) -> Option<Found> {
    let (l, r, at) = k.word(p)?;
    let w = dict::describe(&l.chars, r);
    let parts = w.parts.iter().map(|(c, m)| (c.to_string(), m.to_string())).collect();
    Some(Found { word: Word { text: w.text, pinyin: w.pinyin, meaning: w.meaning, parts }, at, line: l.rect })
}

/// Threads for the text reader. `quiet` ones only use time that nobody else needs.
fn threads(n: usize, quiet: bool) -> Arc<ThreadPool> {
    let p = Arc::new(ThreadPool::with_num_threads(n));
    if quiet { p.run(|| rayon::broadcast(|_| low_priority())); }
    p
}
fn low_priority() {
    #[cfg(windows)]
    unsafe { use windows::Win32::System::Threading::*; let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
}

impl Reader {
    /// `bell` is rung after every answer.
    pub fn start(bell: impl Fn() + Send + Sync + 'static) -> Reader {
        let (known, (jobs, todo), (tell, said)) = (Arc::new(Mutex::new(Known::default())), channel(), channel());
        let (k, bell) = (known.clone(), Arc::new(bell));
        let say = move |s: Say| { let _ = tell.send(s); bell() };
        let _ = std::thread::Builder::new().name("read".into()).spawn(move || if let Err(e) = serve(&todo, k, say) { trace(|| format!("reader stopped: {e}")) });
        Reader { known, jobs, said }
    }
    /// False when the reader has stopped.
    pub fn ask(&self, q: Req) -> bool {
        // To compare a known word with the screen costs nothing, so reading ahead can go on.
        if q.kind != 'C' { screen::stop() }
        self.jobs.send(Job::Read(q)).is_ok()
    }
    /// Looks after the text at `q.p` until it is told to stop.
    pub fn watch(&self, q: Option<Req>) { let _ = self.jobs.send(Job::Watch(q)); }
    fn known(&self) -> MutexGuard<'_, Known> { self.known.lock().unwrap_or_else(|e| e.into_inner()) }
    /// The page is moving: known places are wrong until the next question.
    pub fn moved(&self) { self.known().moves += 1 }
    pub fn word(&self, p: CGPoint) -> Option<Found> { word(&self.known(), p) }
}

/// The place to read ahead around, once the word under the cursor is answered.
#[derive(Default)]
struct Next { around: Mutex<(Option<Req>, bool)>, bell: Condvar }
/// Tells the second thread to stop, also when the first one stops because of an error.
struct Stop(Arc<Next>);
impl Drop for Stop { fn drop(&mut self) { if let Ok(mut a) = self.0.around.lock() { a.1 = true } self.0.bell.notify_all(); screen::stop() } }

fn work(scr: &mut Screen, page: &mut Page, q: &Req, say: &impl Fn(Say)) -> Result<Option<Found>, String> {
    if !page.enter(q) { return Ok(None) }
    // Known words can be shown again now, before anything new is read.
    if page.refresh(scr, q)? { say(Say::More) }
    page.look(scr, q, q.kind == 'H')?;
    Ok(if q.kind == 'P' { None } else { word(&page.lock(), q.p) })
}

fn serve(todo: &Receiver<Job>, known: Arc<Mutex<Known>>, say: impl Fn(Say) + Clone + Send + 'static) -> Result<(), String> {
    let t = Instant::now();
    let eye = Arc::new(Eye::new()?);
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let hands = Arc::new(Hands { eye: eye.clone(), pool: threads((cores / 2).clamp(1, 4), false) });
    let mut scr = Screen::new(hands, known.clone());
    let next = Arc::new(Next::default());
    let _stop = Stop(next.clone());
    let (n, k, s) = (next.clone(), known.clone(), say.clone());
    let _ = std::thread::Builder::new().name("ahead".into()).spawn(move || {
        low_priority();
        // The dictionary comes from the disk the first time. Do that before the first word.
        let hello: Vec<char> = "你好".chars().collect();
        if let Some(r) = dict::word_at(&hello, 0) { dict::describe(&hello, r); }
        let hands = Arc::new(Hands { eye, pool: threads((cores / 4).clamp(1, 2), true) });
        read_ahead(&n, &mut Screen::new(hands, k.clone()), Page { known: k, check_at: None }, s)
    });
    trace(|| format!("reader ready after {} ms, {cores} cores", t.elapsed().as_millis()));
    let mut page = Page { known, check_at: None };
    let mut last: Option<Req> = None;
    let mut guard: Option<Guard> = None;
    loop {
        let due = [page.check_at, guard.as_ref().map(|g| g.due)].into_iter().flatten().min().map(|t| t.saturating_duration_since(Instant::now()));
        let mut read = None;
        let mut take = |j: Job| match j { Job::Read(q) => read = Some(q), Job::Watch(q) => guard = q.and_then(|q| Guard::new(&page, q)) };
        match todo.recv_timeout(due.unwrap_or(IDLE)) {
            Ok(j) => take(j),
            Err(RecvTimeoutError::Timeout) if due.is_some() => {}
            Err(_) => return Ok(()),
        }
        // Only the newest question counts.
        while let Ok(j) = todo.try_recv() { take(j) }
        if let Some(q) = read {
            scr.unit = q.unit;
            let t = Instant::now();
            let found = work(&mut scr, &mut page, &q, &say);
            trace(|| format!("{} {} took {} ms: {}", q.kind, q.seq, t.elapsed().as_millis(), match &found { Ok(Some(_)) => "word", Ok(None) => "nothing", Err(e) => e }));
            say(match found { Ok(Some(f)) => Say::Word(q.seq, f), _ => Say::Nothing(q.seq) });
            say(Say::More);
            last = Some(q);
        } else if page.check_at.is_some_and(|t| t <= Instant::now()) {
            if last.as_ref().is_some_and(|q| page.check(&mut scr, q) == Ok(true)) { say(Say::More) }
        }
        if let Some(g) = &mut guard && g.due <= Instant::now() && g.gone(&scr) { guard = None; say(Say::Moved) }
        screen::WANTED.store(false, Relaxed);
        if read.is_some() && let Ok(mut a) = next.around.lock() { a.0 = last; next.bell.notify_one() }
    }
}

fn read_ahead(next: &Next, scr: &mut Screen, mut page: Page, say: impl Fn(Say)) {
    loop {
        let Ok(mut around) = next.around.lock() else { return };
        while !around.1 && around.0.is_none() { around = match next.bell.wait(around) { Ok(a) => a, Err(_) => return } }
        if around.1 { return }
        let q = around.0.unwrap();
        drop(around);
        scr.unit = q.unit;
        // Everything that `ahead` can ask for: three steps up and down, one step to the left and the right.
        let (w, h) = ((780.0 * q.unit).ceil(), (420.0 * q.unit).ceil());
        scr.all = Some(meet(whole(&rect(q.p.x - w, q.p.y - h, q.p.x + w, q.p.y + h)), q.display));
        if page.ahead(scr, &q) { say(Say::More); continue }
        // Something more important came in: go on after it. Or all is read.
        if screen::WANTED.load(Relaxed) { std::thread::sleep(Duration::from_millis(3)); continue }
        scr.forget();
        if let Ok(mut a) = next.around.lock() && a.0.is_some_and(|a| a.seq == q.seq) { a.0 = None }
    }
}

/// Looks after the text under an open card. A page can move without the mouse wheel: with a touchpad, with the keyboard, or by itself.
struct Guard { word: String, at: CGRect, p: CGPoint, line: Line, display: CGRect, due: Instant, first: Option<Vec<u8>>, lost: u32 }
impl Guard {
    fn new(page: &Page, q: Req) -> Option<Self> {
        let k = page.lock();
        let (l, r, at) = k.word(q.p)?;
        let line = Line { chars: vec![], rect: l.rect, boxes: vec![], print: l.print.clone(), unit: l.unit };
        // The card needs a moment to come up. After that it stands still, so it may be in these pictures.
        Some(Guard { word: l.chars[r].iter().collect(), at, p: q.p, line, display: q.display, due: Instant::now() + WATCH / 2, first: None, lost: 0 })
    }
    fn gone(&mut self, scr: &Screen) -> bool {
        self.due = Instant::now() + WATCH;
        let (r, u) = (whole(&self.line.rect), self.line.unit);
        let strip = meet(rect(min_x(&r), min_y(&r) - (80.0 * u).round(), max_x(&r), max_y(&r) + (80.0 * u).round()), self.display);
        let Some((_, px)) = seen(scr, strip) else { return false };
        let now = px.print(r, strip);
        let Some(first) = &self.first else { self.first = Some(now); return false };
        // A blinking text cursor is only a few blocks.
        let other = first.len() != now.len() || first.iter().zip(&now).filter(|(a, b)| a.abs_diff(**b) >= 24).count() >= (now.len() / 8).max(4);
        if !other { self.lost = 0; return false }
        if px.moved(&self.line, strip).is_some_and(|d| d != 0.0) { return true }
        // What is behind the text moves, as in a video. Then the text itself tells.
        let (d, m) = (170.0 * u, self.at.size.height);
        let near = meet(whole(&rect((self.p.x - d).min(min_x(&self.at) - m), min_y(&r) - 10.0 * u, (self.p.x + d).max(max_x(&self.at) + m), max_y(&r) + 10.0 * u)), self.display);
        let still = seen(scr, near).and_then(|(img, _)| screen::lines(&img, near, false).ok()).is_some_and(|(l, _)| word_under(&l, self.p).is_some_and(|(l, r, _)| l.chars[r].iter().copied().eq(self.word.chars())));
        trace(|| format!("the text under the card changed, the word is {}", if still { "still there" } else { "lost" }));
        if still { (self.first, self.lost) = (Some(now), 0) } else { self.lost += 1 }
        self.lost > 1
    }
}
fn seen(scr: &Screen, area: CGRect) -> Option<(screen::Image, Pixels)> { let i = scr.as_seen(area).ok()?; let px = Pixels::of(&i)?; Some((i, px)) }

/// The whole way on a made-up screen: read a word, find it back after a scroll, and see that it went away.
#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::screen::system::MADE_UP;

    /// Words on test/page.png: left side, right side, middle of the line.
    const WORDS: [(&str, f64, f64, f64); 17] = [
        ("公园", 116.0, 144.0, 28.0), ("散步", 158.0, 186.0, 28.0), ("天气", 71.0, 97.0, 71.0), ("吃饭", 214.0, 240.0, 71.0), ("昨天", 48.0, 80.0, 116.0), ("起床", 256.0, 288.0, 116.0),
        ("牛肉面", 142.0, 208.0, 170.0), ("好吃", 230.0, 274.0, 170.0), ("准备", 176.0, 200.0, 220.5), ("材料", 212.0, 236.0, 220.5), ("學習", 144.0, 172.0, 264.0), ("時間", 228.0, 256.0, 264.0),
        ("文件", 152.3, 180.3, 310.0), ("下载", 262.9, 290.9, 310.0), ("忘记", 560.0, 588.0, 354.0), ("周末", 32.0, 62.0, 434.5), ("爬山", 107.0, 137.0, 434.5),
    ];
    const AT: (usize, usize) = (300, 200);

    /// Draws a white screen. `from` tells which pixel of the page is at each place.
    fn draw(w: usize, h: usize, from: impl Fn(usize, usize) -> Option<(usize, usize)>) {
        let mut d = png::Decoder::new(std::io::Cursor::new(include_bytes!("../test/page.png")));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().unwrap();
        let mut px = vec![0; r.output_buffer_size().unwrap()];
        let i = r.next_frame(&mut px).unwrap();
        let (pw, ph) = (i.width as usize, i.height as usize);
        let mut s = vec![255u8; w * h * 4];
        for y in 0..h { for x in 0..w {
            let Some((a, b)) = from(x, y).filter(|p| p.0 < pw && p.1 < ph) else { continue };
            let (c, to) = ((b * pw + a) * 4, (y * w + x) * 4);
            (s[to], s[to + 1], s[to + 2]) = (px[c + 2], px[c + 1], px[c]);
        } }
        *MADE_UP.lock().unwrap() = (w, s);
    }

    /// The page on a white screen of 1600 by 1000 points, moved up by `up`, with a black bar at `bar`.
    fn show(u: usize, up: usize, bar: Option<(usize, usize)>) {
        draw(1600 * u, 1000 * u, |x, y| Some(((x / u).checked_sub(AT.0)?, (y / u + up).checked_sub(AT.1)?)));
        let Some((bx, by)) = bar else { return };
        let mut m = MADE_UP.lock().unwrap();
        for y in by * u..(by + 18) * u { for x in bx * u..(bx + 2) * u { let i = (y * m.0 + x) * 4; m.1[i..i + 3].fill(0) } }
    }

    fn all(u: usize) {
        let k = u as f64;
        // Up is more.
        let at = |x: f64, y: f64| CGPoint::new((x + AT.0 as f64) * k, -(y + AT.1 as f64) * k);
        let q = |kind, seq, p| Req { kind, seq, p, display: rect(0.0, -1000.0 * k, 1600.0 * k, 0.0), id: 0, main: 0.0, hide: 0, unit: k };
        show(u, 0, None);
        let r = Reader::start(|| {});
        let answer = |n: u32| loop {
            match r.said.recv_timeout(Duration::from_secs(20)).expect("an answer") { Say::Word(s, f) if s == n => return Some(f), Say::Nothing(s) if s == n => return None, _ => {} }
        };
        // Nothing is known, then the word is read.
        assert!(r.word(at(130.0, 28.0)).is_none());
        for (n, &(w, x0, x1, y)) in WORDS.iter().enumerate() {
            let (p, t) = (at((x0 + x1) / 2.0, y), Instant::now());
            r.ask(q('G', n as u32, p));
            let f = answer(n as u32).unwrap_or_else(|| panic!("{w} was not found"));
            println!("{w}: {} ms", t.elapsed().as_millis());
            assert_eq!(f.word.text, w);
            let (a, b) = (at(x0, y).x, at(x1, y).x);
            assert!((min_x(&f.at) - a).abs() < 3.0 * k && (max_x(&f.at) - b).abs() < 3.0 * k, "{w} is at {a} to {b}, not at {:?}", f.at);
            assert!((min_y(&f.at) + max_y(&f.at) - 2.0 * p.y).abs() < 5.0 * k, "{w} is at {}, not at {:?}", p.y, f.at);
        }
        r.ask(q('G', 100, at(600.0, 120.0)));
        assert!(answer(100).is_none(), "there is no word on empty paper");

        // The page moves 57 points up. The words are found back without reading them again.
        r.moved();
        assert!(r.word(at(130.0, 28.0)).is_none());
        show(u, 57, None);
        r.ask(q('P', 101, at(130.0, 220.0)));
        assert!(answer(101).is_none());
        for (w, x0, x1, y) in &WORDS[4..14] { assert_eq!(r.word(at((x0 + x1) / 2.0, y - 57.0)).map(|f| f.word.text).as_deref(), Some(*w)) }

        // A blinking text cursor next to the word changes nothing, another scroll does.
        let p = at(130.0, 113.0);
        r.ask(q('G', 102, at(175.0, 113.0)));
        assert_eq!(answer(102).unwrap().word.text, "牛肉面");
        r.watch(Some(q('C', 0, at(175.0, 113.0))));
        let gone = |ms| { let t = Instant::now(); while let Ok(s) = r.said.recv_timeout(Duration::from_millis(ms).saturating_sub(t.elapsed())) { if matches!(s, Say::Moved) { return true } } false };
        assert!(!gone(400));
        show(u, 57, Some((AT.0 + 209, AT.1 + 104)));
        assert!(!gone(400), "a text cursor is not a scroll");
        show(u, 80, None);
        assert!(gone(600), "the text moved away");
        assert!(r.word(p).is_some(), "the reader tells it, the app decides");
    }

    /// One made-up screen, so one test at a time.
    static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_word_is_read_where_it_is() { let _one = ONE.lock(); all(1); all(2) }

    /// The word at a place on a screen of 1600 by 1000 points, down from the top.
    fn word_at(r: &Reader, kind: char, x: f64, y: f64) -> Option<String> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1000);
        let seq = N.fetch_add(1, Relaxed);
        r.ask(Req { kind, seq, p: CGPoint::new(x, -y), display: rect(0.0, -1000.0, 1600.0, 0.0), id: 0, main: 0.0, hide: 0, unit: 1.0 });
        loop { match r.said.recv_timeout(Duration::from_secs(20)).expect("an answer") { Say::Word(s, f) if s == seq => return Some(f.word.text), Say::Nothing(s) if s == seq => return None, _ => {} } }
    }

    #[test]
    fn a_shop_sign_is_read() {
        let _one = ONE.lock();
        // 牛肉面很好吃 with letters of 44, 88 and 132 points. The cursor is high, in the middle and low on the first letter.
        for z in [2, 4, 6] {
            draw(1600, 1000, |x, y| Some((x.checked_sub(200)? / z + 138, y.checked_sub(300)? / z + 156)).filter(|p| p.1 < 184));
            for (n, dy) in [0.0, -7.0, 7.0].into_iter().enumerate() {
                let r = Reader::start(|| {});
                let (x, y) = (200.0 + (150.0 - 138.0) * z as f64, 300.0 + (170.0 - 156.0 + dy) * z as f64);
                let t = Instant::now();
                let mut w = word_at(&r, 'H', x, y);
                // The answer can also come a moment later, with what is read ahead. A busy computer needs more time for that.
                let end = Instant::now() + Duration::from_secs(15);
                while w.is_none() && Instant::now() < end { std::thread::sleep(Duration::from_millis(1)); w = r.word(CGPoint::new(x, -y)).map(|f| f.word.text) }
                assert_eq!(w.as_deref(), Some("牛肉面"), "letters of {} points, place {n}", 22 * z);
                println!("letters of {} points: {} ms", 22 * z, t.elapsed().as_millis());
            }
        }
    }

    #[test]
    fn a_new_line_in_a_video_is_read() {
        let _one = ONE.lock();
        draw(1600, 1000, |_, _| None);
        let r = Reader::start(|| {});
        let (x, y) = (130.0 + AT.0 as f64, 28.0 + AT.1 as f64);
        assert_eq!(word_at(&r, 'H', x, y), None);
        // Nothing tells the app that the picture is another one now.
        show(1, 0, None);
        assert_eq!(word_at(&r, 'H', x + 3.0, y).as_deref(), Some("公园"));
    }

    #[test]
    fn a_scroll_there_and_back_leaves_no_holes() {
        let _one = ONE.lock();
        // The lines of the page close together, from the top of the screen.
        let lines = |up: usize| draw(1600, 1000, |x, y| Some((x.checked_sub(AT.0)?, [28, 71, 116, 170, 220, 264, 310, 354, 434].get((y + up) / 32)? - 16 + (y + up) % 32)));
        lines(0);
        let r = Reader::start(|| {});
        // Between two lines, so both are in one small picture.
        word_at(&r, 'G', 450.0, 64.0);
        assert_eq!(word_at(&r, 'H', 384.0, 48.0).as_deref(), Some("天气"));
        for up in [45, 0] {
            r.moved();
            lines(up);
            word_at(&r, 'P', 450.0, 64.0);
        }
        // The upper line had left the screen.
        assert_eq!(word_at(&r, 'H', 384.0, 48.0).as_deref(), Some("天气"));
        assert_eq!(word_at(&r, 'H', 364.0, 80.0).as_deref(), Some("昨天"));
    }

    /// Scrolls up and down like a person, with a list at the left that stays where it is.
    /// The memory may forget a word, but it must never say that a place is empty when a word is there.
    #[test]
    fn a_scroll_never_hides_a_word() {
        let _one = ONE.lock();
        const LINES: [usize; 9] = [28, 71, 116, 170, 220, 264, 310, 354, 434];
        // A window of 1000 by 520 points: a list of 110 points wide, then text with a line every 38 points.
        let line = |y: usize| Some(LINES[y / 38 % 9] - 16 + y % 38).filter(|_| y % 38 < 32);
        let page = |up: usize| draw(1000, 520, |x, y| if x < 110 { Some((x.checked_sub(10)? + 48, line(y + 20)?)) } else { Some((x.checked_sub(140)?, line(y + up)?)) });
        // Words that are read well, on lines with one word or more: line, left, right.
        let words = [(0, 116.0, 144.0), (1, 71.0, 97.0), (1, 214.0, 240.0), (2, 256.0, 288.0), (3, 230.0, 274.0), (4, 176.0, 200.0), (5, 144.0, 172.0), (6, 152.3, 180.3), (8, 107.0, 137.0)];
        let there = |up: usize| (0..40usize).flat_map(move |k| words.into_iter().filter(move |w| w.0 == k % 9).map(move |(_, a, b)| ((a + b) / 2.0 + 140.0, (k * 38 + 16) as f64 - up as f64))).filter(|p| p.1 > 14.0 && p.1 < 506.0);
        page(0);
        let r = Reader::start(|| {});
        let ask = |kind, x: f64, y: f64| {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5000);
            let seq = N.fetch_add(1, Relaxed);
            r.ask(Req { kind, seq, p: CGPoint::new(x, -y), display: rect(0.0, -520.0, 1000.0, 0.0), id: 0, main: 0.0, hide: 0, unit: 1.0 });
            loop { match r.said.recv_timeout(Duration::from_secs(20)).expect("an answer") { Say::Word(s, _) | Say::Nothing(s) if s == seq => return, _ => {} } }
        };
        let (mut hidden, mut known, mut all, mut dice) = (vec![], 0, 0, 5u32);
        for (n, up) in [0, 57, 187, 340, 250, 120, 0, 95, 300, 211, 30, 41, 77, 400, 391, 260, 100, 20, 0].into_iter().enumerate() {
            r.moved();
            page(up);
            ask('P', 800.0, 480.0);
            for _ in 0..3 {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let all: Vec<_> = there(up).collect();
                let p = all[(dice >> 8) as usize % all.len()];
                ask(if dice >> 30 & 1 == 0 { 'G' } else { 'H' }, p.0, p.1);
                std::thread::sleep(Duration::from_millis((dice >> 24) as u64 % 60));
            }
            for (x, y) in there(up) {
                let (k, p) = (r.known(), CGPoint::new(x, -y));
                all += 1;
                if k.word(p).is_some() { known += 1 } else if k.empty(p) { hidden.push((n, up, x as i32, y as i32)) }
            }
        }
        println!("{known} of {all} words known, {} hidden: {hidden:?}", hidden.len());
        assert!(hidden.is_empty());
    }
}
