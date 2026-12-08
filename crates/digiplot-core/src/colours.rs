//! Image colours: the few saturated colours of a plot's curves, used as starting colours for new
//! Datasets so a Dataset can look like the curve it follows.

use image::RgbaImage;

use crate::project::{CropRegion, Project};

/// At most this many colours are returned.
pub const MAX_IMAGE_COLOURS: usize = 8;
/// About this many pixels are read; larger areas are subsampled on a regular grid.
const MAX_PIXELS: u64 = 250_000;
/// Pixels below this saturation (grey, white, pale anti-aliasing blends) are skipped.
const MIN_SATURATION: f64 = 0.5;
/// Pixels whose brightest channel is below this (black, dark blends) are skipped.
const MIN_VALUE: u8 = 60;
/// Pixels whose darkest channel is above this (near white) are skipped.
const MAX_MIN_CHANNEL: u8 = 200;
/// Colour bins are this many levels wide per channel.
const BIN_STEP: u8 = 16;
/// Colours closer than this (RGB distance) are the same colour; the more frequent one wins.
const MERGE_DISTANCE: f64 = 70.0;
/// A paler colour within this many degrees of hue of a kept colour is a tint of it.
const TINT_HUE: f64 = 15.0;
/// A colour with fewer pixels than this share of the most frequent one is edge noise.
const MIN_SHARE: f64 = 0.05;
/// An Image colour this close (RGB distance) to a Dataset's colour counts as used by it.
const USED_DISTANCE: f64 = 40.0;

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let d = |i: usize| f64::from(a[i]) - f64::from(b[i]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// Hue (degrees) and saturation of an RGB colour.
fn hue_saturation([r, g, b]: [u8; 3]) -> (f64, f64) {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0);
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, d / max)
}

/// True if `candidate` is a near-duplicate of the accepted colour `kept`: close in RGB, or a
/// paler tint of the same hue (an anti-aliased edge).
fn same_colour(kept: [u8; 3], candidate: [u8; 3]) -> bool {
    if distance(kept, candidate) < MERGE_DISTANCE {
        return true;
    }
    let (hk, sk) = hue_saturation(kept);
    let (hc, sc) = hue_saturation(candidate);
    let dh = (hk - hc).abs();
    dh.min(360.0 - dh) < TINT_HUE && sc <= sk
}

/// The saturated colours of `image` (inside `crop`, if any), at most [`MAX_IMAGE_COLOURS`],
/// most frequent first. Grey, black, white and anti-aliasing blends are left out. Large areas
/// are subsampled; the result is deterministic.
pub fn image_colours(image: &RgbaImage, crop: Option<CropRegion>) -> Vec<[u8; 3]> {
    let (w, h) = image.dimensions();
    let (x0, y0, x1, y1) = match crop {
        Some(c) => (
            c.x.floor().clamp(0.0, f64::from(w)) as u32,
            c.y.floor().clamp(0.0, f64::from(h)) as u32,
            (c.x + c.width).ceil().clamp(0.0, f64::from(w)) as u32,
            (c.y + c.height).ceil().clamp(0.0, f64::from(h)) as u32,
        ),
        None => (0, 0, w, h),
    };
    // A crop missing the image shows the whole image, as the Overlay does.
    let (x0, y0, x1, y1) = if x1 > x0 && y1 > y0 {
        (x0, y0, x1, y1)
    } else {
        (0, 0, w, h)
    };
    let area = u64::from(x1 - x0) * u64::from(y1 - y0);
    let mut step = 1u32;
    while area / u64::from(step * step) > MAX_PIXELS {
        step += 1;
    }

    // bin -> (pixel count, channel sums); a BTreeMap keeps the order deterministic.
    let mut bins: std::collections::BTreeMap<[u8; 3], (u64, [u64; 3])> =
        std::collections::BTreeMap::new();
    for y in (y0..y1).step_by(step as usize) {
        for x in (x0..x1).step_by(step as usize) {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            if a < 128 {
                continue;
            }
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            if max < MIN_VALUE
                || min > MAX_MIN_CHANNEL
                || f64::from(max - min) / f64::from(max) < MIN_SATURATION
            {
                continue;
            }
            let e = bins
                .entry([r / BIN_STEP, g / BIN_STEP, b / BIN_STEP])
                .or_insert((0, [0; 3]));
            e.0 += 1;
            e.1[0] += u64::from(r);
            e.1[1] += u64::from(g);
            e.1[2] += u64::from(b);
        }
    }

    let mut ranked: Vec<(u64, [u8; 3], [u8; 3])> = bins
        .into_iter()
        .map(|(key, (n, sum))| {
            let mean = [0, 1, 2].map(|i| (sum[i] / n) as u8);
            (n, mean, key)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)));

    let top = ranked.first().map_or(0, |r| r.0);
    let mut out: Vec<[u8; 3]> = Vec::new();
    for (n, colour, _) in ranked {
        if (n as f64) < MIN_SHARE * top as f64 {
            break;
        }
        if out.len() == MAX_IMAGE_COLOURS {
            break;
        }
        if out.iter().all(|&c| !same_colour(c, colour)) {
            out.push(colour);
        }
    }
    out
}

