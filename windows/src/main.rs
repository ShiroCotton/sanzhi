//! Sanzhi 三只 for Windows: rest the cursor on a Chinese word, see its pinyin and meaning.
//! Everything happens on this PC. No part of this program can use the internet.
//! The same as on the Mac (../src): the look of the panels, the dictionary, saved words, and what is remembered of a page.

#![cfg_attr(all(windows, not(feature = "try")), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

// Shared with the Mac. Some parts of these files are only used there.
#[path = "../../src/reader/dict.rs"]
mod dict;
#[path = "../../src/reader/lines.rs"]
#[allow(dead_code)]
mod lines;
#[path = "../../src/reader/page.rs"]
#[allow(dead_code)]
mod page;
#[path = "../../src/parts.rs"]
mod parts;
#[path = "../../src/scenes.rs"]
#[allow(dead_code)]
mod scenes;
#[path = "../../src/store.rs"]
mod store;

#[cfg(windows)]
mod app;
mod keys;
mod ocr;
mod reader;
mod screen;
mod split;
#[cfg(all(windows, feature = "try"))]
mod trial;
mod ui;
#[cfg(windows)]
mod voice;

#[cfg(windows)]
fn main() { app::main() }
#[cfg(not(windows))]
fn main() { println!("This is the Windows version. The Mac version is one folder up.") }
