//! Anomaly artifacts at the bottom of the pits: glowing crystals that float, turn and pulse, each with a
//! violet light (on only within `LIGHT_RANGE` of the player). Walking into one (within `PICK`) takes it;
//! the count is shown under the clock; they are the ammo of the artifact gun (weapon 2). Removed with their
//! chunk and on a new world (N).
//! The settings: how many lie in a new pit (`Knob::ArtifactCount`, a factor 0-4 on the pit's own 1-4:
//! `copies`, the extra ones float around the first) and their colour (`world::WorldLook::artifacts`, violet as
//! designed: the shared glow material changes in place, the lights follow at once).
//! Artifacts on call (`calls::Calls`): dropped on the ground in front of the player (`spawn_artifacts`), the
//! living ones and where they lie noted for the calls and the teleports. Those a fallen player carried fall
//! out where it lies (`ArtifactDrops`). `Taken` counts every artifact the
//! player took (also those a fallen player dropped), for the rules of a game.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::level::Level;
use crate::player::{Player, PlayerSet};
use crate::sound::{Sfx, SoundQueue};

pub struct ArtifactsPlugin;

impl Plugin for ArtifactsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Found(0))
            .init_resource::<ArtifactDrops>()
            .insert_resource(Taken(0))
            .add_systems(Startup, setup_artifacts)
            .add_systems(
                Update,
                (cleanup, spawn_artifacts, float_and_take)
                    .chain()
                    .after(PlayerSet),
            );
    }
}

#[allow(non_snake_case)]
#[inline]
fn PICK() -> f32 {
    crate::params::get(crate::params::ARTIFACTS_PICK)
}
#[allow(non_snake_case)]
#[inline]
fn LIGHT_RANGE() -> f32 {
    crate::params::get(crate::params::ARTIFACTS_LIGHT_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn LUMENS() -> f32 {
    crate::params::get(crate::params::ARTIFACTS_LUMENS)
}
/// Artifacts the player carries (taken, not yet shot).
#[derive(Resource)]
pub(crate) struct Found(pub(crate) u32);

/// Every artifact the player took since the start (the rules count a round's from it).
#[derive(Resource)]
pub(crate) struct Taken(pub(crate) u32);

/// Artifacts a fallen player carried (`rivals::die`), laid where it fell next frame.
#[derive(Resource, Default)]
pub(crate) struct ArtifactDrops(pub(crate) Vec<Vec3>);

#[derive(Component)]
pub(crate) struct Artifact {
    base: Vec3,
    phase: f32,
    /// The world rebuild it belongs to (`Level::epoch`).
    epoch: u32,
}

impl crate::destruction::Lying for Artifact {
    const LIFT: f32 = 0.9;
    fn base(&mut self) -> &mut Vec3 {
        &mut self.base
    }
    fn place(&self) -> Vec3 {
        self.base
    }
}

#[derive(Component)]
struct FoundText;

#[derive(Resource)]
struct ArtifactAssets {
    mesh: Handle<Mesh>,
    mat: Handle<StandardMaterial>,
}

fn setup_artifacts(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(ArtifactAssets {
        // A cube.
        mesh: meshes.add(Cuboid::new(0.36, 0.36, 0.36)),
        mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.5, 1.0),
            emissive: LinearRgba::rgb(6.0, 2.0, 14.0),
            unlit: true,
            ..default()
        }),
    });
    commands.spawn((
        Text::new("artifacts 0"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.8, 0.65, 1.0)),
        crate::hud::HudPart(crate::tuning::Knob::Corner),
        // At the bottom right, under the ammo count (`weapon`).
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            right: Val::Px(16.0),
            ..default()
        },
        FoundText,
    ));
}

fn cleanup(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    artifacts: Query<(Entity, &Artifact)>,
) {
    for (e, a) in &artifacts {
        if keys.just_pressed(KeyCode::KeyN) || !level.loaded(a.base) || a.epoch != level.epoch {
            commands.entity(e).despawn();
        }
    }
}

/// The designed glow: colour, emission and light colour.
const VIOLET: (Color, LinearRgba, Color) = (
    Color::srgb(0.75, 0.5, 1.0),
    LinearRgba::rgb(6.0, 2.0, 14.0),
    Color::srgb(0.7, 0.45, 1.0),
);

/// The glow for a colour set by the player (None: the designed violet).
fn glow_of(c: Option<Color>) -> (Color, LinearRgba, Color) {
    let Some(c) = c else {
        return VIOLET;
    };
    let l = c.to_linear();
    let peak = l.red.max(l.green).max(l.blue).max(0.05);
    (
        c,
        LinearRgba::rgb(l.red, l.green, l.blue) * (14.0 / peak),
        c,
    )
}

/// The places of the artifacts at one place a pit gave: as many as the setting makes of one (`factor` 0-4:
/// its whole part always, its fraction by `roll` 0..1), the first at the place, the others on a ring of
/// 0.7 m around it.
pub(crate) fn copies(base: Vec3, factor: f32, roll: f32) -> Vec<Vec3> {
    let n = factor.floor() as usize + usize::from(roll < factor.fract());
    (0..n)
        .map(|i| {
            if i == 0 {
                base
            } else {
                let a = i as f32 * std::f32::consts::TAU / 3.0;
                base + Vec3::new(a.cos(), 0.0, a.sin()) * 0.7
            }
        })
        .collect()
}

