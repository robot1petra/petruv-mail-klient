//! Decode hostile compressed data only inside the restricted process. The
//! parent independently checks the raw frame and emits a fresh metadata-free PNG.
#![forbid(unsafe_code)]
use std::{io::Cursor, sync::Arc};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
pub(crate) const MAX_BYTES: usize = 5 * 1024 * 1024;
pub(crate) const TOTAL: usize = 64 * 1024 * 1024;
pub(crate) const RAW_LIMIT: usize = 48_000_009;
pub(crate) const PNG: u8 = 2;
pub(crate) const JPEG: u8 = 3;

#[derive(Clone)]
pub struct Picture {
    pub data: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    pub cost: usize,
}
fn cost(w: u32, h: u32, remaining: usize) -> Option<usize> {
    let pixels = w.checked_mul(h)? as usize;
    (w > 0 && h > 0 && w <= 16384 && h <= 16384 && pixels <= 12_000_000 && pixels * 4 <= remaining)
        .then_some(pixels * 4)
}

fn encode(w: u32, h: u32, color: png::ColorType, pixels: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut enc = png::Encoder::new(&mut output, w, h);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fastest);
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(pixels).ok()?;
    writer.finish().ok()?;
    Some(output)
}
pub(crate) fn checked(frame: &[u8], remaining: usize) -> Option<Picture> {
    let w = u32::from_le_bytes(frame.get(..4)?.try_into().ok()?);
    let h = u32::from_le_bytes(frame.get(4..8)?.try_into().ok()?);
    let cost = cost(w, h, remaining)?;
    let channels = *frame.get(8)?;
    let color = match channels {
        1 => png::ColorType::Grayscale,
        2 => png::ColorType::GrayscaleAlpha,
        3 => png::ColorType::Rgb,
        4 => png::ColorType::Rgba,
        _ => return None,
    };
    if frame.len() != 9 + cost / 4 * usize::from(channels) {
        return None;
    }
    Some(Picture {
        width: w,
        height: h,
        cost,
        data: encode(w, h, color, &frame[9..])?.into(),
    })
}
fn buffer(w: u32, h: u32, n: usize, remaining: usize) -> Option<Vec<u8>> {
    let size = cost(w, h, remaining)?;
    if n == 0 || n > size || !n.is_multiple_of(size / 4) {
        return None;
    }
    let mut out = vec![0; 9 + n];
    out[..4].copy_from_slice(&w.to_le_bytes());
    out[4..8].copy_from_slice(&h.to_le_bytes());
    out[8] = (n / (size / 4)) as u8;
    Some(out)
}
pub(crate) fn decode(kind: u8, input: &[u8], remaining: usize) -> Option<Vec<u8>> {
    if input.is_empty() || input.len() > MAX_BYTES {
        return None;
    }
    match kind {
        PNG => {
            let mut decoder = png::Decoder::new_with_limits(
                Cursor::new(input),
                png::Limits {
                    bytes: 32 * 1024 * 1024,
                },
            );
            decoder.set_ignore_text_chunk(true);
            decoder.set_ignore_iccp_chunk(true);
            decoder.set_transformations(png::Transformations::normalize_to_color8());
            let mut reader = decoder.read_info().ok()?;
            let info = reader.info();
            if info.animation_control.is_some() || info.frame_control.is_some() {
                return None;
            }
            let (w, h) = (info.width, info.height);
            let mut out = buffer(w, h, reader.output_buffer_size()?, remaining)?;
            let frame = reader.next_frame(&mut out[9..]).ok()?;
            if frame.width != w
                || frame.height != h
                || frame.bit_depth != png::BitDepth::Eight
                || frame.buffer_size() != out.len() - 9
                || frame.color_type == png::ColorType::Indexed
            {
                return None;
            }
            reader.finish().ok()?;
            Some(out)
        }
        JPEG => {
            let opts = DecoderOptions::default()
                .set_max_width(16384)
                .set_max_height(16384)
                .set_strict_mode(true)
                .jpeg_set_max_metadata_size(1024 * 1024)
                .jpeg_set_max_scans(64)
                .set_use_unsafe(false)
                .jpeg_set_out_colorspace(ColorSpace::RGB);
            let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(input), opts);
            decoder.decode_headers().ok()?;
            let (w, h) = decoder.output_dimensions()?;
            let mut out = buffer(
                w.try_into().ok()?,
                h.try_into().ok()?,
                decoder.output_buffer_size()?,
                remaining,
            )?;
            if out[8] != 3 {
                return None;
            }
            decoder.decode_into(&mut out[9..]).ok()?;
            Some(out)
        }
        _ => None,
    }
}
pub(crate) fn sample() -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0_i32..48 {
        for x in 0_i32..144 {
            let c = if x < 48 && (x - 24_i32).pow(2) + (y - 24_i32).pow(2) < 225 {
                [255, 209, 111]
            } else if (58..124).contains(&x) && ((12..18).contains(&y) || (27..33).contains(&y)) {
                [240, 252, 255]
            } else {
                [14, 96, 125]
            };
            pixels.extend(c);
        }
    }
    encode(144, 48, png::ColorType::Rgb, &pixels).unwrap_or_default()
}

// Small synthetic 4 x 3 JPEG shared by the decoder tests and the Windows probe.
pub(crate) fn jpeg_sample() -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode("/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsNDhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wAARCAADAAQDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD8qqKKKAP/2Q==").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn png_jpeg_and_independent_frame_validation() {
        let jpg = jpeg_sample();
        for (kind, input, w, h) in [(PNG, sample(), 144, 48), (JPEG, jpg, 4, 3)] {
            let frame = decode(kind, &input, TOTAL).unwrap();
            let picture = checked(&frame, TOTAL).unwrap();
            assert_eq!((picture.width, picture.height), (w, h));
            assert_eq!(picture.cost, (w * h * 4) as usize);
            assert!(picture.data.starts_with(b"\x89PNG"));
            assert!(checked(&frame, picture.cost - 1).is_none());
            assert!(checked(&frame[1..], TOTAL).is_none());
            assert!(checked(&frame[..frame.len() - 1], TOTAL).is_none());
            assert!(decode(kind, &input, picture.cost - 1).is_none());
            assert!(decode(kind, &input[..8], TOTAL).is_none());
        }
    }
    #[test]
    fn reject_other_formats_and_bad_dimensions() {
        assert_eq!(cost(4000, 3000, TOTAL), Some(48_000_000));
        assert!(cost(4001, 3000, TOTAL).is_none());
        assert!(cost(u32::MAX, 2, TOTAL).is_none());
        assert!(decode(PNG, b"<svg/>", TOTAL).is_none());
        assert!(decode(JPEG, &sample(), TOTAL).is_none());
        assert!(decode(PNG, &vec![0; MAX_BYTES + 1], TOTAL).is_none());
        assert!(checked(&[0; 9], TOTAL).is_none());
    }
}
