//! Strangers (watchers): tall dark figures with a pale face and glowing eyes. A director keeps a few of them
//! around the player, appearing at any time: each starts hidden at the end of one of its spot's escapes
//! (the cover, chosen out of the player's line of sight), creeps out to the spot (to a window, around a
//! corner, to a roof edge) and watches the player. Seen for a moment, approached within `FLEE`, or after
//! watching long enough, it goes back the way it came (or along another escape that ends out of sight) and
//! is gone once something blocks the view. If its cover turns out to be in view, it ducks down out of sight
//! instead of standing there. Closer than `CATCH` it ducks at once (never caught).
//! Strangers do not see the player by themselves: one notices the player (and turns pink on the radar for
//! `AWARE_TIME` s) when the player is in its line of sight within `Exposure` (close, not crouching, on a
//! rope, the flashlight on) or when it hears a noise the player made (`Noises`: steps, landings, shots;
//! then it calls the dogs near it to that place). One that sees the player tells everyone: all strangers
//! turn pink (`Spotted`) and every dog is guided to the player's place (`DogCall` with `seen`).
//! Sides (`Tuning::strangers`, rolled by each stranger when it appears; as designed all enemies, the above):
//! a neutral one watches and hides the same way but never calls the dogs and never turns pink; a friendly one
//! (green eyes) takes only a spot from which it sees the player, does not run from the player's look or approach (it goes only after its watch time), and when
//! it sees a hostile creature or an enemy player hunting the player it helps once: it calls the friends
//! (`StrangerHelp::call`: friend packs and friendly players come for that enemy) and whistles from its spot
//! (`StrangerHelp::whistle`: the hunters near it run there for `WHISTLE_TIME` s) while it ducks back into cover.
//! A neutral or friendly one the player shoots (a friend only with friendly fire) is provoked: an enemy for
//! good, it runs back to cover and calls the dogs to the player (with `provoke` off it only runs back).
//! A bullet kills it (`Killed`): it falls backwards, its eyes go out, it sinks into the ground.
//! The settings (`tuning`): size 0.5-3 (model, hit box and head height), speed (creeping and running) and
//! health factors, read live for new strangers and applied to the living ones on a change (`restyle`, health
//! keeps its share); the body and eye colours (`world::WorldLook`; none: as designed, a friend's green eyes
//! stay unless an eye colour is set) change the shared materials in place.

use bevy::prelude::*;

use crate::calls::{Calls, Thing};
use crate::flashlight::Exposure;
use crate::level::{Level, Spot, SpotKind, WorldCut};
use crate::player::Player;
use crate::sound::{Noises, Sfx, SoundQueue};
use crate::targets::{
    Attacker, Blip, Group, Killed, Kind, Reaction, Shootable, Side, Sided, effective, hit_by_player,
};
use crate::tuning::{Knob, Tuning};

pub struct WatchersPlugin;

impl Plugin for WatchersPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Spots(Vec::new()))
            .insert_resource(DogCall(None))
            .insert_resource(Spotted(0.0))
            .insert_resource(StrangerHelp::default())
            .add_systems(Startup, setup_watchers)
            .add_systems(
                Update,
                (collect_spots, restyle, direct, take_strikes, watch, die).chain(),
            );
    }
}

/// A weapon's effects on the strangers (`targets::Struck`): befriended, a friend from now on (no longer
/// provoked); enraged, provoked (an enemy for good); healed, health up to a stranger's full health. Sizes
/// do not change.
fn take_strikes(
    mut struck: MessageReader<crate::targets::Struck>,
    mut strangers: Query<(&mut Watcher, &mut Shootable), Without<Killed>>,
    tuning: Res<Tuning>,
) {
    use crate::targets::Strike;
    let full = STRANGER_HP() * tuning.get(Knob::StrangerHealth);
    for s in struck.read() {
        let Ok((mut w, mut body)) = strangers.get_mut(s.target) else {
            continue;
        };
        match s.what {
            Strike::Befriend => {
                w.side = Side::Friend;
                w.provoked = false;
            }
            Strike::Enrage => w.provoked = true,
            Strike::Heal(hp) => body.hp = healed(body.hp, hp, full),
            Strike::Resize(_) => {}
        }
    }
}

/// A stranger's hit points after a heal of `hp`: up to its full health (`full`, the strangers' health setting
/// in), never below what it has.
fn healed(now: f32, hp: f32, full: f32) -> f32 {
    (now + hp).min(full.max(now))
}

