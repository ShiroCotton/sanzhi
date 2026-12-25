//! Splits a line of Chinese into words. macOS has this built in, Windows does not.
//! Same way as ICU: every way to cut the line has a price, and the cheapest one wins.

use icu_provider::prelude::*;
use icu_segmenter::provider::{Baked, DictionaryBreakData, SegmenterDictionaryAutoV2};
use std::ops::Range;

/// The price of a character that is not in the word list.
const UNKNOWN: u32 = 255;
/// The extra price of a word our dictionary has no meaning for: 太重 is better as 太 + 重.
const NEW: u32 = 80;
/// No word is longer.
const LONGEST: usize = 20;

pub fn words(line: &[char]) -> Vec<Range<usize>> {
    let id = DataMarkerAttributes::from_str_or_panic("cjdict");
    let req = DataRequest { id: DataIdentifierBorrowed::for_marker_attributes(id), ..Default::default() };
    let Ok(list) = DataProvider::<SegmenterDictionaryAutoV2>::load(&Baked, req) else { return vec![] };
    let DictionaryBreakData::Char16Trie(list) = list.payload.get() else { return vec![] };
    let n = line.len();
    let (mut price, mut from) = (vec![u32::MAX; n + 1], vec![0; n + 1]);
    price[0] = 0;
    for i in 0..n {
        if price[i] == u32::MAX { continue }
        let mut put = |to: usize, p: u32| { let p = price[i] + p; if p < price[to] { (price[to], from[to]) = (p, i) } };
        let (mut at, mut single) = (list.cursor(), false);
        for (k, &c) in line[i..].iter().take(LONGEST).enumerate() {
            at.step(c);
            if let Some(v) = at.value() {
                put(i + k + 1, v as u32 + if k > 0 && !crate::dict::has(&line[i..=i + k]) { NEW } else { 0 });
                single |= k == 0;
            }
            if at.is_empty() { break }
        }
        if !single { put(i + 1, UNKNOWN) }
    }
    let (mut out, mut e) = (vec![], n);
    while e > 0 { out.push(from[e]..e); e = from[e] }
    out.reverse();
    out
}
