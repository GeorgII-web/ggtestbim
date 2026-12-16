//! Flashlight on F: a box torch in the left hand (the pistol's mirror, coming into the view from its bottom-left
//! border, shown while it is on and the optic is down) with a wide spot light just ahead of its lens that points
//! along the view and fills it to the screen's borders; the pistol is behind the lamp, so it is never lit. It
//! makes the player easier to spot:
//! `Exposure` is how far the player is noticed in a line of sight (daylight 25 m, night 12 m,
//! on a rope at least 60 m, flashlight on at least 70 m; crouching halves it); dogs see `DOG_SIGHT` times
//! farther, rivals `SIGHT_FACTOR` times. Its colour (`world::WorldLook::flashlight`, warm white as designed) and brightness
//! (`Knob::FlashBright`) follow the settings at once; its range is `Knob::Flashlight` (`tuning`).

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::daylight::{DayTime, sun_height};
use crate::player::Player;
use crate::sound::{Sfx, SoundQueue};

pub struct FlashlightPlugin;

/// How far the beam reaches as designed (m; times `Knob::Flashlight`): a light costs every pixel it reaches.
pub(crate) const BEAM: f32 = 45.0;

impl Plugin for FlashlightPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Exposure(DAY_RANGE()))
            .insert_resource(Flashlight(false))
            .add_systems(PostStartup, setup_flashlight)
            .add_systems(Update, (toggle, follow, expose, show));
    }
}

