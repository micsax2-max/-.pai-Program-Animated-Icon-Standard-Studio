use thiserror::Error;

#[derive(Debug, Error)]
pub enum PaiError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid magic bytes: expected PAI\\0 (50 41 49 00), found {0:02X?}")]
    InvalidMagic([u8; 4]),

    #[error("unsupported format version {major}.{minor} (supported: 1.x)")]
    UnsupportedVersion { major: u16, minor: u16 },

    #[error("reserved header flag bits are set: 0x{0:08X}")]
    ReservedFlagsSet(u32),

    #[error("header flag inconsistency: {0}")]
    FlagMismatch(String),

    #[error("unsupported payload codec id: {0}")]
    UnsupportedCodec(u32),

    #[error("file too small: expected at least {expected} bytes, got {actual}")]
    TruncatedFile { expected: u64, actual: u64 },

    #[error("manifest length invalid: {0} bytes (must be 1..=1048576)")]
    InvalidManifestLength(u64),

    #[error("section lengths overflow or exceed file size: manifest={manifest_len}, fallback={fallback_len}, file_size={file_size}")]
    SectionBoundsExceeded {
        manifest_len: u64,
        fallback_len: u64,
        file_size: u64,
    },

    #[error("empty animation payload")]
    EmptyPayload,

    #[error("invalid manifest UTF-8: {0}")]
    InvalidManifestUtf8(#[from] std::string::FromUtf8Error),

    #[error("invalid manifest JSON: {0}")]
    InvalidManifestJson(#[from] serde_json::Error),

    #[error("manifest validation error: {0}")]
    InvalidManifest(String),

    #[error("image decode/encode error: {0}")]
    Image(#[from] image::ImageError),

    #[error("fallback PNG dimensions ({actual_w}x{actual_h}) do not match manifest ({expected_w}x{expected_h})")]
    FallbackDimensionMismatch {
        actual_w: u32,
        actual_h: u32,
        expected_w: u32,
        expected_h: u32,
    },

    #[error("frame {index} dimensions ({actual_w}x{actual_h}) do not match manifest ({expected_w}x{expected_h})")]
    FrameDimensionMismatch {
        index: usize,
        actual_w: u32,
        actual_h: u32,
        expected_w: u32,
        expected_h: u32,
    },

    #[error("invalid frame count: {count} (allowed: 1..={max})")]
    InvalidFrameCount { count: usize, max: usize },

    #[error("malformed payload: {0}")]
    MalformedPayload(String),

    #[error("packer error: {0}")]
    Packer(String),
}

pub type Result<T> = std::result::Result<T, PaiError>;
