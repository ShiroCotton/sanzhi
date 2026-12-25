//! Tests that need a real Windows screen. Not a part of the app that people download.
//!   --render <folder>                      pictures of every panel, in three sizes
//!   --drive <script> <folder> <Sanzhi.exe> moves the mouse and presses keys like a person, and measures how long a card takes

use crate::scenes::{self, *};
use crate::store::{Saved, Store};
use crate::ui::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::{ProcessStatus::*, Threading::*};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::{PCWSTR, w};

pub fn main() -> bool {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("--render") => render(&a[2]),
        Some("--drive") => drive(&std::fs::read_to_string(&a[2]).unwrap(), Path::new(&a[3]), &a[4]),
        _ => return false,
    }
    forget();
    true
}

fn render(dir: &str) {
    let put = |n: &str, s: &Scene| for u in [1.0, 1.5, 2.0] { if let Some(d) = to_png(s, u, 1.0) { let _ = std::fs::write(format!("{dir}/{n}-{}.png", (u * 100.0) as u32), d); } };
    let w = |t: &str, p: &str, m: &str, parts: &[(&str, &str)]| Word { text: t.into(), pinyin: p.into(), meaning: m.into(), parts: parts.iter().map(|x| (x.0.into(), x.1.into())).collect() };
    put("popup", &popup(&w("睡觉", "shuìjiào", "to go to bed, to sleep", &[("睡", "to sleep, to sleep on"), ("觉", "a nap, a sleep")]), false, &Sentence::Off).0);
    put("popup-saved", &popup(&w("公园", "gōngyuán", "park (for public recreation), a public garden with trees, grass and paths", &[("公", "public, collectively owned, common"), ("园", "land used for growing plants, site used for public recreation")]), true, &Sentence::Off).0);
    put("popup-new-word", &popup(&w("喂狗", "wèigǒu", "", &[("喂", "to feed (somebody or some animal)"), ("狗", "dog")]), false, &Sentence::Off).0);
    let r: Vec<(String, String, String)> = [("散步", "sànbù", "to take a walk, to go for a walk"), ("温柔", "wēnróu", "gentle and soft, tender, sweet")].iter().map(|x| (x.0.into(), x.1.into(), x.2.into())).collect();
    let m = MenuState { key: "Left Ctrl", recording: false, note: "", on: true, allowed: true, today: 14, recent: &r, due: 8, saved: 9 };
    put("menu", &menu(&m));
    put("menu-off", &menu(&MenuState { on: false, today: 0, recent: &[], due: 0, saved: 0, ..m }));
    put("menu-key", &menu(&MenuState { recording: true, note: "Press one key alone, like Ctrl, or a combination, like Alt + S. Esc to cancel.", ..m }));
    put("toast", &scenes::toast(true));
    put("tray", &status_icon(16.0));
    let v = Saved { text: "散步".into(), pinyin: "sànbù".into(), meaning: "to take a walk, to go for a walk".into(), step: 0, due: 0 };
    put("practice-ask", &practice(Card::Ask(&v), 1, 4));
    put("practice-answer", &practice(Card::Answer(&v), 2, 4));
    put("practice-done", &practice(Card::Done(4), 4, 4));
}

// The mouse and the keyboard, as a person uses them

fn send(i: INPUT) { unsafe { SendInput(&[i], size_of::<INPUT>() as i32); } }
fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: i32) { send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: x, dy: y, mouseData: data as u32, dwFlags: flags, ..Default::default() } } }) }
fn to(x: i32, y: i32) {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let part = |v: i32, all: i32| (v as i64 * 65536 + all as i64 - 1).div_euclid(all as i64) as i32;
    mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, part(x, w), part(y, h), 0)
}
fn here() -> (i32, i32) { let mut p = POINT::default(); let _ = unsafe { GetCursorPos(&mut p) }; (p.x, p.y) }
fn click() { mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0); pause(40); mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0) }
fn key(scan: u16, extended: bool, up: bool) {
    let f = KEYEVENTF_SCANCODE | if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) } | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: scan, dwFlags: f, ..Default::default() } } })
}
fn pause(ms: u64) { std::thread::sleep(Duration::from_millis(ms)) }

// What is on the screen

