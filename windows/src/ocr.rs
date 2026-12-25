//! Finds the lines of text in a picture and reads them, on the processor, without the internet.
//! The two small models come from PP-OCRv6 (see models/README.md).

use rten::{Model, ModelOptions, RunOptions, ThreadPool};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use std::sync::Arc;

pub struct Eye { find: Model, read: Model, chars: Vec<char> }

/// A place in a picture, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Place { pub x0: f32, pub y0: f32, pub x1: f32, pub y1: f32 }

/// A line that was read. For each character the middle and how sure the model is.
pub struct Text { pub place: Place, pub chars: Vec<char>, pub at: Vec<f32>, pub sure: Vec<f32> }

/// Pixels as blue, green, red, not used.
#[derive(Clone, Copy)]
pub struct Shot<'a> { pub px: &'a [u8], pub w: usize, pub h: usize }

/// A part of the picture in another size. `N` numbers per pixel: 3 leaves the last one out.
pub fn scaled<const N: usize>(m: Shot, p: Place, w: usize, h: usize) -> Vec<f32> {
    let axis = |a: f32, k: f32, n: usize, max: usize| -> Vec<(usize, Vec<f32>)> { (0..n).map(|i| {
        let (c, r) = (a + (i as f32 + 0.5) * k - 0.5, k.max(1.0));
        let (lo, hi) = ((c - r).ceil() as i32, (c + r).floor() as i32);
        let first = lo.clamp(0, max as i32 - 1) as usize;
        let mut v = vec![0f32; hi.clamp(0, max as i32 - 1) as usize - first + 1];
        // What is over the edge counts for the last pixel.
        for j in lo..=hi { v[j.clamp(0, max as i32 - 1) as usize - first] += (1.0 - (j as f32 - c).abs() / r).max(0.0) }
        let s: f32 = v.iter().sum();
        v.iter_mut().for_each(|x| *x /= s);
        (first, v)
    }).collect() };
    let (ax, ay) = (axis(p.x0, (p.x1 - p.x0) / w as f32, w, m.w), axis(p.y0, (p.y1 - p.y0) / h as f32, h, m.h));
    let (ya, yb) = (ay.iter().map(|a| a.0).min().unwrap_or(0), ay.iter().map(|a| a.0 + a.1.len()).max().unwrap_or(0));
    let mut mid = vec![0f32; w * (yb - ya) * N];
    for (row, y) in mid.chunks_exact_mut(w * N).zip(ya..yb) {
        let line = &m.px[y * m.w * 4..(y + 1) * m.w * 4];
        for (out, (first, f)) in row.chunks_exact_mut(N).zip(&ax) {
            for (c, f) in line[first * 4..].chunks_exact(4).zip(f) { for k in 0..N { out[k] += c[k] as f32 * f } }
        }
    }
    let mut out = vec![0f32; w * h * N];
    for (row, (first, f)) in out.chunks_exact_mut(w * N).zip(&ay) {
        for (line, f) in mid[(first - ya) * w * N..].chunks_exact(w * N).zip(f) { for (o, v) in row.iter_mut().zip(line) { *o += v * f } }
    }
    out
}

impl Eye {
    pub fn new() -> Result<Self, String> {
        let open = |b: &'static [u8]| { let mut o = ModelOptions::with_all_ops(); o.prepack_weights(true); o.load_static_slice(b).map_err(|e| e.to_string()) };
        Ok(Eye {
            find: open(include_bytes!("../models/find.onnx"))?,
            read: open(include_bytes!("../models/read.onnx"))?,
            chars: include_str!("../models/chars.txt").split('\n').map(|c| c.chars().next().unwrap_or(' ')).collect(),
        })
    }

