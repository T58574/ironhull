use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ballistics::ShellBlueprint;

/// Editable tank parameters for the tank builder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TankBlueprint {
    pub name: String,

    // Hull geometry & mass
    pub hull_length: f32,
    pub hull_width: f32,
    pub hull_height: f32,
    pub mass_tons: f32,

    // Suspension & running gear
    pub wheels_per_side: usize,
    pub wheel_radius: f32,
    pub suspension_travel: f32,
    /// Natural frequency of the suspension in Hz (auto-scales stiffness with mass).
    pub suspension_freq_hz: f32,
    /// Damping ratio (0.4..0.9). ~0.6 feels heavy and planted.
    pub damping_ratio: f32,
    pub track_width: f32,

    // Mobility
    pub engine_power_hp: f32,
    pub max_speed_kmh: f32,
    pub max_reverse_kmh: f32,

    // Turret & gun
    pub turret_length: f32,
    pub turret_width: f32,
    pub turret_height: f32,
    /// Longitudinal offset of the turret ring along hull (-Z is forward).
    pub turret_offset_z: f32,
    pub turret_traverse_deg_s: f32,

    pub gun_caliber_mm: f32,
    pub barrel_length: f32,
    pub reload_time_s: f32,
    pub elevation_min_deg: f32,
    pub elevation_max_deg: f32,

    /// Loaded main gun shell design.
    #[serde(default)]
    pub shell: ShellBlueprint,
}

impl Default for TankBlueprint {
    fn default() -> Self {
        Self::modern_mbt()
    }
}

impl TankBlueprint {
    pub fn modern_mbt() -> Self {
        Self {
            name: "MBT-46 Modern".to_string(),
            hull_length: 6.8,
            hull_width: 3.4,
            hull_height: 1.15,
            mass_tons: 46.0,

            wheels_per_side: 6,
            wheel_radius: 0.34,
            suspension_travel: 0.50,
            suspension_freq_hz: 1.55,
            damping_ratio: 0.62,
            track_width: 0.58,

            engine_power_hp: 1250.0,
            max_speed_kmh: 65.0,
            max_reverse_kmh: 24.0,

            turret_length: 3.2,
            turret_width: 2.5,
            turret_height: 0.72,
            turret_offset_z: -0.25,
            turret_traverse_deg_s: 38.0,

            gun_caliber_mm: 125.0,
            barrel_length: 5.4,
            reload_time_s: 3.5,
            elevation_min_deg: -7.0,
            elevation_max_deg: 18.0,
            shell: ShellBlueprint::apfsds_125mm(),
        }
    }

    pub fn light_tank() -> Self {
        let mut shell = ShellBlueprint::apfsds_125mm();
        shell.name = "M900 105mm APFSDS".into();
        shell.caliber_mm = 105.0;
        shell.rod_diameter_mm = 22.0;
        shell.rod_length_mm = 540.0;
        shell.mass_kg = 3.9;
        shell.muzzle_velocity_ms = 1520.0;

        Self {
            name: "LT-24 Recon".to_string(),
            hull_length: 5.8,
            hull_width: 2.9,
            hull_height: 1.05,
            mass_tons: 24.0,

            wheels_per_side: 5,
            wheel_radius: 0.32,
            suspension_travel: 0.52,
            suspension_freq_hz: 1.75,
            damping_ratio: 0.58,
            track_width: 0.48,

            engine_power_hp: 750.0,
            max_speed_kmh: 78.0,
            max_reverse_kmh: 35.0,

            turret_length: 2.6,
            turret_width: 2.1,
            turret_height: 0.65,
            turret_offset_z: -0.1,
            turret_traverse_deg_s: 48.0,

            gun_caliber_mm: 105.0,
            barrel_length: 4.8,
            reload_time_s: 2.8,
            elevation_min_deg: -10.0,
            elevation_max_deg: 22.0,
            shell,
        }
    }

