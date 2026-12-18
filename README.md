# IronHull

Modular modern main battle tank constructor, physics engine, and terminal ballistics simulator written in Rust (`rapier3d` + `Bevy` + `bevy_egui`).

## Highlights

- **Deterministic Physics Core (`crates/tank-core`)**: Headless 120 Hz `rapier3d` simulation with zero rendering dependencies.
  - Per-road-wheel raycast suspension with mass-scaled spring/damper solver and bump stops.
  - Automatic gearbox (`F1..F6 / N / R1..R2`), RPM torque curve, and differential tracked steering with neutral pivot turning.
  - Stabilized two-axis turret and gun elevation tracking with laser rangefinder.
  - Terminal ballistics: Lanz-Odermatt APFSDS penetration, HEAT-FS shaped-charge jet, HE-FRAG, obliquity line-of-sight armor, composite/ERA modifiers, ricochets, and post-penetration spall cones.
  - Config-driven tank blueprints (`blueprints/*.json`).
- **3D Proving Ground (`crates/tank-app`)**:
  - Sculpted PBR MBT model with procedural camo textures, articulated tracks, 3D shells, smoke/impact VFX, and cylinder-count synthesized engine audio.
  - Mouse-aim over-turret camera, circular optical gunner sight, live shell cutaway, X-Ray hit-cam, and interactive Tank & Shell Builder UI.

## Workspace Layout

```text
crates/
├── tank-core/   # Deterministic drivetrain, suspension, turret, and ballistics physics + tests
└── tank-app/    # Bevy 3D proving ground, procedural audio/textures, and egui constructor UI
```

## Running

Requires Rust (2024 edition).

```bash
git clone https://github.com/T58574/ironhull.git
cd ironhull

# Run headless physics and ballistics tests
cargo test -p tank-core

# Launch 3D proving ground
cargo run --release -p tank-app
```

## Controls

| Key | Action |
|---|---|
| `Click 3D View` | Lock mouse for turret aiming (`Esc` / `Alt` to release cursor) |
| `W` / `S` | Forward / Reverse |
| `A` / `D` | Steer (neutral pivot when stationary) |
| `B` | Brake |
| `Mouse Move` | Aim stabilized turret (`C` to hold free look) |
| `Left Shift` / `V` | Toggle gunner optical sight |
| `Right Click` / `Wheel` | Optical zoom |
| `Left Click` | Fire |

## License

MIT. See [LICENSE](LICENSE).
