//! Tests that need a real screen. Not a part of the app that people download: ./build.sh try
//!   --self-test <file>  presses the keys through the real app
//!   --live <file>       plays a made-up cursor over the window of another program and measures how long a card takes
//!   --bench <file>      measures the reader alone
//!   --render <folder>   pictures of every panel, and the icon
//! SANZHI_TRACE=<file> writes down when things happen, never the text.

use super::*;
use std::cell::Cell;
use std::sync::OnceLock;

fn arg(n: usize) -> String { std::env::args().nth(n).unwrap_or_default() }

/// Pictures need no window.
pub fn draws() -> bool {
    if arg(1) != "--render" { return false }
    render(&arg(2));
    true
}
/// True: the test ran and the app can close. The others go on inside the running app.
pub fn starts(app: &NSApplication) -> bool {
    match arg(1).as_str() {
        "--bench" => bench(app),
        "--page" => show_page(app),
        "--live" => { after(Duration::from_millis(300), false, live); app.run() }
        "--self-test" => { after(Duration::from_millis(500), false, self_test); return false }
        _ => return false,
    }
    true
}

pub fn note(m: impl FnOnce() -> String) {
    static LOG: OnceLock<Option<(std::fs::File, Instant)>> = OnceLock::new();
    let log = LOG.get_or_init(|| std::env::var("SANZHI_TRACE").ok().and_then(|p| std::fs::File::create(p + ".app").ok()).map(|f| (f, Instant::now())));
    if let Some((f, t)) = log { let mut f = f; let _ = writeln!(f, "{:.3} {}", t.elapsed().as_secs_f64(), m()); }
}
/// The reader writes its times to the same place.
pub fn notes() -> Stdio {
    std::env::var_os("SANZHI_TRACE").and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()).map_or(Stdio::null(), Stdio::from)
}

thread_local! {
    static FAKE: Cell<Option<NSPoint>> = const { Cell::new(None) };
    static TRAIL: RefCell<Vec<(Instant, NSPoint)>> = const { RefCell::new(Vec::new()) };
}
/// The live test plays its own cursor, so it never moves the user's.
pub fn mouse() -> NSPoint { FAKE.get().unwrap_or_else(NSEvent::mouseLocation) }
pub fn trail(p: NSPoint) { TRAIL.with_borrow_mut(|t| { if t.len() > 400 { t.drain(..200); } t.push((Instant::now(), p)) }) }
/// How long the cursor has been on this place without leaving it.
pub fn on_it_for(at: NSRect) {
    note(|| format!("     on it for {:.0} ms", TRAIL.with_borrow(|t| t.iter().rev().take_while(|(_, p)| inside(grow(at, 1.5), *p)).last().map_or(0.0, |(t, _)| t.elapsed().as_secs_f64() * 1000.0))))
}

