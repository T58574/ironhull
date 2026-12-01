use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::audio::{AudioPlayer, AudioSink, AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;

const SAMPLE_RATE: u32 = 44_100;

#[derive(Resource)]
pub struct SoundBank {
    pub cannon_fire: Handle<AudioSource>,
    pub hit_penetration: Handle<AudioSource>,
    pub hit_ricochet: Handle<AudioSource>,
    pub hit_explosion: Handle<AudioSource>,
    pub reload_ready: Handle<AudioSource>,
    pub engine_idle: Handle<AudioSource>,
    pub engine_roar: Handle<AudioSource>,
    pub track_loop: Handle<AudioSource>,
    pub turret_loop: Handle<AudioSource>,
}

#[derive(Component)]
pub struct EngineIdleAudio;

#[derive(Component)]
pub struct EngineRoarAudio;

#[derive(Component)]
pub struct TrackClatterAudio;

#[derive(Component)]
pub struct TurretServoAudio;

/// Build 44.1 kHz physically-modeled procedural WAV audio assets in memory.
pub fn create_sound_bank(audio_assets: &mut Assets<AudioSource>) -> SoundBank {
    let add = |assets: &mut Assets<AudioSource>, wav: Vec<u8>| {
        assets.add(AudioSource {
            bytes: Arc::from(wav),
        })
    };

    SoundBank {
        cannon_fire: add(audio_assets, synthesize_cannon_shot()),
        hit_penetration: add(audio_assets, synthesize_penetration_hit()),
        hit_ricochet: add(audio_assets, synthesize_ricochet_ping()),
        hit_explosion: add(audio_assets, synthesize_explosion()),
        reload_ready: add(audio_assets, synthesize_breech_ready()),
        engine_idle: add(audio_assets, synthesize_v12_idle_loop()),
        engine_roar: add(audio_assets, synthesize_v12_roar_loop()),
        track_loop: add(audio_assets, synthesize_track_clatter_loop()),
        turret_loop: add(audio_assets, synthesize_turret_servo_loop()),
    }
}

pub fn spawn_continuous_loops(commands: &mut Commands, bank: &SoundBank) {
    commands.spawn((
        EngineIdleAudio,
        AudioPlayer::new(bank.engine_idle.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.spawn((
        EngineRoarAudio,
        AudioPlayer::new(bank.engine_roar.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.spawn((
        TrackClatterAudio,
        AudioPlayer::new(bank.track_loop.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    commands.spawn((
        TurretServoAudio,
        AudioPlayer::new(bank.turret_loop.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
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

pub fn update_continuous_audio(
    mut idle_q: Query<
        &mut AudioSink,
        (
            With<EngineIdleAudio>,
            Without<EngineRoarAudio>,
            Without<TrackClatterAudio>,
            Without<TurretServoAudio>,
        ),
    >,
    mut roar_q: Query<
        &mut AudioSink,
        (
            With<EngineRoarAudio>,
            Without<EngineIdleAudio>,
            Without<TrackClatterAudio>,
            Without<TurretServoAudio>,
        ),
    >,
    mut track_q: Query<
        &mut AudioSink,
        (
            With<TrackClatterAudio>,
            Without<EngineIdleAudio>,
            Without<EngineRoarAudio>,
            Without<TurretServoAudio>,
        ),
    >,
    mut turret_q: Query<
        &mut AudioSink,
        (
            With<TurretServoAudio>,
            Without<EngineIdleAudio>,
            Without<EngineRoarAudio>,
            Without<TrackClatterAudio>,
        ),
    >,
    rpm: f32,
    throttle_abs: f32,
    speed_kmh: f32,
    steer_abs: f32,
    turret_slew_rate: f32,
    engine_vol_setting: f32,
) {
    let rpm_norm = ((rpm - 720.0) / (2600.0 - 720.0)).clamp(0.0, 1.0);
    let load = (rpm_norm * 0.65 + throttle_abs * 0.35).clamp(0.0, 1.0);

    // 1) V12 Idle layer: dominant at low RPM, tapers smoothly as load rises
    if let Ok(mut sink) = idle_q.single_mut() {
        let speed = 0.85 + rpm_norm * 0.58;
        let vol = engine_vol_setting * (0.52 * (1.0 - load * 0.55));
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }

    // 2) V12 Loaded Roar + Turbo Whine layer: swells with RPM & throttle
    if let Ok(mut sink) = roar_q.single_mut() {
        let speed = 0.72 + rpm_norm * 0.78;
        let vol = engine_vol_setting * (0.06 + load * load * 0.62 + throttle_abs * 0.14);
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }

    // 3) Steel Track Clatter & Squeak: driven by linear speed + pivot turning
    if let Ok(mut sink) = track_q.single_mut() {
        let move_intensity = ((speed_kmh.abs() / 38.0) + steer_abs * 0.35).clamp(0.0, 1.0);
        let speed = 0.55 + (speed_kmh.abs() / 45.0).clamp(0.0, 1.15);
        let vol = if move_intensity < 0.03 {
            0.0
        } else {
            engine_vol_setting * (move_intensity * 0.52)
        };
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }

    // 4) Turret Electric/Hydraulic Traverse Servo
    if let Ok(mut sink) = turret_q.single_mut() {
        let slew = (turret_slew_rate / 0.55).clamp(0.0, 1.0);
        let speed = 0.82 + slew * 0.35;
        let vol = if slew < 0.04 {
            0.0
        } else {
            engine_vol_setting * slew * 0.24
        };
        sink.set_speed(speed);
        sink.set_volume(Volume::Linear(vol.clamp(0.0, 1.0)));
    }
}

/// 120mm / 125mm high-pressure tank cannon shot with supersonic muzzle crack,
/// deep sub-bass pressure wave, hydraulic breech recoil clank, and open-field echo.
fn synthesize_cannon_shot() -> Vec<u8> {
    let duration_s = 2.85_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];
    let mut rng: u32 = 0x1234_5679;

    let mut lp_boom = 0.0_f32;
    let mut lp_rumble = 0.0_f32;
    let mut hp_prev = 0.0_f32;
    let mut phase_sub = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);

        // 1) Sharp supersonic muzzle crack (first 25ms)
        let hp_noise = noise - hp_prev;
        hp_prev = noise * 0.88 + hp_prev * 0.12;
        let crack = hp_noise * (-t * 68.0).exp() * 1.45;

        // 2) Chest-thumping sub-bass shockwave (swept 115 Hz -> 22 Hz)
        let sub_freq = 22.0 + 95.0 * (-t * 16.0).exp();
        phase_sub += TAU * sub_freq / SAMPLE_RATE as f32;
        let sub_boom = (phase_sub.sin() + 0.45 * (phase_sub * 2.0).sin()) * (-t * 4.8).exp();

        // 3) Expanding propellant blast roar (band-shaped noise)
        lp_boom = lp_boom * 0.90 + noise * 0.10;
        lp_rumble = lp_rumble * 0.975 + noise * 0.025;
        let blast_body = lp_boom * (-t * 5.2).exp() * 2.1 + lp_rumble * (-t * 1.55).exp() * 2.8;

        // 4) Mechanical breech recoil & spent-casing clank around t = 0.16s
        let mut breech = 0.0_f32;
        if t > 0.14 && t < 0.55 {
            let bt = t - 0.14;
            let clank = (TAU * 310.0 * bt).sin() * 0.5
                + (TAU * 685.0 * bt).sin() * 0.35
                + (TAU * 1140.0 * bt).sin() * 0.2;
            breech = clank * (-bt * 19.0).exp() * 0.24;
        }

        raw[i] = crack + sub_boom * 0.95 + blast_body + breech;
    }

    // Open-field proving ground multi-tap distant echo
    let taps = [
        (0.24_f32, 0.28_f32),
        (0.51_f32, 0.19_f32),
        (0.88_f32, 0.12_f32),
        (1.32_f32, 0.07_f32),
    ];
    let mut out = vec![0.0_f32; total];
    let mut echo_lp = 0.0_f32;
    for i in 0..total {
        let mut s = raw[i];
        let mut echo_sum = 0.0_f32;
        for &(delay_s, gain) in &taps {
            let d = (delay_s * SAMPLE_RATE as f32) as usize;
            if i >= d {
                echo_sum += raw[i - d] * gain;
            }
        }
        echo_lp = echo_lp * 0.94 + echo_sum * 0.06;
        s = (s + echo_lp * 1.65).tanh() * 0.94;
        // Fade out cleanly at end
        let fade = ((total - i) as f32 / (SAMPLE_RATE as f32 * 0.15)).clamp(0.0, 1.0);
        out[i] = s * fade;
    }

    encode_wav_mono_i16(SAMPLE_RATE, &out)
}

/// Armor penetration: sharp kinetic punch + thick RHA plate modal clang + internal spall crunch.
fn synthesize_penetration_hit() -> Vec<u8> {
    let duration_s = 1.05_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x9876_5431;
    let mut lp = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);
        lp = lp * 0.86 + noise * 0.14;

        // Heavy kinetic punch
        let punch = (TAU * (52.0 + 130.0 * (-t * 28.0).exp()) * t).sin() * (-t * 14.0).exp();
        // Inharmonic steel plate modal resonances
        let ring = ((TAU * 428.0 * t).sin() * 0.45
            + (TAU * 712.0 * t).sin() * 0.35
            + (TAU * 1190.0 * t).sin() * 0.25
            + (TAU * 1840.0 * t).sin() * 0.15)
            * (-t * 7.8).exp();
        // Spall tear & crunch
        let spall = (noise * (-t * 28.0).exp() * 0.75) + (lp * (-t * 6.5).exp() * 0.95);

        let s = (punch * 0.95 + ring * 0.48 + spall * 0.75).tanh() * 0.88;
        samples.push(s);
    }
    encode_wav_mono_i16(SAMPLE_RATE, &samples)
}

/// High-velocity armor ricochet: metallic gouge + Doppler-warbled tumbling projectile whistle.
fn synthesize_ricochet_ping() -> Vec<u8> {
    let duration_s = 1.15_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x4433_2211;
    let mut phase = 0.0_f32;
    let mut phase2 = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);

        // Initial grazing steel scrape
        let scrape = noise * (-t * 36.0).exp() * 0.65;
        let ping = (TAU * 980.0 * t).sin() * (-t * 24.0).exp() * 0.45;

        // Tumbling shell whistle with Doppler pitch drop + wobble
        let wobble = 1.0 + 0.045 * (TAU * 18.0 * t).sin();
        let freq = (1950.0 * (-t * 1.45).exp() + 420.0) * wobble;
        phase += TAU * freq / SAMPLE_RATE as f32;
        phase2 += TAU * (freq * 1.52) / SAMPLE_RATE as f32;

        let whistle_env = (1.0 - (-t * 45.0).exp()) * (-t * 3.1).exp();
        let whistle = (phase.sin() * 0.68 + phase2.sin() * 0.28) * whistle_env;

        let s = (scrape + ping + whistle * 0.72).tanh() * 0.82;
        samples.push(s);
    }
    encode_wav_mono_i16(SAMPLE_RATE, &samples)
}

/// HE/HEAT detonation & terrain impact blast.
fn synthesize_explosion() -> Vec<u8> {
    let duration_s = 2.2_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x7788_99AA;
    let mut lp1 = 0.0_f32;
    let mut lp2 = 0.0_f32;
    let mut phase = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);
        lp1 = lp1 * 0.92 + noise * 0.08;
        lp2 = lp2 * 0.985 + noise * 0.015;

        let f = 26.0 + 70.0 * (-t * 12.0).exp();
        phase += TAU * f / SAMPLE_RATE as f32;
        let sub = phase.sin() * (-t * 3.8).exp();

        // Gravel / shrapnel crackle tail
        let debris = if next_noise(&mut rng).abs() > 0.94 {
            noise * (-t * 2.2).exp() * 0.55
        } else {
            0.0
        };

        let s = (sub * 0.9 + lp1 * (-t * 3.4).exp() * 2.4 + lp2 * (-t * 1.2).exp() * 3.2 + debris)
            .tanh()
            * 0.90;
        let fade = ((total - i) as f32 / (SAMPLE_RATE as f32 * 0.2)).clamp(0.0, 1.0);
        samples.push(s * fade);
    }
    encode_wav_mono_i16(SAMPLE_RATE, &samples)
}

/// Crisp heavy metallic breech lock & autoloader ready clunk.
fn synthesize_breech_ready() -> Vec<u8> {
    let duration_s = 0.35_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut rng: u32 = 0x5511_3399;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        // First click at t=0, heavier breech lock slam at t=0.09s
        let c1 = ((TAU * 620.0 * t).sin() + 0.5 * (TAU * 1280.0 * t).sin()) * (-t * 48.0).exp();
        let mut c2 = 0.0_f32;
        if t >= 0.085 {
            let bt = t - 0.085;
            let thud = (TAU * 135.0 * bt).sin() * (-bt * 30.0).exp();
            let latch = ((TAU * 480.0 * bt).sin() + 0.4 * (TAU * 930.0 * bt).sin())
                * (-bt * 24.0).exp();
            let click = next_noise(&mut rng) * (-bt * 65.0).exp() * 0.35;
            c2 = thud * 0.6 + latch * 0.45 + click;
        }
        samples.push(((c1 * 0.32 + c2 * 0.72).tanh() * 0.65).clamp(-1.0, 1.0));
    }
    encode_wav_mono_i16(SAMPLE_RATE, &samples)
}

/// Seamless 4.0-second 44.1 kHz V12 tank diesel idle rumble with realistic firing pulses,
/// exhaust manifold resonance, and subtle mechanical valvetrain clatter.
fn synthesize_v12_idle_loop() -> Vec<u8> {
    let duration_s = 4.0_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];
    let mut rng: u32 = 0xABCD_1235;
    let mut lp_exh = 0.0_f32;
    let mut lp_clatter = 0.0_f32;

    // 750 RPM -> 12.5 rev/s -> 4-stroke V12 fires 6 times/rev = 75 Hz firing rate.
    // All frequencies are exact multiples of 0.25 Hz (1 / 4.0s) for 100% seamless looping!
    let crank_hz = 12.5_f32;
    let fire_hz = 75.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);

        // Diesel cylinder combustion pulse train (rich low harmonics + sharp pulse shaping)
        let p1 = (TAU * (fire_hz * 0.5) * t).sin(); // 37.5 Hz sub-harmonic bank rumble
        let p2 = (TAU * fire_hz * t).sin(); // 75 Hz primary firing
        let p3 = (TAU * (fire_hz * 2.0) * t).sin(); // 150 Hz 2nd harmonic
        let p4 = (TAU * (fire_hz * 3.0) * t).sin(); // 225 Hz 3rd harmonic
        let p5 = (TAU * (fire_hz * 4.0) * t).sin(); // 300 Hz exhaust growl

        // Slight V12 bank unevenness (lope at crank & half-crank frequency)
        let lope = 0.78 + 0.14 * (TAU * crank_hz * t).sin() + 0.08 * (TAU * (crank_hz * 0.5) * t).sin();
        let combustion = (p1 * 0.55 + p2 * 0.42 + p3 * 0.26 + p4 * 0.14 + p5 * 0.08) * lope;

        // Exhaust turbulence noise modulated by firing pulses
        lp_exh = lp_exh * 0.945 + noise * 0.055;
        let exhaust_chuff = lp_exh * (0.65 + 0.35 * p2.max(0.0)) * 0.85;

        // Subtle diesel fuel-injector / mechanical clatter around 1.1 kHz
        let clatter_gate = (p2 * 0.5 + 0.5).powi(4);
        lp_clatter = lp_clatter * 0.78 + noise * 0.22;
        let clatter = (noise - lp_clatter) * clatter_gate * 0.09;

        raw[i] = (combustion * 0.62 + exhaust_chuff + clatter).tanh() * 0.52;
    }

    crossfade_loop(&mut raw, 1024);
    encode_wav_mono_i16(SAMPLE_RATE, &raw)
}

/// Seamless 4.0-second 44.1 kHz loaded 1500hp V12 diesel roar + twin-turbocharger spool whine.
fn synthesize_v12_roar_loop() -> Vec<u8> {
    let duration_s = 4.0_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];
    let mut rng: u32 = 0xCAFE_BEEF;
    let mut lp_growl = 0.0_f32;

    // Centered around ~1500 RPM firing = 150 Hz
    let fire_hz = 150.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);

        // Aggressive multi-harmonic exhaust growl
        let h_sub = (TAU * 50.0 * t).sin() * 0.40;
        let h1 = (TAU * fire_hz * t).sin() * 0.48;
        let h2 = (TAU * (fire_hz * 1.5) * t).sin() * 0.25;
        let h3 = (TAU * (fire_hz * 2.0) * t).sin() * 0.30;
        let h4 = (TAU * (fire_hz * 3.0) * t).sin() * 0.18;
        let h5 = (TAU * (fire_hz * 4.0) * t).sin() * 0.10;

        // Asymmetric wave shaping for gritty diesel exhaust bark
        let bark = (h_sub + h1 + h2 + h3 + h4 + h5).clamp(-1.5, 1.5);
        let gritty = (bark * 1.65).tanh();

        // Roaring intake & exhaust airflow
        lp_growl = lp_growl * 0.88 + noise * 0.12;
        let airflow = lp_growl * 0.95;

        // Twin-turbocharger turbine whistle (subtle high-pitched whine)
        let turbo = ((TAU * 1820.0 * t).sin() * 0.65 + (TAU * 1824.0 * t).sin() * 0.35) * 0.055;

        raw[i] = (gritty * 0.58 + airflow * 0.52 + turbo).tanh() * 0.56;
    }

    crossfade_loop(&mut raw, 1024);
    encode_wav_mono_i16(SAMPLE_RATE, &raw)
}