    fn run(&self, m: &Model, size: [usize; 2], from: &[f32], fit: impl Fn(usize, f32) -> f32, pool: &Arc<ThreadPool>) -> Result<Tensor<f32>, String> {
        let [w, h] = size;
        let mut t = NdTensor::<f32, 4>::zeros([1, 3, h, w]);
        if let Some(d) = t.data_mut() { for (c, plane) in d.chunks_exact_mut(w * h).enumerate() { for (o, v) in plane.iter_mut().zip(from.chunks_exact(3)) { *o = fit(c, v[c]) } } }
        let how = RunOptions::default().with_thread_pool(Some(pool.clone()));
        m.run_one(t.view().into(), Some(how)).map_err(|e| e.to_string())?.try_into().map_err(|_| "unexpected answer".to_string())
    }

    /// Where the lines are. `k` makes the picture smaller first: less work on a screen with small pixels.
    pub fn find(&self, m: Shot, k: f32, pool: &Arc<ThreadPool>) -> Result<Vec<Place>, String> {
        let up = |v: usize| ((v as f32 * k / 32.0).round().max(1.0) * 32.0) as usize;
        let (w, h) = (up(m.w), up(m.h));
        let all = Place { x0: 0.0, y0: 0.0, x1: m.w as f32, y1: m.h as f32 };
        let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
        let map = self.run(&self.find, [w, h], &scaled::<3>(m, all, w, h), |c, v| (v / 255.0 - mean[c]) / std[c], pool)?.to_vec();
        // Each connected part of the map is a line.
        let (mut seen, mut out, mut todo) = (vec![false; w * h], vec![], vec![]);
        for i in 0..w * h {
            if seen[i] || map[i] <= 0.2 { continue }
            let (mut x0, mut y0, mut x1, mut y1, mut sum, mut n) = (w, h, 0, 0, 0f32, 0f32);
            seen[i] = true;
            todo.push(i);
            while let Some(j) = todo.pop() {
                let (x, y) = (j % w, j / w);
                (x0, y0, x1, y1, sum, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), sum + map[j], n + 1.0);
                for b in y.saturating_sub(1)..=(y + 1).min(h - 1) { for a in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let q = b * w + a;
                    if !seen[q] && map[q] > 0.2 { seen[q] = true; todo.push(q) }
                } }
            }
            if n < 12.0 || sum / n < 0.4 { continue }
            // The map shows the heart of a line. Grow it to the whole line.
            let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
            let d = bw * bh * 1.4 / (2.0 * (bw + bh));
            let (kx, ky) = (m.w as f32 / w as f32, m.h as f32 / h as f32);
            out.push(Place { x0: ((x0 as f32 - d) * kx).max(0.0), y0: ((y0 as f32 - d) * ky).max(0.0), x1: ((x1 as f32 + 1.0 + d) * kx).min(all.x1), y1: ((y1 as f32 + 1.0 + d) * ky).min(all.y1) });
        }
        Ok(out)
    }

    pub fn read(&self, m: Shot, p: Place, pool: &Arc<ThreadPool>) -> Result<Text, String> {
        let h = 48;
        // The width goes up in steps of 8, so a line is never squeezed.
        let real = (p.x1 - p.x0) / (p.y1 - p.y0) * h as f32;
        let w = ((real / 8.0).ceil().max(4.0) * 8.0) as usize;
        let wide = Place { x1: p.x0 + (p.x1 - p.x0) * w as f32 / real, ..p };
        let out = self.run(&self.read, [w, h], &scaled::<3>(m, wide, w, h), |_, v| v / 127.5 - 1.0, pool)?;
        let (steps, n) = (out.size(1), out.size(2));
        let mut t = Text { place: p, chars: vec![], at: vec![], sure: vec![] };
        let mut last = 0;
        for (i, row) in out.to_vec().chunks_exact(n).enumerate() {
            let (k, sure) = row.iter().enumerate().fold((0, f32::MIN), |a, (k, &v)| if v > a.1 { (k, v) } else { a });
            // 0 means nothing here. The same character in the next step is still the same one.
            if k != 0 && k != last {
                t.chars.push(self.chars.get(k - 1).copied().unwrap_or(' '));
                t.at.push(p.x0 + (i as f32 + 0.5) / steps as f32 * (wide.x1 - wide.x0));
                t.sure.push(sure);
            }
            last = k;
        }
        Ok(t)
    }
}
