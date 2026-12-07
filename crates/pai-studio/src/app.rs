use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, RichText, ScrollArea, Sense, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use image::RgbaImage;
use pai_format::{
    AnimationState, HEADER_SIZE, LoopMode, Manifest, PackOptions, PaiFile, PayloadCodec,
    PlaybackTrigger, apply_loop_crossfade, normalize_frame, pack_frames,
};

use crate::dock::{DockIcon, rgba_to_color_image};
use crate::media::{VideoImportOptions, generate_demo_frames, load_frames_from_path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    DockViewer,
    CreatorStudio,
}

struct CreatorState {
    source_path: Option<PathBuf>,
    source_is_video: bool,
    raw_frames: Vec<RgbaImage>,
    preview_textures: Vec<TextureHandle>,
    preview_dirty: bool,

    // Video import trim settings
    video_start_secs: f32,
    video_duration_secs: f32,

    // Manifest & pack settings
    name: String,
    author: String,
    size: u32,
    fps: f32,
    loop_mode: LoopMode,
    repeat: u32,
    crossfade_frames: u32,
    trim_start: usize,
    trim_end: usize,
    fallback_frame: usize,
    trigger: PlaybackTrigger,
    pause_when_hidden: bool,
    pause_when_unfocused: bool,
    max_dpr: f32,
    codec: PayloadCodec,
    premultiplied_alpha: bool,
    include_fallback: bool,

    // Optional idle/hover states
    enable_states: bool,
    idle_end: u32,
    idle_fps: f32,
    hover_fps: f32,

    // Creator live playback
    playing: bool,
    preview_frame: usize,
    preview_acc: f64,
    preview_dir_forward: bool,
}

impl Default for CreatorState {
    fn default() -> Self {
        Self {
            source_path: None,
            source_is_video: false,
            raw_frames: Vec::new(),
            preview_textures: Vec::new(),
            preview_dirty: false,
            video_start_secs: 0.0,
            video_duration_secs: 3.0,
            name: "Video Studio".into(),
            author: "Creator".into(),
            size: 256,
            fps: 15.0,
            loop_mode: LoopMode::Loop,
            repeat: 0,
            crossfade_frames: 3,
            trim_start: 0,
            trim_end: 0,
            fallback_frame: 0,
            trigger: PlaybackTrigger::Always,
            pause_when_hidden: true,
            pause_when_unfocused: false,
            max_dpr: 2.0,
            codec: PayloadCodec::PngSequence,
            premultiplied_alpha: false,
            include_fallback: true,
            enable_states: true,
            idle_end: 29,
            idle_fps: 12.0,
            hover_fps: 20.0,
            playing: true,
            preview_frame: 0,
            preview_acc: 0.0,
            preview_dir_forward: true,
        }
    }
}

impl CreatorState {
    fn set_raw_frames(&mut self, frames: Vec<RgbaImage>, source: Option<PathBuf>, is_video: bool) {
        self.source_path = source;
        self.source_is_video = is_video;
        let count = frames.len();
        self.raw_frames = frames;
        self.trim_start = 0;
        self.trim_end = count.saturating_sub(1);
        self.fallback_frame = 0;
        self.preview_frame = 0;
        self.preview_acc = 0.0;
        self.idle_end = (count.saturating_sub(1)).min(29) as u32;
        self.preview_dirty = true;
    }

    fn trimmed_slice(&self) -> Vec<RgbaImage> {
        if self.raw_frames.is_empty() {
            return Vec::new();
        }
        let s = self.trim_start.min(self.raw_frames.len() - 1);
        let e = self.trim_end.min(self.raw_frames.len() - 1).max(s);
        self.raw_frames[s..=e].to_vec()
    }

    fn effective_crossfade(&self, trimmed_len: usize) -> u32 {
        if self.loop_mode != LoopMode::Loop || trimmed_len < 3 {
            return 0;
        }
        let max_cf = ((trimmed_len - 1) / 2) as u32;
        self.crossfade_frames.min(max_cf)
    }

