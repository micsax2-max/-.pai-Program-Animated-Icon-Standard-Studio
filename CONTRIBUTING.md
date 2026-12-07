# Contributing to `.pai` (Program Animated Icon)

Thank you for helping push animated desktop icons forward!

## Ways to Contribute

1. **Specification Feedback:** Open an issue or PR proposing clarifications or extensions to [`SPEC.md`](SPEC.md) and [`schema/pai.manifest.v1.schema.json`](schema/pai.manifest.v1.schema.json).
2. **Codecs & Compression:** Help add native animated WebP encoding (`payload_codec = 1`) or future layered vector/sprite codecs.
3. **Desktop OS & Dock Integrations:** Build plugins or proof-of-concept renderers for GNOME Shell, KDE Plasma, COSMIC, Hyprland/Waybar, macOS QuickLook, or Windows Explorer.
4. **Language Bindings:** Implement `.pai` v1 decoders in C, Python, Go, Swift, or TypeScript using [`SPEC.md`](SPEC.md) and validate them against the reference icons in `examples/`.
5. **Demo Icons:** Contribute new procedural or hand-crafted `.pai` icons that demonstrate clear, tasteful desktop motion.

## Development Workflow

```bash
# Run all unit tests
cargo test

# Check formatting & lints
cargo fmt --check
cargo clippy --all-targets

# Build release binaries (CLI + GUI Studio)
cargo build --release
```

## Design Principles

- **Zero-FPS when idle/occluded:** Never waste battery or CPU when an icon is off-screen or covered by a fullscreen app.
- **Fallback-first:** Every `.pai` file should embed a crisp static PNG matching `(width, height)` so older tools and file managers degrade gracefully.
- **Safety by default:** Always enforce strict bounds checks on untrusted binary inputs before allocating frame buffers.