/// Starting colour of a new Dataset: the first of `image_colours` that no Dataset of `project`
/// uses (within a small distance), else the first unused palette colour, else the palette
/// cycled by Dataset count.
pub fn starting_colour(project: &Project, image_colours: &[[u8; 3]]) -> [u8; 3] {
    let used = |c: [u8; 3]| {
        project
            .datasets
            .iter()
            .any(|d| d.colour.is_some_and(|u| distance(u, c) < USED_DISTANCE))
    };
    image_colours
        .iter()
        .copied()
        .find(|&c| !used(c))
        .unwrap_or_else(|| project.next_colour())
}

/// A colour typed as `#rrggbb` (the `#` is optional, case is free).
pub fn parse_hex(text: &str) -> Result<[u8; 3], String> {
    let t = text.trim();
    let digits = t.strip_prefix('#').unwrap_or(t);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("`{t}` is not a colour: type it as #rrggbb."));
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).expect("hex digits");
    Ok([channel(0), channel(2), channel(4)])
}

/// A colour as the field shows it: `#e6194b`.
pub fn format_hex(colour: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", colour[0], colour[1], colour[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::PALETTE;
    use image::Rgba;

    #[test]
    fn hex_parses_with_or_without_hash_and_any_case() {
        assert_eq!(parse_hex("#e6194b"), Ok([230, 25, 75]));
        assert_eq!(parse_hex("  E6194B "), Ok([230, 25, 75]));
        assert_eq!(parse_hex("#000000"), Ok([0, 0, 0]));
        assert_eq!(parse_hex("#ffffff"), Ok([255, 255, 255]));
    }

    #[test]
    fn hex_refuses_malformed_text() {
        for bad in [
            "", "#", "#fff", "#12345", "#1234567", "#gg0000", "red", "##112233", "#é12345",
        ] {
            assert!(parse_hex(bad).is_err(), "{bad:?} must be refused");
        }
    }

    #[test]
    fn hex_formats_lowercase_and_round_trips() {
        assert_eq!(format_hex([230, 25, 75]), "#e6194b");
        assert_eq!(format_hex([0, 0, 0]), "#000000");
        for c in PALETTE {
            assert_eq!(parse_hex(&format_hex(c)), Ok(c));
        }
    }

    const RED: [u8; 3] = [230, 25, 75];
    const BLUE: [u8; 3] = [0, 114, 255];

    fn blend(base: [u8; 3], colour: [u8; 3], cover: f64) -> [u8; 3] {
        [0, 1, 2].map(|i| {
            (f64::from(base[i]) * (1.0 - cover) + f64::from(colour[i]) * cover).round() as u8
        })
    }

    /// 400x200 white image, black axes, a long red curve (y ~ 60) and a shorter blue one
    /// (y ~ 140), both with anti-aliased edges.
    fn synthetic() -> RgbaImage {
        let mut img = RgbaImage::from_pixel(400, 200, Rgba([255, 255, 255, 255]));
        for y in 0..200u32 {
            for x in 0..400u32 {
                let mut px = [255u8, 255, 255];
                if x == 20 || x == 21 || y == 180 || y == 181 {
                    px = [0, 0, 0];
                }
                let curve = |cy: f64, x_max: u32| {
                    let c = cy + 10.0 * (f64::from(x) / 30.0).sin();
                    (x > 25 && x < x_max)
                        .then(|| (1.5 + 1.0 - (f64::from(y) - c).abs()).clamp(0.0, 1.0))
                };
                if let Some(cover) = curve(60.0, 380).filter(|c| *c > 0.0) {
                    px = blend(px, RED, cover);
                }
                if let Some(cover) = curve(140.0, 250).filter(|c| *c > 0.0) {
                    px = blend(px, BLUE, cover);
                }
                img.put_pixel(x, y, Rgba([px[0], px[1], px[2], 255]));
            }
        }
        img
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        distance(a, b) < 40.0
    }

    #[test]
    fn red_and_blue_in_order_of_area() {
        let c = image_colours(&synthetic(), None);
        assert_eq!(c.len(), 2, "{c:?}");
        assert!(near(c[0], RED), "{c:?}");
        assert!(near(c[1], BLUE), "{c:?}");
        assert_eq!(c, image_colours(&synthetic(), None), "deterministic");
    }

    #[test]
    fn no_near_duplicates() {
        let c = image_colours(&synthetic(), None);
        for (i, a) in c.iter().enumerate() {
            for b in &c[i + 1..] {
                assert!(distance(*a, *b) >= MERGE_DISTANCE);
            }
        }
    }

    #[test]
    fn crop_restricts_the_colours() {
        let img = synthetic();
        let crop = CropRegion::new(30.0, 115.0, 200.0, 50.0).unwrap();
        let c = image_colours(&img, Some(crop));
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(near(c[0], BLUE), "{c:?}");
    }

    #[test]
    fn grey_black_and_white_give_nothing() {
        let mut img = RgbaImage::from_pixel(50, 50, Rgba([255, 255, 255, 255]));
        for x in 0..50 {
            img.put_pixel(x, 10, Rgba([0, 0, 0, 255]));
            img.put_pixel(x, 20, Rgba([128, 128, 128, 255]));
        }
        assert!(image_colours(&img, None).is_empty());
    }

    #[test]
    fn at_most_eight_colours() {
        let mut img = RgbaImage::from_pixel(160, 10, Rgba([255, 255, 255, 255]));
        let hues: [[u8; 3]; 10] = [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 255, 0],
            [0, 255, 255],
            [255, 0, 255],
            [255, 128, 0],
            [128, 0, 255],
            [0, 128, 0],
            [128, 0, 0],
        ];
        for (i, h) in hues.iter().enumerate() {
            for x in 0..16u32 {
                for y in 0..10u32 {
                    img.put_pixel(i as u32 * 16 + x, y, Rgba([h[0], h[1], h[2], 255]));
                }
            }
        }
        assert!(image_colours(&img, None).len() <= MAX_IMAGE_COLOURS);
    }

    #[test]
    fn large_images_are_subsampled() {
        // 4000x4000 solid blue: 16M pixels; the result must still be right (and fast).
        let img = RgbaImage::from_pixel(4000, 4000, Rgba([0, 114, 255, 255]));
        assert_eq!(image_colours(&img, None), vec![[0, 114, 255]]);
    }

    #[test]
    fn starting_colour_skips_used_image_colours() {
        let mut p = Project::new("p");
        let image = [RED, BLUE];
        assert_eq!(starting_colour(&p, &image), RED);
        p.add_dataset("a").unwrap();
        p.set_dataset_colour(0, [225, 30, 80]).unwrap();
        assert_eq!(starting_colour(&p, &image), BLUE);
        p.add_dataset("b").unwrap();
        p.set_dataset_colour(1, BLUE).unwrap();
        // Both used: the palette fallback (a colour no Dataset has exactly).
        let c = starting_colour(&p, &image);
        assert!(!p.datasets.iter().any(|d| d.colour == Some(c)));
        assert!(PALETTE.contains(&c));
        assert_eq!(starting_colour(&p, &[]), c);
    }
}
