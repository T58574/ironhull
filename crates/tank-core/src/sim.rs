use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::{Quat, Vec3};
use rapier3d::prelude::{
    ColliderBuilder, ColliderHandle, PhysicsWorld, Pose, QueryFilter, Ray, RigidBodyBuilder,
    RigidBodyHandle, Vector,
};

use crate::config::TankBlueprint;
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
    /// Turret yaw rate input in [-1.0, 1.0] (+1 = left/CCW, -1 = right/CW).
    pub turret_yaw_input: f32,
    /// Gun elevation rate input in [-1.0, 1.0] (+1 = up, -1 = down).
    pub gun_pitch_input: f32,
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
    pub position: Vec3,
    pub velocity: Vec3,
    pub caliber_mm: f32,
    pub mass_kg: f32,
    pub age_s: f32,
}

#[derive(Debug, Clone)]
pub struct ImpactEvent {
    pub position: Vec3,
    pub normal: Vec3,
    pub speed_ms: f32,
    pub hit_target: bool,
    pub target_name: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct TankTelemetry {
    pub speed_kmh: f32,
    pub grounded_wheels: usize,
    pub total_wheels: usize,
    pub turret_yaw_deg: f32,
    pub gun_pitch_deg: f32,
    pub reload_remaining_s: f32,
    pub recoil_offset_m: f32,
    pub hull_pitch_deg: f32,
    pub hull_roll_deg: f32,
}

pub struct TankSimulation {
    pub blueprint: TankBlueprint,
    pub ground: ProvingGround,
    world: PhysicsWorld,
    hull_body: RigidBodyHandle,
    collider_metadata: HashMap<ColliderHandle, (ObstacleKind, String)>,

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
    pub recent_impacts: Vec<ImpactEvent>,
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
            collider_metadata.insert(handle, (obs.kind, obs.name.clone()));
        }

        let hull_body = Self::spawn_hull(&mut world, &blueprint, ground.spawn_position);
        let wheels = Self::init_wheels(&blueprint);

