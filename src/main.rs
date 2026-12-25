//! Sanzhi 三只: rest the cursor on a Chinese word, see its pinyin and meaning.
//! This process only listens to the mouse and draws panels. Reading the screen and
//! translating run in helpers that start when needed and quit when idle.

mod keys;
mod parts;
mod scenes;
mod store;
#[cfg(feature = "try")]
mod trial;
mod ui;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::*;
use scenes::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};
use store::Store;
use ui::*;

/// Slower than this (points per millisecond) counts as pointing at a word: it opens while the cursor still moves.
const SLOW: f64 = 0.6;
/// A fast cursor opens a word after it has been still this long.
const REST: Duration = Duration::from_millis(16);
/// The same, while the cursor may be on its way to the open card.
const REST_AWAY: Duration = Duration::from_millis(60);
/// The cursor rests on a place where nothing was found: look one more time.
const REST_SURE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Who { Reader, Translator }

struct Helper { input: ChildStdin, turn: u32 }

struct Pop {
    word: Word, at: NSRect, card: NSRect, above: bool, sentence: Sentence,
    panel: Retained<NSPanel>, mark: Retained<NSPanel>, watch: Retained<NSTimer>,
    shown: Instant, alive: Instant, counted: bool,
}

struct Practice { window: Retained<NSWindow>, view: Retained<Canvas>, queue: Vec<String>, total: usize, open: bool }

struct App {
    store: Store,
    on: bool,
    allowed: bool,
    target: Retained<Target>,
    status: Retained<NSStatusItem>,
    monitor: Option<Retained<AnyObject>>,
    /// Last mouse move: when, where, how fast.
    moved: Instant,
    last: NSPoint,
    speed: f64,
    /// Where it rested before it started to move.
    from: NSPoint,
    /// The mouse moved since the last scroll or click. Without a move nothing opens.
    stirred: bool,
    timer: Option<Retained<NSTimer>>,
    /// Hover question on its way to the reader, and whether the cursor moved on since.
    waiting: Option<Instant>,
    again: bool,
    /// The word under the cursor, as the reader knows it.
    hit: Option<(Word, NSRect)>,
    /// Where we last asked to read the screen, and whether the cursor was at rest.
    asked: Option<(NSPoint, bool)>,
    /// The sentence that waits for a translation, and how often we asked again.
    sentence: Option<(String, u8)>,
    /// The screen is being read since.
    reading: Option<Instant>,
    /// Keeps macOS from slowing Sanzhi down while hover is on.
    awake: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    scrolled: Option<Instant>,
    seq: u32,
    /// Number and kind of the newest slow request. Older answers are ignored.
    slow: (u32, char),
    spare: Option<(Retained<NSPanel>, Retained<NSPanel>)>,
    offs: u32,
    key: keys::Key,
    key_name: String,
    hotkey: Option<keys::HotKey>,
    tap: keys::Tap,
    recording: bool,
    note: &'static str,
    toast: Option<Retained<NSPanel>>,
    reader: Option<Helper>,
    translator: Option<Helper>,
    turn: u32,
    pop: Option<Pop>,
    menu: Option<(Retained<NSPanel>, Option<Retained<AnyObject>>)>,
    practice: Option<Practice>,
    voice: Option<Child>,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
/// Short access to the state. Never call AppKit code that can call us back from inside.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
/// Where the cursor is, and notes about what happened when. Tests bring their own cursor and write the notes down.
#[cfg(feature = "try")]
use trial::{mouse, note};
#[cfg(not(feature = "try"))]
fn mouse() -> NSPoint { NSEvent::mouseLocation() }
#[cfg(not(feature = "try"))]
fn note(_: impl FnOnce() -> String) {}
fn mtm() -> MainThreadMarker { MainThreadMarker::new().expect("main thread") }

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SanzhiTarget"]
    struct Target;
    unsafe impl NSObjectProtocol for Target {}
    unsafe impl NSWindowDelegate for Target {
        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _n: &NSNotification) { DispatchQueue::main().exec_async(|| { with(|a| a.practice.take()); tidy() }) }
    }
    impl Target {
        #[unsafe(method(statusClicked:))]
        fn status_clicked(&self, _s: Option<&AnyObject>) { if with(|a| a.menu.is_some()) == Some(true) { close_menu() } else { open_menu() } }
    }
);

// MARK: Helpers

fn helper_path(who: Who) -> std::path::PathBuf {
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    dir.join(match who { Who::Reader => "sanzhi-reader", Who::Translator => "sanzhi-translate" })
}

