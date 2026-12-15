//! Light sticks: a click with the light sticks in hand (key 4, `weapon::Throw`) throws a glowing stick along
//! the view (a little upward); it flies under gravity, bounces off walls, comes to rest on the first floor it
//! hits and lights the area around it in green for `LIFE` seconds (fading over the last `FADE`). At most `MAX` lie around; the oldest goes first. Only the
//! `LIT` nearest the player cast light; the others only glow (every light costs every pixel it reaches).
//! The settings: how many may lie (`Knob::StickCount`, 10 as designed, times `MAX` / 10), how bright they
//! glow (`Knob::StickBright`) and their colour (`world::WorldLook::sticks`, green as designed): the glow
//! material changes in place on a change, the lights of the lying sticks follow at once.
//! Sticks on call (`calls::Calls`, `call_sticks`): dropped in front of the player, as many as may lie.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::level::{Level, WorldCut};
use crate::player::Player;
use crate::sound::{Sfx, SoundQueue};

pub struct LightSticksPlugin;

impl Plugin for LightSticksPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_sticks).add_systems(
            Update,
            (throw, call_sticks, fly)
                .chain()
                .after(crate::player::PlayerSet),
        );
    }
}

/// The sticks nearest the player that cast light.
const LIT: usize = 4;
const SPEED: f32 = 13.0;
const UP: f32 = 3.0;
#[allow(non_snake_case)]
#[inline]
fn GRAVITY() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_GRAVITY)
}
#[allow(non_snake_case)]
#[inline]
fn LIFE() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_LIFE)
}
#[allow(non_snake_case)]
#[inline]
fn FADE() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_FADE)
}
#[allow(non_snake_case)]
#[inline]
fn MAX() -> usize {
    crate::params::get(crate::params::LIGHTSTICKS_MAX)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn LUMENS() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_LUMENS)
}
#[allow(non_snake_case)]
#[inline]
fn RANGE() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn LENGTH() -> f32 {
    crate::params::get(crate::params::LIGHTSTICKS_LENGTH)
}
/// The designed glow: the stick's colour and emission, its light's colour.
const GREEN: (Color, LinearRgba, Color) = (
    Color::srgb(0.5, 1.0, 0.5),
    LinearRgba::rgb(40.0, 300.0, 60.0),
    Color::srgb(0.45, 1.0, 0.5),
);

/// The stick's colour, emission and light colour for a colour set by the player (None: the designed green).
pub(crate) fn glow_of(c: Option<Color>) -> (Color, LinearRgba, Color) {
    let Some(c) = c else {
        return GREEN;
    };
    let l = c.to_linear();
    let peak = l.red.max(l.green).max(l.blue).max(0.05);
    (
        c,
        LinearRgba::rgb(l.red, l.green, l.blue) * (300.0 / peak),
        c,
    )
}

/// How many sticks may lie at once: the parameter `MAX` scaled by the setting (10 as designed).
pub(crate) fn most(t: &crate::tuning::Tuning) -> usize {
    (MAX() as f32 * t.get(crate::tuning::Knob::StickCount) / 10.0)
        .round()
        .max(1.0) as usize
}

#[derive(Resource)]
struct StickAssets {
    mesh: Handle<Mesh>,
    glow: Handle<StandardMaterial>,
}

/// A thrown or called light stick (counted by scripts as `sticks`).
#[derive(Component)]
pub(crate) struct Stick {
    vel: Vec3,
    resting: bool,
    age: f32,
}

fn setup_sticks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(StickAssets {
        mesh: meshes.add(Cuboid::new(0.025, 0.025, LENGTH())),
        glow: materials.add(StandardMaterial {
            base_color: Color::srgb(0.5, 1.0, 0.5),
            emissive: LinearRgba::rgb(40.0, 300.0, 60.0),
            unlit: true,
            ..default()
        }),
    });
}

fn throw(
    mut commands: Commands,
    mut throws: MessageReader<crate::weapon::Throw>,
    assets: Res<StickAssets>,
    camera: Single<(&Transform, &Player)>,
    sticks: Query<(Entity, &Stick)>,
    mut sound: ResMut<SoundQueue>,
    tuning: Res<crate::tuning::Tuning>,
) {
    let (camera, player) = *camera;
    let thrown = throws
        .read()
        .filter(|t| t.0 == crate::weapon::Hand::Sticks)
        .count();
    if thrown == 0 || player.dead {
        return;
    }
    // Over the limit: the oldest goes.
    let mut all: Vec<(f32, Entity)> = sticks.iter().map(|(e, s)| (s.age, e)).collect();
    let most = most(&tuning);
    if all.len() >= most {
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, e) in &all[..=all.len() - most] {
            commands.entity(*e).despawn();
        }
    }
    let dir = camera.forward().as_vec3();
    let from = camera.translation + dir * 0.4 - Vec3::Y * 0.2;
    sound.play(Sfx::Switch, None, 0.4);
    commands.spawn((
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(assets.glow.clone()),
        Transform::from_translation(from).looking_to(dir, Vec3::Y),
        NotShadowCaster,
        Stick {
            vel: dir * SPEED + Vec3::Y * UP,
            resting: false,
            age: 0.0,
        },
        children![(
            PointLight {
                color: glow_of(tuning.world.sticks).2,
                intensity: LUMENS() * tuning.get(crate::tuning::Knob::StickBright),
                range: RANGE(),
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, 0.15, 0.0),
        )],
    ));
}

