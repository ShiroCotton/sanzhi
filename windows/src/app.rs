//! What Sanzhi does: listens to one key and the mouse, and shows the cards.
//! ui.rs draws, reader.rs reads the screen. Places are in points, and up is more, as on the Mac.

use crate::keys::{self, Key, Tap};
use crate::page::Req;
use crate::reader::{Found, Reader, Say};
use crate::scenes::{self, *};
use crate::store::Store;
use crate::ui::*;
use crate::voice::Voice;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::*};
use windows::Win32::UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, Input::*, Shell::*, WindowsAndMessaging::*};
use windows::core::{PCWSTR, w};

/// Slower than this (points per millisecond) counts as pointing at a word: it opens while the cursor still moves.
const SLOW: f64 = 0.6;
/// A fast cursor opens a word after it has been still this long.
const REST: Duration = Duration::from_millis(16);
/// The same, while the cursor may be on its way to the open card.
const REST_AWAY: Duration = Duration::from_millis(60);
/// The cursor rests on a place where nothing was found: look one more time.
const REST_SURE: Duration = Duration::from_millis(100);
/// A line that was compared with the screen this short ago is still there.
const FRESH: Duration = Duration::from_millis(400);

/// Messages to ourselves.
const HEARD: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const OPEN: u32 = WM_APP + 3;
const SHUT: u32 = WM_APP + 4;

struct Hit { word: Word, at: Rect, line: Rect }
struct Pop { word: Word, at: Rect, line: Rect, card: Rect, above: bool, shown: Instant, alive: Instant, counted: bool }
struct Practice { h: HWND, queue: Vec<String>, total: usize, open: bool, buttons: Vec<(Rect, Act)> }

struct App {
    main: HWND,
    store: Store,
    on: bool,
    /// Last mouse move: when, where, how fast.
    moved: Instant,
    last: Point,
    speed: f64,
    /// Where it rested before it started to move.
    from: Point,
    /// The mouse moved since the last scroll or click. Without a move nothing opens.
    stirred: bool,
    scrolled: Option<Instant>,
    /// The word under the cursor, as the reader remembers it.
    hit: Option<Hit>,
    /// The line that was compared with the screen last.
    fine: Option<(Rect, Instant)>,
    /// Where we last asked to read the screen, and whether the cursor was at rest.
    asked: Option<(Point, bool)>,
    /// The question that the reader works on: number, kind, since when, and where the cursor was.
    waiting: Option<(u32, char, Instant, Point)>,
    seq: u32,
    reader: Option<Reader>,
    /// The card and the yellow mark. They stay ready while hover is on.
    card: Option<(Panel, Panel)>,
    pop: Option<Pop>,
    toast: Option<Panel>,
    menu: Option<Panel>,
    shut: Instant,
    practice: Option<Practice>,
    key: Key,
    key_name: String,
    tap: Tap,
    recording: bool,
    note: &'static str,
    /// What we listen to now: the mouse, the keyboard.
    ears: (bool, bool),
    voice: Option<Voice>,
}

/// The monitor under the cursor, in pixels, and how many pixels one point has there.
#[derive(Clone, Copy)]
struct Monitor { id: isize, u: f64, all: Rect, free: Rect }
fn up(r: RECT) -> Rect { rect(r.left as f64, -r.bottom as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64) }
impl Monitor {
    fn at(p: POINT) -> Self {
        unsafe {
            let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            Monitor { id: m.0 as isize, u: x as f64 / 96.0, all: up(i.rcMonitor), free: up(i.rcWork) }
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static SCREEN: Cell<Option<Monitor>> = const { Cell::new(None) };
    static DUE: Cell<[Option<Instant>; 5]> = const { Cell::new([None; 5]) };
}
/// Short access to the state. Windows can call us back in the middle of something: then this gives None.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

fn cursor() -> POINT {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}
fn monitor() -> Monitor { SCREEN.get().unwrap_or_else(|| { let m = Monitor::at(cursor()); SCREEN.set(Some(m)); m }) }
/// Where the cursor is, in points.
fn mouse() -> Point { let (p, u) = (cursor(), monitor().u); Point::new(p.x as f64 / u, -p.y as f64 / u) }
fn times(r: Rect, k: f64) -> Rect { rect(r.origin.x * k, r.origin.y * k, r.size.width * k, r.size.height * k) }
fn far(a: Point, b: Point) -> bool { (a.x - b.x).hypot(a.y - b.y) >= 2.0 }
fn middle(r: Rect) -> Point { Point::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0) }
fn grow(r: Rect, d: f64) -> Rect { rect(r.origin.x - d, r.origin.y - d, r.size.width + d * 2.0, r.size.height + d * 2.0) }
fn join(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.origin.x.min(b.origin.x), a.origin.y.min(b.origin.y));
    rect(x, y, (a.origin.x + a.size.width).max(b.origin.x + b.size.width) - x, (a.origin.y + a.size.height).max(b.origin.y + b.size.height) - y)
}

