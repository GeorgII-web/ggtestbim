//! Sound, all synthesized at startup (no audio files): running footsteps (walking and crouching are silent), pistol shot, dry fire, reload, bullet
//! hits, a figure's death cry, a stranger's whistle, blasts (a boom) and collapses (a rumble) and car engines. Other modules queue one-shot sounds in `SoundQueue` (with a
//! world position for spatial ones, and a pitch for the voices of small and huge creatures: the playback
//! speed); this module plays them, steps the player's feet by distance walked,
//! and gives the cars near the player a looping engine whose pitch follows the car's speed.
//! Spatial sounds use `SPATIAL_SCALE`: rodio's gain falls as 1 / (scaled distance)^2, so at 0.12 a sound is
//! full up to about 8 m and a ninth as loud at 25 m.
//! `Noises` carries the player's steps and shots to dogs and strangers (how far each one carries).
//! The weather (`weather`) has two loops that always play, silent in clear weather: a rain hiss (rain and
//! storm) and a wind (snow and storm), each as loud as the weather is strong and quieter under a roof
//! (`weather::Shelter`); a storm's thunder is a one-shot (`Sfx::Thunder`). The volume setting
//! (`Knob::Volume`, 1 = the designed half volume) sets the global volume for new sounds and the loops' volume
//! at once; a scripted run stays silent whatever it says.

use std::num::NonZero;
use std::sync::Arc;
use std::time::Duration;

use bevy::audio::{
    AddAudioSource, AudioSink, AudioSinkPlayback, ChannelCount, Decodable, GlobalVolume,
    PlaybackMode, Sample, SampleRate, Source, SpatialAudioSink, SpatialListener, SpatialScale,
    Volume,
};
use bevy::prelude::*;

use crate::cars::Car;
use crate::level::Rng;
use crate::player::{Motion, Player};

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Synth>()
            .insert_resource(SoundQueue(Vec::new()))
            .insert_resource(Noises(Vec::new()))
            .add_systems(Startup, setup_sounds)
            .add_systems(PostStartup, add_listener)
            .add_systems(Update, (footsteps, engines, master_volume, weather_loops))
            .add_systems(PostUpdate, play_queue);
    }
}

const RATE: u32 = 44_100;
#[allow(non_snake_case)]
#[inline]
fn SPATIAL_SCALE() -> f32 {
    crate::params::get(crate::params::SOUND_SPATIAL_SCALE)
}
/// Stride length by gait: a step sound every this many meters walked.
#[allow(non_snake_case)]
#[inline]
fn STRIDE_WALK() -> f32 {
    crate::params::get(crate::params::SOUND_STRIDE_WALK)
}
#[allow(non_snake_case)]
#[inline]
fn STRIDE_RUN() -> f32 {
    crate::params::get(crate::params::SOUND_STRIDE_RUN)
}
/// Cars within `ENGINE_ON` get an engine sound, beyond `ENGINE_OFF` it stops.
const ENGINE_ON: f32 = 40.0;
const ENGINE_OFF: f32 = 50.0;

/// Mono samples at `RATE`, played by rodio through `SynthDecoder`.
#[derive(Asset, TypePath, Clone)]
pub struct Synth {
    samples: Arc<[f32]>,
}

pub struct SynthDecoder {
    samples: Arc<[f32]>,
    at: usize,
}

impl Iterator for SynthDecoder {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let s = self.samples.get(self.at).copied();
        self.at += 1;
        s
    }
}

impl Source for SynthDecoder {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.samples.len().saturating_sub(self.at))
    }
    fn channels(&self) -> ChannelCount {
        NonZero::new(1).expect("one channel")
    }
    fn sample_rate(&self) -> SampleRate {
        NonZero::new(RATE).expect("rate")
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(
            self.samples.len() as f32 / RATE as f32,
        ))
    }
}

