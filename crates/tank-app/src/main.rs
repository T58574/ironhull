mod audio;
mod effects;
mod environment;
mod settings;
mod shell_view;
mod tank_model;
mod textures;
mod tracks;

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::PathBuf;

use bevy::audio::{AudioSink, AudioSource};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use tank_core::{
    ControlInput, ObstacleKind, PenetrationOutcome, PenetratorMaterial, ProvingGround,
    ShellBlueprint, ShellType, ShotReport, TankBlueprint, TankSimulation, sim::FIXED_DT,
};

use crate::audio::{
    EngineAudioMarker, EngineAudioState, init_engine_audio, rebuild_engine_audio_if_needed,
    update_engine_audio,
};
use crate::effects::{
    EffectAssets, FlashLightEffect, ProjectileVisual, TimedEffectVisual, spawn_impact_effects,
    spawn_muzzle_blast_effects, spawn_projectile_visual,
};
use crate::environment::spawn_proving_ground_scenery;
use crate::settings::{GameSettings, MenuAction, draw_settings_menu};
use crate::shell_view::draw_shell_cutaway;
use crate::tank_model::{
    BarrelVisual, HullVisual, SprocketVisual, TankMaterials, TankVisualRoot, TurretVisual,
    WheelVisual, spawn_tank_from_config,
};
use crate::textures::{
    CamoPattern, generate_armor_pbr, generate_concrete_pbr, generate_ground_pbr,
    generate_gunmetal_pbr, generate_target_pbr, generate_track_pbr,
};
use crate::tracks::{TrackLinkVisual, TrackMarkVisual, TrackMaterials, update_articulated_tracks};

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.62, 0.72, 0.83)))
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
                handle_mode_and_settings,
                handle_rebuild_requests,
                update_camera_and_aim,
                step_simulation,
                sync_tank_visuals,
                sync_projectiles_and_effects,
                project_reticles,
                sync_audio_and_graphics,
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
    smooth_throttle: f32,
    smooth_steer: f32,
    dust_timer: f32,
    track_mark_timer: f32,
    last_report: Option<ShotReport>,
    hit_cam_timer: f32,
    hit_cam_elapsed: f32,
    shots_fired: u32,
    penetrations: u32,
    ricochets: u32,
    lrf_distance: Option<f32>,
    lrf_target: Option<String>,
    smoothed_aim_dist: f32,
    aim_world_point: Option<Vec3>,
    aim_screen_pos: Option<Vec2>,
    gun_screen_pos: Option<Vec2>,
    suppress_fire_frame: bool,
}

#[derive(Resource)]
struct BuilderState {
    draft: TankBlueprint,
    open: bool,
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
    /// Raw mouse target angles before smoothing.
    raw_aim_yaw: f32,
    raw_aim_pitch: f32,
    /// Smoothed independent mouse-aim angles.
    aim_yaw: f32,
    aim_pitch: f32,
    /// Camera orbit angles (lag smoothly behind aim or orbit freely on C).
    cam_yaw: f32,
    cam_pitch: f32,
    distance: f32,
    focus: Vec3,
    sniper_mode: bool,
    sniper_fov_deg: f32,
    tp_zoom_active: bool,
    cursor_locked: bool,
    free_look_active: bool,
}

#[derive(Resource)]
struct SharedAssets {
    tank_mats: TankMaterials,
    fx: EffectAssets,
    track_mark_mesh: Handle<Mesh>,
    track_mark_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct SunLightMarker;

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut audio_assets: ResMut<Assets<AudioSource>>,
) {
    let settings = GameSettings::default();
    let blueprint = TankBlueprint::modern_mbt();
    let ground = ProvingGround::standard();
    let sim = TankSimulation::new(blueprint.clone(), ground.clone());

    // Deep bassy cylinder-driven diesel engine loop (only audio source)
    let engine_audio = init_engine_audio(&mut commands, &mut audio_assets, blueprint.engine_cylinders);

    // Realistic afternoon sun + cool sky hemisphere ambient
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.74, 0.82, 0.94),
        brightness: 270.0,
        ..default()
    });

    commands.spawn((
        SunLightMarker,
        DirectionalLight {
            color: Color::srgb(1.0, 0.94, 0.85),
            illuminance: 26_000.0,
            shadow_maps_enabled: settings.shadows_enabled,
            ..default()
        },
        Transform::from_xyz(55.0, 38.0, 32.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Full PBR procedural texture sets (albedo + tangent-space normal + metallic/roughness)
    let armor_pbr = generate_armor_pbr(&mut images, settings.camo);
    let gunmetal_pbr = generate_gunmetal_pbr(&mut images);
    let track_pbr = generate_track_pbr(&mut images);
    let ground_pbr = generate_ground_pbr(&mut images);
    let concrete_pbr = generate_concrete_pbr(&mut images);
    let target_rha_pbr = generate_target_pbr(&mut images, [118.0, 56.0, 48.0], false);
    let target_comp_pbr = generate_target_pbr(&mut images, [126.0, 92.0, 52.0], false);
    let target_era_pbr = generate_target_pbr(&mut images, [76.0, 82.0, 94.0], true);

    let tank_mats = TankMaterials {
        hull: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(armor_pbr.albedo.clone()),
            normal_map_texture: Some(armor_pbr.normal.clone()),
            metallic_roughness_texture: Some(armor_pbr.metallic_roughness.clone()),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..default()
        }),
        turret: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.95, 0.94),
            base_color_texture: Some(armor_pbr.albedo),
            normal_map_texture: Some(armor_pbr.normal),
            metallic_roughness_texture: Some(armor_pbr.metallic_roughness),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..default()
        }),
        barrel: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(gunmetal_pbr.albedo.clone()),
            normal_map_texture: Some(gunmetal_pbr.normal.clone()),
            metallic_roughness_texture: Some(gunmetal_pbr.metallic_roughness.clone()),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..default()
        }),
        dark_steel: materials.add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.76, 0.78),
            base_color_texture: Some(gunmetal_pbr.albedo),
            normal_map_texture: Some(gunmetal_pbr.normal),
            metallic_roughness_texture: Some(gunmetal_pbr.metallic_roughness),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..default()
        }),
        rubber: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.085, 0.09),
            metallic: 0.04,
            perceptual_roughness: 0.90,
            ..default()
        }),
        wheel_hub: materials.add(StandardMaterial {
            base_color: Color::srgb(0.28, 0.31, 0.24),
            metallic: 0.45,
            perceptual_roughness: 0.56,
            ..default()
        }),
        track: TrackMaterials {
            shoe: materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(track_pbr.albedo),
                normal_map_texture: Some(track_pbr.normal),
                metallic_roughness_texture: Some(track_pbr.metallic_roughness),
                metallic: 1.0,
                perceptual_roughness: 1.0,
                ..default()
            }),
            pin: materials.add(StandardMaterial {
                base_color: Color::srgb(0.24, 0.23, 0.22),
                metallic: 0.75,
                perceptual_roughness: 0.48,
                ..default()
            }),
        },
    };

    let fx = EffectAssets::new(&mut meshes, &mut materials);
    let track_mark_mesh = meshes.add(Cuboid::new(blueprint.track_width * 0.95, 0.015, 0.55));
    let track_mark_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.16, 0.13, 0.09, 0.58),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.98,
        ..default()
    });

    let shared = SharedAssets {
        tank_mats,
        fx,
        track_mark_mesh,
        track_mark_mat,
    };

    // Proving ground PBR materials with normal maps & realistic non-blinding concrete
    let ground_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(ground_pbr.albedo),
        normal_map_texture: Some(ground_pbr.normal),
        metallic_roughness_texture: Some(ground_pbr.metallic_roughness),
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(32.0)),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..default()
    });
    let ramp_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(concrete_pbr.albedo.clone()),
        normal_map_texture: Some(concrete_pbr.normal.clone()),
        metallic_roughness_texture: Some(concrete_pbr.metallic_roughness.clone()),
        uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(2.5)),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..default()
    });
    let bump_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.80, 0.72),
        base_color_texture: Some(concrete_pbr.albedo),
        normal_map_texture: Some(concrete_pbr.normal),
        metallic_roughness_texture: Some(concrete_pbr.metallic_roughness),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..default()
    });
    let target_rha_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(target_rha_pbr.albedo),
        normal_map_texture: Some(target_rha_pbr.normal),
        metallic_roughness_texture: Some(target_rha_pbr.metallic_roughness),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..default()
    });
    let target_comp_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(target_comp_pbr.albedo),
        normal_map_texture: Some(target_comp_pbr.normal),
        metallic_roughness_texture: Some(target_comp_pbr.metallic_roughness),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        ..default()
    });
    let target_era_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(target_era_pbr.albedo),
        normal_map_texture: Some(target_era_pbr.normal),
        metallic_roughness_texture: Some(target_era_pbr.metallic_roughness),
        metallic: 1.0,
        perceptual_roughness: 1.0,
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

    // Proving ground range landmarks, target stands, berms, hills, and distant pines
    spawn_proving_ground_scenery(&mut commands, &mut meshes, &mut materials, &ground);

    spawn_tank_from_config(&mut commands, &mut meshes, &shared.tank_mats, &sim);

    let rig = CameraRig {
        raw_aim_yaw: 0.0,
        raw_aim_pitch: 0.02,
        aim_yaw: 0.0,
        aim_pitch: 0.02,
        cam_yaw: 0.0,
        cam_pitch: 0.16,
        distance: 8.2,
        focus: Vec3::new(0.0, 2.75, 0.0),
        sniper_mode: false,
        sniper_fov_deg: 15.0,
        tp_zoom_active: false,
        cursor_locked: false,
        free_look_active: false,
    };
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: settings.fov_deg.to_radians(),
            ..default()
        }),
        DistanceFog {
            color: Color::srgba(0.66, 0.74, 0.82, 1.0),
            falloff: FogFalloff::Linear {
                start: 115.0,
                end: 340.0,
            },
            ..default()
        },
        Transform::from_xyz(0.0, 4.1, 8.2).looking_at(rig.focus, Vec3::Y),
    ));

    let saved_files = list_saved_blueprints();
    commands.insert_resource(engine_audio);
    commands.insert_resource(settings);
    commands.insert_resource(shared);
    commands.insert_resource(rig);
    commands.insert_resource(BuilderState {
        draft: blueprint,
        open: true,
        pending_rebuild: None,
        saved_files,
        status_msg: None,
    });
    commands.insert_resource(SimResource {
        sim,
        accumulator: 0.0,
        smooth_throttle: 0.0,
        smooth_steer: 0.0,
        dust_timer: 0.0,
        track_mark_timer: 0.0,
        last_report: None,
        hit_cam_timer: 0.0,
        hit_cam_elapsed: 0.0,
        shots_fired: 0,
        penetrations: 0,
        ricochets: 0,
        lrf_distance: None,
        lrf_target: None,
        smoothed_aim_dist: 120.0,
        aim_world_point: None,
        aim_screen_pos: None,
        gun_screen_pos: None,
        suppress_fire_frame: false,
    });
}