fn start(who: Who, turn: u32) -> Option<Helper> {
    #[cfg(not(feature = "try"))]
    let notes = Stdio::null();
    #[cfg(feature = "try")]
    let notes = trial::notes();
    let mut child = Command::new(helper_path(who)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(notes).spawn().ok()?;
    let (input, out) = (child.stdin.take()?, child.stdout.take()?);
    std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
        // A person is waiting for these answers.
        unsafe extern "C" { fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32; }
        unsafe { pthread_set_qos_class_self_np(0x21, 0); }
        for line in BufReader::with_capacity(1024, out).lines().map_while(Result::ok) {
            DispatchQueue::main().exec_async(move || heard(who, line));
        }
        let _ = child.wait();
        DispatchQueue::main().exec_async(move || gone(who, turn));
    }).ok()?;
    Some(Helper { input, turn })
}

/// Sends one line to a helper and starts it first when it is not running.
fn ask(a: &mut App, who: Who, line: &str) -> bool {
    for _ in 0..2 {
        let slot = if who == Who::Reader { &mut a.reader } else { &mut a.translator };
        if slot.is_none() { a.turn += 1; *slot = start(who, a.turn) }
        let Some(h) = slot else { return false };
        if writeln!(h.input, "{line}").is_ok() { return true }
        *slot = None;
    }
    false
}

fn gone(who: Who, turn: u32) {
    let lost = with(|a| {
        let slot = if who == Who::Reader { &mut a.reader } else { &mut a.translator };
        if slot.as_ref().is_some_and(|h| h.turn == turn) { *slot = None }
        // Apple's translator can stop in the middle of a sentence. Ask again, at most twice.
        if who != Who::Translator { return false }
        match a.sentence.take() {
            Some((s, n)) if n < 2 => { let ok = ask(a, who, &s); a.sentence = Some((s, n + 1)); !ok }
            Some(_) => true,
            None => false,
        }
    });
    if lost == Some(true) { with(|a| a.sentence = None); set_sentence(Sentence::Ready("Could not translate this sentence.".into())) }
}

fn heard(who: Who, line: String) {
    let f: Vec<&str> = line.split('\t').collect();
    if who == Who::Translator {
        with(|a| a.sentence = None);
        let s = match f[0] { "T" => Sentence::Ready(f.get(1).unwrap_or(&"").to_string()), "D" => Sentence::NeedsDownload, _ => Sentence::Ready("Could not translate this sentence.".into()) };
        return set_sentence(s);
    }
    let seq: u32 = f.get(1).and_then(|n| n.parse().ok()).unwrap_or(0);
    if !matches!(f[0], "W" | "N") { note(|| format!("answer {} {seq}{}", f[0], if f[0] == "E" { format!(" {line}") } else { String::new() })) }
    let slow = with(|a| (a.slow.0 == seq).then_some(a.slow.1)).flatten();
    if slow.is_some() && f[0] != "W" && f[0] != "N" { with(|a| a.reading = None); }
    match f[0] {
        // Fast answer from the reader's memory.
        "W" | "N" => {
            let hit = word_in(&f).filter(|h| inside(grow(h.1, 4.0), mouse()));
            let again = with(|a| { a.waiting = None; if a.scrolled.is_none() { a.hit = hit } std::mem::take(&mut a.again) });
            settle();
            if again == Some(true) { track() }
        }
        // Slow answer: the screen was read or checked.
        "w" if matches!(slow, Some('G' | 'H' | 'C')) => {
            let Some((word, at)) = word_in(&f) else { return };
            if with(|a| a.on && a.stirred && a.scrolled.is_none()) != Some(true) { return }
            let mid = NSPoint::new(at.origin.x + at.size.width / 2.0, at.origin.y + at.size.height / 2.0);
            // The cursor may have left while we were reading.
            if inside(grow(at, 4.0), mouse()) { show_popup(word, at) }
            // The page moved under the open card, and this is another word now.
            else if slow == Some('C') && with(|a| a.pop.as_ref().is_some_and(|o| o.word.text != word.text || !inside(o.at, mid))) == Some(true) { hide_popup(); track(); start_timer() }
        }
        // The word is gone. Something else may be here now.
        "n" if slow == Some('C') => { with(|a| a.hit = None); hide_popup(); start_timer() }
        "n" if slow == Some('S') => set_sentence(Sentence::Ready("Could not read this sentence.".into())),
        "S" if f.len() >= 3 && slow == Some('S') => { with(|a| { a.sentence = Some((f[2].into(), 0)); ask(a, Who::Translator, f[2]) }); }
        // More was read: maybe the word under a waiting cursor is known now.
        "R" => if with(|a| a.on && a.stirred && a.scrolled.is_none() && a.pop.is_none() && a.hit.is_none()) == Some(true) { track() },
        "E" if line.contains("TCC") => {
            with(|a| { a.allowed = false; a.on = false; });
            listen(false);
            if with(|a| a.menu.is_none()) == Some(true) { open_menu() }
        }
        _ => {}
    }
}

