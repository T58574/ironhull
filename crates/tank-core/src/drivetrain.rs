/// Simplified but physically grounded diesel/turbine tank drivetrain:
/// RPM curve, multi-speed automatic transmission, and tractive force calculation.
#[derive(Debug, Clone)]
pub struct Drivetrain {
    pub idle_rpm: f32,
    pub max_rpm: f32,
    pub rpm: f32,
    /// Current gear: negative = reverse (-2, -1), 0 = neutral, positive = forward (1..=6).
    pub gear: i8,
    shift_cooldown_s: f32,
}

impl Default for Drivetrain {
    fn default() -> Self {
        Self::new()
    }
}

impl Drivetrain {
    pub fn new() -> Self {
        Self {
            idle_rpm: 750.0,
            max_rpm: 2600.0,
            rpm: 750.0,
            gear: 0,
            shift_cooldown_s: 0.0,
        }
    }

    pub fn gear_label(&self) -> String {
        match self.gear {
            0 => "N".to_string(),
            g if g > 0 => format!("F{}", g),
            g => format!("R{}", -g),
        }
    }

    /// Update automatic gearbox & engine RPM, returning total available tractive force (Newtons).
    pub fn update(
        &mut self,
        forward_speed_ms: f32,
        throttle: f32,
        steer: f32,
        engine_power_watts: f32,
        max_fwd_ms: f32,
        max_rev_ms: f32,
        dt: f32,
    ) -> f32 {
        if self.shift_cooldown_s > 0.0 {
            self.shift_cooldown_s = (self.shift_cooldown_s - dt).max(0.0);
        }

        // Gear speed thresholds as fractions of max forward/reverse speed
        let fwd_bands = [0.18_f32, 0.32, 0.48, 0.66, 0.84, 1.05];
        let rev_bands = [0.48_f32, 1.05];

        let desired_gear = if throttle > 0.05 {
            let ratio = (forward_speed_ms.max(0.0) / max_fwd_ms.max(1.0)).clamp(0.0, 1.2);
            let mut g = 1_i8;
            for (i, &band) in fwd_bands.iter().enumerate() {
                if ratio <= band {
                    g = (i + 1) as i8;
                    break;
                }
                g = fwd_bands.len() as i8;
            }
            g
        } else if throttle < -0.05 {
            let ratio = ((-forward_speed_ms).max(0.0) / max_rev_ms.max(1.0)).clamp(0.0, 1.2);
            if ratio <= rev_bands[0] { -1 } else { -2 }
        } else if steer.abs() > 0.1 {
            // Neutral pivot uses 1st gear torque path
            1
        } else if forward_speed_ms.abs() < 0.4 {
            0
        } else {
            self.gear
        };

        if desired_gear != self.gear && self.shift_cooldown_s <= 0.0 {
            self.gear = desired_gear;
            self.shift_cooldown_s = 0.28;
        }

        // Compute normalized gear speed -> RPM
        let speed_ratio = if self.gear > 0 {
            let idx = (self.gear as usize - 1).min(fwd_bands.len() - 1);
            let top = fwd_bands[idx] * max_fwd_ms;
            let low = if idx == 0 {
                0.0
            } else {
                fwd_bands[idx - 1] * max_fwd_ms * 0.72
            };
            ((forward_speed_ms.max(0.0) - low) / (top - low).max(1.0)).clamp(0.0, 1.05)
        } else if self.gear < 0 {
            let idx = ((-self.gear) as usize - 1).min(rev_bands.len() - 1);
            let top = rev_bands[idx] * max_rev_ms;
            ((-forward_speed_ms).max(0.0) / top.max(1.0)).clamp(0.0, 1.05)
        } else {
            0.0
        };

        let load_rpm = self.idle_rpm + (self.max_rpm - self.idle_rpm) * speed_ratio;
        let throttle_rev = self.idle_rpm + (throttle.abs().max(steer.abs() * 0.6)) * 900.0;
        let target_rpm = load_rpm.max(throttle_rev).clamp(self.idle_rpm, self.max_rpm);
        self.rpm += (target_rpm - self.rpm) * (8.0 * dt).min(1.0);

        // Torque curve: modern tank diesels deliver strong torque across 1200..2400 RPM
        let rpm_norm = ((self.rpm - self.idle_rpm) / (self.max_rpm - self.idle_rpm)).clamp(0.0, 1.0);
        let torque_curve = 0.72 + 0.35 * (rpm_norm * std::f32::consts::PI).sin();

        // Low-gear mechanical advantage: F = P / max(v, v_knee)
        let v_knee = match self.gear.abs() {
            1 => 2.1,
            2 => 3.5,
            3 => 5.5,
            4 => 8.0,
            5 => 11.0,
            _ => 14.0,
        };
        let eff_v = forward_speed_ms.abs().max(v_knee);
        (engine_power_watts / eff_v) * torque_curve * 1.15
    }
}
