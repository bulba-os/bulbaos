use alloc::vec::Vec;

// Pure BMP24 helpers (no UEFI types) so they stay unit-testable on the host.
// ponytail: only uncompressed BI_RGB BMP24; any other BMP falls back to the orange band.
pub(crate) const MAX_PIXELS: usize = 3840 * 2160;

pub(crate) struct DecodedLogo {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) pixels: Vec<(u8, u8, u8)>,
}

fn u16le(data: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*data.get(off)?, *data.get(off + 1)?]))
}

fn u32le(data: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *data.get(off)?,
        *data.get(off + 1)?,
        *data.get(off + 2)?,
        *data.get(off + 3)?,
    ]))
}

pub(crate) fn decode_bmp24(data: &[u8]) -> Option<DecodedLogo> {
    if data.len() < 54 || &data[..2] != b"BM" {
        return None;
    }
    let data_offset = u32le(data, 10)? as usize;
    if u32le(data, 14)? < 40 {
        return None;
    }
    let width_i = i32::from_le_bytes(data[18..22].try_into().ok()?);
    let height_i = i32::from_le_bytes(data[22..26].try_into().ok()?);
    if width_i <= 0 || height_i == 0 {
        return None;
    }
    if u16le(data, 26)? != 1 || u16le(data, 28)? != 24 || u32le(data, 30)? != 0 {
        return None;
    }
    let width = width_i as usize;
    let height = height_i.unsigned_abs() as usize;
    let row_stride = width.checked_mul(3)?.div_ceil(4) * 4;
    let needed = data_offset.checked_add(row_stride.checked_mul(height)?)?;
    if needed > data.len() {
        return None;
    }
    let mut pixels = Vec::with_capacity(width.checked_mul(height)?);
    let top_down = height_i < 0;
    for y in 0..height {
        let src_y = if top_down { y } else { height - 1 - y };
        let row = data_offset + src_y * row_stride;
        for x in 0..width {
            let i = row + x * 3;
            pixels.push((data[i + 2], data[i + 1], data[i]));
        }
    }
    Some(DecodedLogo {
        width,
        height,
        pixels,
    })
}

pub(crate) fn fit_rect(
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> (usize, usize, usize, usize) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return (0, 0, 0, 0);
    }
    let (dest_w, dest_h) = if (dst_w as u128) * (src_h as u128) <= (dst_h as u128) * (src_w as u128)
    {
        (
            dst_w,
            ((src_h as u128 * dst_w as u128) / src_w as u128) as usize,
        )
    } else {
        (
            ((src_w as u128 * dst_h as u128) / src_h as u128) as usize,
            dst_h,
        )
    };
    let dest_w = dest_w.clamp(1, dst_w);
    let dest_h = dest_h.clamp(1, dst_h);
    // Over-cap destinations fall back to the orange band via the zero rect.
    match dest_w.checked_mul(dest_h) {
        Some(pixels) if pixels <= MAX_PIXELS => {}
        _ => return (0, 0, 0, 0),
    }
    ((dst_w - dest_w) / 2, (dst_h - dest_h) / 2, dest_w, dest_h)
}

pub(crate) fn scale_pixels(src: &DecodedLogo, dst_w: usize, dst_h: usize) -> Vec<(u8, u8, u8)> {
    if dst_w == 0 || dst_h == 0 || src.width == 0 || src.height == 0 {
        return Vec::new();
    }
    match dst_w.checked_mul(dst_h) {
        Some(pixels) if pixels <= MAX_PIXELS => {}
        _ => return Vec::new(),
    }
    let mut out = Vec::with_capacity(dst_w.checked_mul(dst_h).unwrap_or(0));
    for dy in 0..dst_h {
        let sy = (dy as u128 * src.height as u128 / dst_h as u128) as usize;
        for dx in 0..dst_w {
            let sx = (dx as u128 * src.width as u128 / dst_w as u128) as usize;
            out.push(src.pixels[sy * src.width + sx]);
        }
    }
    out
}
