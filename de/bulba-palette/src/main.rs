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
    let muted = mix(fg, bg, 0.58);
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
    let fg = (17, 17, 17);
    let muted = mix(fg, bg, 0.55);
    let accent = if luma(accent) < 34.0 {
        lighten(accent, 0.25)
    } else {
        accent
    };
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
}