/// Strangers around the player at most, and how often the director tries to bring a new one.
#[allow(non_snake_case)]
#[inline]
fn MAX_ACTIVE() -> usize {
    crate::params::get(crate::params::WATCHERS_MAX_ACTIVE)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn SPAWN_EVERY() -> (f32, f32) {
    (
        crate::params::get(crate::params::WATCHERS_SPAWN_EVERY_LO),
        crate::params::get(crate::params::WATCHERS_SPAWN_EVERY_HI),
    )
}
/// Distance range from the player for a new stranger's spot.
#[allow(non_snake_case)]
#[inline]
fn SPAWN_DIST() -> (f32, f32) {
    (
        crate::params::get(crate::params::WATCHERS_SPAWN_DIST_LO),
        crate::params::get(crate::params::WATCHERS_SPAWN_DIST_HI),
    )
}
/// Spot kind weights: mostly windows and corners, roofs now and then.
const WEIGHTS: [(SpotKind, f32); 3] = [
    (SpotKind::Window, 0.5),
    (SpotKind::Corner, 0.4),
    (SpotKind::Roof, 0.1),
];
/// Closer than this it goes back into cover; closer than `CATCH` it ducks at once.
#[allow(non_snake_case)]
#[inline]
fn FLEE() -> f32 {
    crate::params::get(crate::params::WATCHERS_FLEE)
}
#[allow(non_snake_case)]
#[inline]
fn CATCH() -> f32 {
    crate::params::get(crate::params::WATCHERS_CATCH)
}
/// Seen this long (random in the range) and it goes back.
#[allow(non_snake_case)]
#[inline]
fn REACT() -> (f32, f32) {
    (
        crate::params::get(crate::params::WATCHERS_REACT_LO),
        crate::params::get(crate::params::WATCHERS_REACT_HI),
    )
}
/// Watches at most this long (random) before going back on its own.
#[allow(non_snake_case)]
#[inline]
fn LINGER() -> (f32, f32) {
    (
        crate::params::get(crate::params::WATCHERS_LINGER_LO),
        crate::params::get(crate::params::WATCHERS_LINGER_HI),
    )
}
/// Creeping out, going back.
#[allow(non_snake_case)]
#[inline]
fn CREEP_SPEED() -> f32 {
    crate::params::get(crate::params::WATCHERS_CREEP_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn RUN_SPEED() -> f32 {
    crate::params::get(crate::params::WATCHERS_RUN_SPEED)
}
/// In cover but still in view this long: it ducks.
#[allow(non_snake_case)]
#[inline]
fn COVER_GRACE() -> f32 {
    crate::params::get(crate::params::WATCHERS_COVER_GRACE)
}
#[allow(non_snake_case)]
#[inline]
fn DUCK_TIME() -> f32 {
    crate::params::get(crate::params::WATCHERS_DUCK_TIME)
}
/// Beyond this distance it is too small to count as seen by the player.
#[allow(non_snake_case)]
#[inline]
fn SEE_DIST() -> f32 {
    crate::params::get(crate::params::WATCHERS_SEE_DIST)
}
/// Hit points (a pistol hit does `weapon::PISTOL_DAMAGE`).
#[allow(non_snake_case)]
#[inline]
fn STRANGER_HP() -> f32 {
    crate::params::get(crate::params::WATCHERS_STRANGER_HP)
}
/// A stranger that noticed the player stays alerted this long.
#[allow(non_snake_case)]
#[inline]
fn AWARE_TIME() -> f32 {
    crate::params::get(crate::params::WATCHERS_AWARE_TIME)
}
/// Head height above the feet, the target of lines of sight.
#[allow(non_snake_case)]
#[inline]
fn HEAD() -> f32 {
    crate::params::get(crate::params::WATCHERS_HEAD)
}
/// Death: falling over takes `FALL`, then it lies until `LIE`, then sinks into the ground until `SINK`.
#[allow(non_snake_case)]
#[inline]
fn FALL() -> f32 {
    crate::params::get(crate::params::WATCHERS_FALL)
}
#[allow(non_snake_case)]
#[inline]
fn LIE() -> f32 {
    crate::params::get(crate::params::WATCHERS_LIE)
}
#[allow(non_snake_case)]
#[inline]
fn SINK() -> f32 {
    crate::params::get(crate::params::WATCHERS_SINK)
}
/// How far a friendly stranger sees a hunter of the player (as far as it watches the player from: its spots
/// are up to 80 m away), how often it looks, and how long its whistle draws the hunters near it (within
/// `WHISTLE_RANGE`) to its spot.
const HELP_SIGHT: f32 = 90.0;
const HELP_EVERY: f32 = 0.5;
/// A called stranger watches this long while seen before it flees, and this long at most.
const CALLED_REACT: f32 = 8.0;
const CALLED_LINGER: f32 = 30.0;
const WHISTLE_TIME: f32 = 6.0;
pub(crate) const WHISTLE_RANGE: f32 = 90.0;

/// Spots of the loaded chunks.
#[derive(Resource)]
struct Spots(Vec<Spot>);

/// What friendly strangers do for the player: the enemy one saw hunting the player (whom, where it is, where
/// the stranger stands; for one frame, so every system sees it once), the spot it whistles from and the
/// seconds left, news for the watch (it tells once), and how often strangers helped (a script counts it).
#[derive(Resource, Default)]
pub(crate) struct StrangerHelp {
    pub(crate) call: Option<(Entity, Vec3, Vec3)>,
    pub(crate) whistle: Option<(Vec3, f32)>,
    pub(crate) news: bool,
    pub(crate) helped: u32,
}

/// The latest call for dogs: where the player is (or a noise was), from where, and whether the stranger sees
/// the player (then it guides the dogs to the player's exact place; a noise only calls the dogs near it).
#[derive(Resource)]
pub struct DogCall(pub Option<(Vec3, Vec3, bool)>);

/// Seconds left while all strangers know where the player is (one of them saw the player).
#[derive(Resource)]
struct Spotted(f32);

#[derive(Component)]
struct Eye;

enum State {
    /// Moving along `path` (toward the spot when creeping out, toward cover when going back).
    Move {
        path: Vec<Vec3>,
        next: usize,
        speed: f32,
        out: bool,
    },
    /// At the spot, watching; `seen` counts how long the player has seen it.
    Watch { seen: f32 },
    /// In cover: gone as soon as the view is blocked, ducks if not.
    Cover,
    /// Ducking (shrinking down), then gone.
    Duck,
}

#[derive(Component)]
struct Watcher {
    spot: Spot,
    /// The escape it came out of (and goes back along unless another one hides it better).
    escape: Vec<Vec3>,
    state: State,
    clock: f32,
    react: f32,
    linger: f32,
    /// Seconds left alerted (it noticed the player).
    aware: f32,
    /// Its side as it appeared, whether the player provoked it, whether it has helped already, and the
    /// time until it looks for hunters again (a friend).
    side: Side,
    provoked: bool,
    helped: bool,
    look_in: f32,
    /// Called by the player (`calls::Calls`): it stays when the strangers' number is 0.
    called: bool,
    /// Its roll for the strangers' sides (`Sides::pick`): it follows a change of them, as creatures do.
    roll: f32,
    /// Called with a side of its own ("spawn a friendly stranger"): it keeps that side.
    own_side: bool,
}

#[derive(Resource)]
struct WatcherAssets {
    cube: Handle<Mesh>,
    body: Handle<StandardMaterial>,
    /// Pale, faintly glowing head: it shows in the dark rooms where the black body doesn't.
    face: Handle<StandardMaterial>,
    eyes: Handle<StandardMaterial>,
    /// A friendly stranger's green eyes.
    friend_eyes: Handle<StandardMaterial>,
}

fn setup_watchers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(WatcherAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        body: materials.add(StandardMaterial {
            base_color: Color::srgb(0.03, 0.03, 0.04),
            perceptual_roughness: 1.0,
            ..default()
        }),
        face: materials.add(StandardMaterial {
            base_color: Color::srgb(0.78, 0.76, 0.72),
            emissive: LinearRgba::rgb(0.25, 0.24, 0.22),
            perceptual_roughness: 1.0,
            ..default()
        }),
        eyes: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.9, 0.6),
            emissive: LinearRgba::rgb(30.0, 20.0, 6.0),
            unlit: true,
            ..default()
        }),
        friend_eyes: materials.add(StandardMaterial {
            base_color: Color::srgb(0.2, 1.0, 0.3),
            emissive: LinearRgba::rgb(4.0, 30.0, 6.0),
            unlit: true,
            ..default()
        }),
    });
}

