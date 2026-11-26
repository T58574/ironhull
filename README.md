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

- `W` / `S`: Forward / Reverse
- `A` / `D`: Steer (neutral pivot turn when stationary)
- `Shift` or `B`: Brake
- `Right Click + Drag` / `Mouse Wheel`: Aim camera / Zoom (`C` for free look)
- `V` or `Tab`: Toggle Gunner Sniper Sight
- `Q` / `E` / `R` / `F` or Arrow Keys: Manual turret & gun override
- `Space` or `Left Click`: Fire main gun
- `Backspace`: Reset tank to spawn
