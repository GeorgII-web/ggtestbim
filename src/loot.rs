//! Weapons lying in the streets to find and take (`LootPlugin`). Each newly generated chunk
//! (`Level::new_chunks`) gets weapons by its own seed: `PER_CHUNK` × the setting (`Knob::Loot`, 0–4, 1 as
//! designed; the whole part always, the fraction by a roll), each a new one from the weapon generator
//! (`arsenal::random_weapon`: a random preset, rarity, numbers, traits, colours and name) on a street of the
//! chunk, on whatever is there (the street, a bridge, a pit's floor).
//! A weapon lying floats and turns as a small model of itself (body, barrels, grip and glow strip; a blade for
//! melee) under a thin beacon of its rarity's colour (`Rarity::color`), seen from afar, with a light of its
//! glow within `LIGHT_RANGE`; the radar shows it as a dot of the rarity's colour. Walking into one (within the
//! artifacts' pick distance) takes it (`Arsenal::take_found`): it goes in hand and the watch tells what it is
//! ("You found a rare keen shotgun: explosive. Key 3."); with `arsenal::MOST_WEAPONS` carried the one in hand
//! is dropped there instead, taken again only after the player stepped away. Removed with their chunk (a
//! revisited area is new, with new weapons), on a rebuilt city and on a new world (N). The weapon a fallen
//! player took lies where it fell (`WeaponDrops`); other players take weapons stronger than theirs (`rivals`). None lie in a scripted
//! run unless the script changed the setting.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::arsenal::{Found, Rarity, Shot, WField, random_weapon};
use crate::level::{CHUNK, Level, PITCH, Rng};
use crate::player::{Player, PlayerSet};
use crate::sound::{Sfx, SoundQueue};
use crate::tuning::{Knob, Tuning};

pub struct LootPlugin;

impl Plugin for LootPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponDrops>()
            .add_systems(Startup, setup_loot)
            .add_systems(
                Update,
                (cleanup, spawn_loot, float_and_take)
                    .chain()
                    .after(PlayerSet),
            );
    }
}

/// Weapons per newly generated chunk with the setting at 1.
const PER_CHUNK: f32 = 0.5;
/// Its light is on within this distance of the player, m.
const LIGHT_RANGE: f32 = 25.0;
/// The beacon's height over the weapon, m.
const BEACON: f32 = 6.0;
/// How far the model is drawn larger than a weapon in hand.
const SCALE: f32 = 1.5;
/// Mixed into a chunk's seed, so the weapons do not repeat the level's own draws.
const SALT: u64 = 0x5EED_10A7_0000_0001;

/// A weapon lying in the world.
#[derive(Component)]
pub(crate) struct Pickup {
    found: Found,
    pub(crate) base: Vec3,
    phase: f32,
    /// The world rebuild it belongs to (`Level::epoch`).
    epoch: u32,
    /// Dropped by the player: taken only after the player was away, and told as taken back.
    dropped: bool,
    wait: bool,
}

impl crate::destruction::Lying for Pickup {
    const LIFT: f32 = 0.9;
    fn base(&mut self) -> &mut Vec3 {
        &mut self.base
    }
    fn place(&self) -> Vec3 {
        self.base
    }
}

impl Pickup {
    pub(crate) fn rarity(&self) -> Rarity {
        self.found.rarity
    }

    pub(crate) fn name(&self) -> &str {
        &self.found.weapon.name
    }

    /// The weapon lying here, its rarity and traits (another player takes it, `rivals`).
    pub(crate) fn found(&self) -> &Found {
        &self.found
    }
}

/// Weapons dropped by fallen players (`rivals::die`), laid where they fell next frame.
#[derive(Resource, Default)]
pub(crate) struct WeaponDrops(pub(crate) Vec<(Found, Vec3)>);

#[derive(Resource)]
struct LootAssets {
    cube: Handle<Mesh>,
    /// The beacons' materials by rarity.
    beacons: [Handle<StandardMaterial>; 4],
    wood: Handle<StandardMaterial>,
}

fn setup_loot(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let beacons = [
        Rarity::Common,
        Rarity::Rare,
        Rarity::Epic,
        Rarity::Legendary,
    ]
    .map(|r| materials.add(glowing(r.color(), 4.0)));
    commands.insert_resource(LootAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        beacons,
        wood: materials.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.2, 0.1),
            perceptual_roughness: 0.9,
            ..default()
        }),
    });
}

/// An unlit material that glows in this colour.
fn glowing(c: Color, strength: f32) -> StandardMaterial {
    let l = c.to_linear();
    StandardMaterial {
        base_color: c,
        emissive: LinearRgba::rgb(l.red, l.green, l.blue) * strength,
        unlit: true,
        ..default()
    }
}