impl Decodable for Synth {
    type Decoder = SynthDecoder;
    fn decoder(&self) -> SynthDecoder {
        SynthDecoder {
            samples: self.samples.clone(),
            at: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Step,
    Shot,
    DryFire,
    Reload,
    Hit,
    Kill,
    Bark,
    Paw,
    Bite,
    Yelp,
    Hurt,
    Switch,
    /// A friendly stranger's whistle that draws the hunters off.
    Whistle,
    /// A blast: a low boom with noise (pitched by its size).
    Boom,
    /// A collapse: a long low rumble of falling masonry.
    Rumble,
    /// A storm's thunder: a crack and a long rolling rumble.
    Thunder,
}

/// One-shot sounds to play this frame: what, where (None: at the listener, not spatial), volume, pitch
/// (1: as synthesized).
#[derive(Resource)]
pub struct SoundQueue(pub Vec<(Sfx, Option<Vec3>, f32, f32)>);

impl SoundQueue {
    pub fn play(&mut self, sfx: Sfx, at: Option<Vec3>, volume: f32) {
        self.0.push((sfx, at, volume, 1.0));
    }

    /// Plays a sound higher (above 1) or deeper (below 1): the voice of a small or a huge creature.
    pub fn play_pitched(&mut self, sfx: Sfx, at: Option<Vec3>, volume: f32, pitch: f32) {
        self.0.push((sfx, at, volume, pitch.clamp(0.2, 4.0)));
    }
}

/// Noises the player makes, for dogs and strangers to hear: where, how far it carries (m), age (s).
/// Kept for a few frames so every listener sees each one whatever the system order.
#[derive(Resource)]
pub struct Noises(pub Vec<(Vec3, f32, f32)>);

impl Noises {
    pub fn make(&mut self, at: Vec3, radius: f32) {
        self.0.push((at, radius, 0.0));
    }
}

/// How far the player's sounds carry: steps crouched, walking, running, a landing, a shot.
#[allow(non_snake_case)]
#[inline]
pub fn HEAR_CROUCH() -> f32 {
    crate::params::get(crate::params::SOUND_HEAR_CROUCH)
}
#[allow(non_snake_case)]
#[inline]
pub fn HEAR_WALK() -> f32 {
    crate::params::get(crate::params::SOUND_HEAR_WALK)
}
#[allow(non_snake_case)]
#[inline]
pub fn HEAR_RUN() -> f32 {
    crate::params::get(crate::params::SOUND_HEAR_RUN)
}
#[allow(non_snake_case)]
#[inline]
pub fn HEAR_LAND() -> f32 {
    crate::params::get(crate::params::SOUND_HEAR_LAND)
}
#[allow(non_snake_case)]
#[inline]
pub fn HEAR_SHOT() -> f32 {
    crate::params::get(crate::params::SOUND_HEAR_SHOT)
}
#[derive(Resource)]
struct Sounds {
    steps: Vec<Handle<Synth>>,
    hits: Vec<Handle<Synth>>,
    shot: Handle<Synth>,
    dry: Handle<Synth>,
    reload: Handle<Synth>,
    kill: Handle<Synth>,
    barks: Vec<Handle<Synth>>,
    paws: Vec<Handle<Synth>>,
    bite: Handle<Synth>,
    yelp: Handle<Synth>,
    hurt: Handle<Synth>,
    switch: Handle<Synth>,
    whistle: Handle<Synth>,
    boom: Handle<Synth>,
    rumble: Handle<Synth>,
    thunder: Handle<Synth>,
    engine: Handle<Synth>,
    rng: Rng,
}

/// The engine sound child of a car.
#[derive(Component)]
struct Engine;

/// A weather loop: the rain hiss (true) or the wind (false).
#[derive(Component)]
struct WeatherLoop(bool);

/// The global volume the designed game plays at (the volume setting multiplies it).
pub(crate) const HALF_VOLUME: f32 = 0.5;

/// The global volume for a volume setting: half of it as designed, none in a scripted run.
pub(crate) fn global_volume(setting: f32) -> f32 {
    if crate::script::on() {
        0.0
    } else {
        HALF_VOLUME * setting
    }
}

/// How loud a weather loop plays (before the global volume): by the strength of the weather it belongs to
/// (rain: rain and storm; wind: snow and storm), a third under a roof.
pub(crate) fn loop_volume(rain: bool, w: &crate::weather::Weather, covered: bool) -> f32 {
    use crate::weather::Kind;
    let fits = match w.kind {
        Kind::Rain => rain,
        Kind::Snow => !rain,
        Kind::Storm => true,
        Kind::Clear | Kind::Fog => false,
    };
    if !fits {
        return 0.0;
    }
    let base = if rain { 0.25 } else { 0.18 } * w.strength.max(0.0);
    if covered { base / 3.0 } else { base }
}

fn setup_sounds(mut commands: Commands, mut synths: ResMut<Assets<Synth>>) {
    let mut rng = Rng(0xA0D1_0F00);
    let mut add = |s: Vec<f32>| {
        synths.add(Synth {
            samples: normalize(s, 0.9).into(),
        })
    };
    let steps = (0..4).map(|i| add(step(i))).collect();
    let hits = (0..3).map(|i| add(hit(i))).collect();
    let sounds = Sounds {
        steps,
        hits,
        shot: add(shot()),
        dry: add(dry_fire()),
        reload: add(reload()),
        kill: add(kill()),
        barks: (0..3).map(|i| add(bark(i))).collect(),
        paws: (0..3).map(|i| add(paw(i))).collect(),
        bite: add(bite()),
        yelp: add(yelp()),
        hurt: add(hurt()),
        switch: add(switch()),
        whistle: add(whistle()),
        boom: add(boom()),
        rumble: add(rumble()),
        thunder: add(thunder()),
        engine: add(engine()),
        rng: Rng(rng.next()),
    };
    commands.insert_resource(sounds);
    // The weather loops play from the start, silent until the weather asks for them.
    for (rain, samples) in [(true, rain_loop()), (false, wind_loop())] {
        commands.spawn((
            AudioPlayer(add(samples)),
            PlaybackSettings {
                mode: PlaybackMode::Loop,
                volume: Volume::Linear(0.0),
                ..default()
            },
            WeatherLoop(rain),
        ));
    }
}

/// The volume setting: the global volume for new sounds follows it at once.
fn master_volume(tuning: Res<crate::tuning::Tuning>, mut global: ResMut<GlobalVolume>) {
    if !tuning.is_changed() {
        return;
    }
    let v = Volume::Linear(global_volume(tuning.get(crate::tuning::Knob::Volume)));
    if global.volume != v {
        global.volume = v;
    }
}

/// The rain and wind loops as loud as the weather, quieter under a roof, times the global volume.
fn weather_loops(
    tuning: Res<crate::tuning::Tuning>,
    shelter: Res<crate::weather::Shelter>,
    global: Res<GlobalVolume>,
    mut loops: Query<(&WeatherLoop, &mut AudioSink)>,
) {
    for (l, mut sink) in &mut loops {
        let v = loop_volume(l.0, &tuning.weather, shelter.0) * global.volume.to_linear();
        if (sink.volume().to_linear() - v).abs() > 0.002 {
            sink.set_volume(Volume::Linear(v));
        }
    }
}

fn add_listener(mut commands: Commands, camera: Single<Entity, With<Player>>) {
    commands.entity(*camera).insert(SpatialListener::new(0.3));
}

fn play_queue(
    mut commands: Commands,
    time: Res<Time>,
    mut queue: ResMut<SoundQueue>,
    mut sounds: ResMut<Sounds>,
    mut noises: ResMut<Noises>,
) {
    for n in &mut noises.0 {
        n.2 += time.delta_secs();
    }
    noises.0.retain(|n| n.2 < 0.2);
    let sounds = &mut *sounds;
    for (sfx, at, volume, pitch) in std::mem::take(&mut queue.0) {
        let rng = &mut sounds.rng;
        let pick =
            |v: &Vec<Handle<Synth>>, rng: &mut Rng| v[rng.below(v.len() as u32) as usize].clone();
        let handle = match sfx {
            Sfx::Step => pick(&sounds.steps, rng),
            Sfx::Hit => pick(&sounds.hits, rng),
            Sfx::Shot => sounds.shot.clone(),
            Sfx::DryFire => sounds.dry.clone(),
            Sfx::Reload => sounds.reload.clone(),
            Sfx::Kill => sounds.kill.clone(),
            Sfx::Bark => pick(&sounds.barks, rng),
            Sfx::Paw => pick(&sounds.paws, rng),
            Sfx::Bite => sounds.bite.clone(),
            Sfx::Yelp => sounds.yelp.clone(),
            Sfx::Hurt => sounds.hurt.clone(),
            Sfx::Switch => sounds.switch.clone(),
            Sfx::Whistle => sounds.whistle.clone(),
            Sfx::Boom => sounds.boom.clone(),
            Sfx::Rumble => sounds.rumble.clone(),
            Sfx::Thunder => sounds.thunder.clone(),
        };
        // A little pitch variety keeps repeats from sounding mechanical.
        let speed = sounds.rng.range(0.94, 1.06) * pitch;
        let settings = PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(volume))
            .with_speed(speed)
            .with_spatial(at.is_some())
            .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE()));
        commands.spawn((
            AudioPlayer(handle),
            settings,
            Transform::from_translation(at.unwrap_or(Vec3::ZERO)),
        ));
    }
}

