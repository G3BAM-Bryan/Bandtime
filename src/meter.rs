//! Thick semicircle gauge. Zero is straight up. Left is early, right is late.
//! Green covers the chosen band. Red is outside it. Labels use Liberation Sans (OFL).

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use tiny_skia::{Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub const WIDTH: u32 = 760;
pub const HEIGHT: u32 = 420;

const FONT_BYTES: &[u8] = include_bytes!("../assets/LiberationSans-Regular.ttf");

/// `dt_ms` is the average error. `band_ms` is the half-width of the green zone.
/// The scale is always −200 ms to +200 ms. Returns straight RGBA pixels.
pub fn draw(dt_ms: Option<f32>, band_ms: f32) -> Vec<u8> {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT).expect("meter pixmap");
    let cx = WIDTH as f32 / 2.0;
    let cy = 352.0;
    let outer = 330.0;
    let inner = 250.0;
    let mid = (outer + inner) / 2.0;
    let band = band_ms.clamp(10.0, 190.0);

    let red = color(0xc4, 0x38, 0x32);
    let green = color(0x2f, 0x9a, 0x46);
    fill_span(&mut pixmap, cx, cy, outer, inner, -200.0, -band, red);
    fill_span(&mut pixmap, cx, cy, outer, inner, band, 200.0, red);
    fill_span(&mut pixmap, cx, cy, outer, inner, -band, band, green);
    stroke_span(&mut pixmap, cx, cy, mid, -200.0, 200.0, color_a(255, 255, 255, 210), 2.4);

    let tick_ink = color(0xee, 0xee, 0xea);
    for mark in [-200.0_f32, -band, 0.0, band, 200.0] {
        let len = if mark == 0.0 { 18.0 } else { 14.0 };
        tick(&mut pixmap, cx, cy, inner, mark, len, tick_ink);
    }

    let font = font();
    let label = color(0xe8, 0xea, 0xe4);
    let label_r = inner - 46.0;
    blit(font, &mut pixmap, "0 ms", cx, cy - label_r, 22.0, label, Align::Center);
    blit(
        font,
        &mut pixmap,
        &with_ms(band),
        cx + label_r * angle(band).cos(),
        cy - label_r * angle(band).sin() + 6.0,
        20.0,
        label,
        Align::Center,
    );
    blit(
        font,
        &mut pixmap,
        &with_ms(-band),
        cx + label_r * angle(-band).cos(),
        cy - label_r * angle(-band).sin() + 6.0,
        20.0,
        label,
        Align::Center,
    );
    let end_y = cy - inner * angle(-200.0).sin() + 74.0;
    blit(
        font,
        &mut pixmap,
        "−200 ms",
        cx + ((outer + inner) / 2.0) * angle(-200.0).cos(),
        end_y,
        22.0,
        label,
        Align::Center,
    );
    blit(
        font,
        &mut pixmap,
        "+200 ms",
        cx + ((outer + inner) / 2.0) * angle(200.0).cos(),
        end_y,
        22.0,
        label,
        Align::Center,
    );

    let shown = dt_ms.unwrap_or(0.0).clamp(-200.0, 200.0);
    let needle = if dt_ms.is_none() {
        color(0x9a, 0xa5, 0x8c)
    } else {
        color(0xc6, 0xef, 0x3a)
    };
    let ang = angle(shown);
    let reach = inner * 0.62;
    stroke_line(
        &mut pixmap,
        cx,
        cy,
        cx + reach * ang.cos(),
        cy - reach * ang.sin(),
        needle,
        4.5,
    );

    stroke_circle(&mut pixmap, cx, cy, 16.0, color(0xd5, 0xd8, 0xce), 2.5);
    fill_circle(&mut pixmap, cx, cy, 13.0, color(0x14, 0x16, 0x12));

    unpremultiply(pixmap.data().to_vec())
}