fn handle_mode_and_settings(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
    mut rig: ResMut<CameraRig>,
    mut sim_res: ResMut<SimResource>,
    mut settings: ResMut<GameSettings>,
    mut builder: ResMut<BuilderState>,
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

    // Esc toggles Settings & Pause menu
    if keys.just_pressed(KeyCode::Escape) {
        settings.menu_open = !settings.menu_open;
        if settings.menu_open {
            rig.cursor_locked = false;
            cursor_options.grab_mode = CursorGrabMode::None;
            cursor_options.visible = true;
        } else if !builder.open {
            rig.cursor_locked = true;
            cursor_options.grab_mode = CursorGrabMode::Locked;
            cursor_options.visible = false;
        }
        return;
    }

    // Tab toggles Tank & Shell Builder
    if !ui_wants_keyboard && keys.just_pressed(KeyCode::Tab) {
        builder.open = !builder.open;
        if builder.open {
            settings.menu_open = false;
            rig.cursor_locked = false;
            cursor_options.grab_mode = CursorGrabMode::None;
            cursor_options.visible = true;
        } else {
            rig.cursor_locked = true;
            cursor_options.grab_mode = CursorGrabMode::Locked;
            cursor_options.visible = false;
        }
        return;
    }

    // Alt releases cursor without opening pause menu
    if rig.cursor_locked && keys.just_pressed(KeyCode::AltLeft) {
        rig.cursor_locked = false;
        cursor_options.grab_mode = CursorGrabMode::None;
        cursor_options.visible = true;
        return;
    }

    // Clicking on 3D view when menu is closed locks cursor for War Thunder aiming
    if !rig.cursor_locked
        && !settings.menu_open
        && !ui_wants_pointer
        && mouse_buttons.just_pressed(MouseButton::Left)
    {
        builder.open = false;
        rig.cursor_locked = true;
        cursor_options.grab_mode = CursorGrabMode::Locked;
        cursor_options.visible = false;
        sim_res.suppress_fire_frame = true;
        return;
    }

    // Shift or V toggles optical ring sight
    if !settings.menu_open
        && !ui_wants_keyboard
        && (keys.just_pressed(KeyCode::ShiftLeft) || keys.just_pressed(KeyCode::KeyV))
    {
        rig.sniper_mode = !rig.sniper_mode;
        if rig.sniper_mode {
            rig.cam_yaw = rig.aim_yaw;
            rig.cam_pitch = rig.aim_pitch;
        }
    }
}

fn handle_rebuild_requests(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut audio_assets: ResMut<Assets<AudioSource>>,
    mut engine_audio: ResMut<EngineAudioState>,
    shared: Res<SharedAssets>,
    mut builder: ResMut<BuilderState>,
    mut sim_res: ResMut<SimResource>,
    tank_entities: Query<Entity, With<TankVisualRoot>>,
    proj_entities: Query<Entity, With<ProjectileVisual>>,
    engine_entities: Query<Entity, With<EngineAudioMarker>>,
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
            sim_res.hit_cam_timer = 0.0;
        }
    }
    builder.draft = sim_res.sim.blueprint.clone();
    spawn_tank_from_config(&mut commands, &mut meshes, &shared.tank_mats, &sim_res.sim);
    rebuild_engine_audio_if_needed(
        &mut commands,
        &mut audio_assets,
        &mut engine_audio,
        &engine_entities,
        sim_res.sim.blueprint.engine_cylinders,
    );
}