/// A soft step sound every running stride (walking and crouching are silent to the player) and on landing;
/// every step is a `Noises` event for the dogs and strangers either way.
fn footsteps(
    time: Res<Time>,
    player: Single<&Player>,
    mut queue: ResMut<SoundQueue>,
    mut noises: ResMut<Noises>,
    mut walked: Local<f32>,
    mut last: Local<Option<Motion>>,
) {
    let motion = player.motion();
    if *last == Some(Motion::Air) && motion != Motion::Air {
        queue.play(Sfx::Step, None, 0.15);
        noises.make(player.feet(), HEAR_LAND());
        *walked = 0.0;
    }
    *last = Some(motion);
    // Walking and crouching are silent for the player (the dogs still hear them); running steps are soft.
    let (stride, volume, heard) = match motion {
        Motion::Walk if player.crouched() => (STRIDE_WALK(), 0.0, HEAR_CROUCH()),
        Motion::Walk => (STRIDE_WALK(), 0.0, HEAR_WALK()),
        Motion::Run => (STRIDE_RUN(), 0.08, HEAR_RUN()),
        Motion::Still | Motion::Air => return,
    };
    *walked += player.ground_speed() * time.delta_secs();
    if *walked >= stride {
        *walked -= stride;
        if volume > 0.0 {
            queue.play(Sfx::Step, None, volume);
        }
        noises.make(player.feet(), heard);
    }
}

