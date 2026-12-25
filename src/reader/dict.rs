//! Offline Chinese to English dictionary (CC-CEDICT) and word splitting.
//! The dictionary is a sorted text file inside the program. The system loads only the
//! pages we touch, so 11 MB on disk costs almost no memory.

use crate::split;
use std::ops::Range;

static DICT: &str = include_str!("../../Resources/dict.tsv");

pub struct Entry {
    pub syllables: &'static str,
    pub meaning: &'static str,
    pub part: &'static str,
}

pub struct Word {
    pub text: String,
    pub pinyin: String,
    pub meaning: String,
    pub parts: Vec<(char, &'static str)>,
}

pub fn is_han(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x20000..=0x2FA1F)
}

pub fn lookup(key: &str) -> Vec<Entry> {
    let b = DICT.as_bytes();
    let line_start = |mut i: usize| {
        while i > 0 && b[i - 1] != b'\n' { i -= 1 }
        i
    };
    let line_end = |i: usize| b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |n| i + n);
    let key_at = |s: usize| &b[s..s + b[s..].iter().position(|&c| c == b'\t').unwrap()];
    // Find the first line whose key is not smaller than ours.
    let (mut lo, mut hi) = (0, b.len());
    while lo < hi {
        let s = line_start((lo + hi) / 2);
        if key_at(s) < key.as_bytes() { lo = line_end(s) + 1 } else { hi = s }
    }
    let mut out = vec![];
    while lo < b.len() && key_at(lo) == key.as_bytes() {
        let e = line_end(lo);
        let mut f = DICT[lo..e].split('\t').skip(1);
        out.push(Entry { syllables: f.next().unwrap_or(""), meaning: f.next().unwrap_or(""), part: f.next().unwrap_or("") });
        lo = e + 1;
    }
    out
}

pub fn has(w: &[char]) -> bool { !lookup(&w.iter().collect::<String>()).is_empty() }

const NUMERALS: &str = "一二三四五六七八九十百千万两几半0123456789";
/// Characters that are nearly always words of their own.
const ALONE: &str = "我你他她它这那的了在是有不很也都就和与或到从把被对给让请已将";

/// In the dictionary as slang, but in normal text these are two words.
const SPLIT: &[&[char]] = &[&['得', '很'], &['有', '了'], &['得', '了'], &['这', '不'], &['那', '不']];

/// Two words here, although the dictionary has them as one.
fn apart(line: &[char], r: &Range<usize>) -> bool {
    let w = &line[r.clone()];
    // 他还给我打电话 (he also ... me), but 把钱还给他 (give back).
    let also = w == ['还', '给'] && r.start > 0 && "我你您他她它们".contains(line[r.start - 1]) && !line[..r.start].iter().any(|c| "把将".contains(*c));
    // 一行代码 is 一 + 行 (one line). Only 一行人 is the word 一行 (a group).
    let row = w == ['一', '行'] && line.get(r.end) != Some(&'人');
    also || row || SPLIT.contains(&w)
}

/// Splits a line into words.
fn tokens(line: &[char]) -> Vec<Range<usize>> {
    let mut out = split::words(line);
    out.retain(|r| line[r.clone()].iter().any(|&c| is_han(c)));
    // 十分钟 is 十 + 分钟 (ten minutes), not 十分 + 钟 (very + clock).
    for k in 1..out.len() {
        let (a, b) = (out[k - 1].clone(), out[k].clone());
        if a.end == b.start && a.len() > 1 && line[a.end - 1] == '分' && line[b.start] == '钟'
            && line[a.start..a.end - 1].iter().all(|&c| NUMERALS.contains(c))
        {
            out[k - 1] = a.start..a.end - 1;
            out[k] = a.end - 1..b.end;
        }
    }
    // 默认为中文 is 默认 + 为, not 默 + 认为.
    for k in 1..out.len() {
        let (a, b) = (out[k - 1].clone(), out[k].clone());
        if a.end == b.start && line[a.end - 1] == '默' && line[b.clone()] == ['认', '为'] {
            out[k - 1] = a.start..a.end + 1;
            out[k] = a.end + 1..b.end;
        }
    }
    out.into_iter().flat_map(|r| if apart(line, &r) { vec![r.start..r.start + 1, r.start + 1..r.end] } else { vec![r] }).collect()
}