fn windows(class: PCWSTR) -> Vec<HWND> {
    let (mut all, mut last) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } { all.push(h); last = Some(h) }
    all
}
fn place(h: HWND) -> RECT { let mut r = RECT::default(); let _ = unsafe { GetWindowRect(h, &mut r) }; r }
fn scale(h: HWND) -> f64 { unsafe { GetDpiForWindow(h) as f64 / 96.0 } }
/// The visible panel of this kind: the card is 344 points wide, King's panel 372.
fn panel(wide: f64) -> Option<(HWND, RECT)> {
    windows(w!("SanzhiPanel")).into_iter().filter(|h| unsafe { IsWindowVisible(*h).as_bool() }).map(|h| (h, place(h))).find(|(h, r)| ((r.right - r.left) as f64 / scale(*h) - wide).abs() < 2.0)
}
fn card() -> Option<RECT> { panel(344.0).map(|p| p.1) }
/// The words of the test page and where they are. The page writes that into its title.
fn words() -> Vec<(String, i32, i32)> { page().map(|p| p.1).unwrap_or_default() }
/// The words that a person can see and point at: whole, not under the card, and the page stands still.
fn free_words() -> Vec<(String, i32, i32)> {
    let mut last = vec![];
    for _ in 0..40 { let w = words(); if w == last { break } last = w; pause(120) }
    let Some((p, all)) = page() else { return vec![] };
    let (r, edge, under) = (place(p), (32.0 * scale(p)) as i32, card());
    all.into_iter().filter(|w| w.2 > r.top + edge * 2 && w.2 < r.bottom - edge && !under.is_some_and(|c| w.1 > c.left - edge && w.1 < c.right + edge && w.2 > c.top - edge / 2 && w.2 < c.bottom + edge / 2)).collect()
}
fn page() -> Option<(HWND, Vec<(String, i32, i32)>)> {
    let mut t = [0u16; 4096];
    for h in windows(w!("Chrome_WidgetWin_1")) {
        let n = unsafe { GetWindowTextW(h, &mut t) } as usize;
        let s = String::from_utf16_lossy(&t[..n]);
        if let Some(s) = s.strip_prefix("sanzhi ") {
            return Some((h, s.split(' ').filter_map(|w| { let (w, p) = w.split_once(':')?; let (x, y) = p.split_once(',')?; Some((w.into(), x.parse().ok()?, y.parse().ok()?)) }).collect()));
        }
    }
    None
}
fn find(word: &str) -> (i32, i32) { words().into_iter().find(|w| w.0 == word).map(|w| (w.1, w.2)).unwrap_or_else(|| panic!("{word} is not on the page: {:?}", words())) }

fn shot(file: &Path) {
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let b = crate::screen::Bitmap::new(w, h).unwrap();
        let s = GetDC(None);
        let _ = BitBlt(b.dc, 0, 0, w, h, Some(s), 0, 0, SRCCOPY);
        // The cursor is not in the picture by itself.
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        if GetCursorInfo(&mut c).is_ok() { let _ = DrawIconEx(b.dc, c.ptScreenPos.x, c.ptScreenPos.y, c.hCursor.into(), 0, 0, 0, None, DI_NORMAL); }
        ReleaseDC(None, s);
        let px: Vec<u8> = b.bytes().chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]]).collect();
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file).unwrap()), w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

/// A hand slows down before it stops.
fn glide(x: i32, y: i32, ms: u64, mut see: impl FnMut()) {
    let (a, b) = here();
    let start = Instant::now();
    loop {
        let t = (start.elapsed().as_secs_f64() * 1000.0 / ms.max(1) as f64).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        to(a + ((x - a) as f64 * e).round() as i32, b + ((y - b) as f64 * e).round() as i32);
        see();
        if t >= 1.0 { return }
        pause(8);
    }
}
/// Goes to a word and waits for a card at another place. How long after the cursor arrived, and in which word it was read as.
fn visit(word: &str, ms: u64, store: &Path) -> Option<(i64, String)> {
    let (x, y) = find(word);
    let before = card();
    let start = Instant::now();
    let mut seen = None;
    let mut look = || if seen.is_none() { let c = card(); if c.is_some() && c != before { seen = Some(start.elapsed()) } };
    glide(x, y, ms, &mut look);
    let arrived = start.elapsed();
    while start.elapsed() < arrived + Duration::from_secs(4) { look(); std::hint::spin_loop(); std::thread::sleep(Duration::from_micros(500)); if seen_now(&before) { break } }
    look();
    let seen = seen?;
    pause(780);
    // A word counts after its card was open for 0.7 seconds. A card for a word on the way can come first, so wait a little more.
    let read = || Store::open(store.into()).today.last().map(|t| t.0.clone()).unwrap_or_default();
    for _ in 0..12 { if read() == word { break } pause(50) }
    Some((seen.as_millis() as i64 - arrived.as_millis() as i64, read()))
}
fn seen_now(before: &Option<RECT>) -> bool { let c = card(); c.is_some() && c != *before }