// Timers

#[derive(Clone, Copy)]
enum Job { Tick, Watch, Toast, Rest, Tidy }
fn after(j: Job, ms: u64) { let mut d = DUE.get(); d[j as usize] = Some(Instant::now() + Duration::from_millis(ms)); DUE.set(d) }
fn cancel(j: Job) { let mut d = DUE.get(); d[j as usize] = None; DUE.set(d) }
fn start_timer() { if DUE.get()[Job::Tick as usize].is_none() { after(Job::Tick, 12) } }
/// Does what is due, and tells how long it takes until the next thing.
fn due() -> Option<Duration> {
    for j in [Job::Watch, Job::Tick, Job::Toast, Job::Rest, Job::Tidy] {
        if !DUE.get()[j as usize].is_some_and(|t| t <= Instant::now()) { continue }
        cancel(j);
        match j {
            Job::Tick => { after(j, 12); tick() }
            Job::Watch => { after(j, 16); watch() }
            Job::Toast => { with(|a| a.toast.take()); }
            Job::Rest => { with(|a| if !a.on { a.reader = None }); after(Job::Tidy, 400) }
            Job::Tidy => tidy(),
        }
    }
    DUE.get().into_iter().flatten().min().map(|t| t.saturating_duration_since(Instant::now()))
}
/// Handles messages and timers until the user quits.
fn run() {
    thread_local! { static CLOCK: HANDLE = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0)).unwrap_or_default() }; }
    let clock = CLOCK.with(|c| *c);
    loop {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            if m.message == WM_QUIT { return }
            unsafe { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            due();
        }
        unsafe {
            match due() {
                Some(d) => {
                    let _ = SetWaitableTimer(clock, &-((d.as_nanos() / 100).max(1) as i64), 0, None, None, false);
                    MsgWaitForMultipleObjectsEx(Some(&[clock]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                None => { MsgWaitForMultipleObjectsEx(None, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
            }
        }
    }
}

/// Gives back the memory that closed panels and the reader used.
fn tidy() {
    if with(|a| !a.on && a.menu.is_none() && a.practice.is_none() && a.toast.is_none() && a.reader.is_none()) != Some(true) { return }
    forget();
    unsafe { let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); }
}

// The reader

fn ask(a: &mut App, q: Req) {
    if a.reader.as_ref().is_some_and(|r| r.ask(q)) { return }
    // It was never started, or it stopped because nobody asked for a long time.
    let main = a.main.0 as isize;
    let r = Reader::start(move || { let _ = unsafe { PostMessageW(Some(HWND(main as _)), HEARD, WPARAM(0), LPARAM(0)) }; });
    r.ask(q);
    a.reader = Some(r);
}
fn request(kind: char, seq: u32, p: Point) -> Req {
    let m = monitor();
    Req { kind, seq, p: Point::new(p.x * m.u, p.y * m.u), display: m.all, id: 0, main: 0.0, hide: 0, unit: m.u }
}
/// G reads here, H as well but the cursor rests, C compares a known word with the screen, P only looks where the page is now.
fn read_screen(kind: char, p: Point) {
    with(|a| {
        a.seq = a.seq.wrapping_add(1);
        a.waiting = (kind != 'P').then(|| (a.seq, kind, Instant::now(), mouse()));
        let q = request(kind, a.seq, p);
        ask(a, q);
    });
}

fn hit(f: Found) -> Hit { let k = 1.0 / monitor().u; Hit { word: f.word, at: times(f.at, k), line: times(f.line, k) } }

/// The reader has something to say.
fn heard() {
    while let Some(s) = with(|a| a.reader.as_ref().and_then(|r| r.said.try_recv().ok())).flatten() {
        // Only the answer to the newest question counts.
        let asked = |n: u32| with(|a| a.waiting.take_if(|w| w.0 == n)).flatten();
        let ready = || with(|a| a.on && a.stirred && a.scrolled.is_none()) == Some(true);
        match s {
            Say::Word(n, f) => {
                let Some((_, kind, ..)) = asked(n) else { continue };
                let h = hit(f);
                with(|a| a.fine = Some((h.line, Instant::now())));
                if !ready() { continue }
                // The cursor may have left while we were reading.
                if kind != 'C' && inside(grow(h.at, 4.0), mouse()) { with(|a| a.hit = None); show_popup(h) } else { track() }
            }
            Say::Nothing(n) => if let Some((.., p)) = asked(n) {
                with(|a| (a.hit, a.fine) = (None, None));
                // That was about the place where the cursor was. It can be on a known word by now.
                if ready() && far(p, mouse()) { track() }
            }
            // Maybe the word under a waiting cursor is known now.
            Say::More => if ready() && with(|a| a.pop.is_none() && a.hit.is_none()) == Some(true) { track() },
            Say::Moved => page_moved(),
        }
    }
}

// The mouse

fn over_own_window() -> bool {
    let p = mouse();
    if with(|a| a.pop.as_ref().is_some_and(|o| inside(o.card, p))) == Some(true) { return true }
    let card = with(|a| a.card.as_ref().map(|c| c.0.h)).flatten();
    unsafe {
        let w = GetAncestor(WindowFromPoint(cursor()), GA_ROOT);
        let mut id = 0;
        GetWindowThreadProcessId(w, Some(&mut id));
        // Around the white card its window is empty, and there is text to read under it.
        id == GetCurrentProcessId() && Some(w) != card
    }
}

/// The card takes the mouse only while the cursor is on its white part. Around it, the program below gets the mouse as usual.
fn reach() {
    let p = mouse();
    with(|a| if let (Some(o), Some(c)) = (&a.pop, &mut a.card) { c.0.let_through(!inside(o.card, p)) });
}

fn mouse_moved() {
    let c = cursor();
    let id = unsafe { MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST) }.0 as isize;
    if SCREEN.get().is_none_or(|m| m.id != id) {
        // Another monitor can have another scale, and then all places are different.
        hide_popup();
        SCREEN.set(Some(Monitor::at(c)));
        let p = mouse();
        with(|a| (a.hit, a.fine, a.asked, a.last) = (None, None, None, p));
    }
    let p = mouse();
    reach();
    with(|a| {
        let ms = (a.moved.elapsed().as_secs_f64() * 1000.0).max(1.0);
        let v = (p.x - a.last.x).hypot(p.y - a.last.y) / ms;
        a.speed = if ms > RESTED { v } else { a.speed * 0.4 + v * 0.6 };
        if ms > RESTED { a.from = a.last }
        (a.moved, a.last, a.stirred) = (Instant::now(), p, true);
    });
    track();
    start_timer();
}
/// The cursor is not where it was. Windows does not tell us about every move.
fn strayed() -> bool { let p = mouse(); with(|a| (a.last.x - p.x).abs() > 0.4 || (a.last.y - p.y).abs() > 0.4) == Some(true) }

/// Scrolled, or another program came to the front: known places are wrong until the page is still again.
fn page_moved() {
    if with(|a| a.on) != Some(true) { return }
    hide_popup();
    with(|a| {
        if a.scrolled.is_none() && let Some(r) = &a.reader { r.moved() }
        (a.hit, a.fine, a.asked, a.waiting, a.stirred, a.scrolled) = (None, None, None, None, false, Some(Instant::now()));
    });
    start_timer();
}

/// Looks up what is under the cursor.
fn track() {
    let (p, u) = (mouse(), monitor().u);
    let own = over_own_window();
    with(|a| a.hit = if own || a.scrolled.is_some() { None } else { a.reader.as_ref().and_then(|r| r.word(Point::new(p.x * u, p.y * u))).map(hit) });
    settle();
}

/// Opens the word under the cursor when the user is pointing at it.
fn settle() {
    let p = mouse();
    enum Do { Nothing, Show(Hit), Compare(Point) }
    let what = with(|a| {
        if !a.on || !a.stirred || a.scrolled.is_some() { return Do::Nothing }
        let Some(h) = &a.hit else { return Do::Nothing };
        if !inside(grow(h.at, 4.0), p) { return Do::Nothing }
        let still = a.moved.elapsed();
        if let Some(o) = &a.pop {
            if o.word.text == h.word.text && inside(grow(o.at, 4.0), p) { return Do::Nothing }
            // On the way to the card, only a cursor that stops there means another word.
            let away = (p.y - middle(o.at).y).abs() > o.at.size.height || to_card(o.above, a.from, p);
            if away && inside(join(o.card, o.at), p) && still < REST_AWAY { return Do::Nothing }
        }
        // A page can scroll without telling us, with a touchpad. So compare the line with the screen first.
        // That starts while the cursor slows down, so nobody waits for it.
        let line = grow(h.line, 4.0);
        let mid = middle(h.at);
        let sure = inside(line, mid) && (a.fine.is_some_and(|(l, t)| inside(grow(l, 4.0), mid) && t.elapsed() < FRESH) || a.pop.as_ref().is_some_and(|o| inside(grow(o.line, 4.0), mid)));
        if !sure {
            let busy = a.waiting.is_some_and(|w| w.2.elapsed() < Duration::from_millis(250));
            return if busy || (a.speed > SLOW * 2.5 && still < REST / 4) { Do::Nothing } else { Do::Compare(mid) };
        }
        if a.speed > SLOW && still < REST { return Do::Nothing }
        a.hit.take().map_or(Do::Nothing, Do::Show)
    });
    match what {
        Some(Do::Show(h)) => show_popup(h),
        Some(Do::Compare(mid)) => read_screen('C', mid),
        _ => {}
    }
}

/// Runs only while the mouse moves or the page scrolls, and a moment after.
fn tick() {
    if with(|a| a.on) != Some(true) { return cancel(Job::Tick) }
    if strayed() { return mouse_moved() }
    settle();
    let p = mouse();
    // Over our own panels, or with a button down, there is nothing to read.
    let not_now = over_own_window() || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
    enum Do { Nothing, Read(char), Stop }
    let what = with(|a| {
        if let Some(t) = a.scrolled {
            if t.elapsed() < Duration::from_millis(40) { return Do::Nothing }
            a.scrolled = None;
            return Do::Read('P');
        }
        let still = a.moved.elapsed();
        let known = a.hit.as_ref().is_some_and(|h| inside(grow(h.at, 4.0), p)) || a.pop.as_ref().is_some_and(|o| inside(grow(o.at, 3.0), p) || inside(join(o.card, o.at), p));
        let busy = a.waiting.is_some_and(|w| w.2.elapsed() < Duration::from_secs(1));
        if a.stirred && !known && !busy && !not_now && (a.speed <= SLOW || still > REST) {
            // Read at once, also while the cursor still moves. At rest, look again when a quick read found nothing.
            let sure = still > REST_SURE;
            let done = a.asked.is_some_and(|(q, was_sure)| !far(q, p) && (was_sure || !sure));
            if !done { a.asked = Some((p, sure)); return Do::Read(if sure { 'H' } else { 'G' }) }
        }
        // An answer that found nothing can still need the second look.
        if still > Duration::from_millis(if busy { 1500 } else { 200 }) { Do::Stop } else { Do::Nothing }
    });
    match what {
        Some(Do::Read(k)) => read_screen(k, p),
        Some(Do::Stop) => cancel(Job::Tick),
        _ => {}
    }
}

// The card

fn place(scene: &Scene, card: Rect, at: Rect, above: Option<bool>) -> (Point, Rect, bool) {
    let m = monitor();
    let v = times(m.free, 1.0 / m.u);
    let (w, h) = (card.size.width, card.size.height);
    let below_top = at.origin.y - HEAD + 2.0;
    let (word_top, screen_top) = (at.origin.y + at.size.height, v.origin.y + v.size.height);
    // Above the word, so the next line stays free to read. Below only when there is no room above.
    let fits_above = word_top + 8.0 + h + HEAD <= screen_top;
    let fits_below = below_top - h >= v.origin.y + 6.0;
    let above = if above == Some(false) { !fits_below } else { fits_above || !fits_below };
    let top = if above { (word_top + 8.0 + h).min(screen_top - 4.0) } else { below_top };
    let x = (at.origin.x - 24.0).clamp(v.origin.x + 6.0, (v.origin.x + v.size.width - w - 6.0).max(v.origin.x + 6.0));
    (Point::new(x - card.origin.x, top + card.origin.y - scene.size.height), rect(x, top - h, w, h), above)
}

fn show_popup(h: Hit) {
    if with(|a| a.pop.as_ref().is_some_and(|p| p.word.text == h.word.text && inside(p.at, middle(h.at)))) == Some(true) { return }
    let saved = with(|a| a.store.has(&h.word.text)).unwrap_or(false);
    let (scene, card) = popup(&h.word, saved, &Sentence::Off);
    let (origin, card, above) = place(&scene, card, h.at, None);
    let (m, u, now) = (grow(h.at, 1.5), monitor().u, Instant::now());
    if with(|a| a.card.is_none()) == Some(true) { prepare() }
    with(|a| {
        let Some((panel, mark)) = &mut a.card else { return };
        // For the next word the same two windows move, so nothing blinks.
        mark.put(highlight(m.size.width, m.size.height), m.origin, u);
        panel.put(scene, origin, u);
        // Something can change the page under the card. The reader keeps an eye on it.
        if let Some(r) = &a.reader { r.watch(Some(request('C', 0, middle(h.at)))) }
        a.pop = Some(Pop { word: h.word, at: h.at, line: h.line, card, above, shown: now, alive: now, counted: false });
    });
    reach();
    after(Job::Watch, 16);
}

/// Draws a card nobody sees, so fonts, Shiro and the windows are ready before the first word.
fn prepare() {
    let word = Word { text: "你好".into(), pinyin: "nǐhǎo".into(), meaning: "hello".into(), parts: vec![("你".into(), "you".into())] };
    to_png(&popup(&word, false, &Sentence::Off).0, monitor().u, 1.0);
    let made = Panel::new(true, false).zip(Panel::new(true, false));
    with(|a| if a.card.is_none() { a.card = made });
}

fn hide_popup() {
    with(|a| {
        if a.pop.take().is_none() { return }
        if let Some((panel, mark)) = &mut a.card { panel.let_through(true); panel.hide(); mark.hide() }
        if let Some(r) = &a.reader { r.watch(None) }
    });
    cancel(Job::Watch);
}

/// Runs only while a card is open.
fn watch() {
    reach();
    if strayed() { mouse_moved() }
    let p = mouse();
    let hide = with(|a| {
        let Some(pop) = &mut a.pop else { return false };
        if inside(grow(pop.card, 8.0), p) || inside(grow(pop.at, 4.0), p) { pop.alive = Instant::now() }
        if !pop.counted && pop.shown.elapsed() > Duration::from_millis(700) {
            pop.counted = true;
            a.store.seen(&pop.word.text, &pop.word.pinyin, &pop.word.meaning);
        }
        pop.alive.elapsed() > Duration::from_millis(if inside(join(pop.card, pop.at), p) { 700 } else { 150 })
    });
    // The cursor may rest on a word that was behind the card.
    if hide == Some(true) { hide_popup(); track(); start_timer() }
}

fn redraw_popup() {
    let Some((scene, card, at, above)) = with(|a| a.pop.as_ref().map(|p| { let (s, c) = popup(&p.word, a.store.has(&p.word.text), &Sentence::Off); (s, c, p.at, p.above) })).flatten() else { return };
    let (origin, card, above) = place(&scene, card, at, Some(above));
    let u = monitor().u;
    with(|a| if let (Some(c), Some(p)) = (&mut a.card, &mut a.pop) { c.0.put(scene, origin, u); (p.card, p.above) = (card, above) });
}

// King's panel

fn menu_scene() -> Option<Scene> {
    with(|a| {
        let today = a.store.count_today();
        menu(&MenuState { key: &a.key_name, recording: a.recording, note: a.note, on: a.on, allowed: true, today, recent: &a.store.today, due: a.store.due().len(), saved: a.store.words.len() })
    })
}
/// Next to King in the task bar, inside the free part of that monitor.
fn menu_place(s: &Scene) -> (Point, f64) {
    let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: with(|a| a.main).unwrap_or_default(), uID: 1, ..Default::default() };
    let king = unsafe { Shell_NotifyIconGetRect(&id) }.ok();
    let m = Monitor::at(king.map_or(POINT::default(), |r| POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }));
    let (v, all) = (times(m.free, 1.0 / m.u), times(m.all, 1.0 / m.u));
    let king = king.map_or(Point::new(v.origin.x + v.size.width, v.origin.y), |r| middle(times(up(r), 1.0 / m.u)));
    let (w, h) = (s.size.width, s.size.height);
    // The white card is a little smaller than the picture around it.
    let x = (king.x - w / 2.0).min(v.origin.x + v.size.width - w + EDGE - 10.0).max(v.origin.x - EDGE + 10.0);
    let y = if king.y > middle(all).y { v.origin.y + v.size.height - h - 4.0 } else { v.origin.y - EDGE + 10.0 };
    (Point::new(x, y), m.u)
}
fn open_menu() {
    hide_popup();
    if with(|a| a.menu.is_none()) == Some(true) { let p = Panel::new(false, true); with(|a| a.menu = p); }
    redraw_menu();
    if let Some(h) = with(|a| a.menu.as_ref().map(|m| m.h)).flatten() { let _ = unsafe { SetForegroundWindow(h) }; }
    ears();
}
fn close_menu() {
    let old = with(|a| { (a.recording, a.note) = (false, ""); a.menu.take() }).flatten();
    if old.is_none() { return }
    drop(old);
    with(|a| a.shut = Instant::now());
    ears();
    after(Job::Tidy, 400);
}
fn redraw_menu() {
    if with(|a| a.menu.is_some()) != Some(true) { return }
    let Some(s) = menu_scene() else { return };
    let (origin, u) = menu_place(&s);
    with(|a| if let Some(m) = &mut a.menu { m.put(s, origin, u) });
}