        let mut sim = Self {
            blueprint,
            ground,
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
            recent_impacts: Vec::new(),
        };
        // Populate initial wheel world positions.
        sim.sync_wheel_world_positions();
        sim
    }

    /// Rebuild the tank with updated blueprint parameters at spawn position.
    pub fn rebuild_tank(&mut self, blueprint: TankBlueprint, keep_position: bool) {
        let spawn_pos = if keep_position {
            let (pos, _) = self.hull_pose();
            Vec3::new(pos.x, pos.y.max(1.2) + 0.35, pos.z)
        } else {
            self.ground.spawn_position
        };

        self.world.remove_body_with_colliders(self.hull_body, true);
        self.blueprint = blueprint.sanitized();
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
        self.recent_impacts.clear();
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

        // Keep collider slightly inset at bottom so suspension rays do the primary ground contact.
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
        let muzzle_pos = pivot_pos + forward * (self.blueprint.barrel_length - self.barrel_recoil_offset);
        (muzzle_pos, forward.normalize())
    }

    /// Advance the entire simulation by one fixed step (`FIXED_DT`).
    pub fn step(&mut self, input: ControlInput) {
        let dt = FIXED_DT;
        self.recent_impacts.clear();

        // 1) Update turret traverse, gun elevation, reload, and recoil return.
        self.update_turret_and_gun(&input, dt);

        // 2) Fire main gun if requested and reloaded.
        if input.fire && self.reload_timer_s <= 0.0 {
            self.fire_gun();
        }

        // 3) Apply ongoing recoil brake force to the hull.
        self.apply_recoil_impulse(dt);

        // 4) Compute raycast suspension, traction, and steering forces for each road wheel.
        self.apply_suspension_and_tracks(&input, dt);

        // 5) Step Rapier rigid body physics.
        self.world.integration_parameters.dt = dt;
        self.world.step();

        // 6) Sync wheel world positions for rendering.
        self.sync_wheel_world_positions();

        // 7) Advance ballistic projectiles with continuous raycast hit detection.
        self.step_projectiles(dt);
    }

    fn update_turret_and_gun(&mut self, input: &ControlInput, dt: f32) {
        let traverse_rad_s = self.blueprint.turret_traverse_deg_s.to_radians();
        self.turret_yaw_rad += input.turret_yaw_input.clamp(-1.0, 1.0) * traverse_rad_s * dt;
        // Wrap yaw into [-PI, PI]
        if self.turret_yaw_rad > std::f32::consts::PI {
            self.turret_yaw_rad -= TAU;
        } else if self.turret_yaw_rad < -std::f32::consts::PI {
            self.turret_yaw_rad += TAU;
        }

        let elev_rad_s = 16.0_f32.to_radians();
        self.gun_pitch_rad += input.gun_pitch_input.clamp(-1.0, 1.0) * elev_rad_s * dt;
        self.gun_pitch_rad = self.gun_pitch_rad.clamp(
            self.blueprint.elevation_min_deg.to_radians(),
            self.blueprint.elevation_max_deg.to_radians(),
        );

        if self.reload_timer_s > 0.0 {
            self.reload_timer_s = (self.reload_timer_s - dt).max(0.0);
        }

        // Smooth recuperator return for visual barrel recoil.
        if self.barrel_recoil_offset > 0.0 {
            self.barrel_recoil_offset = (self.barrel_recoil_offset - 1.2 * dt).max(0.0);
        }
    }

    fn fire_gun(&mut self) {
        let (muzzle_pos, muzzle_dir) = self.muzzle_pose();
        let hull_vel = self.hull_velocity();
        let shell_vel = hull_vel + muzzle_dir * self.blueprint.muzzle_velocity_ms;

        let id = self.next_projectile_id;
        self.next_projectile_id += 1;

        self.projectiles.push(ProjectileState {
            id,
            position: muzzle_pos,
            velocity: shell_vel,
            caliber_mm: self.blueprint.gun_caliber_mm,
            mass_kg: self.blueprint.shell_mass_kg,
            age_s: 0.0,
        });

        self.reload_timer_s = self.blueprint.reload_time_s;
        self.barrel_recoil_offset = 0.42;

        // Real recoil impulse: shell momentum * propellant gas factor (~1.75x for modern tank guns).
        // Spread over 0.12s to model the hydraulic recoil brake, rocking the hull on its suspension.
        let impulse_mag = self.blueprint.shell_mass_kg * self.blueprint.muzzle_velocity_ms * 1.75;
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

        // Collect impulses first to avoid borrowing `self.world` mutably during raycasts.
        let mut impulses: Vec<(Vec3, Vec3)> = Vec::with_capacity(self.wheels.len());

        let throttle = input.throttle.clamp(-1.0, 1.0);
        let steer = input.steer.clamp(-1.0, 1.0);
        let max_fwd_ms = self.blueprint.max_speed_kmh / 3.6;
        let max_rev_ms = self.blueprint.max_reverse_kmh / 3.6;

        // Desired track speeds (differential steering + neutral pivot turn).
        let base_target_speed = if throttle >= 0.0 {
            throttle * max_fwd_ms
        } else {
            throttle * max_rev_ms
        };
        let pivot_speed = if throttle.abs() < 0.08 {
            // Neutral turn in place
            steer * 4.8
        } else {
            steer * base_target_speed.abs().clamp(3.0, 9.0) * 0.75
        };

        let left_target_speed = (base_target_speed + pivot_speed).clamp(-max_rev_ms, max_fwd_ms);
        let right_target_speed = (base_target_speed - pivot_speed).clamp(-max_rev_ms, max_fwd_ms);

        let forward_speed = linvel.dot(hull_forward);
        // Available tractive force from engine power P = F * v (with torque knee at 2.5 m/s).
        let engine_total_force =
            self.blueprint.engine_power_watts() / forward_speed.abs().max(2.5);
        let max_drive_force_per_wheel = (engine_total_force / total_wheels) * 1.15;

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

                // Point velocity on the rigid body at contact point.
                let r = contact_point - com_world;
                let point_vel = linvel + angvel.cross(r);

                // Compression velocity along hull_up (positive when compressing).
                let comp_vel = -point_vel.dot(hull_up);

                // Spring + damper force, plus progressive bump-stop near full compression.
                let mut f_susp = (spring_k * compression + damper_c * comp_vel).max(0.0);
                if compression > travel * 0.85 {
                    let bump_ratio = (compression - travel * 0.85) / (travel * 0.15);
                    f_susp += spring_k * travel * 1.5 * bump_ratio;
                }
                // Safety clamp so extreme drops never explode the solver.
                let max_susp_force = mass_per_wheel * 9.81 * 7.5;
                f_susp = f_susp.min(max_susp_force);

                let susp_force_vec = normal * (f_susp * normal.dot(hull_up).clamp(0.25, 1.0));

                // Project hull forward/right onto the contact plane for traction & lateral grip.
                let track_fwd = (hull_forward - normal * hull_forward.dot(normal))
                    .normalize_or(hull_forward);
                let track_right =
                    (hull_right - normal * hull_right.dot(normal)).normalize_or(hull_right);

                let v_long = point_vel.dot(track_fwd);
                let v_lat = point_vel.dot(track_right);

                // Longitudinal drive / braking force.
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
                    // Rolling resistance when coasting.
                    -v_long * mass_per_wheel * 0.9
                } else {
                    let speed_err = target_v - v_long;
                    (speed_err * mass_per_wheel * 5.0)
                        .clamp(-max_drive_force_per_wheel, max_drive_force_per_wheel)
                };

                // Track longitudinal grip limit (steel grousers on dirt/concrete ~0.95).
                let max_long_grip = f_susp * 1.05;
                f_long = f_long.clamp(-max_long_grip, max_long_grip);

                // Lateral friction: strong grip in straight driving, slightly relaxed during neutral pivot.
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

            // Simple quadratic aerodynamic drag (realistic order of magnitude for APFSDS).
            let speed = proj.velocity.length();
            let drag_coeff = 0.00018;
            let drag_accel = -proj.velocity * (drag_coeff * speed);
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
                    let hit_target = meta
                        .map(|(kind, _)| *kind == ObstacleKind::TargetPlate)
                        .unwrap_or(false);
                    let target_name = meta.map(|(_, name)| name.clone());

                    self.recent_impacts.push(ImpactEvent {
                        position: hit_pos,
                        normal,
                        speed_ms: speed,
                        hit_target,
                        target_name,
                    });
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
        let (yaw_y, pitch_x, roll_z) = rot.to_euler(glam::EulerRot::YXZ);
        let _ = yaw_y;

        TankTelemetry {
            speed_kmh,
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
