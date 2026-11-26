use glam::Vec3;
use tank_core::{
    ArmorMaterial, ArmorSpec, ControlInput, PenetrationOutcome, ProvingGround, ShellBlueprint,
    TankBlueprint, TankSimulation, resolve_impact,
};

#[test]
fn tank_settles_stably_on_suspension() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    for _ in 0..300 {
        sim.step(ControlInput::default());
    }

    let (pos, _) = sim.hull_pose();
    let vel = sim.hull_velocity();
    let tel = sim.telemetry();

    assert_eq!(tel.grounded_wheels, tel.total_wheels);
    assert!(pos.y > 0.5 && pos.y < 1.6, "unexpected y={}", pos.y);
    assert!(vel.length() < 0.15, "vel={:?}", vel);
    assert!(tel.hull_pitch_deg.abs() < 2.0 && tel.hull_roll_deg.abs() < 2.0);
}

#[test]
fn tank_accelerates_shifts_gears_and_pivots() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    for _ in 0..180 {
        sim.step(ControlInput::default());
    }

    let (start_pos, _) = sim.hull_pose();
    for _ in 0..360 {
        sim.step(ControlInput {
            throttle: 1.0,
            ..Default::default()
        });
    }

    let (after_drive_pos, _) = sim.hull_pose();
    let tel = sim.telemetry();
    assert!(after_drive_pos.z < start_pos.z - 10.0);
    assert!(tel.speed_kmh > 20.0, "speed={}", tel.speed_kmh);
    assert!(tel.gear_label.starts_with('F'), "gear={}", tel.gear_label);
    assert!(tel.rpm > 1000.0, "rpm={}", tel.rpm);

    for _ in 0..240 {
        sim.step(ControlInput {
            brake: true,
            ..Default::default()
        });
    }
    let (_, rot_before_turn) = sim.hull_pose();
    let (yaw_before, _, _) = rot_before_turn.to_euler(glam::EulerRot::YXZ);

    for _ in 0..240 {
        sim.step(ControlInput {
            steer: 1.0,
            ..Default::default()
        });
    }
    let (_, rot_after_turn) = sim.hull_pose();
    let (yaw_after, _, _) = rot_after_turn.to_euler(glam::EulerRot::YXZ);

    assert!((yaw_after - yaw_before).abs() > 0.35);
}

#[test]
fn firing_penetrates_target_generates_spall_and_rocks_hull() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    for _ in 0..240 {
        sim.step(ControlInput::default());
    }
    let pitch_before = sim.telemetry().hull_pitch_deg;

    sim.step(ControlInput {
        fire: true,
        ..Default::default()
    });
    assert_eq!(sim.projectiles.len(), 1);

    let mut penetrated = false;
    let mut spall_count = 0;
    let mut max_pitch_change: f32 = 0.0;
    for _ in 0..180 {
        sim.step(ControlInput::default());
        let dp = (sim.telemetry().hull_pitch_deg - pitch_before).abs();
        max_pitch_change = max_pitch_change.max(dp);
        for rep in &sim.recent_reports {
            if rep.outcome == PenetrationOutcome::Penetrated {
                penetrated = true;
                spall_count = rep.spall_rays.len();
            }
        }
    }

    assert!(penetrated, "125mm APFSDS should penetrate 120mm RHA at 55m");
    assert!(spall_count >= 5, "penetration should generate spall rays");
    assert!(max_pitch_change > 0.15, "recoil should rock the hull");
}

#[test]
fn ballistics_penetration_ricochet_and_era_scaling() {
    let apfsds = ShellBlueprint::apfsds_125mm();
    let heat = ShellBlueprint::heat_fs_125mm();

    // APFSDS at 1700 m/s flat should penetrate ~500-750mm RHA
    let flat_pen = apfsds.estimate_penetration_mm(1700.0, 0.0);
    assert!(
        flat_pen > 450.0 && flat_pen < 850.0,
        "unexpected APFSDS pen: {} mm",
        flat_pen
    );

    // Extreme 82-degree angle should cause a ricochet
    let dir = Vec3::new(0.0, -0.139, -0.990).normalize();
    let report = resolve_impact(
        &apfsds,
        dir * 1650.0,
        Vec3::ZERO,
        Vec3::Y,
        100.0,
        "Sloped Plate".into(),
        Some(ArmorSpec {
            thickness_mm: 80.0,
            material: ArmorMaterial::RhaSteel,
        }),
    );
    assert_eq!(report.outcome, PenetrationOutcome::Ricochet);

    // Composite+ERA should stop HEAT-FS on 450mm base thickness
    let heat_report = resolve_impact(
        &heat,
        Vec3::NEG_Z * 900.0,
        Vec3::ZERO,
        Vec3::Z,
        100.0,
        "ERA Plate".into(),
        Some(ArmorSpec {
            thickness_mm: 450.0,
            material: ArmorMaterial::CompositeEra,
        }),
    );
    assert_eq!(heat_report.outcome, PenetrationOutcome::NonPenetration);
}

#[test]
fn stabilized_turret_tracks_world_aim_point() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());
    for _ in 0..120 {
        sim.step(ControlInput::default());
    }

    // Aim to the left (-X, -Z)
    let aim_target = Vec3::new(-30.0, 2.5, -30.0);
    for _ in 0..240 {
        sim.step(ControlInput {
            aim_world_point: Some(aim_target),
            ..Default::default()
        });
    }

    // Turret should have rotated positively (CCW / left) toward ~45 deg
    let yaw_deg = sim.telemetry().turret_yaw_deg;
    assert!(
        yaw_deg > 35.0 && yaw_deg < 55.0,
        "turret should track aim point at ~45 deg, got {} deg",
        yaw_deg
    );
}

#[test]
fn blueprint_json_roundtrip_and_rebuild() {
    let bp = TankBlueprint::heavy_tank();
    let json = serde_json::to_string(&bp).expect("serialize");
    let loaded: TankBlueprint = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(loaded.name, bp.name);
    assert_eq!(loaded.wheels_per_side, bp.wheels_per_side);

    let mut sim = TankSimulation::new(TankBlueprint::light_tank(), ProvingGround::standard());
    for _ in 0..180 {
        sim.step(ControlInput::default());
    }
    sim.rebuild_tank(loaded, false);
    for _ in 0..240 {
        sim.step(ControlInput::default());
    }
    assert_eq!(sim.telemetry().grounded_wheels, sim.telemetry().total_wheels);
}