fn spawn_artifacts(
    mut commands: Commands,
    mut level: ResMut<Level>,
    assets: Res<ArtifactAssets>,
    tuning: Res<crate::tuning::Tuning>,
    mut calls: ResMut<crate::calls::Calls>,
    camera: Single<(&Transform, &Player)>,
    mut drops: ResMut<ArtifactDrops>,
) {
    let epoch = level.epoch;
    // Called ones on the ground in front of the player, floating at the height of a pit's.
    let (_, orders) = calls.take(crate::calls::Thing::Artifacts);
    let (camera, player) = *camera;
    let n: u32 = orders.iter().map(|o| o.0).sum();
    let called: Vec<Vec3> = crate::calls::places(
        &level,
        player.feet(),
        camera.translation,
        camera.forward().as_vec3(),
        (0..n, 4.0, 1.2, 0.0),
    )
    .into_iter()
    .map(|p| p + Vec3::Y * 0.9)
    .collect();
    let factor = tuning.get(crate::tuning::Knob::ArtifactCount);
    let light = glow_of(tuning.world.artifacts).2;
    let places: Vec<Vec3> = std::mem::take(&mut level.new_artifacts)
        .into_iter()
        .flat_map(|b| {
            // A roll of its own from the place: the level's draws stay those of the design.
            let roll = ((b.x * 12.9898 + b.z * 78.233).sin() * 43758.547)
                .fract()
                .abs();
            if factor == 1.0 {
                vec![b]
            } else {
                copies(b, factor, roll)
            }
        })
        .chain(called)
        .chain(drops.0.drain(..))
        .collect();
    for base in places {
        let phase = (base.x * 1.7 + base.z * 0.9).rem_euclid(std::f32::consts::TAU);
        commands.spawn((
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.mat.clone()),
            Transform::from_translation(base),
            NotShadowCaster,
            Artifact { base, phase, epoch },
            children![(
                PointLight {
                    color: light,
                    intensity: LUMENS(),
                    range: 12.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Visibility::Hidden,
            )],
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn float_and_take(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&Player>,
    mut artifacts: Query<(Entity, &Artifact, &mut Transform, &Children)>,
    mut lights: Query<(&mut PointLight, &mut Visibility)>,
    mut found: ResMut<Found>,
    mut text: Single<&mut Text, With<FoundText>>,
    mut sound: ResMut<SoundQueue>,
    (tuning, assets, mut materials): (
        Res<crate::tuning::Tuning>,
        Res<ArtifactAssets>,
        ResMut<Assets<StandardMaterial>>,
    ),
    (mut taken, mut calls): (ResMut<Taken>, ResMut<crate::calls::Calls>),
) {
    calls.lying.clear();
    let t = time.elapsed_secs();
    let (base, glow, light) = glow_of(tuning.world.artifacts);
    if tuning.is_changed()
        && materials
            .get(&assets.mat)
            .is_some_and(|m| m.base_color != base || m.emissive != glow)
        && let Some(mut m) = materials.get_mut(&assets.mat)
    {
        m.base_color = base;
        m.emissive = glow;
    }
    let text_now = format!("artifacts {}", found.0);
    if text.0 != text_now {
        text.0 = text_now;
    }
    let body = player.feet() + Vec3::Y * 0.9;
    for (e, a, mut tf, children) in &mut artifacts {
        if !player.dead && a.base.distance(body) < PICK() {
            commands.entity(e).despawn();
            found.0 += 1;
            taken.0 += 1;
            sound.play(Sfx::Switch, None, 0.8);
            continue;
        }
        calls.lying.push(a.base);
        tf.translation = a.base + Vec3::Y * (0.15 * (t * 1.8 + a.phase).sin());
        tf.rotation = Quat::from_rotation_y(t * 1.2 + a.phase) * Quat::from_rotation_x(0.4);
        let near = a.base.distance(body) < LIGHT_RANGE();
        for c in children.iter() {
            if let Ok((mut l, mut vis)) = lights.get_mut(c) {
                l.intensity = LUMENS() * (0.75 + 0.25 * (t * 3.1 + a.phase).sin());
                if l.color != light {
                    l.color = light;
                }
                *vis = if near {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
    }
    let lying = calls.lying.len();
    calls.note(crate::calls::Thing::Artifacts, lying);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pit's place gives as many artifacts as the setting makes: none at 0, one as designed, the whole
    /// part and the fraction by the roll above, the extras on a ring around the first.
    #[test]
    fn artifacts_per_pit() {
        let b = Vec3::new(3.0, -10.0, 4.0);
        assert!(copies(b, 0.0, 0.0).is_empty());
        assert_eq!(copies(b, 1.0, 0.99), vec![b]);
        assert_eq!(copies(b, 2.5, 0.4).len(), 3);
        assert_eq!(copies(b, 2.5, 0.6).len(), 2);
        let four = copies(b, 4.0, 0.0);
        assert_eq!(four.len(), 4);
        assert!(
            four[1..]
                .iter()
                .all(|p| (p.distance(b) - 0.7).abs() < 1e-4 && p.y == b.y)
        );
        assert_eq!(copies(b, 0.5, 0.2).len(), 1);
        assert_eq!(copies(b, 0.5, 0.7).len(), 0);
    }
}
