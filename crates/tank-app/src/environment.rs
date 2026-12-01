use bevy::prelude::*;
use tank_core::{ObstacleKind, ProvingGround};

/// Spawn purely visual military proving-ground landmarks around the range so the environment
/// feels like an authentic armored test range (without altering physics colliders):
/// - Steel A-frame support legs behind armor target plates
/// - Red/white striped range distance bollards (50m, 100m, 150m)
/// - Perimeter earthen berms / backstop mounds
/// - Distant pine treeline silhouettes & observation bunker off to the flank
pub fn spawn_proving_ground_scenery(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    ground: &ProvingGround,
) {
    let steel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.21, 0.22),
        metallic: 0.72,
        perceptual_roughness: 0.52,
        ..default()
    });
    let red_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.18, 0.14),
        perceptual_roughness: 0.72,
        ..default()
    });
    let white_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.85, 0.80),
        perceptual_roughness: 0.78,
        ..default()
    });
    let berm_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.37, 0.27),
        perceptual_roughness: 0.96,
        ..default()
    });
    let concrete_dark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.38, 0.38, 0.36),
        perceptual_roughness: 0.90,
        ..default()
    });
    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.26, 0.19, 0.13),
        perceptual_roughness: 0.95,
        ..default()
    });
    let pine_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.24, 0.13),
        perceptual_roughness: 0.92,
        ..default()
    });
    let pine_alt_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.27, 0.14),
        perceptual_roughness: 0.92,
        ..default()
    });

    // 1) Heavy steel A-frame stands under each armor target plate
    let strut_mesh = meshes.add(Cuboid::new(0.18, 3.4, 0.18));
    let base_beam_mesh = meshes.add(Cuboid::new(4.6, 0.26, 1.8));
    for obs in &ground.obstacles {
        if obs.kind == ObstacleKind::TargetPlate {
            let cx = obs.center.x;
            let cz = obs.center.z;
            commands.spawn((
                Mesh3d(base_beam_mesh.clone()),
                MeshMaterial3d(concrete_dark_mat.clone()),
                Transform::from_xyz(cx, 0.13, cz),
            ));
            for side in [-1.0_f32, 1.0] {
                commands.spawn((
                    Mesh3d(strut_mesh.clone()),
                    MeshMaterial3d(steel_mat.clone()),
                    Transform::from_xyz(cx + side * (obs.half_extents.x * 0.78), 1.5, cz - 0.65)
                        .with_rotation(Quat::from_rotation_x(-0.26)),
                ));
            }
        }
    }

    // 2) Red & white range marker bollards every 25m along the firing lane flanks
    let post_mesh = meshes.add(Cylinder::new(0.12, 1.4));
    let stripe_mesh = meshes.add(Cylinder::new(0.128, 0.35));
    for dist in [25, 50, 75, 100, 125, 150] {
        let z = -(dist as f32);
        for x in [-22.0_f32, 24.0] {
            commands.spawn((
                Mesh3d(post_mesh.clone()),
                MeshMaterial3d(white_mat.clone()),
                Transform::from_xyz(x, 0.7, z),
            ));
            commands.spawn((
                Mesh3d(stripe_mesh.clone()),
                MeshMaterial3d(red_mat.clone()),
                Transform::from_xyz(x, 1.15, z),
            ));
        }
    }

    // 3) Concrete Jersey barriers flanking the spawn pad
    let barrier_mesh = meshes.add(Cuboid::new(0.55, 0.85, 3.2));
    for i in 0..4 {
        let z = 6.0 - i as f32 * 3.6;
        for x in [-8.5_f32, 8.5] {
            commands.spawn((
                Mesh3d(barrier_mesh.clone()),
                MeshMaterial3d(concrete_dark_mat.clone()),
                Transform::from_xyz(x, 0.42, z),
            ));
        }
    }

    // 4) Earthen impact backstop berm behind the firing range (z = -178m) & distant side hills
    let berm_mesh = meshes.add(Cuboid::new(150.0, 9.5, 14.0));
    commands.spawn((
        Mesh3d(berm_mesh),
        MeshMaterial3d(berm_mat.clone()),
        Transform::from_xyz(0.0, 3.2, -176.0).with_rotation(Quat::from_rotation_x(0.28)),
    ));

    let hill_mesh = meshes.add(Cone::new(42.0, 14.0));
    for (hx, hz, sx, sy) in [
        (-130.0, -90.0, 1.6, 1.1),
        (135.0, -110.0, 1.9, 1.3),
        (-115.0, -165.0, 1.4, 0.9),
        (115.0, -170.0, 1.5, 1.2),
        (-140.0, 45.0, 1.7, 1.0),
        (145.0, 60.0, 1.8, 1.1),
        (0.0, 155.0, 2.4, 0.9),
    ] {
        commands.spawn((
            Mesh3d(hill_mesh.clone()),
            MeshMaterial3d(berm_mat.clone()),
            Transform::from_xyz(hx, 4.0, hz).with_scale(Vec3::new(sx, sy, sx)),
        ));
    }

    // 5) Range control / observation tower off to the right flank (+38m, -14m)
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(5.5, 6.0, 5.5))),
        MeshMaterial3d(concrete_dark_mat.clone()),
        Transform::from_xyz(38.0, 3.0, -14.0),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(6.4, 2.2, 6.4))),
        MeshMaterial3d(steel_mat.clone()),
        Transform::from_xyz(38.0, 7.1, -14.0),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.06, 5.5))),
        MeshMaterial3d(steel_mat.clone()),
        Transform::from_xyz(40.2, 10.6, -16.0),
    ));

    // 6) Perimeter pine treeline around the proving ground (purely decorative, well outside driving lanes)
    let trunk_mesh = meshes.add(Cylinder::new(0.28, 3.2));
    let foliage_low = meshes.add(Cone::new(2.4, 5.4));
    let foliage_mid = meshes.add(Cone::new(1.85, 4.4));
    let foliage_top = meshes.add(Cone::new(1.2, 3.2));

    let mut seed: u32 = 0x4242_1337;
    let mut next_f = || -> f32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 9) as f32) / ((1u32 << 23) as f32)
    };

    for i in 0..64 {
        let side = i % 4;
        let (tx, tz) = match side {
            0 => (-68.0 - next_f() * 65.0, -165.0 + next_f() * 240.0), // far left woods
            1 => (62.0 + next_f() * 70.0, -165.0 + next_f() * 240.0),  // far right woods
            2 => (-120.0 + next_f() * 240.0, 58.0 + next_f() * 65.0),  // behind spawn
            _ => (-110.0 + next_f() * 220.0, -182.0 - next_f() * 18.0), // behind backstop
        };
        let scale = 0.85 + next_f() * 0.95;
        let f_mat = if i % 2 == 0 {
            pine_mat.clone()
        } else {
            pine_alt_mat.clone()
        };

        commands
            .spawn((
                Transform::from_xyz(tx, 0.0, tz).with_scale(Vec3::splat(scale)),
                Visibility::default(),
            ))
            .with_children(|tree| {
                tree.spawn((
                    Mesh3d(trunk_mesh.clone()),
                    MeshMaterial3d(trunk_mat.clone()),
                    Transform::from_xyz(0.0, 1.6, 0.0),
                ));
                tree.spawn((
                    Mesh3d(foliage_low.clone()),
                    MeshMaterial3d(f_mat.clone()),
                    Transform::from_xyz(0.0, 4.6, 0.0),
                ));
                tree.spawn((
                    Mesh3d(foliage_mid.clone()),
                    MeshMaterial3d(f_mat.clone()),
                    Transform::from_xyz(0.0, 7.0, 0.0),
                ));
                tree.spawn((
                    Mesh3d(foliage_top.clone()),
                    MeshMaterial3d(f_mat),
                    Transform::from_xyz(0.0, 9.0, 0.0),
                ));
            });
    }
}
