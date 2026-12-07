use std::io::Cursor;

use image::{ImageFormat, RgbaImage};

use crate::error::{PaiError, Result};
use crate::header::{MAX_FRAMES, PayloadCodec};

/// Encode RGBA8 frames into the binary payload format for the selected codec.
pub fn encode_payload(
    codec: PayloadCodec,
    frames: &[RgbaImage],
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    if frames.is_empty() || frames.len() > MAX_FRAMES {
        return Err(PaiError::InvalidFrameCount {
            count: frames.len(),
            max: MAX_FRAMES,
        });
    }

    for (idx, frame) in frames.iter().enumerate() {
        if frame.width() != width || frame.height() != height {
            return Err(PaiError::FrameDimensionMismatch {
                index: idx,
                actual_w: frame.width(),
                actual_h: frame.height(),
                expected_w: width,
                expected_h: height,
            });
        }
    }

    match codec {
        PayloadCodec::PngSequence => encode_png_sequence(frames),
        PayloadCodec::RawRgba8 => encode_raw_rgba8(frames, width, height),
        PayloadCodec::WebP => Err(PaiError::Packer(
            "animated WebP encoding requires passing pre-encoded WebP bytes via PaiFile::from_parts; use PngSequence or RawRgba8 when encoding from RGBA frames".into(),
        )),
    }
}

/// Decode a `.pai` payload into RGBA8 frames, enforcing dimensions and `MAX_FRAMES`.
pub fn decode_payload(
    codec: PayloadCodec,
    payload: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<RgbaImage>> {
    if payload.is_empty() {
        return Err(PaiError::EmptyPayload);
    }

    match codec {
        PayloadCodec::PngSequence => decode_png_sequence(payload, width, height),
        PayloadCodec::RawRgba8 => decode_raw_rgba8(payload, width, height),
        PayloadCodec::WebP => decode_webp_payload(payload, width, height),
    }
}

/// Quickly inspect frame count from a payload without decoding pixel data (for PngSequence and RawRgba8).
pub fn peek_frame_count(codec: PayloadCodec, payload: &[u8]) -> Result<Option<usize>> {
    match codec {
        PayloadCodec::PngSequence | PayloadCodec::RawRgba8 => {
            if payload.len() < 4 {
                return Err(PaiError::MalformedPayload(
                    "payload shorter than 4-byte frame_count header".into(),
                ));
            }
            let count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
            if count == 0 || count > MAX_FRAMES {
                return Err(PaiError::InvalidFrameCount {
                    count,
                    max: MAX_FRAMES,
                });
            }
            Ok(Some(count))
        }
        PayloadCodec::WebP => {
            validate_webp_magic(payload)?;
            Ok(None)
        }
    }
}

/// Encode a single RGBA image as PNG bytes.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Decode PNG bytes and verify dimensions match `(expected_w, expected_h)`.
pub fn decode_png_checked(
    bytes: &[u8],
    expected_w: u32,
    expected_h: u32,
    is_fallback: bool,
    frame_index: usize,
) -> Result<RgbaImage> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)?.into_rgba8();
    if img.width() != expected_w || img.height() != expected_h {
        return if is_fallback {
            Err(PaiError::FallbackDimensionMismatch {
                actual_w: img.width(),
                actual_h: img.height(),
                expected_w,
                expected_h,
            })
        } else {
            Err(PaiError::FrameDimensionMismatch {
                index: frame_index,
                actual_w: img.width(),
                actual_h: img.height(),
                expected_w,
                expected_h,
            })
        };
    }
    Ok(img)
}

fn encode_png_sequence(frames: &[RgbaImage]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&(frames.len() as u32).to_le_bytes());

    for frame in frames {
        let png = encode_png(frame)?;
        let len: u32 = png.len().try_into().map_err(|_| {
            PaiError::MalformedPayload("encoded PNG frame exceeds u32 length".into())
        })?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&png);
    }

    Ok(out)
}