/// The word that contains character `i`.
pub fn word_at(line: &[char], i: usize) -> Option<Range<usize>> {
    if !line.get(i).is_some_and(|&c| is_han(c)) { return None }
    let toks = tokens(line);
    let Some(t) = toks.iter().position(|r| r.contains(&i)) else { return Some(i..i + 1) };

    // Join neighbours when the dictionary knows them as one word.
    let mut best: Option<Range<usize>> = None;
    for a in t.saturating_sub(3)..=t {
        for b in t..toks.len().min(a + 4) {
            let r = toks[a].start..toks[b].end;
            if r.len() > 8 || (a..b).any(|k| toks[k].end != toks[k + 1].start) { continue }
            if r.len() > best.as_ref().map_or(0, |b| b.len()) && !apart(line, &r) && has(&line[r.clone()]) { best = Some(r) }
        }
    }
    if best.is_some() { return best }

    // Unknown: take the longest known pieces, left to right.
    let tok = toks[t].clone();
    let (mut p, mut pieces) = (tok.start, vec![]);
    while p < tok.end {
        let mut e = tok.end;
        while e > p + 1 && !has(&line[p..e]) { e -= 1 }
        pieces.push(p..e);
        p = e;
    }
    // A new word made of single characters stays whole (喂狗), unless one of them is a word like 我.
    if pieces.iter().all(|r| r.len() == 1) && tok.len() <= 4 && !line[tok.clone()].iter().any(|&c| ALONE.contains(c)) { return Some(tok) }
    pieces.into_iter().find(|r| r.contains(&i))
}

fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c {
        'ā' | 'á' | 'ǎ' | 'à' => 'a', 'ē' | 'é' | 'ě' | 'è' => 'e', 'ī' | 'í' | 'ǐ' | 'ì' => 'i',
        'ō' | 'ó' | 'ǒ' | 'ò' => 'o', 'ū' | 'ú' | 'ǔ' | 'ù' => 'u', 'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => 'v', c => c,
    }).collect()
}

/// The reading of a character that stands alone, when the words around it ask for
/// another one than the usual. None means: the first reading in the dictionary.
fn reading(line: &[char], r: &Range<usize>) -> Option<&'static str> {
    if r.len() != 1 { return None }
    let i = r.start;
    let prev = if i > 0 { line[i - 1] } else { ' ' };
    let next = *line.get(i + 1).unwrap_or(&' ');
    let after = |s: &str| s.contains(prev);
    let before = |s: &str| s.contains(next);
    let rest: String = line[i + 1..].iter().collect();
    let past: String = line[..i].iter().collect();
    let starts = |w: &[&str]| w.iter().any(|w| rest.starts_with(w));
    let count = after(NUMERALS) || after("这那哪每");
    let yes = |b: bool, p: &'static str| if b { Some(p) } else { None };
    match line[i] {
        '只' => yes(count, "zhī"),
        '行' => yes((is_han(prev) || is_han(next)) && !after("也都就才还真很太可能不") && !before("吗吧么嘛啊呢") && !starts(&["不行"]) && !(before("了的") && !is_han(prev)), "háng"),
        '得' if before("了到过") && !after("做吃看走受办管干") => Some("dé"),
        '得' => yes(!is_han(prev) || after("我你您他她它们咱谁都就还也可总又才") || past.ends_with("必须"), "děi"),
        '还' => yes(before("钱款债书贷本息币清") || starts(&["了钱", "了款"])
            || next == '给' && (past.contains('把') || past.contains('将') || !after("我你您他她它们")), "huán"),
        '地' => yes(!is_han(prev) || after("块片这那此各本原外异两在的种满") || !is_han(next) || before("上下里与和或的是在为那址区点不"), "dì"),
        '长' => yes(before("得大高出胖成") || after("部校局会组科处市省院班店队团村县区州厂董站所社机"), "zhǎng"),
        '重' => yes(is_han(next) && !before("的了吗吧不量于达大点物得") && !after("很太更最较超体有"), "chóng"),
        '了' => yes(prev == '得' && i > 1 && "做吃看走受办管干".contains(line[i - 2]), "liǎo"),
        '着' => yes(after("睡找猜") && (next == '了' || !is_han(next)), "zháo"),
        // 为大家准备 (for) or 身高为一米八 (is, as).
        '为' => yes(before("空是否正负零") || i > 0 && !after("，。；：、,;:（(“") && !before("我你您他她它了此") && !["提供", "服务", "开通", "创建", "办理", "准备"].iter().any(|w| rest.contains(w)), "wéi"),
        // 用过 (have used): light guo. 过两天: guò.
        '过' => yes(is_han(prev) && !after("我你您他她它们不也都就再才要会能可将已刚来一没") && !before("年生两几日夜高多大小"), "guo"),
        '种' => yes(before("树花菜地田粮了") && !count, "zhòng"),
        '调' => yes(before("用到走出取岗货回查档单") || starts(&["接口", "API", "api"]), "diào"),
        '数' => yes(before("一了到着") && !after("总个人笔次总参"), "shǔ"),
        '倒' => yes(before("了下在"), "dǎo"),
        '中' => yes(before("了奖"), "zhòng"),
        '背' => yes(before("锅包"), "bēi"),
        '觉' => yes(after("一个睡午"), "jiào"),
        _ => None,
    }
}

