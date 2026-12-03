//! Gobo images of the Open Fixture Library (`resources/gobos/*.svg|png`), turned
//! into light masks the 2.5D preview projects on the floor.
//!
//! The library does not say which colour of an image lets the light through
//! (some are a black disc with white holes, some the other way round, some
//! black shapes on transparency), so the colour covering the smaller part of the
//! disc is taken as the openings.

use std::collections::HashMap;

/// Side in pixels of the mask textures.
const SIDE: usize = 128;

/// Light mask (0 = blocked, 255 = open) of an RGBA image `side` × `side`: only the
/// inscribed disc is kept, its border softened.
pub fn mask_from_rgba(rgba: &[u8], side: usize) -> Vec<u8> {
    let c = (side as f32 - 1.0) / 2.0;
    let r = side as f32 / 2.0 * 0.97;
    // how much "ink" (dark and opaque) each pixel has, 0..1
    let ink = |i: usize| -> f32 {
        let (red, g, b, a) = (rgba[i * 4] as f32, rgba[i * 4 + 1] as f32, rgba[i * 4 + 2] as f32, rgba[i * 4 + 3] as f32 / 255.0);
        let lum = (0.299 * red + 0.587 * g + 0.114 * b) / 255.0;
        a * (1.0 - lum)
    };
    let inside = |x: usize, y: usize| ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt() <= r;
    let (mut dark, mut light) = (0usize, 0usize);
    for y in 0..side {
        for x in 0..side {
            if inside(x, y) {
                if ink(y * side + x) > 0.5 {
                    dark += 1;
                } else {
                    light += 1;
                }
            }
        }
    }
    // the smaller part is the openings
    let open_is_dark = dark <= light;
    let mut out = vec![0u8; side * side];
    for y in 0..side {
        for x in 0..side {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            if d > r + 1.0 {
                continue;
            }
            let k = ink(y * side + x);
            let open = if open_is_dark { k } else { 1.0 - k };
            let edge = ((r + 1.0 - d) / 2.0).clamp(0.0, 1.0);
            out[y * side + x] = (open * edge * 255.0).round() as u8;
        }
    }
    out
}

/// RGBA pixels (straight alpha) of a gobo file, scaled to `side` × `side`.
fn rasterize(path: &std::path::Path, side: usize) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if path.extension().map(|x| x == "svg").unwrap_or(false) {
        use resvg::{tiny_skia, usvg};
        let tree = usvg::Tree::from_data(&bytes, &usvg::Options::default()).ok()?;
        let size = tree.size();
        let scale = side as f32 / size.width().max(size.height()).max(1e-3);
        let mut pixmap = tiny_skia::Pixmap::new(side as u32, side as u32)?;
        let dx = (side as f32 - size.width() * scale) / 2.0;
        let dy = (side as f32 - size.height() * scale) / 2.0;
        resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy), &mut pixmap.as_mut());
        // tiny-skia keeps premultiplied colours
        let mut out = Vec::with_capacity(side * side * 4);
        for p in pixmap.pixels() {
            let a = p.alpha();
            let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            out.extend([un(p.red()), un(p.green()), un(p.blue()), a]);
        }
        Some(out)
    } else {
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let img = image::imageops::resize(&img, side as u32, side as u32, image::imageops::FilterType::Triangle);
        Some(img.into_raw())
    }
}

/// Light mask of a gobo whose image the library does not have: a pattern of its own for
/// each `seed`, so that two different gobos still look different (round holes on a ring,
/// sometimes one in the middle, or radial slots).
pub fn made_up_mask(seed: u64, side: usize) -> Vec<u8> {
    let c = (side as f32 - 1.0) / 2.0;
    let r = side as f32 / 2.0 * 0.97;
    let n = 3 + (seed % 6) as usize;
    let style = (seed / 6) % 3;
    let turn = (seed / 18 % 7) as f32 * 0.4;
    let mut out = vec![0u8; side * side];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = ((x as f32 - c) / r, (y as f32 - c) / r);
            let d = (dx * dx + dy * dy).sqrt();
            if d > 1.0 {
                continue;
            }
            let open = match style {
                // slots from the centre outwards
                0 => {
                    let a = (dy.atan2(dx) + turn).rem_euclid(std::f32::consts::TAU / n as f32) / (std::f32::consts::TAU / n as f32);
                    d > 0.18 && d < 0.92 && (a - 0.5).abs() < 0.17
                }
                // round holes on a ring, plus one in the middle with style 2
                _ => {
                    let hole = (0..n).any(|k| {
                        let a = k as f32 / n as f32 * std::f32::consts::TAU + turn;
                        ((dx - 0.58 * a.cos()).powi(2) + (dy - 0.58 * a.sin()).powi(2)).sqrt() < 0.75 / n as f32 + 0.06
                    });
                    hole || (style == 2 && d < 0.2)
                }
            };
            if open {
                out[y * side + x] = 255;
            }
        }
    }
    out
}

