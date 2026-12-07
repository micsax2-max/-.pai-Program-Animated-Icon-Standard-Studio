mod demo;
mod input;
mod preview;

use std::fs;
use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use pai_format::{
    AnimationState, HEADER_SIZE, LoopMode, Manifest, PackOptions, PaiFile, PayloadCodec,
    PlaybackTrigger, pack_frames,
};

use crate::input::{VideoImportOptions, load_input_frames};

#[derive(Parser)]
#[command(
    name = "pai",
    version,
    about = "Program Animated Icon (.pai) v1 standard creator, inspector, and validator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliLoopMode {
    Loop,
    PingPong,
    Once,
}

impl From<CliLoopMode> for LoopMode {
    fn from(v: CliLoopMode) -> Self {
        match v {
            CliLoopMode::Loop => LoopMode::Loop,
            CliLoopMode::PingPong => LoopMode::PingPong,
            CliLoopMode::Once => LoopMode::Once,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliTrigger {
    Always,
    Hover,
    Focus,
    HoverOrFocus,
}

impl From<CliTrigger> for PlaybackTrigger {
    fn from(v: CliTrigger) -> Self {
        match v {
            CliTrigger::Always => PlaybackTrigger::Always,
            CliTrigger::Hover => PlaybackTrigger::Hover,
            CliTrigger::Focus => PlaybackTrigger::Focus,
            CliTrigger::HoverOrFocus => PlaybackTrigger::HoverOrFocus,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliCodec {
    PngSeq,
    RawRgba,
}

impl From<CliCodec> for PayloadCodec {
    fn from(v: CliCodec) -> Self {
        match v {
            CliCodec::PngSeq => PayloadCodec::PngSequence,
            CliCodec::RawRgba => PayloadCodec::RawRgba8,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliDemoStyle {
    VideoStudio,
    GraphicEditor,
    WordProcessor,
    Settings,
    PhotoViewer,
}

#[derive(Subcommand)]
enum Commands {
    /// Pack a video (.mp4/.mov/.webm), animated .gif, or directory of images into a .pai icon
    Pack {
        /// Input video file, animated GIF, or directory of image frames
        input: PathBuf,
        /// Output .pai file path
        #[arg(short, long)]
        output: PathBuf,
        /// Display name stored in manifest.json
        #[arg(long)]
        name: Option<String>,
        /// Author stored in manifest.json
        #[arg(long)]
        author: Option<String>,
        /// Target square dimension in pixels (e.g. 128, 256)
        #[arg(long, default_value_t = 256)]
        size: u32,
        /// Target playback frame rate (1..=60)
        #[arg(long, default_value_t = 15.0)]
        fps: f32,
        /// Start timestamp in seconds when importing video
        #[arg(long)]
        start: Option<f32>,
        /// Clip duration in seconds when importing video
        #[arg(long)]
        duration: Option<f32>,
        /// Loop playback mode
        #[arg(long, value_enum, default_value_t = CliLoopMode::Loop)]
        loop_mode: CliLoopMode,
        /// Repeat count (0 = infinite)
        #[arg(long, default_value_t = 0)]
        repeat: u32,
        /// End-to-start crossfade frames for seamless loops
        #[arg(long, default_value_t = 3)]
        crossfade: u32,
        /// Playback trigger hint for desktop docks
        #[arg(long, value_enum, default_value_t = CliTrigger::Always)]
        trigger: CliTrigger,
        /// Pause when icon is unfocused
        #[arg(long, default_value_t = false)]
        pause_when_unfocused: bool,
        /// Maximum DPR scaling hint (1.0..=4.0)
        #[arg(long, default_value_t = 2.0)]
        max_dpr: f32,
        /// Payload codec
        #[arg(long, value_enum, default_value_t = CliCodec::PngSeq)]
        codec: CliCodec,
        /// Store pixels with premultiplied alpha
        #[arg(long, default_value_t = false)]
        premultiplied_alpha: bool,
        /// Omit fallback static PNG
        #[arg(long, default_value_t = false)]
        no_fallback: bool,
        /// Frame index to use for fallback static PNG
        #[arg(long, default_value_t = 0)]
        fallback_frame: usize,
        /// Named state range in format name:start..end[:fps], e.g. idle:0..29:12
        #[arg(long = "state")]
        states: Vec<String>,
    },

    /// Inspect header, flags, size breakdown, and manifest of a .pai file
    Inspect {
        /// Path to .pai file
        file: PathBuf,
    },

    /// Strictly validate a .pai file (header, bounds, manifest, fallback PNG, all frames)
    Validate {
        /// Path to .pai file
        file: PathBuf,
    },

    /// Unpack manifest.json, fallback.png, and decoded PNG frames into a directory
    Unpack {
        /// Path to .pai file
        file: PathBuf,
        /// Output directory
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Generate a procedural demo .pai icon (video-studio or graphic-editor)
    DemoIcon {
        /// Output .pai file path
        #[arg(short, long, default_value = "video-studio-demo.pai")]
        output: PathBuf,
        /// Visual style to generate
        #[arg(long, value_enum, default_value_t = CliDemoStyle::VideoStudio)]
        style: CliDemoStyle,
        /// Square icon size in pixels
        #[arg(long, default_value_t = 256)]
        size: u32,
        /// Number of frames
        #[arg(long, default_value_t = 36)]
        frames: usize,
        /// Target FPS
        #[arg(long, default_value_t = 18.0)]
        fps: f32,
    },

    /// Export a self-contained HTML5 Desktop Dock Test Harness for a .pai file
    Preview {
        /// Path to .pai file
        file: PathBuf,
        /// Output HTML file path
        #[arg(short, long, default_value = "preview.html")]
        output: PathBuf,
    },
}

fn parse_state_spec(spec: &str) -> std::result::Result<(String, AnimationState), String> {
    let parts: Vec<&str> = spec.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return Err(format!(
            "invalid --state '{spec}': expected format name:start..end[:fps]"
        ));
    }
    let name = parts[0].trim().to_string();
    let range_parts: Vec<&str> = parts[1].split("..").collect();
    if range_parts.len() != 2 {
        return Err(format!(
            "invalid range in --state '{spec}': expected start..end"
        ));
    }
    let start_frame: u32 = range_parts[0]
        .parse()
        .map_err(|_| format!("invalid start_frame in '{spec}'"))?;
    let end_frame: u32 = range_parts[1]
        .parse()
        .map_err(|_| format!("invalid end_frame in '{spec}'"))?;
    let fps = if parts.len() == 3 {
        Some(
            parts[2]
                .parse::<f32>()
                .map_err(|_| format!("invalid fps in '{spec}'"))?,
        )
    } else {
        None
    };

    Ok((
        name,
        AnimationState {
            start_frame,
            end_frame,
            fps,
        },
    ))
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Pack {
            input,
            output,
            name,
            author,
            size,
            fps,
            start,
            duration,
            loop_mode,
            repeat,
            crossfade,
            trigger,
            pause_when_unfocused,
            max_dpr,
            codec,
            premultiplied_alpha,
            no_fallback,
            fallback_frame,
            states,
        } => {
            let frames = load_input_frames(
                &input,
                &VideoImportOptions {
                    fps,
                    start_secs: start,
                    duration_secs: duration,
                },
            )?;

            let mut manifest = Manifest::new(size, size, fps);
            manifest.name = name;
            manifest.author = author;
            manifest.loop_config.mode = loop_mode.into();
            manifest.loop_config.repeat = repeat;
            manifest.loop_config.crossfade_frames = crossfade;
            manifest.playback.trigger = trigger.into();
            manifest.playback.pause_when_unfocused = pause_when_unfocused;
            manifest.playback.max_dpr = max_dpr;

            for spec in states {
                let (state_name, state) = parse_state_spec(&spec)?;
                manifest.states.insert(state_name, state);
            }

            let mut opts = PackOptions::new(manifest);
            opts.codec = codec.into();
            opts.premultiplied_alpha = premultiplied_alpha;
            opts.include_fallback = !no_fallback;
            opts.fallback_frame = fallback_frame;

            let input_count = frames.len();
            let pai = pack_frames(frames, opts)?;
            let out_bytes = pai.save(&output)?;
            let out_frames = pai.validate_full()?;

            println!(
                "Packed {} -> {} ({:.1} KB, {}x{}, {} frames from {} input frames, codec={})",
                input.display(),
                output.display(),
                out_bytes as f64 / 1024.0,
                pai.manifest.width,
                pai.manifest.height,
                out_frames,
                input_count,
                pai.header.payload_codec.name()
            );
        }

        Commands::Inspect { file } => {
            let bytes = fs::read(&file)?;
            let pai = PaiFile::from_bytes(&bytes)?;
            let frame_count = pai.validate_full()?;
            let h = pai.header;

            println!("PAI File: {}", file.display());
            println!("  Version:       {}.{}", h.version_major, h.version_minor);
            println!(
                "  Flags:         0x{:08X} (fallback={}, premul_alpha={}, states={})",
                h.flags.0,
                h.flags.has_fallback(),
                h.flags.premultiplied_alpha(),
                h.flags.has_states()
            );
            println!(
                "  Codec:         {} (id={})",
                h.payload_codec.name(),
                h.payload_codec as u32
            );
            println!(
                "  Canvas:        {}x{} px, {} frames @ {} FPS",
                pai.manifest.width, pai.manifest.height, frame_count, pai.manifest.fps
            );
            println!("  Size Breakdown:");
            println!("    Header:      {} B", HEADER_SIZE);
            println!("    Manifest:    {} B", h.manifest_len);
            println!("    Fallback:    {} B", h.fallback_len);
            println!("    Payload:     {} B", pai.payload_data.len());
            println!(
                "    Total:       {} B ({:.1} KB)",
                bytes.len(),
                bytes.len() as f64 / 1024.0
            );
            println!(
                "  Manifest JSON:\n{}",
                serde_json::to_string_pretty(&pai.manifest)?
            );
        }

        Commands::Validate { file } => {
            let pai = PaiFile::open(&file)?;
            let frames = pai.validate_full()?;
            println!(
                "VALID: {} (.pai v{}.{}, {}x{}, {} frames, codec={})",
                file.display(),
                pai.header.version_major,
                pai.header.version_minor,
                pai.manifest.width,
                pai.manifest.height,
                frames,
                pai.header.payload_codec.name()
            );
        }

        Commands::Unpack { file, output } => {
            let pai = PaiFile::open(&file)?;
            let frames = pai.decode_frames()?;
            fs::create_dir_all(&output)?;

            fs::write(
                output.join("manifest.json"),
                serde_json::to_string_pretty(&pai.manifest)?,
            )?;
            if let Some(ref fb) = pai.fallback_png {
                fs::write(output.join("fallback.png"), fb)?;
            }
            for (i, frame) in frames.iter().enumerate() {
                frame.save(output.join(format!("frame_{i:04}.png")))?;
            }
            println!(
                "Unpacked {} frames + manifest.json{} into {}",
                frames.len(),
                if pai.fallback_png.is_some() {
                    " + fallback.png"
                } else {
                    ""
                },
                output.display()
            );
        }

        Commands::DemoIcon {
            output,
            style,
            size,
            frames,
            fps,
        } => {
            let (rendered, icon_name) = match style {
                CliDemoStyle::VideoStudio => {
                    (demo::generate_demo_frames(size, frames), "Video Studio")
                }
                CliDemoStyle::GraphicEditor => (
                    demo::generate_graphic_editor_frames(size, frames),
                    "Graphic Editor",
                ),
                CliDemoStyle::WordProcessor => (
                    demo::generate_word_processor_frames(size, frames),
                    "Word Processor",
                ),
                CliDemoStyle::Settings => (demo::generate_settings_frames(size, frames), "Settings"),
                CliDemoStyle::PhotoViewer => (
                    demo::generate_photo_viewer_frames(size, frames),
                    "Photo Viewer",
                ),
            };
            let mut manifest = Manifest::new(size, size, fps);
            manifest.name = Some(icon_name.into());
            manifest.author = Some("PAI Reference Generator".into());
            manifest.states.insert(
                "idle".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: (frames as u32).saturating_sub(1),
                    fps: Some((fps * 0.65).max(1.0)),
                },
            );
            manifest.states.insert(
                "hover".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: (frames as u32).saturating_sub(1),
                    fps: Some((fps * 1.35).min(60.0)),
                },
            );

            let pai = pack_frames(rendered, PackOptions::new(manifest))?;
            let bytes = pai.save(&output)?;
            println!(
                "Generated demo icon {} ({:.1} KB, {}x{}, {} frames)",
                output.display(),
                bytes as f64 / 1024.0,
                size,
                size,
                frames
            );
        }

        Commands::Preview { file, output } => {
            let raw = fs::read(&file)?;
            let pai = PaiFile::from_bytes(&raw)?;
            pai.validate_full()?;
            let html = preview::render_preview_html(&pai, &raw);
            fs::write(&output, html)?;
            println!(
                "Wrote interactive desktop dock test harness to {}",
                output.display()
            );
        }
    }

    Ok(())
}