pub fn describe(line: &[char], r: Range<usize>) -> Word {
    let text: String = line[r.clone()].iter().collect();
    let mut entries = lookup(&text);
    // Same character, other reading: 还有 hái, 还钱 huán.
    if let Some(want) = reading(line, &r) {
        if let Some(k) = entries.iter().position(|e| e.syllables == want) { entries.swap(0, k) }
    }
    let at = r.start;
    let chars = &line[r];
    let known = entries.first();
    let syl: Vec<&str> = match known {
        Some(e) => e.syllables.split(' ').collect(),
        // A new word: 重发, 转为. Every character is read by its place too.
        None => (at..at + chars.len()).map(|k| reading(line, &(k..k + 1)).unwrap_or_else(|| lookup(&line[k].to_string()).first().map_or("", |e| e.syllables))).collect(),
    };
    let mut parts = vec![];
    if chars.len() > 1 {
        for (k, &c) in chars.iter().enumerate().filter(|(_, c)| is_han(**c)) {
            let want = if syl.len() == chars.len() { syl[k].to_lowercase() } else { String::new() };
            let es = lookup(&c.to_string());
            let e = es.iter().find(|e| e.syllables == want).or(es.iter().find(|e| plain(e.syllables) == plain(&want))).or(es.first());
            parts.push((c, e.map_or("", |e| e.part)));
        }
    }
    let sep = if syl.len() > 4 { " " } else { "" };
    let mut pinyin = String::new();
    for s in &syl {
        if !pinyin.is_empty() {
            if sep.is_empty() && plain(s).starts_with(['a', 'e', 'o']) { pinyin.push('\'') }
            pinyin.push_str(sep);
        }
        pinyin.push_str(s);
    }
    Word { text, pinyin, meaning: known.map_or(String::new(), |e| e.meaning.to_string()), parts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_is_read_the_way_the_sentence_asks() {
        let all = [
            ("照片没收到请重发", "重发", "chóngfā"),
            ("天气会转为晴天", "转为", "zhuǎnwéi"),
            ("标题行直接写名字", "行", "háng"),
            ("请把该行读一遍", "该行", "gāiháng"),
            ("这样也行", "行", "xíng"),
            ("当 Shiro 为主角时", "为", "wéi"),
            ("不用重洗碗", "重", "chóng"),
            ("以前去过的", "过", "guo"),
            ("集合地与时间", "地", "dì"),
            ("行，我知道了", "行", "xíng"),
            ("行写满之后", "行", "háng"),
            ("标题行不同", "行", "háng"),
            ("你看行不行", "不行", "bùxíng"),
            ("她想重煮一碗", "重", "chóng"),
            ("这个箱子太重了", "重", "zhòng"),
            ("为空时请加水", "为", "wéi"),
            ("身高为一米八", "为", "wéi"),
            ("为避免迟到", "为", "wèi"),
            ("默认为中文", "默认", "mòrèn"),
            ("我认为可以", "认为", "rènwéi"),
            ("那不行", "不行", "bùxíng"),
            ("调音量", "调", "tiáo"),
            ("这样写对么", "么", "me"),
            ("你吃了么", "么", "me"),
            ("我得走了", "得", "děi"),
            ("他跑得很快", "得", "de"),
            ("他得了第一名", "得", "dé"),
            ("这样做得了", "了", "liǎo"),
            ("他还没来", "还", "hái"),
            ("明天还钱", "还", "huán"),
            ("把钱还给他", "还给", "huángěi"),
            ("他还给我打电话", "还", "hái"),
            ("慢慢地走", "地", "de"),
            ("这块地很大", "地", "dì"),
            ("这条路很长", "长", "cháng"),
            ("他长得很高", "长得", "zhǎngde"),
            ("这样行吗", "行", "xíng"),
            ("第三行写错了", "行", "háng"),
            ("一行代码", "行", "háng"),
            ("这行吗", "行", "xíng"),
            ("箱子很重", "重", "zhòng"),
            ("重做一遍", "重做", "chóngzuò"),
            ("他为大家准备晚饭", "为", "wèi"),
            ("时间改为三点", "改为", "gǎiwéi"),
            ("语言默认为中文", "为", "wéi"),
            ("他睡着了", "睡着", "shuìzháo"),
            ("他看着我", "着", "zhe"),
            ("春天种树", "种树", "zhòngshù"),
            ("这种情况", "这种", "zhèzhǒng"),
            ("他调到别的学校了", "调", "diào"),
            ("三只狗", "只", "zhī"),
            ("只有我", "只有", "zhǐyǒu"),
            ("价格涨了", "涨", "zhǎng"),
            ("雨很大", "雨", "yǔ"),
            ("吓我一跳", "吓", "xià"),
            ("他很胖", "胖", "pàng"),
            ("切一下", "切", "qiē"),
            ("解释不了", "不了", "bùliǎo"),
            ("这不是我的", "不是", "bùshì"),
            ("银行在左边", "银行", "yínháng"),
            ("部长来了", "部长", "bùzhǎng"),
            ("请重新写一遍", "重新", "chóngxīn"),
            ("了解情况", "了解", "liǎojiě"),
            ("音乐很好", "音乐", "yīnyuè"),
            ("快乐每一天", "快乐", "kuàilè"),
            ("会计说可以", "会计", "kuàijì"),
            ("便宜一点", "便宜", "piányi"),
            ("方便吗", "方便", "fāngbiàn"),
            ("睡觉了", "睡觉", "shuìjiào"),
            ("觉得不错", "觉得", "juéde"),
            ("首都很大", "首都", "shǒudū"),
            ("都可以", "都", "dōu"),
        ];
        let mut wrong = vec![];
        for (text, word, want) in all {
            let line: Vec<char> = text.chars().collect();
            // The last place where the word stands.
            let w: Vec<char> = word.chars().collect();
            let i = (0..=line.len() - w.len()).rev().find(|&i| line[i..].starts_with(&w)).unwrap();
            // Windows cuts some new words in two (重 + 发). Together they must still read the same.
            let (mut p, mut got) = (i, String::new());
            while p < i + w.len() {
                let r = word_at(&line, p).unwrap();
                p = r.end;
                got += &describe(&line, r).pinyin;
            }
            if got != want { wrong.push(format!("{text}: {word} {got} (want {want})")) }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }
}
