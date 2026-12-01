use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ballistics::ShellBlueprint;

/// Parametric Sprocket-style hull silhouette & side-skirt geometry.
/// All ratios are relative to `hull_length`, `hull_width`, and `hull_height`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HullShapeConfig {
    /// Upper glacis horizontal slope run as fraction of hull_length (0.05..0.45).
    pub front_upper_slope: f32,
    /// Lower glacis horizontal tuck under belly as fraction of hull_length (0.02..0.30).
    pub front_lower_tuck: f32,
    /// Vertical position of the front nose beak in [-0.45, +0.45] of hull_height.
    pub front_nose_height: f32,
    /// Rear transom lower tuck as fraction of hull_length (0.0..0.25).
    pub rear_slope_tuck: f32,
    /// Rear upper transom drop as fraction of hull_height (0.0..0.45).
    pub rear_top_drop: f32,
    /// Sponson width ratio at the hull belly vs top deck (0.55..1.0).
    pub belly_width_ratio: f32,
    /// Enable flush ballistic side skirts over upper tracks.
    pub side_skirts_enabled: bool,
    /// Side skirt vertical height as fraction of hull_height (0.20..0.65).
    pub side_skirt_height: f32,
    /// Number of modular skirt panels per side (1..8).
    pub side_skirt_panels: usize,
}

impl Default for HullShapeConfig {
    fn default() -> Self {
        Self {
            front_upper_slope: 0.28,
            front_lower_tuck: 0.14,
            front_nose_height: -0.05,
            rear_slope_tuck: 0.08,
            rear_top_drop: 0.12,
            belly_width_ratio: 0.72,
            side_skirts_enabled: true,
            side_skirt_height: 0.42,
            side_skirt_panels: 6,
        }
    }
}

impl HullShapeConfig {
    pub fn sanitized(mut self) -> Self {
        self.front_upper_slope = self.front_upper_slope.clamp(0.04, 0.45);
        self.front_lower_tuck = self.front_lower_tuck.clamp(0.02, 0.30);
        self.front_nose_height = self.front_nose_height.clamp(-0.45, 0.45);
        self.rear_slope_tuck = self.rear_slope_tuck.clamp(0.0, 0.25);
        self.rear_top_drop = self.rear_top_drop.clamp(0.0, 0.45);
        self.belly_width_ratio = self.belly_width_ratio.clamp(0.50, 1.0);
        self.side_skirt_height = self.side_skirt_height.clamp(0.18, 0.68);
        self.side_skirt_panels = self.side_skirt_panels.clamp(1, 8);
        self
    }
}

/// Parametric roadwheel, drive sprocket, idler, and return-roller configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RunningGearConfig {
    /// Roadwheel span along hull length (0.55..0.82).
    pub wheel_span_ratio: f32,
    /// Drive sprocket radius relative to roadwheel radius (0.70..1.25).
    pub sprocket_radius_ratio: f32,
    /// Front idler radius relative to roadwheel radius (0.65..1.15).
    pub idler_radius_ratio: f32,
    /// Vertical offset of rear drive sprocket center relative to hull bottom (m).
    pub sprocket_height_offset: f32,
    /// Vertical offset of front idler center relative to hull bottom (m).
    pub idler_height_offset: f32,
    /// Number of sprocket teeth around the drive sprocket (8..18).
    pub sprocket_teeth: usize,
    /// Number of upper return rollers per side (0..5).
    pub return_rollers: usize,
    /// Number of radial hub bolts/spokes on roadwheels (0, 5, 6, 8).
    pub wheel_bolts: usize,
    /// Rubber tire rim thickness fraction (0.08..0.32).
    pub tire_thickness_ratio: f32,
}

impl Default for RunningGearConfig {
    fn default() -> Self {
        Self {
            wheel_span_ratio: 0.72,
            sprocket_radius_ratio: 0.90,
            idler_radius_ratio: 0.84,
            sprocket_height_offset: 0.24,
            idler_height_offset: 0.26,
            sprocket_teeth: 12,
            return_rollers: 3,
            wheel_bolts: 6,
            tire_thickness_ratio: 0.20,
        }
    }
}

impl RunningGearConfig {
    pub fn sanitized(mut self) -> Self {
        self.wheel_span_ratio = self.wheel_span_ratio.clamp(0.55, 0.82);
        self.sprocket_radius_ratio = self.sprocket_radius_ratio.clamp(0.70, 1.25);
        self.idler_radius_ratio = self.idler_radius_ratio.clamp(0.65, 1.15);
        self.sprocket_height_offset = self.sprocket_height_offset.clamp(0.05, 0.55);
        self.idler_height_offset = self.idler_height_offset.clamp(0.05, 0.55);
        self.sprocket_teeth = self.sprocket_teeth.clamp(8, 18);
        self.return_rollers = self.return_rollers.clamp(0, 5);
        self.wheel_bolts = self.wheel_bolts.clamp(0, 10);
        self.tire_thickness_ratio = self.tire_thickness_ratio.clamp(0.06, 0.35);
        self
    }
}