/// Draws every panel to an image file, to check the design without clicking through the app.
fn render(dir: &str) {
    let put = |n: &str, s: &Scene| if let Some(d) = to_png(s, 2.0) { let _ = std::fs::write(format!("{dir}/{n}.png"), d); };
    let w = |t: &str, p: &str, m: &str, parts: &[(&str, &str)]| Word { text: t.into(), pinyin: p.into(), meaning: m.into(), parts: parts.iter().map(|x| (x.0.into(), x.1.into())).collect() };
    let sleep = w("睡觉", "shuìjiào", "to go to bed, to sleep", &[("睡", "to sleep, to sleep on"), ("觉", "a nap, a sleep")]);
    put("popup", &popup(&sleep, false, &Sentence::Off).0);
    put("popup-sentence", &popup(&sleep, true, &Sentence::Ready("Shiro is very smart, Cotton likes sleeping the most, and King is big and gentle.".into())).0);
    put("popup-new-word", &popup(&w("喂狗", "wèigǒu", "", &[("喂", "to feed (somebody or some animal)"), ("狗", "dog")]), false, &Sentence::NeedsDownload).0);
    let r: Vec<(String, String, String)> = [("散步", "sànbù", "to take a walk, to go for a walk"), ("温柔", "wēnróu", "gentle and soft, tender, sweet")].iter().map(|x| (x.0.into(), x.1.into(), x.2.into())).collect();
    put("menu", &menu(&MenuState { key: "Left ⌃ Control", recording: false, note: "", on: true, allowed: true, today: 14, recent: &r, due: 8, saved: 9 }));
    put("menu-off", &menu(&MenuState { key: "Left ⌃ Control", recording: false, note: "", on: false, allowed: true, today: 0, recent: &[], due: 0, saved: 0 }));
    put("menu-permission", &menu(&MenuState { key: "Left ⌃ Control", recording: false, note: "", on: true, allowed: false, today: 0, recent: &[], due: 0, saved: 0 }));
    put("menu-key", &menu(&MenuState { key: "", recording: true, note: "Press one key alone, like ⌃, or a combination, like ⌥ S. Esc to cancel.", on: true, allowed: true, today: 14, recent: &r, due: 8, saved: 9 }));
    put("toast", &scenes::toast(true));
    // Same size as a real strip, so the reader loads everything it needs for one.
    let mut warm = Scene::new(1710.0, 110.0);
    warm.fill(rect(0.0, 0.0, 1710.0, 110.0), 0.0, WHITE);
    for k in 0..3 { warm.text(40.0, 8.0 + k as f64 * 34.0, 900.0, "学习中文需要时间，但是很有意思。Hello", text(16.0, INK)); }
    put("warm", &warm);
    let v = store::Saved { text: "散步".into(), pinyin: "sànbù".into(), meaning: "to take a walk, to go for a walk".into(), step: 0, due: 0 };
    put("practice-ask", &practice(Card::Ask(&v), 1, 4));
    put("practice-answer", &practice(Card::Answer(&v), 2, 4));
    put("practice-done", &practice(Card::Done(4), 4, 4));
    let mut icon = Scene::new(1024.0, 1024.0);
    let full = |n: &str| -> &'static [u8] { std::fs::read(format!("assets/full/{n}.png")).unwrap_or_default().leak() };
    app_icon(&mut icon, [full("shiro"), full("cotton"), full("king")]);
    if let Some(d) = to_png(&icon, 1.0) { let _ = std::fs::write(format!("{dir}/icon.png"), d); }
}

const A: [&str; 12] = ["我的狗喜欢在公园里散步，每天早上都要出去。", "图书馆下午五点关门，请先还书。", "今天的天气非常好，我们一起去吃饭吧。", "如果明天下雨，我们就在家看电影。",
    "他昨天晚上睡觉睡得很晚，现在还没起床。", "这张照片是去年夏天拍的，真好看。", "学习中文需要时间，但是很有意思。", "请检查一下你的作业，看看是否正确。",
    "小狗在旁边等着，它非常聪明也很温柔。", "你可以坐地铁去，或者骑自行车。", "明天下午三点开会，请大家准备好材料。", "这家餐厅的菜很好吃，价格也不贵。"];
fn sentence(k: usize) -> Vec<char> {
    let (a, b) = (A[k % 12].split_once('，').unwrap().0, A[(k * 5 + k / 12 * 7 + 4) % 12].split_once('，').unwrap().1);
    format!("{a}，{b}").chars().collect()
}
/// Test text, scrolled `up`.
fn page(up: f64) -> Scene {
    let st = text(16.0, INK).hanzi();
    let mut s = Scene::new(760.0, 520.0);
    s.fill(rect(0.0, 0.0, 760.0, 520.0), 0.0, WHITE);
    for k in 0..40 { s.text(200.0, 30.0 + k as f64 * 38.0 - up, 540.0, &sentence(k).iter().collect::<String>(), st); }
    // A side column that does not scroll.
    s.fill(rect(0.0, 0.0, 170.0, 520.0), 0.0, SOFT);
    for k in 0..8 { s.text(20.0, 40.0 + k as f64 * 50.0, 140.0, &sentence(k + 13)[..6].iter().collect::<String>(), st); }
    s
}