/// New chunks' spots join the pool, unloaded ones leave it; a new world (N) clears everything. Where the world
/// changed, a spot keeps only a floor and escapes that are still there (`Level::keep_spot`), and a stranger at
/// a spot that is gone leaves.
fn collect_spots(
    mut commands: Commands,
    mut level: ResMut<Level>,
    mut spots: ResMut<Spots>,
    keys: Res<ButtonInput<KeyCode>>,
    old: Query<(Entity, &Watcher)>,
    mut epoch: Local<u32>,
    mut cuts: MessageReader<WorldCut>,
) {
    // A new world, or the city rebuilt with new building settings: everyone starts over.
    let rebuilt = level.epoch != *epoch;
    *epoch = level.epoch;
    if keys.just_pressed(KeyCode::KeyN) || rebuilt {
        for (e, _) in &old {
            commands.entity(e).despawn();
        }
        spots.0.clear();
    }
    for chunk in std::mem::take(&mut level.new_spots) {
        spots.0.extend(chunk);
    }
    let level = &*level;
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    let hit = |s: &Spot| cuts.iter().any(|c| c.near(s.pos, 6.0));
    spots
        .0
        .retain_mut(|s| level.loaded(s.pos) && (!hit(s) || level.keep_spot(s)));
    for (e, w) in &old {
        if hit(&w.spot) && !level.keep_spot(&mut w.spot.clone()) {
            commands.entity(e).despawn();
        }
    }
}