    pub fn heavy_tank() -> Self {
        let mut shell = ShellBlueprint::apfsds_125mm();
        shell.name = "DM73 130mm DU APFSDS".into();
        shell.material = crate::ballistics::PenetratorMaterial::DepletedUranium;
        shell.caliber_mm = 130.0;
        shell.rod_diameter_mm = 27.0;
        shell.rod_length_mm = 780.0;
        shell.mass_kg = 6.8;
        shell.muzzle_velocity_ms = 1820.0;

        Self {
            name: "HT-68 Breakthrough".to_string(),
            hull_length: 7.5,
            hull_width: 3.8,
            hull_height: 1.32,
            mass_tons: 68.0,

            wheels_per_side: 7,
            wheel_radius: 0.36,
            suspension_travel: 0.46,
            suspension_freq_hz: 1.40,
            damping_ratio: 0.68,
            track_width: 0.68,

            engine_power_hp: 1500.0,
            max_speed_kmh: 52.0,
            max_reverse_kmh: 18.0,

            turret_length: 3.7,
            turret_width: 2.9,
            turret_height: 0.85,
            turret_offset_z: -0.35,
            turret_traverse_deg_s: 26.0,

            gun_caliber_mm: 130.0,
            barrel_length: 6.2,
            reload_time_s: 4.8,
            elevation_min_deg: -6.0,
            elevation_max_deg: 16.0,
            shell,
        }
    }

    /// Clamp fields to physically sane ranges so user edits never blow up the solver.
    pub fn sanitized(mut self) -> Self {
        self.hull_length = self.hull_length.clamp(3.5, 10.0);
        self.hull_width = self.hull_width.clamp(2.0, 4.8);
        self.hull_height = self.hull_height.clamp(0.7, 2.0);
        self.mass_tons = self.mass_tons.clamp(8.0, 120.0);

        self.wheels_per_side = self.wheels_per_side.clamp(4, 8);
        self.wheel_radius = self.wheel_radius.clamp(0.22, 0.55);
        self.suspension_travel = self.suspension_travel.clamp(0.25, 0.85);
        self.suspension_freq_hz = self.suspension_freq_hz.clamp(0.9, 3.0);
        self.damping_ratio = self.damping_ratio.clamp(0.25, 1.2);
        self.track_width = self.track_width.clamp(0.3, 0.9);

        self.engine_power_hp = self.engine_power_hp.clamp(200.0, 3000.0);
        self.max_speed_kmh = self.max_speed_kmh.clamp(20.0, 100.0);
        self.max_reverse_kmh = self.max_reverse_kmh.clamp(8.0, 50.0);

        self.turret_length = self.turret_length.clamp(1.5, self.hull_length * 0.75);
        self.turret_width = self.turret_width.clamp(1.2, self.hull_width * 0.95);
        self.turret_height = self.turret_height.clamp(0.4, 1.3);
        let max_off = self.hull_length * 0.3;
        self.turret_offset_z = self.turret_offset_z.clamp(-max_off, max_off);
        self.turret_traverse_deg_s = self.turret_traverse_deg_s.clamp(8.0, 80.0);

        self.gun_caliber_mm = self.gun_caliber_mm.clamp(30.0, 180.0);
        self.barrel_length = self.barrel_length.clamp(2.0, 8.5);
        self.reload_time_s = self.reload_time_s.clamp(0.5, 15.0);
        self.elevation_min_deg = self.elevation_min_deg.clamp(-15.0, 0.0);
        self.elevation_max_deg = self.elevation_max_deg.clamp(5.0, 45.0);

        self.shell.caliber_mm = self.gun_caliber_mm;
        self.shell = self.shell.sanitized();
        self
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), String> {
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let bp: Self = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        Ok(bp.sanitized())
    }

    pub fn mass_kg(&self) -> f32 {
        self.mass_tons * 1000.0
    }

    pub fn engine_power_watts(&self) -> f32 {
        self.engine_power_hp * 745.7
    }

    pub fn power_to_weight_hp_per_ton(&self) -> f32 {
        self.engine_power_hp / self.mass_tons.max(1.0)
    }

    /// Lateral distance from hull centerline to track centerline.
    pub fn track_center_x(&self) -> f32 {
        (self.hull_width * 0.5) - (self.track_width * 0.45)
    }

    /// Longitudinal positions of road wheels along hull (-Z is forward).
    pub fn wheel_z_positions(&self) -> Vec<f32> {
        let span = (self.hull_length * 0.72).max(2.0);
        let n = self.wheels_per_side.max(2);
        (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                -span * 0.5 + t * span
            })
            .collect()
    }
}
