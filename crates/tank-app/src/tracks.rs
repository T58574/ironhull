use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use tank_core::{TankBlueprint, TankSimulation};

use crate::tank_model::{SprocketVisual, TankVisualRoot};

#[derive(Clone)]
pub struct TrackMaterials {
    pub shoe: Handle<StandardMaterial>,
    pub pin: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct TrackLinkVisual {
    pub is_left: bool,
    pub link_index: usize,
    pub link_count: usize,
}

#[derive(Component)]
pub struct TrackMarkVisual {
    pub ttl: f32,
}

/// Shared geometric anchor positions for front idler, rear drive sprocket, and return rollers
/// so `tank_model.rs` and `tracks.rs` always agree to the millimeter for any config.
pub struct GearAnchors {
    pub idler_y: f32,
    pub idler_z: f32,
    pub idler_r: f32,
    pub sprocket_y: f32,
    pub sprocket_z: f32,
    pub sprocket_r: f32,
    pub roller_y: f32,
    pub roller_r: f32,
    pub roller_zs: Vec<f32>,
}

pub fn compute_gear_anchors(bp: &TankBlueprint) -> GearAnchors {
    let rg = &bp.running_gear;
    let hl = bp.hull_length;
    let hh = bp.hull_height;

    let idler_r = bp.wheel_radius * rg.idler_radius_ratio;
    let sprocket_r = bp.wheel_radius * rg.sprocket_radius_ratio;
    let idler_y = -hh * 0.5 + rg.idler_height_offset;
    let sprocket_y = -hh * 0.5 + rg.sprocket_height_offset;

    // Place idler and sprocket cleanly inside hull nose/rear overhang beyond outer roadwheels
    let wheel_span_half = (hl * rg.wheel_span_ratio * 0.5).max(1.0);
    let idler_z = -(wheel_span_half + bp.wheel_radius + idler_r * 0.55).min(hl * 0.485);
    let sprocket_z = (wheel_span_half + bp.wheel_radius + sprocket_r * 0.55).min(hl * 0.485);

    let roller_r = bp.wheel_radius * 0.32;
    let top_line_y = (idler_y + idler_r).min(sprocket_y + sprocket_r);
    let roller_y = top_line_y - roller_r;

    let mut roller_zs = Vec::with_capacity(rg.return_rollers);
    if rg.return_rollers > 0 {
        let span_start = sprocket_z * 0.68;
        let span_end = idler_z * 0.68;
        for i in 0..rg.return_rollers {
            let t = (i as f32 + 0.5) / rg.return_rollers as f32;
            roller_zs.push(span_start + (span_end - span_start) * t);
        }
    }

    GearAnchors {
        idler_y,
        idler_z,
        idler_r,
        sprocket_y,
        sprocket_z,
        sprocket_r,
        roller_y,
        roller_r,
        roller_zs,
    }
}

pub fn spawn_articulated_tracks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &TrackMaterials,
    bp: &TankBlueprint,
) {
    let tc = &bp.tracks;
    let link_count = tc.links_per_side;
    let approx_perimeter = bp.hull_length * 2.15 + bp.wheel_radius * 5.2;
    let pitch = approx_perimeter / link_count as f32;
    let shoe_len = (pitch * 0.85).clamp(0.09, 0.26);

    let shoe_mesh = meshes.add(Cuboid::new(bp.track_width, tc.shoe_thickness, shoe_len));
    let connector_mesh = meshes.add(Cuboid::new(
        bp.track_width * 1.06,
        tc.shoe_thickness * 0.68,
        0.038,
    ));
    let guide_horn_mesh = if tc.guide_horn_height > 0.005 {
        Some(meshes.add(Cuboid::new(0.052, tc.guide_horn_height, shoe_len * 0.52)))
    } else {
        None
    };

    for is_left in [true, false] {
        for link_index in 0..link_count {
            commands
                .spawn((
                    TankVisualRoot,
                    TrackLinkVisual {
                        is_left,
                        link_index,
                        link_count,
                    },
                    Transform::default(),
                    Visibility::default(),
                ))
                .with_children(|link| {
                    link.spawn((
                        Mesh3d(shoe_mesh.clone()),
                        MeshMaterial3d(mats.shoe.clone()),
                        Transform::default(),
                    ));
                    if let Some(horn) = &guide_horn_mesh {
                        link.spawn((
                            Mesh3d(horn.clone()),
                            MeshMaterial3d(mats.pin.clone()),
                            Transform::from_xyz(
                                0.0,
                                -(tc.shoe_thickness * 0.5 + tc.guide_horn_height * 0.45),
                                0.0,
                            ),
                        ));
                    }
                    link.spawn((
                        Mesh3d(connector_mesh.clone()),
                        MeshMaterial3d(mats.pin.clone()),
                        Transform::from_xyz(0.0, 0.0, shoe_len * 0.48),
                    ));
                });
        }
    }
}