/// Sticks on call drop in front of the player (the oldest lying ones go when more would lie than may); how
/// many live is noted for the calls.
fn call_sticks(
    mut commands: Commands,
    assets: Res<StickAssets>,
    level: Res<Level>,
    camera: Single<(&Transform, &Player)>,
    sticks: Query<(Entity, &Stick)>,
    tuning: Res<crate::tuning::Tuning>,
    mut calls: ResMut<crate::calls::Calls>,
) {
    let (_, orders) = calls.take(crate::calls::Thing::Sticks);
    let (camera, player) = *camera;
    let want: u32 = orders.iter().map(|o| o.0).sum();
    let most = most(&tuning);
    let mut lying: Vec<(f32, Entity)> = sticks.iter().map(|(e, s)| (s.age, e)).collect();
    let made = (want as usize).min(most);
    if lying.len() + made > most {
        lying.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, e) in lying.drain(..lying.len() + made - most) {
            commands.entity(e).despawn();
        }
    }
    let at = crate::calls::places(
        &level,
        player.feet(),
        camera.translation,
        camera.forward().as_vec3(),
        (0..made as u32, 3.0, 1.2, 0.0),
    );
    for p in at {
        commands.spawn((
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.glow.clone()),
            Transform::from_translation(p + Vec3::Y * 0.4),
            NotShadowCaster,
            Stick {
                vel: Vec3::ZERO,
                resting: false,
                age: 0.0,
            },
            children![(
                PointLight {
                    color: glow_of(tuning.world.sticks).2,
                    intensity: LUMENS() * tuning.get(crate::tuning::Knob::StickBright),
                    range: RANGE(),
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 0.15, 0.0),
            )],
        ));
    }
    calls.note(crate::calls::Thing::Sticks, lying.len() + made);
}

/// Flight with bounces until a floor stops it, then the glow fades out at the end of its life. A stick resting
/// where the world changed (its floor cut away) falls again. The colour and brightness settings follow.
#[allow(clippy::too_many_arguments)]
fn fly(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    mut sticks: Query<(Entity, &mut Stick, &mut Transform, &Children)>,
    mut lights: Query<(&mut PointLight, &mut Visibility)>,
    player: Single<&Player>,
    tuning: Res<crate::tuning::Tuning>,
    mut cuts: MessageReader<WorldCut>,
    assets: Res<StickAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs();
    let (base, glow, light) = glow_of(tuning.world.sticks);
    let bright = tuning.get(crate::tuning::Knob::StickBright);
    if tuning.is_changed()
        && materials
            .get(&assets.glow)
            .is_some_and(|m| m.base_color != base || m.emissive != glow)
        && let Some(mut m) = materials.get_mut(&assets.glow)
    {
        m.base_color = base;
        m.emissive = glow;
    }
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    let feet = player.feet();
    let mut near: Vec<(f32, Entity)> = sticks
        .iter()
        .map(|(e, _, tf, _)| (tf.translation.distance_squared(feet), e))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lit: Vec<Entity> = near.iter().take(LIT).map(|n| n.1).collect();
    // The player can make sticks last longer or shorter.
    let life = LIFE() * tuning.get(crate::tuning::Knob::Sticks);
    for (e, mut s, mut tf, children) in &mut sticks {
        s.age += dt;
        if s.age > life || !level.loaded(tf.translation) {
            commands.entity(e).despawn();
            continue;
        }
        let fade = ((life - s.age) / FADE()).min(1.0);
        let shown = if lit.contains(&e) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for c in children.iter() {
            if let Ok((mut l, mut vis)) = lights.get_mut(c) {
                vis.set_if_neq(shown);
                l.intensity = LUMENS() * bright * fade;
                if l.color != light {
                    l.color = light;
                }
            }
        }
        if s.resting && cuts.iter().any(|c| c.near(tf.translation, 0.3)) {
            s.resting = false;
            s.vel = Vec3::ZERO;
        }
        if s.resting {
            continue;
        }
        s.vel.y -= GRAVITY() * dt;
        let step = s.vel * dt;
        let len = step.length();
        if len < 1e-5 {
            continue;
        }
        let dir = step / len;
        match level.raycast(tf.translation, dir, len + 0.02) {
            Some((t, n)) => {
                tf.translation += dir * (t - 0.02).max(0.0);
                if n.y > 0.5 {
                    // On a floor: lie flat along its last direction.
                    s.resting = true;
                    tf.translation += n * 0.013;
                    let flat = Vec3::new(s.vel.x, 0.0, s.vel.z);
                    let along = if flat.length() > 0.01 { flat } else { Vec3::Z };
                    tf.look_to(along, Vec3::Y);
                } else {
                    // Off a wall or ceiling: reflect, losing most of the speed.
                    s.vel = (s.vel - 2.0 * s.vel.dot(n) * n) * 0.35;
                }
            }
            None => {
                tf.translation += step;
                // Tumbles in flight.
                tf.rotate_local_x(dt * 12.0);
            }
        }
    }
}