fn button_of(act: &str, store: &Path) -> Option<(i32, i32)> {
    let s = Store::open(store.into());
    let cotton = windows(w!("SanzhiPractice")).pop();
    let (h, scene) = match act {
        "Speak" | "Show" | "Again" | "GotIt" | "Close" if cotton.is_some() => {
            let v = Saved { text: "散步".into(), pinyin: "a".into(), meaning: "b".into(), step: 0, due: 0 };
            (cotton?, practice(match act { "Show" => Card::Ask(&v), "Close" => Card::Done(1), _ => Card::Answer(&v) }, 1, 1))
        }
        "Save" | "Speak" => (panel(344.0)?.0, popup(&Word { text: "好".into(), pinyin: "a".into(), meaning: "b".into(), parts: vec![] }, false, &Sentence::Off).0),
        _ => {
            let key = crate::keys::Key::load(&s.setting()).map_or(crate::keys::DEFAULT.1.to_string(), |k| k.1);
            (panel(372.0)?.0, menu(&MenuState { key: &key, recording: false, note: "", on: true, allowed: true, today: s.today.len(), recent: &s.today, due: s.due().len(), saved: s.words.len() }))
        }
    };
    let r = scene.buttons.iter().find(|b| format!("{:?}", b.1) == act)?.0;
    let mut p = POINT::default();
    let _ = unsafe { ClientToScreen(h, &mut p) };
    Some((p.x + ((r.origin.x + r.size.width / 2.0) * scale(h)) as i32, p.y + ((r.origin.y + r.size.height / 2.0) * scale(h)) as i32))
}

fn use_of(name: &str) -> String {
    let Some(h) = windows(w!("SanzhiMain")).pop() else { return format!("{name}: Sanzhi is not running") };
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(h, Some(&mut id));
        let Ok(p) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, id) else { return "no access".into() };
        let cpu = || { let mut t = [FILETIME::default(); 4]; let [a, b, c, d] = &mut t; let _ = GetProcessTimes(p, a, b, c, d); let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 10_000.0; f(t[2]) + f(t[3]) };
        let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(p, &mut m as *mut _ as _, m.cb);
        let (a, t) = (cpu(), Instant::now());
        pause(1000);
        let busy = (cpu() - a) / t.elapsed().as_secs_f64() / 10.0;
        let _ = CloseHandle(p);
        let mb = |b: usize| b as f64 / 1_048_576.0;
        format!("{name}: {:.0} MB in RAM, {:.0} MB its own, most {:.0} MB, {busy:.1}% of one core now", mb(m.WorkingSetSize), mb(m.PrivateUsage), mb(m.PeakWorkingSetSize))
    }
}

/// The size of everything on the first monitor, 100 to 200 percent. The settings app uses the same call.
fn set_scale(percent: i32) {
    #[repr(C)]
    struct Get { head: DISPLAYCONFIG_DEVICE_INFO_HEADER, least: i32, now: i32, most: i32 }
    #[repr(C)]
    struct Set { head: DISPLAYCONFIG_DEVICE_INFO_HEADER, step: i32 }
    unsafe {
        let (mut np, mut nm) = (0, 0);
        let _ = GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm);
        let (mut p, mut m) = (vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize]);
        let e = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, p.as_mut_ptr(), &mut nm, m.as_mut_ptr(), None);
        if p.is_empty() { return println!("scale: no monitor ({e:?})") }
        let head = |t: i32, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(t), size: size as u32, adapterId: p[0].sourceInfo.adapterId, id: p[0].sourceInfo.id };
        let mut g = Get { head: head(-3, size_of::<Get>()), least: 0, now: 0, most: 0 };
        let a = DisplayConfigGetDeviceInfo(&mut g.head);
        let steps = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
        let want = steps.iter().position(|s| *s == percent).unwrap() as i32 + g.least;
        let s = Set { head: head(-4, size_of::<Set>()), step: want };
        let b = DisplayConfigSetDeviceInfo(&s.head);
        pause(1500);
        println!("scale {percent}: from {} to {}, now {} (answers {a} {b}), {} dpi", g.least, g.most, want, GetDpiForSystem());
    }
}