fn update_camera_and_aim(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    mut contexts: EguiContexts,
    settings: Res<GameSettings>,
    mut sim_res: ResMut<SimResource>,
    mut rig: ResMut<CameraRig>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    if settings.menu_open {
        return;
    }

    let ui_wants_pointer = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
        .unwrap_or(false);
    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);

    let dt = time.delta_secs().min(0.05);
    let free_look = !ui_wants_keyboard && keys.pressed(KeyCode::KeyC);
    rig.free_look_active = free_look;

    let look_active =
        rig.cursor_locked || (!ui_wants_pointer && mouse_buttons.pressed(MouseButton::Right));

    if look_active {
        let base_sens = if rig.sniper_mode {
            0.0032 * settings.mouse_sensitivity_optic * (rig.sniper_fov_deg / 15.0)
        } else if rig.tp_zoom_active {
            0.0026 * settings.mouse_sensitivity_tp
        } else {
            0.0044 * settings.mouse_sensitivity_tp
        };
        let y_sign = if settings.invert_y { -1.0 } else { 1.0 };
        let dx = -mouse_motion.delta.x * base_sens;
        let dy = mouse_motion.delta.y * base_sens * y_sign;

        if free_look {
            rig.cam_yaw = wrap_angle(rig.cam_yaw + dx);
            rig.cam_pitch = (rig.cam_pitch + dy).clamp(-0.08, 1.15);
        } else {
            rig.raw_aim_yaw = wrap_angle(rig.raw_aim_yaw + dx);
            let aim_min = if rig.sniper_mode { -0.32 } else { -0.22 };
            let aim_max = if rig.sniper_mode { 0.25 } else { 0.42 };
            rig.raw_aim_pitch = (rig.raw_aim_pitch + dy).clamp(aim_min, aim_max);
        }
    }

    // Smooth low-pass filter on mouse aim so tiny pixel ticks never jitter the gun
    let smooth_speed = 6.0 + (1.0 - settings.mouse_smoothing.clamp(0.0, 0.95)) * 45.0;
    let aim_k = (1.0 - (-smooth_speed * dt).exp()).clamp(0.0, 1.0);
    rig.aim_yaw = wrap_angle(rig.aim_yaw + wrap_angle(rig.raw_aim_yaw - rig.aim_yaw) * aim_k);
    rig.aim_pitch += (rig.raw_aim_pitch - rig.aim_pitch) * aim_k;

    // Camera smoothly follows the independent aim circle when not holding C
    if !free_look {
        let yaw_diff = wrap_angle(rig.aim_yaw - rig.cam_yaw);
        let follow_rate = if rig.sniper_mode { 18.0 } else { 6.5 };
        let k = (1.0 - (-follow_rate * dt).exp()).clamp(0.0, 1.0);
        rig.cam_yaw = wrap_angle(rig.cam_yaw + yaw_diff * k);

        let target_cam_pitch = if rig.sniper_mode {
            rig.aim_pitch
        } else {
            (rig.aim_pitch + 0.14).clamp(0.02, 0.95)
        };
        rig.cam_pitch += (target_cam_pitch - rig.cam_pitch) * k;
    }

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
            rig.distance = (rig.distance - mouse_scroll.delta.y * 0.9).clamp(5.0, 22.0);
        }
    }

    // Compute world aim point with smoothed range so target-to-sky transitions never jerk the barrel
    let (turret_pos, _) = sim_res.sim.turret_pose();
    let aim_rot = Quat::from_euler(EulerRot::YXZ, rig.aim_yaw, -rig.aim_pitch, 0.0);
    let aim_dir = (aim_rot * Vec3::NEG_Z).normalize();
    let ray_origin_g = turret_pos + glam::Vec3::new(0.0, 0.7, 0.0);
    let aim_dir_g = glam::Vec3::new(aim_dir.x, aim_dir.y, aim_dir.z);
    let raw_dist = sim_res
        .sim
        .raycast_world(ray_origin_g, aim_dir_g, 600.0)
        .map(|p| p.distance(ray_origin_g).clamp(15.0, 400.0))
        .unwrap_or(280.0);
    let dist_k = (1.0 - (-10.0 * dt).exp()).clamp(0.0, 1.0);
    sim_res.smoothed_aim_dist += (raw_dist - sim_res.smoothed_aim_dist) * dist_k;
    let world_aim = ray_origin_g + aim_dir_g * sim_res.smoothed_aim_dist;
    sim_res.aim_world_point = Some(to_bevy_vec(world_aim));

    let Ok((mut cam_tf, mut proj)) = cam_q.single_mut() else {
        return;
    };

    if rig.sniper_mode {
        let (pivot_pos, turret_rot) = sim_res.sim.gun_pivot_pose();
        let sight_origin =
            to_bevy_vec(pivot_pos) + to_bevy_quat(turret_rot) * Vec3::new(0.45, 0.28, -0.55);
        let sight_rot = Quat::from_euler(EulerRot::YXZ, rig.cam_yaw, -rig.cam_pitch, 0.0);
        cam_tf.translation = sight_origin;
        cam_tf.rotation = sight_rot;

        if let Projection::Perspective(p) = &mut *proj {
            p.fov = rig.sniper_fov_deg.to_radians();
        }
    } else {
        let (hull_pos, _) = sim_res.sim.hull_pose();
        let bp = &sim_res.sim.blueprint;
        let focus_y = if free_look {
            bp.hull_height * 0.6 + 0.8
        } else {
            bp.hull_height + bp.turret_height + 0.95
        };
        let target_focus = to_bevy_vec(hull_pos) + Vec3::new(0.0, focus_y, 0.0);
        let lerp_t = (1.0 - (-10.0 * dt).exp()).clamp(0.0, 1.0);
        rig.focus = rig.focus.lerp(target_focus, lerp_t);

        let offset = Vec3::new(
            rig.distance * rig.cam_pitch.cos() * rig.cam_yaw.sin(),
            rig.distance * rig.cam_pitch.sin(),
            rig.distance * rig.cam_pitch.cos() * rig.cam_yaw.cos(),
        );
        cam_tf.translation = rig.focus + offset;
        cam_tf.look_at(rig.focus, Vec3::Y);

        let target_fov = if rig.tp_zoom_active {
            (settings.fov_deg * 0.52).clamp(24.0, 38.0)
        } else {
            settings.fov_deg
        };
        if let Projection::Perspective(p) = &mut *proj {
            let current = p.fov.to_degrees();
            let next = current + (target_fov - current) * (10.0 * dt).min(1.0);
            p.fov = next.to_radians();
        }
    }
}

fn step_simulation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
    settings: Res<GameSettings>,
    rig: Res<CameraRig>,
    mut sim_res: ResMut<SimResource>,
    mut builder: ResMut<BuilderState>,
    mut commands: Commands,
    shared: Res<SharedAssets>,
) {
    if settings.menu_open {
        return;
    }

    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);

    if !ui_wants_keyboard && keys.just_pressed(KeyCode::Backspace) {
        builder.pending_rebuild = Some(RebuildAction::ResetToSpawn);
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let mut raw_throttle = 0.0_f32;
    let mut raw_steer = 0.0_f32;
    let mut input = ControlInput::default();

    if !ui_wants_keyboard {
        if keys.pressed(KeyCode::KeyW) {
            raw_throttle += 1.0;
        }
        if keys.pressed(KeyCode::KeyS) {
            raw_throttle -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) {
            raw_steer += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) {
            raw_steer -= 1.0;
        }
        input.brake = keys.pressed(KeyCode::KeyB);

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

    // Smooth throttle and steering response so the tank feels heavy & planted
    let drive_rate = 3.0 + (1.0 - settings.drive_smoothing.clamp(0.1, 0.95)) * 18.0;
    let dk = (1.0 - (-drive_rate * dt).exp()).clamp(0.0, 1.0);
    sim_res.smooth_throttle += (raw_throttle - sim_res.smooth_throttle) * dk;
    sim_res.smooth_steer += (raw_steer - sim_res.smooth_steer) * dk;
    if raw_throttle == 0.0 && sim_res.smooth_throttle.abs() < 0.02 {
        sim_res.smooth_throttle = 0.0;
    }
    if raw_steer == 0.0 && sim_res.smooth_steer.abs() < 0.02 {
        sim_res.smooth_steer = 0.0;
    }

    input.throttle = sim_res.smooth_throttle;
    input.steer = sim_res.smooth_steer;
    input.aim_world_point = sim_res
        .aim_world_point
        .map(|p| glam::Vec3::new(p.x, p.y, p.z));

    sim_res.accumulator += dt;
    if sim_res.hit_cam_timer > 0.0 {
        sim_res.hit_cam_timer = (sim_res.hit_cam_timer - dt).max(0.0);
        sim_res.hit_cam_elapsed += dt;
    }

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
            let (muzzle_pos, muzzle_dir) = sim_res.sim.muzzle_pose();
            let mp = to_bevy_vec(muzzle_pos);
            let md = to_bevy_vec(muzzle_dir);
            let shell_type = sim_res.sim.blueprint.shell.shell_type;

            // Multi-layered muzzle flash, PointLight, sabot petals, smoke, and ground dust shockwave
            spawn_muzzle_blast_effects(
                &mut commands,
                &shared.fx,
                mp,
                md,
                shell_type,
                settings.smoke_effects,
            );
        }

        let reports: Vec<ShotReport> = sim_res.sim.recent_reports.clone();
        for rep in reports {
            match rep.outcome {
                PenetrationOutcome::Penetrated => sim_res.penetrations += 1,
                PenetrationOutcome::Ricochet => sim_res.ricochets += 1,
                PenetrationOutcome::NonPenetration | PenetrationOutcome::TerrainHit => {}
            }

            spawn_impact_effects(&mut commands, &shared.fx, &rep, settings.smoke_effects);

            if rep.armor_label.is_some() {
                sim_res.hit_cam_timer = 5.5;
                sim_res.hit_cam_elapsed = 0.0;
            }
            sim_res.last_report = Some(rep);
        }

        sim_res.accumulator -= FIXED_DT;
        steps += 1;
    }

    // Track dust kicks up behind rear wheels + persistent ground track ruts when driving
    let speed_kmh = sim_res.sim.telemetry().speed_kmh.abs();
    let (hull_pos, hull_rot) = sim_res.sim.hull_pose();
    if speed_kmh > 4.0 {
        sim_res.track_mark_timer -= dt;
        if sim_res.track_mark_timer <= 0.0 {
            sim_res.track_mark_timer = (1.6 / speed_kmh.max(4.0)).clamp(0.06, 0.28);
            let bp = &sim_res.sim.blueprint;
            let grounded_left = sim_res.sim.wheels.iter().any(|w| w.is_left && w.grounded);
            let grounded_right = sim_res.sim.wheels.iter().any(|w| !w.is_left && w.grounded);
            for (side, grounded) in [(-1.0_f32, grounded_left), (1.0_f32, grounded_right)] {
                if !grounded {
                    continue;
                }
                let local = glam::Vec3::new(side * bp.track_center_x(), 0.0, bp.hull_length * 0.36);
                let mut world = to_bevy_vec(hull_pos + hull_rot * local);
                if world.y < 1.9 {
                    world.y = 0.012;
                    let fwd = to_bevy_quat(hull_rot) * Vec3::NEG_Z;
                    let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or(Vec3::NEG_Z);
                    let yaw_rot = Quat::from_rotation_arc(Vec3::NEG_Z, flat_fwd);
                    commands.spawn((
                        TrackMarkVisual { ttl: 16.0 },
                        Mesh3d(shared.track_mark_mesh.clone()),
                        MeshMaterial3d(shared.track_mark_mat.clone()),
                        Transform {
                            translation: world,
                            rotation: yaw_rot,
                            ..default()
                        },
                    ));
                }
            }
        }
    }

    if settings.smoke_effects && speed_kmh > 8.0 {
        sim_res.dust_timer -= dt;
        if sim_res.dust_timer <= 0.0 {
            sim_res.dust_timer = (0.24 - speed_kmh * 0.0022).clamp(0.06, 0.22);
            let bp = &sim_res.sim.blueprint;
            for side in [-1.0_f32, 1.0] {
                let local = glam::Vec3::new(
                    side * bp.track_center_x(),
                    -bp.hull_height * 0.5 - bp.wheel_radius * 0.5,
                    bp.hull_length * 0.42,
                );
                let world = to_bevy_vec(hull_pos + hull_rot * local);
                commands.spawn((
                    TimedEffectVisual {
                        ttl: 1.05,
                        max_ttl: 1.05,
                        shrink: false,
                        velocity: Vec3::new(0.0, 0.95, 0.0),
                        gravity: -0.15,
                        drag: 1.8,
                        spin: Vec3::ZERO,
                        expand_rate: 1.7,
                    },
                    Mesh3d(shared.fx.smoke_mesh.clone()),
                    MeshMaterial3d(shared.fx.dust_mat.clone()),
                    Transform::from_translation(world).with_scale(Vec3::splat(0.55)),
                ));
            }
        }
    }

    if let Some((dist, _pos, name)) = sim_res.sim.laser_rangefinder(600.0) {
        sim_res.lrf_distance = Some(dist);
        sim_res.lrf_target = name;
    } else {
        sim_res.lrf_distance = None;
        sim_res.lrf_target = None;
    }
}