/// How much light of a gobo is seen across its beam from the side (the haze lights up
/// where the openings let the light through): `bins` values from one edge of the beam to
/// the other, 0..1 with the brightest = 1. `angle` turns the gobo (radians).
pub fn side_profile(mask: &[u8], side: usize, angle: f32, bins: usize) -> Vec<f32> {
    let (sn, cs) = angle.sin_cos();
    let c = (side as f32 - 1.0) / 2.0;
    let r = side as f32 / 2.0;
    let mut open = vec![0f32; bins];
    let mut all = vec![0f32; bins];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = ((x as f32 - c) / r, (y as f32 - c) / r);
            if dx * dx + dy * dy > 1.0 {
                continue;
            }
            let u = dx * cs + dy * sn;
            let b = (((u + 1.0) / 2.0 * bins as f32) as usize).min(bins - 1);
            open[b] += mask[y * side + x] as f32 / 255.0;
            all[b] += 1.0;
        }
    }
    // the share of each line of sight that is open, not the sum: the edges are as bright as the middle
    let frac: Vec<f32> = open.iter().zip(&all).map(|(o, a)| if *a > 0.0 { o / a } else { 0.0 }).collect();
    let max = frac.iter().copied().fold(0.0, f32::max);
    if max < 1e-3 {
        return vec![0.0; bins];
    }
    frac.iter().map(|v| (v / max).powf(1.4)).collect()
}

/// A gobo ready to draw: the texture for the floor and the mask for the beam.
pub struct GoboImage {
    pub tex: egui::TextureHandle,
    /// Light mask, `PROFILE_SIDE` × `PROFILE_SIDE`.
    small: Vec<u8>,
}

/// Side of the mask the beam profile is taken from (smaller than the texture: it is read
/// every frame). `SIDE` must be a multiple of it.
const PROFILE_SIDE: usize = 64;

impl GoboImage {
    /// See [`side_profile`].
    pub fn profile(&self, angle: f32, bins: usize) -> Vec<f32> {
        side_profile(&self.small, PROFILE_SIDE, angle, bins)
    }
}

/// The light mask of a gobo: its image in the library, else a made-up one.
fn load(resource: &str, name: &str) -> Vec<u8> {
    let real = crate::ofl::gobo_file(resource).and_then(|p| rasterize(&p, SIDE)).map(|rgba| mask_from_rgba(&rgba, SIDE));
    real.unwrap_or_else(|| {
        // FNV-1a: the same gobo gets the same pattern every time
        let key = if resource.is_empty() { name } else { resource };
        let seed = key.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        made_up_mask(seed, SIDE)
    })
}

fn shrink(mask: &[u8], from: usize, to: usize) -> Vec<u8> {
    let k = from / to;
    (0..to * to)
        .map(|i| {
            let (x, y) = (i % to * k, i / to * k);
            let sum: u32 = (0..k).flat_map(|dy| (0..k).map(move |dx| (dx, dy))).map(|(dx, dy)| mask[(y + dy) * from + x + dx] as u32).sum();
            (sum / (k * k) as u32) as u8
        })
        .collect()
}

/// Gobos drawn so far (loaded the first time they are drawn).
#[derive(Default)]
pub struct Gobos {
    img: HashMap<String, GoboImage>,
}

impl Gobos {
    /// Gobo slot `at` (wheel, slot) of a wheel. When the library has no image for it, a
    /// made-up pattern (different for each slot, even when the slots have no names).
    pub fn image(&mut self, ctx: &egui::Context, slot: &crate::model::SlotInfo, at: (u8, u8)) -> &GoboImage {
        let key = if slot.resource.is_empty() { format!("|{}|{}.{}", slot.name, at.0, at.1) } else { slot.resource.clone() };
        self.img.entry(key.clone()).or_insert_with(|| {
            let mask = load(&slot.resource, &key);
            let pixels = mask.iter().map(|a| egui::Color32::from_white_alpha(*a)).collect();
            let img = egui::ColorImage { size: [SIDE, SIDE], pixels, source_size: egui::vec2(SIDE as f32, SIDE as f32) };
            GoboImage { tex: ctx.load_texture(format!("gobo:{key}"), img, egui::TextureOptions::LINEAR), small: shrink(&mask, SIDE, PROFILE_SIDE) }
        })
    }