/// King in the task bar. He looks sleepy while hover is off.
fn tray(what: NOTIFY_ICON_MESSAGE) {
    let Some((main, on)) = with(|a| (a.main, a.on)) else { return };
    unsafe {
        let d = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) as f64;
        let icon = to_icon(&status_icon(d), 1.0, if on { 1.0 } else { 0.5 }).unwrap_or_default();
        let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: main, uID: 1, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, uCallbackMessage: TRAY, hIcon: icon, ..Default::default() };
        for (to, c) in n.szTip.iter_mut().zip(if on { "Sanzhi 三只: hover is on" } else { "Sanzhi 三只: hover is off" }.encode_utf16()) { *to = c }
        let _ = Shell_NotifyIconW(what, &n);
        if what == NIM_ADD { n.Anonymous.uVersion = NOTIFYICON_VERSION_4; let _ = Shell_NotifyIconW(NIM_SETVERSION, &n); }
        let _ = DestroyIcon(icon);
    }
}

// Practice

fn practice_scene(a: &App) -> Option<Scene> {
    let p = a.practice.as_ref()?;
    let at = p.total - p.queue.len() + 1;
    Some(match p.queue.first().and_then(|t| a.store.find(t)) {
        Some(w) if p.open => practice(Card::Answer(&w), at, p.total),
        Some(w) => practice(Card::Ask(&w), at, p.total),
        None => practice(Card::Done(p.total), p.total, p.total),
    })
}
fn open_practice() {
    close_menu();
    if let Some(h) = with(|a| a.practice.as_ref().map(|p| p.h)).flatten() { let _ = unsafe { DestroyWindow(h) }; }
    let Some(queue) = with(|a| a.store.due()) else { return };
    if queue.is_empty() { return }
    let m = Monitor::at(cursor());
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    unsafe {
        let mut r = RECT { left: 0, top: 0, right: (372.0 * m.u) as i32, bottom: (540.0 * m.u) as i32 };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), (96.0 * m.u) as u32);
        let (w, h, mid) = (r.right - r.left, r.bottom - r.top, middle(m.free));
        let inst = GetModuleHandleW(None).ok().map(|m| m.into());
        let Ok(win) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("SanzhiPractice"), w!("Practice with Cotton"), style, mid.x as i32 - w / 2, -mid.y as i32 - h / 2, w, h, None, None, inst, None) else { return };
        // The title bar has the colour of the page (Windows 11).
        let _ = DwmSetWindowAttribute(win, DWMWA_CAPTION_COLOR, &COLORREF(PAGE) as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(win, DWMWA_TEXT_COLOR, &COLORREF(INK) as *const _ as _, 4);
        with(|a| a.practice = Some(Practice { h: win, total: queue.len(), queue, open: false, buttons: vec![] }));
        let _ = ShowWindow(win, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(win);
    }
}
fn redraw_practice() { if let Some(h) = with(|a| a.practice.as_ref().map(|p| p.h)).flatten() { let _ = unsafe { InvalidateRect(Some(h), None, false) }; } }