    fn rebuild_preview_textures(&mut self, ctx: &egui::Context) {
        self.preview_dirty = false;
        self.preview_textures.clear();

        let trimmed = self.trimmed_slice();
        if trimmed.is_empty() {
            return;
        }

        let preview_dim = self.size.min(256);
        let mut frames: Vec<RgbaImage> = trimmed
            .iter()
            .map(|f| normalize_frame(f, preview_dim, preview_dim, true))
            .collect();

        let cf = self.effective_crossfade(frames.len()) as usize;
        if cf > 0 {
            if let Ok(blended) = apply_loop_crossfade(frames.clone(), cf) {
                frames = blended;
            }
        }

        for (i, f) in frames.iter().enumerate() {
            let ci = rgba_to_color_image(f, false);
            let tex = ctx.load_texture(format!("creator_prev_{i}"), ci, TextureOptions::LINEAR);
            self.preview_textures.push(tex);
        }

        if !self.preview_textures.is_empty() {
            self.preview_frame = self.preview_frame.min(self.preview_textures.len() - 1);
            self.fallback_frame = self.fallback_frame.min(self.preview_textures.len() - 1);
        }
    }

    fn build_pai(&self) -> pai_format::Result<(PaiFile, Vec<u8>)> {
        let trimmed = self.trimmed_slice();
        let cf = self.effective_crossfade(trimmed.len());
        let expected_out_frames = trimmed.len().saturating_sub(cf as usize).max(1);

        let mut manifest = Manifest::new(self.size, self.size, self.fps);
        if !self.name.trim().is_empty() {
            manifest.name = Some(self.name.trim().to_string());
        }
        if !self.author.trim().is_empty() {
            manifest.author = Some(self.author.trim().to_string());
        }
        manifest.loop_config.mode = self.loop_mode;
        manifest.loop_config.repeat = self.repeat;
        manifest.loop_config.crossfade_frames = cf;
        manifest.playback.trigger = self.trigger;
        manifest.playback.pause_when_hidden = self.pause_when_hidden;
        manifest.playback.pause_when_unfocused = self.pause_when_unfocused;
        manifest.playback.max_dpr = self.max_dpr;

        if self.enable_states && expected_out_frames >= 2 {
            let max_idx = (expected_out_frames - 1) as u32;
            manifest.states.insert(
                "idle".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: self.idle_end.min(max_idx),
                    fps: Some(self.idle_fps.clamp(1.0, 60.0)),
                },
            );
            manifest.states.insert(
                "hover".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: max_idx,
                    fps: Some(self.hover_fps.clamp(1.0, 60.0)),
                },
            );
        }

        let mut opts = PackOptions::new(manifest);
        opts.codec = self.codec;
        opts.premultiplied_alpha = self.premultiplied_alpha;
        opts.include_fallback = self.include_fallback;
        opts.fallback_frame = self.fallback_frame.min(expected_out_frames - 1);

        let pai = pack_frames(trimmed, opts)?;
        let bytes = pai.to_bytes()?;
        Ok((pai, bytes))
    }
}

pub struct PaiStudioApp {
    tab: ActiveTab,
    last_frame_time: Instant,
    status_message: String,
    status_is_error: bool,

    // Dock Viewer state
    dock_icons: Vec<DockIcon>,
    selected_dock_idx: Option<usize>,
    dock_visible: bool,
    dock_focused: bool,
    dock_force_fallback: bool,
    dock_base_size: f32,
    initial_paths: Vec<PathBuf>,
    initialized: bool,

    // Creator Studio state
    creator: CreatorState,
}

impl PaiStudioApp {
    pub fn new(initial_paths: Vec<PathBuf>) -> Self {
        Self {
            tab: ActiveTab::DockViewer,
            last_frame_time: Instant::now(),
            status_message: "Ready — drag & drop .pai icons, videos (.mp4), or GIFs anywhere."
                .into(),
            status_is_error: false,
            dock_icons: Vec::new(),
            selected_dock_idx: None,
            dock_visible: true,
            dock_focused: true,
            dock_force_fallback: false,
            dock_base_size: 72.0,
            initial_paths,
            initialized: false,
            creator: CreatorState::default(),
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = msg.into();
        self.status_is_error = is_error;
    }

    fn load_into_dock(&mut self, ctx: &egui::Context, path: &Path) {
        match DockIcon::from_path(ctx, path) {
            Ok(icon) => {
                let name = icon.label.clone();
                let frames = icon.frame_textures.len();
                self.dock_icons.push(icon);
                self.selected_dock_idx = Some(self.dock_icons.len() - 1);
                self.set_status(
                    format!("Loaded '{name}' ({frames} frames) into Desktop Dock."),
                    false,
                );
            }
            Err(err) => self.set_status(format!("Failed to open {}: {err}", path.display()), true),
        }
    }

    fn load_into_creator(&mut self, path: &Path) {
        let opts = VideoImportOptions {
            fps: self.creator.fps,
            start_secs: self.creator.video_start_secs,
            duration_secs: self.creator.video_duration_secs,
        };
        match load_frames_from_path(path, &opts) {
            Ok((frames, is_video)) => {
                let count = frames.len();
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    self.creator.name = stem.replace(['_', '-'], " ");
                }
                self.creator
                    .set_raw_frames(frames, Some(path.to_path_buf()), is_video);
                self.tab = ActiveTab::CreatorStudio;
                self.set_status(
                    format!("Imported {count} frames from {}", path.display()),
                    false,
                );
            }
            Err(err) => self.set_status(format!("Import error: {err}"), true),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });

        for path in dropped {
            let is_pai = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.eq_ignore_ascii_case("pai"))
                .unwrap_or(false);

            if is_pai && self.tab == ActiveTab::DockViewer {
                self.load_into_dock(ctx, &path);
            } else {
                self.load_into_creator(&path);
            }
        }
    }

    fn bootstrap_examples(&mut self, ctx: &egui::Context) {
        self.initialized = true;

        // Load CLI-passed paths first
        let cli_paths = std::mem::take(&mut self.initial_paths);
        for p in cli_paths {
            self.load_into_dock(ctx, &p);
        }

        // If nothing was passed, auto-load built-in example `.pai` files if present
        if self.dock_icons.is_empty() {
            let candidates = [
                PathBuf::from("examples/video-studio-demo.pai"),
                PathBuf::from("examples/graphic-editor-demo.pai"),
                PathBuf::from("examples/word-processor-demo.pai"),
                PathBuf::from("examples/photo-viewer-demo.pai"),
                PathBuf::from("examples/settings-demo.pai"),
                PathBuf::from("/Users/annesaxon/.gemini/antigravity/scratch/pai/examples/video-studio-demo.pai"),
                PathBuf::from("/Users/annesaxon/.gemini/antigravity/scratch/pai/examples/graphic-editor-demo.pai"),
                PathBuf::from("/Users/annesaxon/.gemini/antigravity/scratch/pai/examples/word-processor-demo.pai"),
                PathBuf::from("/Users/annesaxon/.gemini/antigravity/scratch/pai/examples/photo-viewer-demo.pai"),
                PathBuf::from("/Users/annesaxon/.gemini/antigravity/scratch/pai/examples/settings-demo.pai"),
            ];
            let mut loaded_names = Vec::new();
            for p in candidates {
                if p.exists() {
                    let canonical = p.canonicalize().unwrap_or(p);
                    if !loaded_names.contains(&canonical) {
                        self.load_into_dock(ctx, &canonical);
                        loaded_names.push(canonical);
                    }
                }
            }
        }

        // Fallback: generate a live procedural demo icon so the dock is never empty on first launch
        if self.dock_icons.is_empty() {
            let frames = generate_demo_frames(256, 36);
            let mut manifest = Manifest::new(256, 256, 18.0);
            manifest.name = Some("Video Studio".into());
            manifest.author = Some("PAI Studio".into());
            manifest.states.insert(
                "idle".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: 35,
                    fps: Some(12.0),
                },
            );
            manifest.states.insert(
                "hover".into(),
                AnimationState {
                    start_frame: 0,
                    end_frame: 35,
                    fps: Some(24.0),
                },
            );
            if let Ok(pai) = pack_frames(frames, PackOptions::new(manifest)) {
                if let Ok(bytes) = pai.to_bytes() {
                    if let Ok(icon) =
                        DockIcon::from_pai(ctx, pai, bytes.len(), None, "Video Studio".into())
                    {
                        self.dock_icons.push(icon);
                        self.selected_dock_idx = Some(0);
                    }
                }
            }
        }
    }

    fn ui_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(15, 20, 32))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(35, 45, 68))),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("PAI Studio")
                            .strong()
                            .size(18.0)
                            .color(Color32::from_rgb(56, 189, 248)),
                    );
                    ui.label(
                        RichText::new("Program Animated Icon (.pai) v1")
                            .size(12.0)
                            .color(Color32::from_rgb(208, 222, 242)),
                    );

                    ui.add_space(16.0);
                    ui.selectable_value(
                        &mut self.tab,
                        ActiveTab::DockViewer,
                        RichText::new("Desktop Dock Viewer")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        ActiveTab::CreatorStudio,
                        RichText::new("Creator Studio")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                });
            });
    }

    fn ui_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(13, 17, 28))
                    .inner_margin(egui::Margin::symmetric(14, 6))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(30, 40, 60))),
            )
            .show(ctx, |ui| {
                let color = if self.status_is_error {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Color32::from_rgb(208, 222, 242)
                };
                ui.label(RichText::new(&self.status_message).size(12.0).color(color));
            });
    }

    fn ui_dock_viewer(&mut self, ctx: &egui::Context, dt: f64) -> f32 {
        let mut max_active_fps: f32 = 0.0;
        let mut any_animating_scale = false;

        for icon in &mut self.dock_icons {
            let prev_scale = icon.hover_scale;
            let fps = icon.update(dt, self.dock_visible, self.dock_focused);
            if !self.dock_force_fallback && fps > max_active_fps {
                max_active_fps = fps;
            }
            if (icon.hover_scale - prev_scale).abs() > 0.002 {
                any_animating_scale = true;
            }
        }

        // Right inspector panel for the selected dock icon
        egui::SidePanel::right("dock_inspector")
            .resizable(true)
            .default_width(330.0)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(17, 23, 37))
                    .inner_margin(14.0)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(35, 45, 68))),
            )
            .show(ctx, |ui| {
                ui.heading("Icon Telemetry & Inspector");
                ui.add_space(6.0);

                if let Some(idx) = self.selected_dock_idx {
                    if let Some(icon) = self.dock_icons.get(idx) {
                        let host = pai_format::HostContext {
                            visible: self.dock_visible,
                            focused: self.dock_focused,
                            hovered: icon.hovered,
                        };
                        let eff_fps = if self.dock_force_fallback {
                            0.0
                        } else {
                            icon.player.effective_fps(host)
                        };

                        egui::Grid::new("telemetry_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Name:");
                                ui.strong(&icon.label);
                                ui.end_row();

                                ui.label("Effective FPS:");
                                let fps_color = if eff_fps == 0.0 {
                                    Color32::from_rgb(251, 191, 36)
                                } else {
                                    Color32::from_rgb(74, 222, 128)
                                };
                                ui.label(
                                    RichText::new(format!("{eff_fps:.1} FPS"))
                                        .strong()
                                        .color(fps_color),
                                );
                                ui.end_row();

                                ui.label("Active State:");
                                ui.strong(icon.player.active_state().unwrap_or("full-range"));
                                ui.end_row();

                                ui.label("Current Frame:");
                                ui.strong(format!(
                                    "{} / {}",
                                    icon.player.current_frame() + 1,
                                    icon.frame_textures.len()
                                ));
                                ui.end_row();

                                ui.label("Dimensions:");
                                ui.strong(format!(
                                    "{}×{} px",
                                    icon.pai.manifest.width, icon.pai.manifest.height
                                ));
                                ui.end_row();

                                ui.label("Codec:");
                                ui.strong(icon.pai.header.payload_codec.name());
                                ui.end_row();

                                ui.label("File Size:");
                                ui.strong(format!("{:.1} KB", icon.file_size_bytes as f64 / 1024.0));
                                ui.end_row();

                                ui.label("Decoded RAM:");
                                ui.strong(format!(
                                    "{:.2} MB",
                                    icon.decoded_ram_bytes() as f64 / (1024.0 * 1024.0)
                                ));
                                ui.end_row();

                                if let Some(ref src) = icon.source_path {
                                    ui.label("Source:");
                                    ui.label(
                                        RichText::new(
                                            src.file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("file"),
                                        )
                                        .small()
                                        .color(Color32::from_rgb(208, 222, 242)),
                                    );
                                    ui.end_row();
                                }
                            });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(RichText::new("Binary Section Breakdown").strong());
                        let h = icon.pai.header;
                        ui.monospace(format!(
                            "Header:   {:>8} B\nManifest: {:>8} B\nFallback: {:>8} B\nPayload:  {:>8} B",
                            HEADER_SIZE,
                            h.manifest_len,
                            h.fallback_len,
                            icon.pai.payload_data.len()
                        ));

                        ui.add_space(10.0);
                        ui.label(RichText::new("Manifest (pai.manifest.v1)").strong());
                        let json = serde_json::to_string_pretty(&icon.pai.manifest)
                            .unwrap_or_default();
                        ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            ui.monospace(json);
                        });
                    }
                } else {
                    ui.label("Click an icon in the dock to inspect its telemetry and manifest.");
                }
            });

        // Main simulated desktop canvas + floating glass dock
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(11, 15, 26)).inner_margin(20.0))
            .show(ctx, |ui| {
                // Guardrail simulation toolbar
                ui.horizontal_wrapped(|ui| {
                    if ui.button("+ Add .pai Icon…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("PAI Animated Icon", &["pai"])
                            .pick_file()
                        {
                            self.load_into_dock(ctx, &path);
                        }
                    }

                    if let Some(idx) = self.selected_dock_idx {
                        if ui.button("Remove Selected").clicked() && idx < self.dock_icons.len() {
                            self.dock_icons.remove(idx);
                            self.selected_dock_idx = if self.dock_icons.is_empty() {
                                None
                            } else {
                                Some(idx.min(self.dock_icons.len() - 1))
                            };
                        }
                    }

                    ui.separator();
                    ui.checkbox(&mut self.dock_visible, "Desktop Visible");
                    ui.checkbox(&mut self.dock_focused, "Dock Focused");
                    ui.checkbox(&mut self.dock_force_fallback, "Static Fallback Only");
                    ui.separator();
                    ui.label("Icon Size:");
                    ui.add(egui::Slider::new(&mut self.dock_base_size, 40.0..=128.0).suffix("px"));
                });

                ui.add_space(16.0);

                // Simulated desktop area
                let avail = ui.available_size();
                let dock_area_height = (avail.y - 20.0).max(240.0);

                Frame::new()
                    .fill(if self.dock_visible {
                        Color32::from_rgb(16, 24, 42)
                    } else {
                        Color32::from_rgb(10, 12, 18)
                    })
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 52, 80)))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(20.0)
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(avail.x - 42.0, dock_area_height));

                        ui.with_layout(Layout::top_down(Align::Center), |ui| {
                            if !self.dock_visible {
                                ui.add_space(30.0);
                                ui.label(
                                    RichText::new("FULLSCREEN APP OCCLUDING DESKTOP (0 FPS IDLE)")
                                        .strong()
                                        .size(16.0)
                                        .color(Color32::from_rgb(251, 191, 36)),
                                );
                                ui.label(
                                    RichText::new(
                                        "Icons with pause_when_hidden = true are suspended with zero frame ticks.",
                                    )
                                    .color(Color32::from_rgb(208, 222, 242)),
                                );
                            } else {
                                ui.label(
                                    RichText::new("Hover over icons in the dock to test hover states & magnification")
                                        .size(13.0)
                                        .color(Color32::from_rgb(208, 222, 242)),
                                );
                            }

                            // Push dock toward the bottom of the desktop stage
                            let spacer = (dock_area_height - self.dock_base_size * 1.5 - 120.0).max(24.0);
                            ui.add_space(spacer);

                            // Floating translucent glass dock
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 18))
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 45),
                                ))
                                .corner_radius(CornerRadius::same(24))
                                .inner_margin(egui::Margin::symmetric(24, 14))
                                .show(ui, |ui| {
                                    ui.with_layout(Layout::left_to_right(Align::BOTTOM), |ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(18.0, 8.0);
                                        let label_h = 20.0_f32;

                                        for (idx, icon) in self.dock_icons.iter_mut().enumerate() {
                                            let is_selected = self.selected_dock_idx == Some(idx);
                                            let size = self.dock_base_size * icon.hover_scale;
                                            let slot_w = size.max(self.dock_base_size);

                                            let (slot_rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(slot_w, size + label_h),
                                                Sense::click(),
                                            );
                                            let icon_rect = egui::Rect::from_center_size(
                                                egui::pos2(
                                                    slot_rect.center().x,
                                                    slot_rect.top() + size * 0.5,
                                                ),
                                                Vec2::splat(size),
                                            );

                                            icon.hovered = resp.hovered();
                                            if resp.clicked() {
                                                self.selected_dock_idx = Some(idx);
                                            }

                                            if let Some(tex) =
                                                icon.current_texture(self.dock_force_fallback)
                                            {
                                                let rounding = CornerRadius::same(
                                                    (size * 0.22).round() as u8,
                                                );
                                                ui.painter().image(
                                                    tex.id(),
                                                    icon_rect,
                                                    egui::Rect::from_min_max(
                                                        egui::pos2(0.0, 0.0),
                                                        egui::pos2(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                                if is_selected {
                                                    ui.painter().rect_stroke(
                                                        icon_rect.expand(3.0),
                                                        rounding,
                                                        Stroke::new(
                                                            2.0_f32,
                                                            Color32::from_rgb(56, 189, 248),
                                                        ),
                                                        egui::StrokeKind::Outside,
                                                    );
                                                }
                                            }

                                            ui.painter().text(
                                                egui::pos2(
                                                    icon_rect.center().x,
                                                    icon_rect.bottom() + 6.0,
                                                ),
                                                egui::Align2::CENTER_TOP,
                                                &icon.label,
                                                egui::FontId::proportional(11.5),
                                                if is_selected {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgb(226, 236, 250)
                                                },
                                            );
                                        }
                                    });
                                });
                        });
                    });
            });

        if any_animating_scale {
            max_active_fps.max(60.0)
        } else {
            max_active_fps
        }
    }

    fn ui_creator_studio(&mut self, ctx: &egui::Context, dt: f64) -> f32 {
        if self.creator.preview_dirty {
            self.creator.rebuild_preview_textures(ctx);
        }

        // Advance creator preview clock
        let mut active_fps = 0.0f32;
        let frame_count = self.creator.preview_textures.len();
        if self.creator.playing && frame_count > 1 {
            active_fps = self.creator.fps;
            self.creator.preview_acc += dt;
            let step = 1.0 / (self.creator.fps as f64);
            while self.creator.preview_acc >= step {
                self.creator.preview_acc -= step;
                match self.creator.loop_mode {
                    LoopMode::Loop => {
                        self.creator.preview_frame =
                            (self.creator.preview_frame + 1) % frame_count;
                    }
                    LoopMode::Once => {
                        if self.creator.preview_frame + 1 < frame_count {
                            self.creator.preview_frame += 1;
                        }
                    }
                    LoopMode::PingPong => {
                        if self.creator.preview_dir_forward {
                            if self.creator.preview_frame + 1 < frame_count {
                                self.creator.preview_frame += 1;
                            } else {
                                self.creator.preview_dir_forward = false;
                                self.creator.preview_frame =
                                    self.creator.preview_frame.saturating_sub(1);
                            }
                        } else if self.creator.preview_frame > 0 {
                            self.creator.preview_frame -= 1;
                        } else {
                            self.creator.preview_dir_forward = true;
                            self.creator.preview_frame = (self.creator.preview_frame + 1)
                                .min(frame_count - 1);
                        }
                    }
                }
            }
        }

        // Left controls panel
        egui::SidePanel::left("creator_controls")
            .resizable(true)
            .default_width(340.0)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(17, 23, 37))
                    .inner_margin(14.0)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(35, 45, 68))),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.heading("1. Import Media");
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open Video / GIF / .pai…").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter(
                                    "Media",
                                    &["mp4", "mov", "webm", "gif", "pai", "png", "webp"],
                                )
                                .pick_file()
                            {
                                self.load_into_creator(&path);
                            }
                        }
                        if ui.button("Open Image Folder…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.load_into_creator(&dir);
                            }
                        }
                        if ui.button("Generate Demo Icon").clicked() {
                            let frames = generate_demo_frames(256, 36);
                            self.creator.name = "Video Studio".into();
                            self.creator.fps = 18.0;
                            self.creator.crossfade_frames = 0;
                            self.creator.set_raw_frames(frames, None, false);
                            self.set_status("Generated 36 procedural demo frames.", false);
                        }
                    });

                    if self.creator.source_is_video {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Video Start (s):");
                            ui.add(
                                egui::DragValue::new(&mut self.creator.video_start_secs)
                                    .speed(0.1)
                                    .range(0.0..=600.0),
                            );
                            ui.label("Dur (s):");
                            ui.add(
                                egui::DragValue::new(&mut self.creator.video_duration_secs)
                                    .speed(0.1)
                                    .range(0.2..=30.0),
                            );
                        });
                        if ui.button("Re-extract Video Clip").clicked() {
                            if let Some(p) = self.creator.source_path.clone() {
                                self.load_into_creator(&p);
                            }
                        }
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.heading("2. Canvas & Loop");
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut self.creator.name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Author:");
                        ui.text_edit_singleline(&mut self.creator.author);
                    });

                    ui.horizontal(|ui| {
                        ui.label("Size:");
                        for s in [64u32, 128, 256, 512] {
                            if ui
                                .selectable_label(self.creator.size == s, format!("{s}px"))
                                .clicked()
                            {
                                self.creator.size = s;
                                self.creator.preview_dirty = true;
                            }
                        }
                    });

                    ui.add(egui::Slider::new(&mut self.creator.fps, 1.0..=60.0).text("Target FPS"));

                    ui.horizontal(|ui| {
                        ui.label("Loop Mode:");
                        let prev = self.creator.loop_mode;
                        ui.selectable_value(&mut self.creator.loop_mode, LoopMode::Loop, "Loop");
                        ui.selectable_value(
                            &mut self.creator.loop_mode,
                            LoopMode::PingPong,
                            "Ping-Pong",
                        );
                        ui.selectable_value(&mut self.creator.loop_mode, LoopMode::Once, "Once");
                        if prev != self.creator.loop_mode {
                            self.creator.preview_dirty = true;
                        }
                    });

                    if !self.creator.raw_frames.is_empty() {
                        let max_raw = self.creator.raw_frames.len() - 1;
                        let mut changed = false;
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.creator.trim_start, 0..=max_raw)
                                    .text("Trim Start"),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.creator.trim_end, 0..=max_raw)
                                    .text("Trim End"),
                            )
                            .changed();
                        if self.creator.trim_end < self.creator.trim_start {
                            self.creator.trim_end = self.creator.trim_start;
                        }

                        if self.creator.loop_mode == LoopMode::Loop {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut self.creator.crossfade_frames, 0..=15)
                                        .text("Crossfade Frames"),
                                )
                                .changed();
                        }

                        if !self.creator.preview_textures.is_empty() {
                            let max_fb = self.creator.preview_textures.len() - 1;
                            ui.add(
                                egui::Slider::new(&mut self.creator.fallback_frame, 0..=max_fb)
                                    .text("Fallback Frame"),
                            );
                        }

                        if changed {
                            self.creator.preview_dirty = true;
                        }
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.heading("3. Desktop Playback & Export");
                    ui.add_space(4.0);

                    egui::ComboBox::from_label("Trigger")
                        .selected_text(format!("{:?}", self.creator.trigger))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.creator.trigger,
                                PlaybackTrigger::Always,
                                "Always",
                            );
                            ui.selectable_value(
                                &mut self.creator.trigger,
                                PlaybackTrigger::Hover,
                                "Hover",
                            );
                            ui.selectable_value(
                                &mut self.creator.trigger,
                                PlaybackTrigger::Focus,
                                "Focus",
                            );
                            ui.selectable_value(
                                &mut self.creator.trigger,
                                PlaybackTrigger::HoverOrFocus,
                                "Hover or Focus",
                            );
                        });

                    ui.checkbox(&mut self.creator.pause_when_hidden, "Pause when hidden (0 FPS)");
                    ui.checkbox(&mut self.creator.pause_when_unfocused, "Pause when unfocused");
                    ui.checkbox(&mut self.creator.include_fallback, "Embed static fallback PNG");
                    ui.checkbox(&mut self.creator.premultiplied_alpha, "Premultiplied alpha");

                    ui.horizontal(|ui| {
                        ui.label("Codec:");
                        ui.selectable_value(
                            &mut self.creator.codec,
                            PayloadCodec::PngSequence,
                            "PNG Sequence",
                        );
                        ui.selectable_value(
                            &mut self.creator.codec,
                            PayloadCodec::RawRgba8,
                            "Raw RGBA8",
                        );
                    });

                    ui.checkbox(&mut self.creator.enable_states, "Include idle & hover states");
                    if self.creator.enable_states {
                        ui.add(
                            egui::Slider::new(&mut self.creator.idle_fps, 1.0..=60.0)
                                .text("Idle FPS"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.creator.hover_fps, 1.0..=60.0)
                                .text("Hover FPS"),
                        );
                    }

                    ui.add_space(12.0);
                    let can_export = !self.creator.raw_frames.is_empty();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(can_export, egui::Button::new("Export .pai…"))
                            .clicked()
                        {
                            if let Some(save_path) = rfd::FileDialog::new()
                                .set_file_name(format!(
                                    "{}.pai",
                                    self.creator.name.to_lowercase().replace(' ', "-")
                                ))
                                .add_filter("PAI Animated Icon", &["pai"])
                                .save_file()
                            {
                                match self.creator.build_pai() {
                                    Ok((_, bytes)) => match std::fs::write(&save_path, &bytes) {
                                        Ok(()) => self.set_status(
                                            format!(
                                                "Exported {} ({:.1} KB)",
                                                save_path.display(),
                                                bytes.len() as f64 / 1024.0
                                            ),
                                            false,
                                        ),
                                        Err(e) => {
                                            self.set_status(format!("Write failed: {e}"), true)
                                        }
                                    },
                                    Err(e) => self.set_status(format!("Pack failed: {e}"), true),
                                }
                            }
                        }

                        if ui
                            .add_enabled(can_export, egui::Button::new("Send to Dock Viewer →"))
                            .clicked()
                        {
                            match self.creator.build_pai() {
                                Ok((pai, bytes)) => {
                                    match DockIcon::from_pai(
                                        ctx,
                                        pai,
                                        bytes.len(),
                                        None,
                                        self.creator.name.clone(),
                                    ) {
                                        Ok(icon) => {
                                            let label = icon.label.clone();
                                            self.dock_icons.push(icon);
                                            self.selected_dock_idx =
                                                Some(self.dock_icons.len() - 1);
                                            self.tab = ActiveTab::DockViewer;
                                            self.set_status(
                                                format!("Sent '{label}' directly to Dock Viewer."),
                                                false,
                                            );
                                        }
                                        Err(e) => {
                                            self.set_status(format!("Dock load failed: {e}"), true)
                                        }
                                    }
                                }
                                Err(e) => self.set_status(format!("Pack failed: {e}"), true),
                            }
                        }
                    });
                });
            });

        // Right/Center live multi-size preview stage
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::from_rgb(11, 15, 26)).inner_margin(24.0))
            .show(ctx, |ui| {
                if self.creator.preview_textures.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                "Drop a video (.mp4), animated .gif, or image folder here,\nor click \"Generate Demo Icon\" on the left to start.",
                            )
                            .size(16.0)
                            .color(Color32::from_rgb(208, 222, 242)),
                        );
                    });
                    return;
                }

                ui.horizontal(|ui| {
                    let play_label = if self.creator.playing {
                        "⏸ Pause"
                    } else {
                        "▶ Play"
                    };
                    if ui.button(play_label).clicked() {
                        self.creator.playing = !self.creator.playing;
                    }
                    let max_f = self.creator.preview_textures.len() - 1;
                    ui.add(
                        egui::Slider::new(&mut self.creator.preview_frame, 0..=max_f)
                            .text(format!("/ {}", self.creator.preview_textures.len())),
                    );
                });

                ui.add_space(18.0);
                ui.label(
                    RichText::new("Live Multi-Size Icon Preview (actual desktop sizes)")
                        .strong()
                        .size(15.0),
                );
                ui.add_space(10.0);

                if let Some(tex) = self.creator.preview_textures.get(self.creator.preview_frame) {
                    Frame::new()
                        .fill(Color32::from_rgb(18, 25, 42))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 52, 80)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(22.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(22.0, 12.0);
                                for sz in [48.0f32, 64.0, 96.0, 128.0, 256.0] {
                                    ui.vertical(|ui| {
                                        ui.image((tex.id(), Vec2::splat(sz)));
                                        ui.label(
                                            RichText::new(format!("{}px", sz as u32))
                                                .size(11.0)
                                                .color(Color32::from_rgb(208, 222, 242)),
                                        );
                                    });
                                }
                            });
                        });
                }

                ui.add_space(18.0);
                if let Some(fb_tex) = self.creator.preview_textures.get(self.creator.fallback_frame)
                {
                    ui.label(RichText::new("Static Fallback PNG Preview").strong().size(14.0));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.image((fb_tex.id(), Vec2::splat(96.0)));
                        ui.vertical(|ui| {
                            ui.label(format!("Fallback frame index: {}", self.creator.fallback_frame));
                            ui.label(format!(
                                "Output dimensions: {}×{} px",
                                self.creator.size, self.creator.size
                            ));
                            ui.label(format!(
                                "Output frame count: {} frames @ {:.1} FPS",
                                self.creator.preview_textures.len(),
                                self.creator.fps
                            ));
                        });
                    });
                }
            });

        active_fps
    }
}

impl eframe::App for PaiStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.initialized {
            self.bootstrap_examples(ctx);
        }

        self.handle_dropped_files(ctx);

        let now = Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f64().clamp(0.0, 0.1);
        self.last_frame_time = now;

        self.ui_top_bar(ctx);
        self.ui_status_bar(ctx);

        let active_fps = match self.tab {
            ActiveTab::DockViewer => self.ui_dock_viewer(ctx, dt),
            ActiveTab::CreatorStudio => self.ui_creator_studio(ctx, dt),
        };

        // Only schedule repaints when at least one icon is actively animating (0 wakeups when paused/occluded!)
        if active_fps > 0.0 {
            let interval = Duration::from_secs_f64((1.0 / active_fps as f64).clamp(0.008, 0.25));
            ctx.request_repaint_after(interval);
        }
    }
}
