use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use image::RgbaImage;

use crate::codec::{decode_payload, decode_png_checked, peek_frame_count};
use crate::error::{PaiError, Result};
use crate::header::{HEADER_SIZE, HeaderFlags, PaiHeader, PayloadCodec, VERSION_MAJOR, VERSION_MINOR};
use crate::manifest::Manifest;

/// Fast-path preview parsed from the beginning of a `.pai` file without reading or decoding animation frames.
/// Ideal for desktop file managers and docks that want to render `fallback_png` immediately.
#[derive(Debug, Clone)]
pub struct PaiPreview {
    pub header: PaiHeader,
    pub manifest: Manifest,
    pub fallback_png: Option<Vec<u8>>,
}

/// Complete in-memory representation of a `.pai` v1 container.
#[derive(Debug, Clone)]
pub struct PaiFile {
    pub header: PaiHeader,
    pub manifest: Manifest,
    pub fallback_png: Option<Vec<u8>>,
    pub payload_data: Vec<u8>,
}

impl PaiFile {
    /// Construct a validated `.pai` container from its logical parts.
    pub fn from_parts(
        manifest: Manifest,
        fallback_png: Option<Vec<u8>>,
        payload_codec: PayloadCodec,
        payload_data: Vec<u8>,
        premultiplied_alpha: bool,
    ) -> Result<Self> {
        if payload_data.is_empty() {
            return Err(PaiError::EmptyPayload);
        }

        let frame_count = peek_frame_count(payload_codec, &payload_data)?;
        manifest.validate(frame_count)?;

        if let Some(ref png) = fallback_png {
            decode_png_checked(png, manifest.width, manifest.height, true, 0)?;
        }

        let manifest_bytes = manifest.to_deterministic_json()?;
        let fallback_len = fallback_png.as_ref().map_or(0, |b| b.len() as u64);
        let flags = HeaderFlags::new(
            fallback_png.is_some(),
            premultiplied_alpha,
            !manifest.states.is_empty(),
        );

        let header = PaiHeader {
            version_major: VERSION_MAJOR,
            version_minor: VERSION_MINOR,
            flags,
            manifest_len: manifest_bytes.len() as u64,
            fallback_len,
            payload_codec,
        };

        Ok(Self {
            header,
            manifest,
            fallback_png,
            payload_data,
        })
    }

    /// Fast-path read: reads only the 32-byte header, JSON manifest, and optional fallback PNG.
    /// Does NOT read or decode the animation payload.
    pub fn read_preview<R: Read>(mut reader: R) -> Result<PaiPreview> {
        let mut header_buf = [0u8; HEADER_SIZE];
        reader.read_exact(&mut header_buf)?;
        let header = PaiHeader::from_bytes(&header_buf)?;

        let mut manifest_buf = vec![0u8; header.manifest_len as usize];
        reader.read_exact(&mut manifest_buf)?;
        let manifest_str = String::from_utf8(manifest_buf)?;
        let manifest: Manifest = serde_json::from_str(&manifest_str)?;
        manifest.validate(None)?;

        if header.flags.has_states() != !manifest.states.is_empty() {
            return Err(PaiError::FlagMismatch(
                "HAS_STATES header flag does not match manifest.states".into(),
            ));
        }

        let fallback_png = if header.fallback_len > 0 {
            let mut buf = vec![0u8; header.fallback_len as usize];
            reader.read_exact(&mut buf)?;
            decode_png_checked(&buf, manifest.width, manifest.height, true, 0)?;
            Some(buf)
        } else {
            None
        };

        Ok(PaiPreview {
            header,
            manifest,
            fallback_png,
        })
    }

    /// Parse a full `.pai` file from an in-memory byte slice with strict bounds checks.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let file_size = bytes.len() as u64;
        if file_size < HEADER_SIZE as u64 {
            return Err(PaiError::TruncatedFile {
                expected: HEADER_SIZE as u64,
                actual: file_size,
            });
        }

        let header_buf: [u8; HEADER_SIZE] = bytes[0..HEADER_SIZE].try_into().unwrap();
        let header = PaiHeader::from_bytes(&header_buf)?;

