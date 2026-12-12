//! Other players ("rivals"): armed people who play the game as the player does. Each has a pistol (a
//! magazine, reloads), a rope and its own random traits (aim, speed, smartness, health); a side roll against
//! the `RivalEnemy` share makes it an enemy (hunts the player) or a friend (fights for the player; the
//! player's bullets pass it, `Friendly`). The sides are read live, so a changed share turns rivals over.
//! What they do (`think`, every `THINK` s, a goal by priority):
//! - badly hurt with a threat in sight: flee to a spot hidden from it (window, corner), crouch, heal;
//! - in the enemy squad: the squad's order (`plan_squad`: surround the player from evenly spread slots at a
//!   ring that closes in, siege when the player is indoors (one breaches, the rest hold the ring), regroup
//!   when the squad is beaten) - they share where the player was last seen;
//! - a target in sight (hostile creatures, strangers, rivals of the other side, the player for enemies):
//!   fight it from cover (a spot near by that sees the target), else from where it stands;
//! - at night (`RivalHide` share): hide in a building at a window, crouched, shooting only what comes close;
//! - an enemy that knows where the player was: hunt there; a friend far from the player: follow;
//! - an artifact within reach: collect it (a rival carries them; the player takes them from its body);
//! - else wander, now and then to a roof.
//!   They walk on the level like the dogs (`dogs::step_toward`, paths by `dogs::find_path` with jumps through
//!   windows and over parapets) and throw a rope when a path does not get them up to where they want (another
//!   roof, a ledge): tied at the surface the line hits, they hang on it and move along it, then stand on top.
//!   Shots: a reaction time once a target is in sight, then a shot every `FIRE_GAP`; the hit chance falls with
//!   distance and is lower against a running, jumping or crouching player; a tracer shows every shot; shots
//!   are heard by dogs and strangers (`Noises`). Hostile dogs next to a rival bite it.
//!   Every number the player can change is a `tuning::Knob` (count, enemy share, aim, damage, health, speed,
//!   smartness, teamwork share, ropes, night hiding).

use std::collections::{HashMap, VecDeque};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::artifacts::{Artifact, Found};
use crate::daylight::{DayTime, sun_height};
use crate::dogs::{Waypoint, clear_way, find_path, ground, step_toward, street_spot};
use crate::flashlight::Exposure;
use crate::level::{Level, Rng, Spot, SpotKind};
use crate::player::{Motion, Player, PlayerSet};
use crate::sound::{HEAR_SHOT, Noises, Sfx, SoundQueue};
use crate::targets::{Blip, Killed, Kind, Shootable};
use crate::tuning::{Knob, Tuning};

pub struct RivalsPlugin;

impl Plugin for RivalsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(RivalSpots(Vec::new()))
            .insert_resource(Squad::default())
            .insert_resource(RivalIntel::default())
            .insert_resource(RivalDirector {
                rng: Rng(0x5eed_1234_abcd),
                spawn_in: 3.0,
                epoch: 0,
            })
            .add_systems(Startup, setup_rivals)
            .add_systems(
                Update,
                (collect_spots, spawn_rivals, plan_squad, think, effects, die)
                    .chain()
                    .after(PlayerSet),
            );
    }
}

