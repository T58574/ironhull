use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::audio::{AudioPlayer, AudioSink, AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;

#[derive(Resource)]
pub struct SoundBank {
    pub cannon_fire: Handle<AudioSource>,
    pub hit_penetration: Handle<AudioSource>,
    pub hit_ricochet: Handle<AudioSource>,
    pub engine_loop: Handle<AudioSource>,
}

#[derive(Component)]
pub struct EngineAudioMarker;

/// Build procedural WAV audio assets in memory (zero external asset files required).
pub fn create_sound_bank(audio_assets: &mut Assets<AudioSource>) -> SoundBank {
    let cannon_wav = synthesize_cannon_shot();
    let pen_wav = synthesize_penetration_hit();
    let ric_wav = synthesize_ricochet_ping();
    let engine_wav = synthesize_diesel_loop();

    SoundBank {
        cannon_fire: audio_assets.add(AudioSource {
            bytes: Arc::from(cannon_wav),
        }),
        hit_penetration: audio_assets.add(AudioSource {
            bytes: Arc::from(pen_wav),
        }),
        hit_ricochet: audio_assets.add(AudioSource {
            bytes: Arc::from(ric_wav),
        }),
        engine_loop: audio_assets.add(AudioSource {
            bytes: Arc::from(engine_wav),
        }),
    }
}

pub fn spawn_engine_loop(commands: &mut Commands, bank: &SoundBank, volume: f32) {
    commands.spawn((
        EngineAudioMarker,
        AudioPlayer::new(bank.engine_loop.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(volume.clamp(0.0, 1.0))),
    ));
}

pub fn play_one_shot(commands: &mut Commands, handle: Handle<AudioSource>, volume: f32) {
    if volume <= 0.005 {
        return;
    }
    commands.spawn((
        AudioPlayer::new(handle),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume.clamp(0.0, 1.5))),
    ));
}

pub fn update_engine_audio(
    mut sink_q: Query<&mut AudioSink, With<EngineAudioMarker>>,
    rpm: f32,
    throttle_abs: f32,
    volume_setting: f32,
) {
    if let Ok(mut sink) = sink_q.single_mut() {
        let rpm_norm = ((rpm - 750.0) / (2600.0 - 750.0)).clamp(0.0, 1.0);
        let speed = 0.72 + rpm_norm * 0.95;
        let vol = volume_setting * (0.35 + rpm_norm * 0.45 + throttle_abs * 0.20);
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }
}

fn synthesize_cannon_shot() -> Vec<u8> {
    let sample_rate = 22_050_u32;
    let duration_s = 1.65_f32;
    let total = (sample_rate as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x1234_5678;
    let mut lp = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        // Fast initial shockwave crack
        let crack_env = (-t * 36.0).exp();
        // Heavy low-frequency cannon thump (pitch drops 115 Hz -> 32 Hz)
        let bass_freq = 32.0 + 85.0 * (-t * 14.0).exp();
        let bass = (TAU * bass_freq * t).sin() * (-t * 5.2).exp();
        // Rolling blast noise & distant echo
        let noise = next_noise(&mut rng);
        lp = lp * 0.86 + noise * 0.14;
        let blast = lp * (-t * 3.1).exp() * 1.6 + noise * crack_env * 0.85;
        let sample = (bass * 0.85 + blast * 0.75).tanh() * 0.92;
        samples.push(sample);
    }
    encode_wav_mono_i16(sample_rate, &samples)
}

fn synthesize_penetration_hit() -> Vec<u8> {
    let sample_rate = 22_050_u32;
    let duration_s = 0.55_f32;
    let total = (sample_rate as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x9876_5432;

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        let impact = (TAU * 90.0 * t).sin() * (-t * 18.0).exp();
        let clang = ((TAU * 540.0 * t).sin() + 0.5 * (TAU * 810.0 * t).sin()) * (-t * 11.0).exp();
        let crunch = next_noise(&mut rng) * (-t * 24.0).exp();
        let s = (impact * 0.7 + clang * 0.35 + crunch * 0.55).tanh() * 0.8;
        samples.push(s);
    }
    encode_wav_mono_i16(sample_rate, &samples)
}

fn synthesize_ricochet_ping() -> Vec<u8> {
    let sample_rate = 22_050_u32;
    let duration_s = 0.70_f32;
    let total = (sample_rate as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        // High-pitched metallic whistle dropping in frequency
        let f = 1450.0 - 700.0 * t;
        let tone = (TAU * f * t).sin() * 0.65 + (TAU * f * 1.47 * t).sin() * 0.35;
        let env = (-t * 4.5).exp();
        samples.push((tone * env * 0.75).clamp(-1.0, 1.0));
    }
    encode_wav_mono_i16(sample_rate, &samples)
}

fn synthesize_diesel_loop() -> Vec<u8> {
    // Seamless 1.0-second loop of a heavy V12 tank diesel idle rumble
    let sample_rate = 22_050_u32;
    let total = sample_rate as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0xABCD_1234;
    let mut lp = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / sample_rate as f32;
        // Exact integer Hz harmonics so start and end match seamlessly
        let f1 = (TAU * 36.0 * t).sin() * 0.55;
        let f2 = (TAU * 72.0 * t).sin() * 0.30;
        let f3 = (TAU * 108.0 * t).sin() * 0.16;
        let chug = 0.75 + 0.25 * (TAU * 12.0 * t).sin();
        let noise = next_noise(&mut rng);
        lp = lp * 0.94 + noise * 0.06;
        let s = ((f1 + f2 + f3) * chug + lp * 0.25) * 0.38;
        samples.push(s.clamp(-1.0, 1.0));
    }
    encode_wav_mono_i16(sample_rate, &samples)
}

fn next_noise(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
    let v = ((*state >> 9) as f32 / ((1u32 << 23) as f32)) * 2.0 - 1.0;
    v
}

fn encode_wav_mono_i16(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1_u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    out.extend_from_slice(&2_u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16_u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let i = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}
