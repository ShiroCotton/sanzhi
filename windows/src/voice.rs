//! Says a word out loud, with a Chinese voice of Windows.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Win32::Media::Speech::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::*};
use windows::core::{HSTRING, PCWSTR, w};

pub struct Voice(Sender<String>);
impl Voice {
    pub fn start() -> Self {
        let (say, words) = channel::<String>();
        let _ = std::thread::Builder::new().name("voice".into()).spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            match chinese() {
                Some(v) => {
                    // The thread stays a minute for the next word.
                    while let Ok(t) = words.recv_timeout(Duration::from_secs(60)) {
                        let _ = v.Speak(&HSTRING::from(t), (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0) as u32, None);
                    }
                }
                None => { drop(words); help() }
            }
            CoUninitialize();
        });
        Voice(say)
    }
    /// False when the thread is gone.
    pub fn say(&self, t: &str) -> bool { self.0.send(t.into()).is_ok() }
}

/// The voices of Windows 10 and 11 first, then the old ones.
fn chinese() -> Option<ISpVoice> {
    unsafe {
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).ok()?;
        for place in [w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices"), w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices")] {
            let Ok(all) = CoCreateInstance::<_, ISpObjectTokenCategory>(&SpObjectTokenCategory, None, CLSCTX_ALL) else { continue };
            if all.SetId(place, false).is_err() { continue }
            let mut token = None;
            if let Ok(found) = all.EnumTokens(w!("Language=804"), PCWSTR::null()) { let _ = found.Next(1, &mut token, None); }
            if let Some(t) = token && voice.SetVoice(&t).is_ok() { return Some(voice) }
        }
        None
    }
}

fn help() {
    // One question is enough, also for somebody who clicks twice.
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Relaxed) { return }
    unsafe {
        let text = w!("Windows has no Chinese voice on this PC yet.\n\nOpen the settings to add one? Choose Add voices, then Chinese (Simplified, China).");
        if MessageBoxW(None, text, w!("Sanzhi"), MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST) == IDYES {
            ShellExecuteW(None, w!("open"), w!("ms-settings:speech"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
    OPEN.store(false, Relaxed);
}
