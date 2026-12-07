use std::f32::consts::TAU;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, Rgba, RgbaImage};
use pai_format::{MAX_FRAMES, PaiError, Result};

pub struct VideoImportOptions {
    pub fps: f32,
    pub start_secs: f32,
    pub duration_secs: f32,
}

/// Load RGBA8 frames from a `.pai` file, directory of images, animated GIF, or video (via ffmpeg).
pub fn load_frames_from_path(
    path: &Path,
    video_opts: &VideoImportOptions,
) -> Result<(Vec<RgbaImage>, bool)> {
    if path.is_dir() {
        return Ok((load_image_dir(path)?, false));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "pai" => {
            let pai = pai_format::PaiFile::open(path)?;
            Ok((pai.decode_frames()?, false))
        }
        "gif" => Ok((load_gif(path)?, false)),
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => {
            Ok((load_video(path, video_opts)?, true))
        }
        "png" | "jpg" | "jpeg" | "webp" => Ok((vec![image::open(path)?.into_rgba8()], false)),
        other => Err(PaiError::Packer(format!(
            "unsupported file type '.{other}'; use .mp4/.mov/.webm, .gif, .pai, or an image folder"
        ))),
    }
}

fn load_image_dir(dir: &Path) -> Result<Vec<RgbaImage>> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .as_deref(),
                    Some("png" | "jpg" | "jpeg" | "webp")
                )
        })
        .collect();

    files.sort();
    if files.is_empty() {
        return Err(PaiError::Packer(format!(
            "no PNG/JPEG/WebP images found in {}",
            dir.display()
        )));
    }
    if files.len() > MAX_FRAMES {
        return Err(PaiError::InvalidFrameCount {
            count: files.len(),
            max: MAX_FRAMES,
        });
    }

    let mut frames = Vec::with_capacity(files.len());
    for f in files {
        frames.push(image::open(&f)?.into_rgba8());
    }
    Ok(frames)
}

fn load_gif(path: &Path) -> Result<Vec<RgbaImage>> {
    let file = File::open(path)?;
    let decoder = GifDecoder::new(BufReader::new(file))?;
    let mut frames = Vec::new();
    for (idx, res) in decoder.into_frames().enumerate() {
        if idx >= MAX_FRAMES {
            break;
        }
        frames.push(res?.into_buffer());
    }
    if frames.is_empty() {
        return Err(PaiError::Packer("GIF contained zero frames".into()));
    }
    Ok(frames)
}

fn find_ffmpeg() -> Option<PathBuf> {
    for candidate in ["ffmpeg", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
        if Command::new(candidate)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(PathBuf::from(candidate));
        }
    }
    None
}