fn sync_audio_and_graphics(
    mut settings: ResMut<GameSettings>,
    sim_res: Res<SimResource>,
    shared: Res<SharedAssets>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sun_q: Query<&mut DirectionalLight, With<SunLightMarker>>,
    engine_q: Query<&mut AudioSink, With<EngineAudioMarker>>,
) {
    // Update sun shadows toggle
    if let Ok(mut sun) = sun_q.single_mut() {
        sun.shadow_maps_enabled = settings.shadows_enabled;
    }

    // Regenerate full armor PBR set (albedo + normal + metallic/roughness) when camo changes
    if settings.camo_dirty {
        settings.camo_dirty = false;
        let new_pbr = generate_armor_pbr(&mut images, settings.camo);
        if let Some(mut m) = materials.get_mut(&shared.tank_mats.hull) {
            m.base_color_texture = Some(new_pbr.albedo.clone());
            m.normal_map_texture = Some(new_pbr.normal.clone());
            m.metallic_roughness_texture = Some(new_pbr.metallic_roughness.clone());
        }
        if let Some(mut m) = materials.get_mut(&shared.tank_mats.turret) {
            m.base_color_texture = Some(new_pbr.albedo);
            m.normal_map_texture = Some(new_pbr.normal);
            m.metallic_roughness_texture = Some(new_pbr.metallic_roughness);
        }
    }

    // Update bassy cylinder-driven diesel engine loop
    let engine_vol = if settings.menu_open {
        0.0
    } else {
        settings.master_volume * settings.engine_volume
    };
    update_engine_audio(
        engine_q,
        sim_res.sim.drivetrain.rpm,
        sim_res.smooth_throttle.abs(),
        engine_vol,
    );
}

fn project_reticles(
    mut sim_res: ResMut<SimResource>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
) {
    let Ok((camera, cam_gtf)) = cam_q.single() else {
        return;
    };

    sim_res.aim_screen_pos = sim_res
        .aim_world_point
        .and_then(|pt| camera.world_to_viewport(cam_gtf, pt).ok());

    let (muzzle_pos, muzzle_dir) = sim_res.sim.muzzle_pose();
    let gun_world = if let Some((_dist, hit_pos, _)) = sim_res.sim.laser_rangefinder(600.0) {
        to_bevy_vec(hit_pos)
    } else {
        to_bevy_vec(muzzle_pos + muzzle_dir * 300.0)
    };
    sim_res.gun_screen_pos = camera.world_to_viewport(cam_gtf, gun_world).ok();
}

fn sync_tank_visuals(
    time: Res<Time>,
    sim_res: Res<SimResource>,
    mut hull_q: Query<
        &mut Transform,
        (
            With<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<TrackLinkVisual>,
            Without<SprocketVisual>,
        ),
    >,
    mut turret_q: Query<
        &mut Transform,
        (
            With<TurretVisual>,
            Without<HullVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<TrackLinkVisual>,
            Without<SprocketVisual>,
        ),
    >,
    mut barrel_q: Query<
        &mut Transform,
        (
            With<BarrelVisual>,
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<WheelVisual>,
            Without<TrackLinkVisual>,
            Without<SprocketVisual>,
        ),
    >,
    mut wheel_q: Query<
        (&WheelVisual, &mut Transform),
        (
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<TrackLinkVisual>,
            Without<SprocketVisual>,
        ),
    >,
    mut track_q: Query<
        (&TrackLinkVisual, &mut Transform),
        (
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<SprocketVisual>,
        ),
    >,
    mut sprocket_q: Query<
        (&SprocketVisual, &mut Transform),
        (
            Without<HullVisual>,
            Without<TurretVisual>,
            Without<BarrelVisual>,
            Without<WheelVisual>,
            Without<TrackLinkVisual>,
        ),
    >,
) {
    let sim = &sim_res.sim;
    let (hull_pos, hull_rot) = sim.hull_pose();
    let hull_pos_b = to_bevy_vec(hull_pos);
    let hull_rot_b = to_bevy_quat(hull_rot);

    // Smooth visual interpolation removes micro-stepping between 120Hz physics and monitor refresh
    let dt = time.delta_secs().min(0.05);
    let smooth = (1.0 - (-28.0 * dt).exp()).clamp(0.0, 1.0);

    let mut vis_hull_pos = hull_pos_b;
    let mut vis_hull_rot = hull_rot_b;
    if let Ok(mut tf) = hull_q.single_mut() {
        tf.translation = tf.translation.lerp(hull_pos_b, smooth);
        tf.rotation = tf.rotation.slerp(hull_rot_b, smooth);
        vis_hull_pos = tf.translation;
        vis_hull_rot = tf.rotation;
    }

    let (turret_pos, turret_rot) = sim.turret_pose();
    if let Ok(mut tf) = turret_q.single_mut() {
        tf.translation = tf.translation.lerp(to_bevy_vec(turret_pos), smooth);
        tf.rotation = tf.rotation.slerp(to_bevy_quat(turret_rot), smooth);
    }

    let (pivot_pos, gun_rot) = sim.gun_pivot_pose();
    let gun_rot_b = to_bevy_quat(gun_rot);
    if let Ok(mut tf) = barrel_q.single_mut() {
        let recoil_vec = gun_rot_b * Vec3::Z * sim.barrel_recoil_offset;
        let target_pos = to_bevy_vec(pivot_pos) + recoil_vec;
        tf.translation = tf.translation.lerp(target_pos, smooth);
        tf.rotation = tf.rotation.slerp(gun_rot_b, smooth);
    }

    for (wheel_vis, mut tf) in &mut wheel_q {
        if let Some(w) = sim.wheels.get(wheel_vis.index) {
            tf.translation = tf.translation.lerp(to_bevy_vec(w.world_center), smooth);
            tf.rotation = vis_hull_rot * Quat::from_rotation_x(w.spin_angle);
        }
    }

    // Update articulated track shoe links & rotating sprockets/idlers
    let mut track_links_q = track_q.transmute_lens::<(&TrackLinkVisual, &mut Transform)>();
    let mut sprockets_q = sprocket_q
        .transmute_lens_filtered::<(&SprocketVisual, &mut Transform), Without<TrackLinkVisual>>();
    update_articulated_tracks(
        sim,
        vis_hull_pos,
        vis_hull_rot,
        &mut track_links_q.query(),
        &mut sprockets_q.query(),
    );
}

