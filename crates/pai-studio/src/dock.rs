use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;
use pai_format::{HostContext, PaiFile, PaiPlayer, Result};

/// Convert an `RgbaImage` into an egui `ColorImage`.
pub fn rgba_to_color_image(img: &RgbaImage, premultiplied: bool) -> ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    if premultiplied {
        ColorImage::from_rgba_premultiplied(size, img.as_raw())
    } else {
        ColorImage::from_rgba_unmultiplied(size, img.as_raw())
    }
}

/// A live `.pai` icon loaded into the Desktop Dock Viewer.
pub struct DockIcon {
    pub label: String,
    pub source_path: Option<PathBuf>,
    pub file_size_bytes: usize,
    pub pai: PaiFile,
    pub player: PaiPlayer,
    pub frame_textures: Vec<TextureHandle>,
    pub fallback_texture: Option<TextureHandle>,
    pub hovered: bool,
    pub hover_scale: f32,
}

impl DockIcon {
    pub fn from_path(ctx: &egui::Context, path: &Path) -> Result<Self> {
        let raw = fs::read(path)?;
        let file_size_bytes = raw.len();
        let pai = PaiFile::from_bytes(&raw)?;
        let fallback_label = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
            .to_string();
        Self::from_pai(
            ctx,
            pai,
            file_size_bytes,
            Some(path.to_path_buf()),
            fallback_label,
        )
    }

    pub fn from_pai(
        ctx: &egui::Context,
        pai: PaiFile,
        file_size_bytes: usize,
        source_path: Option<PathBuf>,
        fallback_label: String,
    ) -> Result<Self> {
        let premul = pai.header.flags.premultiplied_alpha();
        let decoded = pai.decode_frames()?;
        let label = pai
            .manifest
            .name
            .clone()
            .unwrap_or(fallback_label);

        let mut frame_textures = Vec::with_capacity(decoded.len());
        for (i, frame) in decoded.iter().enumerate() {
            let color_img = rgba_to_color_image(frame, premul);
            let tex = ctx.load_texture(
                format!("dock_{label}_{i}"),
                color_img,
                TextureOptions::LINEAR,
            );
            frame_textures.push(tex);
        }

        let fallback_texture = if let Some(ref fb_png) = pai.fallback_png {
            let fb_img = image::load_from_memory(fb_png)?.into_rgba8();
            let color_img = rgba_to_color_image(&fb_img, premul);
            Some(ctx.load_texture(
                format!("dock_{label}_fallback"),
                color_img,
                TextureOptions::LINEAR,
            ))
        } else {
            None
        };

        let player = PaiPlayer::new(pai.manifest.clone(), frame_textures.len());

        Ok(Self {
            label,
            source_path,
            file_size_bytes,
            pai,
            player,
            frame_textures,
            fallback_texture,
            hovered: false,
            hover_scale: 1.0,
        })
    }

    pub fn decoded_ram_bytes(&self) -> usize {
        self.frame_textures.len()
            * (self.pai.manifest.width as usize)
            * (self.pai.manifest.height as usize)
            * 4
    }

    pub fn update(&mut self, dt: f64, visible: bool, focused: bool) -> f32 {
        let host = HostContext {
            visible,
            focused,
            hovered: self.hovered,
        };
        self.player.update(dt, host);

        let target_scale = if self.hovered { 1.28 } else { 1.0 };
        let lerp = (dt as f32 * 14.0).clamp(0.0, 1.0);
        self.hover_scale += (target_scale - self.hover_scale) * lerp;

        self.player.effective_fps(host)
    }

    pub fn current_texture(&self, force_fallback: bool) -> Option<&TextureHandle> {
        if force_fallback {
            if let Some(ref fb) = self.fallback_texture {
                return Some(fb);
            }
        }
        self.frame_textures.get(self.player.current_frame())
    }
}