fn cleanup(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    loot: Query<(Entity, &Pickup)>,
) {
    for (e, p) in &loot {
        if keys.just_pressed(KeyCode::KeyN) || !level.loaded(p.base) || p.epoch != level.epoch {
            commands.entity(e).despawn();
        }
    }
}

/// How many weapons a new chunk gets with the setting at `factor`: the whole part always, the fraction by
/// the roll 0..1.
pub(crate) fn how_many(factor: f32, roll: f32) -> usize {
    let n = factor.max(0.0) * PER_CHUNK;
    n.floor() as usize + usize::from(roll < n.fract())
}

/// A random place on one of the chunk's streets (they run at whole `PITCH`es, `CHUNK` of each way per
/// chunk), 4 m clear of its ends and off the middle by up to 2.5 m: x and z.
pub(crate) fn street_place(c: IVec2, rng: &mut Rng) -> Vec2 {
    let size = CHUNK as f32 * PITCH;
    let origin = c.as_vec2() * size;
    let line = rng.below(CHUNK as u32) as f32 * PITCH;
    let along = rng.range(4.0, size - 4.0);
    let across = line + rng.range(-2.5, 2.5);
    if rng.chance(0.5) {
        origin + Vec2::new(along, across)
    } else {
        origin + Vec2::new(across, along)
    }
}

fn spawn_loot(
    mut commands: Commands,
    mut level: ResMut<Level>,
    assets: Res<LootAssets>,
    tuning: Res<Tuning>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if level.new_chunks.is_empty() {
        return;
    }
    let chunks = std::mem::take(&mut level.new_chunks);
    let factor = tuning.get(Knob::Loot);
    if crate::script::on() && factor == Knob::Loot.default_value() {
        return;
    }
    for (c, seed) in chunks {
        let mut rng = Rng(seed ^ SALT);
        for _ in 0..how_many(factor, rng.unit()) {
            let at = street_place(c, &mut rng);
            let found = random_weapon(&mut rng, &[]);
            let top = Vec3::new(at.x, 120.0, at.y);
            let Some((t, normal)) = level.raycast(top, Vec3::NEG_Y, 260.0) else {
                continue;
            };
            if normal.y < 0.5 {
                continue;
            }
            let base = top - Vec3::Y * (t - 0.9);
            spawn_pickup(
                &mut commands,
                &assets,
                &mut materials,
                (found, base, level.epoch, false),
            );
        }
    }
}

