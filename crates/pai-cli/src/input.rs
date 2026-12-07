use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbaImage};
use pai_format::{MAX_FRAMES, PaiError, Result};

pub struct VideoImportOptions {
    pub fps: f32,
    pub start_secs: Option<f32>,
    pub duration_secs: Option<f32>,
}

/// Load RGBA8 frames from a directory of images, an animated GIF, or a video file (via ffmpeg).
pub fn load_input_frames(input: &Path, video_opts: &VideoImportOptions) -> Result<Vec<RgbaImage>> {
    if input.is_dir() {
        return load_image_sequence_dir(input);
    }

    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "gif" => load_gif_frames(input),
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => load_video_frames(input, video_opts),
        "png" | "jpg" | "jpeg" | "webp" => {
            let img = image::open(input)?.into_rgba8();
            Ok(vec![img])
        }
        other => Err(PaiError::Packer(format!(
            "unsupported input format '.{other}'; provide a directory of images, a .gif, or a video (.mp4/.mov/.webm)"
        ))),
    }
}

fn load_image_sequence_dir(dir: &Path) -> Result<Vec<RgbaImage>> {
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
            "no supported image files found in {}",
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
    for path in files {
        frames.push(image::open(&path)?.into_rgba8());
    }
    Ok(frames)
}

fn load_gif_frames(path: &Path) -> Result<Vec<RgbaImage>> {
    let file = File::open(path)?;
    let decoder = GifDecoder::new(BufReader::new(file))?;
    let mut frames = Vec::new();
    for (idx, frame_res) in decoder.into_frames().enumerate() {
        if idx >= MAX_FRAMES {
            break;
        }
        frames.push(frame_res?.into_buffer());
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

fn load_video_frames(path: &Path, opts: &VideoImportOptions) -> Result<Vec<RgbaImage>> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        PaiError::Packer(
            "ffmpeg is required to import video files (.mp4/.mov/.webm), but was not found in PATH or /opt/homebrew/bin/ffmpeg".into(),
        )
    })?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp_dir = std::env::temp_dir().join(format!("pai_extract_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&temp_dir)?;

    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner").arg("-loglevel").arg("error");

    if let Some(start) = opts.start_secs {
        cmd.arg("-ss").arg(format!("{start:.3}"));
    }
    cmd.arg("-i").arg(path);
    if let Some(dur) = opts.duration_secs {
        cmd.arg("-t").arg(format!("{dur:.3}"));
    }

    let out_pattern = temp_dir.join("frame_%04d.png");
    cmd.arg("-vf")
        .arg(format!("fps={:.3}", opts.fps))
        .arg("-frames:v")
        .arg(MAX_FRAMES.to_string())
        .arg(&out_pattern);

    let output = cmd.output()?;
    if !output.status.success() {
        let _ = fs::remove_dir_all(&temp_dir);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(PaiError::Packer(format!("ffmpeg failed: {}", stderr.trim())));
    }

    let result = load_image_sequence_dir(&temp_dir);
    let _ = fs::remove_dir_all(&temp_dir);
    result
}