fn decode_png_sequence(payload: &[u8], width: u32, height: u32) -> Result<Vec<RgbaImage>> {
    if payload.len() < 4 {
        return Err(PaiError::MalformedPayload(
            "PNG sequence payload shorter than 4 bytes".into(),
        ));
    }

    let count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
    if count == 0 || count > MAX_FRAMES {
        return Err(PaiError::InvalidFrameCount {
            count,
            max: MAX_FRAMES,
        });
    }

    let mut offset = 4usize;
    let mut frames = Vec::with_capacity(count);

    for idx in 0..count {
        if offset + 4 > payload.len() {
            return Err(PaiError::MalformedPayload(format!(
                "truncated frame length header at frame {idx}"
            )));
        }
        let len = u32::from_le_bytes(payload[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;

        let end = offset.checked_add(len).ok_or_else(|| {
            PaiError::MalformedPayload(format!("frame {idx} length overflow"))
        })?;
        if end > payload.len() {
            return Err(PaiError::MalformedPayload(format!(
                "truncated PNG frame {idx}: expected {len} bytes, only {} remaining",
                payload.len() - offset
            )));
        }

        let img = decode_png_checked(&payload[offset..end], width, height, false, idx)?;
        frames.push(img);
        offset = end;
    }

    if offset != payload.len() {
        return Err(PaiError::MalformedPayload(format!(
            "unexpected {} trailing bytes in PNG sequence payload",
            payload.len() - offset
        )));
    }

    Ok(frames)
}

fn encode_raw_rgba8(frames: &[RgbaImage], width: u32, height: u32) -> Result<Vec<u8>> {
    let frame_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| PaiError::MalformedPayload("frame byte size overflow".into()))?;
    let total = 4usize
        .checked_add(
            frame_bytes
                .checked_mul(frames.len())
                .ok_or_else(|| PaiError::MalformedPayload("total payload size overflow".into()))?,
        )
        .ok_or_else(|| PaiError::MalformedPayload("total payload size overflow".into()))?;

    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    for frame in frames {
        out.extend_from_slice(frame.as_raw());
    }
    Ok(out)
}

fn decode_raw_rgba8(payload: &[u8], width: u32, height: u32) -> Result<Vec<RgbaImage>> {
    if payload.len() < 4 {
        return Err(PaiError::MalformedPayload(
            "raw RGBA8 payload shorter than 4 bytes".into(),
        ));
    }

    let count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
    if count == 0 || count > MAX_FRAMES {
        return Err(PaiError::InvalidFrameCount {
            count,
            max: MAX_FRAMES,
        });
    }

    let frame_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| PaiError::MalformedPayload("frame byte size overflow".into()))?;
    let expected_len = 4usize
        .checked_add(
            frame_bytes
                .checked_mul(count)
                .ok_or_else(|| PaiError::MalformedPayload("raw RGBA8 size overflow".into()))?,
        )
        .ok_or_else(|| PaiError::MalformedPayload("raw RGBA8 size overflow".into()))?;

    if payload.len() != expected_len {
        return Err(PaiError::MalformedPayload(format!(
            "raw RGBA8 payload length mismatch: expected {expected_len} bytes for {count} frames of {width}x{height}, got {}",
            payload.len()
        )));
    }

    let mut frames = Vec::with_capacity(count);
    let mut offset = 4usize;
    for idx in 0..count {
        let slice = payload[offset..offset + frame_bytes].to_vec();
        let img = RgbaImage::from_raw(width, height, slice).ok_or_else(|| {
            PaiError::MalformedPayload(format!("failed to construct RGBA8 frame {idx}"))
        })?;
        frames.push(img);
        offset += frame_bytes;
    }

    Ok(frames)
}

fn validate_webp_magic(payload: &[u8]) -> Result<()> {
    if payload.len() < 12 || &payload[0..4] != b"RIFF" || &payload[8..12] != b"WEBP" {
        return Err(PaiError::MalformedPayload(
            "WebP payload missing RIFF....WEBP header".into(),
        ));
    }
    Ok(())
}

fn decode_webp_payload(payload: &[u8], width: u32, height: u32) -> Result<Vec<RgbaImage>> {
    validate_webp_magic(payload)?;
    use image::AnimationDecoder;
    use image::codecs::webp::WebPDecoder;

    let decoder = WebPDecoder::new(Cursor::new(payload))?;
    if decoder.has_animation() {
        let mut frames = Vec::new();
        for (idx, frame_res) in decoder.into_frames().enumerate() {
            if idx >= MAX_FRAMES {
                return Err(PaiError::InvalidFrameCount {
                    count: idx + 1,
                    max: MAX_FRAMES,
                });
            }
            let img = frame_res?.into_buffer();
            if img.width() != width || img.height() != height {
                return Err(PaiError::FrameDimensionMismatch {
                    index: idx,
                    actual_w: img.width(),
                    actual_h: img.height(),
                    expected_w: width,
                    expected_h: height,
                });
            }
            frames.push(img);
        }
        if frames.is_empty() {
            return Err(PaiError::InvalidFrameCount {
                count: 0,
                max: MAX_FRAMES,
            });
        }
        Ok(frames)
    } else {
        let img = image::load_from_memory_with_format(payload, ImageFormat::WebP)?.into_rgba8();
        if img.width() != width || img.height() != height {
            return Err(PaiError::FrameDimensionMismatch {
                index: 0,
                actual_w: img.width(),
                actual_h: img.height(),
                expected_w: width,
                expected_h: height,
            });
        }
        Ok(vec![img])
    }
}