fn word_in(f: &[&str]) -> Option<(Word, NSRect)> {
    if f.len() < 10 { return None }
    let n = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
    let parts = f[9].split('\u{1f}').filter_map(|p| p.split_once('=')).map(|(c, m)| (c.to_string(), m.to_string())).collect();
    Some((Word { text: f[6].into(), pinyin: f[7].into(), meaning: f[8].into(), parts }, rect(n(2), n(3), n(4), n(5))))
}

/// Slow requests: G reads here, C checks an open word, P only reads ahead, S reads the sentence.
fn read_screen(kind: char, p: NSPoint) {
    let screens = NSScreen::screens(mtm());
    let Some(s) = screens.iter().find(|s| inside(s.frame(), p)) else { return };
    let id = s.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber")).and_then(|n| n.downcast::<NSNumber>().ok()).map_or(0, |n| n.unsignedIntValue());
    let (f, main) = (s.frame(), screens.firstObject().map_or(0.0, |s| s.frame().size.height));
    with(|a| {
        a.seq = a.seq.wrapping_add(1);
        a.slow = (a.seq, kind);
        // This question replaces the one before, also when that one has no answer yet.
        a.reading = matches!(kind, 'G' | 'H').then(Instant::now);
        note(|| format!("ask {kind} {} at {:.0},{:.0}", a.seq, p.x, p.y));
        let line = format!("{kind} {} {} {} {} {} {} {} {id} {main} {}", a.seq, p.x, p.y, f.origin.x, f.origin.y, f.size.width, f.size.height, std::process::id());
        ask(a, Who::Reader, &line)
    });
}

// MARK: Mouse

fn grow(r: NSRect, d: f64) -> NSRect { rect(r.origin.x - d, r.origin.y - d, r.size.width + d * 2.0, r.size.height + d * 2.0) }
fn join(a: NSRect, b: NSRect) -> NSRect {
    let (x, y) = (a.origin.x.min(b.origin.x), a.origin.y.min(b.origin.y));
    rect(x, y, (a.origin.x + a.size.width).max(b.origin.x + b.size.width) - x, (a.origin.y + a.size.height).max(b.origin.y + b.size.height) - y)
}

fn listen(on: bool) {
    if let Some(m) = with(|a| a.monitor.take()).flatten() { unsafe { NSEvent::removeMonitor(&m) } }
    if !on { stop_timer(); return }
    let mask = NSEventMask::MouseMoved | NSEventMask::ScrollWheel | NSEventMask::LeftMouseDown;
    let f = RcBlock::new(|e: std::ptr::NonNull<NSEvent>| match unsafe { e.as_ref() }.r#type() {
        NSEventType::MouseMoved => mouse_moved(),
        // The long tail of a trackpad scroll moves almost nothing. Do not wait for it.
        NSEventType::ScrollWheel if unsafe { let e = e.as_ref(); e.momentumPhase() != NSEventPhase::None && e.scrollingDeltaY().abs() < 2.0 && e.scrollingDeltaX().abs() < 2.0 } => {}
        NSEventType::ScrollWheel => page_moved(),
        // A click can change the page too.
        _ => page_moved(),
    });
    let m = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &f);
    with(|a| a.monitor = m);
}

fn mouse_moved() {
    let p = mouse();
    #[cfg(feature = "try")]
    trial::trail(p);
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

/// Scrolled, or another app came to the front: known places are wrong until the page is still again.
fn page_moved() {
    if with(|a| a.on) != Some(true) { return }
    if with(|a| a.scrolled.is_none()) == Some(true) { note(|| "page moved".into()) }
    hide_popup();
    with(|a| {
        if a.scrolled.is_none() { ask(a, Who::Reader, "X"); }
        (a.hit, a.asked, a.stirred, a.scrolled) = (None, None, false, Some(Instant::now()));
    });
    start_timer();
}

/// Asks what is under the cursor. One question at a time; a newer place waits for the answer.
fn track() {
    let p = mouse();
    if with(|a| a.pop.as_ref().is_some_and(|o| inside(o.card, p))) == Some(true) || over_own_window(p) { with(|a| a.hit = None); return }
    with(|a| {
        if a.waiting.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) { a.again = true; return }
        a.seq = a.seq.wrapping_add(1);
        (a.waiting, a.again) = (Some(Instant::now()), false);
        let line = format!("W {} {} {}", a.seq, p.x, p.y);
        ask(a, Who::Reader, &line);
    });
}

