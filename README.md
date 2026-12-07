# `.pai` — Program Animated Icon Standard & Studio

> **Living, self-explanatory desktop icons designed for modern operating systems.**

[![Standard](https://img.shields.io/badge/.pai%20Standard-v1.0%20Draft-38bdf8?style=flat-square)](SPEC.md)
[![Built With](https://img.shields.io/badge/Built%20with-Rust-f97316?style=flat-square)](https://www.rust-lang.org/)
[![GUI](https://img.shields.io/badge/Studio%20GUI-egui%20%2F%20eframe-a855f7?style=flat-square)](crates/pai-studio)
[![License](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-22c55e?style=flat-square)](LICENSE-MIT)

---

<p align="center">
  <img src="https://github.com/micsax2-max/-.pai-Program-Animated-Icon-Standard-Studio/blob/main/PAI-File." alt="App Demo" width="687" />
</p>


## Why `.pai`?

Desktop icons have been static squares for over 40 years. Instead of a motionless badge, a **Program Animated Icon (`.pai`)** uses subtle, purposeful motion to show what an app actually does at a glance — a camera aperture and audio waveform for a video editor, a gliding Bézier stylus for a graphic editor, typing lines for a word processor, or interlocking cog wheels for system settings.

Legacy animated formats were never designed for desktop shells or docks:

| Feature | `.pai` v1.0 | Animated GIF | Static PNG / ICO / ICNS | Raw Video (MP4/WebM) |
|---|:---:|:---:|:---:|:---:|
| Full 32-bit RGBA + smooth alpha | **Yes** | No (256 colors, 1-bit alpha) | Yes | Limited |
| Instant static fallback without decoding animation | **Yes (embedded PNG)** | No | Yes | No |
| Declarative desktop power guardrails (`0 FPS` when hidden) | **Yes** | No | N/A | No |
| Interactive icon states (`idle`, `hover`, `active`) | **Yes (in one file)** | No | No | No |
| Strict safety caps (dimensions, frame count, bounds) | **Yes** | No | Partial | No |

---

## What's in This Repository

| Component | Path | Description |
|---|---|---|
| **Formal Specification** | [`SPEC.md`](SPEC.md) | Complete `.pai` v1.0 binary container layout, manifest schema, packing rules, and renderer guidelines. |
| **Manifest JSON Schema** | [`schema/pai.manifest.v1.schema.json`](schema/pai.manifest.v1.schema.json) | Machine-verifiable JSON Schema for `pai.manifest.v1`. |
| **Core Rust Library** | [`crates/pai-format`](crates/pai-format) | Binary encoder/decoder, fast-path static fallback reader (`PaiFile::read_preview`), crossfade loop packer, strict validator, and `PaiPlayer` runtime clock. |
| **Creator & Inspector CLI** | [`crates/pai-cli`](crates/pai-cli) | `pai` CLI to pack videos/GIFs/image sequences, inspect, validate, unpack, generate procedural demo icons, and export HTML5 dock previews. |
| **Native GUI Studio & Dock Viewer** | [`crates/pai-studio`](crates/pai-studio) | Native cross-platform `egui`/`eframe` desktop app with a live **Desktop Dock Viewer** (hover magnification, 0-FPS occlusion simulator, RAM/FPS telemetry) and **Creator Studio** (drag-and-drop import, trim, crossfade, multi-size preview, export). |
| **Reference Demo Icons** | [`examples/`](examples) | Five animated 256×256 `.pai` icons ready to run: **Video Studio**, **Graphic Editor**, **Word Processor**, **Photo Viewer**, and **Settings**. |

---

## Quick Start

### Prerequisites

- **Rust 1.85+** (`rustup` / `cargo`)
- **FFmpeg** *(optional — only needed when importing `.mp4`/`.mov`/`.webm` videos)*

### 1. Launch the Native GUI Studio & Desktop Dock Viewer

```bash
git clone https://github.com/<your-username>/pai.git
cd pai
cargo run --release --bin pai-studio
```

`pai-studio` opens directly into the **Desktop Dock Viewer** pre-loaded with all five animated `.pai` demo icons:

- **Hover** over any icon to test smooth magnification and automatic `idle` → `hover` state/FPS transitions.
- Toggle **Desktop Visible** off to simulate a fullscreen app covering the dock — icons with `pause_when_hidden: true` drop immediately to **0.0 FPS** with zero animation wakeups.
- Switch to the **Creator Studio** tab to drag-and-drop a video, GIF, or image folder, trim and crossfade-blend the loop, preview at `48px`–`256px`, and export your own `.pai` file.

### 2. Use the `pai` CLI

```bash
# Run the test suite
cargo test

# Pack a short video clip into a seamless 256x256 .pai icon
cargo run --release --bin pai -- pack clip.mp4 \
  -o my-app.pai \
  --name "My App" \
  --size 256 --fps 15 --duration 3.0 --crossfade 3 \
  --state idle:0..29:12 --state hover:0..41:20

# Generate any of the 5 built-in procedural demo icons
cargo run --release --bin pai -- demo-icon --style video-studio   -o examples/video-studio-demo.pai
cargo run --release --bin pai -- demo-icon --style graphic-editor -o examples/graphic-editor-demo.pai
cargo run --release --bin pai -- demo-icon --style word-processor -o examples/word-processor-demo.pai
cargo run --release --bin pai -- demo-icon --style photo-viewer   -o examples/photo-viewer-demo.pai
cargo run --release --bin pai -- demo-icon --style settings       -o examples/settings-demo.pai

# Inspect header flags, byte breakdown, and manifest
cargo run --release --bin pai -- inspect examples/settings-demo.pai

# Strictly validate a .pai file against v1.0 rules
cargo run --release --bin pai -- validate examples/settings-demo.pai

# Export a self-contained HTML5 Desktop Dock Test Harness
cargo run --release --bin pai -- preview examples/settings-demo.pai -o preview.html
```

---

## `.pai` v1.0 File Format Overview

Every `.pai` file is a single self-contained binary with a fixed **32-byte little-endian header**, a UTF-8 **JSON manifest**, an embedded **static fallback PNG**, and the **animation payload**:

```text
+-------------------------------------------------------------------+
| 0x00 (4B)  magic: "PAI\0" (50 41 49 00)                           |
| 0x04 (2B)  version_major (1)    | 0x06 (2B)  version_minor (0)    |
| 0x08 (4B)  flags (has_fallback | premultiplied_alpha | has_states)|
| 0x0C (8B)  manifest_len (u64 LE)                                  |
| 0x14 (8B)  fallback_len (u64 LE)                                  |
| 0x1C (4B)  payload_codec (1=WebP, 2=PNG Seq, 3=Raw RGBA8)         |
+-------------------------------------------------------------------+
| 0x20       manifest_json (UTF-8, pai.manifest.v1)                 |
+-------------------------------------------------------------------+
| ...        fallback_png  (standard PNG matching width x height)   |
+-------------------------------------------------------------------+
| ...        payload_data  (encoded animation frames)               |
+-------------------------------------------------------------------+
```

### Example Manifest (`pai.manifest.v1`)

```json
{
  "schema": "pai.manifest.v1",
  "name": "Video Studio",
  "author": "Creator",
  "width": 256,
  "height": 256,
  "fps": 18,
  "loop": {
    "mode": "loop",
    "crossfade_frames": 3
  },
  "playback": {
    "trigger": "always",
    "pause_when_hidden": true,
    "pause_when_unfocused": false,
    "max_dpr": 2.0
  },
  "states": {
    "idle": { "start_frame": 0, "end_frame": 35, "fps": 12 },
    "hover": { "start_frame": 0, "end_frame": 35, "fps": 24 }
  }
}
```

See [`SPEC.md`](SPEC.md) for the complete binary specification, safety bounds, and crossfade blending rules.

---

## Integrating `.pai` into a Desktop Shell, Dock, or File Manager

Desktop environments can load icons in two stages using `pai-format`:

```rust
use std::fs::File;
use pai_format::{HostContext, PaiFile, PaiPlayer};

// 1. Fast path for file managers & docks: read only the header + static fallback PNG
let preview = PaiFile::read_preview(File::open("examples/settings-demo.pai")?)?;
if let Some(png_bytes) = preview.fallback_png {
    // Render static icon immediately without decoding animation frames!
}

// 2. Full animated playback with automatic 0-FPS idle guardrails
let pai = PaiFile::open("examples/settings-demo.pai")?;
let frames = pai.decode_frames()?;
let mut player = PaiPlayer::new(pai.manifest, frames.len());

let ctx = HostContext {
    visible: true,   // Set false when occluded -> effective_fps() drops to 0.0
    focused: true,
    hovered: false,  // Set true on pointer hover -> switches to "hover" state
};
let frame_index = player.update(dt_secs, ctx);
let current_rgba = &frames[frame_index];
```

---

## Roadmap

- [x] Formal `.pai` v1.0 binary container & manifest specification
- [x] Core Rust library (`pai-format`) with strict validator & `PaiPlayer` engine
- [x] CLI creator, inspector, validator, unpacker, and HTML5 dock previewer (`pai`)
- [x] Native cross-platform `egui` Creator Studio & Desktop Dock Viewer (`pai-studio`)
- [x] Five reference animated `.pai` demo icons
- [ ] Native animated WebP encoder (`payload_codec = 1`) for 5–10× smaller file sizes
- [ ] C ABI / Python bindings (`libpai`) for GNOME, KDE Plasma, Wayland docks, and Windows/macOS extensions
- [ ] OS file-manager thumbnailer plugins (freedesktop.org, macOS QuickLook, Windows Shell)
- [ ] Layered vector/sprite payload codec (`v1.1`) for ultra-lightweight resolution-independent icons

---

## Contributing

Contributions, feedback on the v1.0 spec, new demo icons, and desktop shell integrations are very welcome! See [`CONTRIBUTING.md`](CONTRIBUTING.md) to get started.

## License

Dual-licensed under **MIT** ([`LICENSE-MIT`](LICENSE-MIT)) or **Apache-2.0**, at your option.
