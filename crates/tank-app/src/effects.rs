use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use tank_core::{PenetrationOutcome, ShellType, ShotReport};

#[derive(Component)]
pub struct ProjectileVisual {
    pub id: u64,
}

#[derive(Component)]
pub struct TimedEffectVisual {
    pub ttl: f32,
    pub max_ttl: f32,
    pub shrink: bool,
    pub velocity: Vec3,
    pub gravity: f32,
    pub drag: f32,
    pub spin: Vec3,
    pub expand_rate: f32,
}

#[derive(Component)]
pub struct FlashLightEffect {
    pub ttl: f32,
    pub max_ttl: f32,
    pub peak_intensity: f32,
}

/// Shared meshes and materials for realistic 3D projectiles, muzzle blasts, sparks, and explosions.
#[derive(Clone)]
pub struct EffectAssets {
    // 3D shell parts
    pub apfsds_rod_mesh: Handle<Mesh>,
    pub apfsds_tip_mesh: Handle<Mesh>,
    pub apfsds_fin_mesh: Handle<Mesh>,
    pub heat_body_mesh: Handle<Mesh>,
    pub heat_probe_mesh: Handle<Mesh>,
    pub he_body_mesh: Handle<Mesh>,
    pub he_nose_mesh: Handle<Mesh>,
    pub sabot_petal_mesh: Handle<Mesh>,

    pub tungsten_mat: Handle<StandardMaterial>,
    pub olive_shell_mat: Handle<StandardMaterial>,
    pub copper_band_mat: Handle<StandardMaterial>,
    pub sabot_alu_mat: Handle<StandardMaterial>,

    // Tracers & flashes
    pub tracer_core_mesh: Handle<Mesh>,
    pub tracer_apfsds_mat: Handle<StandardMaterial>,
    pub tracer_heat_mat: Handle<StandardMaterial>,
    pub tracer_he_mat: Handle<StandardMaterial>,

    pub muzzle_core_mesh: Handle<Mesh>,
    pub muzzle_jet_mesh: Handle<Mesh>,
    pub muzzle_flash_mat: Handle<StandardMaterial>,

    // Smoke, fire, sparks, scorch
    pub smoke_mesh: Handle<Mesh>,
    pub smoke_mat: Handle<StandardMaterial>,
    pub dark_smoke_mat: Handle<StandardMaterial>,
    pub dust_mat: Handle<StandardMaterial>,
    pub fireball_mat: Handle<StandardMaterial>,
    pub spark_mesh: Handle<Mesh>,
    pub spark_mat: Handle<StandardMaterial>,
    pub scorch_mesh: Handle<Mesh>,
    pub scorch_mat: Handle<StandardMaterial>,
    pub spall_mesh: Handle<Mesh>,
    pub spall_mat: Handle<StandardMaterial>,
}