// On and off

/// The on/off key was pressed.
fn toggle() { if with(|a| a.recording) == Some(false) { switch(true) } }

fn switch(from_key: bool) {
    let Some(on) = with(|a| { a.on = !a.on; (a.asked, a.hit, a.fine, a.waiting) = (None, None, None, None); a.on }) else { return };
    hide_popup();
    ears();
    tray(NIM_MODIFY);
    redraw_menu();
    if from_key { toast(on) }
    keep_awake(on);
    if on {
        cancel(Job::Rest);
        SCREEN.set(Some(Monitor::at(cursor())));
        // The page may have changed while hover was off.
        with(|a| { if let Some(r) = &a.reader { r.moved() } (a.stirred, a.scrolled, a.moved) = (true, None, Instant::now()) });
        read_screen(if over_own_window() { 'P' } else { 'G' }, mouse());
        prepare();
        start_timer();
    } else {
        cancel(Job::Tick);
        with(|a| a.card = None);
        // The reader stays 3 minutes for a quick return, then its memory is free.
        after(Job::Rest, 180_000);
    }
}

/// Windows slows down programs without a window. Not while hover is on.
fn keep_awake(on: bool) {
    let what = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: if on { what } else { 0 }, StateMask: 0 };
    let _ = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &s as *const _ as _, size_of_val(&s) as u32) };
}

