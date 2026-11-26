use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObstacleKind {
    Ground,
    ConcreteRamp,
    Bump,
    SideSlope,
    TargetPlate,
}

#[derive(Debug, Clone)]
pub struct ObstacleBox {
    pub name: String,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub rotation: Quat,
    pub kind: ObstacleKind,
}

/// Shared proving ground layout used identically by physics and rendering.
#[derive(Debug, Clone)]
pub struct ProvingGround {
    pub obstacles: Vec<ObstacleBox>,
    pub spawn_position: Vec3,
}

impl Default for ProvingGround {
    fn default() -> Self {
        Self::standard()
    }
}

impl ProvingGround {
    pub fn standard() -> Self {
        let mut obstacles = Vec::new();

        // Main flat ground: 320m x 320m, top surface at y = 0.0
        obstacles.push(ObstacleBox {
            name: "Ground".into(),
            center: Vec3::new(0.0, -0.5, 0.0),
            half_extents: Vec3::new(160.0, 0.5, 160.0),
            rotation: Quat::IDENTITY,
            kind: ObstacleKind::Ground,
        });

        // 1) Gentle climb ramp + flat deck + descent ramp directly ahead-left (-Z, -X)
        let ramp_angle = 14.0_f32.to_radians();
        obstacles.push(ObstacleBox {
            name: "Climb Ramp".into(),
            center: Vec3::new(-14.0, 0.75, -24.0),
            half_extents: Vec3::new(4.5, 0.25, 4.2),
            rotation: Quat::from_rotation_x(ramp_angle),
            kind: ObstacleKind::ConcreteRamp,
        });
        obstacles.push(ObstacleBox {
            name: "Ramp Deck".into(),
            center: Vec3::new(-14.0, 1.50, -32.0),
            half_extents: Vec3::new(4.5, 0.25, 4.2),
            rotation: Quat::IDENTITY,
            kind: ObstacleKind::ConcreteRamp,
        });
        obstacles.push(ObstacleBox {
            name: "Descent Ramp".into(),
            center: Vec3::new(-14.0, 0.75, -40.0),
            half_extents: Vec3::new(4.5, 0.25, 4.2),
            rotation: Quat::from_rotation_x(-ramp_angle),
            kind: ObstacleKind::ConcreteRamp,
        });

        // 2) Washboard / suspension test bumps along right lane (+X, -Z)
        for i in 0..8 {
            let z = -18.0 - (i as f32) * 3.2;
            let height = if i % 2 == 0 { 0.22 } else { 0.30 };
            obstacles.push(ObstacleBox {
                name: format!("Bump {}", i + 1),
                center: Vec3::new(12.0, height * 0.35, z),
                half_extents: Vec3::new(4.5, height * 0.5, 0.55),
                rotation: Quat::IDENTITY,
                kind: ObstacleKind::Bump,
            });
        }

        // 3) Asymmetric alternating bumps (tests roll & independent suspension)
        for i in 0..6 {
            let z = -50.0 - (i as f32) * 3.6;
            let side_x = if i % 2 == 0 { 10.2 } else { 13.8 };
            obstacles.push(ObstacleBox {
                name: format!("Offset Bump {}", i + 1),
                center: Vec3::new(side_x, 0.14, z),
                half_extents: Vec3::new(1.8, 0.18, 0.65),
                rotation: Quat::IDENTITY,
                kind: ObstacleKind::Bump,
            });
        }

        // 4) Side-slope bank on the far left
        obstacles.push(ObstacleBox {
            name: "Side Slope".into(),
            center: Vec3::new(-28.0, 0.55, -28.0),
            half_extents: Vec3::new(5.0, 0.25, 14.0),
            rotation: Quat::from_rotation_z(-12.0_f32.to_radians()),
            kind: ObstacleKind::SideSlope,
        });

        // 5) Firing range targets straight ahead (-Z) at 55m, 95m, 140m
        let targets = [
            ("Target 55m", Vec3::new(0.0, 1.8, -55.0), Vec3::new(2.2, 1.8, 0.35)),
            ("Target 95m", Vec3::new(-10.0, 2.0, -95.0), Vec3::new(2.5, 2.0, 0.35)),
            ("Target 140m", Vec3::new(12.0, 2.2, -140.0), Vec3::new(3.0, 2.2, 0.4)),
        ];
        for (name, center, half_extents) in targets {
            obstacles.push(ObstacleBox {
                name: name.into(),
                center,
                half_extents,
                rotation: Quat::IDENTITY,
                kind: ObstacleKind::TargetPlate,
            });
        }

        Self {
            obstacles,
            spawn_position: Vec3::new(0.0, 1.35, 0.0),
        }
    }
}
