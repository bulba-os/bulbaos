extern crate alloc;

include!("../src/decoder.rs");

fn bmp24(width: i32, height: i32, rows_top_down: &[(u8, u8, u8)]) -> Vec<u8> {
    let w = width.unsigned_abs() as usize;
    let h = height.unsigned_abs() as usize;
    let stride = (w * 3).div_ceil(4) * 4;
    let mut data = vec![0u8; 54 + stride * h];
    for row in 0..h {
        for slot in &mut data[(54 + row * stride + w * 3)..(54 + (row + 1) * stride)] {
            *slot = 0xEE;
        }
    }
    data[..2].copy_from_slice(b"BM");
    data[10..14].copy_from_slice(&54u32.to_le_bytes());
    data[14..18].copy_from_slice(&40u32.to_le_bytes());
    data[18..22].copy_from_slice(&width.to_le_bytes());
    data[22..26].copy_from_slice(&height.to_le_bytes());
    data[26..28].copy_from_slice(&1u16.to_le_bytes());
    data[28..30].copy_from_slice(&24u16.to_le_bytes());
    let top_down = height < 0;
    for (index, &(r, g, b)) in rows_top_down.iter().enumerate() {
        let y = index / w;
        let x = index % w;
        let src_y = if top_down { y } else { h - 1 - y };
        let i = 54 + src_y * stride + x * 3;
        data[i] = b;
        data[i + 1] = g;
        data[i + 2] = r;
    }
    data
}

fn set_u16(data: &mut [u8], off: usize, value: u16) {
    data[off..off + 2].copy_from_slice(&value.to_le_bytes());
}

fn set_u32(data: &mut [u8], off: usize, value: u32) {
    data[off..off + 4].copy_from_slice(&value.to_le_bytes());
}

fn set_i32(data: &mut [u8], off: usize, value: i32) {
    data[off..off + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn decode_bottom_up_bmp24_honours_row_padding() {
    let data = bmp24(
        2,
        2,
        &[(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
    );
    let logo = decode_bmp24(&data).unwrap();
    assert_eq!((logo.width, logo.height), (2, 2));
    assert_eq!(
        logo.pixels,
        vec![(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
    );
}

#[test]
fn decode_top_down_bmp24() {
    let data = bmp24(
        2,
        -2,
        &[(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
    );
    let logo = decode_bmp24(&data).unwrap();
    assert_eq!((logo.width, logo.height), (2, 2));
    assert_eq!(
        logo.pixels,
        vec![(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)]
    );
}

#[test]
fn decode_rejects_short_input_and_bad_magic() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    assert!(decode_bmp24(&[]).is_none());
    assert!(decode_bmp24(&good[..1]).is_none());
    assert!(decode_bmp24(&good[..53]).is_none());
    let mut bad = good.clone();
    bad[0] = b'X';
    assert!(decode_bmp24(&bad).is_none());
    let mut bad = good.clone();
    bad[1] = b'X';
    assert!(decode_bmp24(&bad).is_none());
}

#[test]
fn decode_rejects_header_smaller_than_40() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for header_size in [0u32, 12, 39] {
        let mut bad = good.clone();
        set_u32(&mut bad, 14, header_size);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_planes_not_one() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for planes in [0u16, 2] {
        let mut bad = good.clone();
        set_u16(&mut bad, 26, planes);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_bpp_not_24() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for bpp in [0u16, 8, 32] {
        let mut bad = good.clone();
        set_u16(&mut bad, 28, bpp);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_compression_not_bi_rgb() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for compression in [1u32, 3] {
        let mut bad = good.clone();
        set_u32(&mut bad, 30, compression);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_non_positive_width() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for width in [0i32, -1, i32::MIN] {
        let mut bad = good.clone();
        set_i32(&mut bad, 18, width);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_zero_int_min_and_huge_height() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    for height in [0i32, i32::MIN, i32::MAX] {
        let mut bad = good.clone();
        set_i32(&mut bad, 22, height);
        assert!(decode_bmp24(&bad).is_none());
    }
}

#[test]
fn decode_rejects_huge_width() {
    let good = bmp24(1, 1, &[(1, 2, 3)]);
    let mut bad = good.clone();
    set_i32(&mut bad, 18, i32::MAX);
    assert!(decode_bmp24(&bad).is_none());
}

#[test]
fn decode_rejects_offset_beyond_input_and_truncated_rows() {
    let good = bmp24(
        2,
        2,
        &[(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
    );
    for offset in [u32::MAX, 10_000, 55] {
        let mut bad = good.clone();
        set_u32(&mut bad, 10, offset);
        assert!(decode_bmp24(&bad).is_none());
    }
    assert!(decode_bmp24(&good[..good.len() - 1]).is_none());
    assert!(decode_bmp24(&good[..good.len() / 2]).is_none());
}

#[test]
fn fit_rect_preserves_aspect_and_centres() {
    assert_eq!(fit_rect(1280, 660, 1920, 1080), (0, 45, 1920, 990));
    assert_eq!(fit_rect(1280, 660, 800, 600), (0, 94, 800, 412));
    assert_eq!(fit_rect(1280, 660, 1280, 660), (0, 0, 1280, 660));
    assert_eq!(fit_rect(1280, 660, 0, 600), (0, 0, 0, 0));
}

#[test]
fn fit_rect_rejects_destination_over_pixel_cap() {
    assert_eq!(fit_rect(3840, 2160, 3840, 2160), (0, 0, 3840, 2160));
    assert_eq!(fit_rect(3840, 2160, 7680, 4320), (0, 0, 0, 0));
    assert_eq!(fit_rect(1280, 660, 8000, 8000), (0, 0, 0, 0));
}

#[test]
fn scale_pixels_nearest_neighbour_up_and_down() {
    let src = DecodedLogo {
        width: 2,
        height: 2,
        pixels: vec![(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
    };
    let up = scale_pixels(&src, 4, 4);
    assert_eq!(up[0], (255, 0, 0));
    assert_eq!(up[3], (0, 255, 0));
    assert_eq!(up[12], (0, 0, 255));
    assert_eq!(up[15], (255, 255, 255));
    let down = scale_pixels(&src, 1, 1);
    assert_eq!(down, vec![(255, 0, 0)]);
}

#[test]
fn scale_pixels_rejects_destination_over_pixel_cap() {
    let src = DecodedLogo {
        width: 2,
        height: 2,
        pixels: vec![(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)],
    };
    assert!(scale_pixels(&src, 3841, 2160).is_empty());
    assert!(scale_pixels(&src, 7680, 4320).is_empty());
    assert_eq!(scale_pixels(&src, 3840, 2160).len(), 3840 * 2160);
}

#[test]
fn real_asset_decodes_1280x660() {
    let data = include_bytes!("../../../assets/boot-splash.bmp");
    let logo = decode_bmp24(data).unwrap();
    assert_eq!((logo.width, logo.height), (1280, 660));
    assert_eq!(logo.pixels.len(), 1280 * 660);
    assert_eq!(logo.pixels[0], (0, 0, 0));
}
