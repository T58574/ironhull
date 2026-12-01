use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::audio::{AudioPlayer, AudioSink, AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;

const SAMPLE_RATE: u32 = 44_100;

#[derive(Resource)]
pub struct EngineAudioState {
    pub active_cylinders: u8,
    pub engine_source: Handle<AudioSource>,
}

#[derive(Component)]
pub struct EngineAudioMarker;

/// Create the initial deep bassy engine audio resource for the given cylinder count.
pub fn init_engine_audio(
    commands: &mut Commands,
    audio_assets: &mut Assets<AudioSource>,
    cylinders: u8,
) -> EngineAudioState {
    let handle = build_engine_handle(audio_assets, cylinders);
    spawn_engine_entity(commands, handle.clone());
    EngineAudioState {
        active_cylinders: cylinders,
        engine_source: handle,
    }
}

/// Rebuild and seamlessly swap the engine loop when `engine_cylinders` changes in config/builder.
pub fn rebuild_engine_audio_if_needed(
    commands: &mut Commands,
    audio_assets: &mut Assets<AudioSource>,
    state: &mut EngineAudioState,
    existing_q: &Query<Entity, With<EngineAudioMarker>>,
    cylinders: u8,
) {
    if state.active_cylinders == cylinders {
        return;
    }
    for entity in existing_q.iter() {
        commands.entity(entity).despawn();
    }
    let handle = build_engine_handle(audio_assets, cylinders);
    spawn_engine_entity(commands, handle.clone());
    state.active_cylinders = cylinders;
    state.engine_source = handle;
}

pub fn update_engine_audio(
    mut sink_q: Query<&mut AudioSink, With<EngineAudioMarker>>,
    rpm: f32,
    throttle_abs: f32,
    volume_setting: f32,
) {
    if let Ok(mut sink) = sink_q.single_mut() {
        let rpm_norm = ((rpm - 720.0) / (2600.0 - 720.0)).clamp(0.0, 1.0);
        // Smooth pitch sweep from deep idle to heavy loaded growl
        let speed = 0.80 + rpm_norm * 1.05;
        // Richer bass swell under throttle load
        let vol = volume_setting * (0.48 + rpm_norm * 0.34 + throttle_abs * 0.18);
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }
}

fn build_engine_handle(audio_assets: &mut Assets<AudioSource>, cylinders: u8) -> Handle<AudioSource> {
    let wav = synthesize_bassy_engine_loop(cylinders);
    audio_assets.add(AudioSource {
        bytes: Arc::from(wav),
    })
}

fn spawn_engine_entity(commands: &mut Commands, handle: Handle<AudioSource>) {
    commands.spawn((
        EngineAudioMarker,
        AudioPlayer::new(handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
}

/// Synthesize a deep, warm, bassy heavy-tank diesel engine loop at 44.1 kHz.
/// Firing cadence and sub-bass harmonic structure scale directly with cylinder count (4, 6, 8, 10, 12, 16).
/// Heavily low-passed (2-pole cascade) so there is zero harsh buzzing or high-frequency hiss.
fn synthesize_bassy_engine_loop(cylinders: u8) -> Vec<u8> {
    let duration_s = 4.0_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];

    let cyl = cylinders.clamp(4, 16) as f32;
    // Reference idle = 720 RPM -> 12.0 rev/s (exact integer Hz for seamless 4.0s loop)
    let crank_hz = 12.0_f32;
    // 4-stroke firing frequency = (cylinders / 2) * rev/s
    // 4-cyl: 24 Hz | 6-cyl: 36 Hz | 8-cyl: 48 Hz | 10-cyl: 60 Hz | 12-cyl: 72 Hz | 16-cyl: 96 Hz
    let fire_hz = (cyl * 0.5).round() * crank_hz;
    let sub_hz = (fire_hz * 0.5).max(24.0);

    // Fewer cylinders = deeper chug modulation; more cylinders = smoother dense bass wall
    let chug_depth = (0.36 - (cyl - 4.0) * 0.018).clamp(0.10, 0.36);

    let mut rng: u32 = 0x5A17_9C31 ^ ((cylinders as u32) << 16);
    let mut lp_noise1 = 0.0_f32;
    let mut lp_noise2 = 0.0_f32;

    // 2-pole warm low-pass filter on final mix (cutoff ~230 Hz -> pure velvety bass)
    let mut out_lp1 = 0.0_f32;
    let mut out_lp2 = 0.0_f32;
    let lp_alpha = 0.042_f32; // ~295 Hz @ 44.1kHz, 2-pole gentle rolloff

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;

        // 1) Deep sub-bass chest rumble (half firing order + primary firing order)
        let sub = (TAU * sub_hz * t).sin() * 0.58;
        let fund = (TAU * fire_hz * t).sin() * 0.46;

        // 2) Warm rounded combustion pulse (softly shaped 2nd & 3rd harmonics, no sharp sawtooth)
        let h2 = (TAU * (fire_hz * 2.0) * t).sin() * 0.24;
        let h3 = (TAU * (fire_hz * 3.0) * t).sin() * 0.10;

        // 3) Cylinder-bank uneven lope (especially distinctive on 4, 6, and V8 engines)
        let bank_lope = 1.0
            - chug_depth * 0.5
            + chug_depth * 0.5 * (TAU * crank_hz * t).sin()
            + chug_depth * 0.28 * (TAU * (crank_hz * 0.5) * t).cos();

        // 4) Soft muffled exhaust air thump (double low-passed brown noise, <140 Hz)
        let n = next_noise(&mut rng);
        lp_noise1 = lp_noise1 * 0.965 + n * 0.035;
        lp_noise2 = lp_noise2 * 0.965 + lp_noise1 * 0.035;
        let exhaust_air = lp_noise2 * (0.75 + 0.25 * (TAU * fire_hz * t).sin()) * 2.6;

        let combined = ((sub + fund + h2 + h3) * bank_lope + exhaust_air) * 1.15;
        let warm = combined.tanh();

        // Cascaded 2-pole low-pass for clean, deep, non-fatiguing bass
        out_lp1 += (warm - out_lp1) * lp_alpha;
        out_lp2 += (out_lp1 - out_lp2) * lp_alpha;

        raw[i] = out_lp2 * 0.92;
    }

    // Normalize peak safely to ~0.78 and crossfade boundaries for zero loop click
    let peak = raw.iter().fold(0.001_f32, |acc, &x| acc.max(x.abs()));
    let gain = 0.78 / peak;
    for s in &mut raw {
        *s *= gain;
    }
    crossfade_loop(&mut raw, 2048);

    encode_wav_mono_i16(SAMPLE_RATE, &raw)
}

fn crossfade_loop(buf: &mut [f32], fade_len: usize) {
    let n = buf.len();
    let f = fade_len.min(n / 4);
    for i in 0..f {
        let t = i as f32 / f as f32;
        let tail_idx = n - f + i;
        let blended = buf[i] * t + buf[tail_idx] * (1.0 - t);
        buf[i] = blended;
        buf[tail_idx] = blended;
    }
}

fn next_noise(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*state >> 9) as f32 / ((1u32 << 23) as f32)) * 2.0 - 1.0
}

fn encode_wav_mono_i16(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let i = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}
