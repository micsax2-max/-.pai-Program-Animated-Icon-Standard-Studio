pub mod codec;
pub mod container;
pub mod error;
pub mod header;
pub mod manifest;
pub mod packer;
pub mod player;

pub use container::{PaiFile, PaiPreview};
pub use error::{PaiError, Result};
pub use header::{
    HEADER_SIZE, HeaderFlags, MAGIC, MAX_DIMENSION, MAX_FRAMES, MAX_MANIFEST_LEN, PaiHeader,
    PayloadCodec, VERSION_MAJOR, VERSION_MINOR,
};
pub use manifest::{
    AnimationState, LoopConfig, LoopMode, MANIFEST_SCHEMA_V1, Manifest, PlaybackConfig,
    PlaybackTrigger,
};
pub use packer::{PackOptions, apply_loop_crossfade, normalize_frame, pack_frames};
pub use player::{HostContext, PaiPlayer};

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{Rgba, RgbaImage};

    use super::*;

    fn make_solid_frames(count: usize, w: u32, h: u32) -> Vec<RgbaImage> {
        (0..count)
            .map(|i| {
                let v = ((i * 255) / count.max(1)) as u8;
                RgbaImage::from_pixel(w, h, Rgba([v, 128, 255 - v, 255]))
            })
            .collect()
    }

    #[test]
    fn roundtrip_png_sequence_and_fast_preview() {
        let mut manifest = Manifest::new(64, 64, 15.0);
        manifest.name = Some("Video Studio".into());
        manifest.author = Some("Creator".into());
        manifest.loop_config.crossfade_frames = 2;
        manifest.states.insert(
            "idle".into(),
            AnimationState {
                start_frame: 0,
                end_frame: 5,
                fps: Some(12.0),
            },
        );
        manifest.states.insert(
            "hover".into(),
            AnimationState {
                start_frame: 0,
                end_frame: 7,
                fps: Some(20.0),
            },
        );

        let frames = make_solid_frames(10, 64, 64);
        let pai = pack_frames(frames, PackOptions::new(manifest)).unwrap();
        let bytes = pai.to_bytes().unwrap();

        // Verify exact 32-byte header magic and flags
        assert_eq!(&bytes[0..4], b"PAI\0");
        assert_eq!(u16::from_le_bytes(bytes[4..6].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bytes[6..8].try_into().unwrap()), 0);
        let flags = HeaderFlags(u32::from_le_bytes(bytes[8..12].try_into().unwrap()));
        assert!(flags.has_fallback());
        assert!(!flags.premultiplied_alpha());
        assert!(flags.has_states());

        // Fast-path preview
        let preview = PaiFile::read_preview(Cursor::new(&bytes)).unwrap();
        assert_eq!(preview.manifest.name.as_deref(), Some("Video Studio"));
        assert!(preview.fallback_png.is_some());

        // Full decode
        let parsed = PaiFile::from_bytes(&bytes).unwrap();
        let decoded = parsed.decode_frames().unwrap();
        // 10 input frames - 2 crossfade tail frames = 8 output frames
        assert_eq!(decoded.len(), 8);
        assert_eq!(decoded[0].dimensions(), (64, 64));
    }

    #[test]
    fn roundtrip_raw_rgba8_and_premultiplied_alpha() {
        let manifest = Manifest::new(32, 32, 20.0);
        let mut opts = PackOptions::new(manifest);
        opts.codec = PayloadCodec::RawRgba8;
        opts.premultiplied_alpha = true;

        let frames = vec![
            RgbaImage::from_pixel(32, 32, Rgba([200, 100, 50, 128])),
            RgbaImage::from_pixel(32, 32, Rgba([100, 200, 50, 255])),
        ];
        let pai = pack_frames(frames, opts).unwrap();
        let bytes = pai.to_bytes().unwrap();
        let parsed = PaiFile::from_bytes(&bytes).unwrap();
        assert!(parsed.header.flags.premultiplied_alpha());
        let decoded = parsed.decode_frames().unwrap();
        assert_eq!(decoded.len(), 2);
        // 200 * 128 / 255 ~= 100
        assert!((decoded[0].get_pixel(0, 0)[0] as i32 - 100).abs() <= 1);
    }

    #[test]
    fn rejects_truncated_and_bad_magic_files() {
        assert!(matches!(
            PaiFile::from_bytes(b"short"),
            Err(PaiError::TruncatedFile { .. })
        ));

        let mut bad = [0u8; 40];
        bad[0..4].copy_from_slice(b"GIF8");
        assert!(matches!(
            PaiFile::from_bytes(&bad),
            Err(PaiError::InvalidMagic(_))
        ));
    }

    #[test]
    fn player_respects_pause_when_hidden_and_states() {
        let mut manifest = Manifest::new(64, 64, 10.0);
        manifest.playback.pause_when_hidden = true;
        manifest.states.insert(
            "idle".into(),
            AnimationState {
                start_frame: 0,
                end_frame: 3,
                fps: Some(10.0),
            },
        );
        manifest.states.insert(
            "hover".into(),
            AnimationState {
                start_frame: 4,
                end_frame: 7,
                fps: Some(20.0),
            },
        );

        let mut player = PaiPlayer::new(manifest, 8);
        assert_eq!(player.active_state(), Some("idle"));

        // Hidden -> 0 FPS, frame does not advance
        let hidden = HostContext {
            visible: false,
            focused: true,
            hovered: false,
        };
        assert_eq!(player.effective_fps(hidden), 0.0);
        assert_eq!(player.update(1.0, hidden), 0);

        // Visible + hovered -> switches to "hover" state at 20 FPS
        let hovered = HostContext {
            visible: true,
            focused: true,
            hovered: true,
        };
        assert_eq!(player.update(0.10, hovered), 6);
        assert_eq!(player.active_state(), Some("hover"));
        assert_eq!(player.effective_fps(hovered), 20.0);
    }
}