/// Parametric articulated track link chain configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackConfig {
    /// Number of individual articulated track links per side (36..72).
    pub links_per_side: usize,
    /// Track shoe thickness in meters (0.035..0.09).
    pub shoe_thickness: f32,
    /// Center guide-horn height in meters (0.0..0.10).
    pub guide_horn_height: f32,
    /// Catenary sag of the upper track run between return rollers in meters (0.0..0.07).
    pub top_sag: f32,
}

impl Default for TrackConfig {
    fn default() -> Self {
        Self {
            links_per_side: 56,
            shoe_thickness: 0.055,
            guide_horn_height: 0.065,
            top_sag: 0.022,
        }
    }
}

impl TrackConfig {
    pub fn sanitized(mut self) -> Self {
        self.links_per_side = self.links_per_side.clamp(36, 72);
        self.shoe_thickness = self.shoe_thickness.clamp(0.035, 0.095);
        self.guide_horn_height = self.guide_horn_height.clamp(0.0, 0.10);
        self.top_sag = self.top_sag.clamp(0.0, 0.07);
        self
    }
}

/// Parametric Sprocket-style faceted turret silhouette, mantlet, and cupola.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TurretShapeConfig {
    /// Front face width as fraction of turret_width (0.25 = sharp wedge, 0.90 = flat box).
    pub front_width_ratio: f32,
    /// Rear bustle width as fraction of turret_width (0.35..0.95).
    pub rear_width_ratio: f32,
    /// Longitudinal cheek peak position along turret_length (-0.35 = forward, +0.15 = mid-rear).
    pub cheek_z_ratio: f32,
    /// Roof width/length taper relative to turret base (0.68 = heavily sloped cheeks, 1.0 = vertical).
    pub roof_taper: f32,
    /// Gun mantlet width as fraction of turret_width (0.20..0.55).
    pub mantlet_width_ratio: f32,
    /// Gun mantlet height as fraction of turret_height (0.35..0.85).
    pub mantlet_height_ratio: f32,
    /// Gun mantlet protrusion depth in meters (0.15..0.60).
    pub mantlet_depth: f32,
    /// Enable commander's cupola on turret roof.
    pub cupola_enabled: bool,
    pub cupola_radius: f32,
    pub cupola_height: f32,
    /// Cupola lateral offset as fraction of turret_width (-0.35..0.35).
    pub cupola_offset_x: f32,
    /// Cupola longitudinal offset as fraction of turret_length (-0.30..0.35).
    pub cupola_offset_z: f32,
}

impl Default for TurretShapeConfig {
    fn default() -> Self {
        Self {
            front_width_ratio: 0.42,
            rear_width_ratio: 0.78,
            cheek_z_ratio: -0.14,
            roof_taper: 0.86,
            mantlet_width_ratio: 0.34,
            mantlet_height_ratio: 0.62,
            mantlet_depth: 0.34,
            cupola_enabled: true,
            cupola_radius: 0.30,
            cupola_height: 0.16,
            cupola_offset_x: 0.22,
            cupola_offset_z: 0.08,
        }
    }
}

impl TurretShapeConfig {
    pub fn sanitized(mut self) -> Self {
        self.front_width_ratio = self.front_width_ratio.clamp(0.22, 0.95);
        self.rear_width_ratio = self.rear_width_ratio.clamp(0.35, 0.98);
        self.cheek_z_ratio = self.cheek_z_ratio.clamp(-0.35, 0.20);
        self.roof_taper = self.roof_taper.clamp(0.65, 1.0);
        self.mantlet_width_ratio = self.mantlet_width_ratio.clamp(0.18, 0.60);
        self.mantlet_height_ratio = self.mantlet_height_ratio.clamp(0.32, 0.90);
        self.mantlet_depth = self.mantlet_depth.clamp(0.14, 0.65);
        self.cupola_radius = self.cupola_radius.clamp(0.16, 0.45);
        self.cupola_height = self.cupola_height.clamp(0.06, 0.32);
        self.cupola_offset_x = self.cupola_offset_x.clamp(-0.35, 0.35);
        self.cupola_offset_z = self.cupola_offset_z.clamp(-0.30, 0.35);
        self
    }
}

