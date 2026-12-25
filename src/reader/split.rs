//! Splits a line of Chinese into words, with the word splitter built into macOS.

use objc2_core_foundation::{CFLocale, CFRange, CFString, CFStringTokenizer};
use std::ops::Range;

pub fn words(line: &[char]) -> Vec<Range<usize>> {
    let s: String = line.iter().collect();
    // CFString counts UTF-16 units, we count characters.
    let mut at = vec![];
    for (i, c) in line.iter().enumerate() { for _ in 0..c.len_utf16() { at.push(i) } }
    at.push(line.len());
    let cf = CFString::from_str(&s);
    let loc = CFLocale::new(None, Some(&CFString::from_static_str("zh_CN")));
    let mut out: Vec<Range<usize>> = vec![];
    let tk = unsafe { CFStringTokenizer::new(None, Some(&cf), CFRange { location: 0, length: at.len() as isize - 1 }, 0, loc.as_deref()) };
    let Some(tk) = tk else { return out };
    while tk.advance_to_next_token().0 != 0 {
        let r = tk.current_token_range();
        out.push(at[r.location as usize]..at[(r.location + r.length) as usize]);
    }
    out
}
