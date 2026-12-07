use crate::error::{PaiError, Result};

/// Fixed 32-byte binary header size for `.pai` v1.
pub const HEADER_SIZE: usize = 32;

/// ASCII `PAI\0` (`50 41 49 00`).
pub const MAGIC: [u8; 4] = *b"PAI\0";

pub const VERSION_MAJOR: u16 = 1;
pub const VERSION_MINOR: u16 = 0;

/// Maximum allowed manifest JSON size (1 MiB).
pub const MAX_MANIFEST_LEN: u64 = 1_048_576;

/// Maximum allowed frame count per `.pai` v1 spec.
pub const MAX_FRAMES: usize = 600;

/// Maximum allowed width or height in pixels per `.pai` v1 spec.
pub const MAX_DIMENSION: u32 = 1024;

/// Header flag bits (u32 little-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeaderFlags(pub u32);

impl HeaderFlags {
    pub const HAS_FALLBACK: u32 = 1 << 0;
    pub const PREMULTIPLIED_ALPHA: u32 = 1 << 1;
    pub const HAS_STATES: u32 = 1 << 2;
    pub const KNOWN_MASK: u32 = Self::HAS_FALLBACK | Self::PREMULTIPLIED_ALPHA | Self::HAS_STATES;

    pub fn new(has_fallback: bool, premultiplied_alpha: bool, has_states: bool) -> Self {
        let mut bits = 0u32;
        if has_fallback {
            bits |= Self::HAS_FALLBACK;
        }
        if premultiplied_alpha {
            bits |= Self::PREMULTIPLIED_ALPHA;
        }
        if has_states {
            bits |= Self::HAS_STATES;
        }
        Self(bits)
    }

    pub fn has_fallback(self) -> bool {
        (self.0 & Self::HAS_FALLBACK) != 0
    }

    pub fn premultiplied_alpha(self) -> bool {
        (self.0 & Self::PREMULTIPLIED_ALPHA) != 0
    }

    pub fn has_states(self) -> bool {
        (self.0 & Self::HAS_STATES) != 0
    }

    pub fn reserved_bits(self) -> u32 {
        self.0 & !Self::KNOWN_MASK
    }
}

/// Payload encoding identifier stored at offset `0x1C`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PayloadCodec {
    /// Animated WebP container bytes (`RIFF....WEBP`).
    WebP = 1,
    /// Length-prefixed PNG frame sequence.
    PngSequence = 2,
    /// Frame-count prefixed raw RGBA8 frames.
    RawRgba8 = 3,
}

impl PayloadCodec {
    pub fn from_u32(value: u32) -> Result<Self> {
        match value {
            1 => Ok(Self::WebP),
            2 => Ok(Self::PngSequence),
            3 => Ok(Self::RawRgba8),
            other => Err(PaiError::UnsupportedCodec(other)),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::WebP => "webp",
            Self::PngSequence => "png-sequence",
            Self::RawRgba8 => "raw-rgba8",
        }
    }
}

/// Fixed 32-byte `.pai` v1 binary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaiHeader {
    pub version_major: u16,
    pub version_minor: u16,
    pub flags: HeaderFlags,
    pub manifest_len: u64,
    pub fallback_len: u64,
    pub payload_codec: PayloadCodec,
}

impl PaiHeader {
    /// Serialize into the exact 32-byte little-endian layout.
    pub fn to_bytes(&self) -> [u8; HEADER_SIZE] {
        let mut buf = [0u8; HEADER_SIZE];
        buf[0x00..0x04].copy_from_slice(&MAGIC);
        buf[0x04..0x06].copy_from_slice(&self.version_major.to_le_bytes());
        buf[0x06..0x08].copy_from_slice(&self.version_minor.to_le_bytes());
        buf[0x08..0x0C].copy_from_slice(&self.flags.0.to_le_bytes());
        buf[0x0C..0x14].copy_from_slice(&self.manifest_len.to_le_bytes());
        buf[0x14..0x1C].copy_from_slice(&self.fallback_len.to_le_bytes());
        buf[0x1C..0x20].copy_from_slice(&(self.payload_codec as u32).to_le_bytes());
        buf
    }

    /// Parse and validate a 32-byte header.
    pub fn from_bytes(buf: &[u8; HEADER_SIZE]) -> Result<Self> {
        let magic: [u8; 4] = buf[0x00..0x04].try_into().unwrap();
        if magic != MAGIC {
            return Err(PaiError::InvalidMagic(magic));
        }

        let version_major = u16::from_le_bytes(buf[0x04..0x06].try_into().unwrap());
        let version_minor = u16::from_le_bytes(buf[0x06..0x08].try_into().unwrap());
        if version_major != VERSION_MAJOR {
            return Err(PaiError::UnsupportedVersion {
                major: version_major,
                minor: version_minor,
            });
        }

        let flags = HeaderFlags(u32::from_le_bytes(buf[0x08..0x0C].try_into().unwrap()));
        if flags.reserved_bits() != 0 {
            return Err(PaiError::ReservedFlagsSet(flags.reserved_bits()));
        }

        let manifest_len = u64::from_le_bytes(buf[0x0C..0x14].try_into().unwrap());
        if manifest_len == 0 || manifest_len > MAX_MANIFEST_LEN {
            return Err(PaiError::InvalidManifestLength(manifest_len));
        }

        let fallback_len = u64::from_le_bytes(buf[0x14..0x1C].try_into().unwrap());
        if flags.has_fallback() && fallback_len == 0 {
            return Err(PaiError::FlagMismatch(
                "HAS_FALLBACK flag is set but fallback_len is 0".into(),
            ));
        }
        if !flags.has_fallback() && fallback_len > 0 {
            return Err(PaiError::FlagMismatch(
                "HAS_FALLBACK flag is clear but fallback_len > 0".into(),
            ));
        }

        let codec_id = u32::from_le_bytes(buf[0x1C..0x20].try_into().unwrap());
        let payload_codec = PayloadCodec::from_u32(codec_id)?;

        Ok(Self {
            version_major,
            version_minor,
            flags,
            manifest_len,
            fallback_len,
            payload_codec,
        })
    }
}