fn sync_projectiles_and_effects(
    mut commands: Commands,
    time: Res<Time>,
    sim_res: Res<SimResource>,
    shared: Res<SharedAssets>,
    mut proj_q: Query<(Entity, &ProjectileVisual, &mut Transform)>,
    mut effect_q: Query<
        (Entity, &mut TimedEffectVisual, &mut Transform),
        (Without<ProjectileVisual>, Without<TrackMarkVisual>),
    >,
    mut light_q: Query<(Entity, &mut FlashLightEffect, &mut PointLight)>,
    mut mark_q: Query<(Entity, &mut TrackMarkVisual), Without<ProjectileVisual>>,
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
            spawn_projectile_visual(
                &mut commands,
                &shared.fx,
                p.id,
                p.shell.shell_type,
                to_bevy_vec(p.position),
                dir,
            );
        }
    }

    let dt = time.delta_secs();
    for (entity, mut eff, mut tf) in &mut effect_q {
        eff.ttl -= dt;
        if eff.ttl <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            if eff.gravity != 0.0 {
                eff.velocity.y -= eff.gravity * dt;
            }
            if eff.velocity != Vec3::ZERO {
                tf.translation += eff.velocity * dt;
                if eff.drag > 0.0 {
                    let damp = (1.0 - eff.drag * dt).max(0.0);
                    eff.velocity *= damp;
                }
            }
            if eff.spin != Vec3::ZERO {
                tf.rotate_x(eff.spin.x * dt);
                tf.rotate_y(eff.spin.y * dt);
                tf.rotate_z(eff.spin.z * dt);
            }
            if eff.expand_rate > 0.0 {
                let s = tf.scale.x + eff.expand_rate * dt;
                tf.scale = Vec3::splat(s);
            } else if eff.shrink {
                let s = (eff.ttl / eff.max_ttl.max(0.01)).clamp(0.12, 1.0);
                tf.scale = Vec3::splat(s);
            }
        }
    }

    for (entity, mut flash, mut light) in &mut light_q {
        flash.ttl -= dt;
        if flash.ttl <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            let t = (flash.ttl / flash.max_ttl.max(0.001)).clamp(0.0, 1.0);
            light.intensity = flash.peak_intensity * t * t;
        }
    }

    for (entity, mut mark) in &mut mark_q {
        mark.ttl -= dt;
        if mark.ttl <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn ui_system(
    mut contexts: EguiContexts,
    mut builder: ResMut<BuilderState>,
    mut settings: ResMut<GameSettings>,
    mut rig: ResMut<CameraRig>,
    mut cursor_options: Single<&mut CursorOptions>,
    mut exit: MessageWriter<AppExit>,
    sim_res: Res<SimResource>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let tel = sim_res.sim.telemetry();

    // 1) Reticle (hidden when pause menu is open)
    if !settings.menu_open {
        if rig.sniper_mode {
            draw_optical_ring_sight(ctx, &sim_res, &rig);
        } else {
            draw_third_person_reticle(ctx, &sim_res, &rig);
        }
    }

    // 2) Bottom-left War Thunder vehicle status
    if !rig.sniper_mode && !settings.menu_open {
        draw_bottom_left_status(ctx, &sim_res, &tel);
    }

    // 3) Top-right X-Ray Hit Camera
    if sim_res.hit_cam_timer > 0.0
        && !settings.menu_open
        && let Some(rep) = &sim_res.last_report
    {
        draw_xray_hit_camera(ctx, rep, sim_res.hit_cam_elapsed);
    }

    // 4) Settings & Pause Menu (Esc)
    if settings.menu_open {
        match draw_settings_menu(ctx, &mut settings) {
            MenuAction::None => {}
            MenuAction::Resume => {
                settings.menu_open = false;
                builder.open = false;
                rig.cursor_locked = true;
                cursor_options.grab_mode = CursorGrabMode::Locked;
                cursor_options.visible = false;
            }
            MenuAction::OpenBuilder => {
                settings.menu_open = false;
                builder.open = true;
                rig.cursor_locked = false;
                cursor_options.grab_mode = CursorGrabMode::None;
                cursor_options.visible = true;
            }
            MenuAction::ResetTank => {
                builder.pending_rebuild = Some(RebuildAction::ResetToSpawn);
                settings.menu_open = false;
            }
            MenuAction::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }

    // 5) Tank & Shell Builder (Tab or unlocked mode) with live shell cutaway & 3D tank preview
    if builder.open && !settings.menu_open {
        egui::Window::new("Tank & Shell Builder")
            .anchor(egui::Align2::LEFT_TOP, [10.0, 10.0])
            .default_width(330.0)
            .resizable(true)
            .collapsible(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.small("Click 3D view to drive | Tab: Builder | Esc: Settings");
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(610.0)
                    .show(ui, |ui| {
                        let mut changed_3d = false;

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

                        // Quick Camo selector right in the builder
                        let prev_camo = settings.camo;
                        egui::ComboBox::from_label("Camo")
                            .selected_text(settings.camo.label())
                            .show_ui(ui, |ui| {
                                for c in CamoPattern::ALL {
                                    ui.selectable_value(&mut settings.camo, c, c.label());
                                }
                            });
                        if settings.camo != prev_camo {
                            settings.camo_dirty = true;
                        }
                        ui.separator();

                        let d = &mut builder.draft;
                        ui.collapsing("1. Hull & Armor Shape", |ui| {
                            changed_3d |= ui
                                .add(egui::Slider::new(&mut d.mass_tons, 10.0..=100.0).text("Mass (t)"))
                                .changed();
                            changed_3d |= ui
                                .add(egui::Slider::new(&mut d.hull_length, 4.0..=9.0).text("Length (m)"))
                                .changed();
                            changed_3d |= ui
                                .add(egui::Slider::new(&mut d.hull_width, 2.2..=4.4).text("Width (m)"))
                                .changed();
                            changed_3d |= ui
                                .add(egui::Slider::new(&mut d.hull_height, 0.8..=1.8).text("Height (m)"))
                                .changed();
                            ui.separator();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.front_upper_slope, 0.04..=0.45)
                                        .text("Upper Glacis Slope"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.front_lower_tuck, 0.02..=0.30)
                                        .text("Lower Glacis Tuck"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.front_nose_height, -0.40..=0.40)
                                        .text("Nose Beak Height"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.rear_slope_tuck, 0.0..=0.25)
                                        .text("Rear Transom Slope"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.rear_top_drop, 0.0..=0.40)
                                        .text("Rear Deck Drop"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.hull_shape.belly_width_ratio, 0.55..=1.0)
                                        .text("Belly Width Ratio"),
                                )
                                .changed();
                            changed_3d |= ui
                                .checkbox(&mut d.hull_shape.side_skirts_enabled, "Ballistic Side Skirts")
                                .changed();
                            if d.hull_shape.side_skirts_enabled {
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.hull_shape.side_skirt_height, 0.20..=0.65)
                                            .text("Skirt Height"),
                                    )
                                    .changed();
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.hull_shape.side_skirt_panels, 1..=8)
                                            .text("Skirt Panels"),
                                    )
                                    .changed();
                            }
                        });

                        ui.collapsing("2. Engine & Mobility", |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Cylinders:");
                                for cyl in [4_u8, 6, 8, 10, 12, 16] {
                                    if ui
                                        .selectable_label(
                                            d.engine_cylinders == cyl,
                                            format!("V{}", cyl),
                                        )
                                        .clicked()
                                    {
                                        d.engine_cylinders = cyl;
                                        changed_3d = true;
                                    }
                                }
                            });
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.engine_power_hp, 300.0..=2500.0)
                                        .text("Power (hp)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.max_speed_kmh, 25.0..=90.0)
                                        .text("Max Fwd (km/h)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.max_reverse_kmh, 10.0..=45.0)
                                        .text("Max Rev (km/h)"),
                                )
                                .changed();
                            ui.label(format!(
                                "Power-to-weight: {:.1} hp/t  |  {} cyl",
                                d.power_to_weight_hp_per_ton(),
                                d.engine_cylinders
                            ));
                        });

                        ui.collapsing("3. Running Gear & Tracks", |ui| {
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.wheels_per_side, 4..=8)
                                        .text("Roadwheels / side"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.wheel_radius, 0.24..=0.48)
                                        .text("Wheel Radius (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.wheel_span_ratio, 0.56..=0.80)
                                        .text("Wheelbase Span"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.suspension_travel, 0.28..=0.75)
                                        .text("Suspension Travel (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.suspension_freq_hz, 1.0..=2.6)
                                        .text("Stiffness (Hz)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.damping_ratio, 0.3..=1.0).text("Damping"),
                                )
                                .changed();
                            ui.separator();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.sprocket_radius_ratio, 0.72..=1.20)
                                        .text("Sprocket Size"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.idler_radius_ratio, 0.68..=1.12)
                                        .text("Idler Size"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.sprocket_teeth, 8..=18)
                                        .text("Sprocket Teeth"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.return_rollers, 0..=5)
                                        .text("Return Rollers"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.running_gear.wheel_bolts, 0..=10)
                                        .text("Hub Bolts"),
                                )
                                .changed();
                            ui.separator();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.track_width, 0.34..=0.85)
                                        .text("Track Width (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.tracks.links_per_side, 38..=72)
                                        .text("Track Links / side"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.tracks.shoe_thickness, 0.035..=0.09)
                                        .text("Shoe Thickness (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.tracks.top_sag, 0.0..=0.06)
                                        .text("Track Top Sag (m)"),
                                )
                                .changed();
                        });

                        ui.collapsing("4. Turret Shape", |ui| {
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_length, 1.8..=4.5)
                                        .text("Length (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_width, 1.4..=3.4)
                                        .text("Width (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_height, 0.45..=1.15)
                                        .text("Height (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_offset_z, -1.6..=1.6)
                                        .text("Ring Offset Z (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_traverse_deg_s, 10.0..=70.0)
                                        .text("Traverse (deg/s)"),
                                )
                                .changed();
                            ui.separator();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_shape.front_width_ratio, 0.24..=0.92)
                                        .text("Front Wedge Width"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_shape.rear_width_ratio, 0.38..=0.95)
                                        .text("Rear Bustle Width"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_shape.cheek_z_ratio, -0.32..=0.18)
                                        .text("Cheek Peak Z"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_shape.roof_taper, 0.68..=1.0)
                                        .text("Roof Slope Taper"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.turret_shape.mantlet_width_ratio, 0.20..=0.55)
                                        .text("Mantlet Width"),
                                )
                                .changed();
                            changed_3d |= ui
                                .checkbox(&mut d.turret_shape.cupola_enabled, "Commander Cupola")
                                .changed();
                            if d.turret_shape.cupola_enabled {
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.turret_shape.cupola_radius, 0.18..=0.42)
                                            .text("Cupola Radius (m)"),
                                    )
                                    .changed();
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.turret_shape.cupola_offset_x, -0.32..=0.32)
                                            .text("Cupola Offset X"),
                                    )
                                    .changed();
                            }
                        });

                        ui.collapsing("5. Gun & Barrel", |ui| {
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.gun_caliber_mm, 57.0..=155.0)
                                        .text("Caliber (mm)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.barrel_length, 2.5..=7.5)
                                        .text("Barrel Len (m)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.reload_time_s, 0.8..=10.0)
                                        .text("Reload (s)"),
                                )
                                .changed();
                            changed_3d |= ui
                                .add(
                                    egui::Slider::new(&mut d.gun_shape.barrel_taper, 0.58..=1.0)
                                        .text("Barrel Taper"),
                                )
                                .changed();
                            changed_3d |= ui
                                .checkbox(&mut d.gun_shape.fume_extractor_enabled, "Bore Evacuator")
                                .changed();
                            if d.gun_shape.fume_extractor_enabled {
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.gun_shape.fume_extractor_pos, 0.22..=0.78)
                                            .text("Evacuator Pos"),
                                    )
                                    .changed();
                            }
                            changed_3d |= ui
                                .checkbox(&mut d.gun_shape.muzzle_brake_enabled, "Muzzle Brake")
                                .changed();
                        });

                        // Shell Designer with live cross-section cutaway diagram!
                        egui::CollapsingHeader::new("6. Shell Designer (Cutaway)")
                            .default_open(true)
                            .show(ui, |ui| {
                                d.shell.caliber_mm = d.gun_caliber_mm;
                                draw_shell_cutaway(ui, &d.shell);
                                ui.add_space(4.0);

                                ui.horizontal(|ui| {
                                    if ui.button("APFSDS").clicked() {
                                        d.shell = ShellBlueprint::apfsds_125mm();
                                        d.shell.caliber_mm = d.gun_caliber_mm;
                                        changed_3d = true;
                                    }
                                    if ui.button("HEAT-FS").clicked() {
                                        d.shell = ShellBlueprint::heat_fs_125mm();
                                        d.shell.caliber_mm = d.gun_caliber_mm;
                                        changed_3d = true;
                                    }
                                    if ui.button("HE-FRAG").clicked() {
                                        d.shell = ShellBlueprint::he_125mm();
                                        d.shell.caliber_mm = d.gun_caliber_mm;
                                        changed_3d = true;
                                    }
                                });

                                egui::ComboBox::from_label("Type")
                                    .selected_text(d.shell.shell_type.label())
                                    .show_ui(ui, |ui| {
                                        changed_3d |= ui
                                            .selectable_value(
                                                &mut d.shell.shell_type,
                                                ShellType::Apfsds,
                                                ShellType::Apfsds.label(),
                                            )
                                            .changed();
                                        changed_3d |= ui
                                            .selectable_value(
                                                &mut d.shell.shell_type,
                                                ShellType::HeatFs,
                                                ShellType::HeatFs.label(),
                                            )
                                            .changed();
                                        changed_3d |= ui
                                            .selectable_value(
                                                &mut d.shell.shell_type,
                                                ShellType::He,
                                                ShellType::He.label(),
                                            )
                                            .changed();
                                    });

                                if d.shell.shell_type == ShellType::Apfsds {
                                    egui::ComboBox::from_label("Core")
                                        .selected_text(d.shell.material.label())
                                        .show_ui(ui, |ui| {
                                            changed_3d |= ui
                                                .selectable_value(
                                                    &mut d.shell.material,
                                                    PenetratorMaterial::TungstenAlloy,
                                                    PenetratorMaterial::TungstenAlloy.label(),
                                                )
                                                .changed();
                                            changed_3d |= ui
                                                .selectable_value(
                                                    &mut d.shell.material,
                                                    PenetratorMaterial::DepletedUranium,
                                                    PenetratorMaterial::DepletedUranium.label(),
                                                )
                                                .changed();
                                            changed_3d |= ui
                                                .selectable_value(
                                                    &mut d.shell.material,
                                                    PenetratorMaterial::HardenedSteel,
                                                    PenetratorMaterial::HardenedSteel.label(),
                                                )
                                                .changed();
                                        });
                                    changed_3d |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut d.shell.rod_diameter_mm,
                                                14.0..=45.0,
                                            )
                                            .text("Rod dia (mm)"),
                                        )
                                        .changed();
                                    changed_3d |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut d.shell.rod_length_mm,
                                                250.0..=900.0,
                                            )
                                            .text("Rod len (mm)"),
                                        )
                                        .changed();
                                } else {
                                    changed_3d |= ui
                                        .add(
                                            egui::Slider::new(
                                                &mut d.shell.explosive_mass_kg,
                                                0.3..=8.0,
                                            )
                                            .text("Explosive (kg)"),
                                        )
                                        .changed();
                                }

                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(&mut d.shell.mass_kg, 1.5..=30.0)
                                            .text("Shell mass (kg)"),
                                    )
                                    .changed();
                                changed_3d |= ui
                                    .add(
                                        egui::Slider::new(
                                            &mut d.shell.muzzle_velocity_ms,
                                            500.0..=2100.0,
                                        )
                                        .text("Velocity (m/s)"),
                                    )
                                    .changed();

                                let pen0 = d
                                    .shell
                                    .estimate_penetration_mm(d.shell.muzzle_velocity_ms, 0.0);
                                let v1000 = d.shell.velocity_at_distance(1000.0);
                                let pen1000 = d.shell.estimate_penetration_mm(v1000, 0.0);
                                ui.separator();
                                ui.small(format!(
                                    "Est. RHA pen: {:.0} mm (0m) | {:.0} mm (1000m)",
                                    pen0, pen1000
                                ));
                            });

                        if changed_3d && settings.live_3d_preview {
                            builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                        }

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
                        ui.collapsing("Save / Load Config JSON", |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Save JSON").clicked() {
                                    let safe_name = sanitize_filename(&builder.draft.name);
                                    let path = blueprints_dir().join(format!("{}.json", safe_name));
                                    match builder.draft.save_to_file(&path) {
                                        Ok(()) => {
                                            builder.status_msg =
                                                Some(format!("Saved blueprints/{}.json", safe_name));
                                            builder.saved_files = list_saved_blueprints();
                                        }
                                        Err(e) => {
                                            builder.status_msg = Some(format!("Save error: {}", e));
                                        }
                                    }
                                }
                                if ui.button("Refresh").clicked() {
                                    builder.saved_files = list_saved_blueprints();
                                }
                            });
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

    Ok(())
}

