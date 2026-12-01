use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use tank_core::TankSimulation;

use crate::tracks::{TrackMaterials, spawn_articulated_tracks};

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
}

#[derive(Component)]
pub struct WhipAntenna {
    pub base_rot: Quat,
}

/// All PBR materials used to construct the detailed tank model.
#[derive(Clone)]
pub struct TankMaterials {
    pub hull: Handle<StandardMaterial>,
    pub turret: Handle<StandardMaterial>,
    pub barrel: Handle<StandardMaterial>,
    pub dark_steel: Handle<StandardMaterial>,
    pub rubber: Handle<StandardMaterial>,
    pub wheel_hub: Handle<StandardMaterial>,
    pub grille: Handle<StandardMaterial>,
    pub optics_glass: Handle<StandardMaterial>,
    pub headlight_glow: Handle<StandardMaterial>,
    pub taillight_glow: Handle<StandardMaterial>,
    pub canvas_tarp: Handle<StandardMaterial>,
    pub track: TrackMaterials,
}

pub fn spawn_detailed_tank(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &TankMaterials,
    sim: &TankSimulation,
) {
    let bp = &sim.blueprint;
    let hw = bp.hull_width;
    let hh = bp.hull_height;
    let hl = bp.hull_length;
    let track_x = bp.track_center_x();
    let end_z = hl * 0.455;
    let end_y = -hh * 0.22;
    let sprocket_r = bp.wheel_radius * 0.88;
    let idler_r = bp.wheel_radius * 0.82;

    // -------------------------------------------------------------------------
    // 1. SCULPTED SLOPED MBT HULL + FINE DETAILS
    // -------------------------------------------------------------------------
    let hull_mesh = meshes.add(build_sloped_hull_mesh(hw, hh, hl));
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
            // Segmented modular ballistic side skirts (6 panels per side + front ERA panels)
            let num_panels = 6;
            let total_skirt_len = hl * 0.92;
            let panel_len = total_skirt_len / num_panels as f32 - 0.035;
            let skirt_h = hh * 0.44;
            let skirt_panel_mesh = meshes.add(Cuboid::new(0.085, skirt_h, panel_len));
            let skirt_era_mesh = meshes.add(Cuboid::new(0.11, skirt_h * 0.78, panel_len * 0.88));
            let mudflap_mesh = meshes.add(Cuboid::new(bp.track_width * 1.04, 0.24, 0.06));

            // Front & rear tow shackles
            let shackle_mesh = meshes.add(Cuboid::new(0.11, 0.14, 0.22));
            let headlight_box = meshes.add(Cuboid::new(0.18, 0.14, 0.18));
            let headlight_lens = meshes.add(Cylinder::new(0.055, 0.03));
            let taillight_lens = meshes.add(Cuboid::new(0.14, 0.07, 0.04));

            // Tow cable segments along hull sponson tops
            let cable_mesh = meshes.add(Cylinder::new(0.022, hl * 0.42));

            // Return rollers (3 per side)
            let return_roller_mesh = meshes.add(Cylinder::new(bp.wheel_radius * 0.34, bp.track_width * 0.78));

            for side in [-1.0_f32, 1.0] {
                let skirt_x = side * (track_x + bp.track_width * 0.52);

                // Side skirt panels
                for p in 0..num_panels {
                    let frac = (p as f32 + 0.5) / num_panels as f32;
                    let pz = -total_skirt_len * 0.5 + frac * total_skirt_len;
                    let is_front_heavy = p < 2;
                    let (mesh_h, mat_h) = if is_front_heavy {
                        (skirt_era_mesh.clone(), mats.turret.clone())
                    } else {
                        (skirt_panel_mesh.clone(), mats.hull.clone())
                    };
                    parent.spawn((
                        Mesh3d(mesh_h),
                        MeshMaterial3d(mat_h),
                        Transform::from_xyz(skirt_x, -hh * 0.16, pz),
                    ));
                }

                // Rubber front & rear mudflaps
                parent.spawn((
                    Mesh3d(mudflap_mesh.clone()),
                    MeshMaterial3d(mats.rubber.clone()),
                    Transform::from_xyz(side * track_x, -hh * 0.08, -hl * 0.495)
                        .with_rotation(Quat::from_rotation_x(-0.28)),
                ));
                parent.spawn((
                    Mesh3d(mudflap_mesh.clone()),
                    MeshMaterial3d(mats.rubber.clone()),
                    Transform::from_xyz(side * track_x, -hh * 0.08, hl * 0.495)
                        .with_rotation(Quat::from_rotation_x(0.24)),
                ));

                // Armored headlights with glowing warm lens
                let hl_x = side * (hw * 0.42);
                let hl_y = hh * 0.36;
                let hl_z = -hl * 0.44;
                parent.spawn((
                    Mesh3d(headlight_box.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(hl_x, hl_y, hl_z),
                ));
                parent.spawn((
                    Mesh3d(headlight_lens.clone()),
                    MeshMaterial3d(mats.headlight_glow.clone()),
                    Transform::from_xyz(hl_x, hl_y, hl_z - 0.09)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));

                // Rear convoy tail lights
                parent.spawn((
                    Mesh3d(taillight_lens.clone()),
                    MeshMaterial3d(mats.taillight_glow.clone()),
                    Transform::from_xyz(side * hw * 0.40, hh * 0.30, hl * 0.495),
                ));

                // Front & rear tow shackles
                parent.spawn((
                    Mesh3d(shackle_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(side * hw * 0.30, -hh * 0.08, -hl * 0.50),
                ));
                parent.spawn((
                    Mesh3d(shackle_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(side * hw * 0.30, -hh * 0.05, hl * 0.50),
                ));

                // Braided steel tow cable laid on hull side deck
                parent.spawn((
                    Mesh3d(cable_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(side * (hw * 0.46), hh * 0.51, hl * 0.05)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));

                // Upper return rollers supporting the top track run
                for r_idx in 0..3 {
                    let rz = -hl * 0.26 + r_idx as f32 * (hl * 0.26);
                    parent.spawn((
                        Mesh3d(return_roller_mesh.clone()),
                        MeshMaterial3d(mats.rubber.clone()),
                        Transform::from_xyz(side * track_x, end_y + sprocket_r * 0.58, rz)
                            .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                    ));
                }

                // Front idler wheel (with central tensioner cap)
                let idler_mesh = meshes.add(Cylinder::new(idler_r, bp.track_width * 0.82));
                let idler_cap = meshes.add(Cylinder::new(idler_r * 0.42, bp.track_width * 0.96));
                parent
                    .spawn((
                        SprocketVisual { is_left: side < 0.0 },
                        Transform::from_xyz(side * track_x, end_y + 0.04, -end_z),
                        Visibility::default(),
                    ))
                    .with_children(|id| {
                        id.spawn((
                            Mesh3d(idler_mesh),
                            MeshMaterial3d(mats.wheel_hub.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                        id.spawn((
                            Mesh3d(idler_cap),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                    });

                // Rear toothed drive sprocket (hub + 12 radial teeth)
                let sprocket_drum = meshes.add(Cylinder::new(sprocket_r * 0.88, bp.track_width * 0.88));
                let tooth_mesh = meshes.add(Cuboid::new(bp.track_width * 0.94, 0.055, 0.10));
                parent
                    .spawn((
                        SprocketVisual { is_left: side < 0.0 },
                        Transform::from_xyz(side * track_x, end_y + 0.02, end_z),
                        Visibility::default(),
                    ))
                    .with_children(|sp| {
                        sp.spawn((
                            Mesh3d(sprocket_drum),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                        ));
                        for t in 0..12 {
                            let ang = t as f32 * (TAU / 12.0);
                            sp.spawn((
                                Mesh3d(tooth_mesh.clone()),
                                MeshMaterial3d(mats.dark_steel.clone()),
                                Transform::from_xyz(
                                    0.0,
                                    ang.sin() * sprocket_r * 0.94,
                                    ang.cos() * sprocket_r * 0.94,
                                )
                                .with_rotation(Quat::from_rotation_x(-ang)),
                            ));
                        }
                    });
            }

            // Upper glacis ERA reactive armor bricks (row of 6 sloped blocks)
            let era_w = (hw * 0.72) / 6.0 - 0.03;
            let era_brick = meshes.add(Cuboid::new(era_w, 0.09, 0.34));
            for i in 0..6 {
                let ex = -hw * 0.36 + (i as f32 + 0.5) * (hw * 0.72 / 6.0);
                parent.spawn((
                    Mesh3d(era_brick.clone()),
                    MeshMaterial3d(mats.turret.clone()),
                    Transform::from_xyz(ex, hh * 0.24, -hl * 0.40)
                        .with_rotation(Quat::from_rotation_x(0.46)),
                ));
            }

            // Driver's hatch & armored 3-periscope hood on front deck
            let driver_hatch = meshes.add(Cylinder::new(0.28, 0.07));
            let periscope_hood = meshes.add(Cuboid::new(0.36, 0.09, 0.14));
            parent.spawn((
                Mesh3d(driver_hatch),
                MeshMaterial3d(mats.hull.clone()),
                Transform::from_xyz(-hw * 0.18, hh * 0.51, -hl * 0.25),
            ));
            parent.spawn((
                Mesh3d(periscope_hood),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(-hw * 0.18, hh * 0.54, -hl * 0.31),
            ));

            // Rear engine deck louvered radiator grilles + twin armored exhausts + rear fuel drums
            let grille_mesh = meshes.add(Cuboid::new(hw * 0.34, 0.045, hl * 0.24));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(grille_mesh.clone()),
                    MeshMaterial3d(mats.grille.clone()),
                    Transform::from_xyz(side * hw * 0.22, hh * 0.51, hl * 0.31),
                ));
            }
            // Twin rear exhaust outlets
            let exhaust_pipe = meshes.add(Cylinder::new(0.085, 0.26));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(exhaust_pipe.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(side * hw * 0.28, hh * 0.32, hl * 0.48)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2 + 0.18)),
                ));
            }
            // External rear auxiliary fuel drums
            let drum_mesh = meshes.add(Cylinder::new(0.19, 0.68));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(drum_mesh.clone()),
                    MeshMaterial3d(mats.hull.clone()),
                    Transform::from_xyz(side * hw * 0.24, hh * 0.12, hl * 0.53)
                        .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
            }
        });

    // -------------------------------------------------------------------------
    // 2. SCULPTED COMPOSITE WEDGE TURRET + OPTICS + MG + SMOKE LAUNCHERS + BASKET
    // -------------------------------------------------------------------------
    let (turret_pos, turret_rot) = sim.turret_pose();
    let tw = bp.turret_width;
    let th = bp.turret_height;
    let tl = bp.turret_length;
    let turret_mesh = meshes.add(build_wedge_turret_mesh(tw, th, tl));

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
            // Gun mantlet armor block + rubber dust cover
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(tw * 0.34, th * 0.62, 0.36))),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(0.0, 0.0, -tl * 0.44),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(tw * 0.24, th * 0.46, 0.22))),
                MeshMaterial3d(mats.rubber.clone()),
                Transform::from_xyz(0.0, 0.0, -tl * 0.50),
            ));

            // Commander's armored cupola with 6 vision blocks & hinged hatch
            let cup_x = tw * 0.23;
            let cup_y = th * 0.5;
            let cup_z = tl * 0.08;
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.32, 0.16))),
                MeshMaterial3d(mats.hull.clone()),
                Transform::from_xyz(cup_x, cup_y + 0.07, cup_z),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.28, 0.05))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(cup_x, cup_y + 0.165, cup_z),
            ));
            let vision_block = meshes.add(Cuboid::new(0.11, 0.06, 0.06));
            for v in 0..6 {
                let a = v as f32 * (TAU / 6.0);
                parent.spawn((
                    Mesh3d(vision_block.clone()),
                    MeshMaterial3d(mats.optics_glass.clone()),
                    Transform::from_xyz(
                        cup_x + a.sin() * 0.30,
                        cup_y + 0.10,
                        cup_z + a.cos() * 0.30,
                    )
                    .with_rotation(Quat::from_rotation_y(a)),
                ));
            }

            // Loader's hatch on left turret roof
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.25, 0.07))),
                MeshMaterial3d(mats.hull.clone()),
                Transform::from_xyz(-tw * 0.22, cup_y + 0.03, tl * 0.10),
            ));

            // Pintle-mounted 12.7mm Heavy Machine Gun next to commander's cupola
            let mg_x = cup_x + 0.12;
            let mg_y = cup_y + 0.32;
            let mg_z = cup_z - 0.16;
            // Pintle post
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.025, 0.22))),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(mg_x, cup_y + 0.20, mg_z),
            ));
            // MG Receiver
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.09, 0.11, 0.42))),
                MeshMaterial3d(mats.barrel.clone()),
                Transform::from_xyz(mg_x, mg_y, mg_z - 0.06),
            ));
            // MG Heavy Barrel
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.018, 0.85))),
                MeshMaterial3d(mats.barrel.clone()),
                Transform::from_xyz(mg_x, mg_y + 0.01, mg_z - 0.65)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // MG Ammo Box
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.11, 0.18, 0.24))),
                MeshMaterial3d(mats.hull.clone()),
                Transform::from_xyz(mg_x - 0.10, mg_y - 0.03, mg_z - 0.06),
            ));

            // Gunner's Primary Sight (GPS) armored doghouse on front-right roof
            let gps_x = tw * 0.24;
            let gps_y = cup_y + 0.13;
            let gps_z = -tl * 0.24;
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.32, 0.24, 0.38))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(gps_x, gps_y, gps_z),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.22, 0.15, 0.04))),
                MeshMaterial3d(mats.optics_glass.clone()),
                Transform::from_xyz(gps_x, gps_y, gps_z - 0.18),
            ));

            // Commander's Independent Thermal Viewer (CITV) panoramic periscope on front-left roof
            let citv_x = -tw * 0.23;
            let citv_z = -tl * 0.14;
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.14, 0.26))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(citv_x, cup_y + 0.14, citv_z),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.15, 0.10, 0.06))),
                MeshMaterial3d(mats.optics_glass.clone()),
                Transform::from_xyz(citv_x, cup_y + 0.18, citv_z - 0.12),
            ));

            // 2x4 Smoke Grenade Dischargers on turret cheeks
            let tube_mesh = meshes.add(Cylinder::new(0.042, 0.26));
            let mount_mesh = meshes.add(Cuboid::new(0.12, 0.10, 0.28));
            for side in [-1.0_f32, 1.0] {
                let bx = side * (tw * 0.48);
                let by = th * 0.10;
                let bz = -tl * 0.16;
                parent.spawn((
                    Mesh3d(mount_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(bx, by, bz),
                ));
                for k in 0..4 {
                    let yaw_fan = side * (0.28 + k as f32 * 0.11);
                    let pitch_up = 0.58 + (k % 2) as f32 * 0.14;
                    parent.spawn((
                        Mesh3d(tube_mesh.clone()),
                        MeshMaterial3d(mats.dark_steel.clone()),
                        Transform::from_xyz(
                            bx + side * 0.07,
                            by + 0.04 + (k % 2) as f32 * 0.05,
                            bz - 0.10 + k as f32 * 0.065,
                        )
                        .with_rotation(
                            Quat::from_rotation_y(-yaw_fan)
                                * Quat::from_rotation_x(FRAC_PI_2 - pitch_up),
                        ),
                    ));
                }
            }

            // Rear turret bustle stowage basket + rolled tarp & gear
            let basket_z = tl * 0.54;
            let basket_w = tw * 0.78;
            let basket_d = 0.42;
            let rail_mesh_x = meshes.add(Cylinder::new(0.018, basket_w));
            let rail_mesh_z = meshes.add(Cylinder::new(0.018, basket_d));
            let post_mesh = meshes.add(Cylinder::new(0.018, th * 0.48));
            // Back rails
            for dy in [-th * 0.12, th * 0.24] {
                parent.spawn((
                    Mesh3d(rail_mesh_x.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(0.0, dy, basket_z + basket_d * 0.5)
                        .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
            }
            for side in [-1.0_f32, 1.0] {
                for dy in [-th * 0.12, th * 0.24] {
                    parent.spawn((
                        Mesh3d(rail_mesh_z.clone()),
                        MeshMaterial3d(mats.dark_steel.clone()),
                        Transform::from_xyz(side * basket_w * 0.5, dy, basket_z)
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    ));
                }
                parent.spawn((
                    Mesh3d(post_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(side * basket_w * 0.5, th * 0.06, basket_z + basket_d * 0.5),
                ));
            }
            // Rolled olive canvas tarp inside bustle basket
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.13, basket_w * 0.62))),
                MeshMaterial3d(mats.canvas_tarp.clone()),
                Transform::from_xyz(-basket_w * 0.12, th * 0.05, basket_z + 0.02)
                    .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            ));
            // Steel ammo/tool box inside basket
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.32, 0.22, 0.26))),
                MeshMaterial3d(mats.hull.clone()),
                Transform::from_xyz(basket_w * 0.28, th * 0.04, basket_z + 0.02),
            ));

            // Dual flexible whip antennas at rear turret corners
            let antenna_len = 2.05;
            let antenna_mesh = meshes.add(Cylinder::new(0.009, antenna_len));
            let antenna_base = meshes.add(Cylinder::new(0.032, 0.11));
            for side in [-1.0_f32, 1.0] {
                let ax = side * tw * 0.36;
                let az = tl * 0.42;
                let base_rot = Quat::from_rotation_z(-side * 0.05) * Quat::from_rotation_x(0.06);
                parent.spawn((
                    Mesh3d(antenna_base.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(ax, cup_y + 0.04, az),
                ));
                parent
                    .spawn((
                        WhipAntenna { base_rot },
                        Transform::from_xyz(ax, cup_y + 0.08, az).with_rotation(base_rot),
                        Visibility::default(),
                    ))
                    .with_children(|ant| {
                        ant.spawn((
                            Mesh3d(antenna_mesh.clone()),
                            MeshMaterial3d(mats.dark_steel.clone()),
                            Transform::from_xyz(0.0, antenna_len * 0.5, 0.0),
                        ));
                    });
            }
        });

    // -------------------------------------------------------------------------
    // 3. DETAILED MULTI-STAGE MAIN GUN BARREL (Thermal Sleeve + Bore Evacuator + MRS)
    // -------------------------------------------------------------------------
    let (pivot_pos, gun_rot) = sim.gun_pivot_pose();
    let barrel_r = (bp.gun_caliber_mm / 1000.0 * 0.62).clamp(0.045, 0.13);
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
            // Heavy armored breech collar at mantlet
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 1.48, bl * 0.13))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(0.0, 0.0, -bl * 0.065)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // Rear thermal sleeve
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 1.15, bl * 0.34))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(0.0, 0.0, -bl * 0.28)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // Bore evacuator (fume extractor) with clamping rings
            let fe_z = -bl * 0.49;
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 1.62, bl * 0.14))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(0.0, 0.0, fe_z)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            let clamp_mesh = meshes.add(Cylinder::new(barrel_r * 1.67, 0.045));
            for dz in [-bl * 0.065, bl * 0.065] {
                parent.spawn((
                    Mesh3d(clamp_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_xyz(0.0, 0.0, fe_z + dz)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                ));
            }
            // Forward barrel thermal shroud
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 0.98, bl * 0.34))),
                MeshMaterial3d(mats.turret.clone()),
                Transform::from_xyz(0.0, 0.0, -bl * 0.72)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // Exposed parkerized gunmetal muzzle section + bore darkening
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 0.90, bl * 0.14))),
                MeshMaterial3d(mats.barrel.clone()),
                Transform::from_xyz(0.0, 0.0, -bl * 0.93)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // Muzzle collar ring
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(barrel_r * 1.12, 0.08))),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(0.0, 0.0, -bl + 0.04)
                    .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
            ));
            // Muzzle Reference Sensor (MRS) mast on barrel tip
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.028, 0.13, 0.04))),
                MeshMaterial3d(mats.dark_steel.clone()),
                Transform::from_xyz(0.0, barrel_r * 1.1 + 0.055, -bl + 0.08),
            ));
        });

    // -------------------------------------------------------------------------
    // 4. DETAILED DUAL-RIM ROADWHEELS WITH RUBBER TIRES, HUB CAPS & LUG BOLTS
    // -------------------------------------------------------------------------
    let r = bp.wheel_radius;
    let tw_w = bp.track_width;
    let tire_mesh = meshes.add(Cylinder::new(r, tw_w * 0.86));
    let rim_dish_mesh = meshes.add(Cylinder::new(r * 0.78, tw_w * 0.90));
    let hub_cap_mesh = meshes.add(Cylinder::new(r * 0.30, tw_w * 0.98));
    let bolt_mesh = meshes.add(Cylinder::new(r * 0.075, tw_w * 0.94));
    let spoke_rib_mesh = meshes.add(Cuboid::new(tw_w * 0.91, r * 1.38, r * 0.11));

    for (i, w) in sim.wheels.iter().enumerate() {
        commands
            .spawn((
                TankVisualRoot,
                WheelVisual { index: i },
                Transform::from_translation(to_bevy_vec(w.world_center)),
                Visibility::default(),
            ))
            .with_children(|parent| {
                // Outer vulcanized black rubber tire
                parent.spawn((
                    Mesh3d(tire_mesh.clone()),
                    MeshMaterial3d(mats.rubber.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                // Inner painted steel wheel rim
                parent.spawn((
                    Mesh3d(rim_dish_mesh.clone()),
                    MeshMaterial3d(mats.wheel_hub.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                // Central armored bearing hub cap
                parent.spawn((
                    Mesh3d(hub_cap_mesh.clone()),
                    MeshMaterial3d(mats.dark_steel.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                ));
                // 3 structural cross ribs (6-spoke star pattern)
                for k in 0..3 {
                    let a = k as f32 * (PI / 3.0);
                    parent.spawn((
                        Mesh3d(spoke_rib_mesh.clone()),
                        MeshMaterial3d(mats.dark_steel.clone()),
                        Transform::from_rotation(Quat::from_rotation_x(a)),
                    ));
                }
                // 6 lug bolts around hub cap
                for k in 0..6 {
                    let a = k as f32 * (TAU / 6.0);
                    parent.spawn((
                        Mesh3d(bolt_mesh.clone()),
                        MeshMaterial3d(mats.dark_steel.clone()),
                        Transform::from_xyz(0.0, a.sin() * r * 0.52, a.cos() * r * 0.52)
                            .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                    ));
                }
            });
    }

    // -------------------------------------------------------------------------
    // 5. ARTICULATED ANIMATED TRACK LINKS (LEFT & RIGHT)
    // -------------------------------------------------------------------------
    spawn_articulated_tracks(commands, meshes, &mats.track, bp);
}

/// Build a sculpted modern MBT hull mesh (sloped upper glacis, angled lower glacis,
/// overhanging sponsons, slightly tapered rear transom) with crisp flat normals, UVs, and tangents.
fn build_sloped_hull_mesh(w: f32, h: f32, l: f32) -> Mesh {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let hl = l * 0.5;

    // 2D side-profile polygon in (y, z) going counter-clockwise when viewed from +X:
    // Front is -Z, Rear is +Z, Top is +Y, Bottom is -Y.
    let profile: [(f32, f32); 6] = [
        (-hh, -hl * 0.78),      // 0: bottom front belly
        (-hh * 0.06, -hl),      // 1: sharp front glacis beak
        (hh, -hl * 0.44),       // 2: top of upper glacis / driver deck
        (hh, hl * 0.96),        // 3: top rear engine deck
        (hh * 0.15, hl),        // 4: upper rear transom
        (-hh, hl * 0.88),       // 5: bottom rear belly
    ];

    build_extruded_prism_x(&profile, hw, 0.35)
}

/// Build a sculpted arrowhead/wedge composite MBT turret mesh (Leopard 2A5 / Abrams style)
/// with sloped front wedge cheeks, slightly tapered sides, and extended rear bustle.
fn build_wedge_turret_mesh(w: f32, h: f32, l: f32) -> Mesh {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let hl = l * 0.5;

    // Top and bottom 8-point octagonal footprints in (x, z), CCW from above:
    // Narrower wedge nose in front (-Z), widest at cheeks, slightly narrower rear bustle (+Z).
    let top_pts: [(f32, f32); 8] = [
        (-hw * 0.34, -hl * 0.92), // front-left nose
        (hw * 0.34, -hl * 0.92),  // front-right nose
        (hw * 0.88, -hl * 0.28),  // right wedge cheek
        (hw * 0.86, hl * 0.38),   // right mid-rear
        (hw * 0.74, hl * 0.96),   // right bustle corner
        (-hw * 0.74, hl * 0.96),  // left bustle corner
        (-hw * 0.86, hl * 0.38),  // left mid-rear
        (-hw * 0.88, -hl * 0.28), // left wedge cheek
    ];
    let bot_pts: [(f32, f32); 8] = [
        (-hw * 0.38, -hl),        // protruding lower wedge beak left
        (hw * 0.38, -hl),         // protruding lower wedge beak right
        (hw, -hl * 0.24),         // wider lower right cheek
        (hw * 0.96, hl * 0.42),   // lower right mid-rear
        (hw * 0.80, hl),          // lower right bustle
        (-hw * 0.80, hl),         // lower left bustle
        (-hw * 0.96, hl * 0.42),  // lower left mid-rear
        (-hw, -hl * 0.24),        // wider lower left cheek
    ];

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let uv_scale = 0.42;

    // Side quads around the 8 edges
    let n = top_pts.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let b0 = Vec3::new(bot_pts[i].0, -hh, bot_pts[i].1);
        let b1 = Vec3::new(bot_pts[j].0, -hh, bot_pts[j].1);
        let t1 = Vec3::new(top_pts[j].0, hh, top_pts[j].1);
        let t0 = Vec3::new(top_pts[i].0, hh, top_pts[i].1);
        // Ensure outward normal
        let e1 = b1 - b0;
        let e2 = t0 - b0;
        let mut norm = e1.cross(e2).normalize_or(Vec3::Y);
        let mid = (b0 + b1 + t0 + t1) * 0.25;
        if norm.dot(Vec3::new(mid.x, 0.0, mid.z)) < 0.0 {
            norm = -norm;
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, b0, t0, t1, b1, norm, uv_scale);
        } else {
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, b0, b1, t1, t0, norm, uv_scale);
        }
    }

    // Top roof fan (normal +Y)
    let top_center = Vec3::new(0.0, hh, 0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = Vec3::new(top_pts[i].0, hh, top_pts[i].1);
        let p1 = Vec3::new(top_pts[j].0, hh, top_pts[j].1);
        push_tri_oriented(&mut positions, &mut normals, &mut uvs, &mut indices, top_center, p0, p1, Vec3::Y, uv_scale);
    }

    // Bottom cap fan (normal -Y)
    let bot_center = Vec3::new(0.0, -hh, 0.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let p0 = Vec3::new(bot_pts[i].0, -hh, bot_pts[i].1);
        let p1 = Vec3::new(bot_pts[j].0, -hh, bot_pts[j].1);
        push_tri_oriented(&mut positions, &mut normals, &mut uvs, &mut indices, bot_center, p0, p1, Vec3::NEG_Y, uv_scale);
    }

    finalize_mesh(positions, normals, uvs, indices)
}

/// Extrude a 2D convex polygon in (y, z) along X in [-half_w, +half_w].
fn build_extruded_prism_x(profile: &[(f32, f32)], half_w: f32, uv_scale: f32) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let n = profile.len();
    let mut cy = 0.0;
    let mut cz = 0.0;
    for &(y, z) in profile {
        cy += y;
        cz += z;
    }
    cy /= n as f32;
    cz /= n as f32;

    // Perimeter faces (glacis, top deck, rear, belly)
    for i in 0..n {
        let j = (i + 1) % n;
        let (y0, z0) = profile[i];
        let (y1, z1) = profile[j];
        let a = Vec3::new(-half_w, y0, z0);
        let b = Vec3::new(half_w, y0, z0);
        let c = Vec3::new(half_w, y1, z1);
        let d = Vec3::new(-half_w, y1, z1);

        let mid = Vec3::new(0.0, (y0 + y1) * 0.5 - cy, (z0 + z1) * 0.5 - cz);
        let mut norm = (b - a).cross(d - a).normalize_or(Vec3::Y);
        if norm.dot(mid) < 0.0 {
            norm = -norm;
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, a, d, c, b, norm, uv_scale);
        } else {
            push_quad(&mut positions, &mut normals, &mut uvs, &mut indices, a, b, c, d, norm, uv_scale);
        }
    }

    // Left (-X) and Right (+X) hull side caps
    for (x_val, desired_n) in [(-half_w, Vec3::NEG_X), (half_w, Vec3::X)] {
        let center = Vec3::new(x_val, cy, cz);
        for i in 0..n {
            let j = (i + 1) % n;
            let p0 = Vec3::new(x_val, profile[i].0, profile[i].1);
            let p1 = Vec3::new(x_val, profile[j].0, profile[j].1);
            push_tri_oriented(&mut positions, &mut normals, &mut uvs, &mut indices, center, p0, p1, desired_n, uv_scale);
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
        if desired_normal.x.abs() > 0.7 {
            [p.z * uv_scale, p.y * uv_scale]
        } else if desired_normal.y.abs() > 0.7 {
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