/// The test text in a program of its own, like a browser next to Sanzhi. Each line on stdin is a scroll position.
fn show_page(app: &NSApplication) {
    let w = panel(mtm(), page(0.0), NSPoint::new(120.0, 200.0), true);
    w.setLevel(NSNormalWindowLevel);
    w.orderFrontRegardless();
    let view = w.contentView().and_then(|v| v.downcast::<Canvas>().ok()).unwrap();
    view.display();
    println!("ready");
    let (tx, rx) = std::sync::mpsc::channel::<f64>();
    std::thread::spawn(move || { for l in std::io::stdin().lock().lines().map_while(Result::ok) { let _ = tx.send(l.parse().unwrap_or(0.0)); } std::process::exit(0) });
    after(Duration::from_millis(5), true, move || while let Ok(up) = rx.try_recv() { view.show(page(up)); view.display() });
    app.run();
}

/// The whole way, as in daily use: a made-up cursor moves over another program's window, and the clock stops when the card is up.
fn live() {
    let out = arg(2);
    // A copy outside the app: macOS leaves out every window of Sanzhi itself when it takes a picture.
    let other = format!("{out}.page");
    std::fs::copy(std::env::current_exe().unwrap(), &other).unwrap();
    let mut child = Command::new(&other).arg("--page").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut scroll = child.stdin.take().unwrap();
    let wait = |ms: u64| NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(ms as f64 / 1000.0));
    let _ = BufReader::new(child.stdout.take().unwrap()).read_line(&mut String::new());
    wait(300);
    let st = text(16.0, INK).hanzi();
    let spot = |k: usize, c: usize, up: f64| NSPoint::new(120.0 + 200.0 + width(&sentence(k)[..c].iter().collect::<String>(), st) + 7.0, 200.0 + 520.0 - (30.0 + k as f64 * 38.0 - up + 12.0));
    let go = |p: NSPoint| { FAKE.set(Some(p)); mouse_moved() };
    let shown = |k: usize, c: usize| with(|a| a.pop.as_ref().is_some_and(|o| o.word.text.contains(sentence(k)[c]) && o.panel.isVisible())) == Some(true);
    let missed = std::cell::RefCell::new(Vec::<String>::new());
    let start = Instant::now();
    // Milliseconds from the moment the cursor is on the word until the card is up.
    let until = |k: usize, c: usize| { let t = Instant::now(); while !shown(k, c) && t.elapsed() < Duration::from_secs(2) { wait(1) }
        let ms = t.elapsed().as_millis();
        if ms > 100 { missed.borrow_mut().push(format!("line {k} {}: {ms} ms, at {:.1} s", sentence(k)[c], start.elapsed().as_secs_f64())) }
        t.elapsed().as_secs_f64() * 1000.0 };
    let mut log = String::new();
    let mut say = |name: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); let miss = v.iter().filter(|x| **x > 1999.0).count(); log += &format!("{name}: middle {:.0} ms, slowest {:.0} ms, {} words, {miss} missed\n", v[v.len() / 2], v[v.len() - 1], v.len()); let _ = std::fs::write(format!("{out}.part"), &log); };
    go(spot(5, 2, 0.0));
    switch(false);
    listen(false); // Only the made-up cursor counts.
    say("first word after the key", vec![until(5, 2)]);
    wait(1500);
    // To the right of the text, where no card reaches.
    let far = NSPoint::new(120.0 + 745.0, 200.0 + 15.0);
    let test = |name: &str, up: f64, slow: bool, say: &mut dyn FnMut(&str, Vec<f64>)| {
        let from = (up / 38.0).ceil() as usize;
        let v = (0..20).map(|j| {
            let (k, c) = (from + (j * 5 + 2) % 11, 1 + j % 4);
            let p = spot(k, c, up);
            // Away first, so every word starts without a card.
            go(far); wait(260);
            if slow { for d in (1..=12).rev() { go(NSPoint::new(p.x, p.y + d as f64 * 2.0)); wait(8) } }
            go(p);
            until(k, c)
        }).collect();
        say(name, v);
    };
    test("slow cursor", 0.0, true, &mut say);
    test("fast jump", 0.0, false, &mut say);
    // Reading along a line: the card is open and the next word follows.
    let mut v = vec![];
    for k in [2, 5, 8] { go(far); wait(260); for c in 1..5 { go(spot(k, c, 0.0)); v.push(until(k, c)); wait(120) } }
    say("next word on the line", v);
    // Reading down: the card is open and the cursor goes to the line below.
    let mut v = vec![];
    for k in 1..11 { go(far); wait(260); go(spot(k, 2, 0.0)); until(k, 2); wait(200); go(spot(k + 1, 2, 0.0)); v.push(until(k + 1, 2)) }
    say("the line below", v);
    // `late`: the page moves only after the last scroll event, as with smooth scrolling.
    for late in [false, true] {
        let mut v = vec![];
        let mut w = vec![];
        for (j, up) in [57.0_f64, 187.5, 340.0, 250.0, 120.0, 0.0, 95.0, 300.5, 211.0, 30.0].into_iter().enumerate() {
            go(far);
            if !late { let _ = writeln!(scroll, "{up}"); }
            page_moved();
            wait(if late { 60 } else { 50 });
            if late { let _ = writeln!(scroll, "{up}"); wait(20) }
            let k = (up / 38.0).ceil() as usize + 5;
            go(spot(k, 2, up)); v.push(until(k, 2));
            // A line that just came into view.
            let last = if [0, 1, 2, 6, 7].contains(&j) { ((up + 480.0) / 38.0).floor() as usize - 1 } else { (up / 38.0).ceil() as usize };
            hide_popup();
            go(spot(last, 3, up)); w.push(until(last, 3));
            wait(700);
            go(far); wait(200);
        }
        let when = if late { "page moves late" } else { "right after a scroll" };
        say(&format!("{when}, text seen before"), v);
        say(&format!("{when}, a new line"), w);
    }
    test("after scrolling, slow cursor", 30.0, true, &mut say);
    wait(4000);
    let ram = |pid: u32| Command::new("/usr/bin/footprint").arg(pid.to_string()).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).lines().find(|l| l.contains("Footprint")).map(|l| l.split("Footprint:").nth(1).unwrap_or("").trim().to_string())).unwrap_or_default();
    let reader = Command::new("/usr/bin/pgrep").args(["-P", &std::process::id().to_string(), "sanzhi-reader"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().parse().unwrap_or(0)).unwrap_or(0);
    log += &format!("RAM: app {}, reader {}\n", ram(std::process::id()), ram(reader));
    std::thread::sleep(Duration::from_secs(30));
    log += &format!("RAM after 30 quiet seconds: app {}, reader {}\n", ram(std::process::id()), ram(reader));
    log += &missed.borrow().join("\n");
    let _ = child.kill();
    let _ = std::fs::write(&out, log);
    NSApplication::sharedApplication(mtm()).terminate(None);
}