/// Parametric main gun barrel geometry (breech collar, taper, bore evacuator, muzzle brake).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GunShapeConfig {
    /// Muzzle outer diameter relative to breech diameter (0.55..1.0).
    pub barrel_taper: f32,
    /// Heavy breech collar length as fraction of barrel_length (0.05..0.28).
    pub breech_collar_ratio: f32,
    /// Enable cylindrical bore evacuator (fume extractor).
    pub fume_extractor_enabled: bool,
    /// Position of bore evacuator along barrel (0.20..0.80).
    pub fume_extractor_pos: f32,
    /// Bore evacuator radius relative to base barrel radius (1.20..1.90).
    pub fume_extractor_radius_ratio: f32,
    /// Enable slotted cylindrical muzzle brake at barrel tip.
    pub muzzle_brake_enabled: bool,
}

impl Default for GunShapeConfig {
    fn default() -> Self {
        Self {
            barrel_taper: 0.78,
            breech_collar_ratio: 0.14,
            fume_extractor_enabled: true,
            fume_extractor_pos: 0.48,
            fume_extractor_radius_ratio: 1.52,
            muzzle_brake_enabled: false,
        }
    }
}

impl GunShapeConfig {
    pub fn sanitized(mut self) -> Self {
        self.barrel_taper = self.barrel_taper.clamp(0.55, 1.0);
        self.breech_collar_ratio = self.breech_collar_ratio.clamp(0.05, 0.30);
        self.fume_extractor_pos = self.fume_extractor_pos.clamp(0.20, 0.80);
        self.fume_extractor_radius_ratio = self.fume_extractor_radius_ratio.clamp(1.18, 1.95);
        self
    }
}

/// Complete config-driven tank blueprint (Sprocket-style):
/// drives physics, 3D geometry (hull, wheels, tracks, turret, gun, shell), and engine audio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TankBlueprint {
    pub name: String,

    // Hull dimensions & mass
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

    // Engine & mobility
    pub engine_power_hp: f32,
    /// Engine cylinder count (4, 6, 8, 10, 12, 16) — drives the bassy engine firing cadence & tone.
    #[serde(default = "default_engine_cylinders")]
    pub engine_cylinders: u8,
    pub max_speed_kmh: f32,
    pub max_reverse_kmh: f32,

    // Turret & gun core dimensions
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

    // Parametric 3D shape configs (100% data-driven)
    #[serde(default)]
    pub hull_shape: HullShapeConfig,
    #[serde(default)]
    pub running_gear: RunningGearConfig,
    #[serde(default)]
    pub tracks: TrackConfig,
    #[serde(default)]
    pub turret_shape: TurretShapeConfig,
    #[serde(default)]
    pub gun_shape: GunShapeConfig,

    /// Loaded main gun shell design.
    #[serde(default)]
    pub shell: ShellBlueprint,
}