#[allow(non_snake_case)]
#[inline]
fn DAY_RANGE() -> f32 {
    crate::params::get(crate::params::FLASHLIGHT_DAY_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn NIGHT_RANGE() -> f32 {
    crate::params::get(crate::params::FLASHLIGHT_NIGHT_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn LIGHT_RANGE() -> f32 {
    crate::params::get(crate::params::FLASHLIGHT_LIGHT_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn ROPE_RANGE() -> f32 {
    crate::params::get(crate::params::FLASHLIGHT_ROPE_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn LUMENS() -> f32 {
    crate::params::get(crate::params::FLASHLIGHT_LUMENS)
}
/// How far (m) the player is noticed right now (before the dogs' and rivals' factors).
#[derive(Resource)]
pub struct Exposure(pub f32);

/// Whether the flashlight is on.
#[derive(Resource)]
pub struct Flashlight(pub bool);

#[derive(Component)]
struct Lamp;

/// The torch model in the left hand (a child of the camera).
#[derive(Component)]
struct Torch;

/// The torch's lens: it glows in the beam's colour while the lamp is on.
#[derive(Component)]
struct Lens(Handle<StandardMaterial>);

/// The torch head's rest in camera space (x right, y up, -z forward): left and a little lower than the pistol
/// (`weapon::REST`); the body runs back, down and out from it, so it leaves the view through its bottom border.
const HAND: Vec3 = Vec3::new(-0.17, -0.19, -0.42);
/// The body's tilt down (rad, its tail lower) and out (its tail to the left).
const TILT: f32 = 0.25;
const OUT: f32 = -0.15;
/// The torch's parts, local to the head's centre along -z: the head, the lens on its front, the body behind it.
const HEAD: Vec3 = Vec3::new(0.05, 0.05, 0.06);
const LENS: Vec3 = Vec3::new(0.04, 0.04, 0.004);
const BODY: Vec3 = Vec3::new(0.036, 0.036, 0.3);
/// The lamp's place ahead of the lens, local to the head.
const LAMP: Vec3 = Vec3::new(0.0, 0.0, -0.04);
/// The beam's full brightness and its edge (rad from the view's direction): wide enough to reach the screen's
/// corners on the ground a step ahead, short of the pistol (about 90 degrees from the lamp).
const INNER: f32 = 1.05;
const OUTER: f32 = 1.25;

/// The torch's turn in camera space.
fn hand_turn() -> Quat {
    Quat::from_rotation_y(OUT) * Quat::from_rotation_x(TILT)
}

/// The flashlight's designed colour.
const WHITE: Color = Color::srgb(1.0, 0.95, 0.85);

/// The lamp's brightness when on: the designed lumens times the brightness setting.
fn lumens(t: &crate::tuning::Tuning) -> f32 {
    LUMENS() * t.get(crate::tuning::Knob::FlashBright)
}

/// The colour and brightness settings, and the lamp switched by a command, applied on a change; the lens glows
/// in the lamp's colour while it is on.
fn follow(
    tuning: Res<crate::tuning::Tuning>,
    on: Res<Flashlight>,
    mut lamp: Single<&mut SpotLight, With<Lamp>>,
    lens: Single<&Lens>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !tuning.is_changed() && !on.is_changed() {
        return;
    }
    let color = tuning.world.flashlight.unwrap_or(WHITE);
    let intensity = if on.0 { lumens(&tuning) } else { 0.0 };
    if lamp.color != color || lamp.intensity != intensity {
        lamp.color = color;
        lamp.intensity = intensity;
    }
    if let Some(mut m) = materials.get_mut(&lens.0) {
        let l = color.to_linear();
        let glow = if on.0 { 8.0 } else { 0.0 };
        m.base_color = if on.0 { color } else { GLASS };
        m.emissive = LinearRgba::rgb(l.red * glow, l.green * glow, l.blue * glow);
    }
}

/// The torch is in hand while the lamp is on, and down while the optic is up (the lamp stays on).
fn show(
    on: Res<Flashlight>,
    optic: Res<crate::optic::Optic>,
    mut torch: Single<&mut Visibility, With<Torch>>,
) {
    let v = if on.0 && !optic.on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if **torch != v {
        **torch = v;
    }
}

/// The lens's colour while the lamp is off.
const GLASS: Color = Color::srgb(0.25, 0.27, 0.3);

fn setup_flashlight(
    mut commands: Commands,
    camera: Single<Entity, With<Player>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // The torch: three boxes, a dark body, a wider head and its lens.
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let metal = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.07, 0.08),
        metallic: 0.6,
        perceptual_roughness: 0.45,
        ..default()
    });
    let lens = materials.add(StandardMaterial {
        base_color: GLASS,
        ..default()
    });
    let part = |z: f32, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_xyz(0.0, 0.0, z).with_scale(size),
            NotShadowCaster,
        )
    };
    let torch = commands
        .spawn((
            Transform::from_translation(HAND).with_rotation(hand_turn()),
            Visibility::Hidden,
            Torch,
        ))
        .with_children(|c| {
            c.spawn(part(0.0, HEAD, &metal));
            c.spawn((
                part(-(HEAD.z + LENS.z) / 2.0, LENS, &lens),
                Lens(lens.clone()),
            ));
            c.spawn(part((HEAD.z + BODY.z) / 2.0, BODY, &metal));
        })
        .id();
    commands.entity(*camera).add_child(torch);
    let lamp = commands
        .spawn((
            SpotLight {
                intensity: 0.0,
                range: BEAM,
                color: WHITE,
                inner_angle: INNER,
                outer_angle: OUTER,
                shadow_maps_enabled: false,
                ..default()
            },
            // Ahead of the torch's lens, pointing along the view (a sibling of the torch, so the lamp stays on
            // while the torch is down for the optic).
            Transform::from_translation(HAND + hand_turn() * LAMP),
            Lamp,
        ))
        .id();
    commands.entity(*camera).add_child(lamp);
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    tuning: Res<crate::tuning::Tuning>,
    mut on: ResMut<Flashlight>,
    mut lamp: Single<&mut SpotLight, With<Lamp>>,
    mut sound: ResMut<SoundQueue>,
) {
    if keys.just_pressed(KeyCode::KeyF) {
        on.0 = !on.0;
        lamp.intensity = if on.0 { lumens(&tuning) } else { 0.0 };
        sound.play(Sfx::Switch, None, 0.5);
    }
}

fn expose(
    day: Res<DayTime>,
    on: Res<Flashlight>,
    player: Single<&Player>,
    mut exposure: ResMut<Exposure>,
) {
    let h = sun_height(day.hour);
    let light = ((h + 0.1) / 0.35).clamp(0.0, 1.0);
    let mut range = NIGHT_RANGE() + (DAY_RANGE() - NIGHT_RANGE()) * light;
    if player.crouched() {
        range *= 0.5;
    }
    if player.rope.is_some() {
        range = range.max(ROPE_RANGE());
    }
    if on.0 {
        range = range.max(LIGHT_RANGE());
    }
    exposure.0 = range;
}