/// Speed test on the real screen: opens a window with Chinese text, plays hovers and scrolls, writes the times.
fn bench(app: &NSApplication) {
    let out = arg(2);
    let screen = NSScreen::screens(mtm()).firstObject().unwrap();
    let id = screen.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber")).and_then(|n| n.downcast::<NSNumber>().ok()).map_or(0, |n| n.unsignedIntValue());
    let f = screen.frame();
    let st = text(16.0, INK).hanzi();
    let w = panel(mtm(), page(0.0), NSPoint::new(120.0, 200.0), true);
    w.setLevel(NSNormalWindowLevel);
    w.orderFrontRegardless();
    let (view, o) = (w.contentView().and_then(|v| v.downcast::<Canvas>().ok()).unwrap(), w.frame().origin);
    after(Duration::from_millis(700), false, move || {
        use std::sync::mpsc::{Receiver, channel};
        let mut log = String::new();
        let mut child = Command::new(helper_path(Who::Reader)).env("SANZHI_TRACE", "1").stderr(std::fs::File::create(format!("{out}.trace")).unwrap()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (mut i, o2) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (tx, rx) = channel::<String>();
        std::thread::spawn(move || for l in BufReader::new(o2).lines().map_while(Result::ok) { let _ = tx.send(l); });
        // Middle of character `c` of line `k`, when the page is scrolled `up`.
        let spot = |k: usize, c: usize, up: f64| (o.x + 200.0 + width(&sentence(k)[..c].iter().collect::<String>(), st) + 7.0, o.y + 520.0 - (30.0 + k as f64 * 38.0 - up + 12.0));
        let mut n = 0;
        let mut ask = |kind: char, k: usize, c: usize, up: f64, rx: &Receiver<String>| {
            while rx.try_recv().is_ok() {}
            let (x, y) = spot(k, c, up);
            n += 1;
            let t = Instant::now();
            let _ = writeln!(i, "{kind} {n} {x} {y} {} {} {} {} {id} {} 0", f.origin.x, f.origin.y, f.size.width, f.size.height, f.size.height);
            if kind == 'X' { return (0.0, true) }
            while let Ok(l) = rx.recv_timeout(Duration::from_secs(8)) {
                let p: Vec<&str> = l.split('\t').collect();
                if p.get(1).and_then(|v| v.parse().ok()) == Some(n) { return (t.elapsed().as_secs_f64() * 1000.0, p.get(6).is_some_and(|w| w.contains(sentence(k)[c]))) }
                if kind == 'P' && l == "R" { return (t.elapsed().as_secs_f64() * 1000.0, true) }
            }
            (9999.0, false)
        };
        let a = ask('G', 5, 3, 0.0, &rx);
        log += &format!("first word after the key: {:.0} ms, right {}\n", a.0, a.1);
        std::thread::sleep(Duration::from_millis(1500));
        // Characters 1 to 4 are never a comma.
        let mut run = |name: &str, up: f64, ask: &mut dyn FnMut(char, usize, usize, f64, &Receiver<String>) -> (f64, bool)| {
            let from = (up / 38.0).ceil() as usize;
            let mut all: Vec<_> = (0..60).map(|j| { let (k, c) = (from + (j * 7 + 3) % 12, 1 + j % 4); let a = ask('W', k, c, up, &rx); if !a.1 { log += &format!("  wrong: line {k} {}\n", sentence(k)[c]) } a }).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            log += &format!("{name}: middle {:.1} ms, slowest {:.1} ms, right {}/60\n", all[30].0, all[59].0, all.iter().filter(|a| a.1).count());
        };
        run("hover", 0.0, &mut ask);
        let mut at = 0.0;
        for up in [57.0, 187.5, 340.0, 250.0] {
            let old = std::mem::replace(&mut at, up);
            ask('X', 0, 0, 0.0, &rx);
            view.show(page(up));
            view.display();
            NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.08));
            // A line that was on the screen before and still is.
            let k = ((up.max(old)) / 38.0).ceil() as usize + 3;
            let t = Instant::now();
            ask('P', k, 2, up, &rx);
            let a = ask('W', k, 2, up, &rx);
            run(&format!("scroll by {}: word back after {:.0} ms, right {}; then hover", up - old, t.elapsed().as_secs_f64() * 1000.0, a.1), up, &mut ask);
            std::thread::sleep(Duration::from_millis(900));
        }
        run("one second later", at, &mut ask);
        let c: Vec<_> = (0..10).map(|j| ask('C', (at / 38.0).ceil() as usize + j, 2, at, &rx)).collect();
        log += &format!("check after showing: slowest {:.0} ms, right {}/10\n", c.iter().map(|c| c.0).fold(0.0, f64::max), c.iter().filter(|c| c.1).count());
        // Drawing the card.
        let word = |t: &str| Word { text: t.into(), pinyin: "shuìjiào".into(), meaning: "to go to bed, to sleep".into(), parts: vec![("睡".into(), "to sleep".into()), ("觉".into(), "a nap".into())] };
        let s = Instant::now();
        prepare();
        log += &format!("prepare when hover goes on: {:.0} ms\n", s.elapsed().as_secs_f64() * 1000.0);
        let mut draw = |name: &str, t: &str, x: f64| {
            let s = Instant::now();
            show_popup(word(t), rect(o.x + x, o.y + 400.0, 36.0, 22.0));
            if let Some(p) = with(|a| a.pop.as_ref().map(|p| p.panel.clone())).flatten() { p.displayIfNeeded() }
            log += &format!("draw {name}: {:.1} ms\n", s.elapsed().as_secs_f64() * 1000.0);
        };
        draw("the first card", "睡觉", 200.0);
        draw("the next word", "公园", 260.0);
        hide_popup();
        draw("a card again", "作业", 300.0);
        hide_popup();
        let fp = Command::new("/usr/bin/footprint").arg(child.id().to_string()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        log += fp.lines().find(|l| l.contains("Footprint")).unwrap_or("");
        let _ = child.kill();
        let _ = std::fs::write(&out, log);
        NSApplication::sharedApplication(mtm()).terminate(None);
    });
    app.run();
    drop(w);
}