static WORK: AtomicBool = AtomicBool::new(false);
fn drive(script: &str, out: &Path, app: &str) {
    let store = std::path::PathBuf::from(std::env::var_os("SANZHI_DATA").expect("SANZHI_DATA"));
    let mut times: Vec<(i64, bool)> = vec![];
    let now = crate::page::clock;
    let mut dice = 7u32;
    for l in script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        match f[0] {
            "say" => println!("\n{}", &l[4..]),
            "wait" => pause(n(1) as u64),
            "screen" => unsafe {
                let m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, dmPelsWidth: n(1) as u32, dmPelsHeight: n(2) as u32, dmFields: DM_PELSWIDTH | DM_PELSHEIGHT, ..Default::default() };
                println!("screen {} {}: {:?}", n(1), n(2), ChangeDisplaySettingsW(Some(&m), CDS_TYPE(0)));
                pause(1500);
            },
            "scale" => set_scale(n(1) as i32),
            "key" => { key(0x1D, f.get(1) == Some(&"right"), false); pause(60); key(0x1D, f.get(1) == Some(&"right"), true) }
            // Scan codes, all down and all up again.
            "keys" => { let k: Vec<u16> = f[1..].iter().map(|k| u16::from_str_radix(k, 16).unwrap()).collect(); for c in &k { key(*c, false, false); pause(30) } for c in k.iter().rev() { key(*c, false, true); pause(30) } }
            "to" => { glide(n(1) as i32, n(2) as i32, n(3) as u64, || {}); pause(30) }
            "wheel" => for _ in 0..n(1).abs() { mouse(MOUSEEVENTF_WHEEL, 0, 0, if n(1) < 0 { -120 } else { 120 }); pause(20) },
            "click" => click(),
            "shot" => shot(&out.join(format!("{}.png", f[1]))),
            "ram" => println!("{}", use_of(&l[4..])),
            "again" => { let _ = std::process::Command::new(app).spawn(); pause(900) }
            "press" => match button_of(f[1], &store) { Some((x, y)) => { glide(x, y, 200, || {}); pause(60); click(); pause(250) } None => println!("no button {}", f[1]) },
            // One word: how long did it take, and was it the right one.
            "on" => match visit(f[1], n(2) as u64, &store) { Some((ms, read)) => println!("{}: {ms} ms, {}", f[1], if read == f[1] { "right".into() } else { format!("WRONG WORD, {read}") }), None => println!("{}: NO CARD", f[1]) },
            // Many words, in any order. `wheel` scrolls before each one.
            "tour" => {
                let before = times.len();
                for k in 0..n(1) {
                    if f.get(2) == Some(&"wheel") { mouse(MOUSEEVENTF_WHEEL, 0, 0, if k % 6 < 3 { -120 } else { 120 }); pause(260) }
                    let all = free_words();
                    if all.is_empty() { println!("  no word is free"); continue }
                    dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let (x, y) = here();
                    let w = &all[(dice >> 8) as usize % all.len()];
                    if (w.1 - x).abs() < 40 && (w.2 - y).abs() < 20 { continue }
                    match visit(&w.0, 120 + (dice >> 20) as u64 % 220, &store) { Some((ms, read)) => { if read != w.0 { println!("  {:.1} {} at {},{}: WRONG WORD, {read}", now(), w.0, w.1, w.2) } times.push((ms, read == w.0)) } None => println!("  {:.1} {} at {},{}: NO CARD", now(), w.0, w.1, w.2) }
                }
                let mut t: Vec<i64> = times[before..].iter().map(|t| t.0).collect();
                t.sort();
                if !t.is_empty() { println!("{} words, {} right. After the cursor arrived: middle {} ms, 9 of 10 under {} ms, slowest {} ms", t.len(), times[before..].iter().filter(|t| t.1).count(), t[t.len() / 2], t[t.len() * 9 / 10], t[t.len() - 1]) }
            }
            // Rests next to the page, and then lands on a word in one step.
            "jump" => {
                let mut t = vec![];
                for _ in 0..n(1) {
                    to(1500, 900);
                    pause(700);
                    let all = free_words();
                    if all.is_empty() { println!("  no word is free"); continue }
                    dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let w = &all[(dice >> 8) as usize % all.len()];
                    let start = Instant::now();
                    to(w.1, w.2);
                    while card().is_none() && start.elapsed() < Duration::from_secs(3) { pause(1) }
                    if card().is_none() { println!("  {:.1} {} at {},{}: NO CARD", now(), w.0, w.1, w.2) }
                    t.push(start.elapsed().as_millis());
                }
                t.sort();
                if !t.is_empty() { println!("{} jumps: middle {} ms, 9 of 10 under {} ms, slowest {} ms", t.len(), t[t.len() / 2], t[t.len() * 9 / 10], t[t.len() - 1]) }
            }
            // Other programs that keep this many cores busy. 0 stops them.
            "busy" => {
                WORK.store(false, Relaxed);
                pause(50);
                WORK.store(true, Relaxed);
                for _ in 0..n(1) { std::thread::spawn(|| while WORK.load(Relaxed) { std::hint::spin_loop() }); }
            }
            // Leaves the word: how long until the card is gone.
            "away" => {
                let r = card();
                glide(n(1) as i32, n(2) as i32, 200, || {});
                let t = Instant::now();
                while card().is_some() && t.elapsed() < Duration::from_secs(3) { pause(2) }
                println!("the card {} went away after {} ms", if r.is_some() { "" } else { "(there was none)" }, t.elapsed().as_millis());
            }
            "store" => for f in ["today.tsv", "words.tsv", "key.tsv"] { println!("{f}: {:?}", std::fs::read_to_string(store.join(f)).unwrap_or_default()) },
            "windows" => { for h in windows(w!("SanzhiPanel")) { println!("panel {:?} visible {}", place(h), unsafe { IsWindowVisible(h).as_bool() }) } }
            x => println!("unknown step {x}"),
        }
    }
}
