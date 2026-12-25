//! Saved words with their practice dates, today's words and the on/off key. Three small text files in one folder: Application Support on a Mac, %APPDATA% on Windows.

use std::fs;
use std::path::{Path, PathBuf};

/// Days until a word comes back after each correct answer.
const GAPS: [i64; 6] = [1, 2, 4, 8, 16, 30];

#[derive(Clone, PartialEq, Debug)]
pub struct Saved { pub text: String, pub pinyin: String, pub meaning: String, pub step: usize, pub due: i64 }

pub struct Store { dir: PathBuf, pub words: Vec<Saved>, pub today: Vec<(String, String, String)>, day: i64 }

/// Days since 1970, by the clock of the user.
#[cfg(not(windows))]
pub fn day_now() -> i64 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (t + tm.tm_gmtoff).div_euclid(86_400)
    }
}
#[cfg(windows)]
pub fn day_now() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    day_of(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}
/// Days since 1970 of a date. March counts as the first month, so the leap day comes last.
#[cfg(any(windows, test))]
fn day_of(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * ((m + 9) % 12) + 2) / 5 + d - 719_469
}

/// A file with a damaged letter still gives all the rest. A copy of the damaged file stays next to it.
fn read(dir: &Path, name: &str) -> String {
    let Ok(b) = fs::read(dir.join(name)) else { return String::new() };
    String::from_utf8(b).unwrap_or_else(|e| {
        let _ = fs::write(dir.join(format!("{name}.damaged")), e.as_bytes());
        String::from_utf8_lossy(e.as_bytes()).into_owned()
    })
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        let words = read(&dir, "words.tsv").lines().filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some(Saved { text: f.first()?.to_string(), pinyin: f.get(1)?.to_string(), meaning: f.get(2)?.to_string(), step: f.get(3)?.parse().ok()?, due: f.get(4)?.parse().ok()? })
        }).collect();
        let t = read(&dir, "today.tsv");
        let mut lines = t.lines();
        let day = lines.next().and_then(|d| d.parse().ok()).unwrap_or(0);
        let today = lines.filter_map(|l| { let mut f = l.split('\t').map(String::from); Some((f.next()?, f.next()?, f.next()?)) }).collect();
        let mut s = Store { dir, words, today, day };
        s.roll();
        s
    }

    fn roll(&mut self) { if self.day != day_now() { self.day = day_now(); self.today.clear() } }

    /// Writes a new file first, then swaps it in, so a crash cannot lose the list.
    fn write(&self, name: &str, body: String) {
        let tmp = self.dir.join(format!("{name}.new"));
        if fs::write(&tmp, body).is_ok() { let _ = fs::rename(tmp, self.dir.join(name)); }
    }
    fn save_words(&self) {
        self.write("words.tsv", self.words.iter().map(|w| format!("{}\t{}\t{}\t{}\t{}\n", w.text, w.pinyin, w.meaning, w.step, w.due)).collect())
    }

    pub fn setting(&self) -> String { fs::read_to_string(self.dir.join("key.tsv")).unwrap_or_default() }
    pub fn set(&self, v: String) { self.write("key.tsv", v) }

    pub fn has(&self, text: &str) -> bool { self.words.iter().any(|w| w.text == text) }
    pub fn toggle(&mut self, text: &str, pinyin: &str, meaning: &str) {
        if self.has(text) { self.words.retain(|w| w.text != text) }
        else { self.words.push(Saved { text: text.into(), pinyin: pinyin.into(), meaning: meaning.into(), step: 0, due: day_now() }) }
        self.save_words();
    }

    pub fn seen(&mut self, text: &str, pinyin: &str, meaning: &str) {
        self.roll();
        self.today.retain(|w| w.0 != text);
        self.today.push((text.into(), pinyin.into(), meaning.into()));
        self.write("today.tsv", format!("{}\n", self.day) + &self.today.iter().map(|w| format!("{}\t{}\t{}\n", w.0, w.1, w.2)).collect::<String>());
    }
    pub fn count_today(&mut self) -> usize { self.roll(); self.today.len() }

    pub fn due(&self) -> Vec<String> { let d = day_now(); self.words.iter().filter(|w| w.due <= d).map(|w| w.text.clone()).collect() }
    pub fn find(&self, text: &str) -> Option<Saved> { self.words.iter().find(|w| w.text == text).cloned() }
    pub fn answer(&mut self, text: &str, knew: bool) {
        if let Some(w) = self.words.iter_mut().find(|w| w.text == text) {
            if knew { w.due = day_now() + GAPS[w.step.min(GAPS.len() - 1)]; w.step += 1 } else { w.step = 0; w.due = day_now() }
            self.save_words();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_date_is_the_right_day() {
        assert_eq!([day_of(1970, 1, 1), day_of(1970, 3, 1), day_of(2000, 2, 29), day_of(2000, 3, 1), day_of(2026, 12, 25)], [0, 59, 11_016, 11_017, 20_812]);
    }
    #[test]
    fn words_survive_a_restart_and_come_back_later() {
        let dir = std::env::temp_dir().join(format!("sanzhi-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone());
        s.toggle("睡觉", "shuìjiào", "to sleep");
        s.toggle("旁边", "pángbiān", "side");
        assert_eq!(s.due().len(), 2);
        s.answer("睡觉", true);
        s.answer("旁边", false);
        s.seen("睡觉", "shuìjiào", "to sleep");
        s.seen("睡觉", "shuìjiào", "to sleep");
        let mut s = Store::open(dir.clone());
        assert_eq!(s.due(), ["旁边"]);
        assert_eq!(s.find("睡觉").unwrap().due, day_now() + 1);
        assert_eq!(s.count_today(), 1);
        s.toggle("旁边", "", "");
        assert!(!Store::open(dir.clone()).has("旁边"));
        fs::write(dir.join("today.tsv"), "1\n狗\tgǒu\tdog\n").unwrap();
        assert_eq!(Store::open(dir.clone()).count_today(), 0);
        fs::write(dir.join("words.tsv"), b"\xE7\x8B\tg\xC7\x92u\tdog\t0\t1\n\xE7\x8C\xAB\tm\xC4\x81o\tcat\t0\t1\n").unwrap();
        assert!(Store::open(dir.clone()).has("猫"));
        assert!(dir.join("words.tsv.damaged").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