impl EffectAssets {
    pub fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        Self {
            // Slightly upscaled (~1.7x) so real 3D dart/fins/warhead read clearly in flight & optical sight
            apfsds_rod_mesh: meshes.add(Cylinder::new(0.024, 0.95)),
            apfsds_tip_mesh: meshes.add(Cone::new(0.025, 0.22)),
            apfsds_fin_mesh: meshes.add(Cuboid::new(0.14, 0.16, 0.014)),
            heat_body_mesh: meshes.add(Cylinder::new(0.085, 0.62)),
            heat_probe_mesh: meshes.add(Cone::new(0.075, 0.36)),
            he_body_mesh: meshes.add(Cylinder::new(0.088, 0.68)),
            he_nose_mesh: meshes.add(Cone::new(0.088, 0.34)),
            sabot_petal_mesh: meshes.add(Cuboid::new(0.07, 0.24, 0.045)),

            tungsten_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.42, 0.45, 0.48),
                metallic: 0.90,
                perceptual_roughness: 0.28,
                ..default()
            }),
            olive_shell_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.22, 0.28, 0.19),
                metallic: 0.42,
                perceptual_roughness: 0.56,
                ..default()
            }),
            copper_band_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.76, 0.45, 0.24),
                metallic: 0.88,
                perceptual_roughness: 0.30,
                ..default()
            }),
            sabot_alu_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.74, 0.72, 0.65),
                metallic: 0.78,
                perceptual_roughness: 0.36,
                ..default()
            }),

            tracer_core_mesh: meshes.add(Capsule3d::new(0.032, 0.75)),
            tracer_apfsds_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.94, 0.72),
                emissive: LinearRgba::new(28.0, 18.0, 6.0, 1.0),
                ..default()
            }),
            tracer_heat_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.58, 0.28),
                emissive: LinearRgba::new(26.0, 7.5, 1.5, 1.0),
                ..default()
            }),
            tracer_he_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.76, 0.34),
                emissive: LinearRgba::new(22.0, 11.0, 2.2, 1.0),
                ..default()
            }),

            muzzle_core_mesh: meshes.add(Cone::new(0.48, 2.2)),
            muzzle_jet_mesh: meshes.add(Cone::new(0.30, 1.45)),
            muzzle_flash_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.86, 0.45),
                emissive: LinearRgba::new(36.0, 18.0, 4.0, 1.0),
                ..default()
            }),

            smoke_mesh: meshes.add(Sphere::new(0.36)),
            smoke_mat: materials.add(StandardMaterial {
                base_color: Color::srgba(0.66, 0.65, 0.62, 0.36),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.98,
                ..default()
            }),
            dark_smoke_mat: materials.add(StandardMaterial {
                base_color: Color::srgba(0.16, 0.15, 0.14, 0.52),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.99,
                ..default()
            }),
            dust_mat: materials.add(StandardMaterial {
                base_color: Color::srgba(0.56, 0.50, 0.38, 0.32),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.98,
                ..default()
            }),
            fireball_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.55, 0.15),
                emissive: LinearRgba::new(28.0, 9.5, 1.4, 1.0),
                ..default()
            }),
            spark_mesh: meshes.add(Capsule3d::new(0.014, 0.24)),
            spark_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.88, 0.45),
                emissive: LinearRgba::new(24.0, 14.0, 3.0, 1.0),
                ..default()
            }),
            scorch_mesh: meshes.add(Cylinder::new(0.22, 0.03)),
            scorch_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.07, 0.07),
                perceptual_roughness: 0.96,
                ..default()
            }),
            spall_mesh: meshes.add(Cylinder::new(0.016, 1.0)),
            spall_mat: materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.48, 0.18),
                emissive: LinearRgba::new(10.0, 3.4, 0.5, 1.0),
                ..default()
            }),
        }
    }
}

/// Spawn a realistic type-specific 3D projectile (APFSDS finned dart, HEAT-FS standoff warhead, or HE-FRAG).
/// Local +Y points along velocity direction.
pub fn spawn_projectile_visual(
    commands: &mut Commands,
    fx: &EffectAssets,
    id: u64,
    shell_type: ShellType,
    pos: Vec3,
    dir: Vec3,
) {
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    commands
        .spawn((
            ProjectileVisual { id },
            Transform {
                translation: pos,
                rotation: rot,
                ..default()
            },
            Visibility::default(),
        ))
        .with_children(|parent| match shell_type {
            ShellType::Apfsds => {
                // Tungsten/DU long-rod penetrator body
                parent.spawn((
                    Mesh3d(fx.apfsds_rod_mesh.clone()),
                    MeshMaterial3d(fx.tungsten_mat.clone()),
                    Transform::default(),
                ));
                // Ballistic nose cone
                parent.spawn((
                    Mesh3d(fx.apfsds_tip_mesh.clone()),
                    MeshMaterial3d(fx.tungsten_mat.clone()),
                    Transform::from_xyz(0.0, 0.56, 0.0),
                ));
                // Crossed stabilizer tail fins
                parent.spawn((
                    Mesh3d(fx.apfsds_fin_mesh.clone()),
                    MeshMaterial3d(fx.tungsten_mat.clone()),
                    Transform::from_xyz(0.0, -0.40, 0.0),
                ));
                parent.spawn((
                    Mesh3d(fx.apfsds_fin_mesh.clone()),
                    MeshMaterial3d(fx.tungsten_mat.clone()),
                    Transform::from_xyz(0.0, -0.40, 0.0)
                        .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
                ));
                // Incandescent base tracer glow
                parent.spawn((
                    Mesh3d(fx.tracer_core_mesh.clone()),
                    MeshMaterial3d(fx.tracer_apfsds_mat.clone()),
                    Transform::from_xyz(0.0, -0.82, 0.0),
                ));
            }
            ShellType::HeatFs => {
                parent.spawn((
                    Mesh3d(fx.heat_body_mesh.clone()),
                    MeshMaterial3d(fx.olive_shell_mat.clone()),
                    Transform::default(),
                ));
                parent.spawn((
                    Mesh3d(fx.heat_probe_mesh.clone()),
                    MeshMaterial3d(fx.copper_band_mat.clone()),
                    Transform::from_xyz(0.0, 0.46, 0.0),
                ));
                parent.spawn((
                    Mesh3d(fx.apfsds_fin_mesh.clone()),
                    MeshMaterial3d(fx.tungsten_mat.clone()),
                    Transform::from_xyz(0.0, -0.34, 0.0),
                ));
                parent.spawn((
                    Mesh3d(fx.tracer_core_mesh.clone()),
                    MeshMaterial3d(fx.tracer_heat_mat.clone()),
                    Transform::from_xyz(0.0, -0.74, 0.0),
                ));
            }
            ShellType::He => {
                parent.spawn((
                    Mesh3d(fx.he_body_mesh.clone()),
                    MeshMaterial3d(fx.olive_shell_mat.clone()),
                    Transform::default(),
                ));
                parent.spawn((
                    Mesh3d(fx.he_nose_mesh.clone()),
                    MeshMaterial3d(fx.copper_band_mat.clone()),
                    Transform::from_xyz(0.0, 0.48, 0.0),
                ));
                parent.spawn((
                    Mesh3d(fx.tracer_core_mesh.clone()),
                    MeshMaterial3d(fx.tracer_he_mat.clone()),
                    Transform::from_xyz(0.0, -0.74, 0.0),
                ));
            }
        });
}