/// How loud a car's engine loop plays before the global volume.
const ENGINE_VOLUME: f32 = 0.35;

/// Engines on for cars near the player, off for those far away; pitch by speed; a running engine follows
/// the volume setting at once (the global volume reaches only sounds that start).
fn engines(
    mut commands: Commands,
    sounds: Res<Sounds>,
    global: Res<GlobalVolume>,
    camera: Single<&Transform, With<Player>>,
    cars: Query<(Entity, &Car, &Transform, Option<&Children>)>,
    mut engines: Query<Option<&mut SpatialAudioSink>, With<Engine>>,
) {
    let eye = camera.translation;
    for (e, car, tf, children) in &cars {
        let dist = tf.translation.distance(eye);
        let engine = children.and_then(|c| c.iter().find(|c| engines.contains(*c)));
        match engine {
            None if dist < ENGINE_ON && !car.wrecked() => {
                let child = commands
                    .spawn((
                        AudioPlayer(sounds.engine.clone()),
                        PlaybackSettings {
                            mode: PlaybackMode::Loop,
                            volume: Volume::Linear(ENGINE_VOLUME),
                            spatial: true,
                            spatial_scale: Some(SpatialScale::new(SPATIAL_SCALE())),
                            ..default()
                        },
                        Transform::default(),
                        Engine,
                    ))
                    .id();
                commands.entity(e).add_child(child);
            }
            Some(c) if dist > ENGINE_OFF || car.wrecked() => commands.entity(c).despawn(),
            Some(c) => {
                if let Ok(Some(mut sink)) = engines.get_mut(c) {
                    sink.set_speed(0.7 + car.speed / 14.0);
                    let v = Volume::Linear(ENGINE_VOLUME * global.volume.to_linear());
                    if sink.volume() != v {
                        sink.set_volume(v);
                    }
                }
            }
            None => {}
        }
    }
}