/// Opens the word under the cursor when the user is pointing at it.
fn settle() {
    let p = mouse();
    let word = with(|a| {
        if !a.on || !a.stirred || a.scrolled.is_some() { return None }
        let (w, at) = a.hit.as_ref()?;
        if !inside(grow(*at, 4.0), p) { return None }
        let still = a.moved.elapsed();
        if let Some(o) = &a.pop {
            if o.word.text == w.text && inside(grow(o.at, 4.0), p) { return None }
            // On the way to the card, only a cursor that stops there means another word.
            let away = (p.y - o.at.origin.y - o.at.size.height / 2.0).abs() > o.at.size.height || to_card(o.above, a.from, p);
            if away && inside(join(o.card, o.at), p) && still < REST_AWAY { return None }
        }
        if a.speed > SLOW && still < REST { return None }
        a.hit.take()
    }).flatten();
    if let Some((w, at)) = word {
        show_popup(w, at);
        // Shown from memory. Check right after that the word is really still there.
        read_screen('C', NSPoint::new(at.origin.x + at.size.width / 2.0, at.origin.y + at.size.height / 2.0));
    }
}

fn start_timer() { if with(|a| a.timer.is_none()) == Some(true) { let t = after(Duration::from_millis(12), true, tick); with(|a| a.timer = Some(t)); } }
fn stop_timer() { if let Some(t) = with(|a| a.timer.take()).flatten() { t.invalidate() } }

/// Runs only while the mouse moves or the page scrolls, and a moment after.
fn tick() {
    settle();
    let p = mouse();
    enum Do { Nothing, Read(char), Stop }
    let what = with(|a| {
        if let Some(t) = a.scrolled {
            if t.elapsed() < Duration::from_millis(40) { return Do::Nothing }
            a.scrolled = None;
            return Do::Read('P');
        }
        let still = a.moved.elapsed();
        let known = a.hit.as_ref().is_some_and(|h| inside(grow(h.1, 4.0), p)) || a.pop.as_ref().is_some_and(|o| inside(grow(o.at, 3.0), p) || inside(join(o.card, o.at), p));
        let busy = a.waiting.is_some() || a.reading.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        if a.stirred && !known && !busy && (a.speed <= SLOW || still > REST) {
            // Read at once, also while the cursor still moves. At rest, look again when a quick read found nothing.
            let sure = still > REST_SURE;
            let done = a.asked.is_some_and(|(q, was_sure)| (q.x - p.x).hypot(q.y - p.y) < 2.0 && (was_sure || !sure));
            if !done { a.asked = Some((p, sure)); return Do::Read(if sure { 'H' } else { 'G' }) }
        }
        // An answer that found nothing can still need the second look.
        if still > Duration::from_millis(if busy { 1500 } else { 200 }) { Do::Stop } else { Do::Nothing }
    });
    match what {
        Some(Do::Read('G' | 'H')) if over_own_window(p) || NSEvent::pressedMouseButtons() != 0 => {}
        Some(Do::Read(k)) => read_screen(k, p),
        Some(Do::Stop) => stop_timer(),
        _ => {}
    }
}

fn after(t: Duration, repeats: bool, f: impl Fn() + 'static) -> Retained<NSTimer> {
    let b = RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| f());
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(t.as_secs_f64(), repeats, &b) };
    timer.setTolerance(t.as_secs_f64() * 0.2);
    timer
}
fn over_own_window(p: NSPoint) -> bool {
    // Of the popup only the white card counts. Around it the window is empty, and there is text to read under it.
    let (card, panel) = with(|a| a.pop.as_ref().map(|o| (o.card, o.panel.clone()))).flatten().unzip();
    card.is_some_and(|c| inside(c, p)) || NSApplication::sharedApplication(mtm()).windows().iter().any(|w|
        w.isVisible() && !w.ignoresMouseEvents() && w.level() != NSStatusWindowLevel && !panel.as_ref().is_some_and(|o| o.windowNumber() == w.windowNumber()) && inside(w.frame(), p))
}

/// The popup takes the mouse only while the cursor is on the white card. Around it, the program below gets the mouse as usual.
/// True when the cursor has just left the card.
fn reach() -> bool {
    with(|a| {
        let Some(o) = &a.pop else { return false };
        let on = inside(o.card, mouse());
        let left = !on && !o.panel.ignoresMouseEvents();
        if on == o.panel.ignoresMouseEvents() { o.panel.setIgnoresMouseEvents(!on) }
        left
    }) == Some(true)
}

// MARK: Popup