fn toast(on: bool) {
    SCREEN.set(Some(Monitor::at(cursor())));
    let (s, p, u) = (scenes::toast(on), mouse(), monitor().u);
    let Some(mut t) = Panel::new(true, false) else { return };
    t.put(s, Point::new(p.x - EDGE + 12.0, p.y - EDGE + 14.0), u);
    with(|a| a.toast = Some(t));
    after(Job::Toast, 800);
}

/// Listens only to what is needed now: the mouse while hover is on, the keyboard when one key alone turns it on.
fn ears() {
    with(|a| {
        let want = (a.on || a.menu.is_some() || a.tap.waits(), a.recording || matches!(a.key, Key::Modifier(_)));
        let set = |on: bool, usage: u16| {
            let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { a.main } else { HWND::default() } };
            let _ = unsafe { RegisterRawInputDevices(&[d], size_of::<RAWINPUTDEVICE>() as u32) };
        };
        if want.0 != a.ears.0 { set(want.0, 2) }
        if want.1 != a.ears.1 { set(want.1, 6) }
        a.ears = want;
    });
}

/// The mouse or the keyboard was used, in any program.
fn felt(l: LPARAM) {
    let mut r = RAWINPUT::default();
    let mut n = size_of::<RAWINPUT>() as u32;
    unsafe {
        if GetRawInputData(HRAWINPUT(l.0 as _), RID_INPUT, Some(&mut r as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32) == u32::MAX { return }
        if r.header.dwType == RIM_TYPEKEYBOARD.0 {
            let k = r.data.keyboard;
            return pressed(keys::side(k.VKey, k.MakeCode, k.Flags as u32 & RI_KEY_E0 != 0), k.Flags as u32 & RI_KEY_BREAK == 0);
        }
        let m = r.data.mouse;
        let b = m.Anonymous.Anonymous.usButtonFlags as u32;
        if b != 0 {
            with(|a| a.tap.spoil());
            let click = b & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN) != 0;
            // A click anywhere else closes King's panel.
            if click && !over_own_window() { close_menu() }
            // A click can change the page too.
            if b & (RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL) != 0 && !over_own_window() { page_moved() }
        }
        // A fast mouse reports up to 8,000 times a second, and a report can come before the cursor is there. The timer catches what is missed here.
        if with(|a| a.on) != Some(true) { return }
        if with(|a| a.moved.elapsed() > Duration::from_millis(3)) == Some(true) && strayed() { mouse_moved() } else if b == 0 { start_timer() }
    }
}

