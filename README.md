# Tank Simulator

A modular modern tank design & physics simulator written in Rust (`tank-core` + `Bevy` + `bevy_egui`).

## Workspace Layout

- `crates/tank-core`: Deterministic physics & ballistics core (`rapier3d` at 120 Hz fixed step) with zero rendering dependencies:
  - Per-road-wheel raycast suspension with mass-scaled spring/damper solver and bump stops
  - Differential tracked drivetrain with neutral pivot turning and lateral/longitudinal grip limits
  - Turret traverse, gun elevation, ballistic projectile flight with drag, continuous hit detection, and hydraulic recoil impulse rocking the hull
  - Shared `ProvingGround` obstacle layout used identically by physics and rendering
- `crates/tank-app`: 3D proving ground, interactive Tank Builder UI (`bevy_egui`), telemetry HUD, orbital camera, and impact markers.

## Running

```bash
cargo test -p tank-core
cargo run --release -p tank-app
```

## Controls

- `W` / `S`: Forward / Reverse
- `A` / `D`: Steer (neutral pivot turn when stationary)
- `Shift` or `B`: Brake
- `Q` / `E` or `Left` / `Right`: Turret traverse
- `R` / `F` or `Up` / `Down`: Gun elevation
- `Space` or `Left Click`: Fire main gun
- `Right Click + Drag` / `Mouse Wheel`: Orbit & zoom camera
- `Backspace`: Reset tank to spawn
