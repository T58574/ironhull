use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use tank_core::{TankBlueprint, TankSimulation};

use crate::tank_model::{SprocketVisual, TankVisualRoot};

pub const LINKS_PER_SIDE: usize = 54;

#[derive(Clone)]
pub struct TrackMaterials {
    pub shoe: Handle<StandardMaterial>,
    pub pin: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct TrackLinkVisual {
    pub is_left: bool,
    pub link_index: usize,
}

#[derive(Component)]
pub struct TrackMarkVisual {
    pub ttl: f32,
}

pub fn spawn_articulated_tracks(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &TrackMaterials,
    bp: &TankBlueprint,
) {
    // Estimate perimeter to size each track shoe cleanly with a slight mechanical gap
    let approx_perimeter = bp.hull_length * 2.15 + bp.wheel_radius * 5.2;
    let pitch = approx_perimeter / LINKS_PER_SIDE as f32;
    let shoe_len = (pitch * 0.84).clamp(0.11, 0.24);

    let shoe_mesh = meshes.add(Cuboid::new(bp.track_width, 0.055, shoe_len));
    let guide_horn_mesh = meshes.add(Cuboid::new(0.055, 0.075, shoe_len * 0.52));
    let connector_mesh = meshes.add(Cuboid::new(bp.track_width * 1.07, 0.038, 0.042));

    for is_left in [true, false] {
        for link_index in 0..LINKS_PER_SIDE {
            commands
                .spawn((
                    TankVisualRoot,
                    TrackLinkVisual {
                        is_left,
                        link_index,
                    },
                    Transform::default(),
                    Visibility::default(),
                ))
                .with_children(|link| {
                    // Main track shoe with rubber pads & steel grousers
                    link.spawn((
                        Mesh3d(shoe_mesh.clone()),
                        MeshMaterial3d(mats.shoe.clone()),
                        Transform::default(),
                    ));
                    // Center guide horn pointing inward toward roadwheels
                    link.spawn((
                        Mesh3d(guide_horn_mesh.clone()),
                        MeshMaterial3d(mats.pin.clone()),
                        Transform::from_xyz(0.0, -0.055, 0.0),
                    ));
                    // Track end-connector pin bar
                    link.spawn((
                        Mesh3d(connector_mesh.clone()),
                        MeshMaterial3d(mats.pin.clone()),
                        Transform::from_xyz(0.0, 0.0, shoe_len * 0.48),
                    ));
                });
        }
    }
}

/// Update every individual track link along the live closed-loop path around
/// front idler -> suspended roadwheels -> rear drive sprocket -> top return rollers.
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

    // Rotate idlers and toothed drive sprockets in sync with track speed
    for (sp, mut tf) in sprocket_q.iter_mut() {
        let spin = if sp.is_left { left_spin } else { right_spin };
        tf.rotation = Quat::from_rotation_x(spin * (bp.wheel_radius / (bp.wheel_radius * 0.85)));
    }

    let left_loop = build_closed_track_loop(sim, true);
    let right_loop = build_closed_track_loop(sim, false);

    let left_cum = cumulative_lengths(&left_loop);
    let right_cum = cumulative_lengths(&right_loop);
    let left_total = *left_cum.last().unwrap_or(&1.0);
    let right_total = *right_cum.last().unwrap_or(&1.0);

    // Track travel distance along perimeter from wheel spin
    let left_phase = (left_spin * bp.wheel_radius).rem_euclid(left_total);
    let right_phase = (right_spin * bp.wheel_radius).rem_euclid(right_total);

    let hull_right = hull_rot_b * Vec3::X;

    for (link, mut tf) in track_q.iter_mut() {
        let (pts, cum, total, phase, x) = if link.is_left {
            (&left_loop, &left_cum, left_total, left_phase, -track_x)
        } else {
            (&right_loop, &right_cum, right_total, right_phase, track_x)
        };

        let dist = ((link.link_index as f32 / LINKS_PER_SIDE as f32) * total + phase)
            .rem_euclid(total);
        let (yz, tangent_yz) = sample_closed_loop(pts, cum, total, dist);

        // Local position & orientation
        let local_pos = Vec3::new(x, yz.x, yz.y);
        let world_pos = hull_pos_b + hull_rot_b * local_pos;

        // Tangent in local 3D is (0, tangent_yz.x, tangent_yz.y)
        let dir = (hull_rot_b * Vec3::new(0.0, tangent_yz.x, tangent_yz.y)).normalize_or(Vec3::Z);
        // Outward normal from track loop (+Y when on top run, -Y when on ground)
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

/// Build a closed 2D polyline in hull-local (y, z) coordinates ordered so that
/// advancing distance moves links forward along the top run and backward along the bottom.
fn build_closed_track_loop(sim: &TankSimulation, is_left: bool) -> Vec<Vec2> {
    let bp = &sim.blueprint;
    let hl = bp.hull_length;
    let hh = bp.hull_height;
    let end_z = hl * 0.455;
    let end_y = -hh * 0.22;
    let idler_r = bp.wheel_radius * 0.82 + 0.03;
    let sprocket_r = bp.wheel_radius * 0.88 + 0.03;

    let mut pts = Vec::with_capacity(28);

    // 1) Front idler arc: from top (angle = PI/2) around front (-Z, angle = PI) to bottom-front
    let idler_center = Vec2::new(end_y + 0.04, -end_z);
    for i in 0..=5 {
        let a = FRAC_PI_2 + (i as f32 / 5.0) * (PI * 0.85);
        // Vec2(y, z): y = sin(a), z = cos(a) -> at a=PI/2: (+r, 0), at a=PI: (0, -r)
        pts.push(idler_center + Vec2::new(a.sin() * idler_r, a.cos() * idler_r));
    }

    // 2) Bottom contact under every live roadwheel (ordered front -Z to rear +Z)
    let mut side_wheels: Vec<_> = sim.wheels.iter().filter(|w| w.is_left == is_left).collect();
    side_wheels.sort_by(|a, b| a.local_center.z.total_cmp(&b.local_center.z));
    for w in side_wheels {
        pts.push(Vec2::new(
            w.local_center.y - bp.wheel_radius - 0.028,
            w.local_center.z,
        ));
    }

    // 3) Rear drive sprocket arc: from bottom-rear around rear (+Z, angle = 0) to top (angle = PI/2)
    let sprocket_center = Vec2::new(end_y + 0.02, end_z);
    for i in 0..=5 {
        let a = -FRAC_PI_2 * 0.72 + (i as f32 / 5.0) * (PI * 0.86);
        pts.push(sprocket_center + Vec2::new(a.sin() * sprocket_r, a.cos() * sprocket_r));
    }

    // 4) Top return run from rear to front across the 3 return rollers (with subtle track sag)
    let top_y = end_y + sprocket_r * 0.96;
    let roller_zs = [hl * 0.26, 0.0, -hl * 0.26];
    for (idx, &rz) in roller_zs.iter().enumerate() {
        if idx > 0 {
            let mid_z = (roller_zs[idx - 1] + rz) * 0.5;
            pts.push(Vec2::new(top_y - 0.025, mid_z)); // realistic slight catenary sag
        }
        pts.push(Vec2::new(top_y, rz));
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
    // Binary search for segment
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
