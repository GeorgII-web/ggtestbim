//! Supplies lying around to find and take (`SuppliesPlugin`): health packs, ammo boxes, jetpacks, god
//! mode and scope boxes. Each newly generated chunk (`Level::new_supplies`) gets `PER_CHUNK` × the setting
//! (`Knob::Supplies`, 0–4, 1 as designed; the whole part always, the fraction by a roll) by its own seed: in a
//! building (a window or corner spot), at the bottom of a pit, or on a street (`place_kind`); the kind by
//! `kind_of` (health 36 %, ammo 27 %, jetpack 14 %, god mode 13 %, scope 10 %). A supply floats and turns: a box in its
//! kind's colour with a glowing band and a short beacon. Walking into one takes it (`take`): health adds half
//! the full health, an ammo box fills every carried weapon (`weapon::Gun::resupply`), a jetpack lets the
//! player fly for `JETPACK` s (`Player::fly_for`), god mode keeps all damage off for `GOD` s
//! (`Player::god_for`), a scope box adds a module to the optic (`scope::ScopeKit::take`); the watch tells it, the
//! time left shows at the bottom of the screen. The other players go for them too and fight over them
//! (`rivals`; scope boxes they leave). A fallen player's ammo (an ammo box) and the jetpack it
//! still had fall out where it lies (`SupplyDrops`). Removed with their chunk, on a rebuilt city and on a new
//! world (N). None lie in a scripted run unless the script changed the setting.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::level::{Level, Rng, SpotKind};
use crate::player::{Player, PlayerSet};
use crate::sound::{Sfx, SoundQueue};
use crate::tuning::{Knob, Tuning};

pub struct SuppliesPlugin;

impl Plugin for SuppliesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SupplyDrops>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (cleanup, spawn_supplies, float_and_take, show_boosts)
                    .chain()
                    .after(PlayerSet),
            );
    }
}

/// Supplies per newly generated chunk with the setting at 1.
const PER_CHUNK: f32 = 1.2;
/// Seconds of flight a jetpack gives, and of god mode.
pub(crate) const JETPACK: f32 = 25.0;
pub(crate) const GOD: f32 = 15.0;
/// A health pack heals this share of the full health.
pub(crate) const HEAL: f32 = 0.5;
/// Taken within this distance of the body's middle (m).
pub(crate) const PICK: f32 = 1.4;
/// Mixed into a chunk's seed, so the supplies do not repeat the level's or the loot's draws.
const SALT: u64 = 0x5EED_5091_1E50_0002;

/// What a supply is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Health,
    Ammo,
    Jetpack,
    God,
    /// A module for the optic (`scope`).
    Scope,
}

impl Kind {
    pub(crate) const ALL: [Kind; 5] = [
        Kind::Health,
        Kind::Ammo,
        Kind::Jetpack,
        Kind::God,
        Kind::Scope,
    ];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Kind::Health => "health",
            Kind::Ammo => "ammo",
            Kind::Jetpack => "jetpack",
            Kind::God => "god",
            Kind::Scope => "scope",
        }
    }

    fn color(self) -> Color {
        match self {
            Kind::Health => Color::srgb(0.2, 1.0, 0.35),
            Kind::Ammo => Color::srgb(1.0, 0.75, 0.2),
            Kind::Jetpack => Color::srgb(0.25, 0.7, 1.0),
            Kind::God => Color::srgb(1.0, 0.95, 0.6),
            Kind::Scope => Color::srgb(1.0, 0.3, 0.8),
        }
    }

    /// What the watch says when the player takes it.
    pub(crate) fn told(self) -> &'static str {
        match self {
            Kind::Health => "Health pack: half your health back.",
            Kind::Ammo => "Ammo box: every weapon full.",
            Kind::Jetpack => "Jetpack: you fly for 25 seconds (Space up, Ctrl down).",
            Kind::God => "God mode for 15 seconds: nothing hurts you.",
            // What the module is the scope kit says (`scope::ScopeKit::take`).
            Kind::Scope => "Scope box: a new module for your optic.",
        }
    }
}

/// A supply lying in the world.
#[derive(Component)]
pub(crate) struct Supply {
    pub(crate) kind: Kind,
    pub(crate) base: Vec3,
    phase: f32,
    epoch: u32,
}

impl crate::destruction::Lying for Supply {
    const LIFT: f32 = 0.6;
    fn base(&mut self) -> &mut Vec3 {
        &mut self.base
    }
    fn place(&self) -> Vec3 {
        self.base
    }
}

/// Supplies a fallen player leaves (`rivals::die`), laid next frame.
#[derive(Resource, Default)]
pub(crate) struct SupplyDrops(pub(crate) Vec<(Kind, Vec3)>);

#[derive(Resource)]
struct SupplyAssets {
    cube: Handle<Mesh>,
    bodies: [Handle<StandardMaterial>; 5],
    glows: [Handle<StandardMaterial>; 5],
}

#[derive(Component)]
struct BoostText;

