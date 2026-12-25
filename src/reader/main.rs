//! sanzhi-reader: started by Sanzhi when the cursor rests on something, quits after a short idle time.
//! In:  W number x y           the word here, from memory, at once
//!      X                      the page is scrolling, known places are wrong until the next request below
//!      G|H|C|P|S number x y  display(x y w h id)  main screen height  parent pid
//!        G = read here, H = the cursor rests here, so look again when nothing was found, C = is this word still here, P = only read ahead, S = the sentence here
//! Out: W|w number x y w h word pinyin meaning parts  |  N|n number (nothing here)
//!      S number sentence  |  R (more was read)  |  E number error
//!      Capital letters answer W and S. Small letters answer G, H, C and a sentence that was not found.

mod dict;
mod lines;
mod page;
mod screen;
mod split;

use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use page::{Known, Page, Req};
use screen::Screen;
use std::io::{BufRead, Write};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(600);

fn parse(l: &str) -> Option<Req> {
    let mut f = l.split_whitespace();
    let kind = f.next()?.chars().next()?;
    let mut n: Vec<f64> = f.filter_map(|x| x.parse().ok()).collect();
    n.resize(10, 0.0);
    Some(Req { kind, seq: n[0] as u32, p: CGPoint::new(n[1], n[2]),
        display: CGRect::new(CGPoint::new(n[3], n[4]), CGSize::new(n[5], n[6])), id: n[7] as u32, main: n[8], hide: n[9] as i32, unit: 1.0 })
}

unsafe extern "C" { fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize; }

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    if writeln!(o, "{line}").and_then(|_| o.flush()).is_err() { std::process::exit(0) }
}

/// The word under a point, from memory only.
fn word(k: &Known, kind: char, seq: u32, p: CGPoint) -> Option<String> {
    let (l, r, b) = k.word(p)?;
    let w = dict::describe(&l.chars, r);
    let parts: Vec<String> = w.parts.iter().map(|(c, m)| format!("{c}={m}")).collect();
    Some(format!("{kind}\t{seq}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{}", b.origin.x, b.origin.y, b.size.width, b.size.height, w.text, w.pinyin, w.meaning, parts.join("\u{1f}")))
}

fn work(scr: &mut Screen, page: &mut Page, q: &Req) -> Result<Option<String>, String> {
    if !page.enter(q) { return Ok(None) }
    // Known words can be shown again now, before anything new is read.
    if page.refresh(scr, q)? { say("R") }
    match q.kind {
        'P' => { page.look(scr, q, false)?; Ok(None) }
        'S' => Ok(lines::sentence(&page.wide(scr, q)?, q.p).map(|s| format!("S\t{}\t{s}", q.seq))),
        kind => { page.look(scr, q, kind == 'H')?; Ok(word(&page.lock(), 'w', q.seq, q.p)) }
    }
}

/// Tells macOS that a person is waiting for this thread.
fn hurry() {
    unsafe extern "C" { fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32; }
    unsafe { pthread_set_qos_class_self_np(0x21, 0); }
}

/// The place to read ahead around, once the word under the cursor is answered.
#[derive(Default)]
struct Next { around: Mutex<Option<Req>>, bell: Condvar }

/// Three threads. This one reads the word under the cursor, and is never busy with anything else.
/// The second one answers hovers from memory at once. The third one reads the text around the cursor ahead.
fn serve() {
    hurry();
    let mut page = Page::default();
    let (tx, rx) = channel::<Req>();
    let known = page.known.clone();
    std::thread::spawn(move || {
        hurry();
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Some(q) = parse(&l) else { continue };
            match q.kind {
                'W' => { let out = autoreleasepool(|_| word(&known.lock().unwrap(), 'W', q.seq, q.p)); say(&out.unwrap_or_else(|| format!("N\t{}", q.seq))) }
                'X' => known.lock().unwrap().moves += 1,
                _ => { if q.kind != 'C' { screen::stop() } let _ = tx.send(q); }
            }
        }
        std::process::exit(0)
    });
    // Loading Apple's text reader takes the longest. Do it while the list of screens is on its way.
    let warm = std::thread::spawn(|| { hurry(); autoreleasepool(|_| screen::warm()) });
    let mut scr = Screen::new();
    let _ = autoreleasepool(|_| scr.content());
    let _ = warm.join();
    let next = Arc::new(Next::default());
    let (n, known) = (next.clone(), page.known.clone());
    std::thread::spawn(move || read_ahead(&n, Page { known, check_at: None }));
    let mut last: Option<Req> = None;
    loop {
        let due = page.check_at.map(|t| t.saturating_duration_since(Instant::now()));
        let mut q = match rx.recv_timeout(due.unwrap_or(IDLE)) { Ok(q) => Some(q), Err(_) if due.is_some() => None, Err(_) => return };
        // Only the newest request counts, but a sentence request is never dropped for a hover.
        while let Ok(b) = rx.try_recv() { if !q.as_ref().is_some_and(|a| a.kind == 'S' && b.kind != 'S') { q = Some(b) } }
        match q {
            Some(q) => {
                match autoreleasepool(|_| work(&mut scr, &mut page, &q)) {
                    // R too: the cursor may be on another word by now.
                    Ok(Some(s)) => { say(&s); if q.kind != 'S' { say("R") } }
                    Ok(None) => { if q.kind != 'P' { say(&format!("n\t{}", q.seq)) } if q.kind != 'C' { say("R") } }
                    Err(e) => say(&format!("E\t{}\t{e}", q.seq)),
                }
                last = Some(q);
            }
            None => if last.as_ref().is_some_and(|q| autoreleasepool(|_| page.check(&mut scr, q)) == Ok(true)) { say("R") },
        }
        screen::WANTED.store(false, Relaxed);
        *next.around.lock().unwrap() = last;
        next.bell.notify_one();
    }
}

fn read_ahead(next: &Next, mut page: Page) {
    let mut scr = Screen::new();
    loop {
        let mut around = next.around.lock().unwrap();
        while around.is_none() || screen::WANTED.load(Relaxed) { around = next.bell.wait(around).unwrap() }
        let q = around.unwrap();
        drop(around);
        if autoreleasepool(|_| page.ahead(&mut scr, &q)) { say("R"); continue }
        // Something more important came in, so try again after it. Or all is read.
        if screen::WANTED.load(Relaxed) { continue }
        let mut around = next.around.lock().unwrap();
        if around.is_some_and(|a| a.seq == q.seq) { *around = None }
        drop(around);
        // Everything is read: give the working memory back to macOS.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0); }
    }
}

fn main() {
    #[cfg(feature = "try")]
    if words() { return }
    serve()
}

/// Test: the words in a line of text, without a screen. sanzhi-reader --words <line> <line>
#[cfg(feature = "try")]
fn words() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_none_or(|a| a != "--words") { return false }
    for s in &args[2..] {
        let l: Vec<char> = s.chars().collect();
        let (mut i, mut out) = (0, vec![]);
        while i < l.len() {
            let Some(r) = dict::word_at(&l, i) else { i += 1; continue };
            i = r.end.max(i + 1);
            let w = dict::describe(&l, r);
            out.push(format!("{} [{}] {}", w.text, w.pinyin, w.meaning));
            out.extend(w.parts.iter().map(|(c, m)| format!("  {c} {m}")));
        }
        println!("{}\n", out.join("\n"));
    }
    true
}
