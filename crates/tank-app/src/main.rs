use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::PathBuf;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use tank_core::{
    ControlInput, ObstacleKind, PenetrationOutcome, PenetratorMaterial, ProvingGround,
    ShellBlueprint, ShellType, ShotReport, TankBlueprint, TankSimulation, sim::FIXED_DT,
};

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.54, 0.66, 0.78)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Tank Simulator — Proving Ground".into(),
                resolution: (1280, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, setup_scene)
        .add_systems(
            Update,
            (
                handle_cursor_mode,
                handle_rebuild_requests,
                update_camera_and_aim,
                step_simulation,
                sync_tank_visuals,
                sync_projectiles_and_effects,
                project_gun_reticle,
            )
                .chain(),
        )
        .add_systems(EguiPrimaryContextPass, ui_system)
        .run();
}

#[derive(Resource)]
struct SimResource {
    sim: TankSimulation,
    accumulator: f32,
    last_report: Option<ShotReport>,
    shots_fired: u32,
    penetrations: u32,
    ricochets: u32,
    lrf_distance: Option<f32>,
    lrf_target: Option<String>,
    aim_world_point: Option<Vec3>,
    /// Projected viewport position (logical px) of where the actual gun barrel is pointing.
    gun_screen_pos: Option<Vec2>,
    /// Suppress firing on the exact frame we click to lock the cursor.
    suppress_fire_frame: bool,
}

#[derive(Resource)]
struct BuilderState {
    draft: TankBlueprint,
    show_builder: bool,
    pending_rebuild: Option<RebuildAction>,
    saved_files: Vec<String>,
    status_msg: Option<String>,
}

#[derive(Clone, Copy)]
enum RebuildAction {
    RebuildInPlace,
    ResetToSpawn,
}

#[derive(Resource)]
struct CameraRig {
    yaw: f32,
    pitch: f32,
    distance: f32,
    focus: Vec3,
    sniper_mode: bool,
    sniper_fov_deg: f32,
    tp_zoom_active: bool,
    cursor_locked: bool,
}

#[derive(Resource)]
struct SharedAssets {
    hull_mat: Handle<StandardMaterial>,
    turret_mat: Handle<StandardMaterial>,
    barrel_mat: Handle<StandardMaterial>,
    wheel_mat: Handle<StandardMaterial>,
    wheel_hub_mat: Handle<StandardMaterial>,
    track_mat: Handle<StandardMaterial>,
    tracer_mesh: Handle<Mesh>,
    tracer_mat: Handle<StandardMaterial>,
    muzzle_flash_mesh: Handle<Mesh>,
    muzzle_flash_mat: Handle<StandardMaterial>,
    impact_mesh: Handle<Mesh>,
    impact_pen_mat: Handle<StandardMaterial>,
    impact_ricochet_mat: Handle<StandardMaterial>,
    impact_nonpen_mat: Handle<StandardMaterial>,
    spall_mesh: Handle<Mesh>,
    spall_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct TankVisualRoot;

#[derive(Component)]
struct HullVisual;

#[derive(Component)]
struct TurretVisual;

#[derive(Component)]
struct BarrelVisual;

#[derive(Component)]
struct WheelVisual {
    index: usize,
}

#[derive(Component)]
struct TrackSegmentVisual {
    is_left: bool,
    seg_index: usize,
}

#[derive(Component)]
struct ProjectileVisual {
    id: u64,
}

#[derive(Component)]
struct TimedEffectVisual {
    ttl: f32,
    max_ttl: f32,
    shrink: bool,
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let blueprint = TankBlueprint::modern_mbt();
    let ground = ProvingGround::standard();
    let sim = TankSimulation::new(blueprint.clone(), ground.clone());

    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.84, 0.88, 0.94),
        brightness: 340.0,
        ..default()
    });

    commands.spawn((
        DirectionalLight {
            illuminance: 22_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(35.0, 55.0, 30.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let shared = SharedAssets {
        hull_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.27, 0.32, 0.24),
            metallic: 0.25,
            perceptual_roughness: 0.68,
            ..default()
        }),
        turret_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.24, 0.29, 0.21),
            metallic: 0.30,
            perceptual_roughness: 0.62,
            ..default()
        }),
        barrel_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.18, 0.16),
            metallic: 0.55,
            perceptual_roughness: 0.45,
            ..default()
        }),
        wheel_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.13, 0.14),
            metallic: 0.18,
            perceptual_roughness: 0.86,
            ..default()
        }),
        wheel_hub_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.38, 0.41, 0.34),
            metallic: 0.40,
            perceptual_roughness: 0.52,
            ..default()
        }),
        track_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.09, 0.09, 0.10),
            metallic: 0.45,
            perceptual_roughness: 0.78,
            ..default()
        }),
        tracer_mesh: meshes.add(Capsule3d::new(0.045, 0.95)),
        tracer_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.45),
            emissive: LinearRgba::new(14.0, 7.5, 1.8, 1.0),
            ..default()
        }),
        muzzle_flash_mesh: meshes.add(Sphere::new(0.38)),
        muzzle_flash_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.80, 0.35),
            emissive: LinearRgba::new(18.0, 10.0, 2.2, 1.0),
            ..default()
        }),
        impact_mesh: meshes.add(Sphere::new(0.16)),
        impact_pen_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.32, 0.12),
            emissive: LinearRgba::new(8.0, 2.2, 0.5, 1.0),
            ..default()
        }),
        impact_ricochet_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.82, 0.30),
            emissive: LinearRgba::new(7.0, 5.5, 1.0, 1.0),
            ..default()
        }),
        impact_nonpen_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.55, 0.56, 0.58),
            emissive: LinearRgba::new(1.2, 1.2, 1.3, 1.0),
            ..default()
        }),
        spall_mesh: meshes.add(Cylinder::new(0.018, 1.0)),
        spall_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.45, 0.18),
            emissive: LinearRgba::new(6.0, 2.2, 0.4, 1.0),
            ..default()
        }),
    };

    // Proving ground obstacles with muted, realistic industrial tones
    let ground_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.38, 0.39, 0.33),
        perceptual_roughness: 0.96,
        ..default()
    });
    let ramp_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.54, 0.55, 0.53),
        perceptual_roughness: 0.88,
        ..default()
    });
    let bump_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.46, 0.43, 0.37),
        perceptual_roughness: 0.92,
        ..default()
    });
    let target_rha_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.56, 0.24, 0.20),
        metallic: 0.55,
        perceptual_roughness: 0.48,
        ..default()
    });
    let target_comp_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.58, 0.42, 0.22),
        metallic: 0.50,
        perceptual_roughness: 0.45,
        ..default()
    });
    let target_era_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.36, 0.34, 0.44),
        metallic: 0.55,
        perceptual_roughness: 0.42,
        ..default()
    });

    for obs in &ground.obstacles {
        let mat = match obs.kind {
            ObstacleKind::Ground => ground_mat.clone(),
            ObstacleKind::ConcreteRamp | ObstacleKind::SideSlope => ramp_mat.clone(),
            ObstacleKind::Bump => bump_mat.clone(),
            ObstacleKind::TargetPlate => match obs.armor.map(|a| a.material) {
                Some(tank_core::ArmorMaterial::Composite) => target_comp_mat.clone(),
                Some(tank_core::ArmorMaterial::CompositeEra) => target_era_mat.clone(),
                _ => target_rha_mat.clone(),
            },
        };
        let size = obs.half_extents * 2.0;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(mat),
            Transform {
                translation: to_bevy_vec(obs.center),
                rotation: to_bevy_quat(obs.rotation),
                ..default()
            },
        ));
    }

    // Ground distance grid strips (10m spacing)
    let grid_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.33, 0.34, 0.29),
        perceptual_roughness: 0.98,
        ..default()
    });
    let strip_x_mesh = meshes.add(Cuboid::new(320.0, 0.01, 0.14));
    let strip_z_mesh = meshes.add(Cuboid::new(0.14, 0.01, 320.0));
    for i in -15..=15 {
        let offset = i as f32 * 10.0;
        commands.spawn((
            Mesh3d(strip_x_mesh.clone()),
            MeshMaterial3d(grid_mat.clone()),
            Transform::from_xyz(0.0, 0.006, offset),
        ));
        commands.spawn((
            Mesh3d(strip_z_mesh.clone()),
            MeshMaterial3d(grid_mat.clone()),
            Transform::from_xyz(offset, 0.006, 0.0),
        ));
    }

    spawn_tank_visuals(&mut commands, &mut meshes, &shared, &sim);

    let rig = CameraRig {
        yaw: 0.0,
        pitch: 0.20,
        distance: 11.5,
        focus: Vec3::new(0.0, 1.5, 0.0),
        sniper_mode: false,
        sniper_fov_deg: 15.0,
        tp_zoom_active: false,
        cursor_locked: false,
    };
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 60.0_f32.to_radians(),
            ..default()
        }),
        Transform::from_xyz(0.0, 4.5, 11.0).looking_at(rig.focus, Vec3::Y),
    ));

    let saved_files = list_saved_blueprints();
    commands.insert_resource(shared);
    commands.insert_resource(rig);
    commands.insert_resource(BuilderState {
        draft: blueprint,
        show_builder: true,
        pending_rebuild: None,
        saved_files,
        status_msg: None,
    });
    commands.insert_resource(SimResource {
        sim,
        accumulator: 0.0,
        last_report: None,
        shots_fired: 0,
        penetrations: 0,
        ricochets: 0,
        lrf_distance: None,
        lrf_target: None,
        aim_world_point: None,
        gun_screen_pos: None,
        suppress_fire_frame: false,
    });
}