fn glowing(c: Color, strength: f32) -> StandardMaterial {
    let l = c.to_linear();
    StandardMaterial {
        base_color: c,
        emissive: LinearRgba::rgb(l.red, l.green, l.blue) * strength,
        unlit: true,
        ..default()
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let bodies = Kind::ALL.map(|k| {
        let c = k.color().to_srgba();
        materials.add(StandardMaterial {
            base_color: Color::srgb(c.red * 0.35, c.green * 0.35, c.blue * 0.35),
            metallic: 0.3,
            perceptual_roughness: 0.6,
            ..default()
        })
    });
    let glows = Kind::ALL.map(|k| materials.add(glowing(k.color(), 4.0)));
    commands.insert_resource(SupplyAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        bodies,
        glows,
    });
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: bevy::text::FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.95, 0.7)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(44.0),
            left: Val::Percent(42.0),
            ..default()
        },
        BoostText,
    ));
}

fn cleanup(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    supplies: Query<(Entity, &Supply)>,
) {
    for (e, s) in &supplies {
        if keys.just_pressed(KeyCode::KeyN) || !level.loaded(s.base) || s.epoch != level.epoch {
            commands.entity(e).despawn();
        }
    }
}

/// How many supplies a new chunk gets with the setting at `factor`: the whole part always, the fraction by
/// the roll 0..1.
pub(crate) fn how_many(factor: f32, roll: f32) -> usize {
    let n = factor.max(0.0) * PER_CHUNK;
    n.floor() as usize + usize::from(roll < n.fract())
}

/// The kind by a roll 0..1: health 36 %, ammo 27 %, jetpack 14 %, god mode 13 %, scope box 10 %.
pub(crate) fn kind_of(roll: f32) -> Kind {
    match roll {
        r if r < 0.36 => Kind::Health,
        r if r < 0.63 => Kind::Ammo,
        r if r < 0.77 => Kind::Jetpack,
        r if r < 0.9 => Kind::God,
        _ => Kind::Scope,
    }
}

/// Where a supply lies by a roll 0..1: 0 in a building, 1 in a pit, 2 on a street (40 / 25 / 35 %), falling
/// back to a street when the chunk has none of the place asked for.
pub(crate) fn place_kind(roll: f32, buildings: bool, pits: bool) -> u8 {
    let want = match roll {
        r if r < 0.4 => 0,
        r if r < 0.65 => 1,
        _ => 2,
    };
    match want {
        0 if buildings => 0,
        1 if pits => 1,
        _ => 2,
    }
}

fn spawn_supplies(
    mut commands: Commands,
    mut level: ResMut<Level>,
    assets: Res<SupplyAssets>,
    tuning: Res<Tuning>,
    mut drops: ResMut<SupplyDrops>,
) {
    let epoch = level.epoch;
    for (kind, base) in drops.0.drain(..) {
        spawn_supply(&mut commands, &assets, kind, base, epoch);
    }
    if level.new_supplies.is_empty() {
        return;
    }
    let chunks = std::mem::take(&mut level.new_supplies);
    let factor = tuning.get(Knob::Supplies);
    if crate::script::on() && factor == Knob::Supplies.default_value() {
        return;
    }
    for (c, seed, spots, pits) in chunks {
        let mut rng = Rng(seed ^ SALT);
        let inside: Vec<Vec3> = spots
            .iter()
            .filter(|s| matches!(s.kind, SpotKind::Window | SpotKind::Corner))
            .map(|s| s.pos)
            .collect();
        for _ in 0..how_many(factor, rng.unit()) {
            let kind = kind_of(rng.unit());
            let base = match place_kind(rng.unit(), !inside.is_empty(), !pits.is_empty()) {
                0 => inside[rng.below(inside.len() as u32) as usize] + Vec3::Y * 0.6,
                1 => {
                    // Near the pit's artifacts, on its floor.
                    let p = pits[rng.below(pits.len() as u32) as usize];
                    let a = rng.range(0.0, std::f32::consts::TAU);
                    let off = Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(1.5, 3.0);
                    match level.raycast(p + off + Vec3::Y * 0.5, Vec3::NEG_Y, 6.0) {
                        Some((t, n)) if n.y > 0.5 => p + off + Vec3::Y * (1.1 - t),
                        _ => p,
                    }
                }
                _ => {
                    let at = crate::loot::street_place(c, &mut rng);
                    let top = Vec3::new(at.x, 120.0, at.y);
                    match level.raycast(top, Vec3::NEG_Y, 260.0) {
                        Some((t, n)) if n.y > 0.5 => top - Vec3::Y * (t - 0.6),
                        _ => continue,
                    }
                }
            };
            spawn_supply(&mut commands, &assets, kind, base, epoch);
        }
    }
}

