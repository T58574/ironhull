use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellType {
    /// Armor-Piercing Fin-Stabilized Discarding Sabot (kinetic long-rod penetrator).
    Apfsds,
    /// High-Explosive Anti-Tank Fin-Stabilized (shaped-charge jet).
    HeatFs,
    /// High-Explosive (blast/overpressure & fragmentation).
    He,
}

impl ShellType {
    pub fn label(&self) -> &'static str {
        match self {
            ShellType::Apfsds => "APFSDS (Kinetic)",
            ShellType::HeatFs => "HEAT-FS (Shaped Charge)",
            ShellType::He => "HE-FRAG (High Explosive)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PenetratorMaterial {
    TungstenAlloy,
    DepletedUranium,
    HardenedSteel,
}

impl PenetratorMaterial {
    pub fn label(&self) -> &'static str {
        match self {
            PenetratorMaterial::TungstenAlloy => "Tungsten (WHA, 17.6 g/cm³)",
            PenetratorMaterial::DepletedUranium => "Depleted Uranium (DU, 19.0 g/cm³)",
            PenetratorMaterial::HardenedSteel => "Hardened Steel (7.85 g/cm³)",
        }
    }

    /// Density in kg/m³.
    pub fn density_kg_m3(&self) -> f32 {
        match self {
            PenetratorMaterial::TungstenAlloy => 17_600.0,
            PenetratorMaterial::DepletedUranium => 19_050.0,
            PenetratorMaterial::HardenedSteel => 7_850.0,
        }
    }

