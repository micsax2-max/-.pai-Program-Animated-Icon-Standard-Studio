mod app;
mod dock;
mod media;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let initial_paths: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PAI Studio — Program Animated Icon Creator & Dock Viewer")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([860.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "PAI Studio",
        native_options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            let text_primary = egui::Color32::from_rgb(245, 248, 255);
            visuals.override_text_color = Some(text_primary);
            visuals.window_fill = egui::Color32::from_rgb(24, 33, 54);
            visuals.panel_fill = egui::Color32::from_rgb(17, 23, 37);
            visuals.faint_bg_color = egui::Color32::from_rgb(28, 38, 62);
            visuals.extreme_bg_color = egui::Color32::from_rgb(20, 28, 48);

            visuals.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
            visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);

            visuals.widgets.noninteractive.fg_stroke.color = text_primary;
            visuals.widgets.inactive.fg_stroke.color = text_primary;
            visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(34, 46, 74);
            visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(34, 46, 74);

            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(51, 70, 110);
            visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(51, 70, 110);

            visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.active.weak_bg_fill = egui::Color32::from_rgb(59, 130, 246);
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(59, 130, 246);

            visuals.widgets.open.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.open.weak_bg_fill = egui::Color32::from_rgb(44, 62, 100);
            visuals.widgets.open.bg_fill = egui::Color32::from_rgb(44, 62, 100);

            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx
                .set_visuals_of(egui::Theme::Dark, visuals.clone());
            cc.egui_ctx.set_visuals(visuals);
            Ok(Box::new(app::PaiStudioApp::new(initial_paths)))
        }),
    )
}
