use std::collections::HashMap;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use tank_core::{
    ControlInput, ImpactEvent, ObstacleKind, ProvingGround, TankBlueprint, TankSimulation,
    sim::FIXED_DT,
};

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.56, 0.70, 0.84)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Tank Simulator — Proving Ground MVP".into(),
                resolution: (1440, 860).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_systems(Startup, setup_scene)
        .add_systems(
            Update,
            (
                handle_rebuild_requests,
                step_simulation,
                sync_tank_visuals,
                sync_projectiles_and_impacts,
                update_camera,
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
    last_impact: Option<ImpactEvent>,
    impact_banner_timer: f32,
    shots_fired: u32,
    target_hits: u32,
}

#[derive(Resource)]
struct BuilderState {
    draft: TankBlueprint,
    show_builder: bool,
    pending_rebuild: Option<RebuildAction>,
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
}

#[derive(Resource)]
struct SharedAssets {
    hull_mat: Handle<StandardMaterial>,
    turret_mat: Handle<StandardMaterial>,
    barrel_mat: Handle<StandardMaterial>,
    wheel_mat: Handle<StandardMaterial>,
    wheel_hub_mat: Handle<StandardMaterial>,
    tracer_mesh: Handle<Mesh>,
    tracer_mat: Handle<StandardMaterial>,
    impact_mesh: Handle<Mesh>,
    impact_hit_mat: Handle<StandardMaterial>,
    impact_ground_mat: Handle<StandardMaterial>,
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
struct ProjectileVisual {
    id: u64,
}

#[derive(Component)]
struct ImpactVisual {
    ttl: f32,
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let blueprint = TankBlueprint::modern_mbt();
    let ground = ProvingGround::standard();
    let sim = TankSimulation::new(blueprint.clone(), ground.clone());

    // Lighting
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.85, 0.90, 0.98),
        brightness: 350.0,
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

    // Shared tank & projectile materials
    let shared = SharedAssets {
        hull_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.28, 0.34, 0.24),
            metallic: 0.25,
            perceptual_roughness: 0.65,
            ..default()
        }),
        turret_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.25, 0.31, 0.22),
            metallic: 0.30,
            perceptual_roughness: 0.60,
            ..default()
        }),
        barrel_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.20, 0.18),
            metallic: 0.55,
            perceptual_roughness: 0.45,
            ..default()
        }),
        wheel_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.12, 0.13, 0.14),
            metallic: 0.15,
            perceptual_roughness: 0.85,
            ..default()
        }),
        wheel_hub_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.42, 0.45, 0.36),
            metallic: 0.4,
            perceptual_roughness: 0.5,
            ..default()
        }),
        tracer_mesh: meshes.add(Capsule3d::new(0.08, 0.9)),
        tracer_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.25),
            emissive: LinearRgba::new(14.0, 8.0, 1.5, 1.0),
            ..default()
        }),
        impact_mesh: meshes.add(Sphere::new(0.45)),
        impact_hit_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.35, 0.1),
            emissive: LinearRgba::new(10.0, 2.5, 0.3, 1.0),
            ..default()
        }),
        impact_ground_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.72, 0.35),
            emissive: LinearRgba::new(3.0, 1.8, 0.4, 1.0),
            ..default()
        }),
    };

    // Build proving ground meshes identically to physics obstacles
    let ground_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.37, 0.39, 0.31),
        perceptual_roughness: 0.95,
        ..default()
    });
    let ramp_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.55, 0.56, 0.54),
        perceptual_roughness: 0.85,
        ..default()
    });
    let bump_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.48, 0.44, 0.36),
        perceptual_roughness: 0.90,
        ..default()
    });
    let target_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.22, 0.16),
        metallic: 0.4,
        perceptual_roughness: 0.5,
        ..default()
    });

    for obs in &ground.obstacles {
        let mat = match obs.kind {
            ObstacleKind::Ground => ground_mat.clone(),
            ObstacleKind::ConcreteRamp | ObstacleKind::SideSlope => ramp_mat.clone(),
            ObstacleKind::Bump => bump_mat.clone(),
            ObstacleKind::TargetPlate => target_mat.clone(),
        };
        let size = obs.half_extents * 2.0;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(mat),
            Transform {
                translation: Vec3::new(obs.center.x, obs.center.y, obs.center.z),
                rotation: Quat::from_xyzw(
                    obs.rotation.x,
                    obs.rotation.y,
                    obs.rotation.z,
                    obs.rotation.w,
                ),
                ..default()
            },
        ));
    }

    // Subtle ground grid strips for speed & distance sense
    let grid_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.31, 0.33, 0.27),
        perceptual_roughness: 0.98,
        ..default()
    });
    let strip_x_mesh = meshes.add(Cuboid::new(260.0, 0.01, 0.18));
    let strip_z_mesh = meshes.add(Cuboid::new(0.18, 0.01, 260.0));
    for i in -12..=12 {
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

    // Spawn initial tank visuals
    spawn_tank_visuals(&mut commands, &mut meshes, &shared, &sim);

    // Camera
    let rig = CameraRig {
        yaw: 0.45,
        pitch: 0.32,
        distance: 13.5,
        focus: Vec3::new(0.0, 1.5, 0.0),
    };
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(7.0, 6.0, 12.0).looking_at(rig.focus, Vec3::Y),
    ));

    commands.insert_resource(shared);
    commands.insert_resource(rig);
    commands.insert_resource(BuilderState {
        draft: blueprint,
        show_builder: true,
        pending_rebuild: None,
    });
    commands.insert_resource(SimResource {
        sim,
        accumulator: 0.0,
        last_impact: None,
        impact_banner_timer: 0.0,
        shots_fired: 0,
        target_hits: 0,
    });
}

