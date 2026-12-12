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
//! A bullet kills it (`Killed`): it falls backwards, its eyes go out, it sinks into the ground.

use bevy::prelude::*;

use crate::flashlight::Exposure;
use crate::level::{Level, Spot, SpotKind};
use crate::player::Player;
use crate::sound::Noises;
use crate::targets::{Blip, Killed, Kind, Shootable};
use crate::tuning::Tuning;

pub struct WatchersPlugin;

impl Plugin for WatchersPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Spots(Vec::new()))
            .insert_resource(DogCall(None))
            .insert_resource(Spotted(0.0))
            .add_systems(Startup, setup_watchers)
            .add_systems(Update, (collect_spots, direct, watch, die).chain());
    }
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
/// Spots of the loaded chunks.
#[derive(Resource)]
struct Spots(Vec<Spot>);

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
}

#[derive(Resource)]
struct WatcherAssets {
    cube: Handle<Mesh>,
    body: Handle<StandardMaterial>,
    /// Pale, faintly glowing head: it shows in the dark rooms where the black body doesn't.
    face: Handle<StandardMaterial>,
    eyes: Handle<StandardMaterial>,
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
    });
}

/// New chunks' spots join the pool, unloaded ones leave it; a new world (N) clears everything.
fn collect_spots(
    mut commands: Commands,
    mut level: ResMut<Level>,
    mut spots: ResMut<Spots>,
    keys: Res<ButtonInput<KeyCode>>,
    old: Query<Entity, With<Watcher>>,
    mut epoch: Local<u32>,
) {
    // A new world, or the city rebuilt with new building settings: everyone starts over.
    let rebuilt = level.epoch != *epoch;
    *epoch = level.epoch;
    if keys.just_pressed(KeyCode::KeyN) || rebuilt {
        for e in &old {
            commands.entity(e).despawn();
        }
        spots.0.clear();
    }
    for chunk in std::mem::take(&mut level.new_spots) {
        spots.0.extend(chunk);
    }
    let level = &*level;
    spots.0.retain(|s| level.loaded(s.pos));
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

/// Every few seconds, with fewer than `MAX_ACTIVE` strangers, one appears hidden in the cover of a spot
/// at a fitting distance and creeps out to it.
#[allow(clippy::too_many_arguments)]
fn direct(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<WatcherAssets>,
    spots: Res<Spots>,
    camera: Single<&Transform, With<Player>>,
    active: Query<Entity, (With<Watcher>, Without<Killed>)>,
    mut level: ResMut<Level>,
    tuning: Res<Tuning>,
    mut timer: Local<f32>,
) {
    // The player's setting scales how many there are; none at 0.
    let max = (MAX_ACTIVE() as f32 * tuning.get(crate::tuning::Knob::Strangers)).round() as usize;
    if max == 0 {
        for e in &active {
            commands.entity(e).despawn();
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
    let eye = camera.translation;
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
        };
        spawn_watcher(&mut commands, &assets, end(&escape), watcher);
        return;
    }
}

fn spawn_watcher(commands: &mut Commands, assets: &WatcherAssets, at: Vec3, watcher: Watcher) {
    let part = |center: Vec3, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(center).with_scale(size),
        )
    };
    // Modeled facing local -z: thin body, long neck, pale head, two eyes on the front.
    commands
        .spawn((
            Transform::from_translation(at),
            Visibility::default(),
            watcher,
            Shootable {
                kind: Kind::Stranger,
                half: 0.25,
                base: 0.0,
                height: 2.6,
                hp: STRANGER_HP(),
            },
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
                    part(
                        Vec3::new(x, 2.4, -0.17),
                        Vec3::new(0.11, 0.08, 0.02),
                        &assets.eyes,
                    ),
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

#[allow(clippy::too_many_arguments)]
fn watch(
    time: Res<Time>,
    mut commands: Commands,
    camera: Single<(&Transform, &Player), Without<Watcher>>,
    mut watchers: Query<(Entity, &mut Watcher, &mut Transform, &mut Blip), Without<Killed>>,
    level: Res<Level>,
    exposure: Res<Exposure>,
    noises: Res<Noises>,
    mut call: ResMut<DogCall>,
    mut spotted: ResMut<Spotted>,
) {
    let dt = time.delta_secs();
    spotted.0 -= dt;
    let (camera, player) = *camera;
    let eye = camera.translation;
    let forward = camera.forward().as_vec3();
    for (e, mut w, mut tf, mut blip) in &mut watchers {
        if !level.loaded(w.spot.pos) {
            commands.entity(e).despawn();
            continue;
        }
        let w = &mut *w;
        w.clock += dt;
        let head = tf.translation + Vec3::Y * HEAD();
        let dist = tf.translation.distance(eye);
        if dist < CATCH() && !matches!(w.state, State::Duck) {
            w.state = State::Duck;
            w.clock = 0.0;
        }
        let mut facing = eye - tf.translation;
        // A noise the player made within earshot: it notices, and the dogs near it are called there.
        if !matches!(w.state, State::Duck)
            && let Some(n) = noises.0.iter().find(|n| n.0.distance(tf.translation) < n.1)
        {
            call.0 = Some((n.0, tf.translation, false));
            w.aware = AWARE_TIME();
        }
        // In its line of sight and close enough (or exposed): it sees the player and tells everyone.
        let out = matches!(w.state, State::Watch { .. } | State::Move { out: true, .. });
        if out && !player.dead && dist < exposure.0 && !level.blocked(head, eye) {
            w.aware = AWARE_TIME();
            spotted.0 = AWARE_TIME();
            call.0 = Some((player.feet(), tf.translation, true));
        }
        w.aware = (w.aware - dt).max(spotted.0);
        blip.1 = w.aware > 0.0;
        match &mut w.state {
            State::Move {
                path,
                next,
                speed,
                out,
            } => {
                let is_out = *out;
                let to = path[*next] - tf.translation;
                let step = *speed * dt;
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
                if is_out && dist < FLEE() {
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
                if *seen > w.react || dist < FLEE() || w.clock > w.linger {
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
                tf.scale = Vec3::new(1.0, k.max(0.01), 1.0);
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