    /// The library was updated: images are read again.
    pub fn clear(&mut self) {
        self.img.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A black disc with a white round hole (the usual picture of a gobo).
    fn disc_with_hole(side: usize, hole_r: f32, invert: bool) -> Vec<u8> {
        let c = (side as f32 - 1.0) / 2.0;
        let mut v = vec![0u8; side * side * 4];
        for y in 0..side {
            for x in 0..side {
                let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
                let in_hole = d <= hole_r;
                let white = in_hole != invert;
                let i = (y * side + x) * 4;
                let col = if white { 255 } else { 0 };
                v[i..i + 4].copy_from_slice(&[col, col, col, 255]);
            }
        }
        v
    }

    #[test]
    fn the_smaller_colour_is_the_opening() {
        for invert in [false, true] {
            let side = 64;
            let m = mask_from_rgba(&disc_with_hole(side, 10.0, invert), side);
            let at = |x: usize, y: usize| m[y * side + x];
            // the hole (small area) is open, the rest of the disc is blocked, outside is blocked
            let (hole, body, corner) = (at(32, 32), at(32, 10), at(1, 1));
            assert!(hole > 200, "hole open");
            assert_eq!(corner, 0);
            assert!(body < 40);
        }
        // black shapes on transparency: the shapes are the openings
        let side = 32;
        let mut img = vec![0u8; side * side * 4];
        for y in 12..20 {
            for x in 12..20 {
                let i = (y * side + x) * 4;
                img[i + 3] = 255;
            }
        }
        let m = mask_from_rgba(&img, side);
        assert!(m[16 * side + 16] > 200);
        assert!(m[4 * side + 16] < 10);
    }

    #[test]
    fn the_beam_shows_the_openings_of_the_gobo() {
        let side = 64;
        // open disc: an even beam
        let open: Vec<u8> = disc_with_hole(side, 100.0, false).chunks(4).map(|p| p[0]).collect();
        let p = side_profile(&open, side, 0.0, 16);
        assert!(p.iter().all(|v| *v > 0.9), "{p:?}");
        // one hole in the middle: one ray in the middle, dark sides
        let hole = mask_from_rgba(&disc_with_hole(side, 8.0, false), side);
        let p = side_profile(&hole, side, 0.0, 16);
        assert!(p[7] > 0.9 && p[8] > 0.9 && p[1] < 0.05 && p[14] < 0.05, "{p:?}");
        // a made-up gobo with holes on a ring: rays at the sides, darker between them
        let m = made_up_mask(6, side);
        let p = side_profile(&m, side, 0.0, 24);
        let (lo, hi) = p.iter().fold((1f32, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi == 1.0 && lo < 0.3, "{p:?}");
        // different seeds, different patterns
        assert_ne!(made_up_mask(1, side), made_up_mask(2, side));
    }

    #[test]
    fn resources_are_never_paths() {
        assert!(crate::ofl::gobo_file("gobos/../x").is_none());
        assert!(crate::ofl::gobo_file("../gobos/x").is_none());
        assert!(crate::ofl::gobo_file("gobos/a/b").is_none());
        assert!(crate::ofl::gobo_file("gobos/aliases/robe/x").is_none());
    }

    /// Dev tool: `GOBO_DIR=<library>/resources/gobos cargo test contact_sheet -- --ignored`
    /// writes `target/gobos.png` with the mask of every gobo, to judge the opening heuristic.
    #[test]
    #[ignore]
    fn contact_sheet() {
        let dir = std::env::var("GOBO_DIR").expect("GOBO_DIR");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "svg" || x == "png").unwrap_or(false)).collect();
        files.sort();
        let cols = 10usize;
        let rows = files.len().div_ceil(cols);
        let cell = 96usize;
        let mut sheet = image::RgbaImage::from_pixel((cols * cell) as u32, (rows * cell) as u32, image::Rgba([20, 20, 28, 255]));
        for (n, p) in files.iter().enumerate() {
            let Some(rgba) = rasterize(p, SIDE) else { println!("cannot read {p:?}"); continue };
            let m = mask_from_rgba(&rgba, SIDE);
            for y in 0..cell {
                for x in 0..cell {
                    let v = m[(y * SIDE / cell) * SIDE + x * SIDE / cell];
                    sheet.put_pixel(((n % cols) * cell + x) as u32, ((n / cols) * cell + y) as u32, image::Rgba([v, v, (v as u32 * 9 / 10) as u8, 255]));
                }
            }
        }
        sheet.save("target/gobos.png").unwrap();
        println!("{} gobos", files.len());
    }
}