fn draw_third_person_reticle(ctx: &egui::Context, sim_res: &SimResource, rig: &CameraRig) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_tp_reticle"),
    ));

    if !rig.free_look_active
        && let Some(apos) = sim_res.aim_screen_pos
    {
        let ap = egui::pos2(apos.x, apos.y);
        if rect.contains(ap) {
            let alpha = if rig.cursor_locked { 220 } else { 120 };
            let col = egui::Color32::from_rgba_unmultiplied(240, 242, 236, alpha);
            painter.circle_stroke(ap, 17.0, egui::Stroke::new(1.4, col));
            painter.circle_filled(ap, 1.6, col);
        }
    }

    if let Some(gpos) = sim_res.gun_screen_pos {
        let gp = egui::pos2(gpos.x, gpos.y);
        if rect.contains(gp) {
            let reload_total = sim_res.sim.blueprint.reload_time_s.max(0.1);
            let reload_rem = sim_res.sim.reload_timer_s;
            let reloading = reload_rem > 0.01;

            let base_col = if reloading {
                egui::Color32::from_rgba_unmultiplied(210, 85, 65, 225)
            } else {
                egui::Color32::from_rgba_unmultiplied(230, 235, 225, 225)
            };
            let stroke = egui::Stroke::new(1.3, base_col);
            painter.circle_stroke(gp, 7.5, stroke);
            painter.circle_filled(gp, 1.3, base_col);

            if reloading {
                let progress = (1.0 - reload_rem / reload_total).clamp(0.0, 1.0);
                draw_arc(
                    &painter,
                    gp,
                    12.5,
                    -FRAC_PI_2,
                    -FRAC_PI_2 + progress * TAU,
                    egui::Stroke::new(2.2, egui::Color32::from_rgba_unmultiplied(235, 95, 60, 235)),
                );
            }
        }
    }
}

