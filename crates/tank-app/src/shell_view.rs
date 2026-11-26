use bevy_egui::egui;
use tank_core::{PenetratorMaterial, ShellBlueprint, ShellType};

/// Draw a live engineering cross-section diagram of the shell currently being designed.
pub fn draw_shell_cutaway(ui: &mut egui::Ui, shell: &ShellBlueprint) {
    let desired = egui::vec2(ui.available_width().max(240.0), 118.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    // Blueprint dark background + subtle engineering grid
    painter.rect_filled(
        rect,
        4.0,
        egui::Color32::from_rgba_unmultiplied(15, 20, 26, 235),
    );
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(70, 95, 115, 180)),
        egui::StrokeKind::Middle,
    );

    let grid_col = egui::Color32::from_rgba_unmultiplied(45, 65, 85, 70);
    let mut gx = rect.left() + 16.0;
    while gx < rect.right() {
        painter.line_segment(
            [egui::pos2(gx, rect.top()), egui::pos2(gx, rect.bottom())],
            egui::Stroke::new(0.6, grid_col),
        );
        gx += 16.0;
    }
    let cy = rect.center().y + 4.0;
    painter.line_segment(
        [egui::pos2(rect.left() + 6.0, cy), egui::pos2(rect.right() - 6.0, cy)],
        egui::Stroke::new(0.7, egui::Color32::from_rgba_unmultiplied(90, 120, 145, 95)),
    );

    let left_x = rect.left() + 26.0;
    let max_len_px = (rect.width() - 56.0).max(120.0);

    match shell.shell_type {
        ShellType::Apfsds => {
            // Long-rod dart scaled by rod_length_mm & rod_diameter_mm
            let len_frac = ((shell.rod_length_mm - 150.0) / 800.0).clamp(0.25, 1.0);
            let rod_len = max_len_px * (0.45 + 0.52 * len_frac);
            let rod_half_h = (shell.rod_diameter_mm * 0.24).clamp(4.0, 12.0);
            let tip_len = (rod_half_h * 3.0).min(rod_len * 0.25);

            let core_col = match shell.material {
                PenetratorMaterial::TungstenAlloy => egui::Color32::from_rgb(165, 178, 192),
                PenetratorMaterial::DepletedUranium => egui::Color32::from_rgb(142, 168, 132),
                PenetratorMaterial::HardenedSteel => egui::Color32::from_rgb(125, 132, 140),
            };
            let stroke = egui::Stroke::new(1.1, egui::Color32::from_rgb(220, 230, 238));

            // Stabilizer fins at rear
            let fin_h = rod_half_h * 2.5;
            let fin_poly = vec![
                egui::pos2(left_x, cy - fin_h),
                egui::pos2(left_x + 22.0, cy - rod_half_h),
                egui::pos2(left_x + 22.0, cy + rod_half_h),
                egui::pos2(left_x, cy + fin_h),
            ];
            painter.add(egui::Shape::convex_polygon(
                fin_poly,
                egui::Color32::from_rgb(80, 92, 102),
                stroke,
            ));

            // Penetrator rod body + ballistic tip
            let body_end = left_x + rod_len - tip_len;
            let rod_poly = vec![
                egui::pos2(left_x + 6.0, cy - rod_half_h),
                egui::pos2(body_end, cy - rod_half_h),
                egui::pos2(left_x + rod_len, cy),
                egui::pos2(body_end, cy + rod_half_h),
                egui::pos2(left_x + 6.0, cy + rod_half_h),
            ];
            painter.add(egui::Shape::convex_polygon(rod_poly, core_col, stroke));

            // Discarding sabot petals (dashed/ghosted around center of rod)
            let sabot_x0 = left_x + rod_len * 0.34;
            let sabot_x1 = left_x + rod_len * 0.64;
            let sabot_h = (shell.caliber_mm * 0.24).clamp(16.0, 34.0);
            let sabot_col = egui::Color32::from_rgba_unmultiplied(195, 170, 105, 95);
            let sabot_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(215, 190, 120));
            for side in [-1.0_f32, 1.0] {
                let r = egui::Rect::from_min_max(
                    egui::pos2(sabot_x0, (cy + side * rod_half_h).min(cy + side * sabot_h)),
                    egui::pos2(sabot_x1, (cy + side * rod_half_h).max(cy + side * sabot_h)),
                );
                painter.rect_filled(r, 2.0, sabot_col);
                painter.rect_stroke(r, 2.0, sabot_stroke, egui::StrokeKind::Middle);
            }

            painter.text(
                egui::pos2(rect.left() + 8.0, rect.top() + 10.0),
                egui::Align2::LEFT_CENTER,
                format!(
                    "APFSDS CUTAWAY  |  {}x{:.0} mm rod  |  Sabot {:.0} mm",
                    shell.rod_diameter_mm as i32, shell.rod_length_mm, shell.caliber_mm
                ),
                egui::FontId::monospace(9.5),
                egui::Color32::from_rgb(175, 205, 225),
            );
        }
        ShellType::HeatFs => {
            let body_len = max_len_px * 0.72;
            let half_h = (shell.caliber_mm * 0.22).clamp(14.0, 28.0);
            let stroke = egui::Stroke::new(1.1, egui::Color32::from_rgb(210, 220, 225));

            // Rear fins
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(left_x, cy - half_h * 1.15),
                    egui::pos2(left_x + 24.0, cy + half_h * 1.15),
                ),
                1.0,
                egui::Color32::from_rgb(75, 84, 92),
            );

            // Outer steel casing + standoff nose probe
            let body_x0 = left_x + 20.0;
            let cone_x = body_x0 + body_len * 0.58;
            let nose_x = body_x0 + body_len;
            let shell_poly = vec![
                egui::pos2(body_x0, cy - half_h),
                egui::pos2(cone_x, cy - half_h),
                egui::pos2(nose_x, cy - 4.0),
                egui::pos2(nose_x, cy + 4.0),
                egui::pos2(cone_x, cy + half_h),
                egui::pos2(body_x0, cy + half_h),
            ];
            painter.add(egui::Shape::convex_polygon(
                shell_poly,
                egui::Color32::from_rgb(65, 76, 84),
                stroke,
            ));

            // Explosive filler block
            let he_rect = egui::Rect::from_min_max(
                egui::pos2(body_x0 + 6.0, cy - half_h + 4.0),
                egui::pos2(cone_x - 2.0, cy + half_h - 4.0),
            );
            painter.rect_filled(he_rect, 1.0, egui::Color32::from_rgb(215, 165, 55));

            // Copper shaped-charge liner cone (V-shape pointing left into explosive)
            let cone_tip = egui::pos2(body_x0 + body_len * 0.22, cy);
            let copper = egui::Stroke::new(2.4, egui::Color32::from_rgb(225, 125, 65));
            painter.line_segment([egui::pos2(cone_x, cy - half_h + 4.0), cone_tip], copper);
            painter.line_segment([egui::pos2(cone_x, cy + half_h - 4.0), cone_tip], copper);

            // Piezo fuze tip
            painter.circle_filled(
                egui::pos2(nose_x, cy),
                3.5,
                egui::Color32::from_rgb(235, 95, 70),
            );

            painter.text(
                egui::pos2(rect.left() + 8.0, rect.top() + 10.0),
                egui::Align2::LEFT_CENTER,
                format!(
                    "HEAT-FS CUTAWAY  |  {:.0} mm Copper Liner  |  {:.2} kg TNT",
                    shell.caliber_mm, shell.explosive_mass_kg
                ),
                egui::FontId::monospace(9.5),
                egui::Color32::from_rgb(235, 195, 125),
            );
        }
        ShellType::He => {
            let body_len = max_len_px * 0.70;
            let half_h = (shell.caliber_mm * 0.23).clamp(15.0, 29.0);
            let body_x0 = left_x + 14.0;
            let ogive_x = body_x0 + body_len * 0.62;
            let nose_x = body_x0 + body_len;

            let outer = vec![
                egui::pos2(body_x0, cy - half_h),
                egui::pos2(ogive_x, cy - half_h),
                egui::pos2(nose_x, cy),
                egui::pos2(ogive_x, cy + half_h),
                egui::pos2(body_x0, cy + half_h),
            ];
            painter.add(egui::Shape::convex_polygon(
                outer,
                egui::Color32::from_rgb(78, 88, 76),
                egui::Stroke::new(1.2, egui::Color32::from_rgb(210, 220, 210)),
            ));

            // Large yellow explosive cavity
            let inner = vec![
                egui::pos2(body_x0 + 8.0, cy - half_h + 5.0),
                egui::pos2(ogive_x - 2.0, cy - half_h + 5.0),
                egui::pos2(nose_x - 16.0, cy),
                egui::pos2(ogive_x - 2.0, cy + half_h - 5.0),
                egui::pos2(body_x0 + 8.0, cy + half_h - 5.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                inner,
                egui::Color32::from_rgb(225, 175, 55),
                egui::Stroke::new(0.8, egui::Color32::from_rgb(245, 215, 120)),
            ));

            painter.text(
                egui::pos2(rect.left() + 8.0, rect.top() + 10.0),
                egui::Align2::LEFT_CENTER,
                format!(
                    "HE-FRAG CUTAWAY  |  {:.0} mm  |  {:.2} kg TNT Filler",
                    shell.caliber_mm, shell.explosive_mass_kg
                ),
                egui::FontId::monospace(9.5),
                egui::Color32::from_rgb(235, 205, 115),
            );
        }
    }
}