fn handle_cursor_mode(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
    mut rig: ResMut<CameraRig>,
    mut sim_res: ResMut<SimResource>,
    mut cursor_options: Single<&mut CursorOptions>,
) {
    sim_res.suppress_fire_frame = false;

    let ui_wants_pointer = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
        .unwrap_or(false);
    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);

    // Release cursor for UI with Escape or LeftAlt
    if rig.cursor_locked
        && (keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::AltLeft))
    {
        rig.cursor_locked = false;
        cursor_options.grab_mode = CursorGrabMode::None;
        cursor_options.visible = true;
        return;
    }

    // Lock cursor for War Thunder mouse-aim when clicking on the 3D viewport
    if !rig.cursor_locked && !ui_wants_pointer && mouse_buttons.just_pressed(MouseButton::Left) {
        rig.cursor_locked = true;
        cursor_options.grab_mode = CursorGrabMode::Locked;
        cursor_options.visible = false;
        sim_res.suppress_fire_frame = true;
        return;
    }

    // Toggle gunner sight with LeftShift (War Thunder default) or V
    if !ui_wants_keyboard
        && (keys.just_pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::KeyV))
    {
        rig.sniper_mode = !rig.sniper_mode;
        if rig.sniper_mode {
            // Align sight yaw/pitch with current barrel direction on entry
            let (_, muzzle_dir) = sim_res.sim.muzzle_pose();
            let dir = to_bevy_vec(muzzle_dir).normalize_or(Vec3::NEG_Z);
            rig.yaw = (-dir.x).atan2(-dir.z);
            rig.pitch = (-dir.y).asin().clamp(-0.35, 0.25);
        }
    }
}

fn spawn_tank_visuals(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    shared: &SharedAssets,
    sim: &TankSimulation,
) {
    let bp = &sim.blueprint;

    let hull_mesh = meshes.add(Cuboid::new(bp.hull_width, bp.hull_height, bp.hull_length));
    let glacis_mesh = meshes.add(Cuboid::new(
        bp.hull_width * 0.92,
        bp.hull_height * 0.45,
        bp.hull_length * 0.22,
    ));
    let skirt_mesh = meshes.add(Cuboid::new(0.08, bp.hull_height * 0.38, bp.hull_length * 0.94));
    let end_wheel_r = bp.wheel_radius * 0.85;
    let end_wheel_mesh = meshes.add(Cylinder::new(end_wheel_r, bp.track_width * 0.95));
    let track_x = bp.track_center_x();
    let end_z = bp.hull_length * 0.45;
    let end_y = -bp.hull_height * 0.28;

    commands
        .spawn((
            TankVisualRoot,
            HullVisual,
            Mesh3d(hull_mesh),
            MeshMaterial3d(shared.hull_mat.clone()),
            Transform::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(glacis_mesh),
                MeshMaterial3d(shared.turret_mat.clone()),
                Transform::from_xyz(0.0, bp.hull_height * 0.15, -bp.hull_length * 0.42)
                    .with_rotation(Quat::from_rotation_x(0.45)),
            ));
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(skirt_mesh.clone()),
                    MeshMaterial3d(shared.hull_mat.clone()),
                    Transform::from_xyz(
                        side * (bp.hull_width * 0.5 + 0.02),
                        -bp.hull_height * 0.22,
                        0.0,
                    ),
                ));
                for z_pos in [-end_z, end_z] {
                    parent.spawn((
                        Mesh3d(end_wheel_mesh.clone()),
                        MeshMaterial3d(shared.wheel_hub_mat.clone()),
                        Transform::from_xyz(side * track_x, end_y, z_pos)
                            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    ));
                }
            }
        });

    let turret_mesh = meshes.add(Cuboid::new(
        bp.turret_width,
        bp.turret_height,
        bp.turret_length,
    ));
    let cupola_mesh = meshes.add(Cylinder::new(0.32, 0.20));
    commands
        .spawn((
            TankVisualRoot,
            TurretVisual,
            Mesh3d(turret_mesh),
            MeshMaterial3d(shared.turret_mat.clone()),
            Transform::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(cupola_mesh),
                MeshMaterial3d(shared.hull_mat.clone()),
                Transform::from_xyz(
                    bp.turret_width * 0.22,
                    bp.turret_height * 0.5 + 0.08,
                    bp.turret_length * 0.15,
                ),
            ));
        });

    let barrel_radius = (bp.gun_caliber_mm / 1000.0 * 0.65).clamp(0.045, 0.14);
    let barrel_mesh = meshes.add(Cylinder::new(barrel_radius, bp.barrel_length));
    let fume_extractor_mesh =
        meshes.add(Cylinder::new(barrel_radius * 1.45, bp.barrel_length * 0.16));
    commands
        .spawn((
            TankVisualRoot,
            BarrelVisual,
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(barrel_mesh),
                MeshMaterial3d(shared.barrel_mat.clone()),
                Transform::from_xyz(0.0, 0.0, -bp.barrel_length * 0.5)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
            parent.spawn((
                Mesh3d(fume_extractor_mesh),
                MeshMaterial3d(shared.turret_mat.clone()),
                Transform::from_xyz(0.0, 0.0, -bp.barrel_length * 0.45)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
        });

    let wheel_mesh = meshes.add(Cylinder::new(bp.wheel_radius, bp.track_width * 0.88));
    let hub_bar_mesh = meshes.add(Cuboid::new(
        bp.track_width * 0.92,
        bp.wheel_radius * 1.25,
        bp.wheel_radius * 0.22,
    ));

    for i in 0..sim.wheels.len() {
        commands
            .spawn((
                TankVisualRoot,
                WheelVisual { index: i },
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(wheel_mesh.clone()),
                    MeshMaterial3d(shared.wheel_mat.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ));
                parent.spawn((
                    Mesh3d(hub_bar_mesh.clone()),
                    MeshMaterial3d(shared.wheel_hub_mat.clone()),
                    Transform::default(),
                ));
            });
    }

    let seg_mesh = meshes.add(Cuboid::new(bp.track_width, 0.07, 1.0));
    let segments_per_side = bp.wheels_per_side + 2;
    for is_left in [true, false] {
        for seg_index in 0..segments_per_side {
            commands.spawn((
                TankVisualRoot,
                TrackSegmentVisual { is_left, seg_index },
                Mesh3d(seg_mesh.clone()),
                MeshMaterial3d(shared.track_mat.clone()),
                Transform::default(),
            ));
        }
    }
}