fn pressed(code: u16, down: bool) {
    let held = |c: u16| unsafe { GetAsyncKeyState(c as i32) } < 0;
    let Some((tap, recording, key)) = with(|a| (a.tap.see(code, down, held), a.recording, a.key)) else { return };
    ears();
    let Some(code) = tap else { return };
    if recording { if let Some((k, n)) = Key::modifier(code) { set_key(k, n) } }
    else if key == Key::Modifier(code) { toggle() }
}

/// Takes a key press while a new key is being recorded.
fn record(code: u16) {
    if code == VK_ESCAPE.0 { return act(Act::Record) }
    // Ctrl, Alt and Shift come as a tap, when they go up.
    if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| k.0 == code) { return }
    let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let flags = [(held(VK_LWIN) || held(VK_RWIN), keys::WIN), (held(VK_SHIFT), keys::SHIFT), (held(VK_MENU), keys::ALT), (held(VK_CONTROL), keys::CTRL)].iter().filter(|f| f.0).map(|f| f.1).sum();
    match Key::from_press(code, flags, char::from_u32(unsafe { MapVirtualKeyW(code as u32, MAPVK_VK_TO_CHAR) } & 0xFFFF)) {
        Some((k, n)) => set_key(k, n),
        None => { with(|a| a.note = "Add Ctrl, Alt or Win to this key, or you can not type it any more."); redraw_menu() }
    }
}
/// Asks Windows to send a key combination to us and to no other program.
fn reserve(main: HWND, k: Key) -> bool {
    let _ = unsafe { UnregisterHotKey(Some(main), 1) };
    let Key::Combo { code, flags } = k else { return true };
    let m = [(keys::WIN, MOD_WIN), (keys::SHIFT, MOD_SHIFT), (keys::ALT, MOD_ALT), (keys::CTRL, MOD_CONTROL)].iter().filter(|m| flags & m.0 != 0).fold(MOD_NOREPEAT, |a, m| a | m.1);
    unsafe { RegisterHotKey(Some(main), 1, m, code as u32) }.is_ok()
}
fn set_key(k: Key, name: String) {
    with(|a| {
        if !reserve(a.main, k) {
            a.note = "Another program uses this key. Try a different one.";
            reserve(a.main, a.key);
            return;
        }
        a.store.set(k.save(&name));
        (a.key, a.key_name, a.recording, a.note) = (k, name, false, "");
    });
    ears();
    redraw_menu();
}

