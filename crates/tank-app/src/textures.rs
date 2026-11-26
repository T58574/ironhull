use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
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

/// Generate a procedural painted-armor PBR texture with rolled-steel grain and optional camo patches.
pub fn generate_armor_texture(images: &mut Assets<Image>, camo: CamoPattern) -> Handle<Image> {
    let size = 256_u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;

            // Low-frequency organic blob field for camo patterns
            let b1 = smooth_blob(fx * 3.0, fy * 3.0, 11);
            let b2 = smooth_blob(fx * 4.0 + 1.7, fy * 4.0 + 0.9, 29);
            // High-frequency rolled steel surface micro-grain + subtle panel seams
            let grain = (hash2d(x, y, 7) - 0.5) * 14.0;
            let seam = if x % 64 == 0 || y % 64 == 0 { -10.0 } else { 0.0 };

            let base: [f32; 3] = match camo {
                CamoPattern::OliveDrab => [74.0, 86.0, 62.0],
                CamoPattern::RussianGreen => [58.0, 74.0, 52.0],
                CamoPattern::DesertSand => {
                    if b1 > 0.58 {
                        [168.0, 150.0, 118.0]
                    } else {
                        [184.0, 166.0, 132.0]
                    }
                }
                CamoPattern::WinterWhite => {
                    if b1 > 0.62 {
                        [172.0, 178.0, 174.0]
                    } else {
                        [210.0, 214.0, 212.0]
                    }
                }
                CamoPattern::NatoWoodland => {
                    if b1 > 0.60 {
                        [40.0, 42.0, 38.0] // Charcoal black patch
                    } else if b2 > 0.54 {
                        [98.0, 74.0, 52.0] // Earth brown patch
                    } else {
                        [68.0, 84.0, 58.0] // NATO green
                    }
                }
            };

            let r = (base[0] + grain + seam).clamp(0.0, 255.0) as u8;
            let g = (base[1] + grain + seam).clamp(0.0, 255.0) as u8;
            let b = (base[2] + grain + seam).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }

    make_repeating_image(images, size, size, data)
}

/// Generate a procedural dirt/sand/grass proving-ground terrain texture.
pub fn generate_ground_texture(images: &mut Assets<Image>) -> Handle<Image> {
    let size = 256_u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / size as f32;
            let fy = y as f32 / size as f32;

            let patch = smooth_blob(fx * 5.0, fy * 5.0, 41);
            let micro = (hash2d(x, y, 17) - 0.5) * 18.0;
            let grid_line = if x < 2 || y < 2 { -14.0 } else { 0.0 };

            // Blend between dry sandy dirt and muted steppe grass
            let r = (96.0 + patch * 22.0 + micro + grid_line).clamp(0.0, 255.0) as u8;
            let g = (98.0 + patch * 16.0 + micro + grid_line).clamp(0.0, 255.0) as u8;
            let b = (78.0 + patch * 10.0 + micro + grid_line).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }

    make_repeating_image(images, size, size, data)
}

/// Generate a procedural concrete texture for ramps and test obstacles.
pub fn generate_concrete_texture(images: &mut Assets<Image>) -> Handle<Image> {
    let size = 128_u32;
    let mut data = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            let speck = (hash2d(x, y, 73) - 0.5) * 20.0;
            let streak = smooth_blob(x as f32 / 32.0, y as f32 / 32.0, 5) * 14.0;
            let v = (138.0 + speck + streak).clamp(0.0, 255.0) as u8;
            data.extend_from_slice(&[v, v, (v as f32 * 0.97) as u8, 255]);
        }
    }

    make_repeating_image(images, size, size, data)
}

fn make_repeating_image(
    images: &mut Assets<Image>,
    width: u32,
    height: u32,
    data: Vec<u8>,
) -> Handle<Image> {
    let mut img = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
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

fn smooth_blob(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);

    let c00 = hash2d(xi.rem_euclid(64) as u32, yi.rem_euclid(64) as u32, seed);
    let c10 = hash2d((xi + 1).rem_euclid(64) as u32, yi.rem_euclid(64) as u32, seed);
    let c01 = hash2d(xi.rem_euclid(64) as u32, (yi + 1).rem_euclid(64) as u32, seed);
    let c11 = hash2d((xi + 1).rem_euclid(64) as u32, (yi + 1).rem_euclid(64) as u32, seed);

    let a = c00 + (c10 - c00) * u;
    let b = c01 + (c11 - c01) * u;
    a + (b - a) * v
}