/// The player sees a point: on screen (well inside the view), near enough and nothing in between.
fn player_sees(level: &Level, eye: Vec3, forward: Vec3, p: Vec3) -> bool {
    let to = p - eye;
    to.length() < SEE_DIST() && to.normalize().dot(forward) > 0.75 && !level.blocked(eye, p)
}

fn end(e: &[Vec3]) -> Vec3 {
    e[e.len() - 1]
}

/// The escape of the spot that ends out of the player's line of sight (the shortest such), if any.
fn hidden_escape(level: &Level, eye: Vec3, spot: &Spot) -> Option<Vec<Vec3>> {
    let length = |e: &Vec<Vec3>| {
        let mut from = spot.pos;
        e.iter()
            .map(|&p| {
                let d = p.distance(from);
                from = p;
                d
            })
            .sum::<f32>()
    };
    spot.escapes
        .iter()
        .filter(|e| level.blocked(eye, end(e) + Vec3::Y * HEAD()))
        .min_by(|a, b| length(a).total_cmp(&length(b)))
        .cloned()
}

/// A spot for a friendly stranger, looked for from `from` on through the list: at a fitting distance, the
/// player in view from its head, with an escape that ends out of the player's sight.
fn friend_spot<'a>(
    level: &Level,
    spots: &'a [Spot],
    eye: Vec3,
    from: usize,
) -> Option<(&'a Spot, Vec<Vec3>)> {
    let n = spots.len();
    (0..n)
        .map(|i| &spots[(from + i) % n])
        .filter(|s| (SPAWN_DIST().0..=SPAWN_DIST().1).contains(&s.pos.distance(eye)))
        .filter(|s| !level.blocked(s.pos + Vec3::Y * HEAD(), eye))
        .find_map(|s| hidden_escape(level, eye, s).map(|e| (s, e)))
}