        let sections_end = (HEADER_SIZE as u64)
            .checked_add(header.manifest_len)
            .and_then(|v| v.checked_add(header.fallback_len))
            .ok_or(PaiError::SectionBoundsExceeded {
                manifest_len: header.manifest_len,
                fallback_len: header.fallback_len,
                file_size,
            })?;

        if sections_end > file_size {
            return Err(PaiError::SectionBoundsExceeded {
                manifest_len: header.manifest_len,
                fallback_len: header.fallback_len,
                file_size,
            });
        }

        let manifest_start = HEADER_SIZE;
        let manifest_end = manifest_start + header.manifest_len as usize;
        let fallback_end = manifest_end + header.fallback_len as usize;

        let manifest_str = String::from_utf8(bytes[manifest_start..manifest_end].to_vec())?;
        let manifest: Manifest = serde_json::from_str(&manifest_str)?;

        if header.flags.has_states() != !manifest.states.is_empty() {
            return Err(PaiError::FlagMismatch(
                "HAS_STATES header flag does not match manifest.states".into(),
            ));
        }

        let fallback_png = if header.fallback_len > 0 {
            let png = bytes[manifest_end..fallback_end].to_vec();
            decode_png_checked(&png, manifest.width, manifest.height, true, 0)?;
            Some(png)
        } else {
            None
        };

        let payload_data = bytes[fallback_end..].to_vec();
        if payload_data.is_empty() {
            return Err(PaiError::EmptyPayload);
        }

        let frame_count = peek_frame_count(header.payload_codec, &payload_data)?;
        manifest.validate(frame_count)?;

        Ok(Self {
            header,
            manifest,
            fallback_png,
            payload_data,
        })
    }

    /// Read and validate a `.pai` file from disk.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let mut bytes = Vec::new();
        File::open(path)?.read_to_end(&mut bytes)?;
        Self::from_bytes(&bytes)
    }

    /// Serialize this `.pai` file deterministically into bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let manifest_bytes = self.manifest.to_deterministic_json()?;
        let fallback_len = self.fallback_png.as_ref().map_or(0, |b| b.len() as u64);

        let header = PaiHeader {
            version_major: VERSION_MAJOR,
            version_minor: VERSION_MINOR,
            flags: HeaderFlags::new(
                self.fallback_png.is_some(),
                self.header.flags.premultiplied_alpha(),
                !self.manifest.states.is_empty(),
            ),
            manifest_len: manifest_bytes.len() as u64,
            fallback_len,
            payload_codec: self.header.payload_codec,
        };

        let total_len = HEADER_SIZE + manifest_bytes.len() + fallback_len as usize + self.payload_data.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&header.to_bytes());
        out.extend_from_slice(&manifest_bytes);
        if let Some(ref png) = self.fallback_png {
            out.extend_from_slice(png);
        }
        out.extend_from_slice(&self.payload_data);
        Ok(out)
    }

    /// Write this `.pai` file to any `Write` stream.
    pub fn write_to<W: Write>(&self, mut writer: W) -> Result<usize> {
        let bytes = self.to_bytes()?;
        writer.write_all(&bytes)?;
        Ok(bytes.len())
    }

    /// Save this `.pai` file to disk.
    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<usize> {
        let file = File::create(path)?;
        self.write_to(file)
    }

    /// Decode all animation frames into RGBA8 buffers and validate frame-level constraints.
    pub fn decode_frames(&self) -> Result<Vec<RgbaImage>> {
        let frames = decode_payload(
            self.header.payload_codec,
            &self.payload_data,
            self.manifest.width,
            self.manifest.height,
        )?;
        self.manifest.validate(Some(frames.len()))?;
        Ok(frames)
    }

    /// Run full strict validation, including decoding every frame and the fallback PNG.
    pub fn validate_full(&self) -> Result<usize> {
        let frames = self.decode_frames()?;
        if let Some(ref png) = self.fallback_png {
            decode_png_checked(png, self.manifest.width, self.manifest.height, true, 0)?;
        }
        Ok(frames.len())
    }
}
