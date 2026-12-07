# Program Animated Icon (`.pai`) Specification — v1.0

**Status:** Draft Standard v1.0  
**File Extension:** `.pai`  
**MIME Type (proposed):** `image/vnd.pai`  
**Magic Bytes:** `50 41 49 00` (`PAI\0`)

---

## 1. Overview

The **Program Animated Icon (`.pai`)** format is a compact, self-contained binary container designed for modern desktop shells, docks, application launchers, and file managers. Unlike legacy animated GIFs—which are limited to 256-color palettes and 1-bit transparency—`.pai` preserves full 32-bit RGBA color with smooth alpha gradients, embeds an instant-render static PNG fallback, and carries declarative playback metadata so desktop environments can animate icons with minimal CPU and memory overhead.

### Design Goals

1. **Instant static rendering:** A file manager or dock can read the fixed 32-byte header and extract the embedded `fallback_png` without decoding the animation payload.
2. **Low idle overhead:** Declarative playback hints (`trigger`, `pause_when_hidden`, `pause_when_unfocused`, `max_dpr`) let hosts drop occluded or unfocused icons to 0 FPS.
3. **Interactive states:** A single `.pai` file can define named frame ranges (e.g., `idle`, `hover`, `active`) with independent target frame rates.
4. **Strict safety bounds:** Explicit section lengths and hard limits on dimensions and frame counts prevent memory exhaustion from malformed or untrusted files.

---

## 2. Binary Container Layout (`.pai` v1)

A `.pai` file consists of four sequential sections. All multi-byte integers are **little-endian**.

| Offset | Size | Field / Section | Type | Description |
|---|---|---|---|---|
| `0x00` | 4 bytes | `magic` | `[u8; 4]` | ASCII `PAI\0` (`50 41 49 00`). |
| `0x04` | 2 bytes | `version_major` | `u16 LE` | Major format version (`1`). |
| `0x06` | 2 bytes | `version_minor` | `u16 LE` | Minor format version (`0`). |
| `0x08` | 4 bytes | `flags` | `u32 LE` | Bitfield (see §2.1). |
| `0x0C` | 8 bytes | `manifest_len` | `u64 LE` | Byte length of `manifest_json`. Must be `> 0`. |
| `0x14` | 8 bytes | `fallback_len` | `u64 LE` | Byte length of `fallback_png` (`0` if absent). |
| `0x1C` | 4 bytes | `payload_codec` | `u32 LE` | Payload encoding identifier (see §2.2). |
| `0x20` | `manifest_len` | `manifest_json` | UTF-8 | JSON object conforming to `pai.manifest.v1`. |
| `0x20 + manifest_len` | `fallback_len` | `fallback_png` | PNG | Standard PNG (`IHDR..IEND`) matching `(width, height)`. |
| Remaining bytes | `payload_len` | `payload_data` | Codec | Encoded animation frames (`file_size - 32 - manifest_len - fallback_len`). |

### 2.1 Header Flags (`flags`)

| Bit | Mask | Name | Meaning |
|---|---|---|---|
| 0 | `0x0000_0001` | `HAS_FALLBACK` | Must be `1` if and only if `fallback_len > 0`. |
| 1 | `0x0000_0002` | `PREMULTIPLIED_ALPHA` | `1` if decoded RGBA pixels are premultiplied; `0` for straight alpha. |
| 2 | `0x0000_0004` | `HAS_STATES` | `1` if `manifest_json` contains a non-empty `states` map. |
| 3..31 | `0xFFFF_FFF8` | Reserved | MUST be `0` in v1.0. Decoders MUST reject non-zero reserved bits in strict mode. |

### 2.2 Payload Codecs (`payload_codec`)

| Code | Name | Payload Layout |
|---|---|---|
| `1` | `WebP` | Standard animated WebP container (`RIFF....WEBP`). |
| `2` | `PngSequence` | `[frame_count: u32 LE]` followed by `frame_count` records of `[byte_len: u32 LE][png_bytes: byte_len]`. Each PNG MUST be a valid PNG with dimensions `(manifest.width, manifest.height)`. |
| `3` | `RawRgba8` | `[frame_count: u32 LE]` followed by `frame_count * width * height * 4` tightly packed RGBA8 bytes (row-major, top-to-bottom). |

All trailing bytes in `payload_data` beyond the declared frame records MUST be absent (exact length match).

---

## 3. Manifest Metadata Schema (`pai.manifest.v1`)

The `manifest_json` section MUST be valid UTF-8 JSON encoding an object with the following fields:

```json
{
  "schema": "pai.manifest.v1",
  "name": "Video Studio",
  "author": "Creator",
  "width": 256,
  "height": 256,
  "fps": 15,
  "loop": {
    "mode": "loop",
    "repeat": 0,
    "crossfade_frames": 3
  },
  "playback": {
    "trigger": "always",
    "pause_when_hidden": true,
    "pause_when_unfocused": false,
    "max_dpr": 2.0
  },
  "states": {
    "idle": { "start_frame": 0, "end_frame": 29, "fps": 12 },
    "hover": { "start_frame": 0, "end_frame": 44, "fps": 20 }
  }
}
```

### 3.1 Field Reference

- **`schema`** (`string`, required): MUST equal `"pai.manifest.v1"`.
- **`name`** (`string`, optional): Human-readable icon or application title.
- **`author`** (`string`, optional): Creator or organization name.
- **`width`**, **`height`** (`integer`, required): Canonical pixel dimensions. Valid range: `1..=1024` (recommended square `32..=512`, e.g., `128` or `256`).
- **`fps`** (`number`, required): Nominal frame rate in frames per second. Valid range: `1.0..=60.0` (recommended `12..=24`).
- **`loop`** (`object`, required):
  - **`mode`** (`string`, required): `"loop"`, `"ping-pong"`, or `"once"`.
  - **`repeat`** (`integer`, optional, default `0`): `0` = infinite, `N > 0` = finite playbacks.
  - **`crossfade_frames`** (`integer`, optional, default `0`): Number of end-to-start crossfade frames applied during packing.
- **`playback`** (`object`, optional):
  - **`trigger`** (`string`, optional, default `"always"`): `"always"`, `"hover"`, `"focus"`, or `"hover-or-focus"`.
  - **`pause_when_hidden`** (`boolean`, optional, default `true`): Pause frame advancement when off-screen or occluded.
  - **`pause_when_unfocused`** (`boolean`, optional, default `false`): Pause when the host window/dock is unfocused.
  - **`max_dpr`** (`number`, optional, default `2.0`): Maximum device pixel ratio (`1.0..=4.0`).
- **`states`** (`object`, optional): Map of state name (e.g. `"idle"`, `"hover"`, `"active"`) to:
  - **`start_frame`** (`integer`, required): 0-based inclusive start frame index.
  - **`end_frame`** (`integer`, required): 0-based inclusive end frame index (`>= start_frame`).
  - **`fps`** (`number`, optional): Override FPS for this state (`1.0..=60.0`).

---

## 4. Packing Rules & Validation

Conformant packers and validators MUST enforce:

1. **Bounds & Overflow Protection:**
   - File size MUST be `>= 32` bytes.
   - `manifest_len > 0` and `manifest_len <= 1_048_576` (1 MiB).
   - `manifest_len + fallback_len <= file_size - 32` (using checked arithmetic).
   - `payload_len > 0`.
2. **Dimension & Frame Caps:**
   - `1 <= width <= 1024` and `1 <= height <= 1024`.
   - Total decoded frame count MUST be `1 <= frame_count <= 600`.
3. **Fallback Consistency:**
   - If `HAS_FALLBACK` is set, `fallback_len > 0` and `fallback_png` MUST decode as a valid PNG whose dimensions equal `(width, height)`.
   - If `HAS_FALLBACK` is clear, `fallback_len` MUST be `0`.
4. **State Consistency:**
   - `HAS_STATES` MUST match whether `manifest.states` is non-empty.
   - Every state's `end_frame` MUST be `< frame_count` (when frame count is known).
5. **Crossfade Loop Blending:**
   - When packing with `crossfade_frames = k > 0` and `loop.mode == "loop"`, the packer requires at least `2 * k + 1` input frames. The final `k` frames are linearly blended into the opening `k` frames (`alpha = (i + 1) / (k + 1)`), and the trailing `k` frames are dropped so the loop wraps seamlessly.
6. **Deterministic Serialization:**
   - Keys are serialized in canonical order (`states` sorted lexicographically), and optional default blocks are omitted when empty/default.

---

## 5. Desktop Renderer Performance Guidelines

1. **Header-first loading:** Read the 32-byte header and `manifest_json` first. Render `fallback_png` immediately while asynchronously decoding `payload_data` only if the icon is visible and triggered.
2. **Zero-FPS idle:** When `pause_when_hidden` is true and the icon is occluded or off-screen, suspend its animation timer completely (0 wakeups/sec).
3. **Shared frame clock:** Docks displaying multiple `.pai` icons should align ticks to a shared compositor timer rather than spawning per-icon threads.
4. **Bounded memory:** Cache decoded frames only for visible icons; evict decoded RGBA buffers when an icon is hidden for more than a few seconds, retaining only the lightweight `fallback_png`.