fn fill_span(pixmap: &mut Pixmap, cx: f32, cy: f32, outer: f32, inner: f32, from_ms: f32, to_ms: f32, color: Color) {
    let mut path = PathBuilder::new();
    let steps = 48;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (x, y) = polar(cx, cy, outer, from_ms + (to_ms - from_ms) * t);
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    for i in (0..=steps).rev() {
        let t = i as f32 / steps as f32;
        let (x, y) = polar(cx, cy, inner, from_ms + (to_ms - from_ms) * t);
        path.line_to(x, y);
    }
    path.close();
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = tiny_skia::Shader::SolidColor(color);
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_span(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, from_ms: f32, to_ms: f32, color: Color, width: f32) {
    let mut path = PathBuilder::new();
    let steps = 56;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (x, y) = polar(cx, cy, radius, from_ms + (to_ms - from_ms) * t);
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = tiny_skia::Shader::SolidColor(color);
        let mut stroke = Stroke::default();
        stroke.width = width;
        stroke.line_cap = LineCap::Butt;
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn tick(pixmap: &mut Pixmap, cx: f32, cy: f32, inner: f32, ms: f32, len: f32, color: Color) {
    let ang = angle(ms);
    let x1 = cx + (inner - 2.0) * ang.cos();
    let y1 = cy - (inner - 2.0) * ang.sin();
    let x2 = cx + (inner - 2.0 - len) * ang.cos();
    let y2 = cy - (inner - 2.0 - len) * ang.sin();
    stroke_line(pixmap, x1, y1, x2, y2, color, 2.4);
}

fn stroke_line(pixmap: &mut Pixmap, x1: f32, y1: f32, x2: f32, y2: f32, color: Color, width: f32) {
    let mut path = PathBuilder::new();
    path.move_to(x1, y1);
    path.line_to(x2, y2);
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = tiny_skia::Shader::SolidColor(color);
        let mut stroke = Stroke::default();
        stroke.width = width;
        stroke.line_cap = LineCap::Round;
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Color) {
    let mut path = PathBuilder::new();
    path.push_circle(cx, cy, radius);
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = tiny_skia::Shader::SolidColor(color);
        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn stroke_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Color, width: f32) {
    let mut path = PathBuilder::new();
    path.push_circle(cx, cy, radius);
    if let Some(path) = path.finish() {
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = tiny_skia::Shader::SolidColor(color);
        let mut stroke = Stroke::default();
        stroke.width = width;
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn polar(cx: f32, cy: f32, radius: f32, ms: f32) -> (f32, f32) {
    let ang = angle(ms);
    (cx + radius * ang.cos(), cy - radius * ang.sin())
}

/// −200 ms is raised above due west, 0 is straight up, +200 ms is raised above due east.
/// The arc is a shallow smile, not a semicircle.
pub fn angle(ms: f32) -> f32 {
    let t = (ms.clamp(-200.0, 200.0) + 200.0) / 400.0;
    let lift = 46.0_f32.to_radians();
    let start = std::f32::consts::PI - lift;
    let end = lift;
    start + (end - start) * t
}

fn with_ms(ms: f32) -> String {
    let n = ms.round() as i32;
    if n > 0 {
        format!("+{n} ms")
    } else if n < 0 {
        format!("−{} ms", -n)
    } else {
        "0 ms".to_string()
    }
}

fn color(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn color_a(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[allow(dead_code)]
enum Align {
    Left,
    Center,
    Right,
}

fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| Font::from_bytes(FONT_BYTES, FontSettings::default()).expect("meter font"))
}

fn blit(font: &Font, pixmap: &mut Pixmap, text: &str, x: f32, baseline: f32, size: f32, color: Color, align: Align) {
    let (cr, cg, cb) = {
        let c = color.to_color_u8();
        (c.red(), c.green(), c.blue())
    };
    let mut glyphs = Vec::new();
    let mut width = 0.0_f32;
    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, size);
        width += metrics.advance_width;
        glyphs.push((metrics, bitmap));
    }
    let mut pen = match align {
        Align::Left => x,
        Align::Center => x - width / 2.0,
        Align::Right => x - width,
    };
    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    for (metrics, bitmap) in glyphs {
        if metrics.width > 0 && metrics.height > 0 {
            let origin_x = pen + metrics.xmin as f32;
            let origin_y = baseline - metrics.height as f32 - metrics.ymin as f32;
            for row in 0..metrics.height {
                for col in 0..metrics.width {
                    let cov = bitmap[col + row * metrics.width];
                    if cov == 0 {
                        continue;
                    }
                    let px = origin_x as i32 + col as i32;
                    let py = origin_y as i32 + row as i32;
                    if px < 0 || py < 0 || px >= w || py >= h {
                        continue;
                    }
                    blend(pixmap, px as u32, py as u32, cr, cg, cb, cov);
                }
            }
        }
        pen += metrics.advance_width;
    }
}

fn blend(pixmap: &mut Pixmap, x: u32, y: u32, r: u8, g: u8, b: u8, cov: u8) {
    let i = ((y * pixmap.width() + x) * 4) as usize;
    let px = pixmap.data_mut();
    let sa = cov as u32;
    let sr = r as u32 * sa / 255;
    let sg = g as u32 * sa / 255;
    let sb = b as u32 * sa / 255;
    let inv = 255 - sa;
    px[i] = (sr + px[i] as u32 * inv / 255) as u8;
    px[i + 1] = (sg + px[i + 1] as u32 * inv / 255) as u8;
    px[i + 2] = (sb + px[i + 2] as u32 * inv / 255) as u8;
    px[i + 3] = (sa + px[i + 3] as u32 * inv / 255) as u8;
}

fn unpremultiply(mut data: Vec<u8>) -> Vec<u8> {
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 || a == 255 {
            continue;
        }
        px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
        px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
        px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_points_up_and_the_ends_sit_above_the_hub() {
        let up = angle(0.0);
        assert!((up - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        assert!(angle(-200.0) > up && angle(-200.0) < std::f32::consts::PI);
        assert!(angle(200.0) > 0.0 && angle(200.0) < up);
        assert!(angle(-60.0) > up);
    }

    #[test]
    fn draw_produces_opaque_and_clear_pixels() {
        let pixels = draw(Some(-70.0), 50.0);
        assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
        assert!(pixels.chunks(4).any(|p| p[3] == 255));
        assert!(pixels.chunks(4).any(|p| p[3] == 0));
        assert!(pixels.chunks(4).any(|p| p[0] > 160 && p[1] < 80 && p[3] == 255));
        assert!(pixels.chunks(4).any(|p| p[1] > 120 && p[0] < 80 && p[3] == 255));
    }
}