fn spawn_tank_visuals(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    shared: &SharedAssets,
    sim: &TankSimulation,
) {
    let bp = &sim.blueprint;

    // Hull
    let hull_mesh = meshes.add(Cuboid::new(bp.hull_width, bp.hull_height, bp.hull_length));
    let glacis_mesh = meshes.add(Cuboid::new(
        bp.hull_width * 0.92,
        bp.hull_height * 0.45,
        bp.hull_length * 0.22,
    ));
    let skirt_mesh = meshes.add(Cuboid::new(0.08, bp.hull_height * 0.42, bp.hull_length * 0.92));

    commands
        .spawn((
            TankVisualRoot,
            HullVisual,
            Mesh3d(hull_mesh),
            MeshMaterial3d(shared.hull_mat.clone()),
            Transform::default(),
        ))
        .with_children(|parent| {
            // Front sloped glacis cue so forward direction is obvious
            parent.spawn((
                Mesh3d(glacis_mesh),
                MeshMaterial3d(shared.turret_mat.clone()),
                Transform::from_xyz(0.0, bp.hull_height * 0.15, -bp.hull_length * 0.42)
                    .with_rotation(Quat::from_rotation_x(0.45)),
            ));
            // Left & right side skirts
            for side in [-1.0_f32, 1.0] {
                parent.spawn((
                    Mesh3d(skirt_mesh.clone()),
                    MeshMaterial3d(shared.hull_mat.clone()),
                    Transform::from_xyz(
                        side * (bp.hull_width * 0.5 + 0.02),
                        -bp.hull_height * 0.28,
                        0.0,
                    ),
                ));
            }
        });

    // Turret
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

    // Gun barrel (cylinder along Y rotated into -Z)
    let barrel_radius = (bp.gun_caliber_mm / 1000.0 * 0.65).clamp(0.045, 0.14);
    let barrel_mesh = meshes.add(Cylinder::new(barrel_radius, bp.barrel_length));
    let fume_extractor_mesh = meshes.add(Cylinder::new(barrel_radius * 1.45, bp.barrel_length * 0.16));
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
            // Bore evacuator (fume extractor)
            parent.spawn((
                Mesh3d(fume_extractor_mesh),
                MeshMaterial3d(shared.turret_mat.clone()),
                Transform::from_xyz(0.0, 0.0, -bp.barrel_length * 0.45)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
        });

    // Road wheels (each moves with suspension and spins)
    let wheel_mesh = meshes.add(Cylinder::new(bp.wheel_radius, bp.track_width));
    let hub_bar_mesh = meshes.add(Cuboid::new(
        bp.track_width + 0.03,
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
                // Cylinder aligned along X axis (axle)
                parent.spawn((
                    Mesh3d(wheel_mesh.clone()),
                    MeshMaterial3d(shared.wheel_mat.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ));
                // Contrasting bar so wheel spin is clearly visible
                parent.spawn((
                    Mesh3d(hub_bar_mesh.clone()),
                    MeshMaterial3d(shared.wheel_hub_mat.clone()),
                    Transform::default(),
                ));
            });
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
            sim_res.last_impact = None;
        }
    }
    builder.draft = sim_res.sim.blueprint.clone();
    spawn_tank_visuals(&mut commands, &mut meshes, &shared, &sim_res.sim);
}