/// Update every individual articulated track link along the live closed-loop path around
/// front idler -> suspended roadwheels -> rear drive sprocket -> upper return rollers.
pub fn update_articulated_tracks(
    sim: &TankSimulation,
    hull_pos_b: Vec3,
    hull_rot_b: Quat,
    track_q: &mut Query<(&TrackLinkVisual, &mut Transform)>,
    sprocket_q: &mut Query<(&SprocketVisual, &mut Transform), Without<TrackLinkVisual>>,
) {
    let bp = &sim.blueprint;
    let track_x = bp.track_center_x();

    let left_spin = average_side_spin(sim, true);
    let right_spin = average_side_spin(sim, false);

    for (sp, mut tf) in sprocket_q.iter_mut() {
        let spin = if sp.is_left { left_spin } else { right_spin };
        let ratio = bp.wheel_radius / sp.radius.max(0.1);
        tf.rotation = Quat::from_rotation_x(spin * ratio);
    }

    let left_loop = build_closed_track_loop(sim, true);
    let right_loop = build_closed_track_loop(sim, false);

    let left_cum = cumulative_lengths(&left_loop);
    let right_cum = cumulative_lengths(&right_loop);
    let left_total = *left_cum.last().unwrap_or(&1.0);
    let right_total = *right_cum.last().unwrap_or(&1.0);

    let left_phase = (left_spin * bp.wheel_radius).rem_euclid(left_total);
    let right_phase = (right_spin * bp.wheel_radius).rem_euclid(right_total);

    let hull_right = hull_rot_b * Vec3::X;

    for (link, mut tf) in track_q.iter_mut() {
        let (pts, cum, total, phase, x) = if link.is_left {
            (&left_loop, &left_cum, left_total, left_phase, -track_x)
        } else {
            (&right_loop, &right_cum, right_total, right_phase, track_x)
        };

        let dist = ((link.link_index as f32 / link.link_count.max(1) as f32) * total + phase)
            .rem_euclid(total);
        let (yz, tangent_yz) = sample_closed_loop(pts, cum, total, dist);

        let local_pos = Vec3::new(x, yz.x, yz.y);
        let world_pos = hull_pos_b + hull_rot_b * local_pos;

        let dir = (hull_rot_b * Vec3::new(0.0, tangent_yz.x, tangent_yz.y)).normalize_or(Vec3::Z);
        let out_normal = hull_right.cross(dir).normalize_or(hull_rot_b * Vec3::Y);
        let rot = Mat3::from_cols(hull_right, out_normal, dir);

        tf.translation = world_pos;
        tf.rotation = Quat::from_mat3(&rot);
    }
}

fn average_side_spin(sim: &TankSimulation, is_left: bool) -> f32 {
    let mut sum = 0.0_f32;
    let mut count = 0_usize;
    for w in &sim.wheels {
        if w.is_left == is_left {
            sum += w.spin_angle;
            count += 1;
        }
    }
    if count > 0 {
        sum / count as f32
    } else {
        0.0
    }
}

