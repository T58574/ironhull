# Tank Simulator

A modular modern tank design & physics simulator written in Rust (`tank-core` + `Bevy` + `bevy_egui`).

## Workspace Layout

- `crates/tank-core`: Deterministic physics, drivetrain & ballistics core (`rapier3d` at 120 Hz fixed step) with zero rendering dependencies:
  - Per-road-wheel raycast suspension with mass-scaled spring/damper solver and bump stops
  - Multi-speed automatic gearbox (`F1..F6 / N / R1..R2`), RPM curve, and differential tracked steering with neutral pivot turning
  - Stabilized two-axis turret & gun aim tracking (War Thunder style) + laser rangefinder
  - Shell Designer & terminal ballistics: Lanz-Odermatt APFSDS penetration, HEAT-FS shaped-charge jet, HE-FRAG, obliquity LOS armor, Composite/ERA effectiveness, ricochets, and post-penetration spalling cones
  - JSON blueprint save/load (`blueprints/*.json`)
- `crates/tank-app`: 3D proving ground with animated track belts, gunner sniper sight (`V`/`Tab`), interactive Tank & Shell Builder UI (`bevy_egui`), telemetry & shot report HUD.

## Running

```bash
cargo test -p tank-core
cargo run --release -p tank-app
```

## Controls

- `Click 3D View`: Lock mouse for War Thunder aiming (`Esc` or `Alt` to release cursor for UI)
- `W` / `S`: Forward / Reverse
- `A` / `D`: Steer (neutral pivot turn when stationary)
- `B`: Brake
- `Mouse Move`: Aim camera & stabilized turret (`C` to hold free look)
- `Left Shift` or `V`: Toggle Gunner Optical Ring Sight
- `Right Click` / `Mouse Wheel`: Optical Zoom
- `Left Click` or `Space`: Fire main gun
- `Arrow Keys`: Manual turret & gun override
- `Backspace`: Reset tank to spawn