// ---- synthesis -------------------------------------------------------------------------------------

fn len(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

/// One-pole low-pass coefficient for cutoff `hz`.
fn lp(hz: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / RATE as f32).exp()
}

fn noise(rng: &mut Rng) -> f32 {
    rng.range(-1.0, 1.0)
}

fn normalize(mut s: Vec<f32>, peak: f32) -> Vec<f32> {
    let max = s.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    for x in &mut s {
        *x *= peak / max;
    }
    s
}

/// Footstep: a soft low-passed scuff and a short low thump; variants differ in tone.
fn step(variant: u64) -> Vec<f32> {
    let mut rng = Rng(0x57E9 + variant);
    let n = len(0.14);
    let a = lp(500.0 + variant as f32 * 120.0);
    let mut y = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let thump = (std::f32::consts::TAU * (70.0 + variant as f32 * 8.0) * t).sin();
            y * (-t * 35.0).exp() * 2.5 + thump * (-t * 60.0).exp() * 0.6
        })
        .collect()
}

/// Pistol shot: a sharp crack, a noisy blast and a falling low boom.
fn shot() -> Vec<f32> {
    let mut rng = Rng(0x5A07);
    let n = len(0.6);
    let a = lp(3000.0);
    let (mut y, mut phase) = (0.0, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = noise(&mut rng);
            y += a * (w - y);
            let crack = if t < 0.004 { w } else { 0.0 };
            phase += std::f32::consts::TAU * (90.0 - 50.0 * (t / 0.6)) / RATE as f32;
            crack * 1.5 + y * (-t * 18.0).exp() * 1.2 + phase.sin() * (-t * 9.0).exp() * 0.8
        })
        .collect()
}

/// Empty pistol: a dry metal click.
fn dry_fire() -> Vec<f32> {
    let mut rng = Rng(0xD7F1);
    click(&mut rng, len(0.06), 0.0, 2600.0)
}

/// A click at `start` seconds in a buffer of `n` samples: a noise tick and a ringing tone.
fn click(rng: &mut Rng, n: usize, start: f32, hz: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32 - start;
            if t < 0.0 {
                return 0.0;
            }
            let tick = if t < 0.002 { noise(rng) } else { 0.0 };
            tick + (std::f32::consts::TAU * hz * t).sin() * (-t * 120.0).exp() * 0.5
        })
        .collect()
}

/// Reload, timed to the animation (1.3 s): magazine out, magazine in, slide back, slide forward.
fn reload() -> Vec<f32> {
    let mut rng = Rng(0x2E10);
    let n = len(1.3);
    let mut out = vec![0.0; n];
    for (at, hz, gain) in [
        (0.25, 1500.0, 0.6),
        (0.9, 1200.0, 0.9),
        (1.0, 1900.0, 0.5),
        (1.13, 2300.0, 1.0),
    ] {
        for (o, c) in out.iter_mut().zip(click(&mut rng, n, at, hz)) {
            *o += c * gain;
        }
    }
    out
}

/// Bullet hit: a dull thwack; one variant adds a ricochet whine.
fn hit(variant: u64) -> Vec<f32> {
    let mut rng = Rng(0x417 + variant);
    let n = len(if variant == 2 { 0.45 } else { 0.2 });
    let (a, b) = (lp(2500.0), lp(400.0));
    let (mut y1, mut y2, mut phase) = (0.0, 0.0, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = noise(&mut rng);
            y1 += a * (w - y1);
            y2 += b * (y1 - y2);
            // Band-passed noise: the low-pass minus a lower one.
            let thwack = (y1 - y2) * (-t * 40.0).exp() * 3.0;
            let whine = if variant == 2 {
                phase += std::f32::consts::TAU * (3200.0 - 2400.0 * t / 0.45) / RATE as f32;
                phase.sin() * (-t * 6.0).exp() * 0.25 * (t * 40.0).min(1.0)
            } else {
                0.0
            };
            thwack + whine
        })
        .collect()
}