fn draw_optical_ring_sight(ctx: &egui::Context, sim_res: &SimResource, rig: &CameraRig) {
    let rect = ctx.content_rect();
    let center = rect.center();
    let radius = rect.height().min(rect.width()) * 0.455;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_optical_sight"),
    ));

    painter.circle_stroke(
        center,
        radius,
        egui::Stroke::new(2.0, egui::Color32::from_rgba_unmultiplied(22, 24, 24, 245)),
    );

    let reticle_col = egui::Color32::from_rgba_unmultiplied(16, 18, 16, 230);
    let thin = egui::Stroke::new(1.15, reticle_col);
    let thick = egui::Stroke::new(2.2, reticle_col);

    let gap = 10.0;
    painter.line_segment(
        [egui::pos2(center.x - radius * 0.96, center.y), egui::pos2(center.x - gap, center.y)],
        thin,
    );
    painter.line_segment(
        [egui::pos2(center.x + gap, center.y), egui::pos2(center.x + radius * 0.96, center.y)],
        thin,
    );
    painter.line_segment(
        [egui::pos2(center.x - radius * 0.96, center.y), egui::pos2(center.x - radius * 0.58, center.y)],
        thick,
    );
    painter.line_segment(
        [egui::pos2(center.x + radius * 0.58, center.y), egui::pos2(center.x + radius * 0.96, center.y)],
        thick,
    );

    let mil_px = (radius / 26.0).max(8.0);
    for i in 1..=8 {
        let dx = i as f32 * mil_px;
        if dx > radius * 0.54 {
            break;
        }
        let tick_h = if i % 2 == 0 { 7.0 } else { 4.0 };
        for side in [-1.0_f32, 1.0] {
            let x = center.x + side * dx;
            painter.line_segment([egui::pos2(x, center.y), egui::pos2(x, center.y + tick_h)], thin);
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

    let drop_step = radius * 0.105;
    for i in 1..=6 {
        let y = center.y + i as f32 * drop_step;
        if y > center.y + radius * 0.82 {
            break;
        }
        let half_w = if i % 2 == 0 { 16.0 } else { 9.0 };
        painter.line_segment([egui::pos2(center.x - half_w, y), egui::pos2(center.x + half_w, y)], thin);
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

    painter.line_segment([center, center + egui::vec2(-7.0, 9.0)], egui::Stroke::new(1.5, reticle_col));
    painter.line_segment([center, center + egui::vec2(7.0, 9.0)], egui::Stroke::new(1.5, reticle_col));

    let reload_rem = sim_res.sim.reload_timer_s;
    if reload_rem > 0.01 {
        let progress = (1.0 - reload_rem / sim_res.sim.blueprint.reload_time_s.max(0.1)).clamp(0.0, 1.0);
        draw_arc(
            &painter,
            center,
            18.0,
            -FRAC_PI_2,
            -FRAC_PI_2 + progress * TAU,
            egui::Stroke::new(2.0, egui::Color32::from_rgba_unmultiplied(220, 75, 50, 225)),
        );
    }

    if let Some(gpos) = sim_res.gun_screen_pos {
        let gp = egui::pos2(gpos.x, gpos.y);
        if (gp - center).length() < radius * 0.92 {
            let lag_col = egui::Color32::from_rgba_unmultiplied(210, 45, 35, 190);
            painter.circle_stroke(gp, 5.0, egui::Stroke::new(1.1, lag_col));
        }
    }

    let zoom = 60.0 / rig.sniper_fov_deg.max(1.0);
    let lrf = match sim_res.lrf_distance {
        Some(d) => format!("{:04.0} m", d),
        None => "---- m".to_string(),
    };
    let breech = if reload_rem <= 0.01 {
        "RDY".to_string()
    } else {
        format!("RLD {:.1}s", reload_rem)
    };
    let fcs_line = format!(
        "{:.1}x   LRF {}   {}   {}",
        zoom, lrf, sim_res.sim.blueprint.shell.name, breech
    );
    painter.text(
        egui::pos2(center.x, center.y + radius * 0.88),
        egui::Align2::CENTER_CENTER,
        fcs_line,
        egui::FontId::monospace(12.0),
        egui::Color32::from_rgba_unmultiplied(25, 28, 25, 235),
    );
}

fn draw_bottom_left_status(
    ctx: &egui::Context,
    sim_res: &SimResource,
    tel: &tank_core::TankTelemetry,
) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_bl_status"),
    ));

    let center = egui::pos2(rect.left() + 72.0, rect.bottom() - 72.0);
    let r = 56.0;
    painter.circle_filled(
        center,
        r,
        egui::Color32::from_rgba_unmultiplied(22, 26, 30, 150),
    );
    painter.circle_stroke(
        center,
        r,
        egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(180, 190, 195, 110)),
    );

    let hull_rect = egui::Rect::from_center_size(center, egui::vec2(22.0, 42.0));
    painter.rect_stroke(
        hull_rect,
        2.0,
        egui::Stroke::new(1.5, egui::Color32::from_rgba_unmultiplied(210, 220, 215, 210)),
        egui::StrokeKind::Middle,
    );

    let yaw = -sim_res.sim.turret_yaw_rad;
    let dir = egui::vec2(yaw.sin(), -yaw.cos());
    painter.circle_stroke(
        center,
        8.5,
        egui::Stroke::new(1.4, egui::Color32::from_rgba_unmultiplied(225, 235, 225, 230)),
    );
    painter.line_segment(
        [center + dir * 7.0, center + dir * 32.0],
        egui::Stroke::new(2.2, egui::Color32::from_rgba_unmultiplied(235, 240, 230, 240)),
    );

    let panel_left = center.x + r + 8.0;
    let panel_rect = egui::Rect::from_min_max(
        egui::pos2(panel_left, center.y - 44.0),
        egui::pos2(panel_left + 158.0, center.y + 46.0),
    );
    painter.rect_filled(
        panel_rect,
        4.0,
        egui::Color32::from_rgba_unmultiplied(16, 20, 24, 185),
    );
    painter.rect_stroke(
        panel_rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(120, 138, 145, 110)),
        egui::StrokeKind::Middle,
    );

    let text_x = panel_left + 10.0;
    let font = egui::FontId::monospace(12.0);
    let col = egui::Color32::from_rgba_unmultiplied(235, 240, 235, 245);
    painter.text(
        egui::pos2(text_x, center.y - 28.0),
        egui::Align2::LEFT_CENTER,
        format!("GEAR  {}", tel.gear_label),
        font.clone(),
        col,
    );
    painter.text(
        egui::pos2(text_x, center.y - 11.0),
        egui::Align2::LEFT_CENTER,
        format!("RPM   {:.0}", tel.rpm),
        font.clone(),
        col,
    );
    painter.text(
        egui::pos2(text_x, center.y + 6.0),
        egui::Align2::LEFT_CENTER,
        format!("SPD   {:+.0} km/h", tel.speed_kmh),
        font.clone(),
        col,
    );
    let lrf_str = match sim_res.lrf_distance {
        Some(dist) => format!("LRF   {:.0} m", dist),
        None => "LRF   ---- m".to_string(),
    };
    painter.text(
        egui::pos2(text_x, center.y + 23.0),
        egui::Align2::LEFT_CENTER,
        lrf_str,
        font.clone(),
        egui::Color32::from_rgba_unmultiplied(150, 225, 245, 245),
    );
    painter.text(
        egui::pos2(text_x, center.y + 37.0),
        egui::Align2::LEFT_CENTER,
        sim_res.sim.blueprint.shell.name.as_str(),
        egui::FontId::monospace(10.0),
        egui::Color32::from_rgba_unmultiplied(220, 195, 125, 235),
    );
}