fn place(scene: &Scene, card: NSRect, at: NSRect, above: Option<bool>) -> (NSPoint, NSRect, bool) {
    let mid = NSPoint::new(at.origin.x + at.size.width / 2.0, at.origin.y + at.size.height / 2.0);
    let v = NSScreen::screens(mtm()).iter().find(|s| inside(s.frame(), mid)).map_or(rect(0.0, 0.0, 1440.0, 900.0), |s| s.visibleFrame());
    let (w, h) = (card.size.width, card.size.height);
    let below_top = at.origin.y - HEAD + 2.0;
    let (word_top, screen_top) = (at.origin.y + at.size.height, v.origin.y + v.size.height);
    // Above the word, so the next line stays free to read. Below only when there is no room above.
    let fits_above = word_top + 8.0 + h + HEAD <= screen_top;
    let fits_below = below_top - h >= v.origin.y + 6.0;
    let above = if above == Some(false) { !fits_below } else { fits_above || !fits_below };
    let top = if above { (word_top + 8.0 + h).min(screen_top - 4.0) } else { below_top };
    let x = (at.origin.x - 24.0).clamp(v.origin.x + 6.0, (v.origin.x + v.size.width - w - 6.0).max(v.origin.x + 6.0));
    (NSPoint::new((x - card.origin.x).round(), (top + card.origin.y - scene.size.height).round()), rect(x, top - h, w, h), above)
}

fn show_popup(word: Word, at: NSRect) {
    let open = with(|a| a.pop.as_ref().map(|p| (p.panel.clone(), p.mark.clone(), p.word.text == word.text && inside(p.at, NSPoint::new(at.origin.x + at.size.width / 2.0, at.origin.y + at.size.height / 2.0))))).flatten();
    if open.as_ref().is_some_and(|o| o.2) { return }
    note(|| format!("SHOW {} chars, cursor still for {:.0} ms, speed {:.2}", word.text.chars().count(), with(|a| a.moved.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0), with(|a| a.speed).unwrap_or(0.0)));
    #[cfg(feature = "try")]
    trial::on_it_for(at);
    let saved = with(|a| a.store.has(&word.text)).unwrap_or(false);
    let (scene, card) = popup(&word, saved, &Sentence::Off);
    let (origin, card, above) = place(&scene, card, at, None);
    let m = grow(at, 1.5);
    let now = Instant::now();
    if let Some((panel, mark, _)) = open {
        // Next word: the same two panels move, so nothing blinks.
        swap(&mark, highlight(m.size.width, m.size.height), m.origin);
        swap(&panel, scene, origin);
        with(|a| if let Some(p) = &mut a.pop { p.word = word; p.at = at; p.card = card; p.above = above; p.sentence = Sentence::Off; p.shown = now; p.alive = now; p.counted = false });
        reach();
        return;
    }
    // The two panels stay ready while hover is on. Making them anew costs time.
    let (p, mark) = match with(|a| a.spare.take()).flatten() {
        Some((p, mark)) => {
            swap(&mark, highlight(m.size.width, m.size.height), m.origin);
            swap(&p, scene, origin);
            mark.orderFrontRegardless();
            p.orderFrontRegardless();
            (p, mark)
        }
        None => { let mark = panel(mtm(), highlight(m.size.width, m.size.height), m.origin, false); (panel(mtm(), scene, origin, true), mark) }
    };
    let watch = after(Duration::from_millis(16), true, watch);
    with(|a| a.pop = Some(Pop { word, at, card, above, sentence: Sentence::Off, panel: p, mark, watch, shown: now, alive: now, counted: false }));
    reach();
}

/// Draws a card nobody sees, so fonts, Shiro and the panels are ready before the first word.
fn prepare() {
    let word = Word { text: "你好".into(), pinyin: "nǐhǎo".into(), meaning: "hello".into(), parts: vec![("你".into(), "you".into())] };
    let away = NSPoint::new(-20000.0, -20000.0);
    let (mark, p) = (panel(mtm(), highlight(20.0, 20.0), away, false), panel(mtm(), popup(&word, false, &Sentence::Off).0, away, true));
    for w in [&mark, &p] { w.displayIfNeeded(); w.orderOut(None) }
    with(|a| a.spare = Some((p, mark)));
}

fn swap(p: &NSPanel, s: Scene, origin: NSPoint) {
    let r = NSRect::new(origin, s.size);
    if let Some(v) = p.contentView().and_then(|v| v.downcast::<Canvas>().ok()) { v.show(s) }
    p.setFrame_display(r, true);
}

fn hide_popup() {
    if let Some(p) = with(|a| a.pop.take()).flatten() {
        note(|| "hide".into());
        p.watch.invalidate();
        for w in [&p.panel, &p.mark] { w.orderOut(None) }
        with(|a| a.spare = Some((p.panel, p.mark)));
    }
}