fn handle_rebuild_requests(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    shared: Res<SharedAssets>,
    mut builder: ResMut<BuilderState>,
    mut sim_res: ResMut<SimResource>,
    tank_entities: Query<Entity, With<TankVisualRoot>>,
    proj_entities: Query<Entity, With<ProjectileVisual>>,
) {
    let Some(action) = builder.pending_rebuild.take() else {
        return;
    };

    for entity in &tank_entities {
        commands.entity(entity).despawn();
    }

    match action {
        RebuildAction::RebuildInPlace => {
            sim_res.sim.rebuild_tank(builder.draft.clone(), true);
        }
        RebuildAction::ResetToSpawn => {
            sim_res.sim.rebuild_tank(builder.draft.clone(), false);
            for entity in &proj_entities {
                commands.entity(entity).despawn();
            }
            sim_res.sim.projectiles.clear();
            sim_res.last_report = None;
        }
    }
    builder.draft = sim_res.sim.blueprint.clone();
    spawn_tank_visuals(&mut commands, &mut meshes, &shared, &sim_res.sim);
}

fn update_camera_and_aim(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    mut contexts: EguiContexts,
    mut sim_res: ResMut<SimResource>,
    mut rig: ResMut<CameraRig>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    let ui_wants_pointer = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
        .unwrap_or(false);
    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);

    // Mouse look: active continuously when cursor is locked, or via RMB drag when unlocked
    let look_active = rig.cursor_locked || (!ui_wants_pointer && mouse_buttons.pressed(MouseButton::Right));
    if look_active {
        let sens = if rig.sniper_mode {
            // Scale sensitivity with optical zoom so fine aiming feels crisp
            0.0024 * (rig.sniper_fov_deg / 15.0)
        } else if rig.tp_zoom_active {
            0.0028
        } else {
            0.0042
        };
        rig.yaw -= mouse_motion.delta.x * sens;
        let pitch_min = if rig.sniper_mode { -0.35 } else { -0.10 };
        let pitch_max = if rig.sniper_mode { 0.25 } else { 1.15 };
        rig.pitch = (rig.pitch + mouse_motion.delta.y * sens).clamp(pitch_min, pitch_max);
    }

    // RMB zoom when cursor is locked (War Thunder style)
    if rig.cursor_locked {
        if rig.sniper_mode {
            if mouse_buttons.just_pressed(MouseButton::Right) {
                rig.sniper_fov_deg = if rig.sniper_fov_deg > 10.0 { 6.5 } else { 15.0 };
            }
        } else {
            rig.tp_zoom_active = mouse_buttons.pressed(MouseButton::Right);
        }
    } else {
        rig.tp_zoom_active = false;
    }

    if !ui_wants_pointer && mouse_scroll.delta.y.abs() > 0.0 {
        if rig.sniper_mode {
            rig.sniper_fov_deg =
                (rig.sniper_fov_deg - mouse_scroll.delta.y * 1.8).clamp(5.0, 26.0);
        } else {
            rig.distance = (rig.distance - mouse_scroll.delta.y * 1.0).clamp(5.5, 36.0);
        }
    }

    let Ok((mut cam_tf, mut proj)) = cam_q.single_mut() else {
        return;
    };

    let free_look = !ui_wants_keyboard && keys.pressed(KeyCode::KeyC);

    if rig.sniper_mode {
        // Gunner optical sight positioned at turret mantlet, rotated by user mouse aim
        let (pivot_pos, turret_rot) = sim_res.sim.gun_pivot_pose();
        let sight_origin = to_bevy_vec(pivot_pos) + to_bevy_quat(turret_rot) * Vec3::new(0.45, 0.28, -0.55);
        let aim_rot = Quat::from_euler(EulerRot::YXZ, rig.yaw, -rig.pitch, 0.0);
        cam_tf.translation = sight_origin;
        cam_tf.rotation = aim_rot;

        if let Projection::Perspective(p) = &mut *proj {
            p.fov = rig.sniper_fov_deg.to_radians();
        }

        if !free_look {
            let dir = (aim_rot * Vec3::NEG_Z).normalize();
            let origin_g = glam::Vec3::new(sight_origin.x, sight_origin.y, sight_origin.z);
            let dir_g = glam::Vec3::new(dir.x, dir.y, dir.z);
            let hit = sim_res
                .sim
                .raycast_world(origin_g, dir_g, 600.0)
                .unwrap_or(origin_g + dir_g * 300.0);
            sim_res.aim_world_point = Some(to_bevy_vec(hit));
        }
    } else {
        // 3rd person War Thunder orbital camera
        let (hull_pos, _) = sim_res.sim.hull_pose();
        let target_focus = to_bevy_vec(hull_pos) + Vec3::new(0.0, 1.55, 0.0);
        let lerp_t = (1.0 - (-10.0 * time.delta_secs()).exp()).clamp(0.0, 1.0);
        rig.focus = rig.focus.lerp(target_focus, lerp_t);

        let offset = Vec3::new(
            rig.distance * rig.pitch.cos() * rig.yaw.sin(),
            rig.distance * rig.pitch.sin(),
            rig.distance * rig.pitch.cos() * rig.yaw.cos(),
        );
        cam_tf.translation = rig.focus + offset;
        cam_tf.look_at(rig.focus, Vec3::Y);

        let target_fov = if rig.tp_zoom_active { 32.0 } else { 60.0 };
        if let Projection::Perspective(p) = &mut *proj {
            let current = p.fov.to_degrees();
            let next = current + (target_fov - current) * (12.0 * time.delta_secs()).min(1.0);
            p.fov = next.to_radians();
        }

        // Update turret aim point continuously unless holding C (free look) or unlocked
        if rig.cursor_locked && !free_look {
            let cam_dir = (cam_tf.rotation * Vec3::NEG_Z).normalize();
            let origin_g = glam::Vec3::new(
                cam_tf.translation.x,
                cam_tf.translation.y,
                cam_tf.translation.z,
            );
            let dir_g = glam::Vec3::new(cam_dir.x, cam_dir.y, cam_dir.z);
            let ray_start = origin_g + dir_g * (rig.distance * 0.65);
            let hit = sim_res
                .sim
                .raycast_world(ray_start, dir_g, 600.0)
                .unwrap_or(ray_start + dir_g * 300.0);
            sim_res.aim_world_point = Some(to_bevy_vec(hit));
        }
    }
}