/// A weapon lying at `base` (0.9 m over the ground): its model, beacon and light.
fn spawn_pickup(
    commands: &mut Commands,
    assets: &LootAssets,
    materials: &mut Assets<StandardMaterial>,
    (found, base, epoch, dropped): (Found, Vec3, u32, bool),
) {
    let w = &found.weapon;
    let body = materials.add(StandardMaterial {
        base_color: w.color,
        metallic: 0.6,
        perceptual_roughness: 0.45,
        ..default()
    });
    let glow = materials.add(glowing(w.glow, 6.0));
    let (len, thick) = (
        w.get(WField::Length).min(2.5) * SCALE,
        w.get(WField::Thickness).min(2.5) * SCALE,
    );
    // Parts: size, place, material.
    let mut parts: Vec<(Vec3, Vec3, Handle<StandardMaterial>)> = Vec::new();
    if w.shot == Shot::Melee {
        parts.push((
            Vec3::new(0.05, 0.12 * thick, 0.6 * len),
            Vec3::new(0.0, 0.0, -0.3 * len),
            body.clone(),
        ));
        parts.push((
            Vec3::new(0.06, 0.06, 0.3 * SCALE),
            Vec3::new(0.0, 0.0, 0.15 * SCALE),
            assets.wood.clone(),
        ));
    } else {
        let size = Vec3::new(0.12 * thick, 0.14 * thick, 0.45 * len);
        parts.push((size, Vec3::ZERO, body.clone()));
        parts.push((
            Vec3::new(0.07 * SCALE, 0.18 * SCALE, 0.08 * SCALE),
            Vec3::new(0.0, -0.12 * thick, 0.12 * len),
            body.clone(),
        ));
        parts.push((
            Vec3::new(size.x + 0.01, 0.025, size.z * 0.7),
            Vec3::new(0.0, size.y / 2.0, 0.0),
            glow.clone(),
        ));
        let n = w.count(WField::Barrels).clamp(1, 6);
        for i in 0..n {
            let x = (i as f32 - (n - 1) as f32 / 2.0) * 0.06 * thick;
            parts.push((
                Vec3::new(0.045 * thick, 0.045 * thick, 0.3 * len),
                Vec3::new(x, 0.02 * thick, -(size.z + 0.3 * len) / 2.0),
                body.clone(),
            ));
        }
    }
    let phase = (base.x * 1.3 + base.z * 0.7).rem_euclid(std::f32::consts::TAU);
    let beacon = assets.beacons[found.rarity as usize].clone();
    let light = w.glow;
    let cube = assets.cube.clone();
    commands
        .spawn((
            Transform::from_translation(base),
            Visibility::default(),
            Pickup {
                found,
                base,
                phase,
                epoch,
                dropped,
                wait: dropped,
            },
        ))
        .with_children(|c| {
            for (size, at, mat) in parts {
                c.spawn((
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_translation(at).with_scale(size),
                ));
            }
            c.spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(beacon),
                Transform::from_translation(Vec3::Y * (BEACON / 2.0 + 0.3))
                    .with_scale(Vec3::new(0.08, BEACON, 0.08)),
                NotShadowCaster,
            ));
            c.spawn((
                PointLight {
                    color: light,
                    intensity: 60_000.0,
                    range: 6.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Visibility::Hidden,
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn float_and_take(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&Player>,
    mut loot: Query<(Entity, &mut Pickup, &mut Transform, &Children)>,
    mut lights: Query<&mut Visibility, With<PointLight>>,
    mut tuning: ResMut<Tuning>,
    mut news: ResMut<crate::watch::News>,
    mut sound: ResMut<SoundQueue>,
    (assets, mut materials, level, mut drops): (
        Res<LootAssets>,
        ResMut<Assets<StandardMaterial>>,
        Res<Level>,
        ResMut<WeaponDrops>,
    ),
) {
    let t = time.elapsed_secs();
    let body = player.feet() + Vec3::Y * 0.9;
    let pick = crate::params::get(crate::params::ARTIFACTS_PICK);
    let mut dropped: Vec<(Found, Vec3)> = Vec::new();
    for (e, mut p, mut tf, children) in &mut loot {
        let d = p.base.distance(body);
        if p.wait && d > pick + 1.5 {
            p.wait = false;
        }
        if !player.dead && !p.wait && d < pick {
            commands.entity(e).despawn();
            let back = tuning.arsenal.take_found(p.found.weapon.clone());
            let now = tuning.arsenal.equipped_name().to_string();
            news.0.push(if p.dropped {
                let key = p.found.weapon.count(WField::Slot);
                format!("You took the {now} again. Key {key}.")
            } else {
                p.found.told(&now, back.as_ref().map(|b| b.name.as_str()))
            });
            if let Some(old) = back {
                dropped.push((
                    Found {
                        weapon: old,
                        rarity: Rarity::Common,
                        traits: Vec::new(),
                    },
                    p.base,
                ));
            }
            sound.play(Sfx::Switch, None, 0.8);
            continue;
        }
        tf.translation = p.base + Vec3::Y * (0.15 * (t * 1.6 + p.phase).sin());
        tf.rotation = Quat::from_rotation_y(t * 0.9 + p.phase);
        let near = d < LIGHT_RANGE;
        for c in children.iter() {
            if let Ok(mut vis) = lights.get_mut(c) {
                let want = if near {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if *vis != want {
                    *vis = want;
                }
            }
        }
    }
    for (found, base) in dropped {
        spawn_pickup(
            &mut commands,
            &assets,
            &mut materials,
            (found, base, level.epoch, true),
        );
    }
    for (found, base) in drops.0.drain(..) {
        spawn_pickup(
            &mut commands,
            &assets,
            &mut materials,
            (found, base, level.epoch, false),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half a weapon per chunk as designed (one by the roll, or none), none at 0, two at 4.
    #[test]
    fn weapons_per_chunk() {
        assert_eq!(how_many(1.0, 0.3), 1);
        assert_eq!(how_many(1.0, 0.7), 0);
        assert_eq!(how_many(0.0, 0.0), 0);
        assert_eq!(how_many(4.0, 0.99), 2);
        assert_eq!(how_many(3.0, 0.4), 2);
    }

    /// Every place is on a street of its own chunk: within 2.5 m of a street's middle line, 4 m clear of
    /// the chunk's edges along it.
    #[test]
    fn weapons_lie_in_the_streets() {
        let size = CHUNK as f32 * PITCH;
        let mut rng = Rng(9);
        for c in [IVec2::new(0, 0), IVec2::new(-3, 2), IVec2::new(5, -7)] {
            for _ in 0..200 {
                let p = street_place(c, &mut rng);
                let local = p - c.as_vec2() * size;
                let off = |v: f32| (v - (v / PITCH).round() * PITCH).abs();
                assert!(off(local.x) <= 2.5 || off(local.y) <= 2.5, "{p}");
                assert!(
                    local.min_element() >= -2.5 && local.max_element() <= size,
                    "{p}"
                );
            }
        }
    }
}