fn load_video(path: &Path, opts: &VideoImportOptions) -> Result<Vec<RgbaImage>> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        PaiError::Packer(
            "ffmpeg is required to import video files, but was not found in PATH or /opt/homebrew/bin/ffmpeg".into(),
        )
    })?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir =
        std::env::temp_dir().join(format!("pai_studio_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&temp_dir)?;

    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner").arg("-loglevel").arg("error");
    if opts.start_secs > 0.0 {
        cmd.arg("-ss").arg(format!("{:.3}", opts.start_secs));
    }
    cmd.arg("-i").arg(path);
    if opts.duration_secs > 0.0 {
        cmd.arg("-t").arg(format!("{:.3}", opts.duration_secs));
    }

    let out_pattern = temp_dir.join("frame_%04d.png");
    cmd.arg("-vf")
        .arg(format!("fps={:.3}", opts.fps.clamp(1.0, 60.0)))
        .arg("-frames:v")
        .arg(MAX_FRAMES.to_string())
        .arg(&out_pattern);

    let output = cmd.output()?;
    if !output.status.success() {
        let _ = fs::remove_dir_all(&temp_dir);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(PaiError::Packer(format!("ffmpeg failed: {}", stderr.trim())));
    }

    let res = load_image_dir(&temp_dir);
    let _ = fs::remove_dir_all(&temp_dir);
    res
}

/// Generate a procedural glass "Video Studio" animated icon (aperture + audio waveform + scrub bar).
pub fn generate_demo_frames(size: u32, frame_count: usize) -> Vec<RgbaImage> {
    let mut frames = Vec::with_capacity(frame_count);
    let s = size as f32;

    for f in 0..frame_count {
        let phase = (f as f32) / (frame_count as f32);
        let mut img = RgbaImage::new(size, size);

        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 + 0.5) / s;
                let ny = (y as f32 + 0.5) / s;

                let sx = (nx - 0.5) * 2.0;
                let sy = (ny - 0.5) * 2.0;
                let dist = (sx.abs().powf(4.2) + sy.abs().powf(4.2)).powf(1.0 / 4.2);

                if dist > 0.96 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    continue;
                }

                let edge_alpha = ((0.96 - dist) / 0.03).clamp(0.0, 1.0);
                let mut r = 14.0 + (1.0 - ny) * 24.0 + nx * 12.0;
                let mut g = 18.0 + (1.0 - ny) * 28.0 + (1.0 - nx) * 14.0;
                let mut b = 34.0 + (1.0 - ny) * 44.0 + nx * 24.0;
                let mut a = 228.0 * edge_alpha;

                if dist > 0.87 {
                    let rim = ((dist - 0.87) / 0.08).clamp(0.0, 1.0);
                    let top_light = (1.0 - ny).clamp(0.0, 1.0) * 0.7 + 0.3;
                    r += rim * 125.0 * top_light;
                    g += rim * 155.0 * top_light;
                    b += rim * 210.0 * top_light;
                    a = (a + rim * 25.0).min(255.0);
                }

                // Rotating aperture
                let dx = nx - 0.5;
                let dy = ny - 0.38;
                let rad = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx) - phase * TAU;

                let ring_d = (rad - 0.21).abs();
                if ring_d < 0.025 {
                    let intensity = (1.0 - ring_d / 0.025).powf(1.5);
                    r += intensity * 90.0;
                    g += intensity * 195.0;
                    b += intensity * 255.0;
                }
                if rad > 0.075 && rad < 0.195 {
                    let sector = (ang.rem_euclid(TAU) / (TAU / 6.0)).fract();
                    let blade_edge = (sector - 0.5).abs();
                    let blade = if blade_edge > 0.42 { 1.0 } else { 0.25 };
                    let glow = (1.0 - ((rad - 0.13).abs() / 0.07)).clamp(0.0, 1.0);
                    r += blade * glow * 130.0;
                    g += blade * glow * 170.0;
                    b += blade * glow * 255.0;
                }
                let pulse = 0.055 + 0.012 * (phase * TAU).sin();
                if rad < pulse {
                    let core = 1.0 - (rad / pulse);
                    r += core * 140.0;
                    g += core * 230.0;
                    b += core * 255.0;
                }

                // Glowing audio waveform
                if nx > 0.14 && nx < 0.86 {
                    let wave_env = ((nx - 0.14) / 0.72 * std::f32::consts::PI).sin();
                    let w1 = ((nx * 18.0 - phase * TAU * 2.0).sin()) * 0.045;
                    let w2 = ((nx * 31.0 + phase * TAU).cos()) * 0.022;
                    let wave_y = 0.69 + (w1 + w2) * wave_env;
                    let dy_wave = (ny - wave_y).abs();
                    if dy_wave < 0.045 {
                        let glow = (1.0 - dy_wave / 0.045).powf(2.2);
                        r += glow * (60.0 + nx * 180.0);
                        g += glow * (220.0 - nx * 80.0);
                        b += glow * 255.0;
                    }
                }

                // Timeline scrub bar
                if nx > 0.16 && nx < 0.84 && (ny - 0.83).abs() < 0.016 {
                    r += 45.0;
                    g += 60.0;
                    b += 95.0;
                }
                let scrub_x = 0.18 + 0.64 * (0.5 - 0.5 * (phase * TAU).cos());
                if (nx - scrub_x).abs() < 0.022 && (ny - 0.83).abs() < 0.042 {
                    let hd = 1.0 - ((nx - scrub_x).abs() / 0.022);
                    r += hd * 255.0;
                    g += hd * 120.0;
                    b += hd * 180.0;
                }

                img.put_pixel(
                    x,
                    y,
                    Rgba([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                        a.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }
        frames.push(img);
    }

    frames
}