fn step_simulation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
    rig: Res<CameraRig>,
    mut sim_res: ResMut<SimResource>,
    mut builder: ResMut<BuilderState>,
    mut commands: Commands,
    shared: Res<SharedAssets>,
) {
    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);

    if !ui_wants_keyboard && keys.just_pressed(KeyCode::Backspace) {
        builder.pending_rebuild = Some(RebuildAction::ResetToSpawn);
        return;
    }

    let mut input = ControlInput::default();
    if !ui_wants_keyboard {
        if keys.pressed(KeyCode::KeyW) {
            input.throttle += 1.0;
        }
        if keys.pressed(KeyCode::KeyS) {
            input.throttle -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) {
            input.steer += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) {
            input.steer -= 1.0;
        }
        input.brake = keys.pressed(KeyCode::KeyB);

        // Optional manual turret override with arrow keys
        if keys.pressed(KeyCode::ArrowLeft) {
            input.turret_yaw_input += 1.0;
        }
        if keys.pressed(KeyCode::ArrowRight) {
            input.turret_yaw_input -= 1.0;
        }
        if keys.pressed(KeyCode::ArrowUp) {
            input.gun_pitch_input += 1.0;
        }
        if keys.pressed(KeyCode::ArrowDown) {
            input.gun_pitch_input -= 1.0;
        }
        if keys.just_pressed(KeyCode::Space) {
            input.fire = true;
        }
    }
    if rig.cursor_locked
        && !sim_res.suppress_fire_frame
        && mouse_buttons.just_pressed(MouseButton::Left)
    {
        input.fire = true;
    }
    input.aim_world_point = sim_res
        .aim_world_point
        .map(|p| glam::Vec3::new(p.x, p.y, p.z));

    let dt = time.delta_secs().min(0.05);
    sim_res.accumulator += dt;

    let mut steps = 0;
    let mut fire_pending = input.fire;
    while sim_res.accumulator >= FIXED_DT && steps < 6 {
        let mut step_input = input;
        step_input.fire = fire_pending;
        fire_pending = false;

        let shots_before = sim_res.sim.projectiles.len();
        sim_res.sim.step(step_input);
        if sim_res.sim.projectiles.len() > shots_before {
            sim_res.shots_fired += 1;
            let (muzzle_pos, _) = sim_res.sim.muzzle_pose();
            commands.spawn((
                TimedEffectVisual {
                    ttl: 0.06,
                    max_ttl: 0.06,
                    shrink: true,
                },
                Mesh3d(shared.muzzle_flash_mesh.clone()),
                MeshMaterial3d(shared.muzzle_flash_mat.clone()),
                Transform::from_translation(to_bevy_vec(muzzle_pos)),
            ));
        }

        let reports: Vec<ShotReport> = sim_res.sim.recent_reports.clone();
        for rep in reports {
            match rep.outcome {
                PenetrationOutcome::Penetrated => sim_res.penetrations += 1,
                PenetrationOutcome::Ricochet => sim_res.ricochets += 1,
                _ => {}
            }

            let impact_mat = match rep.outcome {
                PenetrationOutcome::Penetrated => shared.impact_pen_mat.clone(),
                PenetrationOutcome::Ricochet => shared.impact_ricochet_mat.clone(),
                PenetrationOutcome::NonPenetration | PenetrationOutcome::TerrainHit => {
                    shared.impact_nonpen_mat.clone()
                }
            };
            commands.spawn((
                TimedEffectVisual {
                    ttl: 3.0,
                    max_ttl: 3.0,
                    shrink: true,
                },
                Mesh3d(shared.impact_mesh.clone()),
                MeshMaterial3d(impact_mat),
                Transform::from_translation(to_bevy_vec(rep.impact_pos)),
            ));

            for (start, end) in &rep.spall_rays {
                let s = to_bevy_vec(*start);
                let e = to_bevy_vec(*end);
                let delta = e - s;
                let len = delta.length();
                if len > 0.05 {
                    let mid = (s + e) * 0.5;
                    let rot = Quat::from_rotation_arc(Vec3::Y, delta / len);
                    commands.spawn((
                        TimedEffectVisual {
                            ttl: 3.5,
                            max_ttl: 3.5,
                            shrink: false,
                        },
                        Mesh3d(shared.spall_mesh.clone()),
                        MeshMaterial3d(shared.spall_mat.clone()),
                        Transform {
                            translation: mid,
                            rotation: rot,
                            scale: Vec3::new(1.0, len, 1.0),
                        },
                    ));
                }
            }

            sim_res.last_report = Some(rep);
        }

        sim_res.accumulator -= FIXED_DT;
        steps += 1;
    }

    if let Some((dist, _pos, name)) = sim_res.sim.laser_rangefinder(600.0) {
        sim_res.lrf_distance = Some(dist);
        sim_res.lrf_target = name;
    } else {
        sim_res.lrf_distance = None;
        sim_res.lrf_target = None;
    }
}

fn project_gun_reticle(
    mut sim_res: ResMut<SimResource>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
) {
    let Ok((camera, cam_gtf)) = cam_q.single() else {
        return;
    };
    let (muzzle_pos, muzzle_dir) = sim_res.sim.muzzle_pose();
    let world_point = if let Some((_dist, hit_pos, _)) = sim_res.sim.laser_rangefinder(600.0) {
        to_bevy_vec(hit_pos)
    } else {
        to_bevy_vec(muzzle_pos + muzzle_dir * 300.0)
    };
    sim_res.gun_screen_pos = camera.world_to_viewport(cam_gtf, world_point).ok();
}