/// Every few seconds, with fewer than `MAX_ACTIVE` strangers, one appears hidden in the cover of a spot
/// at a fitting distance and creeps out to it.
#[allow(clippy::too_many_arguments)]
fn direct(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<WatcherAssets>,
    spots: Res<Spots>,
    camera: Single<(&Transform, &Player)>,
    active: Query<(Entity, &Watcher), Without<Killed>>,
    mut level: ResMut<Level>,
    tuning: Res<Tuning>,
    mut timer: Local<f32>,
    mut calls: ResMut<Calls>,
) {
    let (camera, player) = *camera;
    // Called ones: in front of the player, out of the distance at which a stranger flees, watching at once;
    // all of them go when the player clears them.
    let (clear, orders) = calls.take(Thing::Strangers);
    if clear {
        for (e, _) in &active {
            commands.entity(e).despawn();
        }
    }
    let eye = camera.translation;
    let mut called = 0;
    let mut next = 0;
    for (count, side) in orders {
        let at = crate::calls::places(
            &level,
            player.feet(),
            eye,
            camera.forward().as_vec3(),
            (next..next + count, FLEE() + 4.0, 3.0, 0.5),
        );
        next += count;
        for p in at {
            let roll = level.rng.unit();
            let back = Vec3::new(p.x - eye.x, 0.0, p.z - eye.z).normalize_or(Vec3::Z);
            let escape = vec![p, p + back * 4.0];
            let watcher = Watcher {
                spot: Spot {
                    pos: p,
                    escapes: vec![escape.clone()],
                    kind: SpotKind::Corner,
                },
                escape,
                state: State::Watch { seen: 0.0 },
                clock: 0.0,
                react: CALLED_REACT,
                linger: CALLED_LINGER,
                aware: 0.0,
                side: side.unwrap_or_else(|| tuning.strangers().pick(roll)),
                provoked: false,
                helped: false,
                look_in: HELP_EVERY,
                called: true,
                roll,
                own_side: side.is_some(),
            };
            spawn_watcher(&mut commands, &assets, p, watcher, &tuning);
            called += 1;
        }
    }
    let living = if clear { 0 } else { active.iter().count() };
    calls.note(Thing::Strangers, living + called);
    // The player's setting scales how many there are; none at 0 (those called stay).
    let max = (MAX_ACTIVE() as f32 * tuning.get(crate::tuning::Knob::Strangers)).round() as usize;
    if max == 0 {
        for (e, w) in &active {
            if !w.called {
                commands.entity(e).despawn();
            }
        }
        return;
    }
    *timer -= time.delta_secs();
    if *timer > 0.0 {
        return;
    }
    *timer = level.rng.range(SPAWN_EVERY().0, SPAWN_EVERY().1);
    if active.iter().count() >= max || spots.0.is_empty() {
        return;
    }
    // A few random tries: a spot at the right distance whose cover the player can't see.
    for _ in 0..12 {
        let rng = &mut level.rng;
        let r = rng.unit() * WEIGHTS.iter().map(|w| w.1).sum::<f32>();
        let mut acc = 0.0;
        let kind = WEIGHTS
            .iter()
            .find(|w| {
                acc += w.1;
                r <= acc
            })
            .map_or(SpotKind::Window, |w| w.0);
        let spot = &spots.0[rng.below(spots.0.len() as u32) as usize];
        let dist = spot.pos.distance(eye);
        if spot.kind != kind || dist < SPAWN_DIST().0 || dist > SPAWN_DIST().1 {
            continue;
        }
        let Some(escape) = hidden_escape(&level, eye, spot) else {
            continue;
        };
        let react = level.rng.range(REACT().0, REACT().1);
        let linger = level.rng.range(LINGER().0, LINGER().1);
        let roll = level.rng.unit();
        let side = tuning.strangers().pick(roll);
        // A friend watches over the player: it takes only a spot from which it sees the player (else it would
        // never see what hunts the player), the next such one in the list when this one does not.
        let (spot, escape) =
            if side == Side::Friend && level.blocked(spot.pos + Vec3::Y * HEAD(), eye) {
                let from = level.rng.below(spots.0.len() as u32) as usize;
                match friend_spot(&level, &spots.0, eye, from) {
                    Some(found) => found,
                    None => return,
                }
            } else {
                (spot, escape)
            };
        // From the cover back through the waypoints to the spot.
        let mut path: Vec<Vec3> = escape.iter().rev().skip(1).copied().collect();
        path.push(spot.pos);
        let watcher = Watcher {
            spot: spot.clone(),
            escape: escape.clone(),
            state: State::Move {
                path,
                next: 0,
                speed: CREEP_SPEED(),
                out: true,
            },
            clock: 0.0,
            react,
            linger,
            aware: 0.0,
            side,
            provoked: false,
            helped: false,
            look_in: HELP_EVERY,
            called: false,
            roll,
            own_side: false,
        };
        spawn_watcher(&mut commands, &assets, end(&escape), watcher, &tuning);
        return;
    }
}

/// The designed colours of the body, the eyes and a friend's eyes (base and glow).
const BODY: Color = Color::srgb(0.03, 0.03, 0.04);
const EYES: (Color, LinearRgba) = (Color::srgb(1.0, 0.9, 0.6), LinearRgba::rgb(30.0, 20.0, 6.0));
const FRIEND_EYES: (Color, LinearRgba) =
    (Color::srgb(0.2, 1.0, 0.3), LinearRgba::rgb(4.0, 30.0, 6.0));

/// The glow of eyes of a colour set by the player: as bright as the designed eyes.
fn eye_glow(c: Color) -> LinearRgba {
    let l = c.to_linear();
    let peak = l.red.max(l.green).max(l.blue).max(0.05);
    LinearRgba::rgb(l.red, l.green, l.blue) * (30.0 / peak)
}

