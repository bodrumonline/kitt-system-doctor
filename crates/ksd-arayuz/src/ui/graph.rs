//! Graphs of the last samples. The history becomes exactly `SLOTS` values in
//! `0..1`, oldest first, the newest at the right edge; times without a
//! measurement become `GAP`. The lines are painted here and not by a Slint
//! `Path`: the software renderer only takes one with a fixed set of points,
//! cannot leave a gap in it, and thins a line that lies on the edge.

use std::cell::RefCell;
use std::collections::VecDeque;

use slint::{Color, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

pub const SLOTS: usize = 60;

/// Not a measured zero, and not NaN either: that never compares equal and
/// would make the window repaint without end.
const GAP: f32 = -0.2;

pub fn norm_f32(data: &VecDeque<f32>, max: f32) -> ModelRc<f32> {
    let m = max.max(1e-9);
    pad(data.iter().map(|x| slot(x / m)).collect())
}

pub fn norm_f64(data: &VecDeque<f64>, max: f64) -> ModelRc<f32> {
    let m = max.max(1e-9);
    pad(data.iter().map(|x| slot((x / m) as f32)).collect())
}

fn slot(x: f32) -> f32 {
    if x.is_nan() { GAP } else { x.clamp(0.0, 1.0) }
}

fn pad(mut v: Vec<f32>) -> ModelRc<f32> {
    if v.len() > SLOTS {
        v = v.split_off(v.len() - SLOTS);
    } else if v.len() < SLOTS {
        let mut out = vec![GAP; SLOTS - v.len()];
        out.extend(v);
        v = out;
    }
    known(v)
}

/// Enough for every line of a page with many devices.
const KEPT: usize = 32;

thread_local! {
    static RECENT: RefCell<VecDeque<(Vec<f32>, ModelRc<f32>)>> = const { RefCell::new(VecDeque::new()) };
}

/// The model already in use when the values are the same: a resting device
/// must not be painted again with every sample.
fn known(values: Vec<f32>) -> ModelRc<f32> {
    RECENT.with_borrow_mut(|recent| {
        if let Some((_, model)) = recent.iter().find(|(v, _)| *v == values) {
            return model.clone();
        }
        let model = ModelRc::new(VecModel::from(values.clone()));
        if recent.len() == KEPT {
            recent.pop_front();
        }
        recent.push_back((values, model.clone()));
        model
    })
}

/// A line with a fainter area below it. `thick` is in pixels.
pub fn draw(values: &ModelRc<f32>, color: Color, w: i32, h: i32, thick: f32, fill: f32) -> Image {
    let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h)) else {
        return Image::default();
    };
    // Layouts pass through sizes that are never shown.
    if w < 2 || h < 2 || w > 16_384 || h > 16_384 {
        return Image::default();
    }
    let values: Vec<f32> = values.iter().collect();
    let shade = paint(&values, w as usize, h as usize, thick, fill);
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let part = |c: u8, a: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    for (to, a) in buffer.make_mut_slice().iter_mut().zip(shade) {
        *to = Rgba8Pixel {
            r: part(color.red(), a),
            g: part(color.green(), a),
            b: part(color.blue(), a),
            a,
        };
    }
    Image::from_rgba8_premultiplied(buffer)
}

/// Coverage of every pixel, row by row.
fn paint(values: &[f32], w: usize, h: usize, thick: f32, fill: f32) -> Vec<u8> {
    let mut shade = vec![0u8; w * h];
    let half = thick / 2.0;
    // Keeps the whole line inside at both ends of the scale.
    let y_of = |v: f32| half + (1.0 - v) * (h as f32 - thick).max(0.0);
    let step = w as f32 / (values.len().max(2) - 1) as f32;
    let area = (fill * 255.0) as u8;
    for (i, pair) in values.windows(2).enumerate() {
        let &[a, b] = pair else { continue };
        if a < 0.0 || b < 0.0 {
            continue;
        }
        let (x0, y0, y1) = (i as f32 * step, y_of(a), y_of(b));
        let slope = (y1 - y0) / step;
        let long = slope.hypot(1.0);
        // Each column belongs to one segment only, or the area would be
        // painted twice where two of them meet.
        for x in column(x0, w)..column(x0 + step, w) {
            let y = y0 + slope * (x as f32 + 0.5 - x0);
            for row in y.max(0.0) as usize..h {
                shade[row * w + x] = area.max(shade[row * w + x]);
            }
        }
        // The line reaches over into its neighbours, which rounds the corner.
        for x in column(x0 - half, w)..column(x0 + step + half + 1.0, w) {
            let at = (x as f32 + 0.5 - x0).clamp(0.0, step);
            let y = y0 + slope * at;
            let reach = (half + 1.0) * long;
            let (top, bottom) = ((y - reach).max(0.0) as usize, (y + reach) as usize + 1);
            for row in top..bottom.min(h) {
                let (dx, dy) = (x as f32 + 0.5 - x0, row as f32 + 0.5 - y0);
                let along = ((dx + dy * slope) / (long * long)).clamp(0.0, step);
                let away = (dx - along).hypot(dy - along * slope);
                let cover = (half + 0.5 - away).clamp(0.0, 1.0);
                let over = (cover * 255.0) as u8;
                let below = shade[row * w + x];
                if over > below {
                    shade[row * w + x] = over;
                }
            }
        }
    }
    shade
}

/// First pixel whose centre is not left of `x`.
fn column(x: f32, w: usize) -> usize {
    ((x - 0.5).ceil().max(0.0) as usize).min(w)
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