fn sync_tank_visuals(
    sim_res: Res<SimResource>,
    mut hull_q: Query<
        &mut Transform,
        (
            With<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<TrackSegmentVisual>,
        ),
    >,
    mut turret_q: Query<
        &mut Transform,
        (
            With<TurretVisual>,
            Without<HullVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<TrackSegmentVisual>,
        ),
    >,
    mut barrel_q: Query<
        &mut Transform,
        (
            With<BarrelVisual>,
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<WheelVisual>,
            Without<TrackSegmentVisual>,
        ),
    >,
    mut wheel_q: Query<
        (&WheelVisual, &mut Transform),
        (
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<TrackSegmentVisual>,
        ),
    >,
    mut track_q: Query<
        (&TrackSegmentVisual, &mut Transform),
        (
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
        ),
    >,
) {
    let sim = &sim_res.sim;
    let bp = &sim.blueprint;
    let (hull_pos, hull_rot) = sim.hull_pose();
    let hull_pos_b = to_bevy_vec(hull_pos);
    let hull_rot_b = to_bevy_quat(hull_rot);

    if let Ok(mut tf) = hull_q.single_mut() {
        tf.translation = hull_pos_b;
        tf.rotation = hull_rot_b;
    }

    let (turret_pos, turret_rot) = sim.turret_pose();
    if let Ok(mut tf) = turret_q.single_mut() {
        tf.translation = to_bevy_vec(turret_pos);
        tf.rotation = to_bevy_quat(turret_rot);
    }

    let (pivot_pos, gun_rot) = sim.gun_pivot_pose();
    let gun_rot_b = to_bevy_quat(gun_rot);
    if let Ok(mut tf) = barrel_q.single_mut() {
        let recoil_vec = gun_rot_b * Vec3::Z * sim.barrel_recoil_offset;
        tf.translation = to_bevy_vec(pivot_pos) + recoil_vec;
        tf.rotation = gun_rot_b;
    }

    for (wheel_vis, mut tf) in &mut wheel_q {
        if let Some(w) = sim.wheels.get(wheel_vis.index) {
            tf.translation = to_bevy_vec(w.world_center);
            tf.rotation = hull_rot_b * Quat::from_rotation_x(w.spin_angle);
        }
    }

    let track_x = bp.track_center_x();
    let end_z = bp.hull_length * 0.45;
    let end_y = -bp.hull_height * 0.28;
    let end_r = bp.wheel_radius * 0.85;
    let n = bp.wheels_per_side;

    let build_side_points = |is_left: bool| -> Vec<Vec3> {
        let x = if is_left { -track_x } else { track_x };
        let mut pts = Vec::with_capacity(n + 2);
        pts.push(hull_pos_b + hull_rot_b * Vec3::new(x, end_y - end_r * 0.4, -end_z - end_r * 0.4));
        for idx in 0..n {
            if let Some(w) = sim.wheels.iter().find(|w| w.is_left == is_left && w.index == idx) {
                let bottom_local = w.local_center + glam::Vec3::new(0.0, -bp.wheel_radius, 0.0);
                pts.push(hull_pos_b + hull_rot_b * to_bevy_vec(bottom_local));
            }
        }
        pts.push(hull_pos_b + hull_rot_b * Vec3::new(x, end_y - end_r * 0.4, end_z + end_r * 0.4));
        pts
    };

    let left_pts = build_side_points(true);
    let right_pts = build_side_points(false);

    for (seg, mut tf) in &mut track_q {
        let pts = if seg.is_left { &left_pts } else { &right_pts };
        let x = if seg.is_left { -track_x } else { track_x };
        let (p0, p1) = if seg.seg_index < pts.len().saturating_sub(1) {
            (pts[seg.seg_index], pts[seg.seg_index + 1])
        } else {
            let top_front = hull_pos_b + hull_rot_b * Vec3::new(x, end_y + end_r, -end_z);
            let top_rear = hull_pos_b + hull_rot_b * Vec3::new(x, end_y + end_r, end_z);
            (top_front, top_rear)
        };

        let delta = p1 - p0;
        let len = delta.length().max(0.05);
        let dir = delta / len;
        let hull_right = hull_rot_b * Vec3::X;
        let up = dir.cross(hull_right).normalize_or(hull_rot_b * Vec3::Y);
        let rot = Mat3::from_cols(hull_right, up, dir);

        tf.translation = (p0 + p1) * 0.5;
        tf.rotation = Quat::from_mat3(&rot);
        tf.scale = Vec3::new(1.0, 1.0, len + 0.04);
    }
}

fn sync_projectiles_and_effects(
    mut commands: Commands,
    time: Res<Time>,
    sim_res: Res<SimResource>,
    shared: Res<SharedAssets>,
    mut proj_q: Query<(Entity, &ProjectileVisual, &mut Transform)>,
    mut effect_q: Query<(Entity, &mut TimedEffectVisual, &mut Transform), Without<ProjectileVisual>>,
) {
    let active: HashMap<u64, _> = sim_res.sim.projectiles.iter().map(|p| (p.id, p)).collect();

    let mut existing = HashMap::new();
    for (entity, vis, mut tf) in &mut proj_q {
        if let Some(p) = active.get(&vis.id) {
            tf.translation = to_bevy_vec(p.position);
            let dir = to_bevy_vec(p.velocity).normalize_or(Vec3::NEG_Z);
            tf.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
            existing.insert(vis.id, entity);
        } else {
            commands.entity(entity).despawn();
        }
    }

    for p in &sim_res.sim.projectiles {
        if !existing.contains_key(&p.id) {
            let dir = to_bevy_vec(p.velocity).normalize_or(Vec3::NEG_Z);
            commands.spawn((
                ProjectileVisual { id: p.id },
                Mesh3d(shared.tracer_mesh.clone()),
                MeshMaterial3d(shared.tracer_mat.clone()),
                Transform {
                    translation: to_bevy_vec(p.position),
                    rotation: Quat::from_rotation_arc(Vec3::Y, dir),
                    ..default()
                },
            ));
        }
    }

    let dt = time.delta_secs();
    for (entity, mut eff, mut tf) in &mut effect_q {
        eff.ttl -= dt;
        if eff.ttl <= 0.0 {
            commands.entity(entity).despawn();
        } else if eff.shrink {
            let s = (eff.ttl / eff.max_ttl.max(0.01)).clamp(0.15, 1.0);
            tf.scale = Vec3::splat(s);
        }
    }
}

