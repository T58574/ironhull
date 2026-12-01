pub mod ballistics;
pub mod config;
pub mod drivetrain;
pub mod sim;
pub mod terrain;

pub use ballistics::{
    ArmorMaterial, ArmorSpec, PenetrationOutcome, PenetratorMaterial, ShellBlueprint, ShellType,
    ShotReport, resolve_impact,
};
pub use config::{
    GunShapeConfig, HullShapeConfig, RunningGearConfig, TankBlueprint, TrackConfig,
    TurretShapeConfig,
};
pub use drivetrain::Drivetrain;
pub use sim::{ControlInput, ProjectileState, TankSimulation, TankTelemetry, WheelState};
pub use terrain::{ObstacleBox, ObstacleKind, ProvingGround};