// Buttons

fn act(what: Act) {
    match what {
        Act::Speak => {
            let front = unsafe { GetForegroundWindow() };
            let word = with(|a| a.practice.as_ref().filter(|p| a.pop.is_none() || p.h == front).and_then(|p| p.queue.first().cloned()).or(a.pop.as_ref().map(|p| p.word.text.clone()))).flatten();
            if let Some(t) = word { with(|a| if !a.voice.as_ref().is_some_and(|v| v.say(&t)) { let v = Voice::start(); v.say(&t); a.voice = Some(v) }); }
        }
        Act::Save => {
            with(|a| if let Some(p) = &a.pop { a.store.toggle(&p.word.text, &p.word.pinyin, &p.word.meaning) });
            redraw_popup();
        }
        Act::Switch => switch(false),
        Act::Record => {
            with(|a| { a.recording = !a.recording; a.note = if a.recording { "Press one key alone, like Ctrl, or a combination, like Alt + S. Esc to cancel." } else { "" } });
            ears();
            redraw_menu();
        }
        Act::Practice => open_practice(),
        Act::Show => { with(|a| if let Some(p) = &mut a.practice { p.open = true }); redraw_practice() }
        Act::Again | Act::GotIt => {
            with(|a| if let Some(p) = &mut a.practice && !p.queue.is_empty() {
                let t = p.queue.remove(0);
                a.store.answer(&t, what == Act::GotIt);
                if what == Act::Again { p.queue.push(t) }
                p.open = false;
            });
            redraw_practice();
        }
        Act::Close => if let Some(h) = with(|a| a.practice.as_ref().map(|p| p.h)).flatten() { let _ = unsafe { DestroyWindow(h) }; },
        Act::Quit => unsafe { PostQuitMessage(0) },
        // Only on the Mac.
        Act::Allow | Act::Download => {}
    }
}

// Windows

