use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CamoPattern {
    OliveDrab,
    NatoWoodland,
    DesertSand,
    WinterWhite,
    RussianGreen,
}

impl CamoPattern {
    pub const ALL: [CamoPattern; 5] = [
        CamoPattern::OliveDrab,
        CamoPattern::NatoWoodland,
        CamoPattern::DesertSand,
        CamoPattern::WinterWhite,
        CamoPattern::RussianGreen,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            CamoPattern::OliveDrab => "Olive Drab (Standard)",
            CamoPattern::NatoWoodland => "NATO 3-Tone Woodland",
            CamoPattern::DesertSand => "Desert Tan (CARC)",
            CamoPattern::WinterWhite => "Winter Whitewash",
            CamoPattern::RussianGreen => "4BO / Protective Green",
        }
    }
}

/// Complete PBR texture set: sRGB albedo + linear tangent-space normal + linear metallic/roughness.
#[derive(Clone)]
pub struct PbrTextureSet {
    pub albedo: Handle<Image>,
    pub normal: Handle<Image>,
    pub metallic_roughness: Handle<Image>,
}

/// Generate a high-detail 512x512 rolled-steel painted armor PBR set with:
/// - Multi-octave organic CARC matte camo paint
/// - Rolled-steel surface micro-pitting & cast texture normal map
/// - Welded plate seams, rivet/bolt lines, edge-wear chipping to bare steel
/// - Vertical rain/oil grime streaks & subtle dust accumulation
pub fn generate_armor_pbr(images: &mut Assets<Image>, camo: CamoPattern) -> PbrTextureSet {
    let size = 512_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            // Multi-octave tileable fBm for realistic soft-edged camo shapes
            let c1 = fbm_tile(fx, fy, 3.0, 4, 11);
            let c2 = fbm_tile(fx + 0.37, fy + 0.61, 4.0, 4, 29);
            let grime = fbm_tile(fx * 2.0, fy * 0.5, 6.0, 3, 53); // vertical streaks
            let wear_noise = fbm_tile(fx, fy, 12.0, 3, 89);
            let steel_pit = fbm_tile(fx, fy, 32.0, 3, 131);
            let micro = (hash2d(x, y, 7) - 0.5) * 0.08;

            // Subtle armor plate panel joints (every 256px) with raised weld beads
            let dx_seam = (x % 256).min(256 - (x % 256)) as f32;
            let dy_seam = (y % 256).min(256 - (y % 256)) as f32;
            let seam_dist = dx_seam.min(dy_seam);
            let weld_bead = if seam_dist < 2.0 {
                -0.18 // recessed joint groove
            } else if seam_dist < 5.0 {
                0.14 * ((x.wrapping_add(y) % 6) as f32 / 5.0) // rippled weld bead
            } else {
                0.0
            };

            // Occasional recessed bolt heads near plate edges (at offset 14px from seam)
            let mut bolt_h = 0.0_f32;
            let bx = x % 64;
            let by = y % 64;
            if (dx_seam > 10.0 && dx_seam < 18.0) || (dy_seam > 10.0 && dy_seam < 18.0) {
                let d_bolt = ((bx as f32 - 32.0).hypot(by as f32 - 32.0)) / 4.5;
                if d_bolt < 1.0 {
                    bolt_h = (1.0 - d_bolt * d_bolt) * 0.32;
                }
            }

            // Edge chipping along weld seams + sparse scratches
            let chip_mask = ((seam_dist < 8.0 && wear_noise > 0.63) || wear_noise > 0.83) as u8;
            let is_chipped = chip_mask > 0;

            let base: [f32; 3] = match camo {
                CamoPattern::OliveDrab => {
                    let tone = 0.90 + c1 * 0.20;
                    [62.0 * tone, 72.0 * tone, 50.0 * tone]
                }
                CamoPattern::RussianGreen => {
                    let tone = 0.88 + c1 * 0.22;
                    [48.0 * tone, 64.0 * tone, 44.0 * tone]
                }
                CamoPattern::DesertSand => {
                    if c1 > 0.54 {
                        [158.0, 140.0, 108.0]
                    } else {
                        [176.0, 158.0, 124.0]
                    }
                }
                CamoPattern::WinterWhite => {
                    // Worn chalky winter whitewash over olive drab base
                    let mask = c1 * 0.7 + wear_noise * 0.3;
                    if mask < 0.36 {
                        [58.0, 68.0, 50.0] // exposed olive paint
                    } else if mask < 0.48 {
                        [142.0, 148.0, 138.0] // thin whitewash transition
                    } else {
                        [204.0, 208.0, 206.0] // chalky white
                    }
                }
                CamoPattern::NatoWoodland => {
                    // Authentic CARC NATO 3-color: Bronze Green, Leather Brown, Tar Black
                    if c1 > 0.59 {
                        [34.0, 36.0, 34.0] // CARC black
                    } else if c2 > 0.53 {
                        [88.0, 66.0, 48.0] // CARC earth brown
                    } else {
                        [56.0, 72.0, 48.0] // CARC bronze green
                    }
                }
            };

            let mut r = base[0];
            let mut g = base[1];
            let mut b = base[2];

            // Subtle dark grime streaks & seam ambient occlusion
            let streak_darken = (grime - 0.5).clamp(0.0, 0.5) * 34.0;
            let seam_ao = if seam_dist < 4.0 { 22.0 } else { 0.0 };
            r -= streak_darken + seam_ao;
            g -= streak_darken + seam_ao;
            b -= streak_darken * 0.85 + seam_ao;

            // Bare rolled steel exposed where paint is chipped
            let (roughness, metallic): (f32, f32) = if is_chipped {
                r = 108.0 + steel_pit * 28.0;
                g = 112.0 + steel_pit * 28.0;
                b = 116.0 + steel_pit * 28.0;
                (0.34, 0.86)
            } else {
                // Matte CARC military paint: low metallic, high roughness with subtle variation
                let rgh = (0.74 + (steel_pit - 0.5) * 0.16 - (grime - 0.5).max(0.0) * 0.12)
                    .clamp(0.55, 0.92);
                (rgh, 0.14)
            };

            let grain_rgb = (steel_pit - 0.5) * 14.0 + micro * 40.0;
            albedo.extend_from_slice(&[
                (r + grain_rgb).clamp(0.0, 255.0) as u8,
                (g + grain_rgb).clamp(0.0, 255.0) as u8,
                (b + grain_rgb).clamp(0.0, 255.0) as u8,
                255,
            ]);

            // glTF metallicRoughnessTexture: G = roughness, B = metallic
            mr.extend_from_slice(&[
                255,
                (roughness * 255.0).clamp(0.0, 255.0) as u8,
                (metallic * 255.0).clamp(0.0, 255.0) as u8,
                255,
            ]);

            height[idx] = (0.5 + (steel_pit - 0.5) * 0.22 + weld_bead + bolt_h + micro)
                .clamp(0.0, 1.0);
        }
    }

    let normal = build_normal_map_from_height(&height, size, 2.2);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate a realistic gun-metal / dark parkerized steel PBR texture for barrels, MG, and hardware.
