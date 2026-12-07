use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

use crate::codec::{encode_payload, encode_png};
use crate::container::PaiFile;
use crate::error::{PaiError, Result};
use crate::header::{MAX_DIMENSION, MAX_FRAMES, PayloadCodec};
use crate::manifest::{LoopMode, Manifest};

/// Options controlling how raw input frames are normalized and packed into a `.pai` file.
#[derive(Debug, Clone)]
pub struct PackOptions {
    pub manifest: Manifest,
    pub codec: PayloadCodec,
    pub premultiplied_alpha: bool,
    pub include_fallback: bool,
    /// Which frame index (after crossfade blending) to embed as `fallback_png`.
    pub fallback_frame: usize,
    /// Center-crop non-square inputs to match target aspect ratio before resizing.
    pub center_crop: bool,
}

impl PackOptions {
    pub fn new(manifest: Manifest) -> Self {
        Self {
            manifest,
            codec: PayloadCodec::PngSequence,
            premultiplied_alpha: false,
            include_fallback: true,
            fallback_frame: 0,
            center_crop: true,
        }
    }
}

/// Pack a sequence of RGBA8 input frames into a spec-compliant `.pai` file.
///
/// Performs:
/// 1. Dimension validation & normalization (optional center-crop + Lanczos3 resize).
/// 2. Seamless end-to-start crossfade blending when `loop.mode == Loop` and `crossfade_frames > 0`.
/// 3. Optional straight-to-premultiplied alpha conversion.
/// 4. Static fallback PNG generation matching `(width, height)`.
/// 5. Deterministic `.pai` binary assembly.
pub fn pack_frames(input_frames: Vec<RgbaImage>, options: PackOptions) -> Result<PaiFile> {
    if input_frames.is_empty() {
        return Err(PaiError::InvalidFrameCount {
            count: 0,
            max: MAX_FRAMES,
        });
    }

    let w = options.manifest.width;
    let h = options.manifest.height;
    if w == 0 || w > MAX_DIMENSION || h == 0 || h > MAX_DIMENSION {
        return Err(PaiError::InvalidManifest(format!(
            "target dimensions {w}x{h} out of allowed range 1..={MAX_DIMENSION}"
        )));
    }

    // 1. Resize / crop frames to exact manifest dimensions.
    let mut frames: Vec<RgbaImage> = input_frames
        .into_iter()
        .map(|img| normalize_frame(&img, w, h, options.center_crop))
        .collect();

    // 2. Apply crossfade loop blending if requested.
    let cf = options.manifest.loop_config.crossfade_frames as usize;
    if cf > 0 && options.manifest.loop_config.mode == LoopMode::Loop {
        frames = apply_loop_crossfade(frames, cf)?;
    }

    if frames.is_empty() || frames.len() > MAX_FRAMES {
        return Err(PaiError::InvalidFrameCount {
            count: frames.len(),
            max: MAX_FRAMES,
        });
    }

    // 3. Optional premultiplied alpha conversion.
    if options.premultiplied_alpha {
        for frame in &mut frames {
            premultiply_alpha_in_place(frame);
        }
    }

    // 4. Generate fallback static PNG.
    let fallback_png = if options.include_fallback {
        let idx = options.fallback_frame.min(frames.len() - 1);
        Some(encode_png(&frames[idx])?)
    } else {
        None
    };

    // 5. Encode payload and assemble container.
    let payload_data = encode_payload(options.codec, &frames, w, h)?;

    PaiFile::from_parts(
        options.manifest,
        fallback_png,
        options.codec,
        payload_data,
        options.premultiplied_alpha,
    )
}

/// Center-crop (if enabled) and Lanczos3-resize a frame to `(target_w, target_h)`.
pub fn normalize_frame(
    img: &RgbaImage,
    target_w: u32,
    target_h: u32,
    center_crop: bool,
) -> RgbaImage {
    if img.width() == target_w && img.height() == target_h {
        return img.clone();
    }

    if !center_crop {
        return imageops::resize(img, target_w, target_h, FilterType::Lanczos3);
    }

    let src_w = img.width() as f64;
    let src_h = img.height() as f64;
    let target_aspect = target_w as f64 / target_h as f64;
    let src_aspect = src_w / src_h;

    let (crop_x, crop_y, crop_w, crop_h) = if (src_aspect - target_aspect).abs() < 1e-4 {
        (0, 0, img.width(), img.height())
    } else if src_aspect > target_aspect {
        let new_w = (src_h * target_aspect).round().max(1.0) as u32;
        let x = (img.width().saturating_sub(new_w)) / 2;
        (x, 0, new_w.min(img.width()), img.height())
    } else {
        let new_h = (src_w / target_aspect).round().max(1.0) as u32;
        let y = (img.height().saturating_sub(new_h)) / 2;
        (0, y, img.width(), new_h.min(img.height()))
    };

    let cropped = imageops::crop_imm(img, crop_x, crop_y, crop_w, crop_h).to_image();
    imageops::resize(&cropped, target_w, target_h, FilterType::Lanczos3)
}

/// Blend the trailing `k` frames into the opening `k` frames so the animation loops seamlessly.
///
/// Requires `frames.len() >= 2 * k + 1`. Output length is `frames.len() - k`.
pub fn apply_loop_crossfade(mut frames: Vec<RgbaImage>, k: usize) -> Result<Vec<RgbaImage>> {
    if k == 0 {
        return Ok(frames);
    }
    let min_needed = 2 * k + 1;
    if frames.len() < min_needed {
        return Err(PaiError::Packer(format!(
            "crossfade_frames={k} requires at least {min_needed} input frames, got {}",
            frames.len()
        )));
    }

    let n = frames.len();
    let tail_start = n - k;

    for i in 0..k {
        // Weight `t` progresses smoothly from tail -> head across the k overlap frames.
        let t = (i + 1) as f32 / (k + 1) as f32;
        let head = &frames[i];
        let tail = &frames[tail_start + i];
        let blended = blend_rgba(tail, head, t);
        frames[i] = blended;
    }

    frames.truncate(tail_start);
    Ok(frames)
}

/// Linearly interpolate two equal-sized RGBA8 images: `a * (1 - t) + b * t`.
fn blend_rgba(a: &RgbaImage, b: &RgbaImage, t: f32) -> RgbaImage {
    let inv = 1.0 - t;
    let mut out = RgbaImage::new(a.width(), a.height());
    for (p_out, (p_a, p_b)) in out.pixels_mut().zip(a.pixels().zip(b.pixels())) {
        let r = (p_a[0] as f32 * inv + p_b[0] as f32 * t).round().clamp(0.0, 255.0) as u8;
        let g = (p_a[1] as f32 * inv + p_b[1] as f32 * t).round().clamp(0.0, 255.0) as u8;
        let bl = (p_a[2] as f32 * inv + p_b[2] as f32 * t).round().clamp(0.0, 255.0) as u8;
        let al = (p_a[3] as f32 * inv + p_b[3] as f32 * t).round().clamp(0.0, 255.0) as u8;
        *p_out = Rgba([r, g, bl, al]);
    }
    out
}

/// Convert straight RGBA8 pixels to premultiplied RGBA8 in-place.
pub fn premultiply_alpha_in_place(img: &mut RgbaImage) {
    for p in img.pixels_mut() {
        let a = p[3] as u16;
        p[0] = ((p[0] as u16 * a + 127) / 255) as u8;
        p[1] = ((p[1] as u16 * a + 127) / 255) as u8;
        p[2] = ((p[2] as u16 * a + 127) / 255) as u8;
    }
}
