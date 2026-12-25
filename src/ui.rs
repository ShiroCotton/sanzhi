//! Draws the panels on the Mac. No SwiftUI, no web view: that is what keeps the app small.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
pub use crate::parts::*;
pub use objc2_foundation::{NSPoint as Point, NSRect as Rect, NSSize as Size};
use std::cell::RefCell;

/// The last line of King's panel.
pub const HINT: &str = "Hold ⌥ to see the whole sentence";

fn color(c: u32, a: f64) -> Retained<NSColor> {
    let f = |s: u32| ((c >> s) & 255) as f64 / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(f(16), f(8), f(0), a)
}

fn attributed(s: &str, st: Style) -> Retained<NSAttributedString> {
    unsafe {
        let han = st.hanzi.then(|| NSFont::fontWithName_size(&NSString::from_str(if st.bold { "PingFangSC-Semibold" } else { "PingFangSC-Regular" }), st.size)).flatten();
        let font = han.unwrap_or_else(|| NSFont::systemFontOfSize_weight(st.size, if st.bold { NSFontWeightSemibold } else { NSFontWeightRegular }));
        let para = NSMutableParagraphStyle::new();
        para.setMinimumLineHeight(st.line);
        para.setMaximumLineHeight(st.line);
        if st.center { para.setAlignment(NSTextAlignment::Center) }
        let keys: [&NSString; 3] = [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName];
        let vals: [Retained<AnyObject>; 3] = [font.into(), color(st.color, 1.0).into(), para.into()];
        let d = NSDictionary::from_retained_objects(&keys, &vals);
        NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(s), Some(&d))
    }
}

const WRAP: NSStringDrawingOptions = NSStringDrawingOptions(NSStringDrawingOptions::UsesLineFragmentOrigin.0 | NSStringDrawingOptions::TruncatesLastVisibleLine.0);

pub fn height(s: &str, st: Style, w: f64) -> f64 {
    let r = attributed(s, st).boundingRectWithSize_options_context(NSSize::new(w, 1000.0), WRAP, None);
    ((r.size.height / st.line).round().max(1.0)) * st.line
}
pub fn width(s: &str, st: Style) -> f64 {
    attributed(s, st).boundingRectWithSize_options_context(NSSize::new(2000.0, 100.0), WRAP, None).size.width.ceil() + 1.0
}

fn draw_icon(icon: Icon, c: NSPoint, col: u32) {
    let p = NSBezierPath::new();
    let pt = |x: f64, y: f64| NSPoint::new(c.x + x, c.y + y);
    color(col, 1.0).set();
    p.setLineWidth(2.0);
    p.setLineCapStyle(NSLineCapStyle::Round);
    p.setLineJoinStyle(NSLineJoinStyle::Round);
    match icon {
        Icon::Plus => { p.moveToPoint(pt(-6.0, 0.0)); p.lineToPoint(pt(6.0, 0.0)); p.moveToPoint(pt(0.0, -6.0)); p.lineToPoint(pt(0.0, 6.0)) }
        Icon::Check => { p.moveToPoint(pt(-6.0, 0.5)); p.lineToPoint(pt(-1.8, 4.7)); p.lineToPoint(pt(6.0, -4.2)) }
        Icon::Speaker => {
            let b = NSBezierPath::new();
            b.moveToPoint(pt(-7.0, -2.2));
            for (x, y) in [(-7.0, 2.2), (-4.1, 2.2), (-0.2, 5.4), (-0.2, -5.4), (-4.1, -2.2)] { b.lineToPoint(pt(x, y)) }
            b.closePath();
            b.fill();
            p.setLineWidth(1.7);
            for r in [4.0, 7.4] {
                let (s, k) = (35f64.to_radians(), r);
                p.moveToPoint(pt(k * s.cos(), -k * s.sin()));
                p.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(c, r, -35.0, 35.0);
            }
        }
    }
    p.stroke();
}