pub fn generate_gunmetal_pbr(images: &mut Assets<Image>) -> PbrTextureSet {
    let size = 256_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            // Brushed/machined lathe lines along one axis + subtle oil mottling
            let brush = fbm_tile(fx * 2.0, fy * 16.0, 8.0, 3, 211);
            let oil = fbm_tile(fx, fy, 4.0, 3, 223);
            let v = 42.0 + brush * 18.0 + oil * 10.0;
            albedo.extend_from_slice(&[
                (v * 0.96).clamp(0.0, 255.0) as u8,
                (v * 1.00).clamp(0.0, 255.0) as u8,
                (v * 1.04).clamp(0.0, 255.0) as u8,
                255,
            ]);
            let rgh = (0.38 + (1.0 - oil) * 0.16).clamp(0.25, 0.60);
            let met = 0.78_f32;
            mr.extend_from_slice(&[255, (rgh * 255.0) as u8, (met * 255.0) as u8, 255]);
            height[idx] = (0.5 + (brush - 0.5) * 0.18).clamp(0.0, 1.0);
        }
    }

    let normal = build_normal_map_from_height(&height, size, 1.4);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate a detailed track shoe PBR texture: matte black rubber pads, worn bright steel grousers,
/// and dried mud packed into crevices.
pub fn generate_track_pbr(images: &mut Assets<Image>) -> PbrTextureSet {
    let size = 256_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            let dirt = fbm_tile(fx, fy, 8.0, 3, 307);
            let micro = (hash2d(x, y, 311) - 0.5) * 14.0;

            // Dual rubber pad islands on each track shoe + steel edge grousers
            let pad_x = (fx * 2.0).fract();
            let pad_y = (fy * 4.0).fract();
            let on_pad = pad_x > 0.14 && pad_x < 0.86 && pad_y > 0.18 && pad_y < 0.82;
            let on_grouser = pad_y < 0.12 || pad_y > 0.88;

            let (r, g, b, rgh, met, h): (f32, f32, f32, f32, f32, f32) = if on_pad {
                // Vulcanized dark rubber pad with subtle dust
                let dust = (dirt - 0.55).max(0.0) * 65.0;
                (
                    30.0 + dust + micro * 0.4,
                    29.0 + dust * 0.92 + micro * 0.4,
                    28.0 + dust * 0.78 + micro * 0.4,
                    0.88,
                    0.06,
                    0.85,
                )
            } else if on_grouser {
                // Polished/worn steel track cleat
                let s = 92.0 + dirt * 24.0 + micro;
                (s, s * 0.98, s * 0.95, 0.36, 0.82, 0.72)
            } else {
                // Recessed steel & packed dried mud
                let mud = dirt * 42.0;
                (
                    52.0 + mud + micro * 0.5,
                    46.0 + mud * 0.85 + micro * 0.5,
                    38.0 + mud * 0.65 + micro * 0.5,
                    0.82,
                    0.35,
                    0.22,
                )
            };

            albedo.extend_from_slice(&[
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                255,
            ]);
            mr.extend_from_slice(&[
                255,
                (rgh * 255.0).clamp(0.0, 255.0) as u8,
                (met * 255.0).clamp(0.0, 255.0) as u8,
                255,
            ]);
            height[idx] = h;
        }
    }

    let normal = build_normal_map_from_height(&height, size, 3.2);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate an engine-deck radiator louver/grille PBR texture.