fn ui_system(
    mut contexts: EguiContexts,
    mut builder: ResMut<BuilderState>,
    rig: Res<CameraRig>,
    sim_res: Res<SimResource>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let tel = sim_res.sim.telemetry();

    // Realistic War Thunder gun sight / 3rd-person reticle
    if rig.sniper_mode {
        draw_optical_ring_sight(ctx, &sim_res, &rig);
    } else {
        draw_third_person_reticle(ctx, &sim_res, &rig);
    }

    // Subtle top-center mode hint when cursor is unlocked
    if !rig.cursor_locked {
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("mode_hint"),
        ));
        painter.text(
            egui::pos2(rect.center().x, 18.0),
            egui::Align2::CENTER_CENTER,
            "CLICK 3D VIEW FOR MOUSE AIM  |  ESC / ALT: CURSOR  |  SHIFT: GUNNER SIGHT",
            egui::FontId::monospace(12.0),
            egui::Color32::from_rgba_unmultiplied(235, 238, 240, 210),
        );
    }

    // Left floating panel: Tank & Shell Builder (hidden automatically in locked combat mode)
    if !rig.cursor_locked {
        egui::Window::new("Tank & Shell Builder")
            .anchor(egui::Align2::LEFT_TOP, [10.0, 10.0])
            .default_width(305.0)
            .resizable(true)
            .collapsible(true)
            .show(ctx, |ui| {
                ui.checkbox(&mut builder.show_builder, "Show Editor");
                if !builder.show_builder {
                    return;
                }
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(620.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Name:");
                            ui.text_edit_singleline(&mut builder.draft.name);
                        });

                        ui.horizontal(|ui| {
                            if ui.button("MBT-46").clicked() {
                                builder.draft = TankBlueprint::modern_mbt();
                                builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                            }
                            if ui.button("Light-24").clicked() {
                                builder.draft = TankBlueprint::light_tank();
                                builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                            }
                            if ui.button("Heavy-68").clicked() {
                                builder.draft = TankBlueprint::heavy_tank();
                                builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                            }
                        });
                        ui.separator();

                        let d = &mut builder.draft;
                        ui.collapsing("Hull & Mass", |ui| {
                            ui.add(egui::Slider::new(&mut d.mass_tons, 10.0..=100.0).text("Mass (t)"));
                            ui.add(egui::Slider::new(&mut d.hull_length, 4.0..=9.0).text("Length (m)"));
                            ui.add(egui::Slider::new(&mut d.hull_width, 2.2..=4.4).text("Width (m)"));
                            ui.add(egui::Slider::new(&mut d.hull_height, 0.8..=1.8).text("Height (m)"));
                        });

                        ui.collapsing("Engine & Mobility", |ui| {
                            ui.add(
                                egui::Slider::new(&mut d.engine_power_hp, 300.0..=2500.0)
                                    .text("Power (hp)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.max_speed_kmh, 25.0..=90.0)
                                    .text("Max Fwd (km/h)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.max_reverse_kmh, 10.0..=45.0)
                                    .text("Max Rev (km/h)"),
                            );
                            ui.label(format!(
                                "Power-to-weight: {:.1} hp/t",
                                d.power_to_weight_hp_per_ton()
                            ));
                        });

                        ui.collapsing("Running Gear", |ui| {
                            ui.add(
                                egui::Slider::new(&mut d.wheels_per_side, 4..=8)
                                    .text("Wheels / side"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.wheel_radius, 0.24..=0.48)
                                    .text("Wheel radius (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.suspension_travel, 0.28..=0.75)
                                    .text("Travel (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.suspension_freq_hz, 1.0..=2.6)
                                    .text("Stiffness (Hz)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.damping_ratio, 0.3..=1.0).text("Damping"),
                            );
                        });

                        ui.collapsing("Turret & Gun", |ui| {
                            ui.add(
                                egui::Slider::new(&mut d.turret_length, 1.8..=4.5)
                                    .text("Turret len (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.turret_width, 1.4..=3.4)
                                    .text("Turret width (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.turret_height, 0.45..=1.1)
                                    .text("Turret h (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.turret_traverse_deg_s, 10.0..=70.0)
                                    .text("Traverse (deg/s)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.gun_caliber_mm, 57.0..=155.0)
                                    .text("Caliber (mm)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.barrel_length, 2.5..=7.5)
                                    .text("Barrel len (m)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.reload_time_s, 0.8..=10.0)
                                    .text("Reload (s)"),
                            );
                        });

                        ui.collapsing("Shell Designer", |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("APFSDS").clicked() {
                                    d.shell = ShellBlueprint::apfsds_125mm();
                                    d.shell.caliber_mm = d.gun_caliber_mm;
                                }
                                if ui.button("HEAT-FS").clicked() {
                                    d.shell = ShellBlueprint::heat_fs_125mm();
                                    d.shell.caliber_mm = d.gun_caliber_mm;
                                }
                                if ui.button("HE-FRAG").clicked() {
                                    d.shell = ShellBlueprint::he_125mm();
                                    d.shell.caliber_mm = d.gun_caliber_mm;
                                }
                            });

                            egui::ComboBox::from_label("Type")
                                .selected_text(d.shell.shell_type.label())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut d.shell.shell_type,
                                        ShellType::Apfsds,
                                        ShellType::Apfsds.label(),
                                    );
                                    ui.selectable_value(
                                        &mut d.shell.shell_type,
                                        ShellType::HeatFs,
                                        ShellType::HeatFs.label(),
                                    );
                                    ui.selectable_value(
                                        &mut d.shell.shell_type,
                                        ShellType::He,
                                        ShellType::He.label(),
                                    );
                                });

                            if d.shell.shell_type == ShellType::Apfsds {
                                egui::ComboBox::from_label("Core")
                                    .selected_text(d.shell.material.label())
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut d.shell.material,
                                            PenetratorMaterial::TungstenAlloy,
                                            PenetratorMaterial::TungstenAlloy.label(),
                                        );
                                        ui.selectable_value(
                                            &mut d.shell.material,
                                            PenetratorMaterial::DepletedUranium,
                                            PenetratorMaterial::DepletedUranium.label(),
                                        );
                                        ui.selectable_value(
                                            &mut d.shell.material,
                                            PenetratorMaterial::HardenedSteel,
                                            PenetratorMaterial::HardenedSteel.label(),
                                        );
                                    });
                                ui.add(
                                    egui::Slider::new(&mut d.shell.rod_diameter_mm, 14.0..=45.0)
                                        .text("Rod dia (mm)"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut d.shell.rod_length_mm, 250.0..=900.0)
                                        .text("Rod len (mm)"),
                                );
                            } else {
                                ui.add(
                                    egui::Slider::new(&mut d.shell.explosive_mass_kg, 0.3..=8.0)
                                        .text("Explosive (kg)"),
                                );
                            }

                            ui.add(
                                egui::Slider::new(&mut d.shell.mass_kg, 1.5..=30.0)
                                    .text("Shell mass (kg)"),
                            );
                            ui.add(
                                egui::Slider::new(&mut d.shell.muzzle_velocity_ms, 500.0..=2100.0)
                                    .text("Velocity (m/s)"),
                            );

                            d.shell.caliber_mm = d.gun_caliber_mm;
                            let pen0 = d
                                .shell
                                .estimate_penetration_mm(d.shell.muzzle_velocity_ms, 0.0);
                            let v1000 = d.shell.velocity_at_distance(1000.0);
                            let pen1000 = d.shell.estimate_penetration_mm(v1000, 0.0);
                            let pen60 = d
                                .shell
                                .estimate_penetration_mm(d.shell.muzzle_velocity_ms, 60.0);
                            ui.separator();
                            ui.small(format!(
                                "Est. RHA pen: {:.0} mm (0m) | {:.0} mm (1000m)",
                                pen0, pen1000
                            ));
                            ui.small(format!(
                                "At 60°: {:.0} mm | Vel @ 1km: {:.0} m/s",
                                pen60, v1000
                            ));
                        });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Apply & Rebuild").clicked() {
                                builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                            }
                            if ui.button("Reset Spawn").clicked() {
                                builder.pending_rebuild = Some(RebuildAction::ResetToSpawn);
                            }
                        });

                        ui.separator();
                        ui.collapsing("Save / Load Blueprints", |ui| {
                            if ui.button("Save Current Blueprint").clicked() {
                                let safe_name = sanitize_filename(&builder.draft.name);
                                let path = blueprints_dir().join(format!("{}.json", safe_name));
                                match builder.draft.save_to_file(&path) {
                                    Ok(()) => {
                                        builder.status_msg =
                                            Some(format!("Saved {}.json", safe_name));
                                        builder.saved_files = list_saved_blueprints();
                                    }
                                    Err(e) => {
                                        builder.status_msg = Some(format!("Save error: {}", e));
                                    }
                                }
                            }
                            if let Some(msg) = &builder.status_msg {
                                ui.small(msg);
                            }
                            let files = builder.saved_files.clone();
                            for file in files {
                                if ui.button(format!("Load {}", file)).clicked() {
                                    let path = blueprints_dir().join(&file);
                                    match TankBlueprint::load_from_file(&path) {
                                        Ok(bp) => {
                                            builder.draft = bp;
                                            builder.pending_rebuild =
                                                Some(RebuildAction::RebuildInPlace);
                                            builder.status_msg = Some(format!("Loaded {}", file));
                                        }
                                        Err(e) => {
                                            builder.status_msg = Some(format!("Load error: {}", e));
                                        }
                                    }
                                }
                            }
                        });
                    });
            });
    }

    // Top-right HUD: compact military-style Fire Control & Telemetry (hidden in sniper optic)
    if !rig.sniper_mode {
        egui::Window::new("Fire Control")
            .anchor(egui::Align2::RIGHT_TOP, [-10.0, 10.0])
            .resizable(false)
            .collapsible(false)
            .default_width(265.0)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} | {}",
                    sim_res.sim.blueprint.name, sim_res.sim.blueprint.shell.name
                ));
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label(format!("SPD {:+.1} km/h", tel.speed_kmh));
                    ui.separator();
                    ui.strong(format!("GEAR {}", tel.gear_label));
                    ui.separator();
                    ui.label(format!("{:.0} RPM", tel.rpm));
                });

                if let Some(dist) = sim_res.lrf_distance {
                    let target = sim_res.lrf_target.as_deref().unwrap_or("Terrain");
                    ui.label(format!("LRF: {:.0} m ({})", dist, target));
                } else {
                    ui.label("LRF: ---");
                }

                if tel.reload_remaining_s <= 0.01 {
                    ui.colored_label(egui::Color32::from_rgb(150, 220, 155), "BREECH: READY");
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(225, 195, 110),
                        format!("RELOAD: {:.1} s", tel.reload_remaining_s),
                    );
                }

                if let Some(rep) = &sim_res.last_report {
                    ui.separator();
                    let color = match rep.outcome {
                        PenetrationOutcome::Penetrated => egui::Color32::from_rgb(145, 225, 155),
                        PenetrationOutcome::Ricochet => egui::Color32::from_rgb(230, 205, 120),
                        PenetrationOutcome::NonPenetration => egui::Color32::from_rgb(230, 120, 115),
                        PenetrationOutcome::TerrainHit => egui::Color32::from_rgb(185, 188, 190),
                    };
                    ui.colored_label(color, rep.outcome.label());
                    ui.small(format!("{}", rep.target_name));
                    if let Some(armor) = &rep.armor_label {
                        ui.small(format!(
                            "{} | {:.1}° | Pen {:.0} / Eff {:.0} mm",
                            armor, rep.obliquity_deg, rep.penetration_mm, rep.effective_armor_mm
                        ));
                    }
                    ui.small(format!(
                        "{:.0} m | {:.0} m/s",
                        rep.distance_m, rep.impact_speed_ms
                    ));
                }

                ui.separator();
                ui.small("WASD: Drive | B: Brake | Shift: Sight | RMB: Zoom");
                ui.small("Mouse: Aim | C: Free Look | LMB/Space: Fire | Esc: UI");
            });
    }

    Ok(())
}