/// Runs only while the popup is open.
fn watch() {
    let p = mouse();
    reach();
    // Next to an open card macOS does not always tell us that the cursor moved. So look at it ourselves.
    if with(|a| (a.last.x - p.x).abs() > 0.5 || (a.last.y - p.y).abs() > 0.5) == Some(true) {
        note(|| format!("moved without an event, inside the card window: {:?}", with(|a| a.pop.as_ref().map(|o| (inside(o.panel.frame(), p), inside(o.mark.frame(), p), o.panel.ignoresMouseEvents())))));
        mouse_moved();
    }
    let option = NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Option);
    enum Do { Nothing, Hide, Read(NSPoint), Clear }
    let what = with(|a| {
        let Some(pop) = &mut a.pop else { return Do::Nothing };
        let on_card = inside(grow(pop.card, 8.0), p);
        if on_card || inside(grow(pop.at, 4.0), p) { pop.alive = Instant::now() }
        let limit = if inside(join(pop.card, pop.at), p) { 700 } else { 150 };
        if pop.alive.elapsed() > Duration::from_millis(limit) { return Do::Hide }
        if !pop.counted && pop.shown.elapsed() > Duration::from_millis(700) {
            pop.counted = true;
            a.store.seen(&pop.word.text, &pop.word.pinyin, &pop.word.meaning);
        }
        if option && pop.sentence == Sentence::Off {
            return Do::Read(NSPoint::new(pop.at.origin.x + pop.at.size.width / 2.0, pop.at.origin.y + pop.at.size.height / 2.0));
        }
        if !option && pop.sentence != Sentence::Off && !on_card { return Do::Clear }
        Do::Nothing
    });
    match what {
        // The cursor may rest on a word that was behind the card.
        Some(Do::Hide) => { hide_popup(); track(); start_timer() }
        Some(Do::Read(c)) => { set_sentence(Sentence::Busy); read_screen('S', c) }
        Some(Do::Clear) => set_sentence(Sentence::Off),
        _ => {}
    }
}

fn set_sentence(s: Sentence) {
    let ok = with(|a| match &mut a.pop {
        Some(p) if s == Sentence::Off || s == Sentence::Busy || p.sentence != Sentence::Off => { p.sentence = s; true }
        _ => false,
    });
    if ok == Some(true) { redraw_popup() }
}

fn redraw_popup() {
    let made = with(|a| {
        let p = a.pop.as_ref()?;
        let (scene, card) = popup(&p.word, a.store.has(&p.word.text), &p.sentence);
        Some((scene, card, p.at, p.above, p.panel.clone()))
    }).flatten();
    let Some((scene, card, at, above, panel)) = made else { return };
    let (origin, card, above) = place(&scene, card, at, Some(above));
    swap(&panel, scene, origin);
    with(|a| if let Some(p) = &mut a.pop { (p.card, p.above) = (card, above) });
}

// MARK: King's panel

fn menu_scene() -> Option<Scene> {
    with(|a| {
        let today = a.store.count_today();
        menu(&MenuState { key: &a.key_name, recording: a.recording, note: a.note, on: a.on, allowed: a.allowed, today, recent: &a.store.today, due: a.store.due().len(), saved: a.store.words.len() })
    })
}

fn open_menu() {
    hide_popup();
    if CGPreflightScreenCaptureAccess() { with(|a| a.allowed = true); }
    let Some(scene) = menu_scene() else { return };
    let Some(b) = with(|a| a.status.button(mtm())).flatten().and_then(|b| b.window()) else { return };
    let (f, v) = (b.frame(), b.screen().map_or(rect(0.0, 0.0, 1440.0, 900.0), |s| s.visibleFrame()));
    let w = scene.size.width;
    let x = (f.origin.x + f.size.width / 2.0 - w / 2.0).clamp(v.origin.x - EDGE + 6.0, v.origin.x + v.size.width - w + EDGE - 6.0);
    let origin = NSPoint::new(x, f.origin.y - scene.size.height);
    let p = panel(mtm(), scene, origin, true);
    // A click anywhere else closes it.
    let f = RcBlock::new(|_: std::ptr::NonNull<NSEvent>| close_menu());
    let outside = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown, &f);
    with(|a| a.menu = Some((p, outside)));
}

fn close_menu() {
    let Some((p, m)) = with(|a| { a.recording = false; a.note = ""; a.menu.take() }).flatten() else { return };
    if let Some(m) = m { unsafe { NSEvent::removeMonitor(&m) } }
    p.orderOut(None);
    p.close();
    tidy();
}

/// Gives memory that a closed panel used back to macOS.
fn tidy() {
    unsafe extern "C" { fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize; }
    after(Duration::from_millis(400), false, || unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0); });
}

fn redraw_menu() {
    let Some(p) = with(|a| a.menu.as_ref().map(|m| m.0.clone())).flatten() else { return };
    let (Some(s), f) = (menu_scene(), p.frame()) else { return };
    let top = NSPoint::new(f.origin.x, f.origin.y + f.size.height - s.size.height);
    swap(&p, s, top);
}