#[allow(dead_code)]
pub fn generate_grille_pbr(images: &mut Assets<Image>) -> PbrTextureSet {
    let size = 256_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) as usize;
            let slat = y % 16;
            let bar = x % 64;
            let is_slot = slat < 9 && bar > 4;
            let (v, rgh, met, h) = if is_slot {
                (14.0, 0.95, 0.20, 0.08) // deep dark radiator interior
            } else {
                let dirt = (hash2d(x, y, 401) - 0.5) * 14.0;
                (52.0 + dirt, 0.58, 0.65, 0.85) // painted steel louver slat
            };
            albedo.extend_from_slice(&[
                (v * 0.95).clamp(0.0, 255.0) as u8,
                v.clamp(0.0, 255.0) as u8,
                (v * 0.92).clamp(0.0, 255.0) as u8,
                255,
            ]);
            mr.extend_from_slice(&[255, (rgh * 255.0) as u8, (met * 255.0) as u8, 255]);
            height[idx] = h;
        }
    }

    let normal = build_normal_map_from_height(&height, size, 4.0);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate a 512x512 realistic steppe proving-ground terrain PBR set (soil, dry grass patches,
/// gravel pebbles, subtle tank-rut undulations — zero artificial grid lines!).
pub fn generate_ground_pbr(images: &mut Assets<Image>) -> PbrTextureSet {
    let size = 512_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            let macro_soil = fbm_tile(fx, fy, 4.0, 4, 41);
            let grass_patch = fbm_tile(fx + 0.21, fy + 0.73, 6.0, 4, 67);
            let gravel = fbm_tile(fx, fy, 28.0, 3, 97);
            let pebble = hash2d(x / 2, y / 2, 17);
            let micro = (hash2d(x, y, 19) - 0.5) * 14.0;

            // Rich natural proving-ground earth (warm clay/dirt + muted olive steppe grass)
            let dirt_r = 104.0 + macro_soil * 28.0;
            let dirt_g = 94.0 + macro_soil * 22.0;
            let dirt_b = 70.0 + macro_soil * 16.0;

            let grass_r = 78.0 + gravel * 16.0;
            let grass_g = 90.0 + gravel * 20.0;
            let grass_b = 58.0 + gravel * 10.0;

            let grass_t = ((grass_patch - 0.42) * 3.0).clamp(0.0, 1.0);
            let mut r = dirt_r + (grass_r - dirt_r) * grass_t;
            let mut g = dirt_g + (grass_g - dirt_g) * grass_t;
            let mut b = dirt_b + (grass_b - dirt_b) * grass_t;

            // Occasional small pale stones/pebbles
            let mut h = 0.45 + macro_soil * 0.25 + (gravel - 0.5) * 0.22;
            if pebble > 0.965 {
                r += 26.0;
                g += 24.0;
                b += 20.0;
                h += 0.22;
            }

            albedo.extend_from_slice(&[
                (r + micro).clamp(0.0, 255.0) as u8,
                (g + micro).clamp(0.0, 255.0) as u8,
                (b + micro).clamp(0.0, 255.0) as u8,
                255,
            ]);
            let rgh = (0.90 + (1.0 - macro_soil) * 0.08).clamp(0.82, 0.99);
            mr.extend_from_slice(&[255, (rgh * 255.0) as u8, 0, 255]);
            height[idx] = h.clamp(0.0, 1.0);
        }
    }

    let normal = build_normal_map_from_height(&height, size, 2.8);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate weathered dark-grey poured concrete with expansion seams, aggregate, and tire/track marks.