fn default_engine_cylinders() -> u8 {
    12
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
            hull_height: 1.12,
            mass_tons: 46.0,

            wheels_per_side: 6,
            wheel_radius: 0.34,
            suspension_travel: 0.48,
            suspension_freq_hz: 1.55,
            damping_ratio: 0.62,
            track_width: 0.58,

            engine_power_hp: 1250.0,
            engine_cylinders: 12,
            max_speed_kmh: 65.0,
            max_reverse_kmh: 24.0,

            turret_length: 3.3,
            turret_width: 2.55,
            turret_height: 0.70,
            turret_offset_z: -0.20,
            turret_traverse_deg_s: 38.0,

            gun_caliber_mm: 125.0,
            barrel_length: 5.4,
            reload_time_s: 3.5,
            elevation_min_deg: -7.0,
            elevation_max_deg: 18.0,

            hull_shape: HullShapeConfig::default(),
            running_gear: RunningGearConfig::default(),
            tracks: TrackConfig::default(),
            turret_shape: TurretShapeConfig::default(),
            gun_shape: GunShapeConfig::default(),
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
            hull_height: 1.02,
            mass_tons: 24.0,

            wheels_per_side: 5,
            wheel_radius: 0.32,
            suspension_travel: 0.50,
            suspension_freq_hz: 1.75,
            damping_ratio: 0.58,
            track_width: 0.48,

            engine_power_hp: 750.0,
            engine_cylinders: 8,
            max_speed_kmh: 78.0,
            max_reverse_kmh: 35.0,

            turret_length: 2.55,
            turret_width: 2.05,
            turret_height: 0.62,
            turret_offset_z: -0.08,
            turret_traverse_deg_s: 48.0,

            gun_caliber_mm: 105.0,
            barrel_length: 4.7,
            reload_time_s: 2.8,
            elevation_min_deg: -10.0,
            elevation_max_deg: 22.0,

            hull_shape: HullShapeConfig {
                front_upper_slope: 0.32,
                front_lower_tuck: 0.16,
                front_nose_height: 0.04,
                rear_slope_tuck: 0.06,
                rear_top_drop: 0.08,
                belly_width_ratio: 0.76,
                side_skirts_enabled: false,
                side_skirt_height: 0.34,
                side_skirt_panels: 5,
            },
            running_gear: RunningGearConfig {
                wheel_span_ratio: 0.70,
                sprocket_radius_ratio: 0.88,
                idler_radius_ratio: 0.82,
                sprocket_height_offset: 0.22,
                idler_height_offset: 0.24,
                sprocket_teeth: 10,
                return_rollers: 2,
                wheel_bolts: 5,
                tire_thickness_ratio: 0.22,
            },
            tracks: TrackConfig {
                links_per_side: 48,
                shoe_thickness: 0.048,
                guide_horn_height: 0.055,
                top_sag: 0.025,
            },
            turret_shape: TurretShapeConfig {
                front_width_ratio: 0.52,
                rear_width_ratio: 0.72,
                cheek_z_ratio: -0.10,
                roof_taper: 0.82,
                mantlet_width_ratio: 0.36,
                mantlet_height_ratio: 0.60,
                mantlet_depth: 0.28,
                cupola_enabled: true,
                cupola_radius: 0.26,
                cupola_height: 0.14,
                cupola_offset_x: 0.20,
                cupola_offset_z: 0.10,
            },
            gun_shape: GunShapeConfig {
                barrel_taper: 0.80,
                breech_collar_ratio: 0.12,
                fume_extractor_enabled: true,
                fume_extractor_pos: 0.52,
                fume_extractor_radius_ratio: 1.44,
                muzzle_brake_enabled: true,
            },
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
            hull_height: 1.28,
            mass_tons: 68.0,

            wheels_per_side: 7,
            wheel_radius: 0.36,
            suspension_travel: 0.45,
            suspension_freq_hz: 1.40,
            damping_ratio: 0.68,
            track_width: 0.68,

            engine_power_hp: 1500.0,
            engine_cylinders: 16,
            max_speed_kmh: 52.0,
            max_reverse_kmh: 18.0,

            turret_length: 3.7,
            turret_width: 2.9,
            turret_height: 0.84,
            turret_offset_z: -0.32,
            turret_traverse_deg_s: 26.0,

            gun_caliber_mm: 130.0,
            barrel_length: 6.2,
            reload_time_s: 4.8,
            elevation_min_deg: -6.0,
            elevation_max_deg: 16.0,

            hull_shape: HullShapeConfig {
                front_upper_slope: 0.22,
                front_lower_tuck: 0.12,
                front_nose_height: -0.08,
                rear_slope_tuck: 0.10,
                rear_top_drop: 0.16,
                belly_width_ratio: 0.68,
                side_skirts_enabled: true,
                side_skirt_height: 0.48,
                side_skirt_panels: 7,
            },
            running_gear: RunningGearConfig {
                wheel_span_ratio: 0.74,
                sprocket_radius_ratio: 0.94,
                idler_radius_ratio: 0.88,
                sprocket_height_offset: 0.26,
                idler_height_offset: 0.26,
                sprocket_teeth: 14,
                return_rollers: 4,
                wheel_bolts: 8,
                tire_thickness_ratio: 0.18,
            },
            tracks: TrackConfig {
                links_per_side: 64,
                shoe_thickness: 0.065,
                guide_horn_height: 0.075,
                top_sag: 0.018,
            },
            turret_shape: TurretShapeConfig {
                front_width_ratio: 0.66,
                rear_width_ratio: 0.84,
                cheek_z_ratio: -0.18,
                roof_taper: 0.90,
                mantlet_width_ratio: 0.44,
                mantlet_height_ratio: 0.68,
                mantlet_depth: 0.42,
                cupola_enabled: true,
                cupola_radius: 0.34,
                cupola_height: 0.18,
                cupola_offset_x: 0.24,
                cupola_offset_z: 0.12,
            },
            gun_shape: GunShapeConfig {
                barrel_taper: 0.74,
                breech_collar_ratio: 0.18,
                fume_extractor_enabled: true,
                fume_extractor_pos: 0.44,
                fume_extractor_radius_ratio: 1.58,
                muzzle_brake_enabled: true,
            },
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
        self.engine_cylinders = match self.engine_cylinders {
            0..=5 => 4,
            6..=7 => 6,
            8..=9 => 8,
            10..=11 => 10,
            12..=14 => 12,
            _ => 16,
        };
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

        self.hull_shape = self.hull_shape.sanitized();
        self.running_gear = self.running_gear.sanitized();
        self.tracks = self.tracks.sanitized();
        self.turret_shape = self.turret_shape.sanitized();
        self.gun_shape = self.gun_shape.sanitized();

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
        let span = (self.hull_length * self.running_gear.wheel_span_ratio).max(2.0);
        let n = self.wheels_per_side.max(2);
        (0..n)
            .map(|i| {
                let t = i as f32 / (n - 1) as f32;
                -span * 0.5 + t * span
            })
            .collect()
    }
}
