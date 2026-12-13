use std::fs;
use std::path::PathBuf;

use image::imageops::FilterType;
use image::RgbImage;

#[derive(Clone, Copy, Default)]
struct Cluster {
    r: f64,
    g: f64,
    b: f64,
    n: f64,
}

fn luma(c: (u8, u8, u8)) -> f64 {
    0.2126 * c.0 as f64 + 0.7152 * c.1 as f64 + 0.0722 * c.2 as f64
}

fn sat(c: (u8, u8, u8)) -> f64 {
    let max = c.0.max(c.1).max(c.2) as f64;
    let min = c.0.min(c.1).min(c.2) as f64;
    if max == 0.0 {
        0.0
    } else {
        (max - min) / max
    }
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f64 * (1.0 - t) + b.0 as f64 * t) as u8,
        (a.1 as f64 * (1.0 - t) + b.1 as f64 * t) as u8,
        (a.2 as f64 * (1.0 - t) + b.2 as f64 * t) as u8,
    )
}

fn lighten(c: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    mix(c, (255, 255, 255), t)
}
fn darken(c: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    mix(c, (0, 0, 0), t)
}

fn hex(c: (u8, u8, u8)) -> String {
    format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn relative_luminance(c: (u8, u8, u8)) -> f64 {
    fn channel(v: u8) -> f64 {
        let v = v as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
}

fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn rgb_to_hsl(c: (u8, u8, u8)) -> (f64, f64, f64) {
    let r = c.0 as f64 / 255.0;
    let g = c.1 as f64 / 255.0;
    let b = c.2 as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    fn hue(p: f64, q: f64, mut t: f64) -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    }
    fn byte(v: f64) -> u8 {
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    }
    let h = h.rem_euclid(360.0) / 360.0;
    let l = l.clamp(0.0, 1.0);
    let s = s.clamp(0.0, 1.0);
    if s <= 0.0 {
        let v = byte(l);
        return (v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    (
        byte(hue(p, q, h + 1.0 / 3.0)),
        byte(hue(p, q, h)),
        byte(hue(p, q, h - 1.0 / 3.0)),
    )
}

/// Smallest lightness change in HSL (hue and saturation kept) that raises the
/// contrast of `fg` against `bg` to at least `min`. Falls back to black or
/// white when no hue-preserving colour can reach the target.
fn clamp_for_contrast(fg: (u8, u8, u8), bg: (u8, u8, u8), min: f64) -> (u8, u8, u8) {
    if contrast_ratio(fg, bg) >= min {
        return fg;
    }
    let (h, s, l) = rgb_to_hsl(fg);
    let mut best: Option<(f64, (u8, u8, u8))> = None;
    for target in [0.0, 1.0] {
        if contrast_ratio(hsl_to_rgb(h, s, target), bg) < min {
            continue;
        }
        // `l` fails while the extreme passes: binary search the first
        // lightness that passes so the hue survives with the least move.
        let (mut fail, mut pass) = (l, target);
        for _ in 0..24 {
            let mid = (fail + pass) / 2.0;
            if contrast_ratio(hsl_to_rgb(h, s, mid), bg) >= min {
                pass = mid;
            } else {
                fail = mid;
            }
        }
        let delta = (pass - l).abs();
        if best.as_ref().is_none_or(|(d, _)| delta < *d) {
            best = Some((delta, hsl_to_rgb(h, s, pass)));
        }
    }
    best.map(|(_, color)| color).unwrap_or_else(|| {
        if contrast_ratio((255, 255, 255), bg) >= contrast_ratio((0, 0, 0), bg) {
            (255, 255, 255)
        } else {
            (0, 0, 0)
        }
    })
}

fn ensure_contrast(fg: (u8, u8, u8), backgrounds: &[(u8, u8, u8)], min: f64) -> (u8, u8, u8) {
    let mut fg = fg;
    for _ in 0..=backgrounds.len() {
        let worst = backgrounds.iter().copied().min_by(|a, b| {
            contrast_ratio(fg, *a)
                .partial_cmp(&contrast_ratio(fg, *b))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        match worst {
            Some(bg) if contrast_ratio(fg, bg) < min => fg = clamp_for_contrast(fg, bg, min),
            _ => return fg,
        }
    }
    if backgrounds.iter().all(|bg| contrast_ratio(fg, *bg) >= min) {
        return fg;
    }
    // Straddling backgrounds can ping-pong the clamp: keep the better extreme.
    let worst = |c: (u8, u8, u8)| {
        backgrounds
            .iter()
            .map(|bg| contrast_ratio(c, *bg))
            .fold(f64::MAX, f64::min)
    };
    if worst((255, 255, 255)) >= worst((0, 0, 0)) {
        (255, 255, 255)
    } else {
        (0, 0, 0)
    }
}

fn quantize(img: &RgbImage) -> Vec<((u8, u8, u8), f64)> {
    let k = 8usize;
    let mut pixels = Vec::new();
    for p in img.pixels() {
        pixels.push((p[0], p[1], p[2]));
    }
    if pixels.is_empty() {
        return vec![((255, 166, 43), 1.0)];
    }
    let mut centers = Vec::with_capacity(k);
    for i in 0..k {
        let idx = (i * pixels.len() / k).min(pixels.len() - 1);
        centers.push(pixels[idx]);
    }
    for _ in 0..12 {
        let mut clusters = vec![Cluster::default(); k];
        for &p in &pixels {
            let mut best = 0;
            let mut best_d = f64::MAX;
            for (i, c) in centers.iter().enumerate() {
                let d = (p.0 as f64 - c.0 as f64).powi(2)
                    + (p.1 as f64 - c.1 as f64).powi(2)
                    + (p.2 as f64 - c.2 as f64).powi(2);
                if d < best_d {
                    best_d = d;
                    best = i;
                }
            }
            let cl = &mut clusters[best];
            cl.r += p.0 as f64;
            cl.g += p.1 as f64;
            cl.b += p.2 as f64;
            cl.n += 1.0;
        }
        for i in 0..k {
            if clusters[i].n > 0.0 {
                centers[i] = (
                    (clusters[i].r / clusters[i].n) as u8,
                    (clusters[i].g / clusters[i].n) as u8,
                    (clusters[i].b / clusters[i].n) as u8,
                );
            }
        }
    }
    // Recompute final cluster weights from the quantized centers.
    let mut counts = vec![0.0f64; k];
    for &p in &pixels {
        let mut best = 0;
        let mut best_d = f64::MAX;
        for (i, c) in centers.iter().enumerate() {
            let d = (p.0 as f64 - c.0 as f64).powi(2)
                + (p.1 as f64 - c.1 as f64).powi(2)
                + (p.2 as f64 - c.2 as f64).powi(2);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        counts[best] += 1.0;
    }
    let total = pixels.len() as f64;
    centers
        .into_iter()
        .enumerate()
        .filter(|(i, _)| counts[*i] > 0.0)
        .map(|(i, c)| (c, counts[i] / total))
        .collect()
}

fn choose_accent(colors: &[((u8, u8, u8), f64)]) -> (u8, u8, u8) {
    let max_sat = colors.iter().map(|(c, _)| sat(*c)).fold(0.0, f64::max);
    if max_sat < 0.26 {
        return (255, 166, 43);
    }
    let mut accent = colors
        .iter()
        .max_by(|(a, wa), (b, wb)| {
            let sa = sat(*a) * (0.25 + wa) * (1.0 - (luma(*a) - 140.0).abs() / 360.0);
            let sb = sat(*b) * (0.25 + wb) * (1.0 - (luma(*b) - 140.0).abs() / 360.0);
            sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(c, _)| *c)
        .unwrap_or((255, 166, 43));
    if sat(accent) < 0.30 {
        return (255, 166, 43);
    }
    if luma(accent) < 62.0 {
        accent = lighten(accent, 0.35);
    } else if luma(accent) > 205.0 {
        accent = darken(accent, 0.28);
    }
    accent
}

fn make_dark(colors: &[((u8, u8, u8), f64)], accent: (u8, u8, u8)) -> String {
    let accent = if sat(accent) < 0.30 {
        (255, 166, 43)
    } else {
        accent
    };
    let darkest = colors
        .iter()
        .min_by(|(a, _), (b, _)| {
            luma(*a)
                .partial_cmp(&luma(*b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(c, _)| *c)
        .unwrap_or((0, 0, 0));
    let bg = darken(darkest, 0.72);
    let panel = lighten(bg, 0.055);
    let panel2 = lighten(bg, 0.025);
    let border = lighten(bg, 0.14);
    let fg = if luma(bg) > 140.0 {
        (17, 17, 17)
    } else {
        (242, 242, 242)
    };
    let fg = ensure_contrast(fg, &[bg, panel, panel2], 4.5);
    let muted = clamp_for_contrast(mix(fg, bg, 0.58), bg, 3.0);
    let accent = clamp_for_contrast(accent, bg, 3.0);
    format!(
        "[dark]\nbg={}\npanel={}\npanel2={}\nborder={}\nfg={}\nmuted={}\naccent={}\n",
        hex(bg),
        hex(panel),
        hex(panel2),
        hex(border),
        hex(fg),
        hex(muted),
        hex(accent)
    )
}

fn make_light(colors: &[((u8, u8, u8), f64)], accent: (u8, u8, u8)) -> String {
    let accent = if sat(accent) < 0.30 {
        (255, 166, 43)
    } else {
        accent
    };
    let lightest = colors
        .iter()
        .max_by(|(a, _), (b, _)| {
            luma(*a)
                .partial_cmp(&luma(*b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(c, _)| *c)
        .unwrap_or((245, 243, 238));
    let bg = mix(lightest, (255, 255, 255), 0.88);
    let panel = mix(bg, (255, 255, 255), 0.55);
    let panel2 = mix(bg, (0, 0, 0), 0.035);
    let border = mix(bg, (0, 0, 0), 0.16);
    let fg = ensure_contrast((17, 17, 17), &[bg, panel, panel2], 4.5);
    let muted = clamp_for_contrast(mix(fg, bg, 0.55), bg, 3.0);
    let accent = if luma(accent) < 34.0 {
        lighten(accent, 0.25)
    } else {
        accent
    };
    let accent = clamp_for_contrast(accent, bg, 3.0);
    format!(
        "[light]\nbg={}\npanel={}\npanel2={}\nborder={}\nfg={}\nmuted={}\naccent={}\n",
        hex(bg),
        hex(panel),
        hex(panel2),
        hex(border),
        hex(fg),
        hex(muted),
        hex(accent)
    )
}

fn write_atomic(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, content)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(temporary);
        return Err(error);
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let wallpaper = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "/usr/share/backgrounds/bulbaos.png".into());
    let output = args.get(2).cloned();
    let img = image::open(&wallpaper)?;
    let small = img.resize(96, 96, FilterType::Triangle).to_rgb8();
    let colors = quantize(&small);
    let accent = choose_accent(&colors);
    let palette = format!(
        "{}{}",
        make_dark(&colors, accent),
        make_light(&colors, accent)
    );
    let path = output.unwrap_or_else(|| "/etc/bulba/palette".into());
    let path = PathBuf::from(path);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    write_atomic(&path, &palette)?;
    println!("palette: {} accent=#{}", path.display(), hex(accent));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grayscale_wallpapers_keep_the_bulba_accent() {
        assert_eq!(choose_accent(&[((128, 128, 128), 1.0)]), (255, 166, 43));
    }

    #[test]
    fn palette_has_both_themes_and_hex_colors() {
        let colors = [((20, 30, 40), 1.0)];
        let accent = choose_accent(&colors);
        let palette = format!(
            "{}{}",
            make_dark(&colors, accent),
            make_light(&colors, accent)
        );
        assert!(palette.starts_with("[dark]\n"));
        assert!(palette.contains("[light]\n"));
        for line in palette
            .lines()
            .skip(1)
            .filter(|line| !line.starts_with('['))
        {
            let value = line.split_once('=').unwrap().1;
            assert_eq!(value.len(), 6);
            assert!(value.as_bytes().iter().all(|byte| byte.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn mixing_clamps_the_ratio() {
        assert_eq!(mix((0, 0, 0), (255, 255, 255), -1.0), (0, 0, 0));
        assert_eq!(mix((0, 0, 0), (255, 255, 255), 2.0), (255, 255, 255));
    }

    type Section = std::collections::BTreeMap<String, (u8, u8, u8)>;
    type Swatch = ((u8, u8, u8), f64);

    fn rgb_of(value: &str) -> (u8, u8, u8) {
        let byte = |i: usize| u8::from_str_radix(&value[i..i + 2], 16).unwrap();
        (byte(0), byte(2), byte(4))
    }

    fn sections(palette: &str) -> Vec<(String, Section)> {
        let mut out: Vec<(String, Section)> = Vec::new();
        for line in palette.lines() {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                out.push((name.to_string(), std::collections::BTreeMap::new()));
            } else if let Some((key, value)) = line.split_once('=') {
                out.last_mut()
                    .unwrap()
                    .1
                    .insert(key.to_string(), rgb_of(value));
            }
        }
        out
    }

    fn hue_delta(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
        let (ha, _, _) = rgb_to_hsl(a);
        let (hb, _, _) = rgb_to_hsl(b);
        let delta = (ha - hb).abs() % 360.0;
        delta.min(360.0 - delta)
    }

    fn lab(c: (u8, u8, u8)) -> (f64, f64, f64) {
        fn linear(v: u8) -> f64 {
            let v = v as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        }
        let (r, g, b) = (linear(c.0), linear(c.1), linear(c.2));
        let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
        fn f(t: f64) -> f64 {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        }
        let (fx, fy, fz) = (f(x), f(y), f(z));
        (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
    }

    fn delta_e(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
        let (l1, a1, b1) = lab(a);
        let (l2, a2, b2) = lab(b);
        ((l1 - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2)).sqrt()
    }

    fn assert_contrast_contract(palette: &str) {
        let parsed = sections(palette);
        assert_eq!(parsed.len(), 2, "expected [dark] and [light]");
        for (name, values) in parsed {
            let bg = values["bg"];
            for back in ["bg", "panel", "panel2"] {
                let ratio = contrast_ratio(values["fg"], values[back]);
                assert!(ratio >= 4.5, "{name}: fg on {back} = {ratio:.2} < 4.5");
            }
            let muted = contrast_ratio(values["muted"], bg);
            assert!(muted >= 3.0, "{name}: muted on bg = {muted:.2} < 3.0");
            let accent = contrast_ratio(values["accent"], bg);
            assert!(accent >= 3.0, "{name}: accent on bg = {accent:.2} < 3.0");
        }
    }

    fn palette_for(colors: &[((u8, u8, u8), f64)]) -> String {
        let accent = choose_accent(colors);
        format!(
            "{}{}",
            make_dark(colors, accent),
            make_light(colors, accent)
        )
    }

    #[test]
    fn contrast_table_matches_wcag() {
        let cases = [
            ((0, 0, 0), (255, 255, 255), 21.0),
            ((255, 255, 255), (0, 0, 0), 21.0),
            ((255, 255, 255), (255, 255, 255), 1.0),
            ((0, 0, 0), (0, 0, 0), 1.0),
            ((128, 128, 128), (255, 255, 255), 3.9494),
            ((128, 128, 128), (0, 0, 0), 5.3172),
            ((255, 166, 43), (0, 0, 0), 10.7414),
            ((81, 81, 81), (30, 30, 30), 2.1003),
        ];
        for (a, b, expected) in cases {
            assert!(
                (contrast_ratio(a, b) - expected).abs() < 0.001,
                "{a:?} vs {b:?}"
            );
            assert!(
                (contrast_ratio(b, a) - expected).abs() < 0.001,
                "ratio is symmetric"
            );
        }
    }

    #[test]
    fn clamp_raises_low_contrast_with_the_smallest_lightness_move() {
        let bg = (30, 30, 30);
        let fg = (81, 81, 81);
        assert!((contrast_ratio(fg, bg) - 2.1).abs() < 0.01);
        let clamped = clamp_for_contrast(fg, bg, 4.5);
        let ratio = contrast_ratio(clamped, bg);
        assert!(ratio >= 4.5, "clamped ratio {ratio:.2}");
        assert!(ratio < 4.6, "clamp overshot: {ratio:.2}");
        assert!(
            delta_e(clamped, fg) < 30.0,
            "deltaE {:.1}",
            delta_e(clamped, fg)
        );
        assert!(delta_e(clamped, fg) < delta_e((255, 255, 255), fg));
        let (_, s0, _) = rgb_to_hsl(fg);
        let (_, s1, _) = rgb_to_hsl(clamped);
        assert!((s1 - s0).abs() < 0.01, "gray stays gray");

        let bg = (20, 20, 30);
        let fg = (90, 70, 50);
        let clamped = clamp_for_contrast(fg, bg, 4.5);
        assert!(contrast_ratio(clamped, bg) >= 4.5);
        assert!(
            hue_delta(clamped, fg) < 5.0,
            "hue moved {:.1}",
            hue_delta(clamped, fg)
        );
        assert!(
            delta_e(clamped, fg) < 35.0,
            "deltaE {:.1}",
            delta_e(clamped, fg)
        );
    }

    #[test]
    fn clamp_is_a_noop_when_contrast_is_enough() {
        assert_eq!(
            clamp_for_contrast((255, 255, 255), (0, 0, 0), 4.5),
            (255, 255, 255)
        );
        assert_eq!(
            clamp_for_contrast((0, 0, 0), (255, 255, 255), 4.5),
            (0, 0, 0)
        );
    }

    #[test]
    fn monochrome_wallpaper_keeps_the_orange_fallback_and_clamps_it() {
        let colors = [((128, 128, 128), 1.0)];
        assert_eq!(choose_accent(&colors), (255, 166, 43));
        let palette = palette_for(&colors);
        assert_contrast_contract(&palette);
        for (name, values) in sections(&palette) {
            let accent = values["accent"];
            assert!(
                hue_delta(accent, (255, 166, 43)) < 5.0,
                "{name}: orange hue kept"
            );
        }
    }

    #[test]
    fn vivid_wallpapers_keep_the_accent_hue_after_clamping() {
        for color in [(30, 90, 220), (220, 40, 40), (30, 160, 90)] {
            let colors = [(color, 1.0)];
            let accent = choose_accent(&colors);
            assert!(sat(accent) >= 0.30, "{color:?} stays vivid");
            let palette = palette_for(&colors);
            assert_contrast_contract(&palette);
            for (name, values) in sections(&palette) {
                let clamped = values["accent"];
                let moved = hue_delta(clamped, accent);
                assert!(
                    moved < 15.0,
                    "{name}: accent hue moved {moved:.1} for {color:?}"
                );
            }
        }
    }

    #[test]
    fn dark_and_light_sections_meet_wcag_aa() {
        let wallpapers: [&[Swatch]; 4] = [
            &[((20, 30, 40), 1.0)],
            &[((250, 250, 250), 1.0)],
            &[((5, 5, 5), 1.0)],
            &[
                ((200, 40, 40), 0.5),
                ((30, 60, 180), 0.3),
                ((240, 220, 120), 0.2),
            ],
        ];
        for colors in wallpapers {
            assert_contrast_contract(&palette_for(colors));
        }
    }
}