pub fn generate_concrete_pbr(images: &mut Assets<Image>) -> PbrTextureSet {
    let size = 512_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            let stain = fbm_tile(fx, fy, 4.0, 4, 73);
            let agg = fbm_tile(fx, fy, 24.0, 3, 79);
            let speck = (hash2d(x, y, 83) - 0.5) * 16.0;

            // Expansion joint seams every 256px
            let seam_x = (x % 256).min(256 - (x % 256)) as f32;
            let seam_y = (y % 256).min(256 - (y % 256)) as f32;
            let seam = seam_x.min(seam_y);
            let seam_dark = if seam < 2.5 { -36.0 } else { 0.0 };
            let seam_h = if seam < 2.5 { -0.35 } else { 0.0 };

            // Darker realistic concrete (no blinding white glare!)
            let base = 104.0 + (stain - 0.5) * 30.0 + (agg - 0.5) * 16.0 + speck + seam_dark;
            albedo.extend_from_slice(&[
                (base * 1.01).clamp(0.0, 255.0) as u8,
                (base * 0.99).clamp(0.0, 255.0) as u8,
                (base * 0.94).clamp(0.0, 255.0) as u8,
                255,
            ]);
            let rgh = (0.84 + (agg - 0.5) * 0.14).clamp(0.70, 0.98);
            mr.extend_from_slice(&[255, (rgh * 255.0) as u8, 8, 255]);
            height[idx] = (0.5 + (agg - 0.5) * 0.25 + seam_h).clamp(0.0, 1.0);
        }
    }

    let normal = build_normal_map_from_height(&height, size, 2.4);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Generate a weathered armor target plate PBR texture with painted range bullseye & mill-scale steel.
pub fn generate_target_pbr(
    images: &mut Assets<Image>,
    tint: [f32; 3],
    has_era_bricks: bool,
) -> PbrTextureSet {
    let size = 256_u32;
    let n = (size * size) as usize;
    let mut albedo = Vec::with_capacity(n * 4);
    let mut mr = Vec::with_capacity(n * 4);
    let mut height = vec![0.5_f32; n];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;
            let idx = (y * size + x) as usize;

            let rust = fbm_tile(fx, fy, 6.0, 3, 503);
            let micro = (hash2d(x, y, 509) - 0.5) * 14.0;

            let mut r = tint[0] + (rust - 0.5) * 28.0 + micro;
            let mut g = tint[1] + (rust - 0.5) * 22.0 + micro;
            let mut b = tint[2] + (rust - 0.5) * 18.0 + micro;
            let mut h = 0.5 + (rust - 0.5) * 0.15;
            let mut rgh = 0.52 + rust * 0.25;
            let mut met = 0.62;

            // Painted white bullseye ring & crosshair in the center of the target plate
            let dist = (fx - 0.5).hypot(fy - 0.5);
            let on_ring = (dist - 0.22).abs() < 0.022 || (dist - 0.09).abs() < 0.018;
            let on_cross = ((fx - 0.5).abs() < 0.008 && (fy - 0.5).abs() < 0.34)
                || ((fy - 0.5).abs() < 0.008 && (fx - 0.5).abs() < 0.34);
            if on_ring || on_cross {
                r = 212.0 + micro * 0.5;
                g = 210.0 + micro * 0.5;
                b = 200.0 + micro * 0.5;
                rgh = 0.80;
                met = 0.10;
            }

            // Optional ERA brick grid relief
            if has_era_bricks {
                let bx = x % 42;
                let by = y % 28;
                if bx < 3 || by < 3 {
                    r *= 0.45;
                    g *= 0.45;
                    b *= 0.45;
                    h = 0.12;
                } else {
                    h += 0.25;
                }
            }

            albedo.extend_from_slice(&[
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                255,
            ]);
            mr.extend_from_slice(&[
                255,
                (rgh.clamp(0.0, 1.0) * 255.0) as u8,
                (met * 255.0) as u8,
                255,
            ]);
            height[idx] = h.clamp(0.0, 1.0);
        }
    }

    let normal = build_normal_map_from_height(&height, size, 3.0);
    PbrTextureSet {
        albedo: make_repeating_image(images, size, size, albedo, true),
        normal: make_repeating_image(images, size, size, normal, false),
        metallic_roughness: make_repeating_image(images, size, size, mr, false),
    }
}

