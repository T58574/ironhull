use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use tank_core::{HullShapeConfig, TankBlueprint, TankSimulation, TurretShapeConfig};

use crate::tracks::{TrackMaterials, compute_gear_anchors, spawn_articulated_tracks};

#[derive(Component)]
pub struct TankVisualRoot;

#[derive(Component)]
pub struct HullVisual;

#[derive(Component)]
pub struct TurretVisual;

#[derive(Component)]
pub struct BarrelVisual;

#[derive(Component)]
pub struct WheelVisual {
    pub index: usize,
}

#[derive(Component)]
pub struct SprocketVisual {
    pub is_left: bool,
    pub radius: f32,
}

/// Core PBR materials used by the config-driven tank renderer.
#[derive(Clone)]
pub struct TankMaterials {
    pub hull: Handle<StandardMaterial>,
    pub turret: Handle<StandardMaterial>,
    pub barrel: Handle<StandardMaterial>,
    pub dark_steel: Handle<StandardMaterial>,
    pub rubber: Handle<StandardMaterial>,
    pub wheel_hub: Handle<StandardMaterial>,
    pub track: TrackMaterials,
}

/// Pure config-driven tank assembler (Sprocket-style):
/// renders ONLY Hull, Running Gear (wheels/sprockets/idlers/rollers), Articulated Tracks,
/// Turret (+ Mantlet & optional Cupola), and Gun Barrel — every dimension comes from `TankBlueprint`.
pub fn spawn_tank_from_config(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &TankMaterials,
    sim: &TankSimulation,
) {
    let bp = &sim.blueprint;
    let hw = bp.hull_width;
    let hh = bp.hull_height;
    let hl = bp.hull_length;
    let hs = &bp.hull_shape;
    let rg = &bp.running_gear;
    let ts = &bp.turret_shape;
    let gs = &bp.gun_shape;

    let track_x = bp.track_center_x();
    let anchors = compute_gear_anchors(bp);

    // -------------------------------------------------------------------------
    // 1. CONFIG-DRIVEN HULL + OPTIONAL FLUSH SIDE SKIRTS + SPROCKETS/IDLERS/ROLLERS
    // -------------------------------------------------------------------------
    let hull_mesh = meshes.add(build_hull_mesh_from_config(hw, hh, hl, hs));
    let (hull_pos, hull_rot) = sim.hull_pose();

    commands
        .spawn((
            TankVisualRoot,
            HullVisual,
            Mesh3d(hull_mesh),
            MeshMaterial3d(mats.hull.clone()),
            Transform {
                translation: to_bevy_vec(hull_pos),
                rotation: to_bevy_quat(hull_rot),
                ..default()
            },
        ))
        .with_children(|parent| {
            // Optional modular ballistic side skirts flush with outer track edge
            if hs.side_skirts_enabled {
                let panels = hs.side_skirt_panels.max(1);
                let total_len = (anchors.sprocket_z - anchors.idler_z).abs() + anchors.idler_r;
                let gap = 0.03;
                let panel_len = (total_len / panels as f32 - gap).max(0.2);
                let skirt_h = hh * hs.side_skirt_height;
                let skirt_y = anchors.roller_y + anchors.roller_r + bp.tracks.shoe_thickness - skirt_h * 0.42;
                let skirt_mesh = meshes.add(Cuboid::new(0.065, skirt_h, panel_len));
                let z_start = (anchors.idler_z + anchors.sprocket_z) * 0.5 - total_len * 0.5;

                for side in [-1.0_f32, 1.0] {
                    let skirt_x = side * (track_x + bp.track_width * 0.52 + 0.04);
                    for p in 0..panels {
                        let pz = z_start + (p as f32 + 0.5) * (total_len / panels as f32);
                        parent.spawn((
                            Mesh3d(skirt_mesh.clone()),
                            MeshMaterial3d(mats.hull.clone()),
                            Transform::from_xyz(skirt_x, skirt_y, pz),
                        ));
                    }
                }
            }

            // Upper return rollers (config count)
            let roller_mesh = if !anchors.roller_zs.is_empty() {
                Some(meshes.add(Cylinder::new(anchors.roller_r, bp.track_width * 0.78)))
            } else {
                None
            };

            let idler_drum = meshes.add(Cylinder::new(anchors.idler_r, bp.track_width * 0.80));
            let idler_cap = meshes.add(Cylinder::new(anchors.idler_r * 0.38, bp.track_width * 0.94));

            let sprocket_drum = meshes.add(Cylinder::new(anchors.sprocket_r * 0.86, bp.track_width * 0.84));
            let tooth_mesh = meshes.add(Cuboid::new(bp.track_width * 0.92, 0.048, 0.095));

            for side in [-1.0_f32, 1.0] {
                let x = side * track_x;

                // Return rollers
                if let Some(rm) = &roller_mesh {
                    for &rz in &anchors.roller_zs {
                        parent.spawn((
                            Mesh3d(rm.clone()),
                            MeshMaterial3d(mats.rubber.clone()),
                            Transform::from_xyz(x, anchors.roller_y, rz)
                                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                    }
                }

                // Front idler wheel
                parent
                    .spawn((
                        SprocketVisual {
                            is_left: side < 0.0,
                            radius: anchors.idler_r,
                        },
                        Transform::from_xyz(x, anchors.idler_y, anchors.idler_z),
                        Visibility::default(),
                    ))
                    .with_children(|id| {
                        id.spawn((
                            Mesh3d(idler_drum.clone()),
                            MeshMaterial3d(mats.wheel_hub.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                        id.spawn((
                            Mesh3d(idler_cap.clone()),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                    });

                // Rear toothed drive sprocket
                parent
                    .spawn((
                        SprocketVisual {
                            is_left: side < 0.0,
                            radius: anchors.sprocket_r,
                        },
                        Transform::from_xyz(x, anchors.sprocket_y, anchors.sprocket_z),
                        Visibility::default(),
                    ))
                    .with_children(|sp| {
                        sp.spawn((
                            Mesh3d(sprocket_drum.clone()),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                        for t in 0..rg.sprocket_teeth {
                            let ang = t as f32 * (TAU / rg.sprocket_teeth as f32);
                            sp.spawn((
                                Mesh3d(tooth_mesh.clone()),
                                MeshMaterial3d(mats.dark_steel.clone()),
                                Transform::from_xyz(
                                    0.0,
                                    ang.sin() * anchors.sprocket_r * 0.93,
                                    ang.cos() * anchors.sprocket_r * 0.93,
                                )
                                .with_rotation(Quat::from_rotation_x(-ang)),
                            ));
                        }
                    });
            }
        });

    // -------------------------------------------------------------------------
    // 2. CONFIG-DRIVEN TURRET + MANTLET + OPTIONAL CUPOLA
    // -------------------------------------------------------------------------
    let (turret_pos, turret_rot) = sim.turret_pose();
    let tw = bp.turret_width;
    let th = bp.turret_height;
    let tl = bp.turret_length;
    let turret_mesh = meshes.add(build_turret_mesh_from_config(tw, th, tl, ts));

    commands
        .spawn((
            TankVisualRoot,
            TurretVisual,
            Mesh3d(turret_mesh),
            MeshMaterial3d(mats.turret.clone()),
            Transform {
                translation: to_bevy_vec(turret_pos),
                rotation: to_bevy_quat(turret_rot),
                ..default()
            },
        ))
        .with_children(|parent| {
            // Gun mantlet armor block centered on the front turret face
            let mantlet_w = (tw * ts.mantlet_width_ratio).min(tw * ts.front_width_ratio * 0.96);
            let mantlet_h = th * ts.mantlet_height_ratio;
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(mantlet_w, mantlet_h, ts.mantlet_depth))),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(0.0, 0.0, -tl * 0.48),
            ));

            // Optional commander's cupola sitting flush on turret roof
            if ts.cupola_enabled {
                let cx = tw * ts.cupola_offset_x;
                let cz = tl * ts.cupola_offset_z;
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(ts.cupola_radius, ts.cupola_height))),
                    MeshMaterial3d(mats.turret.clone()),
                    Transform::from_xyz(cx, th * 0.5 + ts.cupola_height * 0.5 - 0.01, cz),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(ts.cupola_radius * 0.86, 0.035))),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(cx, th * 0.5 + ts.cupola_height + 0.005, cz),
                ));
            }
        });

    // -------------------------------------------------------------------------
    // 3. CONFIG-DRIVEN MAIN GUN BARREL (Breech Collar, Taper, Evacuator, Muzzle Brake)
    // -------------------------------------------------------------------------
    let (pivot_pos, gun_rot) = sim.gun_pivot_pose();
    let base_r = (bp.gun_caliber_mm / 1000.0 * 0.62).clamp(0.04, 0.14);
    let bl = bp.barrel_length;

    commands
        .spawn((
            TankVisualRoot,
            BarrelVisual,
            Transform {
                translation: to_bevy_vec(pivot_pos),
                rotation: to_bevy_quat(gun_rot),
                ..default()
            },
            Visibility::default(),
        ))
        .with_children(|parent| {
            // Heavy armored breech collar
            let collar_len = bl * gs.breech_collar_ratio;
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(base_r * 1.42, collar_len))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(0.0, 0.0, -collar_len * 0.5)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));

            // 3-step smoothly tapered main gun barrel tube
            let tube_start = collar_len * 0.85;
            let tube_len = (bl - tube_start).max(0.5);
            let segs = 3;
            let seg_len = tube_len / segs as f32;
            for s in 0..segs {
                let frac = (s as f32 + 0.5) / segs as f32;
                let r_seg = base_r * (1.0 - (1.0 - gs.barrel_taper) * frac);
                let z_mid = -(tube_start + (s as f32 + 0.5) * seg_len);
                let mat = if s == segs - 1 {
                    mats.barrel.clone()
                } else {
                    mats.turret.clone()
                };
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(r_seg, seg_len + 0.02))),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(0.0, 0.0, z_mid)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
            }

            // Optional cylindrical bore evacuator (fume extractor)
            if gs.fume_extractor_enabled {
                let fe_z = -bl * gs.fume_extractor_pos;
                let fe_len = (bl * 0.14).clamp(0.35, 0.95);
                let fe_r = base_r * gs.fume_extractor_radius_ratio;
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(fe_r, fe_len))),
                    MeshMaterial3d(mats.turret.clone()),
                    Transform::from_xyz(0.0, 0.0, fe_z)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
                let ring = meshes.add(Cylinder::new(fe_r * 1.05, 0.04));
                for dz in [-fe_len * 0.46, fe_len * 0.46] {
                    parent.spawn((
                        Mesh3d(ring.clone()),
                        MeshMaterial3d(mats.dark_steel.clone()),
                        Transform::from_xyz(0.0, 0.0, fe_z + dz)
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    ));
                }
            }

            // Optional muzzle brake at barrel tip
            if gs.muzzle_brake_enabled {
                let tip_r = base_r * gs.barrel_taper;
                let brake_len = (tip_r * 4.6).clamp(0.24, 0.55);
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(tip_r * 3.0, tip_r * 2.5, brake_len))),
                    MeshMaterial3d(mats.barrel.clone()),
                    Transform::from_xyz(0.0, 0.0, -bl + brake_len * 0.4),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(tip_r * 1.35, 0.08))),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(0.0, 0.0, -bl + brake_len * 0.92)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
            }
        });

    // -------------------------------------------------------------------------
    // 4. CONFIG-DRIVEN ROADWHEELS (Rubber Tire, Steel Rim, Hub Cap, Lug Bolts)
    // -------------------------------------------------------------------------
    let r = bp.wheel_radius;
    let tw_w = bp.track_width;
    let rim_r = r * (1.0 - rg.tire_thickness_ratio);
    let tire_mesh = meshes.add(Cylinder::new(r, tw_w * 0.86));
    let rim_mesh = meshes.add(Cylinder::new(rim_r, tw_w * 0.90));
    let hub_cap_mesh = meshes.add(Cylinder::new(rim_r * 0.36, tw_w * 0.98));
    let bolt_mesh = meshes.add(Cylinder::new(r * 0.07, tw_w * 0.94));
    let spoke_mesh = meshes.add(Cuboid::new(tw_w * 0.91, rim_r * 1.72, r * 0.09));

    for (i, w) in sim.wheels.iter().enumerate() {
        commands
            .spawn((
                TankVisualRoot,
                WheelVisual { index: i },
                Transform::from_translation(to_bevy_vec(w.world_center)),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(tire_mesh.clone()),
                    MeshMaterial3d(mats.rubber.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                parent.spawn((
                    Mesh3d(rim_mesh.clone()),
                    MeshMaterial3d(mats.wheel_hub.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                parent.spawn((
                    Mesh3d(hub_cap_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                if rg.wheel_bolts >= 4 {
                    let spokes = (rg.wheel_bolts / 2).min(4);
                    for k in 0..spokes {
                        let a = k as f32 * (PI / spokes as f32);
                        parent.spawn((
                            Mesh3d(spoke_mesh.clone()),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_rotation(Quat::from_rotation_x(a)),
                        ));
                    }
                    for k in 0..rg.wheel_bolts {
                        let a = k as f32 * (TAU / rg.wheel_bolts as f32);
                        parent.spawn((
                            Mesh3d(bolt_mesh.clone()),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_xyz(0.0, a.sin() * rim_r * 0.64, a.cos() * rim_r * 0.64)
                                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                    }
                }
            });
    }

    // -------------------------------------------------------------------------
    // 5. CONFIG-DRIVEN ARTICULATED TRACKS
    // -------------------------------------------------------------------------
    spawn_articulated_tracks(commands, meshes, &mats.track, bp);
}

/// Build a parametric 3D tank hull mesh from `HullShapeConfig` with clean sponsons,
/// sloped upper/lower glacis, and rear transom.
fn build_hull_mesh_from_config(w: f32, h: f32, l: f32, hs: &HullShapeConfig) -> Mesh {
    let hw_top = w * 0.5;
    let hw_bot = hw_top * hs.belly_width_ratio;
    let hh = h * 0.5;
    let hl = l * 0.5;

    // 6-vertex side profile in (y, z, half_width):
    // Narrower at the lower belly so tracks fit cleanly beneath the upper sponsons!
    let nose_y = hs.front_nose_height * h;
    let ufp_top_z = (-hl + l * hs.front_upper_slope).min(0.0);
    let lfp_bot_z = (-hl + l * hs.front_lower_tuck).min(0.0);
    let rear_top_y = hh - h * hs.rear_top_drop;
    let rear_bot_z = (hl - l * hs.rear_slope_tuck).max(0.0);

    let profile: [(f32, f32, f32); 6] = [
        (-hh, lfp_bot_z, hw_bot),      // 0: bottom front belly
        (nose_y, -hl, hw_top),         // 1: front glacis nose beak
        (hh, ufp_top_z, hw_top),       // 2: top of upper glacis
        (hh, hl * 0.92, hw_top),       // 3: rear deck edge
        (rear_top_y, hl, hw_top),      // 4: upper rear transom
        (-hh, rear_bot_z, hw_bot),     // 5: bottom rear belly
    ];

    build_variable_width_prism(&profile, 0.36)
}

/// Build a parametric 8-point faceted turret mesh from `TurretShapeConfig`.
fn build_turret_mesh_from_config(w: f32, h: f32, l: f32, ts: &TurretShapeConfig) -> Mesh {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let hl = l * 0.5;

    let front_hw = hw * ts.front_width_ratio;
    let rear_hw = hw * ts.rear_width_ratio;
    let cheek_z = ts.cheek_z_ratio * l;
    let mid_rear_z = (cheek_z + hl * 0.55).min(hl * 0.65);

    let bot_pts: [(f32, f32); 8] = [
        (-front_hw, -hl),
        (front_hw, -hl),
        (hw, cheek_z),
        (hw * 0.94, mid_rear_z),
        (rear_hw, hl),
        (-rear_hw, hl),
        (-hw * 0.94, mid_rear_z),
        (-hw, cheek_z),
    ];

    let s = ts.roof_taper;
    let top_pts: [(f32, f32); 8] = bot_pts.map(|(x, z)| (x * s, z * (0.94 + 0.06 * s)));

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let uv_scale = 0.42;

    let n = top_pts.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let b0 = Vec3::new(bot_pts[i].0, -hh, bot_pts[i].1);
        let b1 = Vec3::new(bot_pts[j].0, -hh, bot_pts[j].1);
        let t1 = Vec3::new(top_pts[j].0, hh, top_pts[j].1);
        let t0 = Vec3::new(top_pts[i].0, hh, top_pts[i].1);
        let mut norm = (b1 - b0).cross(t0 - b0).normalize_or(Vec3::Y);
        let mid = (b0 + b1 + t0 + t1) * 0.25;
        if norm.dot(Vec3::new(mid.x, 0.0, mid.z)) < 0.0 {
            norm = -norm;
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, b0, t0, t1, b1, norm, uv_scale);
        } else {
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, b0, b1, t1, t0, norm, uv_scale);
        }
    }

    let top_center = Vec3::new(0.0, hh, 0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = Vec3::new(top_pts[i].0, hh, top_pts[i].1);
        let p1 = Vec3::new(top_pts[j].0, hh, top_pts[j].1);
        push_tri_oriented(&mut positions, &mut normals, &mut uvs, &mut indices, top_center, p0, p1, Vec3::Y, uv_scale);
    }

    let bot_center = Vec3::new(0.0, -hh, 0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = Vec3::new(bot_pts[i].0, -hh, bot_pts[i].1);
        let p1 = Vec3::new(bot_pts[j].0, -hh, bot_pts[j].1);
        push_tri_oriented(&mut positions, &mut normals, &mut uvs, &mut indices, bot_center, p0, p1, Vec3::NEG_Y, uv_scale);
    }

    finalize_mesh(positions, normals, uvs, indices)
}

/// Build a closed symmetric hull mesh from a 2D (y, z, half_width) profile.
fn build_variable_width_prism(profile: &[(f32, f32, f32)], uv_scale: f32) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let n = profile.len();
    let mut cy = 0.0;
    let mut cz = 0.0;
    let mut avg_hw = 0.0;
    for &(y, z, hw) in profile {
        cy += y;
        cz += z;
        avg_hw += hw;
    }
    cy /= n as f32;
    cz /= n as f32;
    avg_hw /= n as f32;

    // Perimeter faces (glacis, top deck, rear, belly)
    for i in 0..n {
        let j = (i + 1) % n;
        let (y0, z0, hw0) = profile[i];
        let (y1, z1, hw1) = profile[j];
        let a = Vec3::new(-hw0, y0, z0);
        let b = Vec3::new(hw0, y0, z0);
        let c = Vec3::new(hw1, y1, z1);
        let d = Vec3::new(-hw1, y1, z1);

        let mid = Vec3::new(0.0, (y0 + y1) * 0.5 - cy, (z0 + z1) * 0.5 - cz);
        let mut norm = (b - a).cross(d - a).normalize_or(Vec3::Y);
        if norm.dot(mid) < 0.0 {
            norm = -norm;
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, a, d, c, b, norm, uv_scale);
        } else {
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, a, b, c, d, norm, uv_scale);
        }
    }

    // Left (-X) and Right (+X) tapered side faces
    for side in [-1.0_f32, 1.0] {
        let center = Vec3::new(side * avg_hw, cy, cz);
        let outward_hint = Vec3::new(side, 0.0, 0.0);
        for i in 0..n {
            let j = (i + 1) % n;
            let p0 = Vec3::new(side * profile[i].2, profile[i].0, profile[i].1);
            let p1 = Vec3::new(side * profile[j].2, profile[j].0, profile[j].1);
            let mut tri_n = (p0 - center).cross(p1 - center).normalize_or(outward_hint);
            if tri_n.dot(outward_hint) < 0.0 {
                tri_n = -tri_n;
            }
            push_tri_oriented(
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
                center,
                p0,
                p1,
                tri_n,
                uv_scale,
            );
        }
    }

    finalize_mesh(positions, normals, uvs, indices)
}

fn push_quad(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    normal: Vec3,
    uv_scale: f32,
) {
    let base = positions.len() as u32;
    let w = (p1 - p0).length() * uv_scale;
    let h = (p3 - p0).length() * uv_scale;
    for (p, uv) in [
        (p0, [0.0, 0.0]),
        (p1, [w, 0.0]),
        (p2, [w, h]),
        (p3, [0.0, h]),
    ] {
        positions.push(p.to_array());
        normals.push(normal.to_array());
        uvs.push(uv);
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_tri_oriented(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    desired_normal: Vec3,
    uv_scale: f32,
) {
    let computed = (b - a).cross(c - a);
    let (v0, v1, v2) = if computed.dot(desired_normal) >= 0.0 {
        (a, b, c)
    } else {
        (a, c, b)
    };
    let project_uv = |p: Vec3| -> [f32; 2] {
        if desired_normal.x.abs() > 0.6 {
            [p.z * uv_scale, p.y * uv_scale]
        } else if desired_normal.y.abs() > 0.6 {
            [p.x * uv_scale, p.z * uv_scale]
        } else {
            [p.x * uv_scale, p.y * uv_scale]
        }
    };
    let base = positions.len() as u32;
    for v in [v0, v1, v2] {
        positions.push(v.to_array());
        normals.push(desired_normal.to_array());
        uvs.push(project_uv(v));
    }
    indices.extend_from_slice(&[base, base + 1, base + 2]);
}

fn finalize_mesh(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

fn to_bevy_vec(v: glam::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_bevy_quat(q: glam::Quat) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}