/// Clean War Thunder-style 3rd-person reticle:
/// - Center aim circle (where camera/mouse is pointing)
/// - Live gun barrel reticle (tracks where the barrel is physically pointed)
fn draw_third_person_reticle(ctx: &egui::Context, sim_res: &SimResource, rig: &CameraRig) {
    let rect = ctx.content_rect();
    let center = rect.center();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_tp_reticle"),
    ));

    let aim_alpha = if rig.cursor_locked { 205 } else { 95 };
    let aim_stroke = egui::Stroke::new(
        1.2,
        egui::Color32::from_rgba_unmultiplied(235, 238, 232, aim_alpha),
    );
    // Subtle outer mouse-aim ring
    painter.circle_stroke(center, 18.0, aim_stroke);
    painter.circle_filled(
        center,
        1.5,
        egui::Color32::from_rgba_unmultiplied(235, 238, 232, aim_alpha),
    );

    // Physical gun barrel tracking marker
    if let Some(gpos) = sim_res.gun_screen_pos {
        let gp = egui::pos2(gpos.x, gpos.y);
        if rect.contains(gp) {
            let gun_col = if sim_res.sim.reload_timer_s <= 0.01 {
                egui::Color32::from_rgba_unmultiplied(215, 225, 210, 220)
            } else {
                egui::Color32::from_rgba_unmultiplied(220, 175, 95, 200)
            };
            let gstroke = egui::Stroke::new(1.3, gun_col);
            painter.circle_stroke(gp, 7.0, gstroke);
            painter.line_segment([gp + egui::vec2(-11.0, 0.0), gp + egui::vec2(-4.0, 0.0)], gstroke);
            painter.line_segment([gp + egui::vec2(4.0, 0.0), gp + egui::vec2(11.0, 0.0)], gstroke);
            painter.line_segment([gp + egui::vec2(0.0, -11.0), gp + egui::vec2(0.0, -4.0)], gstroke);
            painter.line_segment([gp + egui::vec2(0.0, 4.0), gp + egui::vec2(0.0, 11.0)], gstroke);
        }
    }
}

