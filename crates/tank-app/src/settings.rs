use bevy::prelude::*;
use bevy_egui::egui;

use crate::textures::CamoPattern;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Controls,
    Graphics,
    Audio,
}

#[derive(Resource)]
pub struct GameSettings {
    pub menu_open: bool,
    pub active_tab: SettingsTab,

    // Controls
    pub mouse_sensitivity_tp: f32,
    pub mouse_sensitivity_optic: f32,
    pub mouse_smoothing: f32,
    pub invert_y: bool,
    pub drive_smoothing: f32,

    // Graphics
    pub shadows_enabled: bool,
    pub fov_deg: f32,
    pub camo: CamoPattern,
    pub smoke_effects: bool,
    pub live_3d_preview: bool,

    // Audio
    pub master_volume: f32,
    pub engine_volume: f32,
    pub gun_volume: f32,

    // Dirty flags
    pub camo_dirty: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            menu_open: false,
            active_tab: SettingsTab::Controls,

            mouse_sensitivity_tp: 0.45,
            mouse_sensitivity_optic: 0.35,
            mouse_smoothing: 0.65,
            invert_y: false,
            drive_smoothing: 0.70,

            shadows_enabled: true,
            fov_deg: 58.0,
            camo: CamoPattern::NatoWoodland,
            smoke_effects: true,
            live_3d_preview: true,

            master_volume: 0.75,
            engine_volume: 0.55,
            gun_volume: 0.90,

            camo_dirty: false,
        }
    }
}

pub enum MenuAction {
    None,
    Resume,
    OpenBuilder,
    ResetTank,
    Quit,
}

pub fn draw_settings_menu(ctx: &egui::Context, settings: &mut GameSettings) -> MenuAction {
    let mut action = MenuAction::None;

    egui::Window::new("Settings & Pause")
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(390.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut settings.active_tab, SettingsTab::Controls, "Controls");
                ui.selectable_value(&mut settings.active_tab, SettingsTab::Graphics, "Graphics");
                ui.selectable_value(&mut settings.active_tab, SettingsTab::Audio, "Audio");
            });
            ui.separator();

            match settings.active_tab {
                SettingsTab::Controls => {
                    ui.add(
                        egui::Slider::new(&mut settings.mouse_sensitivity_tp, 0.1..=1.5)
                            .text("Mouse Sens (3rd Person)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.mouse_sensitivity_optic, 0.1..=1.5)
                            .text("Mouse Sens (Optic Sight)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.mouse_smoothing, 0.0..=0.95)
                            .text("Mouse Smoothing"),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.drive_smoothing, 0.1..=0.95)
                            .text("Hull Drive Smoothing"),
                    );
                    ui.checkbox(&mut settings.invert_y, "Invert Mouse Y");
                    ui.separator();
                    ui.small("WASD: Drive | B: Brake | Shift: Optical Sight | RMB: Zoom");
                    ui.small("C: Free Look | LMB/Space: Fire | Tab: Tank Builder | Esc: Menu");
                }
                SettingsTab::Graphics => {
                    ui.checkbox(&mut settings.shadows_enabled, "Dynamic Sun Shadows");
                    ui.checkbox(&mut settings.smoke_effects, "Muzzle Smoke & Track Dust");
                    ui.checkbox(
                        &mut settings.live_3d_preview,
                        "Live 3D Tank Rebuild in Builder",
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.fov_deg, 48.0..=78.0)
                            .text("Field of View (deg)"),
                    );
                    let prev_camo = settings.camo;
                    egui::ComboBox::from_label("Tank Camouflage")
                        .selected_text(settings.camo.label())
                        .show_ui(ui, |ui| {
                            for c in CamoPattern::ALL {
                                ui.selectable_value(&mut settings.camo, c, c.label());
                            }
                        });
                    if settings.camo != prev_camo {
                        settings.camo_dirty = true;
                    }
                }
                SettingsTab::Audio => {
                    ui.add(
                        egui::Slider::new(&mut settings.master_volume, 0.0..=1.0)
                            .text("Master Volume"),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.engine_volume, 0.0..=1.0)
                            .text("Engine Rumble"),
                    );
                    ui.add(
                        egui::Slider::new(&mut settings.gun_volume, 0.0..=1.0)
                            .text("Cannon & Impacts"),
                    );
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Resume (Esc)").clicked() {
                    action = MenuAction::Resume;
                }
                if ui.button("Tank & Shell Builder (Tab)").clicked() {
                    action = MenuAction::OpenBuilder;
                }
                if ui.button("Reset Tank").clicked() {
                    action = MenuAction::ResetTank;
                }
                if ui.button("Quit").clicked() {
                    action = MenuAction::Quit;
                }
            });
        });

    action
}