/// On a change of the settings: the living strangers take a new size (model and hit box; a ducking one
/// keeps shrinking at its size) and a new health factor (keeping their share of health); the shared body
/// and eye materials take the colours set.
fn restyle(
    tuning: Res<Tuning>,
    assets: Res<WatcherAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut living: Query<(&Watcher, &mut Transform, &mut Shootable), Without<Killed>>,
    mut last: Local<Option<(f32, f32)>>,
) {
    if !tuning.is_changed() {
        return;
    }
    let (size, health) = (
        tuning.get(Knob::StrangerSize),
        tuning.get(Knob::StrangerHealth),
    );
    let (was_size, was_health) = last.unwrap_or((1.0, 1.0));
    if (was_size, was_health) != (size, health) {
        for (w, mut tf, mut body) in &mut living {
            if !matches!(w.state, State::Duck) {
                tf.scale = Vec3::splat(size);
            }
            body.half = HALF * size;
            body.height = TALL * size;
            body.hp *= health / was_health;
        }
    }
    *last = Some((size, health));
    let world = &tuning.world;
    let mut paint = |h: &Handle<StandardMaterial>, base: Color, glow: Option<LinearRgba>| {
        let same = materials
            .get(h)
            .is_some_and(|m| m.base_color == base && glow.is_none_or(|g| m.emissive == g));
        if !same && let Some(mut m) = materials.get_mut(h) {
            m.base_color = base;
            if let Some(g) = glow {
                m.emissive = g;
            }
        }
    };
    paint(&assets.body, world.stranger_color.unwrap_or(BODY), None);
    let (eyes, friend) = match world.stranger_eyes {
        Some(c) => ((c, eye_glow(c)), (c, eye_glow(c))),
        None => (EYES, FRIEND_EYES),
    };
    paint(&assets.eyes, eyes.0, Some(eyes.1));
    paint(&assets.friend_eyes, friend.0, Some(friend.1));
}

/// A stranger's hit box: half width and height as designed (the size setting multiplies them).
const HALF: f32 = 0.25;
const TALL: f32 = 2.6;

fn spawn_watcher(
    commands: &mut Commands,
    assets: &WatcherAssets,
    at: Vec3,
    watcher: Watcher,
    tuning: &Tuning,
) {
    let (size, health) = (
        tuning.get(Knob::StrangerSize),
        tuning.get(Knob::StrangerHealth),
    );
    let part = |center: Vec3, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(center).with_scale(size),
        )
    };
    let eyes = if watcher.side == Side::Friend {
        &assets.friend_eyes
    } else {
        &assets.eyes
    };
    // Modeled facing local -z: thin body, long neck, pale head, two eyes on the front.
    commands
        .spawn((
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
            Visibility::default(),
            Sided::new(Group::Stranger, watcher.side),
            watcher,
            Shootable::new(
                Kind::Stranger,
                HALF * size,
                TALL * size,
                STRANGER_HP() * health,
            ),
            Blip(Kind::Stranger, false),
        ))
        .with_children(|c| {
            c.spawn(part(
                Vec3::new(0.0, 1.05, 0.0),
                Vec3::new(0.45, 2.1, 0.3),
                &assets.body,
            ));
            c.spawn(part(
                Vec3::new(0.0, 2.35, 0.0),
                Vec3::new(0.32, 0.4, 0.32),
                &assets.face,
            ));
            for x in [-0.08, 0.08] {
                c.spawn((
                    part(Vec3::new(x, 2.4, -0.17), Vec3::new(0.11, 0.08, 0.02), eyes),
                    Eye,
                ));
            }
        });
}

/// Back into cover: the escape that ends hidden now (its own if that still hides it), else its own.
fn go_back(w: &mut Watcher, level: &Level, eye: Vec3) {
    let path = if level.blocked(eye, end(&w.escape) + Vec3::Y * HEAD()) {
        w.escape.clone()
    } else {
        hidden_escape(level, eye, &w.spot).unwrap_or_else(|| w.escape.clone())
    };
    w.escape = path.clone();
    w.state = State::Move {
        path,
        next: 0,
        speed: RUN_SPEED(),
        out: false,
    };
}

