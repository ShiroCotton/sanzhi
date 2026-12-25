//! Draws the panels with Direct2D and DirectWrite, and shows them in small windows that float over everything.

pub use crate::parts::*;
pub use crate::screen::{CGPoint as Point, CGRect as Rect, CGSize as Size};

/// The last line of King's panel.
pub const HINT: &str = "Rest on a word to read it";

/// Rough sizes, only to run the tests on another system.
#[cfg(not(windows))]
pub fn height(s: &str, st: Style, w: f64) -> f64 { (width(s, st) / w).ceil().max(1.0) * st.line }
#[cfg(not(windows))]
pub fn width(s: &str, st: Style) -> f64 { s.chars().map(|c| if crate::dict::is_han(c) { st.size } else { st.size * 0.55 }).sum() }

#[cfg(windows)]
pub use system::*;
#[cfg(windows)]
mod system {
    use super::*;
    use crate::ocr::{Place, Shot, scaled};
    use crate::screen::{self, Bitmap};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::*, Gdi::*};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HSTRING, Result, w};
    use windows_numerics::{Matrix3x2, Vector2};

    /// The drawing tools, with every font, picture and shadow that was used before.
    struct Kit {
        paper: ID2D1DCRenderTarget,
        shapes: ID2D1Factory,
        letters: IDWriteFactory,
        round: ID2D1StrokeStyle,
        fonts: HashMap<(u32, u32, bool, bool, bool), IDWriteTextFormat>,
        pictures: HashMap<(usize, u32), ID2D1Bitmap>,
        shadows: HashMap<[usize; 4], ID2D1Bitmap>,
    }
    thread_local! { static KIT: RefCell<Option<Kit>> = const { RefCell::new(None) }; }
    fn kit<R>(f: impl FnOnce(&mut Kit) -> R) -> R { KIT.with_borrow_mut(|k| f(k.get_or_insert_with(|| Kit::new().expect("Direct2D")))) }
    /// Puts the tools away. They come back by themselves. Needed before the program ends: Windows takes Direct2D away first.
    pub fn forget() { KIT.take(); }

    fn area(r: Rect) -> D2D_RECT_F { D2D_RECT_F { left: r.origin.x as f32, top: r.origin.y as f32, right: (r.origin.x + r.size.width) as f32, bottom: (r.origin.y + r.size.height) as f32 } }
    fn rounded(r: Rect, radius: f64) -> D2D1_ROUNDED_RECT { D2D1_ROUNDED_RECT { rect: area(r), radiusX: radius as f32, radiusY: radius as f32 } }
    fn rows(l: &IDWriteTextLayout) -> DWRITE_TEXT_METRICS { let mut m = DWRITE_TEXT_METRICS::default(); let _ = unsafe { l.GetMetrics(&mut m) }; m }

    impl Kit {
        fn new() -> Result<Self> {
            unsafe {
                let shapes: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                // Without the graphics card: these pictures are small, and its driver takes a lot of memory.
                let paper = shapes.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: PIXELS, ..Default::default() })?;
                paper.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let ends = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
                Ok(Kit { round: shapes.CreateStrokeStyle(&ends, None)?, paper, shapes, letters: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, fonts: HashMap::new(), pictures: HashMap::new(), shadows: HashMap::new() })
            }
        }

        fn layout(&mut self, s: &str, st: Style, w: f64) -> Result<IDWriteTextLayout> {
            let key = ((st.size * 10.0) as u32, (st.line * 10.0) as u32, st.bold, st.hanzi, st.center);
            if !self.fonts.contains_key(&key) {
                let (name, bold, low) = if st.hanzi { ("Microsoft YaHei UI", 700, 0.34) } else { ("Segoe UI", 600, 0.2412) };
                unsafe {
                    let f = self.letters.CreateTextFormat(&HSTRING::from(name), None, DWRITE_FONT_WEIGHT(if st.bold { bold } else { 400 }), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, st.size as f32, w!("zh-CN"))?;
                    // The letters stand on the same height as on the Mac.
                    f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, st.line as f32, (st.line - st.size * low) as f32)?;
                    if st.center { f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)? }
                    self.fonts.insert(key, f);
                }
            }
            unsafe { self.letters.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), &self.fonts[&key], w as f32, 10_000.0) }
        }
        /// Text that does not fit ends with "…".
        fn fit(&mut self, s: &str, st: Style, w: f64, most: u32) -> Result<IDWriteTextLayout> {
            let all = self.layout(s, st, w)?;
            if rows(&all).lineCount <= most { return Ok(all) }
            let c: Vec<char> = s.chars().collect();
            let cut = |n: usize| c[..n].iter().collect::<String>().trim_end().to_string() + "…";
            let (mut lo, mut hi) = (0, c.len());
            while lo < hi { let n = (lo + hi).div_ceil(2); if rows(&self.layout(&cut(n), st, w)?).lineCount <= most { lo = n } else { hi = n - 1 } }
            self.layout(&cut(lo), st, w)
        }

        fn ink(&self, c: u32, a: f64) -> Result<ID2D1SolidColorBrush> {
            let f = |s: u32| ((c >> s) & 255) as f32 / 255.0;
            unsafe { self.paper.CreateSolidColorBrush(&D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a: a as f32 }, None) }
        }
        fn bitmap(&self, px: &[u8], w: usize) -> Result<ID2D1Bitmap> {
            let size = D2D_SIZE_U { width: w as u32, height: (px.len() / 4 / w) as u32 };
            unsafe { self.paper.CreateBitmap(size, Some(px.as_ptr() as _), w as u32 * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 }) }
        }
        /// A dog, made as large as it will be on the screen.
        fn picture(&mut self, png: &'static [u8], to: u32) -> Result<ID2D1Bitmap> {
            let key = (png.as_ptr() as usize, to);
            if let Some(b) = self.pictures.get(&key) { return Ok(b.clone()) }
            let (px, w, h) = unpack(png).ok_or(E_FAIL)?;
            let tall = (to as usize * h).div_ceil(w);
            let all = Place { x0: 0.0, y0: 0.0, x1: w as f32, y1: h as f32 };
            let small: Vec<u8> = scaled::<4>(Shot { px: &px, w, h }, all, to as usize, tall).iter().map(|v| (v + 0.5) as u8).collect();
            let b = self.bitmap(&small, to as usize)?;
            self.pictures.insert(key, b.clone());
            Ok(b)
        }

        /// The soft shadow of a card. Its sides look the same everywhere, so a small one is made once and stretched.
        fn shadow(&mut self, r: Rect, radius: f64, u: f64) -> Result<()> {
            let (soft, down) = (11.0 * u, 7.0);
            let pad = (soft * 3.0).ceil() as usize;
            let most = 2 * (pad + (radius * u).ceil() as usize) + 1;
            let size = |v: f64| ((v * u).round() as usize).min(most);
            let (w, h) = (size(r.size.width), size(r.size.height));
            let key = [w, h, (radius * u) as usize, pad];
            if !self.shadows.contains_key(&key) {
                let px: Vec<u8> = blurred(w, h, radius * u, soft, pad).iter().flat_map(|a| [0, 0, 0, (a * 0.17 * 255.0 + 0.5) as u8]).collect();
                let b = self.bitmap(&px, w + pad * 2)?;
                self.shadows.insert(key, b);
            }
            let b = self.shadows[&key].clone();
            // From where in the small picture to where on the paper: the start, the middle, the end.
            let parts = |n: usize, from: f64, long: f64| {
                let (all, half, pad) = ((n + pad * 2) as f32, ((n + pad * 2) / 2) as f32, pad as f64 / u);
                let (a, z) = ((from - pad) as f32, (from + long + pad) as f32);
                if n < most { return vec![(0.0, all, a, z)] }
                let step = half / u as f32;
                vec![(0.0, half, a, a + step), (half, half + 1.0, a + step, z - step), (half + 1.0, all, z - step, z)]
            };
            unsafe {
                // No soft edges between the parts, or thin lines would show.
                self.paper.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                for y in parts(h, r.origin.y + down, r.size.height) { for x in parts(w, r.origin.x, r.size.width) {
                    let (to, from) = (D2D_RECT_F { left: x.2, top: y.2, right: x.3, bottom: y.3 }, D2D_RECT_F { left: x.0, top: y.0, right: x.1, bottom: y.1 });
                    self.paper.DrawBitmap(&b, Some(&to), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&from));
                } }
                self.paper.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            Ok(())
        }

        fn icon(&self, icon: Icon, c: Point, color: u32) -> Result<()> {
            let ink = self.ink(color, 1.0)?;
            let path = |p: &[(f64, f64)], thick: Option<f32>| -> Result<()> {
                let p: Vec<Vector2> = p.iter().map(|p| Vector2 { x: (c.x + p.0) as f32, y: (c.y + p.1) as f32 }).collect();
                unsafe {
                    let g = self.shapes.CreatePathGeometry()?;
                    let s = g.Open()?;
                    s.BeginFigure(p[0], if thick.is_none() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                    s.AddLines(&p[1..]);
                    s.EndFigure(if thick.is_none() { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                    s.Close()?;
                    match thick { Some(t) => self.paper.DrawGeometry(&g, &ink, t, &self.round), None => self.paper.FillGeometry(&g, &ink, None) }
                }
                Ok(())
            };
            match icon {
                Icon::Plus => { path(&[(-6.0, 0.0), (6.0, 0.0)], Some(2.0))?; path(&[(0.0, -6.0), (0.0, 6.0)], Some(2.0)) }
                Icon::Check => path(&[(-6.0, 0.5), (-1.8, 4.7), (6.0, -4.2)], Some(2.0)),
                Icon::Speaker => {
                    path(&[(-7.0, -2.2), (-7.0, 2.2), (-4.1, 2.2), (-0.2, 5.4), (-0.2, -5.4), (-4.1, -2.2)], None)?;
                    [4.0, 7.4].iter().try_for_each(|r| path(&(-7..=7).map(|k| { let a = (k as f64 * 5.0).to_radians(); (r * a.cos(), r * a.sin()) }).collect::<Vec<_>>(), Some(1.7)))
                }
            }
        }

        fn item(&mut self, it: &Item, u: f64) -> Result<()> {
            match it {
                Item::Fill { r, radius, color, alpha, shadow } => {
                    if *shadow { self.shadow(*r, *radius, u)? }
                    let shape = rounded(*r, *radius);
                    unsafe {
                        self.paper.FillRoundedRectangle(&shape, &self.ink(*color, *alpha)?);
                        if *shadow { self.paper.DrawRoundedRectangle(&shape, &self.ink(0, 0.06)?, 0.5, None) }
                    }
                }
                Item::Text { r, s, style } => {
                    let l = self.fit(s, *style, r.size.width, (r.size.height / style.line).round().max(1.0) as u32)?;
                    unsafe { self.paper.DrawTextLayout(Vector2 { x: r.origin.x as f32, y: r.origin.y as f32 }, &l, &self.ink(style.color, 1.0)?, D2D1_DRAW_TEXT_OPTIONS_NONE) }
                }
                Item::Pic { png, r, clip, radius } => {
                    let to = (r.size.width * u).round() as u32;
                    let b = self.picture(png, to)?;
                    unsafe {
                        if *radius == 0.0 {
                            self.paper.PushAxisAlignedClip(&area(*clip), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            self.paper.DrawBitmap(&b, Some(&area(*r)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                            self.paper.PopAxisAlignedClip();
                        } else {
                            let k = r.size.width as f32 / to as f32;
                            let place = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r.origin.x as f32, m32: r.origin.y as f32 } };
                            let how = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
                            let brush = self.paper.CreateBitmapBrush(&b, Some(&how), Some(&place))?;
                            // Next to the picture there is nothing. Without this its last row of pixels would go on to the edge.
                            self.paper.PushAxisAlignedClip(&area(*r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            self.paper.FillRoundedRectangle(&rounded(*clip, *radius), &brush);
                            self.paper.PopAxisAlignedClip();
                        }
                    }
                }
                Item::Icon { icon, c, color } => self.icon(*icon, *c, *color)?,
            }
            Ok(())
        }

        fn draw(&mut self, b: &Bitmap, u: f64, scene: &Scene) -> Result<()> {
            unsafe {
                self.paper.BindDC(b.dc, &RECT { left: 0, top: 0, right: b.w, bottom: b.h })?;
                self.paper.SetDpi(96.0 * u as f32, 96.0 * u as f32);
                self.paper.BeginDraw();
                self.paper.Clear(None);
                let done = scene.items.iter().try_for_each(|i| self.item(i, u));
                self.paper.EndDraw(None, None).and(done)
            }
        }
    }
    const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

    pub fn height(s: &str, st: Style, w: f64) -> f64 { kit(|k| k.layout(s, st, w)).map_or(1.0, |l| rows(&l).lineCount.max(1) as f64) * st.line }
    pub fn width(s: &str, st: Style) -> f64 { kit(|k| k.layout(s, Style { center: false, ..st }, 2000.0)).map_or(0.0, |l| rows(&l).widthIncludingTrailingWhitespace as f64).ceil() + 1.0 }

    /// The pixels of a PNG as blue, green, red, alpha, with the colours already multiplied by alpha.
    fn unpack(file: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
        let mut d = png::Decoder::new(std::io::Cursor::new(file));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().ok()?;
        let mut px = vec![0; r.output_buffer_size()?];
        let i = r.next_frame(&mut px).ok()?;
        if i.color_type != png::ColorType::Rgba { return None }
        for c in px.chunks_exact_mut(4) { let f = |v: u8| ((v as u32 * c[3] as u32 + 127) / 255) as u8; (c[0], c[1], c[2]) = (f(c[2]), f(c[1]), f(c[0])) }
        Some((px, i.width as usize, i.height as usize))
    }

    /// How dark each pixel of a blurred card is, from 0 to 1. `pad` is the empty space around it.
    fn blurred(w: usize, h: usize, radius: f64, soft: f64, pad: usize) -> Vec<f32> {
        let (tw, th) = (w + pad * 2, h + pad * 2);
        let shape: Vec<f32> = (0..tw * th).map(|i| {
            let (x, y) = (((i % tw) as f64 + 0.5 - tw as f64 / 2.0).abs() - w as f64 / 2.0 + radius, ((i / tw) as f64 + 0.5 - th as f64 / 2.0).abs() - h as f64 / 2.0 + radius);
            (0.5 - (x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius)).clamp(0.0, 1.0) as f32
        }).collect();
        let bell: Vec<f32> = (0..=pad * 2).map(|i| (-(i as f64 - pad as f64).powi(2) / (2.0 * soft * soft)).exp() as f32).collect();
        let sum: f32 = bell.iter().sum();
        // Blurs every row and turns the picture on its side. Twice gives both directions.
        let turn = |a: &[f32], w: usize, h: usize| {
            let mut out = vec![0f32; w * h];
            let mut row = vec![0f32; w + pad * 2];
            for y in 0..h {
                row[pad..pad + w].copy_from_slice(&a[y * w..(y + 1) * w]);
                for x in 0..w { out[x * h + y] = row[x..=x + pad * 2].iter().zip(&bell).map(|(a, b)| a * b).sum::<f32>() / sum }
            }
            out
        };
        turn(&turn(&shape, tw, th), th, tw)
    }

    fn drawn(scene: &Scene, u: f64) -> Option<Bitmap> {
        let b = Bitmap::new((scene.size.width * u).ceil() as i32, (scene.size.height * u).ceil() as i32).ok()?;
        for _ in 0..2 {
            if kit(|k| k.draw(&b, u, scene)).is_ok() { return Some(b) }
            forget();
        }
        None
    }
    pub fn to_png(scene: &Scene, u: f64, alpha: f64) -> Option<Vec<u8>> {
        let b = drawn(scene, u)?;
        let mut px = b.bytes().to_vec();
        for c in px.chunks_exact_mut(4) {
            let a = c[3] as u32;
            let f = |v: u8| (v as u32 * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
            (c[0], c[1], c[2], c[3]) = (f(c[2]), f(c[1]), f(c[0]), (a as f64 * alpha) as u8);
        }
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, b.w as u32, b.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.write_header().ok()?.write_image_data(&px).ok()?;
        Some(out)
    }
    /// A picture for the task bar.
    pub fn to_icon(scene: &Scene, u: f64, alpha: f64) -> Option<HICON> { unsafe { CreateIconFromResourceEx(&to_png(scene, u, alpha)?, true, 0x30000, 0, 0, LR_DEFAULTCOLOR).ok() } }
    /// Draws a scene in a normal window.
    pub fn paint(to: HDC, scene: &Scene, u: f64) { if let Some(b) = drawn(scene, u) { let _ = unsafe { BitBlt(to, 0, 0, b.w, b.h, Some(b.dc), 0, 0, SRCCOPY) }; } }
    /// The button at the place of a click.
    pub fn button(buttons: &[(Rect, Act)], at: LPARAM, u: f64) -> Option<Act> {
        let (x, y) = (at.0 as i16 as f64 / u, (at.0 >> 16) as i16 as f64 / u);
        buttons.iter().find(|b| inside(b.0, Point::new(x, y))).map(|b| b.1)
    }

    pub const PANEL: windows::core::PCWSTR = w!("SanzhiPanel");
    /// A window without a frame. It never takes the keyboard from the program you are reading in, only King's panel does.
    pub struct Panel { pub h: HWND, pub u: f64, pub buttons: Vec<(Rect, Act)>, through: bool }
    impl Panel {
        /// `through`: the mouse goes to the program below.
        pub fn new(through: bool, takes_keys: bool) -> Option<Self> {
            let how = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | if through { WS_EX_TRANSPARENT } else { WINDOW_EX_STYLE(0) } | if takes_keys { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE };
            let h = unsafe { CreateWindowExW(how, PANEL, w!("Sanzhi"), WS_POPUP, 0, 0, 0, 0, None, None, GetModuleHandleW(None).ok().map(|m| m.into()), None).ok()? };
            Some(Panel { h, u: 1.0, buttons: vec![], through })
        }
        /// Draws a scene and shows it, all at once. `origin` is the bottom left corner in points.
        pub fn put(&mut self, s: Scene, origin: Point, u: f64) {
            let Some(b) = drawn(&s, u) else { return };
            let (x, y) = ((origin.x * u).round() as i32, (-(origin.y + s.size.height) * u).round() as i32);
            (self.u, self.buttons) = (u, s.buttons);
            screen::ours(self.h.0 as isize, Some(rect(x as f64, -(y + b.h) as f64, b.w as f64, b.h as f64)));
            let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            unsafe {
                let _ = UpdateLayeredWindow(self.h, None, Some(&POINT { x, y }), Some(&SIZE { cx: b.w, cy: b.h }), Some(b.dc), Some(&POINT::default()), COLORREF(0), Some(&how), ULW_ALPHA);
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
        pub fn hide(&self) { unsafe { let _ = ShowWindow(self.h, SW_HIDE); } screen::ours(self.h.0 as isize, None) }
        pub fn let_through(&mut self, yes: bool) {
            if self.through == yes { return }
            self.through = yes;
            unsafe {
                let old = GetWindowLongPtrW(self.h, GWL_EXSTYLE);
                let bit = WS_EX_TRANSPARENT.0 as isize;
                SetWindowLongPtrW(self.h, GWL_EXSTYLE, if yes { old | bit } else { old & !bit });
            }
        }
    }
    impl Drop for Panel { fn drop(&mut self) { screen::ours(self.h.0 as isize, None); let _ = unsafe { DestroyWindow(self.h) }; } }
}
