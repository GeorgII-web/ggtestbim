//! Flashlight on F: a spot light from the camera, for the night. It makes the player easier to spot:
//! `Exposure` is how far the player is noticed in a line of sight (daylight 25 m, night 12 m,
//! on a rope at least 60 m, flashlight on at least 70 m; crouching halves it); dogs see `DOG_SIGHT` times
//! farther, rivals `SIGHT_FACTOR` times. Its colour (`world::WorldLook::flashlight`, warm white as designed) and brightness
//! (`Knob::FlashBright`) follow the settings at once; its range is `Knob::Flashlight` (`tuning`).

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
            .add_systems(Update, (toggle, follow, expose));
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

/// The flashlight's designed colour.
const WHITE: Color = Color::srgb(1.0, 0.95, 0.85);

/// The lamp's brightness when on: the designed lumens times the brightness setting.
fn lumens(t: &crate::tuning::Tuning) -> f32 {
    LUMENS() * t.get(crate::tuning::Knob::FlashBright)
}

/// The colour and brightness settings, and the lamp switched by a command, applied on a change.
fn follow(
    tuning: Res<crate::tuning::Tuning>,
    on: Res<Flashlight>,
    mut lamp: Single<&mut SpotLight, With<Lamp>>,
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
}

fn setup_flashlight(mut commands: Commands, camera: Single<Entity, With<Player>>) {
    let lamp = commands
        .spawn((
            SpotLight {
                intensity: 0.0,
                range: BEAM,
                color: WHITE,
                inner_angle: 0.25,
                outer_angle: 0.45,
                shadow_maps_enabled: false,
                ..default()
            },
            // Slightly right and below the eye, pointing along the view (-z).
            Transform::from_xyz(0.15, -0.15, 0.0),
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