/// Presses made-up keys through the real handlers and writes what happened.
fn self_test() {
    let press = |kind: NSEventType, code: u16, f: NSEventModifierFlags, c: &str| {
        let c = NSString::from_str(c);
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind, NSPoint::new(0.0, 0.0), f, 0.0, 0, None, &c, &c, false, code).unwrap()
    };
    let tap = |code: u16| { flags(&press(NSEventType::FlagsChanged, code, NSEventModifierFlags::Control, "")); flags(&press(NSEventType::FlagsChanged, code, NSEventModifierFlags(0), "")) };
    let on = || with(|a| a.on).unwrap();
    let state = || with(|a| (a.key_name.clone(), a.recording, a.hotkey.is_some(), a.note)).unwrap();
    let mut log = String::new();
    let mut say = |what: &str, ok: bool| log += &format!("{} {what}\n", if ok { "ok  " } else { "FAIL" });
    say("starts off", !on());
    tap(59); say("left Control turns it on", on());
    say("reader started", with(|a| a.reader.is_some()).unwrap());
    tap(62); say("right Control does nothing", on());
    tap(59); say("left Control turns it off", !on());
    open_menu(); act(Act::Record); say("records a key", state().1);
    tap(62); say("right Control is the new key", state().0 == "Right ⌃ Control" && !state().1);
    tap(59); say("the old key does nothing", !on());
    tap(62); say("the new key turns it on", on());
    act(Act::Switch); say("the switch in the menu turns it off", !on());
    act(Act::Record);
    record(&press(NSEventType::KeyDown, 1, NSEventModifierFlags(0), "s")); say("a plain S is refused with a note", state().1 && !state().3.is_empty());
    record(&press(NSEventType::KeyDown, 1, NSEventModifierFlags::Option, "s")); say("Option S is the new key", state().0 == "⌥ S" && state().2 && !state().1);
    act(Act::Record);
    record(&press(NSEventType::KeyDown, 53, NSEventModifierFlags(0), "\u{1b}")); say("Esc keeps the old key", state().0 == "⌥ S" && !state().1);
    say("the key is saved", with(|a| a.store.setting()).unwrap() == "combo\t1\t4\t⌥ S");
    close_menu(); say("the menu closes", with(|a| a.menu.is_none()).unwrap());
    // The translator stops in the middle of a sentence: it must be started and asked again.
    let line = "今天的天气非常好。";
    let turn = with(|a| { a.sentence = Some((line.into(), 0)); ask(a, Who::Translator, line); a.translator = None; a.turn }).unwrap();
    after(Duration::from_secs(8), false, move || {
        let (left, again) = with(|a| (a.sentence.is_none(), a.turn == turn + 1)).unwrap();
        let mark = |ok: bool| if ok { "ok  " } else { "FAIL" };
        let log = format!("{log}{} a stopped translator is asked again\n{} and it answers\n", mark(again), mark(left));
        let _ = std::fs::write(arg(2), log);
        NSApplication::sharedApplication(mtm()).terminate(None);
    });
}
