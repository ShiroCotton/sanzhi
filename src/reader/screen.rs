//! Takes a small picture around the cursor and finds the text in it.
//! The picture stays in memory for a moment and is never saved or sent.

use crate::dict;
pub use crate::lines::*;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, msg_send};
pub use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_foundation::{CFData, CFRetained, CGFloat};
use objc2_core_graphics::{CGDataProvider, CGImage, CGMainDisplayID, CGWindowListCopyWindowInfo, CGWindowListOption};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSRange, NSString};
use objc2_screen_capture_kit::*;
use objc2_vision::*;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

pub struct Screen {
    content: Option<(Retained<SCShareableContent>, Instant)>,
}

impl Screen {
    pub fn new() -> Self {
        CGMainDisplayID(); // Connects this process to the window server.
        Screen { content: None }
    }

    pub fn content(&mut self) -> Result<Retained<SCShareableContent>, String> {
        if let Some((c, t)) = &self.content && t.elapsed() < Duration::from_secs(60) { return Ok(c.clone()) }
        let (tx, rx) = channel::<Result<usize, String>>();
        let done = RcBlock::new(move |c: *mut SCShareableContent, e: *mut NSError| {
            let _ = tx.send(match unsafe { Retained::retain(c) } {
                Some(c) => Ok(Retained::into_raw(c) as usize),
                None => Err(unsafe { e.as_ref() }.map_or("no screen".into(), |e| e.localizedDescription().to_string())),
            });
        });
        unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &done) };
        let p = rx.recv_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())??;
        let c = unsafe { Retained::from_raw(p as *mut SCShareableContent) }.unwrap();
        self.content = Some((c.clone(), Instant::now()));
        Ok(c)
    }

    /// Picture of `area`, without the windows of process `hide` (our own popup).
    /// `scale` is pixels per point.
    pub fn picture(&mut self, area: CGRect, display: CGRect, id: u32, hide: i32, scale: f64) -> Result<CFRetained<CGImage>, String> {
        let c = self.content()?;
        unsafe {
            let Some(d) = c.displays().iter().find(|d| d.displayID() == id) else { self.content = None; return Err("display changed".into()) };
            let own: Vec<_> = c.applications().iter().filter(|a| a.processID() == hide).collect();
            let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(), &d, &NSArray::from_retained_slice(&own), &NSArray::new());
            let cfg = SCStreamConfiguration::new();
            cfg.setSourceRect(CGRect::new(CGPoint::new(min_x(&area) - min_x(&display), max_y(&display) - max_y(&area)), area.size));
            cfg.setWidth((area.size.width * scale) as usize);
            cfg.setHeight((area.size.height * scale) as usize);
            cfg.setShowsCursor(false);
            let (tx, rx) = channel::<Result<usize, String>>();
            let done = RcBlock::new(move |i: *mut CGImage, e: *mut NSError| {
                let _ = tx.send(match NonNull::new(i) {
                    Some(i) => Ok(CFRetained::into_raw(CFRetained::retain(i)).as_ptr() as usize),
                    None => Err(e.as_ref().map_or("no picture".into(), |e| e.localizedDescription().to_string())),
                });
            });
            SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &cfg, Some(&done));
            let p = rx.recv_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())??;
            Ok(CFRetained::from_raw(NonNull::new(p as *mut CGImage).unwrap()))
        }
    }
}

/// Frame of the front window under a point, so text of a window beside it is not mixed in.
pub fn window_at(p: CGPoint, main_height: CGFloat, hide: i32) -> Option<CGRect> {
    let opt = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let list = CGWindowListCopyWindowInfo(opt, 0)?;
    let list: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe { &*(CFRetained::as_ptr(&list).as_ptr() as *const _) };
    let num = |d: &NSDictionary<NSString, AnyObject>, k: &str| -> f64 {
        d.objectForKey(&NSString::from_str(k)).and_then(|n| n.downcast::<NSNumber>().ok()).map_or(-1.0, |n| n.doubleValue())
    };
    for w in list.iter() {
        // 0 is a normal window, up to 8 are floating panels. Higher ones are menus, the Dock and see-through covers.
        if !(0.0..=8.0).contains(&num(&w, "kCGWindowLayer")) || num(&w, "kCGWindowOwnerPID") as i32 == hide { continue }
        let Some(b) = w.objectForKey(&NSString::from_str("kCGWindowBounds")) else { continue };
        let b: &NSDictionary<NSString, AnyObject> = unsafe { &*(Retained::as_ptr(&b) as *const _) };
        let (x, y, wd, h) = (num(b, "X"), num(b, "Y"), num(b, "Width"), num(b, "Height"));
        let r = rect(x, main_height - y - h, x + wd, main_height - y);
        if min_x(&r) <= p.x && p.x < max_x(&r) && min_y(&r) <= p.y && p.y < max_y(&r) { return Some(r) }
    }
    None
}