fn draw_xray_hit_camera(ctx: &egui::Context, rep: &ShotReport, elapsed: f32) {
    let rect = ctx.content_rect();
    let box_w = 290.0;
    let box_h = 175.0;
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.right() - box_w - 12.0, rect.top() + 12.0),
        egui::vec2(box_w, box_h),
    );
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("wt_xray_hitcam"),
    ));

    painter.rect_filled(
        box_rect,
        4.0,
        egui::Color32::from_rgba_unmultiplied(16, 20, 24, 215),
    );
    painter.rect_stroke(
        box_rect,
        4.0,
        egui::Stroke::new(1.2, egui::Color32::from_rgba_unmultiplied(110, 125, 135, 160)),
        egui::StrokeKind::Middle,
    );

    let title_col = match rep.outcome {
        PenetrationOutcome::Penetrated => egui::Color32::from_rgb(245, 110, 70),
        PenetrationOutcome::Ricochet => egui::Color32::from_rgb(240, 210, 95),
        PenetrationOutcome::NonPenetration => egui::Color32::from_rgb(195, 200, 205),
        PenetrationOutcome::TerrainHit => egui::Color32::GRAY,
    };
    painter.text(
        egui::pos2(box_rect.center().x, box_rect.top() + 14.0),
        egui::Align2::CENTER_CENTER,
        rep.outcome.label(),
        egui::FontId::monospace(13.0),
        title_col,
    );

    let diag_center = egui::pos2(box_rect.center().x, box_rect.top() + 86.0);
    let obliq_rad = rep.obliquity_deg.clamp(0.0, 82.0).to_radians();
    let plate_dir = egui::vec2(obliq_rad.sin(), -obliq_rad.cos());
    let plate_norm = egui::vec2(-plate_dir.y, plate_dir.x);
    let plate_half_h = 46.0;
    let plate_half_t = (rep.effective_armor_mm / 40.0).clamp(6.0, 16.0);

    let corners = [
        diag_center + plate_dir * plate_half_h - plate_norm * plate_half_t,
        diag_center + plate_dir * plate_half_h + plate_norm * plate_half_t,
        diag_center - plate_dir * plate_half_h + plate_norm * plate_half_t,
        diag_center - plate_dir * plate_half_h - plate_norm * plate_half_t,
    ];
    painter.add(egui::Shape::convex_polygon(
        corners.to_vec(),
        egui::Color32::from_rgba_unmultiplied(95, 115, 130, 150),
        egui::Stroke::new(1.4, egui::Color32::from_rgba_unmultiplied(185, 205, 220, 220)),
    ));

    let anim_t = (elapsed / 0.35).clamp(0.0, 1.0);
    let start_pt = egui::pos2(box_rect.left() + 20.0, diag_center.y);
    let hit_pt = diag_center - egui::vec2(plate_half_t * 0.6, 0.0);
    let cur_tip = start_pt + (hit_pt - start_pt) * anim_t;
    painter.line_segment(
        [start_pt, cur_tip],
        egui::Stroke::new(2.2, egui::Color32::from_rgb(245, 215, 110)),
    );

    if anim_t >= 0.95 {
        match rep.outcome {
            PenetrationOutcome::Penetrated => {
                let spall_t = ((elapsed - 0.32) / 0.45).clamp(0.0, 1.0);
                let exit_pt = diag_center + egui::vec2(plate_half_t * 0.8, 0.0);
                painter.line_segment(
                    [hit_pt, exit_pt],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(255, 130, 50)),
                );
                for i in -3_i32..=3 {
                    let spread = (i as f32) * 0.14;
                    let len = (82.0 - (i.abs() as f32) * 9.0) * spall_t;
                    let end = exit_pt + egui::vec2(spread.cos(), spread.sin()) * len;
                    let col = if i == 0 {
                        egui::Color32::from_rgb(255, 210, 90)
                    } else {
                        egui::Color32::from_rgba_unmultiplied(245, 95, 45, 220)
                    };
                    painter.line_segment([exit_pt, end], egui::Stroke::new(1.5, col));
                }
            }
            PenetrationOutcome::Ricochet => {
                let ric_t = ((elapsed - 0.32) / 0.35).clamp(0.0, 1.0);
                let bounce_end = hit_pt + egui::vec2(-35.0, -55.0) * ric_t;
                painter.line_segment(
                    [hit_pt, bounce_end],
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(245, 220, 95)),
                );
            }
            PenetrationOutcome::NonPenetration | PenetrationOutcome::TerrainHit => {
                painter.circle_stroke(
                    hit_pt,
                    8.0,
                    egui::Stroke::new(1.6, egui::Color32::from_rgb(220, 110, 90)),
                );
            }
        }
    }

    let armor_str = rep.armor_label.as_deref().unwrap_or("Armor");
    painter.text(
        egui::pos2(box_rect.left() + 10.0, box_rect.bottom() - 28.0),
        egui::Align2::LEFT_CENTER,
        format!("{} @ {:.0}°  ({:.0} m)", armor_str, rep.obliquity_deg, rep.distance_m),
        egui::FontId::monospace(10.5),
        egui::Color32::from_rgba_unmultiplied(210, 218, 224, 230),
    );
    painter.text(
        egui::pos2(box_rect.left() + 10.0, box_rect.bottom() - 13.0),
        egui::Align2::LEFT_CENTER,
        format!(
            "Pen {:.0} mm vs Eff {:.0} mm  |  {:.0} m/s",
            rep.penetration_mm, rep.effective_armor_mm, rep.impact_speed_ms
        ),
        egui::FontId::monospace(10.5),
        egui::Color32::from_rgba_unmultiplied(180, 195, 205, 230),
    );
}

fn draw_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    stroke: egui::Stroke,
) {
    let steps = 28;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = start_angle + (end_angle - start_angle) * t;
        pts.push(center + egui::vec2(a.cos(), a.sin()) * radius);
    }
    painter.add(egui::Shape::line(pts, stroke));
}

fn wrap_angle(mut a: f32) -> f32 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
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