fn build_closed_track_loop(sim: &TankSimulation, is_left: bool) -> Vec<Vec2> {
    let bp = &sim.blueprint;
    let tc = &bp.tracks;
    let half_shoe = tc.shoe_thickness * 0.5;
    let anchors = compute_gear_anchors(bp);

    let idler_r = anchors.idler_r + half_shoe;
    let sprocket_r = anchors.sprocket_r + half_shoe;

    let mut pts = Vec::with_capacity(28);

    // 1) Front idler arc (top -> front -> bottom-front)
    let idler_c = Vec2::new(anchors.idler_y, anchors.idler_z);
    for i in 0..=5 {
        let a = FRAC_PI_2 + (i as f32 / 5.0) * (PI * 0.84);
        pts.push(idler_c + Vec2::new(a.sin() * idler_r, a.cos() * idler_r));
    }

    // 2) Bottom contact under every live roadwheel (ordered front -Z to rear +Z)
    let mut side_wheels: Vec<_> = sim.wheels.iter().filter(|w| w.is_left == is_left).collect();
    side_wheels.sort_by(|a, b| a.local_center.z.total_cmp(&b.local_center.z));
    for w in side_wheels {
        pts.push(Vec2::new(
            w.local_center.y - bp.wheel_radius - half_shoe,
            w.local_center.z,
        ));
    }

    // 3) Rear drive sprocket arc (bottom-rear -> rear -> top)
    let sprocket_c = Vec2::new(anchors.sprocket_y, anchors.sprocket_z);
    for i in 0..=5 {
        let a = -FRAC_PI_2 * 0.72 + (i as f32 / 5.0) * (PI * 0.86);
        pts.push(sprocket_c + Vec2::new(a.sin() * sprocket_r, a.cos() * sprocket_r));
    }

    // 4) Top return run from rear sprocket to front idler across return rollers (with configurable sag)
    let top_y = anchors.roller_y + anchors.roller_r + half_shoe;
    if anchors.roller_zs.is_empty() {
        let mid_z = (anchors.sprocket_z + anchors.idler_z) * 0.5;
        pts.push(Vec2::new(top_y - tc.top_sag * 1.4, mid_z));
    } else {
        let mut prev_z = anchors.sprocket_z;
        for &rz in &anchors.roller_zs {
            let mid_z = (prev_z + rz) * 0.5;
            pts.push(Vec2::new(top_y - tc.top_sag, mid_z));
            pts.push(Vec2::new(top_y, rz));
            prev_z = rz;
        }
        let mid_end = (prev_z + anchors.idler_z) * 0.5;
        pts.push(Vec2::new(top_y - tc.top_sag, mid_end));
    }

    pts
}

fn cumulative_lengths(pts: &[Vec2]) -> Vec<f32> {
    let n = pts.len();
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0);
    let mut acc = 0.0_f32;
    for i in 0..n {
        let next = pts[(i + 1) % n];
        acc += pts[i].distance(next);
        cum.push(acc);
    }
    cum
}

fn sample_closed_loop(pts: &[Vec2], cum: &[f32], total: f32, dist: f32) -> (Vec2, Vec2) {
    let d = dist.rem_euclid(total.max(0.001));
    let n = pts.len();
    let idx = match cum.binary_search_by(|v| v.total_cmp(&d)) {
        Ok(i) => i.min(n - 1),
        Err(i) => i.saturating_sub(1).min(n - 1),
    };
    let seg_start = cum[idx];
    let seg_len = (cum[idx + 1] - seg_start).max(1e-5);
    let t = ((d - seg_start) / seg_len).clamp(0.0, 1.0);
    let p0 = pts[idx];
    let p1 = pts[(idx + 1) % n];
    let pos = p0.lerp(p1, t);
    let tangent = (p1 - p0).normalize_or(Vec2::Y);
    (pos, tangent)
}