pub fn draw(scene: &Scene) {
    for it in &scene.items {
        match it {
            Item::Fill { r, radius, color: c, alpha, shadow } => {
                let p = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(*r, *radius, *radius);
                NSGraphicsContext::saveGraphicsState_class();
                if *shadow {
                    let s = NSShadow::new();
                    s.setShadowColor(Some(&color(0, 0.17)));
                    s.setShadowBlurRadius(22.0);
                    s.setShadowOffset(NSSize::new(0.0, -7.0));
                    s.set();
                }
                color(*c, *alpha).set();
                p.fill();
                NSGraphicsContext::restoreGraphicsState_class();
                if *shadow { color(0, 0.06).set(); p.setLineWidth(0.5); p.stroke() }
            }
            Item::Text { r, s, style } => attributed(s, *style).drawWithRect_options_context(*r, WRAP, None),
            Item::Pic { png, r, clip, radius } => {
                let Some(img) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png)) else { continue };
                NSGraphicsContext::saveGraphicsState_class();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(*clip, *radius, *radius).addClip();
                unsafe { img.drawInRect_fromRect_operation_fraction_respectFlipped_hints(*r, rect(0.0, 0.0, 0.0, 0.0), NSCompositingOperation::SourceOver, 1.0, true, None) };
                NSGraphicsContext::restoreGraphicsState_class();
            }
            Item::Icon { icon, c, color } => draw_icon(*icon, *c, *color),
        }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SanzhiCanvas"]
    #[ivars = RefCell<Scene>]
    pub struct Canvas;

    unsafe impl NSObjectProtocol for Canvas {}

    impl Canvas {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstResponder))]
        fn first_responder(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _e: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _r: NSRect) { draw(&self.ivars().borrow()) }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            let act = self.ivars().borrow().buttons.iter().find(|b| inside(b.0, p)).map(|b| b.1);
            if let Some(a) = act { crate::act(a) }
        }
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, e: &NSEvent) { crate::flags(e) }
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool { crate::record(e) }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            if crate::record(e) { return }
            let k = e.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default();
            let has = |a: Act| self.ivars().borrow().buttons.iter().any(|b| b.1 == a);
            let act = match k.as_str() {
                " " | "\r" => [Act::Show, Act::GotIt, Act::Close].into_iter().find(|&a| has(a)),
                "1" => has(Act::Again).then_some(Act::Again),
                "2" => has(Act::GotIt).then_some(Act::GotIt),
                "\u{1b}" => Some(Act::Close),
                _ => None,
            };
            if let Some(a) = act { crate::act(a) }
        }
    }
);

impl Canvas {
    pub fn new(mtm: MainThreadMarker, s: Scene) -> Retained<Self> {
        let r = rect(0.0, 0.0, s.size.width, s.size.height);
        let this = Self::alloc(mtm).set_ivars(RefCell::new(s));
        unsafe { msg_send![super(this), initWithFrame: r] }
    }
    pub fn show(&self, s: Scene) {
        self.setFrameSize(s.size);
        *self.ivars().borrow_mut() = s;
        self.setNeedsDisplay(true);
    }
}

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "SanzhiPanel"]
    struct Panel;
    impl Panel {
        // Panels without a title bar cannot take key presses unless they say so. King's panel needs it to record a shortcut.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_be_key(&self) -> bool { true }
    }
);

/// A floating panel without a title bar that never takes the keyboard from the app you are reading in.
pub fn panel(mtm: MainThreadMarker, scene: Scene, origin: NSPoint, clicks: bool) -> Retained<NSPanel> {
    let r = NSRect::new(origin, scene.size);
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let p: Retained<Panel> = unsafe { msg_send![Panel::alloc(mtm), initWithContentRect: r, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
    let p: Retained<NSPanel> = p.into_super();
    unsafe { p.setReleasedWhenClosed(false) };
    p.setOpaque(false);
    p.setBackgroundColor(Some(&NSColor::clearColor()));
    p.setHasShadow(false);
    p.setLevel(NSPopUpMenuWindowLevel);
    p.setDepthLimit(NSWindowDepth::TwentyfourBitRGB);
    p.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::Stationary);
    p.setIgnoresMouseEvents(!clicks);
    p.setHidesOnDeactivate(false);
    p.setBecomesKeyOnlyIfNeeded(true);
    p.setContentView(Some(&Canvas::new(mtm, scene)));
    p.orderFrontRegardless();
    p
}

pub fn to_png(scene: &Scene, scale: f64) -> Option<Vec<u8>> {
    let (w, h) = (scene.size.width * scale, scene.size.height * scale);
    unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), w as isize, h as isize, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0)?;
        let base = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        let cg = base.CGContext();
        objc2_core_graphics::CGContext::translate_ctm(Some(&cg), 0.0, h);
        objc2_core_graphics::CGContext::scale_ctm(Some(&cg), scale, -scale);
        let ctx = NSGraphicsContext::graphicsContextWithCGContext_flipped(&cg, true);
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&ctx));
        draw(scene);
        NSGraphicsContext::restoreGraphicsState_class();
        Some(rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?.to_vec())
    }
}