fn step_simulation(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
    mut sim_res: ResMut<SimResource>,
    mut builder: ResMut<BuilderState>,
    mut commands: Commands,
    shared: Res<SharedAssets>,
) {
    let ui_wants_keyboard = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_keyboard_input())
        .unwrap_or(false);
    let ui_wants_pointer = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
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
        input.brake = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::KeyB);

        if keys.pressed(KeyCode::KeyQ) || keys.pressed(KeyCode::ArrowLeft) {
            input.turret_yaw_input += 1.0;
        }
        if keys.pressed(KeyCode::KeyE) || keys.pressed(KeyCode::ArrowRight) {
            input.turret_yaw_input -= 1.0;
        }
        if keys.pressed(KeyCode::KeyR) || keys.pressed(KeyCode::ArrowUp) {
            input.gun_pitch_input += 1.0;
        }
        if keys.pressed(KeyCode::KeyF) || keys.pressed(KeyCode::ArrowDown) {
            input.gun_pitch_input -= 1.0;
        }
        if keys.just_pressed(KeyCode::Space) {
            input.fire = true;
        }
    }
    if !ui_wants_pointer && mouse_buttons.just_pressed(MouseButton::Left) {
        input.fire = true;
    }

    let dt = time.delta_secs().min(0.05);
    sim_res.accumulator += dt;
    if sim_res.impact_banner_timer > 0.0 {
        sim_res.impact_banner_timer = (sim_res.impact_banner_timer - dt).max(0.0);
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
        }

        let impacts: Vec<ImpactEvent> = sim_res.sim.recent_impacts.clone();
        for ev in impacts {
            if ev.hit_target {
                sim_res.target_hits += 1;
            }
            let mat = if ev.hit_target {
                shared.impact_hit_mat.clone()
            } else {
                shared.impact_ground_mat.clone()
            };
            commands.spawn((
                ImpactVisual { ttl: 2.5 },
                Mesh3d(shared.impact_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(ev.position.x, ev.position.y, ev.position.z),
            ));
            sim_res.last_impact = Some(ev);
            sim_res.impact_banner_timer = 4.0;
        }

        sim_res.accumulator -= FIXED_DT;
        steps += 1;
    }
}