/// Rivals around the player as designed (times the `Rivals` knob).
#[allow(non_snake_case)]
#[inline]
fn BASE_COUNT() -> f32 {
    crate::params::get(crate::params::RIVALS_BASE_COUNT)
}
#[allow(non_snake_case)]
#[inline]
fn SPAWN_EVERY() -> f32 {
    crate::params::get(crate::params::RIVALS_SPAWN_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn SPAWN_DIST() -> (f32, f32) {
    (
        crate::params::get(crate::params::RIVALS_SPAWN_DIST_LO),
        crate::params::get(crate::params::RIVALS_SPAWN_DIST_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn DESPAWN_DIST() -> f32 {
    crate::params::get(crate::params::RIVALS_DESPAWN_DIST)
}
/// Hit points as designed (times `RivalHealth`), healing after `HEAL_AFTER` s without damage.
#[allow(non_snake_case)]
#[inline]
fn HP() -> f32 {
    crate::params::get(crate::params::RIVALS_HP)
}
#[allow(non_snake_case)]
#[inline]
fn HEAL_AFTER() -> f32 {
    crate::params::get(crate::params::RIVALS_HEAL_AFTER)
}
#[allow(non_snake_case)]
#[inline]
fn HEAL_RATE() -> f32 {
    crate::params::get(crate::params::RIVALS_HEAL_RATE)
}
/// Body: height standing / crouched, half width, eye height, gun height.
#[allow(non_snake_case)]
#[inline]
fn TALL() -> f32 {
    crate::params::get(crate::params::RIVALS_TALL)
}
#[allow(non_snake_case)]
#[inline]
fn LOW() -> f32 {
    crate::params::get(crate::params::RIVALS_LOW)
}
const HALF: f32 = 0.28;
#[allow(non_snake_case)]
#[inline]
fn EYE() -> f32 {
    crate::params::get(crate::params::RIVALS_EYE)
}
/// Speeds (m/s, times the trait and `RivalSpeed`): run, sneak, along a rope, jumps along a path.
#[allow(non_snake_case)]
#[inline]
fn RUN() -> f32 {
    crate::params::get(crate::params::RIVALS_RUN)
}
#[allow(non_snake_case)]
#[inline]
fn SNEAK() -> f32 {
    crate::params::get(crate::params::RIVALS_SNEAK)
}
#[allow(non_snake_case)]
#[inline]
fn ROPE_SPEED() -> f32 {
    crate::params::get(crate::params::RIVALS_ROPE_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn JUMP_SPEED() -> f32 {
    crate::params::get(crate::params::RIVALS_JUMP_SPEED)
}
/// How often a rival decides (s), and its perception range: the player within the `Exposure` times this
/// (at least `MIN_SIGHT`), creatures and rivals within `SIGHT` (less at night).
#[allow(non_snake_case)]
#[inline]
fn THINK() -> f32 {
    crate::params::get(crate::params::RIVALS_THINK)
}
#[allow(non_snake_case)]
#[inline]
fn SIGHT_FACTOR() -> f32 {
    crate::params::get(crate::params::RIVALS_SIGHT_FACTOR)
}
#[allow(non_snake_case)]
#[inline]
fn MIN_SIGHT() -> f32 {
    crate::params::get(crate::params::RIVALS_MIN_SIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn SIGHT() -> f32 {
    crate::params::get(crate::params::RIVALS_SIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn NIGHT_SIGHT() -> f32 {
    crate::params::get(crate::params::RIVALS_NIGHT_SIGHT)
}
/// Hiding at night: shoots only what comes this close.
#[allow(non_snake_case)]
#[inline]
fn HIDE_SHOOT() -> f32 {
    crate::params::get(crate::params::RIVALS_HIDE_SHOOT)
}
/// Fleeing below this health share.
#[allow(non_snake_case)]
#[inline]
fn FLEE_HP() -> f32 {
    crate::params::get(crate::params::RIVALS_FLEE_HP)
}
/// Weapon: magazine, reload time, gap between shots (random), reaction time (random), range, damage to
/// people and to creatures (times `RivalDamage`).
const MAGAZINE: u32 = 15;
#[allow(non_snake_case)]
#[inline]
fn RELOAD() -> f32 {
    crate::params::get(crate::params::RIVALS_RELOAD)
}
#[allow(non_snake_case)]
#[inline]
fn FIRE_GAP() -> (f32, f32) {
    (
        crate::params::get(crate::params::RIVALS_FIRE_GAP_LO),
        crate::params::get(crate::params::RIVALS_FIRE_GAP_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn REACT() -> (f32, f32) {
    (
        crate::params::get(crate::params::RIVALS_REACT_LO),
        crate::params::get(crate::params::RIVALS_REACT_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn RANGE() -> f32 {
    crate::params::get(crate::params::RIVALS_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn DAMAGE() -> f32 {
    crate::params::get(crate::params::RIVALS_DAMAGE)
}
#[allow(non_snake_case)]
#[inline]
fn CREATURE_DAMAGE() -> f32 {
    crate::params::get(crate::params::RIVALS_CREATURE_DAMAGE)
}
/// No shots at the player this long after a (re)spawn.
#[allow(non_snake_case)]
#[inline]
fn GRACE() -> f32 {
    crate::params::get(crate::params::RIVALS_GRACE)
}
/// Bitten by a hostile dog next to it.
#[allow(non_snake_case)]
#[inline]
fn BITE_RANGE() -> f32 {
    crate::params::get(crate::params::RIVALS_BITE_RANGE)
}
const BITE: f32 = 10.0;
#[allow(non_snake_case)]
#[inline]
fn BITE_EVERY() -> f32 {
    crate::params::get(crate::params::RIVALS_BITE_EVERY)
}
/// Path search: one per frame for all rivals; the reach grows with smartness.
const SEARCH: (f32, usize) = (40.0, 8000);
/// Stuck: moved less than `STUCK_MOVE` in `STUCK_TIME` while wanting to move.
#[allow(non_snake_case)]
#[inline]
fn STUCK_TIME() -> f32 {
    crate::params::get(crate::params::RIVALS_STUCK_TIME)
}
#[allow(non_snake_case)]
#[inline]
fn STUCK_MOVE() -> f32 {
    crate::params::get(crate::params::RIVALS_STUCK_MOVE)
}
/// Rope: how far it is thrown, and how much higher the goal must be (or how far the path falls short).
#[allow(non_snake_case)]
#[inline]
fn ROPE_RANGE() -> f32 {
    crate::params::get(crate::params::RIVALS_ROPE_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn ROPE_UP() -> f32 {
    crate::params::get(crate::params::RIVALS_ROPE_UP)
}
/// Squad: rivals within this distance of the player team up; the ring closes from `RING.0` to `RING.1` at
/// `CLOSE_IN` m/s; knowledge of the player's place is shared for `MEMORY` s.
#[allow(non_snake_case)]
#[inline]
fn SQUAD_RANGE() -> f32 {
    crate::params::get(crate::params::RIVALS_SQUAD_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn RING() -> (f32, f32) {
    (
        crate::params::get(crate::params::RIVALS_RING_LO),
        crate::params::get(crate::params::RIVALS_RING_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn CLOSE_IN() -> f32 {
    crate::params::get(crate::params::RIVALS_CLOSE_IN)
}
#[allow(non_snake_case)]
#[inline]
fn MEMORY() -> f32 {
    crate::params::get(crate::params::RIVALS_MEMORY)
}
#[allow(non_snake_case)]
#[inline]
fn BREACH_ROOF() -> f32 {
    crate::params::get(crate::params::RIVALS_BREACH_ROOF)
}
/// A cover spot this near a wanted place is used instead of it.
#[allow(non_snake_case)]
#[inline]
fn COVER_NEAR() -> f32 {
    crate::params::get(crate::params::RIVALS_COVER_NEAR)
}
/// Bodies lie this long; the player takes their artifacts within `LOOT`.
#[allow(non_snake_case)]
#[inline]
fn BODY_TIME() -> f32 {
    crate::params::get(crate::params::RIVALS_BODY_TIME)
}
#[allow(non_snake_case)]
#[inline]
fn LOOT() -> f32 {
    crate::params::get(crate::params::RIVALS_LOOT)
}
/// Tracer life.
#[allow(non_snake_case)]
#[inline]
fn TRACER() -> f32 {
    crate::params::get(crate::params::RIVALS_TRACER)
}
/// Marks a friend of the player: the player's bullets pass it.
#[derive(Component)]
pub(crate) struct Friendly;

/// Who a rival aims at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tgt {
    Player,
    Ent(Entity),
}

/// What a rival is doing (its destination, when it has one).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Goal {
    Wander(Vec3),
    Artifact(Entity, Vec3),
    Fight(Vec3),
    Flee(Vec3),
    Hide(Vec3),
    Hunt(Vec3),
    Follow(Vec3),
    Slot(Vec3),
    Breach(Vec3),
    Regroup(Vec3),
}

impl Goal {
    fn dest(self) -> Vec3 {
        match self {
            Goal::Wander(p)
            | Goal::Artifact(_, p)
            | Goal::Fight(p)
            | Goal::Flee(p)
            | Goal::Hide(p)
            | Goal::Hunt(p)
            | Goal::Follow(p)
            | Goal::Slot(p)
            | Goal::Breach(p)
            | Goal::Regroup(p) => p,
        }
    }
    /// Moving carefully (crouched, slow) near danger.
    fn sneaky(self) -> bool {
        matches!(self, Goal::Hide(_) | Goal::Slot(_) | Goal::Flee(_))
    }
}

/// A hop along a path, or a ride along a rope (from, to, time, duration, arc height).
#[derive(Clone, Copy)]
struct Move {
    from: Vec3,
    to: Vec3,
    t: f32,
    dur: f32,
    arc: f32,
    /// The rope's tie point (a rope ride).
    tie: Option<Vec3>,
}

#[derive(Component)]
pub(crate) struct Rival {
    /// Rolls against the shares: enemy side, teamwork, night hiding, rope use.
    side_roll: f32,
    team_roll: f32,
    hide_roll: f32,
    rope_roll: f32,
    /// Traits: aim (hit chance at close range), speed factor, smartness 0..1.
    aim: f32,
    speed: f32,
    smart: f32,
    max_hp: f32,
    last_hp: f32,
    since_hurt: f32,
    yaw: f32,
    goal: Goal,
    think_in: f32,
    /// The current path and the place it was searched to; a search wanted to this place.
    path: VecDeque<Waypoint>,
    path_to: Option<Vec3>,
    want_search: Option<Vec3>,
    fails: u32,
    moving: Option<Move>,
    /// The target in sight, where it is (center) and how long it has been in sight.
    target: Option<(Tgt, Vec3)>,
    seen_for: f32,
    react: f32,
    fire_in: f32,
    ammo: u32,
    reload: Option<f32>,
    crouch: bool,
    pub(crate) artifacts: u32,
    /// Where the player was last seen and when (game seconds).
    knows: Option<(Vec3, f32)>,
    stuck_from: Vec3,
    stuck_t: f32,
    bite_in: f32,
    rng: Rng,
    enemy: bool,
}

/// The rope a rival hangs on (a thin box between hands and tie point).
#[derive(Component)]
struct RopeLine(Entity);

#[derive(Component)]
struct Tracer(f32);

#[derive(Resource)]
struct RivalAssets {
    cube: Handle<Mesh>,
    skin: Handle<StandardMaterial>,
    pants: Handle<StandardMaterial>,
    gun: Handle<StandardMaterial>,
    enemy: Handle<StandardMaterial>,
    friend: Handle<StandardMaterial>,
    enemy_band: Handle<StandardMaterial>,
    friend_band: Handle<StandardMaterial>,
    rope: Handle<StandardMaterial>,
    tracer: Handle<StandardMaterial>,
}

/// The jacket and armband of a rival (recoloured when its side changes).
#[derive(Component)]
struct Jacket;
#[derive(Component)]
struct Band;

/// Cover spots of the loaded chunks (windows, corners, roofs).
#[derive(Resource)]
struct RivalSpots(Vec<Spot>);

#[derive(Resource)]
struct RivalDirector {
    rng: Rng,
    spawn_in: f32,
    epoch: u32,
}

/// The enemy squad's plan.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Plan {
    #[default]
    None,
    Surround,
    Siege,
    Regroup,
}

impl Plan {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Plan::None => "none",
            Plan::Surround => "surround",
            Plan::Siege => "siege",
            Plan::Regroup => "regroup",
        }
    }
}

/// The enemies that team up against the player: members, plan, orders, the ring radius, shared knowledge.
#[derive(Resource, Default)]
struct Squad {
    plan: Plan,
    orders: HashMap<Entity, Goal>,
    ring: f32,
    seen: Option<(Vec3, f32)>,
    decide_in: f32,
}

/// What the watch tells about rivals.
#[derive(Resource, Default)]
pub(crate) struct RivalIntel {
    pub(crate) enemies_near: usize,
    pub(crate) friends: usize,
    pub(crate) squad: usize,
    pub(crate) plan: Plan,
    pub(crate) hiding: usize,
    pub(crate) carried: u32,
}

impl RivalIntel {
    /// The rivals in words for the watch's facts.
    pub(crate) fn text(&self) -> String {
        let mut s = format!(
            " Other players: {} enemies within 60 m, {} friends with me.",
            self.enemies_near, self.friends
        );
        if self.squad >= 2 {
            s += &format!(
                " An enemy squad of {} works together, plan {}.",
                self.squad,
                self.plan.word()
            );
        }
        if self.hiding > 0 {
            s += &format!(" {} rivals hide in buildings.", self.hiding);
        }
        if self.carried > 0 {
            s += &format!(" Rivals carry {} artifacts.", self.carried);
        }
        s
    }
}

fn setup_rivals(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut flat = |c: Color| {
        materials.add(StandardMaterial {
            base_color: c,
            perceptual_roughness: 0.9,
            ..default()
        })
    };
    let (skin, pants, gun, enemy, friend, rope) = (
        flat(Color::srgb(0.72, 0.55, 0.42)),
        flat(Color::srgb(0.16, 0.17, 0.2)),
        flat(Color::srgb(0.08, 0.08, 0.09)),
        flat(Color::srgb(0.5, 0.12, 0.1)),
        flat(Color::srgb(0.12, 0.3, 0.55)),
        flat(Color::srgb(0.55, 0.45, 0.3)),
    );
    let mut glow = |c: Color, e: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: c,
            emissive: e,
            ..default()
        })
    };
    commands.insert_resource(RivalAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        skin,
        pants,
        gun,
        enemy,
        friend,
        enemy_band: glow(Color::srgb(1.0, 0.2, 0.2), LinearRgba::rgb(8.0, 0.6, 0.6)),
        friend_band: glow(Color::srgb(0.3, 0.9, 1.0), LinearRgba::rgb(0.6, 5.0, 8.0)),
        rope,
        tracer: glow(Color::srgb(1.0, 0.9, 0.5), LinearRgba::rgb(20.0, 15.0, 5.0)),
    });
}

/// Keeps the cover spots of the loaded chunks; all go on N or a city rebuild.
fn collect_spots(
    keys: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    mut spots: ResMut<RivalSpots>,
    mut dir: ResMut<RivalDirector>,
) {
    if keys.just_pressed(KeyCode::KeyN) || dir.epoch != level.epoch {
        spots.0.clear();
    }
    for chunk in std::mem::take(&mut level.rival_spots) {
        spots.0.extend(chunk);
    }
    let level = &*level;
    spots.0.retain(|s| level.loaded(s.pos));
    dir.epoch = level.epoch;
}

/// Keeps `BASE_COUNT` x `Rivals` rivals around the player: new ones on a street out of sight, far ones and
/// all on N or a city rebuild removed.
#[allow(clippy::too_many_arguments)]
fn spawn_rivals(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    tuning: Res<Tuning>,
    assets: Res<RivalAssets>,
    mut dir: ResMut<RivalDirector>,
    camera: Single<&Transform, (With<Player>, Without<Rival>)>,
    rivals: Query<(Entity, &Transform), With<Rival>>,
    mut last_epoch: Local<u32>,
) {
    let eye = camera.translation;
    let reset = keys.just_pressed(KeyCode::KeyN) || *last_epoch != level.epoch;
    *last_epoch = level.epoch;
    let mut alive = 0;
    for (e, tf) in &rivals {
        let far = tf.translation.distance(eye) > DESPAWN_DIST() || !level.loaded(tf.translation);
        if reset || far {
            commands.entity(e).despawn();
        } else {
            alive += 1;
        }
    }
    let want = (BASE_COUNT() * tuning.get(Knob::Rivals)).round() as usize;
    dir.spawn_in -= time.delta_secs();
    if dir.spawn_in > 0.0 || alive >= want {
        return;
    }
    dir.spawn_in = SPAWN_EVERY();
    let rng = &mut dir.rng;
    let Some((at, _)) = street_spot(&level, eye, rng, SPAWN_DIST()) else {
        return;
    };
    let rival = Rival {
        side_roll: rng.unit(),
        team_roll: rng.unit(),
        hide_roll: rng.unit(),
        rope_roll: rng.unit(),
        aim: rng.range(0.25, 0.6),
        speed: rng.range(0.85, 1.15),
        smart: rng.range(0.35, 1.0),
        max_hp: HP(),
        last_hp: HP(),
        since_hurt: f32::MAX,
        yaw: rng.range(0.0, std::f32::consts::TAU),
        goal: Goal::Wander(at),
        think_in: 0.0,
        path: VecDeque::new(),
        path_to: None,
        want_search: None,
        fails: 0,
        moving: None,
        target: None,
        seen_for: 0.0,
        react: rng.range(REACT().0, REACT().1),
        fire_in: 0.0,
        ammo: MAGAZINE,
        reload: None,
        crouch: false,
        artifacts: 0,
        knows: None,
        stuck_from: at,
        stuck_t: 0.0,
        bite_in: 0.0,
        rng: Rng(rng.next() | 1),
        enemy: true,
    };
    spawn_rival(&mut commands, &assets, at, rival);
}

fn spawn_rival(commands: &mut Commands, a: &RivalAssets, at: Vec3, rival: Rival) {
    let part = |center: Vec3, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(a.cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(center).with_scale(size),
        )
    };
    // Modeled facing local -z: legs, jacket with an armband, head, arms holding the pistol forward.
    commands
        .spawn((
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(rival.yaw)),
            Visibility::default(),
            Shootable {
                kind: Kind::Rival,
                half: HALF,
                base: 0.0,
                height: TALL(),
                hp: rival.max_hp,
            },
            Blip(Kind::Rival, false),
            rival,
        ))
        .with_children(|c| {
            for x in [-0.12, 0.12] {
                c.spawn(part(
                    Vec3::new(x, 0.42, 0.0),
                    Vec3::new(0.18, 0.84, 0.2),
                    &a.pants,
                ));
            }
            c.spawn((
                part(
                    Vec3::new(0.0, 1.17, 0.0),
                    Vec3::new(0.5, 0.66, 0.28),
                    &a.enemy,
                ),
                Jacket,
            ));
            c.spawn((
                part(
                    Vec3::new(-0.27, 1.3, 0.0),
                    Vec3::new(0.06, 0.12, 0.3),
                    &a.enemy_band,
                ),
                Band,
            ));
            c.spawn(part(
                Vec3::new(0.0, 1.66, 0.0),
                Vec3::new(0.26, 0.28, 0.26),
                &a.skin,
            ));
            for x in [-0.2, 0.2] {
                c.spawn(part(
                    Vec3::new(x * 0.6, 1.3, -0.3),
                    Vec3::new(0.11, 0.11, 0.45),
                    &a.skin,
                ));
            }
            c.spawn(part(
                Vec3::new(0.0, 1.36, -0.58),
                Vec3::new(0.06, 0.13, 0.24),
                &a.gun,
            ));
        });
}

/// The squad of enemies that team up (team roll under `RivalTeam`): shared knowledge of the player's place
/// and, every second, a plan with an order for each member.
#[allow(clippy::too_many_arguments)]
fn plan_squad(
    time: Res<Time>,
    tuning: Res<Tuning>,
    level: Res<Level>,
    spots: Res<RivalSpots>,
    mut squad: ResMut<Squad>,
    player: Single<&Player, Without<Rival>>,
    rivals: Query<(Entity, &Transform, &Rival, &Shootable), Without<Killed>>,
) {
    let now = time.elapsed_secs();
    let feet = player.feet();
    let team = tuning.get(Knob::RivalTeam);
    let members: Vec<(Entity, Vec3, f32)> = rivals
        .iter()
        .filter(|(_, tf, r, _)| {
            r.enemy && r.team_roll < team && tf.translation.distance(feet) < SQUAD_RANGE()
        })
        .map(|(e, tf, r, s)| (e, tf.translation, s.hp / r.max_hp))
        .collect();
    // Shared knowledge: the newest sighting of any member.
    for (e, _, _) in &members {
        if let Ok((_, _, r, _)) = rivals.get(*e)
            && let Some(k) = r.knows
            && squad.seen.is_none_or(|s| k.1 > s.1)
        {
            squad.seen = Some(k);
        }
    }
    if squad.seen.is_some_and(|s| now - s.1 > MEMORY()) {
        squad.seen = None;
    }
    squad.decide_in -= time.delta_secs();
    if squad.decide_in > 0.0 {
        return;
    }
    squad.decide_in = 1.0;
    squad.orders.clear();
    if members.len() < 2 || player.dead {
        squad.plan = Plan::None;
        squad.ring = RING().0;
        return;
    }
    let Some((seen, _)) = squad.seen else {
        squad.plan = Plan::None;
        squad.ring = RING().0;
        return;
    };
    let health = members.iter().map(|m| m.2).sum::<f32>() / members.len() as f32;
    let center = members.iter().map(|m| m.1).sum::<Vec3>() / members.len() as f32;
    let indoors = level
        .raycast(seen + Vec3::Y * 1.0, Vec3::Y, BREACH_ROOF())
        .is_some();
    let plan = if health < 0.4 {
        Plan::Regroup
    } else if indoors {
        Plan::Siege
    } else {
        Plan::Surround
    };
    if plan != squad.plan {
        squad.ring = RING().0;
    }
    squad.plan = plan;
    squad.ring = (squad.ring - CLOSE_IN()).max(RING().1);
    match plan {
        Plan::Regroup => {
            // Back together 35 m from the player, away from it.
            let away = flat(center - seen).normalize_or(Vec3::X);
            let p = on_ground(&level, seen + away * 35.0);
            for (e, _, _) in &members {
                squad.orders.insert(*e, Goal::Regroup(p));
            }
        }
        _ => {
            // Slots evenly round the player, given out by the members' bearings so nobody crosses.
            let mut by_angle: Vec<(Entity, f32)> = members
                .iter()
                .map(|(e, p, _)| (*e, (p.z - seen.z).atan2(p.x - seen.x)))
                .collect();
            by_angle.sort_by(|a, b| a.1.total_cmp(&b.1));
            let n = by_angle.len();
            let start = by_angle[0].1;
            // Siege: the nearest member breaches, the rest hold a wider ring.
            let breacher = (plan == Plan::Siege).then(|| {
                members
                    .iter()
                    .min_by(|a, b| a.1.distance(seen).total_cmp(&b.1.distance(seen)))
                    .map(|m| m.0)
            });
            let ring = if plan == Plan::Siege {
                squad.ring + 4.0
            } else {
                squad.ring
            };
            let mut taken: Vec<Vec3> = Vec::new();
            for (i, (e, _)) in by_angle.iter().enumerate() {
                if breacher.flatten() == Some(*e) {
                    squad.orders.insert(*e, Goal::Breach(seen));
                    continue;
                }
                let a = start + i as f32 * std::f32::consts::TAU / n as f32;
                let slot = seen + Vec3::new(a.cos(), 0.0, a.sin()) * ring;
                let p =
                    cover_near(&spots.0, slot, &taken).unwrap_or_else(|| on_ground(&level, slot));
                taken.push(p);
                squad.orders.insert(*e, Goal::Slot(p));
            }
        }
    }
}

/// A spot near `p` (within `COVER_NEAR`), windows and corners first, not taken by another squad member.
fn cover_near(spots: &[Spot], p: Vec3, taken: &[Vec3]) -> Option<Vec3> {
    spots
        .iter()
        .filter(|s| {
            s.pos.distance(p) < COVER_NEAR() && taken.iter().all(|t| t.distance(s.pos) > 2.0)
        })
        .min_by(|a, b| {
            let w = |s: &Spot| {
                s.pos.distance(p)
                    + match s.kind {
                        SpotKind::Corner | SpotKind::Window => 0.0,
                        SpotKind::Roof => 4.0,
                    }
            };
            w(a).total_cmp(&w(b))
        })
        .map(|s| s.pos)
}

/// `p` put on the ground under it (or `p`).
fn on_ground(level: &Level, p: Vec3) -> Vec3 {
    ground(level, p, 3.0).map_or(p, |g| Vec3::new(p.x, g, p.z))
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Something rivals may shoot at: who, center, how far it is seen, whom it is hostile to (enemies of the
/// player, friends of the player), a priority bonus (m).
struct Seen {
    tgt: Tgt,
    at: Vec3,
    range: f32,
    foe_of_enemy: bool,
    foe_of_friend: bool,
    bonus: f32,
}

/// The rivals' brains: perception, goal, movement, shots; damage is applied after all have acted.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn think(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    (tuning, day, exposure, spots, squad): (
        Res<Tuning>,
        Res<DayTime>,
        Res<Exposure>,
        Res<RivalSpots>,
        Res<Squad>,
    ),
    (mut sound, mut noises, mut intel): (ResMut<SoundQueue>, ResMut<Noises>, ResMut<RivalIntel>),
    player_q: Single<(&mut Player, &Transform), Without<Rival>>,
    mut rivals: Query<
        (
            Entity,
            &mut Transform,
            &mut Rival,
            &mut Shootable,
            &mut Blip,
        ),
        (Without<Killed>, Without<Player>),
    >,
    mut others: Query<
        (Entity, &Transform, &mut Shootable, &Blip),
        (Without<Rival>, Without<Killed>, Without<Player>),
    >,
    artifacts: Query<(Entity, &Transform), (With<Artifact>, Without<Rival>, Without<Player>)>,
    assets: Res<RivalAssets>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let (mut player, camera) = player_q.into_inner();
    let eye = camera.translation;
    let night = sun_height(day.hour) < 0.0;
    let sight = if night { NIGHT_SIGHT() } else { SIGHT() };
    let (aim_k, dmg_k, speed_k, smart_k, rope_k, hide_k, enemy_k, health_k) = (
        tuning.get(Knob::RivalAim),
        tuning.get(Knob::RivalDamage),
        tuning.get(Knob::RivalSpeed),
        tuning.get(Knob::RivalSmart),
        tuning.get(Knob::RivalRopes),
        tuning.get(Knob::RivalHide),
        tuning.get(Knob::RivalEnemy),
        tuning.get(Knob::RivalHealth),
    );

    // Everything that can be shot at, once per frame.
    let mut seen: Vec<Seen> = Vec::new();
    if !player.dead {
        seen.push(Seen {
            tgt: Tgt::Player,
            at: eye - Vec3::Y * 0.4,
            range: (exposure.0 * SIGHT_FACTOR()).max(MIN_SIGHT()),
            foe_of_enemy: player.since_spawn > GRACE(),
            foe_of_friend: false,
            bonus: 8.0,
        });
    }
    let mut dogs: Vec<Vec3> = Vec::new();
    for (e, tf, s, b) in &others {
        let center = s.center(tf.translation);
        match b.0 {
            Kind::Dog if !b.1 => {
                dogs.push(tf.translation);
                seen.push(Seen {
                    tgt: Tgt::Ent(e),
                    at: center,
                    range: sight * 0.8,
                    foe_of_enemy: true,
                    foe_of_friend: true,
                    // A dog close by is the first thing to shoot.
                    bonus: 0.0,
                });
            }
            Kind::Stranger => seen.push(Seen {
                tgt: Tgt::Ent(e),
                at: center,
                range: sight,
                foe_of_enemy: true,
                foe_of_friend: true,
                bonus: -10.0,
            }),
            _ => {}
        }
    }
    // Sides from the share, live; rivals of the other side are targets too.
    let snapshot: Vec<(Entity, Vec3, bool)> = rivals
        .iter()
        .map(|(e, tf, r, _, _)| (e, tf.translation, r.side_roll < enemy_k))
        .collect();
    for (e, p, enemy) in &snapshot {
        seen.push(Seen {
            tgt: Tgt::Ent(*e),
            at: *p + Vec3::Y * 1.2,
            range: sight,
            foe_of_enemy: !enemy,
            foe_of_friend: *enemy,
            bonus: 0.0,
        });
    }
    let arts: Vec<(Entity, Vec3)> = artifacts
        .iter()
        .map(|(e, tf)| (e, tf.translation))
        .collect();

    let mut damage: Vec<(Tgt, f32)> = Vec::new();
    let mut taken_artifacts: Vec<Entity> = Vec::new();
    let mut searches = 1usize;
    let mut new_intel = RivalIntel {
        plan: squad.plan,
        squad: squad.orders.len(),
        ..default()
    };

    for (me, mut tf, mut r, mut shootable, mut blip) in &mut rivals {
        let r = &mut *r;
        let pos = tf.translation;
        // Side, live from the share.
        let enemy = r.side_roll < enemy_k;
        if enemy != r.enemy || blip.1 == enemy {
            r.enemy = enemy;
            blip.1 = !enemy;
            if enemy {
                commands.entity(me).remove::<Friendly>();
            } else {
                commands.entity(me).insert(Friendly);
            }
            r.target = None;
        }
        // Health: scaled by the knob, hurt clock, healing.
        let max = HP() * health_k;
        if (max - r.max_hp).abs() > 0.01 {
            shootable.hp *= max / r.max_hp;
            r.max_hp = max;
            r.last_hp = shootable.hp;
        }
        if shootable.hp < r.last_hp - 0.01 {
            r.since_hurt = 0.0;
        }
        r.since_hurt = (r.since_hurt + dt).min(1e6);
        if r.since_hurt > HEAL_AFTER() {
            shootable.hp = (shootable.hp + HEAL_RATE() * dt).min(r.max_hp);
        }
        r.last_hp = shootable.hp;
        // Bitten by a hostile dog next to it.
        r.bite_in -= dt;
        if r.bite_in <= 0.0 && dogs.iter().any(|d| d.distance(pos) < BITE_RANGE()) {
            r.bite_in = BITE_EVERY();
            damage.push((Tgt::Ent(me), BITE * tuning.get(Knob::DogBite)));
            sound.play(Sfx::Bite, Some(pos), 0.7);
        }

        let smart = (r.smart * smart_k).min(1.0);
        let my_eye = pos + Vec3::Y * if r.crouch { LOW() - 0.2 } else { EYE() };
        // Perception: the best visible foe.
        let foe = seen
            .iter()
            .filter(|s| s.tgt != Tgt::Ent(me))
            .filter(|s| {
                if enemy {
                    s.foe_of_enemy
                } else {
                    s.foe_of_friend
                }
            })
            .filter_map(|s| {
                let d = s.at.distance(my_eye);
                (d < s.range && d < RANGE() && !level.blocked(my_eye, s.at))
                    .then_some((s, d - s.bonus - if d < 15.0 { 15.0 } else { 0.0 }))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| (s.tgt, s.at));
        if enemy
            && seen.first().is_some_and(|s| s.tgt == Tgt::Player)
            && !level.blocked(my_eye, eye)
            && eye.distance(my_eye) < seen[0].range
        {
            r.knows = Some((player.feet(), now));
        }
        if let (Some(sq), true) = (squad.seen, squad.orders.contains_key(&me)) {
            r.knows = Some(sq);
        }
        match (foe, r.target) {
            (Some((t, _)), Some((old, _))) if t == old => r.seen_for += dt,
            (Some(_), _) => {
                r.seen_for = 0.0;
                r.react = r.rng.range(REACT().0, REACT().1) * (1.6 - smart);
            }
            (None, _) => r.seen_for = 0.0,
        }
        r.target = foe;

        // Decide.
        r.think_in -= dt;
        if r.think_in <= 0.0 {
            r.think_in = THINK() * r.rng.range(0.8, 1.2);
            let hiding = night && r.hide_roll < hide_k;
            let hurt = shootable.hp < r.max_hp * FLEE_HP();
            let goal = if let (true, Some((_, at))) = (hurt, foe) {
                hidden_spot(&level, &spots.0, pos, at, 30.0)
                    .map(Goal::Flee)
                    .unwrap_or(Goal::Fight(pos))
            } else if let Some(order) = squad.orders.get(&me) {
                *order
            } else if let Some((_, at)) = foe
                && !(hiding && at.distance(pos) > HIDE_SHOOT())
            {
                // From cover that sees the target, when one is near; else stay.
                let cover = spots
                    .0
                    .iter()
                    .filter(|s| s.pos.distance(pos) < 12.0 * (0.5 + smart))
                    .filter(|s| !level.blocked(s.pos + Vec3::Y * EYE(), at))
                    .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
                    .map(|s| s.pos);
                match r.goal {
                    Goal::Fight(p) if p.distance(pos) < 1.0 || cover == Some(p) => Goal::Fight(p),
                    _ => Goal::Fight(cover.unwrap_or(pos)),
                }
            } else if hiding {
                match r.goal {
                    Goal::Hide(p) => Goal::Hide(p),
                    _ => spots
                        .0
                        .iter()
                        .filter(|s| s.kind == SpotKind::Window)
                        .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
                        .map_or(Goal::Wander(pos), |s| Goal::Hide(s.pos)),
                }
            } else if let (true, Some((p, t))) = (enemy, r.knows)
                && now - t < MEMORY()
                && p.distance(pos) > 2.0
            {
                Goal::Hunt(p)
            } else if !enemy && player.feet().distance(pos) > 14.0 && !player.dead {
                let back = flat(pos - player.feet()).normalize_or(Vec3::X);
                Goal::Follow(on_ground(&level, player.feet() + back * 7.0))
            } else if let Some((e, p)) = arts
                .iter()
                .filter(|(e, p)| p.distance(pos) < 120.0 && !taken_artifacts.contains(e))
                .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
            {
                Goal::Artifact(*e, on_ground(&level, *p))
            } else {
                match r.goal {
                    Goal::Wander(p) if p.distance(pos) > 2.0 && r.fails < 3 => Goal::Wander(p),
                    _ => {
                        r.fails = 0;
                        // Now and then a roof (where ropes help), else a random place.
                        let roof = r.rng.chance(0.25 * smart);
                        let pick = if roof {
                            spots
                                .0
                                .iter()
                                .filter(|s| s.kind == SpotKind::Roof && s.pos.distance(pos) < 50.0)
                                .nth(r.rng.below(8) as usize)
                                .map(|s| s.pos)
                        } else {
                            None
                        };
                        Goal::Wander(pick.unwrap_or_else(|| {
                            let a = r.rng.range(0.0, std::f32::consts::TAU);
                            on_ground(
                                &level,
                                pos + Vec3::new(a.cos(), 0.0, a.sin()) * r.rng.range(20.0, 45.0),
                            )
                        }))
                    }
                }
            };
            if goal.dest().distance(r.goal.dest()) > 1.5 {
                r.path.clear();
                r.path_to = None;
                r.want_search = None;
            }
            r.goal = goal;
        }
        if let Goal::Hide(_) = r.goal {
            new_intel.hiding += 1;
        }

        // Move.
        let dest = r.goal.dest();
        let speed_now = if r.goal.sneaky() && foe.is_some() {
            SNEAK()
        } else {
            RUN()
        } * r.speed
            * speed_k;
        let mut p = pos;
        let arrived = flat(dest - p).length() < 0.8 && (dest.y - p.y).abs() < 1.2;
        if let Some(mut m) = r.moving {
            m.t += dt;
            let k = (m.t / m.dur).min(1.0);
            p = m.from.lerp(m.to, k) + Vec3::Y * m.arc * 4.0 * k * (1.0 - k);
            if k >= 1.0 {
                p = m.to;
                r.moving = None;
            } else {
                r.moving = Some(m);
            }
        } else if !arrived {
            // Follow the path, else straight when the way is clear, else ask for a search.
            while r.path.front().is_some_and(|w| flat(w.0 - p).length() < 0.5) {
                r.path.pop_front();
            }
            if let Some(&(w, jump)) = r.path.front()
                && jump
            {
                r.path.pop_front();
                r.moving = Some(Move {
                    from: p,
                    to: w,
                    t: 0.0,
                    dur: (w.distance(p) / JUMP_SPEED()).max(0.2),
                    arc: 1.5,
                    tie: None,
                });
            } else {
                let toward = r.path.front().map_or(dest, |w| w.0);
                let straight = r.path.is_empty() && clear_way(&level, p, dest);
                if r.path.is_empty() && !straight && r.want_search.is_none() {
                    r.want_search = Some(dest);
                }
                if !r.path.is_empty() || straight {
                    let d = flat(toward - p).normalize_or(Vec3::Z);
                    if let Some((np, _)) = step_toward(
                        &level,
                        p,
                        d,
                        speed_now * dt,
                        if r.fails % 2 == 0 { 1.0 } else { -1.0 },
                    ) {
                        p = np;
                    }
                }
            }
            // Path search (one per frame for all rivals); a rope when it falls short of a higher goal.
            if let Some(to) = r.want_search
                && searches > 0
            {
                searches -= 1;
                r.want_search = None;
                let reach = (
                    SEARCH.0 * (0.5 + 0.6 * smart),
                    (SEARCH.1 as f32 * (0.4 + 0.6 * smart)) as usize,
                );
                let path = find_path(&level, p, to, reach);
                let end = path
                    .as_ref()
                    .and_then(|v| v.last().map(|w| w.0))
                    .unwrap_or(p);
                let short = end.distance(to) > 3.0;
                if short {
                    r.fails += 1;
                }
                let rope = (short
                    && (to.y - p.y > ROPE_UP() || end.distance(to) > 10.0)
                    && r.rope_roll < 0.5 * rope_k)
                    .then(|| throw_rope(&level, p, to))
                    .flatten();
                if let Some(m) = rope {
                    r.path.clear();
                    r.moving = Some(m);
                    commands.spawn((
                        Mesh3d(assets.cube.clone()),
                        MeshMaterial3d(assets.rope.clone()),
                        Transform::default(),
                        NotShadowCaster,
                        RopeLine(me),
                    ));
                } else if let Some(v) = path {
                    r.path = v.into_iter().collect();
                    r.path_to = Some(to);
                }
            }
            // Stuck: a new search, then a new goal.
            r.stuck_t += dt;
            if r.stuck_t > STUCK_TIME() {
                if r.stuck_from.distance(p) < STUCK_MOVE() && r.moving.is_none() {
                    r.path.clear();
                    r.fails += 1;
                    r.want_search = Some(dest);
                    if r.fails >= 3 {
                        r.think_in = 0.0;
                        r.goal = Goal::Wander(p);
                    }
                }
                r.stuck_t = 0.0;
                r.stuck_from = p;
            }
        }
        // Collect an artifact within reach.
        if let Some((e, a)) = arts
            .iter()
            .find(|(e, a)| a.distance(p + Vec3::Y * 0.9) < 1.6 && !taken_artifacts.contains(e))
        {
            let _ = a;
            taken_artifacts.push(*e);
            r.artifacts += 1;
            r.think_in = 0.0;
        }
        new_intel.carried += r.artifacts;

        // Face the target, else the way it goes; crouch while sneaking, hiding or fleeing and not shooting.
        let look = foe.map(|(_, at)| at).unwrap_or(dest);
        let fd = flat(look - p);
        if fd.length() > 0.1 && r.moving.is_none_or(|m| m.tie.is_none()) {
            r.yaw = (-fd.x).atan2(-fd.z);
        }
        let shooting_soon = foe.is_some() && r.seen_for > r.react * 0.7;
        r.crouch = r.moving.is_none()
            && (arrived || r.goal.sneaky())
            && matches!(
                r.goal,
                Goal::Hide(_) | Goal::Flee(_) | Goal::Slot(_) | Goal::Fight(_)
            )
            && !shooting_soon;
        shootable.height = if r.crouch { LOW() } else { TALL() };
        tf.translation = p;
        tf.rotation = Quat::from_rotation_y(r.yaw);
        tf.scale = Vec3::new(1.0, if r.crouch { LOW() / TALL() } else { 1.0 }, 1.0);

        // Shoot.
        r.fire_in -= dt;
        if let Some(t) = r.reload.as_mut() {
            *t += dt;
            if *t >= RELOAD() {
                r.reload = None;
                r.ammo = MAGAZINE;
            }
        }
        if let Some((tgt, at)) = foe
            && r.seen_for >= r.react
            && r.fire_in <= 0.0
            && r.reload.is_none()
            && r.moving.is_none_or(|m| m.tie.is_none())
        {
            if r.ammo == 0 {
                r.reload = Some(0.0);
                continue;
            }
            r.ammo -= 1;
            r.fire_in = r.rng.range(FIRE_GAP().0, FIRE_GAP().1);
            let muzzle =
                p + Vec3::Y * 1.36 + Quat::from_rotation_y(r.yaw) * Vec3::new(0.0, 0.0, -0.7);
            let d = at.distance(muzzle);
            let mut chance = r.aim * aim_k * (1.0 - d / (RANGE() * 1.4)).max(0.05);
            if tgt == Tgt::Player {
                chance *= match player.motion() {
                    Motion::Run => 0.55,
                    Motion::Air => 0.5,
                    _ => 1.0,
                } * if player.crouched() { 0.8 } else { 1.0 };
            }
            let hit = r.rng.chance(chance.clamp(0.02, 0.95));
            let end = if hit {
                at
            } else {
                let side = Vec3::new(
                    r.rng.range(-1.0, 1.0),
                    r.rng.range(-0.6, 0.8),
                    r.rng.range(-1.0, 1.0),
                );
                at + side.normalize_or(Vec3::Y) * r.rng.range(0.6, 2.0)
                    + (at - muzzle).normalize_or(Vec3::Z) * 6.0
            };
            sound.play(Sfx::Shot, Some(muzzle), 0.55);
            noises.make(p, HEAR_SHOT());
            spawn_tracer(&mut commands, &assets, muzzle, end);
            if hit {
                let dmg = match tgt {
                    Tgt::Player => DAMAGE(),
                    Tgt::Ent(e) if snapshot.iter().any(|s| s.0 == e) => DAMAGE() * 1.5,
                    Tgt::Ent(_) => CREATURE_DAMAGE(),
                } * dmg_k;
                damage.push((tgt, dmg));
                sound.play(Sfx::Hit, Some(at), 0.8);
            }
        }
    }

    // Damage after all have acted.
    for (tgt, dmg) in damage {
        match tgt {
            Tgt::Player => player.hurt(dmg),
            Tgt::Ent(e) => {
                if let Ok((_, tf, _, mut s, _)) = rivals.get_mut(e) {
                    if s.hp > 0.0 {
                        s.hp -= dmg;
                        if s.hp <= 0.0 {
                            commands.entity(e).insert(Killed::default());
                            sound.play(Sfx::Kill, Some(tf.translation), 1.0);
                        }
                    }
                } else if let Ok((_, tf, mut s, b)) = others.get_mut(e)
                    && s.hp > 0.0
                {
                    s.hp -= dmg;
                    if s.hp <= 0.0 {
                        commands.entity(e).insert(Killed::default());
                        let cry = if b.0 == Kind::Stranger {
                            Sfx::Kill
                        } else {
                            Sfx::Yelp
                        };
                        sound.play(cry, Some(tf.translation), 0.9);
                    }
                }
            }
        }
    }
    for e in taken_artifacts {
        commands.entity(e).despawn();
    }
    let feet = player.feet();
    for (_, p, enemy) in &snapshot {
        if *enemy && p.distance(feet) < 60.0 {
            new_intel.enemies_near += 1;
        }
        if !*enemy && p.distance(feet) < 40.0 {
            new_intel.friends += 1;
        }
    }
    *intel = new_intel;
}

/// A cover spot within `radius` of `pos` hidden from `threat` (nearest first).
fn hidden_spot(
    level: &Level,
    spots: &[Spot],
    pos: Vec3,
    threat: Vec3,
    radius: f32,
) -> Option<Vec3> {
    spots
        .iter()
        .filter(|s| s.pos.distance(pos) < radius && s.pos.distance(threat) > 6.0)
        .filter(|s| level.blocked(threat, s.pos + Vec3::Y * 1.2))
        .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
        .map(|s| s.pos)
}

/// A rope thrown from `from` toward a place `to` (aimed a meter above it, within `ROPE_RANGE`): tied where the
/// line hits, landing on top of what it hit (a floor, roof or ledge) when that brings the rival closer to `to`.
fn throw_rope(level: &Level, from: Vec3, to: Vec3) -> Option<Move> {
    let hand = from + Vec3::Y * EYE();
    let dir = (to + Vec3::Y * 1.0 - hand).normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }
    let (t, n) = level.raycast(hand, dir, ROPE_RANGE())?;
    if t < 3.0 {
        return None;
    }
    let tie = hand + dir * t;
    // On a floor or roof it lands there; on a wall it climbs over the top within 3 m.
    let land = if n.y > 0.5 {
        tie
    } else {
        let over = tie - n * 0.6;
        let g = ground(level, over, 3.0)?;
        if g < tie.y - 0.5 {
            return None;
        }
        Vec3::new(over.x, g, over.z)
    };
    let room = !level.blocked(land + Vec3::Y * 0.2, land + Vec3::Y * TALL());
    (room && land.distance(to) + 4.0 < from.distance(to)).then(|| Move {
        from,
        to: land,
        t: 0.0,
        dur: (land.distance(from) / ROPE_SPEED()).max(0.5),
        arc: -0.6,
        tie: Some(tie),
    })
}

fn spawn_tracer(commands: &mut Commands, a: &RivalAssets, from: Vec3, to: Vec3) {
    let len = from.distance(to);
    commands.spawn((
        Mesh3d(a.cube.clone()),
        MeshMaterial3d(a.tracer.clone()),
        Transform::from_translation((from + to) / 2.0)
            .looking_at(to, Vec3::Y)
            .with_scale(Vec3::new(0.02, 0.02, len)),
        NotShadowCaster,
        Tracer(TRACER()),
    ));
}

/// Tracers fade, ropes follow their riders, jackets and armbands show the side.
#[allow(clippy::type_complexity)]
fn effects(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<RivalAssets>,
    mut tracers: Query<(Entity, &mut Tracer)>,
    mut ropes: Query<(Entity, &RopeLine, &mut Transform), Without<Rival>>,
    rivals: Query<(&Rival, &Transform, &Children), Without<RopeLine>>,
    mut parts: Query<(
        &mut MeshMaterial3d<StandardMaterial>,
        Has<Jacket>,
        Has<Band>,
    )>,
) {
    for (e, mut t) in &mut tracers {
        t.0 -= time.delta_secs();
        if t.0 <= 0.0 {
            commands.entity(e).despawn();
        }
    }
    for (e, line, mut tf) in &mut ropes {
        let Ok((r, rtf, _)) = rivals.get(line.0) else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(tie) = r.moving.and_then(|m| m.tie) else {
            commands.entity(e).despawn();
            continue;
        };
        let hand = rtf.translation + Vec3::Y * 2.0;
        let len = hand.distance(tie);
        *tf = Transform::from_translation((hand + tie) / 2.0)
            .looking_at(tie, Vec3::Y)
            .with_scale(Vec3::new(0.035, 0.035, len));
    }
    for (r, _, children) in &rivals {
        for c in children.iter() {
            if let Ok((mut mat, jacket, band)) = parts.get_mut(c) {
                let want = match (jacket, band, r.enemy) {
                    (true, _, true) => &assets.enemy,
                    (true, _, false) => &assets.friend,
                    (_, true, true) => &assets.enemy_band,
                    (_, true, false) => &assets.friend_band,
                    _ => continue,
                };
                if mat.0 != *want {
                    mat.0 = want.clone();
                }
            }
        }
    }
}

/// A killed rival falls over and lies `BODY_TIME` s; the player takes the artifacts it carried by walking to it.
fn die(
    mut commands: Commands,
    time: Res<Time>,
    mut found: ResMut<Found>,
    mut sound: ResMut<SoundQueue>,
    player: Single<&Player, Without<Rival>>,
    mut dead: Query<(Entity, &mut Transform, &mut Killed, &mut Rival)>,
) {
    for (e, mut tf, mut k, mut r) in &mut dead {
        if k.from.is_none() {
            k.from = Some(tf.rotation);
            r.moving = None;
            tf.scale = Vec3::ONE;
        }
        k.t += time.delta_secs();
        let fall = (k.t / 0.6).min(1.0);
        tf.rotation = k.from.unwrap_or_default()
            * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 * fall * fall);
        if r.artifacts > 0 && player.feet().distance(tf.translation) < LOOT() && !player.dead {
            found.0 += r.artifacts;
            r.artifacts = 0;
            sound.play(Sfx::Switch, None, 0.6);
        }
        if k.t > BODY_TIME() {
            commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::test_building;

    /// The intel text names enemies, friends, the squad and its plan.
    #[test]
    fn intel_in_words() {
        let i = RivalIntel {
            enemies_near: 3,
            friends: 1,
            squad: 3,
            plan: Plan::Surround,
            hiding: 0,
            carried: 2,
        };
        let t = i.text();
        assert!(t.contains("3 enemies"), "{t}");
        assert!(t.contains("plan surround"), "{t}");
        assert!(t.contains("2 artifacts"), "{t}");
    }

    /// Cover near a slot prefers a corner or window over a roof, and skips spots already taken.
    #[test]
    fn cover_prefers_corners_and_skips_taken() {
        let spot = |x: f32, kind| Spot {
            pos: Vec3::new(x, 0.0, 0.0),
            escapes: Vec::new(),
            kind,
        };
        let spots = vec![
            spot(1.0, SpotKind::Roof),
            spot(3.0, SpotKind::Corner),
            spot(6.0, SpotKind::Window),
        ];
        assert_eq!(
            cover_near(&spots, Vec3::ZERO, &[]),
            Some(Vec3::new(3.0, 0.0, 0.0))
        );
        assert_eq!(
            cover_near(&spots, Vec3::ZERO, &[Vec3::new(3.0, 0.0, 0.0)]),
            Some(Vec3::new(6.0, 0.0, 0.0))
        );
        assert_eq!(cover_near(&spots, Vec3::new(50.0, 0.0, 0.0), &[]), None);
        // The test building exists for path tests elsewhere; its boxes are valid here too.
        assert!(!test_building(2).is_empty());
    }
}