    /// Self-sharpening / adiabatic shear bonus for DU rods.
    pub fn performance_factor(&self) -> f32 {
        match self {
            PenetratorMaterial::TungstenAlloy => 1.00,
            PenetratorMaterial::DepletedUranium => 1.08,
            PenetratorMaterial::HardenedSteel => 0.72,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellBlueprint {
    pub name: String,
    pub shell_type: ShellType,
    pub material: PenetratorMaterial,
    /// Gun bore caliber in mm.
    pub caliber_mm: f32,
    /// Sub-caliber rod diameter in mm (used by APFSDS).
    pub rod_diameter_mm: f32,
    /// Sub-caliber rod length in mm (used by APFSDS).
    pub rod_length_mm: f32,
    /// Total projectile flight mass in kg.
    pub mass_kg: f32,
    /// Explosive filler mass in kg (TNT equivalent, used by HEAT-FS & HE).
    pub explosive_mass_kg: f32,
    /// Muzzle velocity in m/s.
    pub muzzle_velocity_ms: f32,
}

impl Default for ShellBlueprint {
    fn default() -> Self {
        Self::apfsds_125mm()
    }
}

impl ShellBlueprint {
    pub fn apfsds_125mm() -> Self {
        Self {
            name: "3BM60 APFSDS".into(),
            shell_type: ShellType::Apfsds,
            material: PenetratorMaterial::TungstenAlloy,
            caliber_mm: 125.0,
            rod_diameter_mm: 24.0,
            rod_length_mm: 640.0,
            mass_kg: 4.85,
            explosive_mass_kg: 0.0,
            muzzle_velocity_ms: 1700.0,
        }
    }

    pub fn heat_fs_125mm() -> Self {
        Self {
            name: "3BK29M HEAT-FS".into(),
            shell_type: ShellType::HeatFs,
            material: PenetratorMaterial::HardenedSteel,
            caliber_mm: 125.0,
            rod_diameter_mm: 125.0,
            rod_length_mm: 400.0,
            mass_kg: 18.4,
            explosive_mass_kg: 1.65,
            muzzle_velocity_ms: 915.0,
        }
    }

    pub fn he_125mm() -> Self {
        Self {
            name: "3OF26 HE-FRAG".into(),
            shell_type: ShellType::He,
            material: PenetratorMaterial::HardenedSteel,
            caliber_mm: 125.0,
            rod_diameter_mm: 125.0,
            rod_length_mm: 450.0,
            mass_kg: 23.0,
            explosive_mass_kg: 3.4,
            muzzle_velocity_ms: 850.0,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.caliber_mm = self.caliber_mm.clamp(30.0, 180.0);
        self.rod_diameter_mm = self.rod_diameter_mm.clamp(12.0, self.caliber_mm);
        self.rod_length_mm = self.rod_length_mm.clamp(150.0, 950.0);
        self.mass_kg = self.mass_kg.clamp(0.5, 45.0);
        self.explosive_mass_kg = self.explosive_mass_kg.clamp(0.0, 12.0);
        self.muzzle_velocity_ms = self.muzzle_velocity_ms.clamp(300.0, 2200.0);
        self
    }

    /// Approximate aerodynamic drag factor k where a_drag = -k * v^2 * dir.
    pub fn drag_factor(&self) -> f32 {
        match self.shell_type {
            ShellType::Apfsds => {
                // Slender fin-stabilized dart: very low drag (~50-70 m/s loss per km)
                let area = std::f32::consts::FRAC_PI_4 * (self.rod_diameter_mm * 0.001).powi(2);
                let cd = 0.24;
                0.5 * 1.225 * cd * area / self.mass_kg.max(0.5)
            }
            ShellType::HeatFs | ShellType::He => {
                let area = std::f32::consts::FRAC_PI_4 * (self.caliber_mm * 0.001).powi(2);
                let cd = 0.34;
                0.5 * 1.225 * cd * area / self.mass_kg.max(1.0)
            }
        }
    }

    /// Estimate RHA penetration in millimeters at given impact velocity (m/s) and obliquity angle (deg from normal).
    /// Uses a Lanz-Odermatt inspired long-rod equation for APFSDS and shaped-charge jet scaling for HEAT-FS.
    pub fn estimate_penetration_mm(&self, impact_speed_ms: f32, obliquity_deg: f32) -> f32 {
        let theta = obliquity_deg.clamp(0.0, 85.0).to_radians();
        let cos_t = theta.cos().max(0.08);

        match self.shell_type {
            ShellType::Apfsds => {
                // Simplified Lanz-Odermatt long-rod penetration against RHA (BHN ~300):
                // P / L = a * (rho_p / rho_t)^0.5 * exp(-c^2 / v^2) * (1 / cos(theta)^m)
                // Here we return flat RHA penetration (line-of-sight is handled by armor thickness / cos_t).
                let rho_p = self.material.density_kg_m3();
                let rho_t = 7_850.0_f32;
                let v_km_s = (impact_speed_ms / 1000.0).max(0.2);

                // Aspect ratio correction (L/D)
                let l_over_d = (self.rod_length_mm / self.rod_diameter_mm.max(10.0)).clamp(5.0, 35.0);
                let ld_factor = 1.0 + 0.012 * (l_over_d - 20.0);

                // Velocity efficiency term: saturates at high hypervelocity, drops sharply below 1000 m/s
                let c_ref = 1.18_f32; // km/s reference threshold for RHA
                let vel_term = (-(c_ref * c_ref) / (v_km_s * v_km_s)).exp();

                // Slight obliquity efficiency bonus for modern long rods vs simple 1/cos
                let obliq_bonus = cos_t.powf(-0.18).min(1.25);

                let pen = self.rod_length_mm
                    * 1.08
                    * (rho_p / rho_t).sqrt()
                    * vel_term
                    * ld_factor
                    * obliq_bonus
                    * self.material.performance_factor();
                pen.max(0.0)
            }
            ShellType::HeatFs => {
                // Shaped-charge jet penetration depends primarily on cone diameter (~caliber) and explosive quality,
                // independent of impact velocity.
                let base = self.caliber_mm * 4.4 + self.explosive_mass_kg * 35.0;
                base.max(0.0)
            }
            ShellType::He => {
                // High-explosive blast/overpressure penetration scales with cube root of TNT equivalent.
                (22.0 * self.explosive_mass_kg.max(0.1).cbrt() + self.caliber_mm * 0.12).max(5.0)
            }
        }
    }

    /// Estimate velocity remaining after flying `distance_m` horizontally.
    pub fn velocity_at_distance(&self, distance_m: f32) -> f32 {
        let k = self.drag_factor();
        self.muzzle_velocity_ms * (-k * distance_m).exp()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArmorMaterial {
    /// Rolled Homogeneous Armor (steel).
    RhaSteel,
    /// Multi-layer composite (steel + NERA/ceramics), stronger against HEAT-FS.
    Composite,
    /// Composite + Explosive Reactive Armor (strongest against HEAT-FS, moderate boost vs KE).
    CompositeEra,
}

impl ArmorMaterial {
    pub fn label(&self) -> &'static str {
        match self {
            ArmorMaterial::RhaSteel => "RHA Steel",
            ArmorMaterial::Composite => "Composite (NERA)",
            ArmorMaterial::CompositeEra => "Composite + ERA",
        }
    }

    /// Multiplier for kinetic (APFSDS) vs chemical (HEAT-FS) protection.
    pub fn effectiveness(&self, shell_type: ShellType) -> f32 {
        match (self, shell_type) {
            (ArmorMaterial::RhaSteel, _) => 1.0,
            (ArmorMaterial::Composite, ShellType::Apfsds) => 1.15,
            (ArmorMaterial::Composite, ShellType::HeatFs) => 1.75,
            (ArmorMaterial::Composite, ShellType::He) => 1.35,
            (ArmorMaterial::CompositeEra, ShellType::Apfsds) => 1.30,
            (ArmorMaterial::CompositeEra, ShellType::HeatFs) => 2.35,
            (ArmorMaterial::CompositeEra, ShellType::He) => 1.60,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ArmorSpec {
    pub thickness_mm: f32,
    pub material: ArmorMaterial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenetrationOutcome {
    Penetrated,
    Ricochet,
    NonPenetration,
    TerrainHit,
}

impl PenetrationOutcome {
    pub fn label(&self) -> &'static str {
        match self {
            PenetrationOutcome::Penetrated => "PENETRATION",
            PenetrationOutcome::Ricochet => "RICOCHET",
            PenetrationOutcome::NonPenetration => "NON-PENETRATION",
            PenetrationOutcome::TerrainHit => "TERRAIN HIT",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShotReport {
    pub shell_name: String,
    pub shell_type: ShellType,
    pub target_name: String,
    pub armor_label: Option<String>,
    pub impact_pos: Vec3,
    pub impact_normal: Vec3,
    pub distance_m: f32,
    pub impact_speed_ms: f32,
    pub obliquity_deg: f32,
    pub effective_armor_mm: f32,
    pub penetration_mm: f32,
    pub outcome: PenetrationOutcome,
    /// World-space spall rays generated behind penetrated armor.
    pub spall_rays: Vec<(Vec3, Vec3)>,
}

/// Resolve shell impact against an optional armor plate.
pub fn resolve_impact(
    shell: &ShellBlueprint,
    incoming_vel: Vec3,
    impact_pos: Vec3,
    normal: Vec3,
    distance_m: f32,
    target_name: String,
    armor: Option<ArmorSpec>,
) -> ShotReport {
    let speed = incoming_vel.length();
    let dir = incoming_vel.normalize_or(Vec3::NEG_Z);
    // Angle between incoming ray (-dir) and surface normal
    let cos_angle = (-dir).dot(normal).clamp(0.0, 1.0);
    let obliquity_deg = cos_angle.acos().to_degrees();

    let Some(armor_spec) = armor else {
        return ShotReport {
            shell_name: shell.name.clone(),
            shell_type: shell.shell_type,
            target_name,
            armor_label: None,
            impact_pos,
            impact_normal: normal,
            distance_m,
            impact_speed_ms: speed,
            obliquity_deg,
            effective_armor_mm: 0.0,
            penetration_mm: shell.estimate_penetration_mm(speed, obliquity_deg),
            outcome: PenetrationOutcome::TerrainHit,
            spall_rays: Vec::new(),
        };
    };

    // Ricochet thresholds (APFSDS resists ricochet up to ~78 deg, HEAT/HE ricochet earlier).
    let ricochet_angle_deg = match shell.shell_type {
        ShellType::Apfsds => 78.0,
        ShellType::HeatFs => 73.0,
        ShellType::He => 70.0,
    };

    let los_thickness = armor_spec.thickness_mm / cos_angle.max(0.12);
    let effective_armor_mm = los_thickness * armor_spec.material.effectiveness(shell.shell_type);
    let penetration_mm = shell.estimate_penetration_mm(speed, obliquity_deg);

    let (outcome, spall_rays) = if obliquity_deg >= ricochet_angle_deg {
        (PenetrationOutcome::Ricochet, Vec::new())
    } else if penetration_mm >= effective_armor_mm {
        // Generate deterministic spalling cone behind the armor plate
        let exit_origin = impact_pos + dir * 0.45;
        let up_ref = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let tangent = dir.cross(up_ref).normalize();
        let bitangent = dir.cross(tangent).normalize();

        let overmatch = (penetration_mm / effective_armor_mm.max(1.0)).clamp(1.0, 2.5);
        let ray_len = 2.2 * overmatch;
        let mut rays = Vec::with_capacity(9);
        // Main residual penetrator ray
        rays.push((exit_origin, exit_origin + dir * (ray_len * 1.45)));
        // 8 spall fragments in a cone
        for i in 0..8 {
            let angle = (i as f32 / 8.0) * std::f32::consts::TAU;
            let spread = 0.24 + (i % 2) as f32 * 0.14;
            let spall_dir = (dir + (tangent * angle.cos() + bitangent * angle.sin()) * spread)
                .normalize();
            rays.push((exit_origin, exit_origin + spall_dir * ray_len));
        }
        (PenetrationOutcome::Penetrated, rays)
    } else {
        (PenetrationOutcome::NonPenetration, Vec::new())
    };

    ShotReport {
        shell_name: shell.name.clone(),
        shell_type: shell.shell_type,
        target_name,
        armor_label: Some(format!(
            "{:.0}mm {}",
            armor_spec.thickness_mm,
            armor_spec.material.label()
        )),
        impact_pos,
        impact_normal: normal,
        distance_m,
        impact_speed_ms: speed,
        obliquity_deg,
        effective_armor_mm,
        penetration_mm,
        outcome,
        spall_rays,
    }
}