// MARK: Practice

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
    if let Some(p) = with(|a| a.practice.take()).flatten() { p.window.setDelegate(None); p.window.close() }
    let Some(queue) = with(|a| a.store.due()) else { return };
    if queue.is_empty() { return }
    let view = Canvas::new(mtm(), Scene::new(372.0, 540.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::FullSizeContentView;
    let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm()), rect(0.0, 0.0, 372.0, 540.0), style, NSBackingStoreType::Buffered, false) };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setTitle(&NSString::from_str("Practice with Cotton"));
    w.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    w.setTitlebarAppearsTransparent(true);
    w.setMovableByWindowBackground(true);
    w.setDepthLimit(NSWindowDepth::TwentyfourBitRGB);
    w.setContentView(Some(&view));
    w.center();
    with(|a| {
        w.setDelegate(Some(ProtocolObject::from_ref(&*a.target)));
        a.practice = Some(Practice { window: w.clone(), view: view.clone(), total: queue.len(), queue, open: false });
    });
    redraw_practice();
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm()).activateIgnoringOtherApps(true);
    w.makeKeyAndOrderFront(None);
    w.makeFirstResponder(Some(&view));
}

fn redraw_practice() {
    if let Some((v, s)) = with(|a| practice_scene(a).and_then(|s| a.practice.as_ref().map(|p| (p.view.clone(), s)))).flatten() { v.show(s) }
}

// MARK: On and off

/// The on/off key was pressed.
pub fn toggle() { if with(|a| a.recording) == Some(false) { switch(true) } }

fn switch(from_key: bool) {
    if !CGPreflightScreenCaptureAccess() { with(|a| a.allowed = false); if from_key { close_menu(); open_menu() } return }
    let Some(on) = with(|a| { a.allowed = true; a.on = !a.on; a.asked = None; a.on }) else { return };
    show_state(on);
    listen(on);
    keep_awake(on);
    hide_popup();
    redraw_menu();
    if from_key { toast(on) }
    if on {
        prepare();
        let p = mouse();
        with(|a| {
            ask(a, Who::Reader, "X"); // The page may have changed while hover was off.
            (a.stirred, a.hit, a.scrolled, a.waiting) = (true, None, None, None);
        });
        read_screen(if over_own_window(p) { 'P' } else { 'G' }, p);
    } else {
        if let Some(s) = with(|a| a.spare.take()).flatten() { s.0.close(); s.1.close(); tidy() }
        // The reader stays 3 minutes for a quick return, then its memory is free.
        with(|a| a.offs += 1);
        let n = with(|a| a.offs);
        after(Duration::from_secs(180), false, move || { with(|a| if !a.on && Some(a.offs) == n { a.reader = None }); });
    }
}

fn keep_awake(on: bool) {
    let info = NSProcessInfo::processInfo();
    if let Some(old) = with(|a| a.awake.take()).flatten() { unsafe { info.endActivity(&old) } }
    if on {
        let how = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical;
        let new = info.beginActivityWithOptions_reason(how, &NSString::from_str("Hover is on"));
        with(|a| a.awake = Some(new));
    }
}

fn show_state(on: bool) { if let Some(b) = with(|a| a.status.button(mtm())).flatten() { b.setAlphaValue(if on { 1.0 } else { 0.5 }) } }

fn toast(on: bool) {
    if let Some(t) = with(|a| a.toast.take()).flatten() { t.close() }
    let (s, p) = (scenes::toast(on), mouse());
    let t = panel(mtm(), s, NSPoint::new(p.x - EDGE + 12.0, p.y - EDGE + 14.0), false);
    with(|a| a.toast = Some(t.clone()));
    after(Duration::from_millis(800), false, move || {
        t.orderOut(None);
        with(|a| if a.toast.as_ref() == Some(&t) { a.toast = None });
    });
}

/// A modifier key went down or up, in any app.
pub fn flags(e: &NSEvent) {
    let (code, f) = (e.keyCode(), e.modifierFlags());
    let Some((tap, recording, key)) = with(|a| (a.tap.see(code, f), a.recording, a.key)) else { return };
    let Some(code) = tap else { return };
    if recording { if let Some((k, n)) = keys::Key::modifier(code) { set_key(k, n) } }
    else if key == keys::Key::Modifier(code) { toggle() }
}

/// Takes a key press while a new key is being recorded. True when it was used.
pub fn record(e: &NSEvent) -> bool {
    if with(|a| a.recording) != Some(true) { return false }
    if e.keyCode() == 53 { act(Act::Record); return true }
    match keys::Key::from_press(e) {
        Some((k, n)) => set_key(k, n),
        None => { with(|a| a.note = "Add ⌃, ⌥ or ⌘ to this key, or you can not type it any more."); redraw_menu() }
    }
    true
}

fn set_key(k: keys::Key, name: String) {
    with(|a| {
        let old = a.hotkey.take();
        let hot = keys::HotKey::new(k);
        if matches!(k, keys::Key::Combo { .. }) && hot.is_none() {
            a.note = "Another app uses this key. Try a different one.";
            drop(old);
            a.hotkey = keys::HotKey::new(a.key);
            return;
        }
        a.store.set(k.save(&name));
        (a.hotkey, a.key, a.key_name, a.recording, a.note) = (hot, k, name, false, "");
    });
    redraw_menu();
}