/// The strangers' brains: sides, noticing the player, helping it (friends), moving along their paths.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn watch(
    time: Res<Time>,
    mut commands: Commands,
    camera: Single<(&Transform, &Player), Without<Watcher>>,
    mut watchers: Query<
        (
            Entity,
            &mut Watcher,
            &mut Transform,
            &mut Blip,
            &mut Shootable,
            &mut Sided,
            &Children,
        ),
        (Without<Killed>, Without<crate::destruction::Thrown>),
    >,
    others: Query<(Entity, &Transform, &Sided), (Without<Watcher>, Without<Killed>)>,
    mut eyes: Query<&mut MeshMaterial3d<StandardMaterial>, With<Eye>>,
    (level, exposure, noises, tuning, assets): (
        Res<Level>,
        Res<Exposure>,
        Res<Noises>,
        Res<Tuning>,
        Res<WatcherAssets>,
    ),
    (mut call, mut spotted, mut help, mut sound): (
        ResMut<DogCall>,
        ResMut<Spotted>,
        ResMut<StrangerHelp>,
        ResMut<SoundQueue>,
    ),
) {
    let dt = time.delta_secs();
    spotted.0 -= dt;
    // A call for the friends lasts one frame; a whistle its time.
    help.call = None;
    if let Some((_, left)) = &mut help.whistle {
        *left -= dt;
    }
    if help.whistle.is_some_and(|w| w.1 <= 0.0) {
        help.whistle = None;
    }
    let (camera, player) = *camera;
    let eye = camera.translation;
    let forward = camera.forward().as_vec3();
    let (provoke, friendly_fire) = (tuning.on(Knob::Provoke), tuning.on(Knob::FriendlyFire));
    let (size, speed_k) = (
        tuning.get(Knob::StrangerSize),
        tuning.get(Knob::StrangerSpeed),
    );
    for (e, mut w, mut tf, mut blip, mut body, mut sided, children) in &mut watchers {
        if !level.loaded(w.spot.pos) {
            commands.entity(e).despawn();
            continue;
        }
        let w = &mut *w;
        w.clock += dt;
        let head = tf.translation + Vec3::Y * HEAD() * size;
        let dist = tf.translation.distance(eye);
        // The strangers' sides changed: it follows them by its roll, a provocation ends with its old side.
        let rolled = tuning.strangers().pick(w.roll);
        if !w.own_side && rolled != w.side {
            w.side = rolled;
            w.provoked = false;
        }
        // Hit and alive: the player's bullet provokes a neutral (a friend with friendly fire), it runs back to
        // cover and calls the dogs; hurt by anything else, one that is no enemy runs back.
        let before = effective(w.side, w.provoked);
        let mut flee = false;
        match body.hurt_by.take() {
            Some(Attacker::Player) => match hit_by_player(before, provoke, friendly_fire) {
                Reaction::Provoked => {
                    w.provoked = true;
                    w.aware = AWARE_TIME();
                    spotted.0 = AWARE_TIME();
                    call.0 = Some((player.feet(), tf.translation, true));
                    flee = true;
                }
                Reaction::Flee => flee = true,
                Reaction::None => {}
            },
            Some(Attacker::Ent(_)) => flee = before != Side::Enemy,
            None => {}
        }
        let side = effective(w.side, w.provoked);
        if side != sided.side {
            sided.side = side;
            let look = if side == Side::Friend {
                &assets.friend_eyes
            } else {
                &assets.eyes
            };
            for c in children.iter() {
                if let Ok(mut m) = eyes.get_mut(c) {
                    m.0 = look.clone();
                }
            }
        }
        let enemy = side == Side::Enemy;
        let friend = side == Side::Friend;
        if flee && matches!(w.state, State::Watch { .. } | State::Move { out: true, .. }) {
            go_back(w, &level, eye);
        }
        if dist < CATCH() && !friend && !matches!(w.state, State::Duck) {
            w.state = State::Duck;
            w.clock = 0.0;
        }
        let mut facing = eye - tf.translation;
        // A noise the player made within earshot: an enemy notices, and the dogs near it are called there.
        if enemy
            && !matches!(w.state, State::Duck)
            && let Some(n) = noises.0.iter().find(|n| n.0.distance(tf.translation) < n.1)
        {
            call.0 = Some((n.0, tf.translation, false));
            w.aware = AWARE_TIME();
        }
        // In its line of sight and close enough (or exposed): an enemy sees the player and tells everyone.
        let out = matches!(w.state, State::Watch { .. } | State::Move { out: true, .. });
        if enemy && out && !player.dead && dist < exposure.0 && !level.blocked(head, eye) {
            w.aware = AWARE_TIME();
            spotted.0 = AWARE_TIME();
            call.0 = Some((player.feet(), tf.translation, true));
        }
        w.aware = if enemy {
            (w.aware - dt).max(spotted.0)
        } else {
            0.0
        };
        blip.1 = w.aware > 0.0;
        // A friend out at its spot looks for what hunts the player; it helps once, then ducks back into cover.
        w.look_in -= dt;
        if friend && !w.helped && out && w.look_in <= 0.0 {
            w.look_in = HELP_EVERY;
            // Of the three nearest hunters, the first in view.
            let mut hunters: Vec<(Entity, Vec3)> = others
                .iter()
                .filter(|(_, _, s)| s.side == Side::Enemy && s.hunts && s.group != Group::Stranger)
                .map(|(o, otf, _)| (o, otf.translation))
                .filter(|(_, p)| p.distance(tf.translation) < HELP_SIGHT)
                .collect();
            hunters.sort_by(|a, b| {
                a.1.distance(tf.translation)
                    .total_cmp(&b.1.distance(tf.translation))
            });
            let hunter = hunters
                .into_iter()
                .take(3)
                .find(|(_, p)| !level.blocked(head, *p + Vec3::Y * 0.8));
            if let Some((o, p)) = hunter {
                w.helped = true;
                help.helped += 1;
                help.call = Some((o, p, tf.translation));
                help.whistle = Some((tf.translation, WHISTLE_TIME));
                help.news = true;
                sound.play(Sfx::Whistle, Some(tf.translation), 1.0);
                go_back(w, &level, eye);
            }
        }
        match &mut w.state {
            State::Move {
                path,
                next,
                speed,
                out,
            } => {
                let is_out = *out;
                let to = path[*next] - tf.translation;
                let step = *speed * speed_k * dt;
                let mut arrived = false;
                if to.length() <= step {
                    tf.translation = path[*next];
                    *next += 1;
                    arrived = *next == path.len();
                } else {
                    tf.translation += to.normalize() * step;
                    if !is_out {
                        facing = to;
                    }
                }
                if is_out && dist < FLEE() && !friend {
                    // Too close while still creeping out: back at once.
                    go_back(w, &level, eye);
                } else if arrived {
                    w.state = if is_out {
                        State::Watch { seen: 0.0 }
                    } else {
                        State::Cover
                    };
                    w.clock = 0.0;
                }
            }
            State::Watch { seen } => {
                let visible = player_sees(&level, eye, forward, head);
                *seen = if visible { *seen + dt } else { 0.0 };
                // A friend does not mind being seen or approached.
                let scared = !friend && (*seen > w.react || dist < FLEE());
                if scared || w.clock > w.linger {
                    go_back(w, &level, eye);
                }
            }
            State::Cover => {
                if level.blocked(eye, head) {
                    commands.entity(e).despawn();
                    continue;
                }
                if w.clock > COVER_GRACE() {
                    w.state = State::Duck;
                    w.clock = 0.0;
                }
            }
            State::Duck => {
                let k = 1.0 - (w.clock / DUCK_TIME()).min(1.0);
                tf.scale = Vec3::new(1.0, k.max(0.01), 1.0) * size;
                if w.clock > DUCK_TIME() {
                    commands.entity(e).despawn();
                    continue;
                }
            }
        }
        if facing.x != 0.0 || facing.z != 0.0 {
            tf.rotation = Quat::from_rotation_y((-facing.x).atan2(-facing.z));
        }
    }
}