fn sync_tank_visuals(
    sim_res: Res<SimResource>,
    mut hull_q: Query<&mut Transform, (With<HullVisual>, Without<TurretVisual>, Without<BarrelVisual>, Without<WheelVisual>)>,
    mut turret_q: Query<&mut Transform, (With<TurretVisual>, Without<HullVisual>, Without<BarrelVisual>, Without<WheelVisual>)>,
    mut barrel_q: Query<&mut Transform, (With<BarrelVisual>, Without<HullVisual>, Without<TurretVisual>, Without<WheelVisual>)>,
    mut wheel_q: Query<(&WheelVisual, &mut Transform), (Without<HullVisual>, Without<TurretVisual>, Without<BarrelVisual>)>,
) {
    let sim = &sim_res.sim;
    let (hull_pos, hull_rot) = sim.hull_pose();
    let hull_rot_bevy = to_bevy_quat(hull_rot);

    if let Ok(mut tf) = hull_q.single_mut() {
        tf.translation = to_bevy_vec(hull_pos);
        tf.rotation = hull_rot_bevy;
    }

    let (turret_pos, turret_rot) = sim.turret_pose();
    if let Ok(mut tf) = turret_q.single_mut() {
        tf.translation = to_bevy_vec(turret_pos);
        tf.rotation = to_bevy_quat(turret_rot);
    }

    let (pivot_pos, gun_rot) = sim.gun_pivot_pose();
    let gun_rot_bevy = to_bevy_quat(gun_rot);
    if let Ok(mut tf) = barrel_q.single_mut() {
        let recoil_vec = gun_rot_bevy * Vec3::Z * sim.barrel_recoil_offset;
        tf.translation = to_bevy_vec(pivot_pos) + recoil_vec;
        tf.rotation = gun_rot_bevy;
    }

    for (wheel_vis, mut tf) in &mut wheel_q {
        if let Some(w) = sim.wheels.get(wheel_vis.index) {
            tf.translation = to_bevy_vec(w.world_center);
            tf.rotation = hull_rot_bevy * Quat::from_rotation_x(w.spin_angle);
        }
    }
}

fn sync_projectiles_and_impacts(
    mut commands: Commands,
    time: Res<Time>,
    sim_res: Res<SimResource>,
    shared: Res<SharedAssets>,
    mut proj_q: Query<(Entity, &ProjectileVisual, &mut Transform)>,
    mut impact_q: Query<(Entity, &mut ImpactVisual, &mut Transform), Without<ProjectileVisual>>,
) {
    let active: HashMap<u64, _> = sim_res
        .sim
        .projectiles
        .iter()
        .map(|p| (p.id, p))
        .collect();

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
    for (entity, mut impact, mut tf) in &mut impact_q {
        impact.ttl -= dt;
        if impact.ttl <= 0.0 {
            commands.entity(entity).despawn();
        } else {
            let s = (impact.ttl / 2.5).clamp(0.2, 1.0);
            tf.scale = Vec3::splat(s);
        }
    }
}

fn update_camera(
    time: Res<Time>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_scroll: Res<AccumulatedMouseScroll>,
    mut contexts: EguiContexts,
    sim_res: Res<SimResource>,
    mut rig: ResMut<CameraRig>,
    mut cam_q: Query<&mut Transform, With<Camera3d>>,
) {
    let ui_wants_pointer = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
        .unwrap_or(false);

    if !ui_wants_pointer {
        if mouse_buttons.pressed(MouseButton::Right) {
            rig.yaw -= mouse_motion.delta.x * 0.0055;
            rig.pitch = (rig.pitch + mouse_motion.delta.y * 0.0045).clamp(0.06, 1.25);
        }
        if mouse_scroll.delta.y.abs() > 0.0 {
            rig.distance = (rig.distance - mouse_scroll.delta.y * 1.1).clamp(5.0, 45.0);
        }
    }

    let (hull_pos, _) = sim_res.sim.hull_pose();
    let target_focus = to_bevy_vec(hull_pos) + Vec3::new(0.0, 1.2, 0.0);
    let lerp_t = (1.0 - (-8.0 * time.delta_secs()).exp()).clamp(0.0, 1.0);
    rig.focus = rig.focus.lerp(target_focus, lerp_t);

    let offset = Vec3::new(
        rig.distance * rig.pitch.cos() * rig.yaw.sin(),
        rig.distance * rig.pitch.sin(),
        rig.distance * rig.pitch.cos() * rig.yaw.cos(),
    );

    if let Ok(mut cam_tf) = cam_q.single_mut() {
        cam_tf.translation = rig.focus + offset;
        cam_tf.look_at(rig.focus, Vec3::Y);
    }
}