/// A figure's death: two dissonant tones sliding down with a wavering vibrato over a breath of noise.
fn kill() -> Vec<f32> {
    let mut rng = Rng(0xC1DE);
    let n = len(1.6);
    let a = lp(900.0);
    let (mut y, mut p1, mut p2) = (0.0, 0.0f32, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let slide = 1.0 - 0.5 * (t / 1.6);
            let vib = 1.0 + 0.03 * (std::f32::consts::TAU * 6.0 * t).sin();
            p1 += std::f32::consts::TAU * 220.0 * slide * vib / RATE as f32;
            p2 += std::f32::consts::TAU * 233.0 * slide * vib / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let env = (t / 0.05).min(1.0) * (-t * 1.8).exp();
            (p1.sin() + p2.sin() * 0.8 + y * 1.5) * env
        })
        .collect()
}

/// A dog's bark: a short harsh tone falling in pitch, rough with noise; variants differ in pitch.
fn bark(variant: u64) -> Vec<f32> {
    let mut rng = Rng(0xBA4C + variant);
    let n = len(0.22);
    let base = 330.0 + variant as f32 * 60.0;
    let mut phase = 0.0f32;
    let a = lp(2000.0);
    let mut y = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * base * (1.0 - 0.45 * t / 0.22) / RATE as f32;
            // A clipped (square-ish) tone is harsher than a sine.
            let tone = (phase.sin() * 3.0).clamp(-1.0, 1.0) + (phase * 2.0).sin() * 0.4;
            y += a * (noise(&mut rng) - y);
            let env = (t / 0.01).min(1.0) * (-t * 12.0).exp();
            (tone * 0.7 + y * 1.2) * env
        })
        .collect()
}

/// A dog's paw on the ground: a short soft pat with a tiny scratch of claws; variants differ in tone.
fn paw(variant: u64) -> Vec<f32> {
    let mut rng = Rng(0x9A3 + variant);
    let n = len(0.06);
    let a = lp(900.0 + variant as f32 * 250.0);
    let mut y = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = noise(&mut rng);
            y += a * (w - y);
            let claw = if t < 0.004 { w * 0.3 } else { 0.0 };
            y * (-t * 70.0).exp() * 2.0 + claw
        })
        .collect()
}

/// A bite: a low snarl and a snap of teeth.
fn bite() -> Vec<f32> {
    let mut rng = Rng(0xB17E);
    let n = len(0.35);
    let a = lp(600.0);
    let (mut y, mut phase) = (0.0, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * (120.0 + 30.0 * (t * 40.0).sin()) / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let snarl = (phase.sin() * 0.6 + y * 2.0) * (-t * 6.0).exp();
            let snap = if (0.12..0.125).contains(&t) {
                noise(&mut rng) * 2.0
            } else {
                0.0
            };
            snarl + snap
        })
        .collect()
}

/// A dog's death yelp: a high whine sliding down.
fn yelp() -> Vec<f32> {
    let n = len(0.5);
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * (1100.0 - 700.0 * t / 0.5) / RATE as f32;
            let env = (t / 0.01).min(1.0) * (-t * 5.0).exp();
            ((phase.sin() * 2.0).clamp(-1.0, 1.0) * 0.7 + (phase * 0.5).sin() * 0.3) * env
        })
        .collect()
}

/// The player hurt: a short low grunt.
fn hurt() -> Vec<f32> {
    let mut rng = Rng(0x4C27);
    let n = len(0.25);
    let a = lp(700.0);
    let (mut y, mut phase) = (0.0, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * (150.0 - 50.0 * t / 0.25) / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let env = (t / 0.02).min(1.0) * (-t * 9.0).exp();
            ((phase.sin() * 1.5).clamp(-1.0, 1.0) * 0.7 + y * 1.0) * env
        })
        .collect()
}