/// Loads the text reader by reading a small picture that has text in it.
pub fn warm() {
    let png = include_bytes!("../../assets/warm.png");
    let data = objc2_foundation::NSData::with_bytes(png);
    let h = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
    let _ = h.performRequests_error(&NSArray::from_slice(&[&***text_request()]));
}

fn text_request() -> Retained<VNRecognizeTextRequest> {
    let req = VNRecognizeTextRequest::new();

    req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    req.setRecognitionLanguages(&NSArray::from_retained_slice(&["zh-Hans", "zh-Hant", "en-US"].map(NSString::from_str)));
    req
}

/// The read that may be stopped when the cursor needs another word.
static RUNNING: std::sync::Mutex<Option<Stop>> = std::sync::Mutex::new(None);
struct Stop(Retained<VNRecognizeTextRequest>);
// Apple allows `cancel` from another thread. Nothing else is done with it there.
unsafe impl Send for Stop {}
/// Stops reading ahead. The word under the cursor goes first.
pub fn stop() { WANTED.store(true, Relaxed); if let Some(r) = RUNNING.lock().unwrap().take() { unsafe { r.0.cancel() } } }
/// Something more important is waiting.
pub static WANTED: AtomicBool = AtomicBool::new(false);

/// The lines with Chinese in a picture, and if there is other text too.
pub fn lines(img: &CGImage, area: CGRect, may_stop: bool) -> Result<(Vec<Line>, bool), String> {
    let place = |b: CGRect| CGRect::new(
        CGPoint::new(min_x(&area) + b.origin.x * area.size.width, min_y(&area) + b.origin.y * area.size.height),
        CGSize::new(b.size.width * area.size.width, b.size.height * area.size.height));
    let req = text_request();
    if may_stop {
        *RUNNING.lock().unwrap() = Some(Stop(req.clone()));
        if WANTED.load(Relaxed) { RUNNING.lock().unwrap().take(); return Err("stopped".into()) }
    }
    let h = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), img, &NSDictionary::new()) };
    let done = h.performRequests_error(&NSArray::from_slice(&[&***req])).map_err(|e| e.localizedDescription().to_string());
    // Taken away means stopped.
    if may_stop && RUNNING.lock().unwrap().take().is_none() { return Err("stopped".into()) }
    done?;
    let (mut out, mut other) = (vec![], false);
    for o in req.results().iter().flat_map(|r| r.iter()) {
        let Some(best) = o.topCandidates(1).firstObject() else { continue };
        let chars: Vec<char> = best.string().to_string().chars().collect();
        if !chars.iter().any(|&c| dict::is_han(c)) { other |= chars.len() > 1; continue }
        let (mut boxes, mut at) = (vec![], 0);
        for (k, c) in chars.iter().enumerate() {
            let n = c.len_utf16();
            if dict::is_han(*c) {
                let b: Option<Retained<VNRectangleObservation>> = unsafe {
                    msg_send![&best, boundingBoxForRange: NSRange::new(at, n), error: std::ptr::null_mut::<*mut NSError>()]
                };
                if let Some(b) = b { boxes.push((k, place(unsafe { b.boundingBox() }))) }
            }
            at += n;
        }
        out.push(Line { chars, rect: place(unsafe { o.boundingBox() }), boxes, print: vec![], unit: 1.0 });
    }
    let px = Pixels::of(img);
    for l in &mut out { l.print = px.as_ref().map_or(vec![], |px| px.print(whole(&l.rect), area)) }
    Ok((out, other))
}

pub type Image = CGImage;
/// The bytes of a picture.
pub struct Data(CFRetained<CFData>);
impl std::ops::Deref for Data { type Target = [u8]; fn deref(&self) -> &[u8] { unsafe { self.0.as_bytes_unchecked() } } }
impl Pixels {
    pub fn of(img: &CGImage) -> Option<Self> {
        let data = CGDataProvider::data(CGImage::data_provider(Some(img)).as_deref())?;
        Some(Pixels { data: Data(data), row: CGImage::bytes_per_row(Some(img)), w: CGImage::width(Some(img)), h: CGImage::height(Some(img)), unit: 1.0 })
    }
}