fn spawn_supply(commands: &mut Commands, a: &SupplyAssets, kind: Kind, base: Vec3, epoch: u32) {
    let i = kind as usize;
    let part = |size: Vec3, at: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(a.cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at).with_scale(size),
        )
    };
    let phase = (base.x * 0.9 + base.z * 1.1).rem_euclid(std::f32::consts::TAU);
    commands
        .spawn((
            Transform::from_translation(base),
            Visibility::default(),
            Supply {
                kind,
                base,
                phase,
                epoch,
            },
        ))
        .with_children(|c| {
            // The box, a glowing band round it and a cross or mark on top; the jetpack two tanks.
            match kind {
                Kind::Jetpack => {
                    for x in [-0.13, 0.13] {
                        c.spawn(part(Vec3::new(0.2, 0.5, 0.2), Vec3::X * x, &a.bodies[i]));
                    }
                    c.spawn(part(
                        Vec3::new(0.48, 0.06, 0.22),
                        Vec3::Y * 0.1,
                        &a.glows[i],
                    ));
                }
                _ => {
                    c.spawn(part(Vec3::splat(0.4), Vec3::ZERO, &a.bodies[i]));
                    c.spawn(part(Vec3::new(0.42, 0.08, 0.42), Vec3::ZERO, &a.glows[i]));
                    c.spawn(part(
                        Vec3::new(0.28, 0.03, 0.08),
                        Vec3::Y * 0.21,
                        &a.glows[i],
                    ));
                    c.spawn(part(
                        Vec3::new(0.08, 0.03, 0.28),
                        Vec3::Y * 0.21,
                        &a.glows[i],
                    ));
                }
            }
            c.spawn((
                part(Vec3::new(0.05, 2.5, 0.05), Vec3::Y * 1.5, &a.glows[i]),
                NotShadowCaster,
            ));
        });
}

/// What a supply does to the player (a scope box: `scope::ScopeKit::take`).
pub(crate) fn take(kind: Kind, player: &mut Player, gun: &mut crate::weapon::Gun, tuning: &Tuning) {
    match kind {
        Kind::Health => {
            let max = player.max_health();
            player.health = (player.health + max * HEAL).min(max);
        }
        Kind::Ammo => gun.resupply(tuning.arsenal.weapons()),
        Kind::Jetpack => player.fly_for = JETPACK,
        Kind::God => player.god_for = GOD,
        Kind::Scope => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn float_and_take(
    mut commands: Commands,
    time: Res<Time>,
    mut player: Single<&mut Player>,
    mut supplies: Query<(Entity, &Supply, &mut Transform)>,
    mut gun: ResMut<crate::weapon::Gun>,
    tuning: Res<Tuning>,
    mut news: ResMut<crate::watch::News>,
    mut sound: ResMut<SoundQueue>,
    mut kit: ResMut<crate::scope::ScopeKit>,
) {
    let t = time.elapsed_secs();
    let body = player.feet() + Vec3::Y * 0.9;
    for (e, s, mut tf) in &mut supplies {
        if !player.dead && s.base.distance(body) < PICK {
            commands.entity(e).try_despawn();
            take(s.kind, &mut player, &mut gun, &tuning);
            news.0.push(if s.kind == Kind::Scope {
                kit.take()
            } else {
                s.kind.told().to_string()
            });
            sound.play(Sfx::Switch, None, 0.8);
            continue;
        }
        tf.translation = s.base + Vec3::Y * (0.12 * (t * 1.8 + s.phase).sin());
        tf.rotation = Quat::from_rotation_y(t * 1.1 + s.phase);
    }
}

/// The time left of a jetpack and of god mode, at the bottom of the screen.
pub(crate) fn boosts_text(fly: f32, god: f32) -> String {
    let mut parts = Vec::new();
    if fly > 0.0 {
        parts.push(format!("jetpack {:.0} s", fly.ceil()));
    }
    if god > 0.0 {
        parts.push(format!("god mode {:.0} s", god.ceil()));
    }
    parts.join("   ")
}

fn show_boosts(player: Single<&Player>, mut text: Single<&mut Text, With<BoostText>>) {
    let want = boosts_text(player.fly_for, player.god_for);
    if text.0 != want {
        text.0 = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1.2 supplies per chunk as designed, none at 0; kinds and places by their shares, a missing place
    /// falls back to a street.
    #[test]
    fn supplies_by_rolls() {
        assert_eq!(how_many(1.0, 0.1), 2);
        assert_eq!(how_many(1.0, 0.5), 1);
        assert_eq!(how_many(0.0, 0.0), 0);
        assert_eq!(how_many(4.0, 0.9), 4);
        assert_eq!(kind_of(0.1), Kind::Health);
        assert_eq!(kind_of(0.5), Kind::Ammo);
        assert_eq!(kind_of(0.7), Kind::Jetpack);
        assert_eq!(kind_of(0.85), Kind::God);
        assert_eq!(kind_of(0.95), Kind::Scope);
        assert_eq!(place_kind(0.1, true, true), 0);
        assert_eq!(place_kind(0.5, true, true), 1);
        assert_eq!(place_kind(0.9, true, true), 2);
        assert_eq!(place_kind(0.1, false, true), 2);
        assert_eq!(place_kind(0.5, true, false), 2);
    }

    /// The boosts' time left in words, nothing without one.
    #[test]
    fn boosts_in_words() {
        assert_eq!(boosts_text(0.0, 0.0), "");
        assert_eq!(boosts_text(12.3, 0.0), "jetpack 13 s");
        assert_eq!(boosts_text(1.0, 4.5), "jetpack 1 s   god mode 5 s");
    }
}