/// The flashlight switch: a small plastic click.
fn switch() -> Vec<f32> {
    let mut rng = Rng(0x5117);
    click(&mut rng, len(0.04), 0.0, 3500.0)
}

/// A stranger's whistle: two bright notes, the second sliding up.
fn whistle() -> Vec<f32> {
    let n = len(0.7);
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let (hz, start) = if t < 0.25 {
                (1900.0, 0.0)
            } else {
                (2000.0 + 900.0 * ((t - 0.3) / 0.4).clamp(0.0, 1.0), 0.3)
            };
            phase += std::f32::consts::TAU * hz / RATE as f32;
            let k = t - start;
            let env = if (0.25..0.3).contains(&t) {
                0.0
            } else {
                (k / 0.02).min(1.0) * (1.0 - k / if start > 0.0 { 0.4 } else { 0.25 }).max(0.0)
            };
            phase.sin() * env
        })
        .collect()
}

/// A blast (1.6 s): a crack of white noise, a roar of low-passed noise and a boom sliding down from 70 Hz,
/// with a crackle of debris in the tail.
fn boom() -> Vec<f32> {
    let mut rng = Rng(0xB00F);
    let n = len(1.6);
    let (a, b) = (lp(1800.0), lp(220.0));
    let (mut y1, mut y2, mut phase) = (0.0, 0.0, 0.0f32);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = noise(&mut rng);
            y1 += a * (w - y1);
            y2 += b * (w - y2);
            let crack = if t < 0.006 { w * 1.5 } else { 0.0 };
            phase += std::f32::consts::TAU * (70.0 - 40.0 * (t / 1.6)) / RATE as f32;
            let crackle = if rng.unit() < 0.002 * (-t * 2.0).exp() {
                noise(&mut rng) * 0.6
            } else {
                0.0
            };
            crack
                + y1 * (-t * 9.0).exp() * 1.4
                + y2 * (-t * 2.5).exp() * 3.0
                + phase.sin() * (t / 0.01).min(1.0) * (-t * 3.0).exp() * 1.1
                + crackle
        })
        .collect()
}

/// A collapse (2.5 s): deep low-passed noise swelling and fading, with a slow 35 Hz throb.
fn rumble() -> Vec<f32> {
    let mut rng = Rng(0x2B1E);
    let n = len(2.5);
    let a = lp(120.0);
    let mut y = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let env = (t / 0.3).min(1.0) * (-(t - 0.3).max(0.0) * 1.6).exp();
            let throb = (std::f32::consts::TAU * 35.0 * t).sin() * 0.4;
            (y * 4.0 + throb) * env
        })
        .collect()
}

/// Thunder (4 s): a sharp crack of noise, then a deep rolling rumble with slow swells.
fn thunder() -> Vec<f32> {
    let mut rng = Rng(0x0007_4D3E);
    let n = len(4.0);
    let (a, b) = (lp(2500.0), lp(90.0));
    let (mut y1, mut y2) = (0.0, 0.0);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = noise(&mut rng);
            y1 += a * (w - y1);
            y2 += b * (w - y2);
            let crack = y1 * (-t * 12.0).exp() * 1.2;
            let swell = 0.6 + 0.4 * (std::f32::consts::TAU * 0.7 * t).sin();
            let roll = y2 * 6.0 * (t / 0.15).min(1.0) * (-t * 0.9).exp() * swell;
            crack + roll
        })
        .collect()
}

/// A seamless loop of `secs` from samples made by `f`: the end cross-faded into the start.
fn seamless(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = len(secs);
    let mut s: Vec<f32> = (0..n).map(|i| f(i as f32 / RATE as f32)).collect();
    let fade = len(0.2);
    for i in 0..fade {
        let k = i as f32 / fade as f32;
        let tail = s[n - fade + i];
        s[i] = s[i] * k + tail * (1.0 - k);
    }
    s.truncate(n - fade);
    s
}