/// Realistic circular tank gunner optical sight (Shift):
/// Dark circular optic mask, crisp dark stadia/mil reticle, ballistic drop ticks,
/// physical barrel alignment marker, and minimal FCS readout.
fn draw_optical_ring_sight(ctx: &egui::Context, sim_res: &SimResource, rig: &CameraRig) {
    let rect = ctx.content_rect();
    let center = rect.center();
    let radius = rect.height().min(rect.width()) * 0.455;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_optical_sight"),
    ));

    // 1) Dark circular vignette mask outside the optical aperture
    let mask_color = egui::Color32::from_rgba_unmultiplied(10, 11, 12, 245);
    let diag = rect.size().length();
    let ring_thickness = diag;
    painter.circle_stroke(
        center,
        radius + ring_thickness * 0.5,
        egui::Stroke::new(ring_thickness, mask_color),
    );
    // Crisp inner optical ring bezel
    painter.circle_stroke(
        center,
        radius,
        egui::Stroke::new(2.0, egui::Color32::from_rgba_unmultiplied(28, 30, 32, 255)),
    );

    // 2) Crisp dark military reticle lines (like real day-optic glass etching)
    let reticle_col = egui::Color32::from_rgba_unmultiplied(16, 18, 16, 230);
    let thin = egui::Stroke::new(1.15, reticle_col);
    let thick = egui::Stroke::new(2.2, reticle_col);

    // Horizontal stadia lines with small center gap
    let gap = 10.0;
    painter.line_segment(
        [egui::pos2(center.x - radius * 0.96, center.y), egui::pos2(center.x - gap, center.y)],
        thin,
    );
    painter.line_segment(
        [egui::pos2(center.x + gap, center.y), egui::pos2(center.x + radius * 0.96, center.y)],
        thin,
    );
    // Thick outer horizontal posts
    painter.line_segment(
        [egui::pos2(center.x - radius * 0.96, center.y), egui::pos2(center.x - radius * 0.58, center.y)],
        thick,
    );
    painter.line_segment(
        [egui::pos2(center.x + radius * 0.58, center.y), egui::pos2(center.x + radius * 0.96, center.y)],
        thick,
    );

    // Horizontal mil lead ticks (4, 8, 12, 16 mil)
    let mil_px = (radius / 26.0).max(8.0);
    for i in 1..=8 {
        let dx = i as f32 * mil_px;
        if dx > radius * 0.54 {
            break;
        }
        let tick_h = if i % 2 == 0 { 7.0 } else { 4.0 };
        for side in [-1.0_f32, 1.0] {
            let x = center.x + side * dx;
            painter.line_segment(
                [egui::pos2(x, center.y), egui::pos2(x, center.y + tick_h)],
                thin,
            );
            if i % 2 == 0 {
                painter.text(
                    egui::pos2(x, center.y - 10.0),
                    egui::Align2::CENTER_CENTER,
                    format!("{}", i * 2),
                    egui::FontId::monospace(9.5),
                    reticle_col,
                );
            }
        }
    }

    // Vertical range ladder downward + top post
    painter.line_segment(
        [egui::pos2(center.x, center.y - radius * 0.96), egui::pos2(center.x, center.y - radius * 0.52)],
        thick,
    );
    painter.line_segment(
        [egui::pos2(center.x, center.y - radius * 0.52), egui::pos2(center.x, center.y - gap)],
        thin,
    );
    painter.line_segment(
        [egui::pos2(center.x, center.y + gap), egui::pos2(center.x, center.y + radius * 0.88)],
        thin,
    );

    // Ballistic range ticks (400m, 800m, 1200m, 1600m, 2000m)
    let drop_step = radius * 0.105;
    for i in 1..=6 {
        let y = center.y + i as f32 * drop_step;
        if y > center.y + radius * 0.82 {
            break;
        }
        let half_w = if i % 2 == 0 { 16.0 } else { 9.0 };
        painter.line_segment(
            [egui::pos2(center.x - half_w, y), egui::pos2(center.x + half_w, y)],
            thin,
        );
        if i % 2 == 0 {
            painter.text(
                egui::pos2(center.x + half_w + 14.0, y),
                egui::Align2::LEFT_CENTER,
                format!("{}", i * 2),
                egui::FontId::monospace(10.0),
                reticle_col,
            );
        }
    }

    // Central aiming chevron (^)
    painter.line_segment([center, center + egui::vec2(-7.0, 9.0)], egui::Stroke::new(1.5, reticle_col));
    painter.line_segment([center, center + egui::vec2(7.0, 9.0)], egui::Stroke::new(1.5, reticle_col));

    // Inner rangefinding reference ring (subtle thin circle)
    painter.circle_stroke(
        center,
        radius * 0.24,
        egui::Stroke::new(0.8, egui::Color32::from_rgba_unmultiplied(16, 18, 16, 110)),
    );

    // Physical gun barrel alignment indicator inside optic (shows turret lag)
    if let Some(gpos) = sim_res.gun_screen_pos {
        let gp = egui::pos2(gpos.x, gpos.y);
        if (gp - center).length() < radius * 0.92 {
            let lag_col = egui::Color32::from_rgba_unmultiplied(210, 45, 35, 190);
            let lag_stroke = egui::Stroke::new(1.1, lag_col);
            painter.circle_stroke(gp, 5.0, lag_stroke);
            painter.line_segment([gp + egui::vec2(-8.0, 0.0), gp + egui::vec2(8.0, 0.0)], lag_stroke);
            painter.line_segment([gp + egui::vec2(0.0, -8.0), gp + egui::vec2(0.0, 8.0)], lag_stroke);
        }
    }

    // Minimal monochrome FCS digital readout at bottom of optic
    let zoom = 60.0 / rig.sniper_fov_deg.max(1.0);
    let lrf = match sim_res.lrf_distance {
        Some(d) => format!("{:04.0} m", d),
        None => "---- m".to_string(),
    };
    let breech = if sim_res.sim.reload_timer_s <= 0.01 {
        "RDY".to_string()
    } else {
        format!("RLD {:.1}s", sim_res.sim.reload_timer_s)
    };
    let fcs_col = egui::Color32::from_rgba_unmultiplied(185, 225, 185, 225);
    let fcs_line = format!(
        "{:.1}x   LRF {}   {}   {}",
        zoom,
        lrf,
        sim_res.sim.blueprint.shell.name,
        breech
    );
    painter.text(
        egui::pos2(center.x, center.y + radius * 0.87),
        egui::Align2::CENTER_CENTER,
        fcs_line,
        egui::FontId::monospace(12.5),
        fcs_col,
    );

    // Subtle azimuth degree ticks on upper bezel arc
    let _ = TAU;
}

fn blueprints_dir() -> PathBuf {
    PathBuf::from("blueprints")
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "custom_tank".to_string()
    } else {
        trimmed.to_string()
    }
}

fn list_saved_blueprints() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(blueprints_dir()) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    files.sort();
    files
}

fn to_bevy_vec(v: glam::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_bevy_quat(q: glam::Quat) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}