/// Seamless 3.0-second 44.1 kHz heavy steel track link clatter, roadwheel rumble, and metallic squeak.
fn synthesize_track_clatter_loop() -> Vec<u8> {
    let duration_s = 3.0_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];
    let mut rng: u32 = 0x1357_2468;
    let mut lp_rumble = 0.0_f32;

    // Periodic track-shoe impact cadence (~22 shoes/sec at cruising speed)
    let shoe_hz = 22.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);

        // Low-frequency ground/roadwheel rolling rumble
        lp_rumble = lp_rumble * 0.96 + noise * 0.04;
        let rumble = lp_rumble * 1.45;

        // Rhythmic steel track-pin clanking impulse
        let shoe_phase = (t * shoe_hz).fract();
        let clank_env = (-shoe_phase * 26.0).exp();
        let clank = ((TAU * 290.0 * t).sin() * 0.5
            + (TAU * 540.0 * t).sin() * 0.35
            + noise * 0.45)
            * clank_env
            * 0.36;

        // Subtle dry steel track-pin squeak (modulated slowly so it sounds organic)
        let squeak_mod = (0.5 + 0.5 * (TAU * (2.0 / 3.0) * t).sin()).powi(3);
        let squeak_wobble = 2150.0 + 180.0 * (TAU * 2.0 * t).sin();
        let squeak = (TAU * squeak_wobble * t).sin() * squeak_mod * 0.045;

        raw[i] = (rumble + clank + squeak).tanh() * 0.55;
    }

    crossfade_loop(&mut raw, 1024);
    encode_wav_mono_i16(SAMPLE_RATE, &raw)
}

/// Seamless 2.0-second electric/hydraulic turret traverse drive whir.
fn synthesize_turret_servo_loop() -> Vec<u8> {
    let duration_s = 2.0_f32;
    let total = (SAMPLE_RATE as f32 * duration_s) as usize;
    let mut raw = vec![0.0_f32; total];
    let mut rng: u32 = 0x8844_2266;
    let mut lp = 0.0_f32;

    for i in 0..total {
        let t = i as f32 / SAMPLE_RATE as f32;
        let noise = next_noise(&mut rng);
        lp = lp * 0.92 + noise * 0.08;

        // Smooth electric traverse motor hum + ring-gear whine
        let hum = (TAU * 185.0 * t).sin() * 0.35
            + (TAU * 370.0 * t).sin() * 0.22
            + (TAU * 740.0 * t).sin() * 0.14
            + (TAU * 1110.0 * t).sin() * 0.07;
        raw[i] = (hum * 0.45 + lp * 0.25).clamp(-1.0, 1.0) * 0.42;
    }

    crossfade_loop(&mut raw, 512);
    encode_wav_mono_i16(SAMPLE_RATE, &raw)
}

/// Smoothly blend the last `fade_len` samples into the start so loops never click.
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
