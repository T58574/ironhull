use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};
use rapier3d::prelude::{
    ColliderBuilder, ColliderHandle, PhysicsWorld, Pose, QueryFilter, Ray, RigidBodyBuilder,
    RigidBodyHandle, Vector,
};

use crate::ballistics::{ArmorSpec, PenetrationOutcome, ShellBlueprint, ShotReport, resolve_impact};
use crate::config::TankBlueprint;
use crate::drivetrain::Drivetrain;
use crate::terrain::{ObstacleKind, ProvingGround};

pub const FIXED_DT: f32 = 1.0 / 120.0;

#[derive(Debug, Default, Clone, Copy)]
pub struct ControlInput {
    /// Forward/reverse throttle in [-1.0, 1.0].
    pub throttle: f32,
    /// Steering in [-1.0, 1.0] (+1.0 = turn right, -1.0 = turn left).
    pub steer: f32,
    /// Handbrake / full stop.
    pub brake: bool,
    /// Manual turret yaw rate input in [-1.0, 1.0] (+1 = left/CCW, -1 = right/CW).
    pub turret_yaw_input: f32,
    /// Manual gun elevation rate input in [-1.0, 1.0] (+1 = up, -1 = down).
    pub gun_pitch_input: f32,
    /// Optional world-space point for War Thunder-style stabilized turret & gun tracking.
    pub aim_world_point: Option<Vec3>,
    /// Request firing the main gun.
    pub fire: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct WheelState {
    pub is_left: bool,
    pub index: usize,
    /// Wheel center in hull-local coordinates.
    pub local_center: Vec3,
    /// Wheel center in world coordinates.
    pub world_center: Vec3,
    /// Current suspension compression in meters [0, suspension_travel].
    pub compression: f32,
    /// Whether this road wheel is currently in contact with ground/obstacles.
    pub grounded: bool,
    /// Visual rotation angle of the road wheel in radians.
    pub spin_angle: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectileState {
    pub id: u64,
    pub shell: ShellBlueprint,
    pub origin: Vec3,
    pub position: Vec3,
    pub velocity: Vec3,
    pub age_s: f32,
    pub ricochets: u8,
}

#[derive(Debug, Clone)]
pub struct TankTelemetry {
    pub speed_kmh: f32,
    pub rpm: f32,
    pub gear_label: String,
    pub grounded_wheels: usize,
    pub total_wheels: usize,
    pub turret_yaw_deg: f32,
    pub gun_pitch_deg: f32,
    pub reload_remaining_s: f32,
    pub recoil_offset_m: f32,
    pub hull_pitch_deg: f32,
    pub hull_roll_deg: f32,
}

struct ColliderMeta {
    #[allow(dead_code)]
    kind: ObstacleKind,
    name: String,
    armor: Option<ArmorSpec>,
}

pub struct TankSimulation {
    pub blueprint: TankBlueprint,
    pub ground: ProvingGround,
    pub drivetrain: Drivetrain,
    world: PhysicsWorld,
    hull_body: RigidBodyHandle,
    collider_metadata: HashMap<ColliderHandle, ColliderMeta>,

    pub wheels: Vec<WheelState>,
    /// Turret yaw relative to hull in radians (0 = forward along -Z, + = CCW/left).
    pub turret_yaw_rad: f32,
    /// Gun pitch relative to turret in radians (+ = elevation up).
    pub gun_pitch_rad: f32,
    pub reload_timer_s: f32,

    // Recoil mechanism (hydraulic recoil brake spreads impulse over ~0.12s)
    recoil_impulse_remaining: Vec3,
    recoil_time_remaining: f32,
    recoil_world_offset_local: Vec3,
    pub barrel_recoil_offset: f32,

    pub projectiles: Vec<ProjectileState>,
    next_projectile_id: u64,
    pub recent_reports: Vec<ShotReport>,
}

impl TankSimulation {
    pub fn new(blueprint: TankBlueprint, ground: ProvingGround) -> Self {
        let blueprint = blueprint.sanitized();
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(0.0, -9.81, 0.0);
        world.integration_parameters.dt = FIXED_DT;

        let mut collider_metadata = HashMap::new();
        for obs in &ground.obstacles {
            let pose = Pose::from_parts(to_rapier_vec(obs.center), to_rapier_quat(obs.rotation));
            let collider = ColliderBuilder::cuboid(
                obs.half_extents.x,
                obs.half_extents.y,
                obs.half_extents.z,
            )
            .position(pose)
            .friction(0.9)
            .restitution(0.0)
            .build();
            let handle = world.insert_collider(collider, None);
            collider_metadata.insert(
                handle,
                ColliderMeta {
                    kind: obs.kind,
                    name: obs.name.clone(),
                    armor: obs.armor,
                },
            );
        }

        let hull_body = Self::spawn_hull(&mut world, &blueprint, ground.spawn_position);
        let wheels = Self::init_wheels(&blueprint);

        let mut sim = Self {
            blueprint,
            ground,
            drivetrain: Drivetrain::new(),
            world,
            hull_body,
            collider_metadata,
            wheels,
            turret_yaw_rad: 0.0,
            gun_pitch_rad: 0.0,
            reload_timer_s: 0.0,
            recoil_impulse_remaining: Vec3::ZERO,
            recoil_time_remaining: 0.0,
            recoil_world_offset_local: Vec3::ZERO,
            barrel_recoil_offset: 0.0,
            projectiles: Vec::new(),
            next_projectile_id: 1,
            recent_reports: Vec::new(),
        };
        sim.sync_wheel_world_positions();
        sim
    }

    /// Rebuild the tank with updated blueprint parameters.
    pub fn rebuild_tank(&mut self, blueprint: TankBlueprint, keep_position: bool) {
        let spawn_pos = if keep_position {
            let (pos, _) = self.hull_pose();
            Vec3::new(pos.x, pos.y.max(1.2) + 0.35, pos.z)
        } else {
            self.ground.spawn_position
        };

        self.world.remove_body_with_colliders(self.hull_body, true);
        self.blueprint = blueprint.sanitized();
        self.drivetrain = Drivetrain::new();
        self.hull_body = Self::spawn_hull(&mut self.world, &self.blueprint, spawn_pos);
        self.wheels = Self::init_wheels(&self.blueprint);
        self.turret_yaw_rad = 0.0;
        self.gun_pitch_rad = 0.0;
        self.reload_timer_s = 0.0;
        self.recoil_impulse_remaining = Vec3::ZERO;
        self.recoil_time_remaining = 0.0;
        self.barrel_recoil_offset = 0.0;
        self.sync_wheel_world_positions();
    }

    pub fn reset_position(&mut self) {
        let bp = self.blueprint.clone();
        self.rebuild_tank(bp, false);
        self.projectiles.clear();
        self.recent_reports.clear();
    }

    fn spawn_hull(world: &mut PhysicsWorld, bp: &TankBlueprint, spawn_pos: Vec3) -> RigidBodyHandle {
        let hx = bp.hull_width * 0.5;
        let hy = bp.hull_height * 0.5;
        let hz = bp.hull_length * 0.5;

        let rb = RigidBodyBuilder::dynamic()
            .translation(to_rapier_vec(spawn_pos))
            .linear_damping(0.08)
            .angular_damping(0.35)
            .can_sleep(false)
            .build();

        let collider = ColliderBuilder::cuboid(hx, hy, hz)
            .mass(bp.mass_kg())
            .friction(0.4)
            .restitution(0.0)
            .build();

        let (body_handle, _) = world.insert(rb, collider);
        body_handle
    }

    fn init_wheels(bp: &TankBlueprint) -> Vec<WheelState> {
        let z_positions = bp.wheel_z_positions();
        let track_x = bp.track_center_x();
        let attach_y = -bp.hull_height * 0.5;
        let mut wheels = Vec::with_capacity(z_positions.len() * 2);

        for (index, &z) in z_positions.iter().enumerate() {
            for is_left in [true, false] {
                let x = if is_left { -track_x } else { track_x };
                let local_center = Vec3::new(x, attach_y - bp.suspension_travel * 0.5, z);
                wheels.push(WheelState {
                    is_left,
                    index,
                    local_center,
                    world_center: local_center,
                    compression: 0.0,
                    grounded: false,
                    spin_angle: 0.0,
                });
            }
        }
        wheels
    }

    pub fn hull_pose(&self) -> (Vec3, Quat) {
        let body = &self.world.bodies[self.hull_body];
        let pos = from_rapier_vec(body.translation());
        let rot = from_rapier_quat(*body.rotation());
        (pos, rot)
    }

    pub fn hull_velocity(&self) -> Vec3 {
        let body = &self.world.bodies[self.hull_body];
        from_rapier_vec(body.linvel())
    }

    /// World position and rotation of the turret base.
    pub fn turret_pose(&self) -> (Vec3, Quat) {
        let (hull_pos, hull_rot) = self.hull_pose();
        let local_turret = Vec3::new(
            0.0,
            self.blueprint.hull_height * 0.5 + self.blueprint.turret_height * 0.5,
            self.blueprint.turret_offset_z,
        );
        let world_pos = hull_pos + hull_rot * local_turret;
        let world_rot = hull_rot * Quat::from_rotation_y(self.turret_yaw_rad);
        (world_pos, world_rot)
    }

    /// World position and rotation of the gun mantlet pivot.
    pub fn gun_pivot_pose(&self) -> (Vec3, Quat) {
        let (turret_pos, turret_rot) = self.turret_pose();
        let local_mantlet = Vec3::new(0.0, 0.0, -self.blueprint.turret_length * 0.45);
        let world_pos = turret_pos + turret_rot * local_mantlet;
        let world_rot = turret_rot * Quat::from_rotation_x(self.gun_pitch_rad);
        (world_pos, world_rot)
    }

    /// World position and forward direction of the gun muzzle.
    pub fn muzzle_pose(&self) -> (Vec3, Vec3) {
        let (pivot_pos, gun_rot) = self.gun_pivot_pose();
        let forward = gun_rot * Vec3::NEG_Z;
        let muzzle_pos =
            pivot_pos + forward * (self.blueprint.barrel_length - self.barrel_recoil_offset);
        (muzzle_pos, forward.normalize())
    }

    /// Cast a laser rangefinder ray along the current gun barrel axis.
    pub fn laser_rangefinder(&self, max_range_m: f32) -> Option<(f32, Vec3, Option<String>)> {
        let (muzzle_pos, muzzle_dir) = self.muzzle_pose();
        let filter = QueryFilter::default().exclude_rigid_body(self.hull_body);
        let ray = Ray::new(to_rapier_vec(muzzle_pos), to_rapier_vec(muzzle_dir));
        let (handle, hit) = self
            .world
            .cast_ray_and_get_normal(&ray, max_range_m, true, filter)?;
        let hit_pos = muzzle_pos + muzzle_dir * hit.time_of_impact;
        let name = self.collider_metadata.get(&handle).map(|m| m.name.clone());
        Some((hit.time_of_impact, hit_pos, name))
    }

    /// Raycast from an arbitrary camera ray to find a world aim point (excluding the player tank).
    pub fn raycast_world(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<Vec3> {
        let filter = QueryFilter::default().exclude_rigid_body(self.hull_body);
        let ray = Ray::new(to_rapier_vec(origin), to_rapier_vec(dir.normalize_or(Vec3::NEG_Z)));
        let (_handle, hit) = self
            .world
            .cast_ray_and_get_normal(&ray, max_dist, true, filter)?;
        Some(origin + dir.normalize_or(Vec3::NEG_Z) * hit.time_of_impact)
    }

    /// Advance the entire simulation by one fixed step (`FIXED_DT`).
    pub fn step(&mut self, input: ControlInput) {
        let dt = FIXED_DT;
        self.recent_reports.clear();

        // 1) Update turret traverse, gun elevation, reload, and recoil return.
        self.update_turret_and_gun(&input, dt);

        // 2) Fire main gun if requested and reloaded.
        if input.fire && self.reload_timer_s <= 0.0 {
            self.fire_gun();
        }

        // 3) Apply ongoing recoil brake force to the hull.
        self.apply_recoil_impulse(dt);

        // 4) Compute raycast suspension, drivetrain traction, and steering forces.
        self.apply_suspension_and_tracks(&input, dt);

        // 5) Step Rapier rigid body physics.
        self.world.integration_parameters.dt = dt;
        self.world.step();

        // 6) Sync wheel world positions for rendering.
        self.sync_wheel_world_positions();

        // 7) Advance ballistic projectiles with continuous raycast & armor resolution.
        self.step_projectiles(dt);
    }

    fn update_turret_and_gun(&mut self, input: &ControlInput, dt: f32) {
        let traverse_rad_s = self.blueprint.turret_traverse_deg_s.to_radians();
        let elev_rad_s = 18.0_f32.to_radians();

        let manual_active = input.turret_yaw_input.abs() > 0.01 || input.gun_pitch_input.abs() > 0.01;

        if !manual_active && let Some(aim_point) = input.aim_world_point {
            // Stabilized War Thunder-style tracking toward aim_point
            let (_, hull_rot) = self.hull_pose();
            let (turret_pos, _) = self.turret_pose();
            let to_target_world = (aim_point - turret_pos).normalize_or(Vec3::NEG_Z);
            let to_target_hull = hull_rot.inverse() * to_target_world;

            // Desired yaw in hull frame (-Z is forward, +yaw is CCW/left -> -X)
            let desired_yaw = (-to_target_hull.x).atan2(-to_target_hull.z);
            let yaw_err = wrap_angle(desired_yaw - self.turret_yaw_rad);
            let max_yaw_step = traverse_rad_s * dt;
            // Smooth proportional slowdown near target to eliminate micro-jitter
            let yaw_step = (yaw_err * 14.0 * dt).clamp(-max_yaw_step, max_yaw_step);
            self.turret_yaw_rad = wrap_angle(self.turret_yaw_rad + yaw_step);

            // Desired pitch in turret frame
            let (_, turret_rot) = self.turret_pose();
            let (pivot_pos, _) = self.gun_pivot_pose();
            let to_target_gun_world = (aim_point - pivot_pos).normalize_or(Vec3::NEG_Z);
            let to_target_turret = turret_rot.inverse() * to_target_gun_world;
            let horiz = (to_target_turret.x * to_target_turret.x
                + to_target_turret.z * to_target_turret.z)
                .sqrt()
                .max(1e-4);
            let desired_pitch = to_target_turret.y.atan2(horiz);
            let pitch_err = desired_pitch - self.gun_pitch_rad;
            let max_pitch_step = elev_rad_s * dt;
            let pitch_step = (pitch_err * 14.0 * dt).clamp(-max_pitch_step, max_pitch_step);
            self.gun_pitch_rad += pitch_step;
        } else {
            self.turret_yaw_rad = wrap_angle(
                self.turret_yaw_rad + input.turret_yaw_input.clamp(-1.0, 1.0) * traverse_rad_s * dt,
            );
            self.gun_pitch_rad += input.gun_pitch_input.clamp(-1.0, 1.0) * elev_rad_s * dt;
        }

        self.gun_pitch_rad = self.gun_pitch_rad.clamp(
            self.blueprint.elevation_min_deg.to_radians(),
            self.blueprint.elevation_max_deg.to_radians(),
        );

        if self.reload_timer_s > 0.0 {
            self.reload_timer_s = (self.reload_timer_s - dt).max(0.0);
        }

        if self.barrel_recoil_offset > 0.0 {
            self.barrel_recoil_offset = (self.barrel_recoil_offset - 1.25 * dt).max(0.0);
        }
    }

    fn fire_gun(&mut self) {
        let (muzzle_pos, muzzle_dir) = self.muzzle_pose();
        let hull_vel = self.hull_velocity();
        let shell = self.blueprint.shell.clone();
        let shell_vel = hull_vel + muzzle_dir * shell.muzzle_velocity_ms;

        let id = self.next_projectile_id;
        self.next_projectile_id += 1;

        self.projectiles.push(ProjectileState {
            id,
            shell: shell.clone(),
            origin: muzzle_pos,
            position: muzzle_pos,
            velocity: shell_vel,
            age_s: 0.0,
            ricochets: 0,
        });

        self.reload_timer_s = self.blueprint.reload_time_s;
        self.barrel_recoil_offset = 0.42;

        // Real recoil impulse: shell momentum * propellant gas factor (~1.75x).
        let impulse_mag = shell.mass_kg * shell.muzzle_velocity_ms * 1.75;
        self.recoil_impulse_remaining = -muzzle_dir * impulse_mag;
        self.recoil_time_remaining = 0.12;
        self.recoil_world_offset_local = Vec3::new(
            0.0,
            self.blueprint.hull_height * 0.5 + self.blueprint.turret_height * 0.5,
            self.blueprint.turret_offset_z,
        );
    }

    fn apply_recoil_impulse(&mut self, dt: f32) {
        if self.recoil_time_remaining <= 0.0 {
            return;
        }
        let step_dt = dt.min(self.recoil_time_remaining);
        let fraction = step_dt / self.recoil_time_remaining;
        let impulse_now = self.recoil_impulse_remaining * fraction;
        self.recoil_impulse_remaining -= impulse_now;
        self.recoil_time_remaining -= step_dt;

        let (hull_pos, hull_rot) = self.hull_pose();
        let apply_point = hull_pos + hull_rot * self.recoil_world_offset_local;
        let body = &mut self.world.bodies[self.hull_body];
        body.apply_impulse_at_point(
            to_rapier_vec(impulse_now),
            to_rapier_vec(apply_point),
            true,
        );
    }

    fn apply_suspension_and_tracks(&mut self, input: &ControlInput, dt: f32) {
        let (hull_pos, hull_rot) = self.hull_pose();
        let hull_up = hull_rot * Vec3::Y;
        let hull_forward = hull_rot * Vec3::NEG_Z;
        let hull_right = hull_rot * Vec3::X;

        let body = &self.world.bodies[self.hull_body];
        let linvel = from_rapier_vec(body.linvel());
        let angvel = from_rapier_vec(body.angvel());
        let com_world = from_rapier_vec(body.center_of_mass());

        let total_wheels = self.wheels.len().max(1) as f32;
        let mass_per_wheel = self.blueprint.mass_kg() / total_wheels;
        let omega = TAU * self.blueprint.suspension_freq_hz;
        let spring_k = mass_per_wheel * omega * omega;
        let damper_c = 2.0 * self.blueprint.damping_ratio * (spring_k * mass_per_wheel).sqrt();

        let travel = self.blueprint.suspension_travel;
        let wheel_r = self.blueprint.wheel_radius;
        let max_ray_len = travel + wheel_r;
        let attach_y = -self.blueprint.hull_height * 0.5;
        let track_x = self.blueprint.track_center_x();
        let z_positions = self.blueprint.wheel_z_positions();

        let throttle = input.throttle.clamp(-1.0, 1.0);
        let steer = input.steer.clamp(-1.0, 1.0);
        let max_fwd_ms = self.blueprint.max_speed_kmh / 3.6;
        let max_rev_ms = self.blueprint.max_reverse_kmh / 3.6;

        let forward_speed = linvel.dot(hull_forward);
        let engine_total_force = self.drivetrain.update(
            forward_speed,
            throttle,
            steer,
            self.blueprint.engine_power_watts(),
            max_fwd_ms,
            max_rev_ms,
            dt,
        );
        let max_drive_force_per_wheel = engine_total_force / total_wheels;

        let base_target_speed = if throttle >= 0.0 {
            throttle * max_fwd_ms
        } else {
            throttle * max_rev_ms
        };
        let pivot_speed = if throttle.abs() < 0.08 {
            steer * 4.8
        } else {
            steer * base_target_speed.abs().clamp(3.0, 9.0) * 0.75
        };

        let left_target_speed = (base_target_speed + pivot_speed).clamp(-max_rev_ms, max_fwd_ms);
        let right_target_speed = (base_target_speed - pivot_speed).clamp(-max_rev_ms, max_fwd_ms);

        let mut impulses: Vec<(Vec3, Vec3)> = Vec::with_capacity(self.wheels.len());
        let filter = QueryFilter::default().exclude_rigid_body(self.hull_body);

        for wheel in &mut self.wheels {
            let z = z_positions[wheel.index];
            let x = if wheel.is_left { -track_x } else { track_x };
            let attach_local = Vec3::new(x, attach_y, z);
            let attach_world = hull_pos + hull_rot * attach_local;

            let ray = Ray::new(to_rapier_vec(attach_world), to_rapier_vec(-hull_up));
            if let Some((_hit_collider, hit)) =
                self.world
                    .cast_ray_and_get_normal(&ray, max_ray_len, true, filter)
            {
                let dist = hit.time_of_impact;
                let compression = (max_ray_len - dist).clamp(0.0, travel);
                let contact_point = attach_world - hull_up * dist;
                let normal = from_rapier_vec(hit.normal).normalize_or(hull_up);

                let r = contact_point - com_world;
                let point_vel = linvel + angvel.cross(r);
                let comp_vel = -point_vel.dot(hull_up);

                let mut f_susp = (spring_k * compression + damper_c * comp_vel).max(0.0);
                if compression > travel * 0.85 {
                    let bump_ratio = (compression - travel * 0.85) / (travel * 0.15);
                    f_susp += spring_k * travel * 1.5 * bump_ratio;
                }
                let max_susp_force = mass_per_wheel * 9.81 * 7.5;
                f_susp = f_susp.min(max_susp_force);

                let susp_force_vec = normal * (f_susp * normal.dot(hull_up).clamp(0.25, 1.0));

                let track_fwd = (hull_forward - normal * hull_forward.dot(normal))
                    .normalize_or(hull_forward);
                let track_right =
                    (hull_right - normal * hull_right.dot(normal)).normalize_or(hull_right);

                let v_long = point_vel.dot(track_fwd);
                let v_lat = point_vel.dot(track_right);

                let target_v = if input.brake {
                    0.0
                } else if wheel.is_left {
                    left_target_speed
                } else {
                    right_target_speed
                };

                let mut f_long = if input.brake {
                    -v_long * mass_per_wheel * 8.0
                } else if throttle.abs() < 0.02 && steer.abs() < 0.02 {
                    -v_long * mass_per_wheel * 0.9
                } else {
                    let speed_err = target_v - v_long;
                    (speed_err * mass_per_wheel * 5.0)
                        .clamp(-max_drive_force_per_wheel, max_drive_force_per_wheel)
                };

                let max_long_grip = f_susp * 1.05;
                f_long = f_long.clamp(-max_long_grip, max_long_grip);

                let lat_mu = if throttle.abs() < 0.08 && steer.abs() > 0.1 {
                    0.48
                } else {
                    0.85
                };
                let max_lat_grip = f_susp * lat_mu;
                let f_lat = (-v_lat * mass_per_wheel * 7.0).clamp(-max_lat_grip, max_lat_grip);

                let total_force = susp_force_vec + track_fwd * f_long + track_right * f_lat;
                impulses.push((total_force * dt, contact_point));

                wheel.grounded = true;
                wheel.compression = compression;
                wheel.local_center = Vec3::new(x, attach_y - (dist - wheel_r), z);
                wheel.spin_angle -= (v_long / wheel_r) * dt;
            } else {
                wheel.grounded = false;
                wheel.compression = 0.0;
                wheel.local_center = Vec3::new(x, attach_y - travel, z);
            }
        }

        let body = &mut self.world.bodies[self.hull_body];
        for (impulse, point) in impulses {
            body.apply_impulse_at_point(to_rapier_vec(impulse), to_rapier_vec(point), true);
        }
    }

    fn sync_wheel_world_positions(&mut self) {
        let (hull_pos, hull_rot) = self.hull_pose();
        for wheel in &mut self.wheels {
            wheel.world_center = hull_pos + hull_rot * wheel.local_center;
        }
    }

    fn step_projectiles(&mut self, dt: f32) {
        let gravity = Vec3::new(0.0, -9.81, 0.0);
        let filter = QueryFilter::default().exclude_rigid_body(self.hull_body);

        let mut alive = Vec::with_capacity(self.projectiles.len());
        for mut proj in self.projectiles.drain(..) {
            proj.age_s += dt;
            if proj.age_s > 8.0 || proj.position.y < -10.0 {
                continue;
            }

            let speed = proj.velocity.length();
            let drag_k = proj.shell.drag_factor();
            let drag_accel = -proj.velocity * (drag_k * speed);
            let next_vel = proj.velocity + (gravity + drag_accel) * dt;
            let displacement = (proj.velocity + next_vel) * 0.5 * dt;
            let dist = displacement.length();

            if dist > 1e-5 {
                let dir = displacement / dist;
                let ray = Ray::new(to_rapier_vec(proj.position), to_rapier_vec(dir));
                if let Some((hit_handle, hit)) =
                    self.world.cast_ray_and_get_normal(&ray, dist, true, filter)
                {
                    let hit_pos = proj.position + dir * hit.time_of_impact;
                    let normal = from_rapier_vec(hit.normal).normalize_or(Vec3::Y);
                    let meta = self.collider_metadata.get(&hit_handle);
                    let target_name = meta
                        .map(|m| m.name.clone())
                        .unwrap_or_else(|| "Terrain".into());
                    let armor = meta.and_then(|m| m.armor);
                    let travel_dist = hit_pos.distance(proj.origin);

                    let report = resolve_impact(
                        &proj.shell,
                        proj.velocity,
                        hit_pos,
                        normal,
                        travel_dist,
                        target_name,
                        armor,
                    );

                    let did_ricochet =
                        report.outcome == PenetrationOutcome::Ricochet && proj.ricochets < 2;
                    self.recent_reports.push(report);

                    if did_ricochet {
                        // Reflect velocity across normal with energy loss and keep flying!
                        let reflected = proj.velocity - 2.0 * proj.velocity.dot(normal) * normal;
                        proj.velocity = reflected * 0.65;
                        proj.position = hit_pos + normal * 0.15;
                        proj.ricochets += 1;
                        alive.push(proj);
                    }
                    continue;
                }
            }

            proj.position += displacement;
            proj.velocity = next_vel;
            alive.push(proj);
        }
        self.projectiles = alive;
    }

    pub fn telemetry(&self) -> TankTelemetry {
        let (_pos, rot) = self.hull_pose();
        let vel = self.hull_velocity();
        let fwd = rot * Vec3::NEG_Z;
        let speed_kmh = vel.dot(fwd) * 3.6;

        let grounded_wheels = self.wheels.iter().filter(|w| w.grounded).count();
        let (_yaw_y, pitch_x, roll_z) = rot.to_euler(glam::EulerRot::YXZ);

        TankTelemetry {
            speed_kmh,
            rpm: self.drivetrain.rpm,
            gear_label: self.drivetrain.gear_label(),
            grounded_wheels,
            total_wheels: self.wheels.len(),
            turret_yaw_deg: self.turret_yaw_rad.to_degrees(),
            gun_pitch_deg: self.gun_pitch_rad.to_degrees(),
            reload_remaining_s: self.reload_timer_s,
            recoil_offset_m: self.barrel_recoil_offset,
            hull_pitch_deg: pitch_x.to_degrees(),
            hull_roll_deg: roll_z.to_degrees(),
        }
    }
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

fn to_rapier_vec(v: Vec3) -> Vector {
    Vector::new(v.x, v.y, v.z)
}

fn from_rapier_vec(v: Vector) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn to_rapier_quat(q: Quat) -> rapier3d::prelude::Rotation {
    rapier3d::prelude::Rotation::from_xyzw(q.x, q.y, q.z, q.w)
}

fn from_rapier_quat(q: rapier3d::prelude::Rotation) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}
