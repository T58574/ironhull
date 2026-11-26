use tank_core::{ControlInput, ProvingGround, TankBlueprint, TankSimulation};

#[test]
fn tank_settles_stably_on_suspension() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    // Simulate 2.5 seconds of settling (300 steps at 120 Hz).
    for _ in 0..300 {
        sim.step(ControlInput::default());
    }

    let (pos, _) = sim.hull_pose();
    let vel = sim.hull_velocity();
    let tel = sim.telemetry();

    assert_eq!(
        tel.grounded_wheels, tel.total_wheels,
        "all road wheels should be grounded after settling"
    );
    assert!(
        pos.y > 0.5 && pos.y < 1.6,
        "hull height should be realistic, got y={}",
        pos.y
    );
    assert!(
        vel.length() < 0.15,
        "tank should come to rest cleanly, got vel={:?}",
        vel
    );
    assert!(
        tel.hull_pitch_deg.abs() < 2.0 && tel.hull_roll_deg.abs() < 2.0,
        "hull should be level, pitch={}, roll={}",
        tel.hull_pitch_deg,
        tel.hull_roll_deg
    );
}

#[test]
fn tank_accelerates_forward_and_pivots() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    // Settle first
    for _ in 0..180 {
        sim.step(ControlInput::default());
    }

    let (start_pos, _) = sim.hull_pose();

    // Drive forward for 3 seconds
    for _ in 0..360 {
        sim.step(ControlInput {
            throttle: 1.0,
            ..Default::default()
        });
    }

    let (after_drive_pos, _) = sim.hull_pose();
    let tel = sim.telemetry();
    assert!(
        after_drive_pos.z < start_pos.z - 10.0,
        "tank should move forward along -Z, start_z={}, end_z={}",
        start_pos.z,
        after_drive_pos.z
    );
    assert!(
        tel.speed_kmh > 20.0,
        "tank should reach >20 km/h in 3s, got {} km/h",
        tel.speed_kmh
    );

    // Stop and pivot turn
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

    let yaw_delta = (yaw_after - yaw_before).abs();
    assert!(
        yaw_delta > 0.35,
        "tank should neutral-turn in place, yaw_delta={} rad",
        yaw_delta
    );
}

#[test]
fn firing_hits_target_and_rocks_hull_with_recoil() {
    let mut sim = TankSimulation::new(TankBlueprint::modern_mbt(), ProvingGround::standard());

    // Settle
    for _ in 0..240 {
        sim.step(ControlInput::default());
    }
    let pitch_before = sim.telemetry().hull_pitch_deg;

    // Fire straight ahead toward the 55m target
    sim.step(ControlInput {
        fire: true,
        ..Default::default()
    });
    assert_eq!(sim.projectiles.len(), 1);
    assert!(sim.reload_timer_s > 0.0);

    let mut hit_target = false;
    let mut max_pitch_change: f32 = 0.0;
    for _ in 0..180 {
        sim.step(ControlInput::default());
        let dp = (sim.telemetry().hull_pitch_deg - pitch_before).abs();
        max_pitch_change = max_pitch_change.max(dp);
        if sim.recent_impacts.iter().any(|ev| ev.hit_target) {
            hit_target = true;
        }
    }

    assert!(
        hit_target,
        "projectile fired straight ahead should hit the 55m target plate"
    );
    assert!(
        max_pitch_change > 0.2,
        "recoil impulse should noticeably pitch the hull, max_pitch_change={} deg",
        max_pitch_change
    );
}

#[test]
fn rebuilding_light_and_heavy_blueprints_stays_stable() {
    let mut sim = TankSimulation::new(TankBlueprint::light_tank(), ProvingGround::standard());
    for _ in 0..240 {
        sim.step(ControlInput::default());
    }
    assert_eq!(
        sim.telemetry().grounded_wheels,
        sim.telemetry().total_wheels
    );

    sim.rebuild_tank(TankBlueprint::heavy_tank(), false);
    for _ in 0..240 {
        sim.step(ControlInput::default());
    }
    let tel = sim.telemetry();
    assert_eq!(tel.grounded_wheels, tel.total_wheels);
    assert!(tel.hull_pitch_deg.abs() < 2.5);
}