/// Convert a tileable scalar heightfield [0, 1] into an RGBA8 tangent-space normal map.
fn build_normal_map_from_height(height: &[f32], size: u32, strength: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let s = size as i32;
    let sample = |x: i32, y: i32| -> f32 {
        let wx = x.rem_euclid(s) as u32;
        let wy = y.rem_euclid(s) as u32;
        height[(wy * size + wx) as usize]
    };

    for y in 0..s {
        for x in 0..s {
            let hl = sample(x - 1, y);
            let hr = sample(x + 1, y);
            let hu = sample(x, y - 1);
            let hd = sample(x, y + 1);

            let dx = (hl - hr) * strength;
            let dy = (hu - hd) * strength;
            let dz = 1.0_f32;
            let inv_len = 1.0 / (dx * dx + dy * dy + dz * dz).sqrt();
            let nx = (dx * inv_len * 0.5 + 0.5).clamp(0.0, 1.0);
            let ny = (dy * inv_len * 0.5 + 0.5).clamp(0.0, 1.0);
            let nz = (dz * inv_len * 0.5 + 0.5).clamp(0.0, 1.0);

            out.extend_from_slice(&[
                (nx * 255.0) as u8,
                (ny * 255.0) as u8,
                (nz * 255.0) as u8,
                255,
            ]);
        }
    }
    out
}

fn make_repeating_image(
    images: &mut Assets<Image>,
    width: u32,
    height: u32,
    data: Vec<u8>,
    srgb: bool,
) -> Handle<Image> {
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut img = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    images.add(img)
}

fn hash2d(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x.wrapping_mul(374761393)
        ^ y.wrapping_mul(668265263)
        ^ seed.wrapping_mul(2147483647);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn value_noise_tile(u: f32, v: f32, period: u32, seed: u32) -> f32 {
    let p = period.max(1) as i32;
    let x = u * period as f32;
    let y = v * period as f32;
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - x.floor();
    let yf = y - y.floor();
    // Quintic smoothstep for zero grid artifacts
    let su = xf * xf * xf * (xf * (xf * 6.0 - 15.0) + 10.0);
    let sv = yf * yf * yf * (yf * (yf * 6.0 - 15.0) + 10.0);

    let x0 = xi.rem_euclid(p) as u32;
    let x1 = (xi + 1).rem_euclid(p) as u32;
    let y0 = yi.rem_euclid(p) as u32;
    let y1 = (yi + 1).rem_euclid(p) as u32;

    let c00 = hash2d(x0, y0, seed);
    let c10 = hash2d(x1, y0, seed);
    let c01 = hash2d(x0, y1, seed);
    let c11 = hash2d(x1, y1, seed);

    let a = c00 + (c10 - c00) * su;
    let b = c01 + (c11 - c01) * su;
    a + (b - a) * sv
}

fn fbm_tile(u: f32, v: f32, base_freq: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut freq = base_freq.round().max(1.0) as u32;
    for oct in 0..octaves {
        sum += value_noise_tile(u, v, freq, seed.wrapping_add(oct * 97)) * amp;
        norm += amp;
        amp *= 0.5;
        freq = (freq * 2).min(512);
    }
    sum / norm.max(0.001)
}