/// Spawn multi-layered directional muzzle blast, dynamic PointLight flash, ground dust shockwave,
/// smoke plume, and (for APFSDS) 3 separating tumbling aluminum sabot petals!
pub fn spawn_muzzle_blast_effects(
    commands: &mut Commands,
    fx: &EffectAssets,
    muzzle_pos: Vec3,
    muzzle_dir: Vec3,
    shell_type: ShellType,
    smoke_enabled: bool,
) {
    let side = muzzle_dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(muzzle_dir).normalize_or(Vec3::Y);
    let dir_rot = Quat::from_rotation_arc(Vec3::Y, muzzle_dir);

    // 1) Forward muzzle flash flame cone
    commands.spawn((
        TimedEffectVisual {
            ttl: 0.075,
            max_ttl: 0.075,
            shrink: true,
            velocity: muzzle_dir * 4.0,
            gravity: 0.0,
            drag: 4.0,
            spin: Vec3::ZERO,
            expand_rate: 0.0,
        },
        Mesh3d(fx.muzzle_core_mesh.clone()),
        MeshMaterial3d(fx.muzzle_flash_mat.clone()),
        Transform {
            translation: muzzle_pos + muzzle_dir * 1.15,
            rotation: dir_rot,
            ..default()
        },
    ));

    // 2) Lateral shockwave muzzle gas jets
    for s in [-1.0_f32, 1.0] {
        let jet_dir = (muzzle_dir * 0.45 + side * s * 0.90).normalize();
        commands.spawn((
            TimedEffectVisual {
                ttl: 0.06,
                max_ttl: 0.06,
                shrink: true,
                velocity: jet_dir * 3.0,
                gravity: 0.0,
                drag: 5.0,
                spin: Vec3::ZERO,
                expand_rate: 0.0,
            },
            Mesh3d(fx.muzzle_jet_mesh.clone()),
            MeshMaterial3d(fx.muzzle_flash_mat.clone()),
            Transform {
                translation: muzzle_pos + jet_dir * 0.65,
                rotation: Quat::from_rotation_arc(Vec3::Y, jet_dir),
                ..default()
            },
        ));
    }

    // 3) Dynamic PointLight illuminating hull, turret, and terrain for 90ms
    commands.spawn((
        FlashLightEffect {
            ttl: 0.095,
            max_ttl: 0.095,
            peak_intensity: 2_800_000.0,
        },
        PointLight {
            color: Color::srgb(1.0, 0.78, 0.40),
            intensity: 2_800_000.0,
            range: 28.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(muzzle_pos + muzzle_dir * 0.9),
    ));

    // 4) APFSDS Discarding Sabot Petals: 3 aluminum petals peel outward and tumble
    if shell_type == ShellType::Apfsds {
        for k in 0..3 {
            let ang = k as f32 * (TAU / 3.0) + 0.35;
            let radial = side * ang.cos() + up * ang.sin();
            let vel = muzzle_dir * 42.0 + radial * 9.5 + Vec3::Y * 2.5;
            commands.spawn((
                TimedEffectVisual {
                    ttl: 0.65,
                    max_ttl: 0.65,
                    shrink: false,
                    velocity: vel,
                    gravity: 9.81,
                    drag: 1.6,
                    spin: radial * 18.0 + muzzle_dir * 9.0,
                    expand_rate: 0.0,
                },
                Mesh3d(fx.sabot_petal_mesh.clone()),
                MeshMaterial3d(fx.sabot_alu_mat.clone()),
                Transform::from_translation(muzzle_pos + muzzle_dir * 0.8 + radial * 0.14),
            ));
        }
    }

    if !smoke_enabled {
        return;
    }

    // 5) Expanding propellant smoke cloud
    for i in 0..8 {
        let ang = i as f32 * (TAU / 8.0);
        let radial = side * ang.cos() + up * ang.sin() * 0.55;
        let vel = muzzle_dir * (4.5 + (i % 3) as f32 * 2.2) + radial * 3.0 + Vec3::Y * 0.9;
        let mat = if i % 3 == 0 {
            fx.dark_smoke_mat.clone()
        } else {
            fx.smoke_mat.clone()
        };
        commands.spawn((
            TimedEffectVisual {
                ttl: 1.8,
                max_ttl: 1.8,
                shrink: false,
                velocity: vel,
                gravity: -0.35, // warm smoke rises gently
                drag: 2.6,
                spin: Vec3::ZERO,
                expand_rate: 2.6,
            },
            Mesh3d(fx.smoke_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(muzzle_pos + muzzle_dir * 0.6)
                .with_scale(Vec3::splat(0.75)),
        ));
    }

    // 6) Ground blast dust ring kicked up underneath the muzzle
    let ground_pt = Vec3::new(muzzle_pos.x + muzzle_dir.x * 2.2, 0.25, muzzle_pos.z + muzzle_dir.z * 2.2);
    for i in 0..8 {
        let a = i as f32 * (TAU / 8.0);
        let ring_dir = Vec3::new(a.cos(), 0.25, a.sin()).normalize();
        commands.spawn((
            TimedEffectVisual {
                ttl: 1.35,
                max_ttl: 1.35,
                shrink: false,
                velocity: ring_dir * 6.5,
                gravity: -0.2,
                drag: 3.0,
                spin: Vec3::ZERO,
                expand_rate: 2.2,
            },
            Mesh3d(fx.smoke_mesh.clone()),
            MeshMaterial3d(fx.dust_mat.clone()),
            Transform::from_translation(ground_pt).with_scale(Vec3::splat(0.65)),
        ));
    }
}

/// Spawn rich impact effects: ballistic sparks, explosion fireball, scorch decal, smoke plume, and spall rays.
pub fn spawn_impact_effects(
    commands: &mut Commands,
    fx: &EffectAssets,
    rep: &ShotReport,
    smoke_enabled: bool,
) {
    let pos = Vec3::new(rep.impact_pos.x, rep.impact_pos.y, rep.impact_pos.z);
    let norm = Vec3::new(rep.impact_normal.x, rep.impact_normal.y, rep.impact_normal.z)
        .normalize_or(Vec3::Y);
    let tangent_a = norm.cross(Vec3::Y).normalize_or(Vec3::X);
    let tangent_b = norm.cross(tangent_a).normalize_or(Vec3::Z);

    let is_explosive = matches!(rep.shell_type, ShellType::He | ShellType::HeatFs)
        || rep.outcome == PenetrationOutcome::TerrainHit;

    // 1) Dynamic impact flash light
    let light_intensity = if is_explosive { 3_200_000.0 } else { 1_400_000.0 };
    commands.spawn((
        FlashLightEffect {
            ttl: if is_explosive { 0.22 } else { 0.11 },
            max_ttl: if is_explosive { 0.22 } else { 0.11 },
            peak_intensity: light_intensity,
        },
        PointLight {
            color: Color::srgb(1.0, 0.65, 0.25),
            intensity: light_intensity,
            range: 22.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(pos + norm * 0.4),
    ));

    // 2) Fireball core on explosive or penetrating hit
    if is_explosive || rep.outcome == PenetrationOutcome::Penetrated {
        commands.spawn((
            TimedEffectVisual {
                ttl: if is_explosive { 0.32 } else { 0.16 },
                max_ttl: if is_explosive { 0.32 } else { 0.16 },
                shrink: true,
                velocity: norm * 1.2 + Vec3::Y * 1.0,
                gravity: 0.0,
                drag: 3.0,
                spin: Vec3::ZERO,
                expand_rate: if is_explosive { 4.2 } else { 1.4 },
            },
            Mesh3d(fx.smoke_mesh.clone()),
            MeshMaterial3d(fx.fireball_mat.clone()),
            Transform::from_translation(pos + norm * 0.15)
                .with_scale(Vec3::splat(if is_explosive { 1.2 } else { 0.55 })),
        ));
    }

    // 3) Persistent scorch/impact mark on armor or ground
    commands.spawn((
        TimedEffectVisual {
            ttl: 18.0,
            max_ttl: 18.0,
            shrink: false,
            velocity: Vec3::ZERO,
            gravity: 0.0,
            drag: 0.0,
            spin: Vec3::ZERO,
            expand_rate: 0.0,
        },
        Mesh3d(fx.scorch_mesh.clone()),
        MeshMaterial3d(fx.scorch_mat.clone()),
        Transform {
            translation: pos + norm * 0.025,
            rotation: Quat::from_rotation_arc(Vec3::Y, norm),
            scale: Vec3::splat(if is_explosive { 1.8 } else { 1.0 }),
        },
    ));

    // 4) Ballistic molten sparks shower (14 sparks with gravity)
    let spark_count = match rep.outcome {
        PenetrationOutcome::Penetrated | PenetrationOutcome::Ricochet => 16,
        PenetrationOutcome::NonPenetration => 12,
        PenetrationOutcome::TerrainHit => 8,
    };
    for i in 0..spark_count {
        let a = i as f32 * (TAU / spark_count as f32) + (i as f32 * 0.7).sin() * 0.4;
        let spread = 0.45 + (i % 4) as f32 * 0.22;
        let dir = (norm + (tangent_a * a.cos() + tangent_b * a.sin()) * spread).normalize();
        let speed = 7.5 + (i % 5) as f32 * 3.6;
        commands.spawn((
            TimedEffectVisual {
                ttl: 0.45 + (i % 4) as f32 * 0.14,
                max_ttl: 0.9,
                shrink: true,
                velocity: dir * speed,
                gravity: 14.0,
                drag: 1.2,
                spin: Vec3::ZERO,
                expand_rate: 0.0,
            },
            Mesh3d(fx.spark_mesh.clone()),
            MeshMaterial3d(fx.spark_mat.clone()),
            Transform {
                translation: pos + norm * 0.08,
                rotation: Quat::from_rotation_arc(Vec3::Y, dir),
                ..default()
            },
        ));
    }

    // 5) Rising smoke / dirt fountain
    if smoke_enabled {
        let puffs = if is_explosive { 7 } else { 3 };
        for i in 0..puffs {
            let a = i as f32 * (TAU / puffs as f32);
            let radial = tangent_a * a.cos() + tangent_b * a.sin();
            let vel = norm * (2.5 + (i % 3) as f32 * 1.4) + radial * 2.2 + Vec3::Y * 2.4;
            let mat = if rep.outcome == PenetrationOutcome::TerrainHit {
                fx.dust_mat.clone()
            } else if i % 2 == 0 {
                fx.dark_smoke_mat.clone()
            } else {
                fx.smoke_mat.clone()
            };
            commands.spawn((
                TimedEffectVisual {
                    ttl: if is_explosive { 2.6 } else { 1.6 },
                    max_ttl: if is_explosive { 2.6 } else { 1.6 },
                    shrink: false,
                    velocity: vel,
                    gravity: if rep.outcome == PenetrationOutcome::TerrainHit {
                        2.5
                    } else {
                        -0.6
                    },
                    drag: 2.1,
                    spin: Vec3::ZERO,
                    expand_rate: if is_explosive { 2.8 } else { 1.8 },
                },
                Mesh3d(fx.smoke_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(pos + norm * 0.2)
                    .with_scale(Vec3::splat(if is_explosive { 0.95 } else { 0.55 })),
            ));
        }
    }

    // 6) Internal spall cone visualization rays (visible behind penetrated plates)
    for (start, end) in &rep.spall_rays {
        let s = Vec3::new(start.x, start.y, start.z);
        let e = Vec3::new(end.x, end.y, end.z);
        let delta = e - s;
        let len = delta.length();
        if len > 0.05 {
            let mid = (s + e) * 0.5;
            let rot = Quat::from_rotation_arc(Vec3::Y, delta / len);
            commands.spawn((
                TimedEffectVisual {
                    ttl: 3.2,
                    max_ttl: 3.2,
                    shrink: false,
                    velocity: Vec3::ZERO,
                    gravity: 0.0,
                    drag: 0.0,
                    spin: Vec3::ZERO,
                    expand_rate: 0.0,
                },
                Mesh3d(fx.spall_mesh.clone()),
                MeshMaterial3d(fx.spall_mat.clone()),
                Transform {
                    translation: mid,
                    rotation: rot,
                    scale: Vec3::new(1.0, len, 1.0),
                },
            ));
        }
    }
}