fn ui_system(
    mut contexts: EguiContexts,
    mut builder: ResMut<BuilderState>,
    sim_res: Res<SimResource>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let tel = sim_res.sim.telemetry();

    // Left floating panel: Tank Builder
    egui::Window::new("Tank Builder (MVP)")
        .anchor(egui::Align2::LEFT_TOP, [12.0, 12.0])
        .default_width(305.0)
        .resizable(true)
        .collapsible(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Tank Builder (MVP)");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut builder.show_builder, "Edit");
                });
            });
            ui.separator();

            if builder.show_builder {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label("Presets:");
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
                            egui::Slider::new(&mut d.muzzle_velocity_ms, 600.0..=2000.0)
                                .text("Muzzle vel (m/s)"),
                        );
                        ui.add(
                            egui::Slider::new(&mut d.shell_mass_kg, 2.0..=25.0)
                                .text("Shell mass (kg)"),
                        );
                        ui.add(
                            egui::Slider::new(&mut d.reload_time_s, 0.8..=10.0)
                                .text("Reload (s)"),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Apply & Rebuild Tank").clicked() {
                            builder.pending_rebuild = Some(RebuildAction::RebuildInPlace);
                        }
                        if ui.button("Reset to Spawn").clicked() {
                            builder.pending_rebuild = Some(RebuildAction::ResetToSpawn);
                        }
                    });
                });
            }
        });

    // Top-right HUD: Telemetry & Controls
    egui::Window::new("Telemetry")
        .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0])
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!("Vehicle: {}", sim_res.sim.blueprint.name));
            ui.label(format!("Speed: {:+.1} km/h", tel.speed_kmh));
            ui.label(format!(
                "Grounded wheels: {}/{}",
                tel.grounded_wheels, tel.total_wheels
            ));
            ui.label(format!(
                "Hull pitch: {:+.1}° | roll: {:+.1}°",
                tel.hull_pitch_deg, tel.hull_roll_deg
            ));
            ui.label(format!(
                "Turret: {:+.1}° | Gun: {:+.1}°",
                tel.turret_yaw_deg, tel.gun_pitch_deg
            ));
            if tel.reload_remaining_s <= 0.01 {
                ui.colored_label(egui::Color32::LIGHT_GREEN, "Gun: READY");
            } else {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    format!("Reloading: {:.1} s", tel.reload_remaining_s),
                );
            }
            ui.label(format!(
                "Shots: {} | Target hits: {}",
                sim_res.shots_fired, sim_res.target_hits
            ));

            if sim_res.impact_banner_timer > 0.0
                && let Some(ev) = &sim_res.last_impact
            {
                ui.separator();
                let label = ev.target_name.as_deref().unwrap_or("Terrain");
                let color = if ev.hit_target {
                    egui::Color32::from_rgb(255, 110, 80)
                } else {
                    egui::Color32::LIGHT_GRAY
                };
                ui.colored_label(
                    color,
                    format!("Impact: {} @ {:.0} m/s", label, ev.speed_ms),
                );
            }

            ui.separator();
            ui.small("WASD: Drive / Neutral Turn | Shift/B: Brake");
            ui.small("Q/E or Arrows: Turret | R/F or Up/Down: Gun");
            ui.small("Space or LMB: Fire | RMB drag + Scroll: Camera");
            ui.small("Backspace: Reset to spawn");
        });

    Ok(())
}

fn to_bevy_vec(v: glam::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_bevy_quat(q: glam::Quat) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}