extern "system" fn main_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! { static NEW_BAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }; }
    match m {
        WM_INPUT => felt(l),
        WM_HOTKEY => toggle(),
        HEARD => heard(),
        TRAY => match l.0 as u32 & 0xFFFF {
            NIN_SELECT | 1025 | WM_CONTEXTMENU => {
                // The click itself has just closed the panel.
                if with(|a| a.menu.is_none() && a.shut.elapsed() > Duration::from_millis(300)) == Some(true) { open_menu() } else { close_menu() }
            }
            _ => {}
        },
        OPEN => open_menu(),
        SHUT => close_menu(),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => { SCREEN.set(None); page_moved(); redraw_menu() }
        // Windows made a new task bar.
        m if m == NEW_BAR.with(|n| *n) => tray(NIM_ADD),
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

extern "system" fn panel_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => {
            let hit = with(|a| [a.card.as_ref().map(|c| &c.0), a.menu.as_ref()].into_iter().flatten().find(|p| p.h == h).and_then(|p| button(&p.buttons, l, p.u))).flatten();
            if let Some(b) = hit { act(b) }
            return LRESULT(0);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if with(|a| a.recording) == Some(true) { record(w.0 as u16); return LRESULT(0) }
            if w.0 as u16 == VK_ESCAPE.0 { close_menu(); return LRESULT(0) }
        }
        // Alt alone would open a menu that is not there.
        WM_SYSKEYUP => return LRESULT(0),
        WM_ACTIVATE if w.0 & 0xFFFF == 0 => { let _ = with(|a| a.main).map(|main| unsafe { PostMessageW(Some(main), SHUT, WPARAM(0), LPARAM(0)) }); }
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

extern "system" fn practice_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let u = || unsafe { GetDpiForWindow(h) } as f64 / 96.0;
    let mine = |a: &App| a.practice.as_ref().is_some_and(|p| p.h == h);
    match m {
        WM_PAINT => {
            let scene = with(|a| practice_scene(a)).flatten();
            unsafe {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                if let Some(s) = scene { paint(dc, &s, u()); with(|a| if let Some(p) = &mut a.practice { p.buttons = s.buttons }); }
                let _ = EndPaint(h, &p);
            }
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => if let Some(b) = with(|a| a.practice.as_ref().and_then(|p| button(&p.buttons, l, u()))).flatten() { act(b) },
        WM_KEYDOWN => {
            let has = |x: Act| with(|a| a.practice.as_ref().is_some_and(|p| p.buttons.iter().any(|b| b.1 == x))) == Some(true);
            let b = match VIRTUAL_KEY(w.0 as u16) {
                VK_SPACE | VK_RETURN => [Act::Show, Act::GotIt, Act::Close].into_iter().find(|&x| has(x)),
                VK_1 | VK_NUMPAD1 => has(Act::Again).then_some(Act::Again),
                VK_2 | VK_NUMPAD2 => has(Act::GotIt).then_some(Act::GotIt),
                VK_ESCAPE => Some(Act::Close),
                _ => None,
            };
            if let Some(b) = b { act(b) }
        }
        WM_DPICHANGED => unsafe {
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = InvalidateRect(Some(h), None, false);
        },
        WM_DESTROY => { with(|a| if mine(a) { a.practice = None }); after(Job::Tidy, 400) }
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) { page_moved() }

/// Makes the hidden main window and everything else that is always there.
fn start(data: std::path::PathBuf) -> windows::core::Result<()> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default();
        for (name, f) in [(w!("SanzhiMain"), main_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (PANEL, panel_proc), (w!("SanzhiPractice"), practice_proc)] {
            RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(f), hInstance: inst, lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, ..Default::default() });
        }
        let main = CreateWindowExW(WS_EX_TOOLWINDOW, w!("SanzhiMain"), w!("Sanzhi"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        let store = Store::open(data);
        let (key, key_name) = Key::load(&store.setting()).unwrap_or((keys::DEFAULT.0, keys::DEFAULT.1.into()));
        reserve(main, key);
        let now = Instant::now();
        APP.set(Some(App {
            main, store, on: false, moved: now, last: Point::default(), speed: 0.0, from: Point::default(), stirred: false, scrolled: None, hit: None, fine: None, asked: None, waiting: None, seq: 0,
            reader: None, card: None, pop: None, toast: None, menu: None, shut: now - Duration::from_secs(1), practice: None,
            key, key_name, tap: Tap::default(), recording: false, note: "", ears: (false, false), voice: None,
        }));
        ears();
        tray(NIM_ADD);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    }
    Ok(())
}
/// Takes King out of the task bar.
fn stop() { tray(NIM_DELETE); APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())); }

pub fn main() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    #[cfg(feature = "try")]
    if crate::trial::main() { return }
    unsafe {
        // One Sanzhi is enough. Starting it again opens King's panel.
        let one = CreateMutexW(None, false, w!("Sanzhi"));
        if one.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(w!("SanzhiMain"), None) {
                let mut id = 0;
                GetWindowThreadProcessId(h, Some(&mut id));
                let _ = AllowSetForegroundWindow(id);
                let _ = PostMessageW(Some(h), OPEN, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
    let data = std::env::var_os("SANZHI_DATA").map(Into::into).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Sanzhi"));
    if start(data).is_err() { return }
    // The program has no window, so King says hello.
    open_menu();
    run();
    stop();
    forget();
}