/// Falls backwards (about its feet, away from where it faced), eyes out, lies, sinks, removed.
fn die(
    time: Res<Time>,
    mut commands: Commands,
    mut dead: Query<(Entity, &mut Killed, &mut Transform, &Children), With<Watcher>>,
    mut eyes: Query<&mut Visibility, With<Eye>>,
) {
    for (e, mut k, mut tf, children) in &mut dead {
        if k.from.is_none() {
            k.from = Some(tf.rotation);
            for c in children.iter() {
                if let Ok(mut v) = eyes.get_mut(c) {
                    *v = Visibility::Hidden;
                }
            }
        }
        k.t += time.delta_secs();
        if k.t > SINK() {
            commands.entity(e).despawn();
            continue;
        }
        // Local -z is its front: tipping about local x by +90 degrees lays it on its back.
        let fall = (k.t / FALL()).min(1.0);
        let angle = std::f32::consts::FRAC_PI_2 * fall * fall;
        tf.rotation = k.from.unwrap_or(tf.rotation) * Quat::from_rotation_x(angle);
        if k.t > LIE() {
            tf.translation.y -= 0.25 * time.delta_secs();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A heal reaches the full health the strangers' health setting gives, never above, never down.
    #[test]
    fn heal_reaches_the_set_health() {
        let full = STRANGER_HP() * 3.0;
        assert_eq!(healed(50.0, 500.0, full), full);
        assert!(healed(50.0, 500.0, full) > STRANGER_HP());
        assert_eq!(healed(50.0, 5.0, full), 55.0);
        assert_eq!(healed(200.0, 5.0, full), 200.0);
    }
}