// MARK: Buttons

fn speak(t: &str) {
    with(|a| {
        if let Some(mut v) = a.voice.take() { let _ = v.kill(); let _ = v.wait(); }
        a.voice = Command::new("/usr/bin/say").args(["-v", "Tingting", t]).stdin(Stdio::null()).spawn().ok();
    });
}

pub fn act(what: Act) {
    match what {
        Act::Speak => {
            let t = with(|a| a.practice.as_ref().filter(|p| a.pop.is_none() || p.window.isKeyWindow()).and_then(|p| p.queue.first().cloned())
                .or(a.pop.as_ref().map(|p| p.word.text.clone()))).flatten();
            if let Some(t) = t { speak(&t) }
        }
        Act::Save => {
            with(|a| if let Some(p) = &a.pop { a.store.toggle(&p.word.text, &p.word.pinyin, &p.word.meaning) });
            redraw_popup();
        }
        Act::Switch => switch(false),
        Act::Record => {
            with(|a| { a.recording = !a.recording; a.note = if a.recording { "Press one key alone, like ⌃, or a combination, like ⌥ S. Esc to cancel." } else { "" } });
            redraw_menu();
            if let Some(p) = with(|a| a.menu.as_ref().map(|m| m.0.clone())).flatten() { p.makeKeyWindow(); p.makeFirstResponder(p.contentView().as_deref().map(|v| &**v)); }
        }
        Act::Allow => { close_menu(); if CGRequestScreenCaptureAccess() { with(|a| a.allowed = true); } }
        Act::Download => { hide_popup(); let _ = Command::new(helper_path(Who::Translator)).arg("--download").stdin(Stdio::null()).spawn(); }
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
        Act::Close => if let Some(w) = with(|a| a.practice.as_ref().map(|p| p.window.clone())).flatten() { w.close() },
        Act::Quit => NSApplication::sharedApplication(mtm()).terminate(None),
    }
}

fn main() {
    let m = mtm();
    #[cfg(feature = "try")]
    if trial::draws() { return }
    let app = NSApplication::sharedApplication(m);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(m), init] };
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let (Some(b), Some(png)) = (status.button(m), to_png(&status_icon(20.0), 2.0)) {
        if let Some(img) = NSImage::initWithData(<NSImage as objc2::AnyThread>::alloc(), &NSData::from_vec(png)) { img.setSize(NSSize::new(20.0, 20.0)); b.setImage(Some(&img)) }
        b.setToolTip(Some(&NSString::from_str("Sanzhi 三只")));
        unsafe { b.setTarget(Some(&target)); b.setAction(Some(sel!(statusClicked:))) };
    }
    let dir = std::env::var("SANZHI_DATA").map(Into::into).unwrap_or_else(|_| {
        // The test app has its own words and its own key.
        if cfg!(feature = "try") { std::env::temp_dir().join("Sanzhi try") } else { std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/Sanzhi") }
    });
    let allowed = CGPreflightScreenCaptureAccess();
    let store = Store::open(dir);
    let (key, key_name) = keys::Key::load(&store.setting()).or(match keys::DEFAULT { keys::Key::Modifier(c) => keys::Key::modifier(c), k => Some((k, String::new())) }).unwrap();
    APP.with(|a| *a.borrow_mut() = Some(App {
        store, on: false, allowed, target, status, monitor: None, moved: Instant::now(), last: NSPoint::new(0.0, 0.0), speed: 0.0, from: NSPoint::new(0.0, 0.0), stirred: false, timer: None,
        waiting: None, again: false, hit: None, asked: None, sentence: None, reading: None, awake: None, scrolled: None, seq: 0, slow: (0, 'P'), spare: None, offs: 0,
        key, key_name, hotkey: keys::HotKey::new(key), tap: Default::default(), recording: false, note: "", toast: None,
        reader: None, translator: None, turn: 0, pop: None, menu: None, practice: None, voice: None,
    }));
    #[cfg(feature = "try")]
    if trial::starts(&app) { return }
    if !allowed { after(Duration::from_millis(600), false, open_menu); }
    show_state(false);
    let f = RcBlock::new(|e: std::ptr::NonNull<NSEvent>| flags(unsafe { e.as_ref() }));
    let _modifiers = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::FlagsChanged, &f);
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let f = RcBlock::new(|_: std::ptr::NonNull<NSNotification>| page_moved());
    let _apps = unsafe { [NSWorkspaceDidActivateApplicationNotification, NSWorkspaceActiveSpaceDidChangeNotification].map(|n| center.addObserverForName_object_queue_usingBlock(Some(n), None, None, &f)) };
    app.run();
}