/// Rain loop (3 s): a hiss of band-passed noise with a patter of soft drops.
fn rain_loop() -> Vec<f32> {
    let mut rng = Rng(0x02A1_4100);
    let (hi, lo) = (lp(6000.0), lp(800.0));
    let (mut y1, mut y2) = (0.0, 0.0);
    seamless(3.0, |_| {
        let w = noise(&mut rng);
        y1 += hi * (w - y1);
        y2 += lo * (w - y2);
        let drop = if rng.unit() < 0.0015 {
            noise(&mut rng) * 0.8
        } else {
            0.0
        };
        (y1 - y2) * 1.5 + drop
    })
}

/// Wind loop (4 s): low-passed noise swelling and easing in slow gusts (whole cycles per loop).
fn wind_loop() -> Vec<f32> {
    let mut rng = Rng(0x0001_D100);
    let a = lp(400.0);
    let mut y = 0.0;
    seamless(4.0, |t| {
        y += a * (noise(&mut rng) - y);
        let gust = 0.55 + 0.45 * (std::f32::consts::TAU * 0.25 * t).sin();
        y * 3.0 * gust
    })
}

/// Engine loop (1 s, seamless): a 50 Hz hum with harmonics (whole cycles per loop) and a low rumble,
/// cross-faded at the seam.
fn engine() -> Vec<f32> {
    let mut rng = Rng(0xE061);
    let n = len(1.0);
    let a = lp(180.0);
    let mut y = 0.0;
    let mut s: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            y += a * (noise(&mut rng) - y);
            let tau = std::f32::consts::TAU;
            (tau * 50.0 * t).sin() * 0.6
                + (tau * 100.0 * t).sin() * 0.3
                + (tau * 150.0 * t).sin() * 0.15
                + y * 2.0
        })
        .collect();
    let fade = len(0.05);
    for i in 0..fade {
        let k = i as f32 / fade as f32;
        let tail = s[n - fade + i];
        s[i] = s[i] * k + tail * (1.0 - k);
    }
    s.truncate(n - fade);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weather loops: silent in clear weather, the rain for rain and storm, the wind for snow and storm,
    /// louder the stronger, a third under a roof; the volume setting halves as designed.
    #[test]
    fn weather_loops_follow_the_weather() {
        use crate::weather::{Kind, Weather};
        let w = |kind, strength| Weather { kind, strength };
        assert_eq!(loop_volume(true, &Weather::default(), false), 0.0);
        assert_eq!(loop_volume(false, &Weather::default(), false), 0.0);
        assert!(loop_volume(true, &w(Kind::Rain, 1.0), false) > 0.0);
        assert_eq!(loop_volume(false, &w(Kind::Rain, 1.0), false), 0.0);
        assert_eq!(loop_volume(true, &w(Kind::Snow, 1.0), false), 0.0);
        assert!(loop_volume(false, &w(Kind::Snow, 1.0), false) > 0.0);
        let storm = w(Kind::Storm, 3.0);
        assert!(loop_volume(true, &storm, false) > loop_volume(true, &w(Kind::Storm, 1.0), false));
        let inside = loop_volume(true, &storm, true);
        assert!((inside * 3.0 - loop_volume(true, &storm, false)).abs() < 1e-6);
        assert_eq!(HALF_VOLUME * 2.0, 1.0);
    }

    /// Every synthesized sound has samples, no NaN or infinity, and peaks at 0.9 after normalizing.
    #[test]
    fn synth_sounds_are_sane() {
        let all = [
            step(0),
            step(3),
            shot(),
            dry_fire(),
            reload(),
            hit(0),
            hit(2),
            kill(),
            bark(1),
            paw(2),
            bite(),
            yelp(),
            hurt(),
            switch(),
            boom(),
            rumble(),
            thunder(),
            rain_loop(),
            wind_loop(),
            engine(),
        ];
        for s in all {
            assert!(!s.is_empty());
            assert!(s.iter().all(|x| x.is_finite()));
            let n = normalize(s, 0.9);
            let peak = n.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!((peak - 0.9).abs() < 1e-4);
        }
    }
}
