//! Blasts and debris: what destroys the city and what happens to everything near it.
//! Any module pushes a `Blast` (center, radius, power, whether it is the player's) to `Blasts`; at most
//! `BLASTS_PER_FRAME` start a frame (the rest wait). A blast up to `AT_ONCE` m is cut out of the world at once
//! (`Level::carve_ball`); a bigger one (capped at `MOST_RADIUS`) is cut in tiles of at most `TILE` m, the
//! nearest to its center first, `TILES_PER_FRAME` a frame, so the frame rate holds. With the destructible
//! setting off a blast cuts nothing and only hurts and pushes.
//! Damage and push fall off with the distance (`falloff`: full within `CORE` of the radius, none beyond
//! `REACH` times it) and stop behind solid cover (one line-of-sight test). The player is hurt (`Player::hurt`,
//! god mode holds; the player's own blasts only with the self-damage setting) and knocked back and up;
//! creatures and other players lose hit points (`Killed` at 0; the player's blast sets
//! `Shootable::hurt_by`, so a neutral pack that survives it is provoked by the sides' rules); friends and pets
//! only with friendly fire. A friend hurt by the player's blast that hurt an enemy too, or by its debris, was
//! hurt by the way (`Harm::stray`: a tenth for its temper; killed, it is no murder). Creatures and other players are thrown up and away (`Thrown`: a flight
//! under gravity, stopped by walls, a hard landing hurts; their own moves wait until they land), less the
//! bigger they are; the player is thrown up and away too (`Player::push`). Whoever stands where the ground
//! was cut away or fell (`WorldCut`) or on a falling body (its parts are no ground: `Level::raycast_still`)
//! falls the same way, alive or dead, and so does a creature killed in the air (`fall_in`; not a living
//! creature on a wall, mid-leap or flying, nor another player on a rope). Weapons, supplies and artifacts
//! lying there fall to the ground under them too (`drop_lying`, `Lying`), and so does one laid in the air (the
//! things a player killed on a rope or in flight drops).
//! Props in the hole break into debris of their colours. Each blast shows a flash of light, a blocky fireball of unlit
//! boxes that fades in `FIRE_LIFE` s, grey dust (none with the debris amount at 0), shakes the camera by
//! distance, booms (`Sfx::Boom`, pitch by size) and is heard by creatures and other players (`Noises`, `HEAR` m).
//! Debris: few chunky boxes (`DEBRIS_SIZE`, at most `DEBRIS_PER_BLAST` a blast, coloured with the material they came from: the palette's shared
//! materials and cube, nothing new per piece) thrown out of a blast's hole and of falling groups that break
//! (`level::Crumbled`). Each is a point with a box shape (`Piece`, `step`): gravity from the gravity setting,
//! exact axis sweeps against the standing world (so no speed tunnels through a 0.2 m slab), bounce with loss,
//! friction until it sleeps; a visual spin. No debris hits other debris. A fast piece hurts the player or a
//! creature by its size and speed. It lies `DEBRIS_LIFE` s (times the setting, read live: `age`), shrinks
//! away at the end, and at most `debris_cap` live, dust too (the oldest go first). A sleeping piece costs nothing until the world near it
//! changes (`WorldCut` wakes it).
//! Falling bodies (`Level::falling`, each with its `Motion`: straight down, tipping, flying free) hit what
//! their parts reach at the speed of the part there (`crush`): from above they crush (the player dies, god
//! mode: pushed out on top; creatures and people die), from the side they hurt by that speed and knock the
//! body away. Standing on one, the player rides it down.
//! Creatures at least `smash_size` big carve what their body runs into while they move (at most one carve a
//! creature every `SMASH_EVERY` s, `SMASHES_PER_FRAME` in all), so a colossal dragon walks through buildings.
//! A click with the bombs in hand (key 3, `weapon::Throw`) throws a bomb (`BOMB_FUSE` s fuse, a blast of
//! `BOMB_RADIUS` m) where the player looks.
//! Not saved: damage itself is never part of the game document; a rebuild of the city or an unloaded chunk
//! repairs it.
//! Havoc on the player's word (`Havoc`, carried out by `watch::carry_out`, run by the `havoc` system first in
//! the chain): a blast at the point looked at within `LOOK_RANGE` m (else on the ground ahead), a bomb on the
//! nearest group of a kind in view (`group_in_view`), a building's demolition (`building_at` over
//! `Level::standing`, `demolition`: its ground floor cut so the rest falls, with collapse 0 storey by storey),
//! an earthquake (`QUAKE_TIME` s of shaking within `QUAKE_RANGE` m: a building that stands on less than
//! `QUAKE_WEAK` of its walls comes down, of the others a weak one cracks 2 at their base and once up a wall,
//! a normal one 5, a strong one takes every one's ground floor), meteors (glowing rocks with a fiery trail that blast
//! where they hit; a shower is `SHOWER` over `SHOWER_TIME` s), the whole city levelled (one building every
//! `LEVEL_GAP` s, nearest first) and a rebuild (`Level::repair`). A new world drops what still waits.
//! Earthquakes also come by themselves (`random_quakes`, `Knob::Quakes`, on as designed, never in a scripted
//! run): the first after `QUAKE_FIRST` s, then every `QUAKE_EVERY` s, weak or normal; `QUAKE_WARN` s before a
//! light tremor (`FORESHOCK`) and a warning on the watch (`Havoc::quake_in`), after it the news of what it did.

use std::collections::{HashMap, VecDeque};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::carve;
use crate::director::Profile;
use crate::dogs::{Dog, Pet};
use crate::level::{Aabb, BLOCK, Carved, Crumbled, FH, Level, Palette, Rng, Standing, WorldCut};
use crate::player::{Player, PlayerSet};
use crate::sound::{Noises, Sfx, SoundQueue};
use crate::targets::{Attacker, Killed, Shootable, Side, Sided, player_hits};
use crate::tuning::{Knob, Tuning};

pub struct DestructionPlugin;

impl Plugin for DestructionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Blasts::default())
            .insert_resource(Debris::default())
            .insert_resource(Shake::default())
            .insert_resource(Havoc::default())
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    random_quakes,
                    havoc,
                    bomb,
                    blast,
                    smash,
                    crush,
                    crumble,
                    fly,
                    throw,
                    fall_in,
                    drop_lying::<crate::loot::Pickup>,
                    drop_lying::<crate::supplies::Supply>,
                    drop_lying::<crate::artifacts::Artifact>,
                    effects,
                    shake,
                )
                    .chain()
                    .after(PlayerSet),
            );
    }
}

/// The biggest blast, m: a wish for more is cut to this.
pub(crate) const MOST_RADIUS: f32 = 30.0;
/// Blasts up to this radius are cut out at once; bigger ones tile by tile.
const AT_ONCE: f32 = 6.0;
/// A big blast's tiles are at most this wide (m).
const TILE: f32 = 12.0;
/// Tiles of big blasts cut a frame.
pub(crate) const TILES_PER_FRAME: usize = 4;
/// Blasts that start in one frame.
const BLASTS_PER_FRAME: usize = 3;
/// Damage and push are full within this share of the radius and none beyond `REACH` times it.
const CORE: f32 = 0.3;
const REACH: f32 = 2.0;
/// Hit points a blast of power 1 takes at its core (a dog has about 40-110).
const DAMAGE: f32 = 120.0;
/// Push at the core of a blast of power 1, m/s.
const PUSH: f32 = 18.0;
/// How far a blast is heard by creatures and other players, m.
const HEAR: f32 = 150.0;
/// Debris pieces per cubic metre cut away, and at most per blast (both times the debris setting): few and
/// chunky, so their flight stays cheap however many blasts go off.
const DEBRIS_PER_M3: f32 = 1.0;
const DEBRIS_PER_BLAST: f32 = 30.0;
/// Most debris pieces alive at the debris setting 1.
const DEBRIS_CAP: f32 = 120.0;
/// How long a piece lies (s, times the setting) and how long it shrinks away at the end.
const DEBRIS_LIFE: f32 = 20.0;
const SINK: f32 = 1.5;
/// Edge lengths of a debris piece, m.
const DEBRIS_SIZE: (f32, f32) = (0.5, 1.4);
/// The least edge of a debris piece (a thin cut box gives a flat piece), m.
const DEBRIS_THIN: f32 = 0.25;
/// Speed kept on a bounce, friction on the ground (1/s), and the rest test: slower than `SLEEP_SPEED` for
/// `SLEEP_AFTER` s.
const BOUNCE: f32 = 0.35;
const FRICTION: f32 = 6.0;
const SLEEP_SPEED: f32 = 0.3;
const SLEEP_AFTER: f32 = 0.3;
/// A piece faster than this hurts: `HURT` hit points per m/s above it and metre of its size.
const HURT_SPEED: f32 = 8.0;
const HURT: f32 = 6.0;
/// Dust: grey lumps that fall slower; at most this many a blast, edge lengths in m.
const DUST: usize = 6;
const DUST_SIZE: (f32, f32) = (0.4, 0.9);
/// The fireball fades in this many seconds; the flash of light in `FLASH_LIFE`.
const FIRE_LIFE: f32 = 0.4;
const FLASH_LIFE: f32 = 0.3;
/// Big creatures: one carve a creature every this many seconds, and this many in all a frame.
const SMASH_EVERY: f32 = 0.3;
const SMASHES_PER_FRAME: usize = 4;
/// A falling body hurts what its parts reach faster than this (m/s); hit from the side, `HIT_HURT` hit points
/// per m/s over it, knocked away at `KNOCK_SHARE` of the part's speed (up to `BODY_KNOCK_MOST` m/s); the player
/// once each `HIT_AGAIN` s.
const CRUSH_SPEED: f32 = 2.0;
const HIT_HURT: f32 = 5.0;
const KNOCK_SHARE: f32 = 0.7;
const BODY_KNOCK_MOST: f32 = 15.0;
const HIT_AGAIN: f32 = 0.5;
/// The bomb (B): fuse, blast radius (times the blast size setting), throw speed.
const BOMB_FUSE: f32 = 1.5;
const BOMB_RADIUS: f32 = 3.0;
const BOMB_SPEED: f32 = 16.0;
/// The sight line of the cover test is moved off the axes by this little, so it never runs exactly along
/// the seam of two boxes (where it would see through).
const JITTER: Vec3 = Vec3::new(0.0123, 0.0, 0.0171);
/// Gravity of debris at the gravity setting 1, m/s².
const G: f32 = 9.81;

/// A blast: where, how far it cuts (m), how hard it hits (1 = a bomb), whether the player set it off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Blast {
    pub(crate) center: Vec3,
    pub(crate) radius: f32,
    pub(crate) power: f32,
    pub(crate) by_player: bool,
}

/// The blasts waiting to start, the big ones being cut tile by tile, and how many there were.
#[derive(Resource, Default)]
pub(crate) struct Blasts {
    queue: VecDeque<Blast>,
    big: VecDeque<VecDeque<Aabb>>,
    pub(crate) done: usize,
    /// The world (`Level::world`) the waiting blasts and tiles are for: a new one drops them.
    world: u32,
}

impl Blasts {
    /// Queues a blast (a radius above `MOST_RADIUS` is cut to it; one that is not a number is dropped).
    pub(crate) fn push(&mut self, mut b: Blast) {
        if !b.center.is_finite() || !b.radius.is_finite() || !b.power.is_finite() || b.radius <= 0.0
        {
            return;
        }
        b.radius = b.radius.clamp(0.05, MOST_RADIUS);
        b.power = b.power.clamp(0.0, 20.0);
        self.queue.push_back(b);
    }

    /// A new world (`Level::world`: N, a rebuilt city): what still waited to blast the old one (queued
    /// blasts, the tiles of a big one) is dropped.
    pub(crate) fn follow(&mut self, world: u32) {
        if self.world != world {
            self.world = world;
            self.queue.clear();
            self.big.clear();
        }
    }
}

/// How far the player's "this" and "that" reach (m): the point looked at within it is the target.
pub(crate) const LOOK_RANGE: f32 = 150.0;
/// "Here" with nothing looked at: this far in front of the player (m), more for a big blast.
const HERE: f32 = 8.0;
/// A bomb on a kind of creature: the nearest group of that kind in view within this many m; a group is
/// those within `GROUP` m of the nearest.
pub(crate) const BOMB_RANGE: f32 = 80.0;
const GROUP: f32 = 6.0;
/// An earthquake: how long the ground shakes (s), how far its buildings may be (m), how many buildings a
/// weak and a normal one damage (a strong one brings down every building near); any brings down a building
/// standing on less than `QUAKE_WEAK` of the walls it was built on (`Standing::support`).
pub(crate) const QUAKE_TIME: f32 = 8.0;
pub(crate) const QUAKE_RANGE: f32 = 100.0;
const QUAKE_HITS: [usize; 2] = [2, 5];
pub(crate) const QUAKE_WEAK: f32 = 0.6;
/// Earthquakes by themselves: the first this many s into a game (from, to), then one every so many s; the
/// share of weak ones (the rest normal, never strong).
const QUAKE_FIRST: (f32, f32) = (240.0, 600.0);
const QUAKE_EVERY: (f32, f32) = (300.0, 720.0);
const QUAKE_WEAK_SHARE: f32 = 0.6;
/// A quake that comes by itself is foretold this many s before (the watch warns), with a light tremor (s,
/// camera shake).
pub(crate) const QUAKE_WARN: f32 = 20.0;
const FORESHOCK: (f32, f32) = (2.0, 0.03);
/// A meteor shower: this many over `SHOWER_TIME` s within `SHOWER_SPREAD` m of the target; an air strike
/// `STRIKE` over 2 s within 8 m. Meteors fall at `METEOR_SPEED` m/s from `METEOR_HEIGHT` m above and blast
/// `METEOR_RADIUS` m where they land (times the blast size setting).
pub(crate) const SHOWER: u32 = 12;
pub(crate) const STRIKE: u32 = 6;
const SHOWER_TIME: f32 = 6.0;
const SHOWER_SPREAD: f32 = 25.0;
const METEOR_SPEED: f32 = 70.0;
const METEOR_HEIGHT: f32 = 140.0;
const METEOR_RADIUS: f32 = 4.0;
/// The most meteors one wish sends.
pub(crate) const MOST_METEORS: u32 = 30;
/// "Level the city": a building starts coming down every this many seconds, the nearest first.
const LEVEL_GAP: f32 = 0.35;
/// A demolition cuts the lowest storeys from this high above the block to this far below the next storey
/// (that storey's slab stays with what falls).
const CUT_FROM: f32 = 0.3;
const CUT_BELOW: f32 = 0.35;
/// How many storeys a demolition cuts at the base: what stands above drops about 13 m and lands faster
/// than `level::SHATTER`, so it breaks up whole instead of settling as a tower of rubble one storey lower.
const CUT_STOREYS: f32 = 4.0;

/// A building brought down by the player's wish (or an earthquake): when it starts (s), the regions cut out
/// (the ground floor, or every floor from the top), the blasts shown with it.
struct Job {
    wait: f32,
    cuts: Vec<Aabb>,
    shows: Vec<Blast>,
}

/// A meteor in the air: its entity, where it is, its speed, seconds to its next puff of trail.
struct Meteor {
    entity: Entity,
    pos: Vec3,
    vel: Vec3,
    trail: f32,
    /// The player's wish sent it (its blast counts as the player's); the weather's do not.
    by_player: bool,
}

/// Marks a meteor's entity.
#[derive(Component)]
struct Rock;

/// What the player's wishes set going in the city (`commands::Action`), carried out over time so the frame
/// rate holds, and what they aim with: the camera and the living creatures (no pets) by kind, taken every
/// frame by `havoc`. Nothing of it is saved; a rebuilt city forgets it.
#[derive(Resource)]
pub(crate) struct Havoc {
    eye: Option<Transform>,
    creatures: Vec<(String, Vec3)>,
    jobs: Vec<Job>,
    /// The earthquake: seconds left and how hard it shakes the camera.
    quake: (f32, f32),
    /// Seconds until the next earthquake that comes by itself (None: none planned).
    next_quake: Option<f32>,
    /// Meteors waiting to fall (seconds, target, the player's) and those in the air.
    waiting: Vec<(f32, Vec3, bool)>,
    flying: Vec<Meteor>,
    /// The player asked for the city rebuilt.
    rebuild: bool,
    /// The world (`Level::world`) the jobs and meteors are for.
    world: u32,
    rng: Rng,
}

impl Default for Havoc {
    fn default() -> Self {
        Havoc {
            eye: None,
            creatures: Vec::new(),
            jobs: Vec::new(),
            quake: (0.0, 0.0),
            next_quake: None,
            waiting: Vec::new(),
            flying: Vec::new(),
            rebuild: false,
            world: 0,
            rng: Rng(0x4A0C_0001),
        }
    }
}

impl Havoc {
    /// A blast of `radius` m (times the blast size setting) at the point the player looks at, or `HERE` m
    /// in front (farther for a big one) when nothing is in view; the player's. Where it goes.
    pub(crate) fn blast(&mut self, level: &Level, tuning: &Tuning, radius: f32) -> Vec3 {
        let r = radius * tuning.get(Knob::BlastSize);
        let at = self.aim(level, r);
        self.now(Blast {
            center: at,
            radius: r,
            power: 1.2,
            by_player: true,
        });
        at
    }

    /// A blast of `radius` m (times the blast size setting) on the nearest group of creatures of a kind
    /// (by its name; None: of any kind) in view within `BOMB_RANGE` m, big enough for the whole group.
    /// False when there is none.
    pub(crate) fn bomb(
        &mut self,
        level: &Level,
        tuning: &Tuning,
        kind: Option<&str>,
        radius: f32,
    ) -> bool {
        let Some(eye) = self.eye else {
            return false;
        };
        let sees = |p: Vec3| !level.blocked(eye.translation, p + JITTER);
        let Some((center, spread)) = group_in_view(&self.creatures, &eye, kind, sees) else {
            return false;
        };
        let r = (radius * tuning.get(Knob::BlastSize)).max(spread + 1.5);
        self.now(Blast {
            center,
            radius: r.min(MOST_RADIUS),
            power: 1.5,
            by_player: true,
        });
        true
    }

    /// The building the player looks at comes down: its ground floor is cut away, so the rest falls by
    /// the support rule (with the collapse setting at 0 every floor is blasted from the top). False when no
    /// building is in view.
    pub(crate) fn destroy_in_view(&mut self, level: &Level, tuning: &Tuning) -> bool {
        let Some(eye) = self.eye else {
            return false;
        };
        let Some(hit) = look_point(level, &eye, LOOK_RANGE) else {
            return false;
        };
        let standing = level.standing();
        let Some(s) = building_at(&standing, hit) else {
            return false;
        };
        self.jobs.push(job(&s, tuning, 0.0, true));
        true
    }

    /// A building others bring down (an enemy squad's demolition, `rivals`): its job after `fuse` s, not the
    /// player's, so its blasts hurt the player.
    pub(crate) fn demolish(&mut self, s: &Standing, tuning: &Tuning, fuse: f32) {
        self.jobs.push(job(s, tuning, fuse, false));
    }

    /// Every building of the loaded chunks comes down, the nearest first, one every `LEVEL_GAP` s. How many.
    pub(crate) fn level_city(&mut self, level: &Level, tuning: &Tuning) -> usize {
        let at = self.eye.map_or(Vec3::ZERO, |e| e.translation);
        let mut standing = level.standing();
        standing.sort_by(|a, b| far(a, at).total_cmp(&far(b, at)));
        for (i, s) in standing.iter().enumerate() {
            self.jobs.push(job(s, tuning, i as f32 * LEVEL_GAP, true));
        }
        standing.len()
    }

    /// Seconds until the next earthquake that comes by itself (`random_quakes`; None: none planned, as in a
    /// scripted run or with them off).
    pub(crate) fn quake_in(&self) -> Option<f32> {
        self.next_quake
    }

    /// An earthquake of a strength (0 weak, 1 normal, 2 strong): for `QUAKE_TIME` s the camera shakes and
    /// buildings within `QUAKE_RANGE` m are hit at random moments. One standing on less than `QUAKE_WEAK` of
    /// its walls comes down (its ground floor cut); of the others a weak one cracks 2 (blasts at their base
    /// and one up a wall), a normal one 5, a strong one brings down every building near. How many buildings
    /// it hits and how many of them come down.
    pub(crate) fn earthquake(
        &mut self,
        level: &Level,
        tuning: &Tuning,
        strength: u8,
    ) -> (usize, usize) {
        let at = self.eye.map_or(Vec3::ZERO, |e| e.translation);
        let mut near: Vec<Standing> = level
            .standing()
            .into_iter()
            .filter(|s| far(s, at) < QUAKE_RANGE)
            .collect();
        // A fixed order first, so the same seed shakes the same buildings.
        near.sort_by(|a, b| far(a, at).total_cmp(&far(b, at)));
        let rng = &mut self.rng;
        for i in (1..near.len()).rev() {
            near.swap(i, rng.below(i as u32 + 1) as usize);
        }
        let strength = strength.min(2);
        self.quake = (QUAKE_TIME, [0.08, 0.15, 0.3][strength as usize]);
        let (weak, mut whole): (Vec<Standing>, Vec<Standing>) =
            near.into_iter().partition(|s| s.support < QUAKE_WEAK);
        if strength < 2 {
            whole.truncate(QUAKE_HITS[strength as usize]);
        }
        let down = if strength == 2 {
            weak.len() + whole.len()
        } else {
            weak.len()
        };
        let hits = weak.len() + whole.len();
        for (i, s) in weak.into_iter().chain(whole).enumerate() {
            let wait = self.rng.range(0.3, QUAKE_TIME - 1.0);
            if i < down {
                let mut j = job(&s, tuning, wait, false);
                j.shows.truncate(1);
                self.jobs.push(j);
                continue;
            }
            let (count, radius) = if strength == 0 { (3, 2.0) } else { (5, 2.5) };
            let mut shows: Vec<Blast> = (0..count)
                .map(|_| Blast {
                    center: on_base(&s, &mut self.rng),
                    radius,
                    power: 0.6,
                    by_player: false,
                })
                .collect();
            // A crack up a wall.
            let mut up = on_base(&s, &mut self.rng);
            up.y = self
                .rng
                .range(s.block.y + FH, s.bound.max.y.max(s.block.y + FH));
            shows.push(Blast {
                center: up,
                radius: 1.5,
                power: 0.4,
                by_player: false,
            });
            self.jobs.push(Job {
                wait,
                cuts: Vec::new(),
                shows,
            });
        }
        (hits, down)
    }

    /// Meteors fall on the point the player looks at: one there, or `count` over `SHOWER_TIME` s within
    /// `SHOWER_SPREAD` m of it (an air strike, `strike`: over 2 s within 8 m).
    pub(crate) fn meteors(&mut self, level: &Level, count: u32, strike: bool) {
        let target = self.aim(level, METEOR_RADIUS);
        let count = count.clamp(1, MOST_METEORS);
        let (time, spread) = if strike {
            (2.0, 8.0)
        } else {
            (SHOWER_TIME, SHOWER_SPREAD)
        };
        for i in 0..count {
            if count == 1 {
                self.waiting.push((0.0, target, true));
                break;
            }
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let d = spread * self.rng.unit().sqrt();
            let at = target + Vec3::new(a.cos() * d, 0.0, a.sin() * d);
            self.waiting
                .push((time * i as f32 / count as f32, at, true));
        }
    }

    /// One meteor falls on `at` now, unless `MOST_METEORS` are waiting or in the air (the weather's, with
    /// `by_player` false); whether it comes.
    pub(crate) fn meteor_at(&mut self, at: Vec3, by_player: bool) -> bool {
        let room = self.waiting.len() + self.flying.len() < MOST_METEORS as usize;
        if room {
            self.waiting.push((0.0, at, by_player));
        }
        room
    }

    /// The loaded city is generated again as its settings have it: every damage is gone.
    pub(crate) fn rebuild(&mut self) {
        self.rebuild = true;
    }

    /// Meteors in the air now.
    pub(crate) fn meteor_count(&self) -> usize {
        self.flying.len()
    }

    /// Blasts and demolitions still to start (their wait not over yet).
    pub(crate) fn job_count(&self) -> usize {
        self.jobs.len()
    }

    /// A blast that starts at once.
    fn now(&mut self, b: Blast) {
        self.jobs.push(Job {
            wait: 0.0,
            cuts: Vec::new(),
            shows: vec![b],
        });
    }

    /// Where a blast of radius `r` aimed by the player goes: the point looked at within `LOOK_RANGE`, else
    /// on the ground `HERE` m in front (at least 2.2 radii, so a big one does not start at the feet).
    fn aim(&self, level: &Level, r: f32) -> Vec3 {
        let Some(eye) = self.eye else {
            return Vec3::ZERO;
        };
        if let Some(p) = look_point(level, &eye, LOOK_RANGE) {
            return p;
        }
        let ahead = eye
            .forward()
            .as_vec3()
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let p = eye.translation + ahead * HERE.max(2.2 * r);
        match level.raycast(p, Vec3::NEG_Y, 40.0) {
            Some((d, _)) => p - Vec3::Y * (d - 0.5),
            None => p,
        }
    }
}

/// The first point of the world the eye looks at within `max` m (the level's ray test reaches about one
/// chunk around its start, so the ray goes on from there).
fn look_point(level: &Level, eye: &Transform, max: f32) -> Option<Vec3> {
    let dir = eye.forward().as_vec3();
    let mut from = eye.translation;
    let mut left = max;
    while left > 0.0 {
        let step = left.min(60.0);
        if let Some((d, _)) = level.raycast(from, dir, step) {
            return Some(from + dir * d);
        }
        from += dir * step;
        left -= step;
    }
    None
}

/// How far a building is from `p` on the ground plan (to the middle of its standing parts).
fn far(s: &Standing, p: Vec3) -> f32 {
    ((s.bound.min + s.bound.max) / 2.0 - p).with_y(0.0).length()
}

/// The building a point the player looks at belongs to: the one whose block holds it (1 m around) and that
/// stands there, from its terrace up to its top.
pub(crate) fn building_at(standing: &[Standing], p: Vec3) -> Option<Standing> {
    standing
        .iter()
        .find(|s| {
            p.x >= s.block.x - 1.0
                && p.x <= s.block.x + BLOCK + 1.0
                && p.z >= s.block.z - 1.0
                && p.z <= s.block.z + BLOCK + 1.0
                && p.y >= s.block.y - 1.5
                && p.y <= s.bound.max.y + 1.0
        })
        .copied()
}

/// The regions a demolition cuts out of a building: with collapse on, its lowest `CUT_STOREYS` storeys (from
/// `CUT_FROM` above the terrace to `CUT_BELOW` under the next storey, as wide as its standing parts), so the
/// rest falls and breaks up;
/// with collapse 0 every storey, from the top down. Tiles at most `TILE` wide.
pub(crate) fn demolition(s: &Standing, collapse: bool) -> Vec<Aabb> {
    let base = s.block.y;
    let slab = |lo: f32, hi: f32| Aabb {
        min: Vec3::new(s.bound.min.x - 0.05, lo, s.bound.min.z - 0.05),
        max: Vec3::new(s.bound.max.x + 0.05, hi, s.bound.max.z + 0.05),
    };
    if collapse {
        let hi = (base + CUT_STOREYS * FH - CUT_BELOW).min(s.bound.max.y + 0.05);
        return split(&slab(base + CUT_FROM, hi));
    }
    let mut out = Vec::new();
    let mut top = s.bound.max.y + 0.05;
    while top > base + CUT_FROM + 0.01 {
        let lo = (top - FH).max(base + CUT_FROM);
        out.extend(split(&slab(lo, top)));
        top = lo;
    }
    out
}

/// A building's demolition as a job: its cuts (the destructible setting off: none), the blasts shown (two
/// at the base, more up the building when every storey is blasted), the player's or not.
fn job(s: &Standing, tuning: &Tuning, wait: f32, by_player: bool) -> Job {
    let collapse = tuning.get(Knob::Collapse) > 0.0;
    let cuts = if tuning.on(Knob::Destructible) {
        demolition(s, collapse)
    } else {
        Vec::new()
    };
    let mid = (s.bound.min + s.bound.max) / 2.0;
    let base = s.block.y + 1.5;
    let mut shows = vec![
        Blast {
            center: mid.with_y(base),
            radius: 3.0,
            power: 1.0,
            by_player,
        };
        2
    ];
    if !collapse {
        let mut y = base + 3.0 * FH;
        while y < s.bound.max.y {
            shows.push(Blast {
                center: mid.with_y(y),
                radius: 3.0,
                power: 1.0,
                by_player,
            });
            y += 3.0 * FH;
        }
    }
    Job { wait, cuts, shows }
}

/// A random point at the foot of a building's outer walls (1 m up), for an earthquake's blasts.
fn on_base(s: &Standing, rng: &mut Rng) -> Vec3 {
    let (a, b) = (s.bound.min, s.bound.max);
    let t = rng.unit();
    let (x, z) = match rng.below(4) {
        0 => (a.x + (b.x - a.x) * t, a.z),
        1 => (a.x + (b.x - a.x) * t, b.z),
        2 => (a.x, a.z + (b.z - a.z) * t),
        _ => (b.x, a.z + (b.z - a.z) * t),
    };
    Vec3::new(x, s.block.y + 1.0, z)
}

/// The nearest group of creatures of a kind (None: any) in front of the eye (within 60° of the view) and
/// within `BOMB_RANGE` m that `sees` shows: the middle of the group (those of the kind within `GROUP` m of
/// the nearest) and how far it spreads from there.
pub(crate) fn group_in_view(
    creatures: &[(String, Vec3)],
    eye: &Transform,
    kind: Option<&str>,
    sees: impl Fn(Vec3) -> bool,
) -> Option<(Vec3, f32)> {
    let fwd = eye.forward().as_vec3();
    let of_kind = |k: &str| kind.is_none_or(|want| want == k);
    let mut seen: Vec<Vec3> = creatures
        .iter()
        .filter(|(k, p)| {
            let d = *p - eye.translation;
            of_kind(k) && d.length() <= BOMB_RANGE && d.normalize_or_zero().dot(fwd) > 0.5
        })
        .map(|(_, p)| *p)
        .collect();
    seen.sort_by(|a, b| {
        a.distance(eye.translation)
            .total_cmp(&b.distance(eye.translation))
    });
    let first = seen.into_iter().find(|p| sees(*p))?;
    let group: Vec<Vec3> = creatures
        .iter()
        .filter(|(k, p)| of_kind(k) && p.distance(first) <= GROUP)
        .map(|(_, p)| *p)
        .collect();
    let mid = group.iter().copied().sum::<Vec3>() / group.len().max(1) as f32;
    let spread = group.iter().map(|p| p.distance(mid)).fold(0.0, f32::max);
    Some((mid, spread))
}

/// A debris piece: the middle and half size of its box, speed, age and life (s), seconds it has been slow,
/// asleep, whether it came from the player's blast, dust (falls slower), its spin (axis, rate, angle).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Piece {
    pub(crate) pos: Vec3,
    pub(crate) half: Vec3,
    pub(crate) vel: Vec3,
    pub(crate) age: f32,
    pub(crate) life: f32,
    still: f32,
    pub(crate) asleep: bool,
    by_player: bool,
    dust: bool,
    spin: (Vec3, f32, f32),
}

impl Piece {
    /// A piece at rest-free start: no spin, never slow yet.
    pub(crate) fn new(pos: Vec3, half: Vec3, vel: Vec3, life: f32) -> Piece {
        Piece {
            pos,
            half,
            vel,
            age: 0.0,
            life,
            still: 0.0,
            asleep: false,
            by_player: false,
            dust: false,
            spin: (Vec3::Y, 0.0, 0.0),
        }
    }

    /// Its box now.
    fn aabb(&self) -> Aabb {
        Aabb {
            min: self.pos - self.half,
            max: self.pos + self.half,
        }
    }

    /// Its size (the longest edge), m.
    fn size(&self) -> f32 {
        self.half.max_element() * 2.0
    }
}

/// The debris pieces alive (oldest first, with their entity) and the bomb in flight (its fuse).
#[derive(Resource, Default)]
pub(crate) struct Debris {
    pieces: VecDeque<(Entity, Piece)>,
    bombs: Vec<(Entity, Piece, f32)>,
}

impl Debris {
    /// How many debris pieces (dust too) live.
    pub(crate) fn count(&self) -> usize {
        self.pieces.len()
    }
}

/// The camera shake left (m of offset at most).
#[derive(Resource, Default)]
struct Shake(f32);

/// Marks a debris piece's entity.
#[derive(Component)]
struct Bit;

/// A creature or other player in the air: thrown by a blast or a hit, or falling where the ground
/// went; its speed, m/s. Its own moves wait until it lies still again.
#[derive(Component)]
pub(crate) struct Thrown(pub(crate) Vec3);

/// Throws: a blast's push goes this much up (against 1 away); a body bigger than `THROW_SIZE` m (half
/// width) flies less, by its size; landing faster than `LAND_SAFE` m/s hurts `LAND_HURT` hit points per
/// m/s over it; on the ground it slides to a stop at `SLIDE` per s.
const THROW_UP: f32 = 1.2;
const THROW_SIZE: f32 = 0.4;
const LAND_SAFE: f32 = 12.0;
const LAND_HURT: f32 = 6.0;
const SLIDE: f32 = 6.0;
/// A fast piece of debris pushes what it hits by its speed times this share per m of its size (at most
/// `KNOCK_MOST`).
const KNOCK: f32 = 0.3;
const KNOCK_MOST: f32 = 0.6;

/// How far a blast throws a body of this half width (m/s): `push` for a body up to `THROW_SIZE`, less by
/// the size over it.
fn throw_speed(push: f32, half: f32) -> f32 {
    push * THROW_SIZE / half.max(THROW_SIZE)
}

/// A short effect of a blast: a fireball box (its full size and drift) or the flash of light (its peak).
#[derive(Component)]
enum Fx {
    Fire { age: f32, size: Vec3, drift: Vec3 },
    Flash { age: f32, peak: f32 },
}

/// The shared look of the blasts: the fireball's unlit materials, the dust, the bomb, and a random
/// generator.
#[derive(Resource)]
struct Look {
    fire: Vec<Handle<StandardMaterial>>,
    dust: Handle<StandardMaterial>,
    bomb: Handle<StandardMaterial>,
    rng: Rng,
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let fire = [(1.0, 0.95, 0.6), (1.0, 0.6, 0.15), (0.85, 0.25, 0.05)]
        .iter()
        .map(|&(r, g, b)| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                emissive: LinearRgba::rgb(r * 8.0, g * 8.0, b * 8.0),
                unlit: true,
                ..default()
            })
        })
        .collect();
    let plain = |c: Color, materials: &mut Assets<StandardMaterial>| {
        materials.add(StandardMaterial {
            base_color: c,
            perceptual_roughness: 0.95,
            ..default()
        })
    };
    let dust = plain(Color::srgb(0.55, 0.53, 0.5), &mut materials);
    let bomb = materials.add(StandardMaterial {
        base_color: Color::srgb(0.1, 0.1, 0.1),
        emissive: LinearRgba::rgb(3.0, 0.2, 0.1),
        ..default()
    });
    commands.insert_resource(Look {
        fire,
        dust,
        bomb,
        rng: Rng(0xB1A5_7000),
    });
}

/// How strongly a blast of `radius` reaches something `dist` m from its center: 1 within `CORE` of the
/// radius, falling straight to 0 at `REACH` times it.
pub(crate) fn falloff(dist: f32, radius: f32) -> f32 {
    let (a, b) = (CORE * radius, REACH * radius);
    if !(dist.is_finite() && radius > 0.0) {
        return 0.0;
    }
    if dist <= a {
        1.0
    } else {
        (1.0 - (dist - a) / (b - a)).max(0.0)
    }
}

/// Who a blast reaches: the player, or a living thing of a side (a pet is a friend).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Player,
    Thing(Side),
}

/// The settings that say who a blast may hurt.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rules {
    pub(crate) friendly_fire: bool,
    pub(crate) self_damage: bool,
    pub(crate) god: bool,
}

/// Whether a blast hurts the target: the player unless in god mode (its own blasts only with self damage);
/// the player's blasts hurt friends only with friendly fire; other blasts hurt everyone.
pub(crate) fn hurts(target: Target, by_player: bool, rules: Rules) -> bool {
    match target {
        Target::Player => !rules.god && (!by_player || rules.self_damage),
        Target::Thing(side) => !by_player || player_hits(side, rules.friendly_fire),
    }
}

/// The damage a blast deals to a target `dist` m away (none behind cover or when it may not hurt it), times
/// the blast damage setting.
pub(crate) fn damage(
    target: Target,
    b: &Blast,
    dist: f32,
    covered: bool,
    rules: Rules,
    factor: f32,
) -> f32 {
    if covered || !hurts(target, b.by_player, rules) {
        return 0.0;
    }
    DAMAGE * b.power * factor * falloff(dist, b.radius)
}

/// Whether something at `at` is behind cover from a blast at `center`: a box cuts the sight line between
/// them. The blast's end is taken 0.1 m toward the target first: a blast set off at a point looked at sits
/// right on a wall's face, and the sight line must not start inside that wall (with the destructible switch
/// off nothing is cut away there). Both ends are moved off the axes a little (`JITTER`).
pub(crate) fn covered(level: &Level, at: Vec3, center: Vec3) -> bool {
    let from = center + (at - center).normalize_or_zero() * 0.1;
    level.blocked(at + JITTER, from + JITTER)
}

/// How many debris pieces a cut of this volume (m³) throws at the debris setting `amount`.
pub(crate) fn debris_count(volume: f32, amount: f32) -> usize {
    if !(volume > 0.0 && amount > 0.0) {
        return 0;
    }
    (volume * DEBRIS_PER_M3 * amount)
        .min(DEBRIS_PER_BLAST * amount)
        .round() as usize
}

/// Most debris pieces alive at the debris setting `amount` (120 as designed).
pub(crate) fn debris_cap(amount: f32) -> usize {
    (DEBRIS_CAP * amount.clamp(0.5, 2.5)).round() as usize
}

/// The tiles a big blast is cut in: the blocky ball's slabs (`carve::ball`) split into boxes at most `TILE`
/// wide, the nearest to the center first. A radius above `MOST_RADIUS` is cut to it.
pub(crate) fn tiles(center: Vec3, radius: f32) -> Vec<Aabb> {
    let mut out: Vec<Aabb> = carve::ball(center, radius.min(MOST_RADIUS))
        .iter()
        .flat_map(split)
        .collect();
    let d = |b: &Aabb| ((b.min + b.max) / 2.0).distance_squared(center);
    out.sort_by(|a, b| d(a).total_cmp(&d(b)));
    out
}

/// A box split on the ground plan into equal boxes at most `TILE` wide.
pub(crate) fn split(slab: &Aabb) -> Vec<Aabb> {
    let size = slab.max - slab.min;
    let (nx, nz) = (
        (size.x / TILE).ceil().max(1.0) as usize,
        (size.z / TILE).ceil().max(1.0) as usize,
    );
    let (sx, sz) = (size.x / nx as f32, size.z / nz as f32);
    let mut out = Vec::with_capacity(nx * nz);
    for i in 0..nx {
        for j in 0..nz {
            let min = Vec3::new(
                slab.min.x + sx * i as f32,
                slab.min.y,
                slab.min.z + sz * j as f32,
            );
            out.push(Aabb {
                min,
                max: Vec3::new(min.x + sx, slab.max.y, min.z + sz),
            });
        }
    }
    out
}

/// Moves a box (middle `pos`, half size `half`) along one axis by `d`, stopped at the first face of `boxes`
/// it would pass (boxes it already overlaps are left out, so a piece born in a wall gets out). The move
/// done and whether it hit.
fn sweep(pos: Vec3, half: Vec3, ax: usize, d: f32, boxes: &[Aabb]) -> (f32, bool) {
    const E: f32 = 1e-3;
    let (lo, hi) = (pos - half, pos + half);
    let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
    let mut d = d;
    let mut hit = false;
    for b in boxes {
        if b.max[u] <= lo[u] + E
            || b.min[u] >= hi[u] - E
            || b.max[v] <= lo[v] + E
            || b.min[v] >= hi[v] - E
        {
            continue;
        }
        if d > 0.0 {
            if b.min[ax] >= hi[ax] - E && b.min[ax] < hi[ax] + d {
                d = (b.min[ax] - hi[ax]).max(0.0);
                hit = true;
            }
        } else if b.max[ax] <= lo[ax] + E && b.max[ax] > lo[ax] + d {
            d = (b.max[ax] - lo[ax]).min(0.0);
            hit = true;
        }
    }
    (d, hit)
}

/// One step of a debris piece: gravity `g` (dust falls at a quarter and is slowed by the air), then the
/// moves along x, z and y swept against `boxes`; a hit bounces back with `BOUNCE` of the speed, on the ground
/// friction slows it and the spin settles flat; slow on the ground for `SLEEP_AFTER` s, it sleeps.
pub(crate) fn step(p: &mut Piece, boxes: &[Aabb], g: f32, dt: f32) {
    if p.asleep {
        return;
    }
    if p.dust {
        p.vel.y -= g * 0.25 * dt;
        p.vel *= (-1.5 * dt).exp();
    } else {
        p.vel.y -= g * dt;
    }
    let mut ground = false;
    for ax in [0, 2, 1] {
        let d = p.vel[ax] * dt;
        if d == 0.0 {
            continue;
        }
        let (moved, hit) = sweep(p.pos, p.half, ax, d, boxes);
        p.pos[ax] += moved;
        if hit {
            ground |= ax == 1 && d < 0.0;
            p.vel[ax] *= -BOUNCE;
            if ax == 1 && p.vel.y.abs() < 1.0 {
                p.vel.y = 0.0;
            }
        }
    }
    let (axis, rate, angle) = p.spin;
    if ground {
        let k = (-FRICTION * dt).exp();
        p.vel.x *= k;
        p.vel.z *= k;
        // The spin settles on a flat side.
        let flat = (angle / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
        p.spin = (
            axis,
            rate * k,
            angle + (flat - angle) * (1.0 - (-8.0 * dt).exp()),
        );
    } else {
        p.spin.2 = angle + rate * dt;
    }
    if ground && p.vel.length() < SLEEP_SPEED {
        p.still += dt;
        if p.still >= SLEEP_AFTER {
            p.asleep = true;
            p.vel = Vec3::ZERO;
        }
    } else {
        p.still = 0.0;
    }
}

/// The pieces to keep of a list with a cap: how many of the oldest must go so `adding` more fit.
pub(crate) fn over_cap(len: usize, adding: usize, cap: usize) -> usize {
    (len + adding).saturating_sub(cap).min(len)
}

/// What to throw: boxes cut away with their material, how many pieces, from where (they fly away from it),
/// how fast, and whose blast it was.
struct Throw<'a> {
    from: &'a [(Aabb, Handle<StandardMaterial>)],
    count: usize,
    center: Vec3,
    speed: f32,
    by_player: bool,
}

/// Spawns debris: each piece in a box of `t.from` picked by volume, at a random place in it, its size within
/// `DEBRIS_SIZE` and the box, flying away from `t.center` and up; the oldest pieces go when the cap is
/// reached.
fn scatter(
    commands: &mut Commands,
    debris: &mut Debris,
    look: &mut Look,
    cube: &Handle<Mesh>,
    t: Throw,
    tuning: &Tuning,
) {
    let total: f32 = t.from.iter().map(|(b, _)| carve::volume(b)).sum();
    if t.count == 0 || total <= 0.0 {
        return;
    }
    let cap = debris_cap(tuning.get(Knob::DebrisAmount));
    let count = t.count.min(cap);
    for _ in 0..over_cap(debris.pieces.len(), count, cap) {
        if let Some((e, _)) = debris.pieces.pop_front()
            && let Ok(mut ec) = commands.get_entity(e)
        {
            ec.despawn();
        }
    }
    let rng = &mut look.rng;
    for _ in 0..count {
        let mut pick = rng.unit() * total;
        let (b, mat) = t
            .from
            .iter()
            .find(|(b, _)| {
                pick -= carve::volume(b);
                pick <= 0.0
            })
            .unwrap_or(&t.from[t.from.len() - 1]);
        let ext = b.max - b.min;
        let size = rng.range(DEBRIS_SIZE.0, DEBRIS_SIZE.1);
        let half = Vec3::new(
            (size * rng.range(0.6, 1.0)).min(ext.x).max(DEBRIS_THIN),
            (size * rng.range(0.5, 1.0)).min(ext.y).max(DEBRIS_THIN),
            (size * rng.range(0.6, 1.0)).min(ext.z).max(DEBRIS_THIN),
        ) / 2.0;
        let pos = b.min
            + half
            + Vec3::new(rng.unit(), rng.unit(), rng.unit()) * (ext - half * 2.0).max(Vec3::ZERO);
        let away = (pos - t.center).normalize_or(Vec3::Y);
        let vel = (away
            + Vec3::new(
                rng.range(-0.4, 0.4),
                rng.range(0.2, 0.9),
                rng.range(-0.4, 0.4),
            ))
        .normalize_or(Vec3::Y)
            * t.speed
            * rng.range(0.4, 1.2);
        let mut piece = Piece::new(pos, half, vel, DEBRIS_LIFE * rng.range(0.8, 1.2));
        piece.by_player = t.by_player;
        piece.spin = (
            Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            )
            .normalize_or(Vec3::Y),
            rng.range(-12.0, 12.0),
            0.0,
        );
        let e = commands
            .spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(pos).with_scale(half * 2.0),
                NotShadowCaster,
                Bit,
            ))
            .id();
        debris.pieces.push_back((e, piece));
    }
}

/// Grey dust thrown up by a blast: small slow bits that live a few seconds (they count as debris and
/// keep to its `cap`, the oldest pieces going first).
fn dust(
    commands: &mut Commands,
    debris: &mut Debris,
    look: &mut Look,
    cube: &Handle<Mesh>,
    b: &Blast,
    cap: usize,
) {
    let n = ((DUST as f32 * (b.radius / 3.0).sqrt()) as usize).clamp(2, DUST);
    for _ in 0..over_cap(debris.pieces.len(), n, cap) {
        if let Some((e, _)) = debris.pieces.pop_front()
            && let Ok(mut ec) = commands.get_entity(e)
        {
            ec.despawn();
        }
    }
    for _ in 0..n {
        let rng = &mut look.rng;
        let dir = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(0.1, 1.0),
            rng.range(-1.0, 1.0),
        )
        .normalize_or(Vec3::Y);
        let s = rng.range(DUST_SIZE.0, DUST_SIZE.1);
        let mut piece = Piece::new(
            b.center + dir * b.radius * 0.3,
            Vec3::splat(s / 2.0),
            dir * rng.range(3.0, 8.0) * b.radius.sqrt().min(4.0),
            rng.range(2.5, 4.5),
        );
        piece.dust = true;
        piece.spin = (dir, rng.range(-4.0, 4.0), 0.0);
        let e = commands
            .spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(look.dust.clone()),
                Transform::from_translation(piece.pos).with_scale(Vec3::splat(s)),
                NotShadowCaster,
                Bit,
            ))
            .id();
        debris.pieces.push_back((e, piece));
    }
}

/// The boxes a carve cut away (and the props it took) with their materials.
fn carved_boxes(cut: &Carved, palette: &Palette) -> Vec<(Aabb, Handle<StandardMaterial>)> {
    cut.pieces
        .iter()
        .chain(cut.props.iter().flatten())
        .map(|(b, i)| (*b, palette.material(*i)))
        .collect()
}

/// The blasts' frame: new blasts start (cut, debris, show, damage), the tiles of big ones are cut.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn blast(
    mut commands: Commands,
    mut blasts: ResMut<Blasts>,
    mut level: ResMut<Level>,
    (palette, tuning, mut look, mut debris): (
        Res<Palette>,
        Res<Tuning>,
        ResMut<Look>,
        ResMut<Debris>,
    ),
    (mut sound, mut noises, mut shake): (ResMut<SoundQueue>, ResMut<Noises>, ResMut<Shake>),
    mut player: Single<&mut Player>,
    mut things: Query<
        (Entity, &Transform, &mut Shootable, Option<&Sided>, Has<Pet>),
        (Without<Killed>, Without<Player>),
    >,
    mut profile: ResMut<Profile>,
) {
    let cube = palette.cube();
    blasts.follow(level.world);
    let amount = tuning.get(Knob::DebrisAmount);
    let carve_on = tuning.on(Knob::Destructible);
    // The tiles of big blasts, a few a frame.
    let mut budget = TILES_PER_FRAME;
    while budget > 0 {
        let Some(tiles) = blasts.big.front_mut() else {
            break;
        };
        let Some(tile) = tiles.pop_front() else {
            blasts.big.pop_front();
            continue;
        };
        budget -= 1;
        let cut = level.carve(tile);
        let from = carved_boxes(&cut, &palette);
        let center = (tile.min + tile.max) / 2.0;
        let count = debris_count(cut.volume(), amount).min(10);
        let t = Throw {
            from: &from,
            count,
            center,
            speed: 10.0,
            by_player: false,
        };
        scatter(&mut commands, &mut debris, &mut look, &cube, t, &tuning);
    }
    let rules = Rules {
        friendly_fire: tuning.on(Knob::FriendlyFire),
        self_damage: tuning.on(Knob::SelfDamage),
        god: player.god,
    };
    let factor = tuning.get(Knob::BlastDamage);
    for _ in 0..BLASTS_PER_FRAME {
        let Some(b) = blasts.queue.pop_front() else {
            break;
        };
        blasts.done += 1;
        if carve_on {
            if b.radius <= AT_ONCE {
                let cut = level.carve_ball(b.center, b.radius);
                let from = carved_boxes(&cut, &palette);
                let t = Throw {
                    from: &from,
                    count: debris_count(cut.volume(), amount),
                    center: b.center,
                    speed: 9.0 + 3.0 * b.power.min(3.0),
                    by_player: b.by_player,
                };
                scatter(&mut commands, &mut debris, &mut look, &cube, t, &tuning);
            } else {
                blasts.big.push_back(tiles(b.center, b.radius).into());
            }
        }
        show(&mut commands, &mut look, &cube, &b);
        if amount > 0.0 {
            let cap = debris_cap(amount);
            dust(&mut commands, &mut debris, &mut look, &cube, &b, cap);
        }
        let pitch = (3.0 / b.radius.max(0.5)).sqrt().clamp(0.4, 1.6);
        sound.play_pitched(Sfx::Boom, Some(b.center), 1.0, pitch);
        noises.make(b.center, HEAR);
        // The player: hurt, pushed back and up, the camera shaken.
        let eye = player.feet() + Vec3::Y * 1.0;
        let dist = eye.distance(b.center);
        shake.0 = shake.0.max(
            0.25 * b.power.min(3.0)
                * (b.radius / 3.0).sqrt().min(3.0)
                * (1.0 - dist / (b.radius * 12.0 + 25.0)).max(0.0),
        );
        if falloff(dist, b.radius) > 0.0 {
            let covered = covered(&level, eye, b.center);
            let hurt = damage(Target::Player, &b, dist, covered, rules, factor);
            // No damage is no hurt (`Player::hurt`): regeneration goes on.
            player.hurt(hurt);
            if !covered {
                let away = (eye - b.center).with_y(0.0).normalize_or_zero();
                let dir = (away + Vec3::Y * THROW_UP).normalize();
                let push = PUSH * b.power * factor.min(2.0) * falloff(dist, b.radius);
                player.push(dir * push);
            }
        }
        // Creatures and other players: whom it hurts, how much, and whether behind cover.
        let hurts: Vec<(Entity, f32, bool, Side)> = things
            .iter()
            .filter_map(|(e, tf, s, sided, pet)| {
                let at = s.center(tf.translation);
                let dist = at.distance(b.center);
                if falloff(dist, b.radius) <= 0.0 || s.hp <= 0.0 {
                    return None;
                }
                let side = if pet {
                    Side::Friend
                } else {
                    sided.map_or(Side::Enemy, |x| x.side)
                };
                let covered = covered(&level, at, b.center);
                let hurt = damage(Target::Thing(side), &b, dist, covered, rules, factor);
                (hurt > 0.0).then_some((e, hurt, covered, side))
            })
            .collect();
        // The player's blast that hurt an enemy too: the friends and neutrals in it were by the way (stray).
        let stray = b.by_player && hurts.iter().any(|h| h.3 == Side::Enemy);
        for (e, hurt, covered, _) in hurts {
            let Ok((_, tf, mut s, _, _)) = things.get_mut(e) else {
                continue;
            };
            let at = s.center(tf.translation);
            let dist = at.distance(b.center);
            s.hp -= hurt;
            if b.by_player {
                s.hurt_by = Some(Attacker::Player);
                if stray {
                    s.harm.stray(hurt);
                } else {
                    s.harm.aimed(1.0, hurt);
                }
            }
            if s.hp <= 0.0 {
                commands.entity(e).insert(Killed {
                    by_player: b.by_player,
                    stray,
                    ..default()
                });
                if b.by_player {
                    profile.kills += 1.0;
                }
            } else if !covered {
                let away = (at - b.center).with_y(0.0).normalize_or(Vec3::X);
                let push = PUSH * b.power * factor.min(2.0) * falloff(dist, b.radius);
                let dir = (away + Vec3::Y * THROW_UP).normalize();
                commands
                    .entity(e)
                    .insert(Thrown(dir * throw_speed(push, s.half)));
            }
        }
    }
}

/// The flash of light and the blocky fireball of a blast.
fn show(commands: &mut Commands, look: &mut Look, cube: &Handle<Mesh>, b: &Blast) {
    let r = b.radius.min(MOST_RADIUS);
    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.7, 0.35),
            intensity: 0.0,
            range: (r * 10.0).clamp(10.0, 80.0),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(b.center + Vec3::Y * 0.5),
        Fx::Flash {
            age: 0.0,
            peak: 4.0e6 * b.power.clamp(0.3, 3.0) * (r / 3.0).clamp(0.3, 4.0),
        },
    ));
    let n = if r > 6.0 { 9 } else { 6 };
    for i in 0..n {
        let rng = &mut look.rng;
        let off = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-0.3, 1.0),
            rng.range(-1.0, 1.0),
        ) * r
            * 0.4;
        let s = r * rng.range(0.35, 0.8);
        let size = Vec3::new(
            s * rng.range(0.7, 1.2),
            s * rng.range(0.7, 1.2),
            s * rng.range(0.7, 1.2),
        );
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(look.fire[i % look.fire.len()].clone()),
            Transform::from_translation(b.center + off).with_scale(Vec3::splat(0.01)),
            NotShadowCaster,
            Fx::Fire {
                age: 0.0,
                size,
                drift: off.normalize_or(Vec3::Y) * r * 0.6 + Vec3::Y * r * 0.5,
            },
        ));
    }
}

/// Earthquakes by themselves (`Knob::Quakes`, never in a scripted run): the first `QUAKE_FIRST` s in, then
/// every `QUAKE_EVERY` s (`Havoc::quake_in`), weak (`QUAKE_WEAK_SHARE`) or normal, never while one shakes;
/// `QUAKE_WARN` s before, the ground trembles lightly (`FORESHOCK`) and the watch warns; after it the watch
/// tells what it did.
fn random_quakes(
    time: Res<Time>,
    mut havoc: ResMut<Havoc>,
    level: Res<Level>,
    tuning: Res<Tuning>,
    mut news: ResMut<crate::watch::News>,
    mut dice: Local<Option<Rng>>,
) {
    if crate::script::on() || !tuning.on(Knob::Quakes) {
        havoc.next_quake = None;
        return;
    }
    let rng = dice.get_or_insert_with(|| {
        Rng(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(13, |d| d.as_nanos() as u64))
    });
    let havoc = &mut *havoc;
    let left = havoc
        .next_quake
        .get_or_insert_with(|| rng.range(QUAKE_FIRST.0, QUAKE_FIRST.1));
    let was = *left;
    *left -= time.delta_secs();
    if was > QUAKE_WARN && *left <= QUAKE_WARN {
        havoc.quake = FORESHOCK;
    }
    if *left > 0.0 || havoc.quake.0 > 0.0 {
        return;
    }
    *left = rng.range(QUAKE_EVERY.0, QUAKE_EVERY.1);
    let strength = u8::from(rng.unit() >= QUAKE_WEAK_SHARE);
    let (hits, down) = havoc.earthquake(&level, &tuning, strength);
    let what = ["A weak earthquake", "An earthquake"][strength as usize];
    news.0.push(match (hits, down) {
        (0, _) => format!("{what}! No building near was hit."),
        (_, 0) => format!("{what}! {hits} buildings near are cracked."),
        _ => format!("{what}! {down} damaged buildings near are coming down."),
    });
}

/// The player's wishes play out (`Havoc`): the camera and the creatures are noted for aiming; buildings due
/// come down (their cuts go to the tiles of big blasts, their blasts to the queue); the earthquake shakes
/// the camera; meteors are launched, fly with a trail of fire and blast where they hit. A rebuild is handed
/// to the level; a rebuilt city forgets what was still to come.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn havoc(
    mut commands: Commands,
    time: Res<Time>,
    mut havoc: ResMut<Havoc>,
    mut level: ResMut<Level>,
    (tuning, palette, mut look, mut shake, mut blasts): (
        Res<Tuning>,
        Res<Palette>,
        ResMut<Look>,
        ResMut<Shake>,
        ResMut<Blasts>,
    ),
    camera: Single<&Transform, With<Player>>,
    dogs: Query<(&Dog, &Transform, &Shootable), (Without<Killed>, Without<Pet>, Without<Rock>)>,
    mut rocks: Query<&mut Transform, (With<Rock>, Without<Player>, Without<Dog>)>,
) {
    let havoc = &mut *havoc;
    havoc.eye = Some(**camera);
    havoc.creatures.clear();
    havoc.creatures.extend(
        dogs.iter()
            .map(|(d, tf, s)| (d.kind().to_string(), s.center(tf.translation))),
    );
    if std::mem::take(&mut havoc.rebuild) {
        level.repair = true;
    }
    if havoc.world != level.world {
        havoc.world = level.world;
        havoc.jobs.clear();
        havoc.waiting.clear();
        havoc.quake.0 = 0.0;
        for m in havoc.flying.drain(..) {
            if let Ok(mut ec) = commands.get_entity(m.entity) {
                ec.despawn();
            }
        }
    }
    let dt = time.delta_secs().min(1.0 / 20.0);
    // Buildings due come down.
    let mut i = 0;
    while i < havoc.jobs.len() {
        havoc.jobs[i].wait -= dt;
        if havoc.jobs[i].wait > 0.0 {
            i += 1;
            continue;
        }
        let job = havoc.jobs.swap_remove(i);
        if !job.cuts.is_empty() {
            blasts.big.push_back(job.cuts.into());
        }
        for b in job.shows {
            blasts.push(b);
        }
    }
    // The ground shakes.
    if havoc.quake.0 > 0.0 {
        havoc.quake.0 -= dt;
        shake.0 = shake.0.max(havoc.quake.1);
    }
    // Meteors: launched from high above, falling at the target; a trail of fire; a blast where they hit.
    let cube = palette.cube();
    havoc.waiting.retain_mut(|(wait, target, by_player)| {
        *wait -= dt;
        if *wait > 0.0 {
            return true;
        }
        let rng = &mut look.rng;
        let from = *target
            + Vec3::new(rng.range(-0.35, -0.15), 1.0, rng.range(-0.25, 0.25)) * METEOR_HEIGHT;
        let vel = (*target - from).normalize_or(Vec3::NEG_Y) * METEOR_SPEED;
        let entity = commands
            .spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(look.fire[0].clone()),
                Transform::from_translation(from).with_scale(Vec3::splat(1.6)),
                NotShadowCaster,
                Rock,
            ))
            .id();
        havoc.flying.push(Meteor {
            entity,
            pos: from,
            vel,
            trail: 0.0,
            by_player: *by_player,
        });
        false
    });
    let radius = METEOR_RADIUS * tuning.get(Knob::BlastSize);
    havoc.flying.retain_mut(|m| {
        let step = m.vel.length() * dt;
        let dir = m.vel.normalize_or(Vec3::NEG_Y);
        let hit = level
            .raycast(m.pos, dir, step)
            .map(|(d, _)| m.pos + dir * d);
        if hit.is_some() || m.pos.y < crate::level::BEDROCK - 20.0 {
            blasts.push(Blast {
                center: hit.unwrap_or(m.pos),
                radius,
                power: 1.5,
                by_player: m.by_player,
            });
            if let Ok(mut ec) = commands.get_entity(m.entity) {
                ec.despawn();
            }
            return false;
        }
        m.pos += m.vel * dt;
        if let Ok(mut tf) = rocks.get_mut(m.entity) {
            tf.translation = m.pos;
            tf.rotate_local_x(dt * 7.0);
            tf.rotate_local_y(dt * 5.0);
        }
        m.trail -= dt;
        if m.trail <= 0.0 {
            m.trail = 0.04;
            let s = look.rng.range(1.0, 1.8);
            let pick = 1 + look.rng.below(2) as usize;
            let fire = look.fire[pick].clone();
            commands.spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(fire),
                Transform::from_translation(m.pos).with_scale(Vec3::splat(0.01)),
                NotShadowCaster,
                Fx::Fire {
                    age: 0.0,
                    size: Vec3::splat(s),
                    drift: Vec3::Y * 1.5,
                },
            ));
        }
        true
    });
}

/// A click with the bombs in hand (key 3, `weapon::Throw`) throws a bomb along the view: a small glowing box
/// that flies, bounces and rests like debris, and after `BOMB_FUSE` s is a blast of `BOMB_RADIUS` m (times the
/// blast size setting), the player's.
#[allow(clippy::too_many_arguments)]
fn bomb(
    mut commands: Commands,
    time: Res<Time>,
    mut throws: MessageReader<crate::weapon::Throw>,
    camera: Single<(&Transform, &Player)>,
    (level, tuning, palette, look): (Res<Level>, Res<Tuning>, Res<Palette>, Res<Look>),
    mut debris: ResMut<Debris>,
    mut blasts: ResMut<Blasts>,
    mut bits: Query<&mut Transform, (With<Bit>, Without<Player>)>,
    mut boxes: Local<Vec<Aabb>>,
) {
    let (eye, player) = *camera;
    let bombs = throws
        .read()
        .filter(|t| t.0 == crate::weapon::Hand::Bombs)
        .count();
    for _ in 0..bombs {
        if player.dead {
            break;
        }
        let dir = eye.forward().as_vec3();
        let pos = eye.translation + dir * 0.6;
        let piece = Piece::new(
            pos,
            Vec3::splat(0.12),
            dir * BOMB_SPEED + Vec3::Y * 3.0,
            f32::MAX,
        );
        let e = commands
            .spawn((
                Mesh3d(palette.cube()),
                MeshMaterial3d(look.bomb.clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(0.24)),
                NotShadowCaster,
                Bit,
            ))
            .id();
        debris.bombs.push((e, piece, BOMB_FUSE));
    }
    let dt = time.delta_secs().min(1.0 / 20.0);
    let g = G * tuning.get(Knob::Gravity);
    let radius = BOMB_RADIUS * tuning.get(Knob::BlastSize);
    debris.bombs.retain_mut(|(e, p, fuse)| {
        let reach = p.vel.length() * dt + 1.0;
        let region = Aabb {
            min: p.pos - Vec3::splat(reach),
            max: p.pos + Vec3::splat(reach),
        };
        level.boxes_touching(&region, &mut boxes);
        step(p, &boxes, g, dt);
        *fuse -= dt;
        if let Ok(mut tf) = bits.get_mut(*e) {
            tf.translation = p.pos;
        }
        if *fuse > 0.0 && p.pos.y > -50.0 {
            return true;
        }
        blasts.push(Blast {
            center: p.pos,
            radius,
            power: 1.2,
            by_player: true,
        });
        if let Ok(mut ec) = commands.get_entity(*e) {
            ec.despawn();
        }
        false
    });
}

/// Creatures at least `smash_size` big carve what their body runs into while they move (their body box from
/// a little above their feet, half a metre ahead), with debris; throttled per creature and per frame.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn smash(
    mut commands: Commands,
    time: Res<Time>,
    (tuning, palette): (Res<Tuning>, Res<Palette>),
    mut level: ResMut<Level>,
    mut look: ResMut<Look>,
    mut debris: ResMut<Debris>,
    dogs: Query<(Entity, &Transform, &Shootable), (With<Dog>, Without<Killed>)>,
    mut seen: Local<HashMap<Entity, (Vec3, f32)>>,
) {
    let size = tuning.get(Knob::SmashSize);
    if size <= 0.0 || !tuning.on(Knob::Destructible) {
        seen.clear();
        return;
    }
    let dt = time.delta_secs();
    seen.retain(|e, _| dogs.contains(*e));
    let mut done = 0;
    let cube = palette.cube();
    for (e, tf, s) in &dogs {
        if tf.scale.x < size {
            continue;
        }
        let entry = seen.entry(e).or_insert((tf.translation, 0.0));
        entry.1 -= dt;
        let moved = tf.translation - entry.0;
        if entry.1 > 0.0 || done >= SMASHES_PER_FRAME || moved.length() < 0.1 {
            continue;
        }
        *entry = (tf.translation, SMASH_EVERY);
        let mut region = s.aabb(tf.translation);
        region.min.y = region.min.y.max(tf.translation.y + 0.3);
        let ahead = Vec3::new(moved.x, 0.0, moved.z).normalize_or_zero() * 0.5;
        region.min += ahead.min(Vec3::ZERO);
        region.max += ahead.max(Vec3::ZERO);
        if region.max.y <= region.min.y {
            continue;
        }
        done += 1;
        let cut = level.carve(region);
        let from = carved_boxes(&cut, &palette);
        let t = Throw {
            from: &from,
            count: debris_count(cut.volume(), tuning.get(Knob::DebrisAmount)).min(12),
            center: s.center(tf.translation),
            speed: 6.0,
            by_player: false,
        };
        scatter(&mut commands, &mut debris, &mut look, &cube, t, &tuning);
    }
}

/// Whether a box comes down onto a body from above: it overlaps the body on the ground plan and its
/// bottom is inside the body, above its lowest `0.2` m (a floor the body stands on is no threat).
fn from_above(b: &Aabb, body: &Aabb) -> bool {
    b.min.x < body.max.x - 0.05
        && b.max.x > body.min.x + 0.05
        && b.min.z < body.max.z - 0.05
        && b.max.z > body.min.z + 0.05
        && b.min.y < body.max.y
        && b.min.y > body.min.y + 0.2
}

/// What falling bodies hit, at the speed of the part that hits (`level::Motion::at`: a toppling tower's top is
/// fast, its foot slow; a piece flying free by its flight and spin). Slower than `CRUSH_SPEED` nothing; a part
/// coming down from above crushes (the player dies, in god mode pushed out on top; creatures and people die);
/// a part from the side hurts `HIT_HURT` per m/s over `CRUSH_SPEED` and knocks the body along its way
/// (`Thrown`, the player `push`ed; at most `BODY_KNOCK_MOST` m/s), the player once each `HIT_AGAIN` s, a body
/// knocked already flies on. The floor something stands on does not hit it (it falls with it, `fall_in`).
#[allow(clippy::type_complexity)]
fn crush(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    mut player: Single<&mut Player>,
    mut things: Query<
        (Entity, &Transform, &mut Shootable, Has<Thrown>),
        (Without<Killed>, Without<Player>),
    >,
    mut player_hit_in: Local<f32>,
) {
    *player_hit_in -= time.delta_secs();
    for (boxes, motion) in level.falling() {
        let Some(first) = boxes.first() else {
            continue;
        };
        let mut bb = *first;
        for b in boxes {
            bb.min = bb.min.min(b.min);
            bb.max = bb.max.max(b.max);
        }
        let near = |a: &Aabb| a.max.cmpgt(bb.min).all() && a.min.cmplt(bb.max).all();
        // The fastest part that reaches into a body (not the floor under it): its speed there, and whether
        // it comes down from above.
        let hit = |a: &Aabb| -> Option<(Vec3, bool)> {
            boxes
                .iter()
                .filter(|b| {
                    b.max.cmpgt(a.min).all() && b.min.cmplt(a.max).all() && b.max.y > a.min.y + 0.2
                })
                .map(|b| {
                    let c = (b.min.max(a.min) + b.max.min(a.max)) / 2.0;
                    (motion.at(c), from_above(b, a))
                })
                .max_by(|x, y| x.0.length_squared().total_cmp(&y.0.length_squared()))
                .filter(|(v, _)| v.length() >= CRUSH_SPEED)
        };
        let crushed = |v: Vec3, above: bool| above && v.y < -CRUSH_SPEED * 0.5;
        let knock = |v: Vec3| (v * KNOCK_SHARE + Vec3::Y * 2.0).clamp_length_max(BODY_KNOCK_MOST);
        let body = player.body();
        if near(&body)
            && let Some((v, above)) = hit(&body)
        {
            if crushed(v, above) {
                if player.god {
                    let top = boxes
                        .iter()
                        .filter(|b| from_above(b, &body) || b.min.y >= body.max.y)
                        .filter(|b| b.min.x < body.max.x && b.max.x > body.min.x)
                        .filter(|b| b.min.z < body.max.z && b.max.z > body.min.z)
                        .map(|b| b.max.y)
                        .fold(body.max.y, f32::max);
                    player.lift_to(top + 0.01);
                } else {
                    player.hurt(1000.0);
                }
            } else if *player_hit_in <= 0.0 {
                *player_hit_in = HIT_AGAIN;
                player.hurt(HIT_HURT * (v.length() - CRUSH_SPEED));
                player.push(knock(v));
            }
        }
        for (e, tf, mut s, thrown) in &mut things {
            let a = s.aabb(tf.translation);
            if s.hp <= 0.0 || !near(&a) {
                continue;
            }
            let Some((v, above)) = hit(&a) else {
                continue;
            };
            if crushed(v, above) {
                s.hp = 0.0;
            } else if !thrown {
                s.hp -= HIT_HURT * (v.length() - CRUSH_SPEED);
                if s.hp > 0.0 {
                    commands.entity(e).insert(Thrown(knock(v)));
                }
            }
            if s.hp <= 0.0 {
                commands.entity(e).insert(Killed::default());
            }
        }
    }
}

/// Falling groups that landed (`Crumbled`) throw their broken boxes as debris; a big one rumbles and is
/// heard.
#[allow(clippy::too_many_arguments)]
fn crumble(
    mut commands: Commands,
    time: Res<Time>,
    (tuning, palette): (Res<Tuning>, Res<Palette>),
    mut look: ResMut<Look>,
    mut debris: ResMut<Debris>,
    mut landed: MessageReader<Crumbled>,
    (mut sound, mut noises): (ResMut<SoundQueue>, ResMut<Noises>),
    mut quiet: Local<f32>,
) {
    *quiet -= time.delta_secs();
    let cube = palette.cube();
    for c in landed.read() {
        let from: Vec<(Aabb, Handle<StandardMaterial>)> = c
            .pieces
            .iter()
            .map(|(b, i)| (*b, palette.material(*i)))
            .collect();
        let volume: f32 = c.pieces.iter().map(|(b, _)| carve::volume(b)).sum();
        let Some(first) = c.pieces.first() else {
            continue;
        };
        let (mut lo, mut hi) = (first.0.min, first.0.max);
        for (b, _) in &c.pieces {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
        let center = Vec3::new((lo.x + hi.x) / 2.0, lo.y, (lo.z + hi.z) / 2.0);
        let t = Throw {
            from: &from,
            count: debris_count(volume * 0.5, tuning.get(Knob::DebrisAmount)).min(40),
            center,
            speed: (c.speed * 0.4).clamp(2.0, 10.0),
            by_player: false,
        };
        scatter(&mut commands, &mut debris, &mut look, &cube, t, &tuning);
        if volume > 4.0 && *quiet <= 0.0 {
            *quiet = 0.4;
            sound.play(Sfx::Rumble, Some(center), 1.0);
            noises.make(center, HEAR * 0.5);
        }
    }
}

/// A piece gets `dt` s older, divided by the debris `life` setting (read live, so a changed setting also
/// shortens or lengthens the lives of the pieces already lying).
pub(crate) fn age(p: &mut Piece, dt: f32, life: f32) {
    p.age += dt / life.max(0.01);
}

/// Whether a piece's life is over.
pub(crate) fn expired(p: &Piece) -> bool {
    p.age >= p.life
}

/// How big a piece is drawn: 1, shrinking to 0 over its last `SINK` s.
pub(crate) fn shrink(p: &Piece) -> f32 {
    ((p.life - p.age) / SINK.min(p.life * 0.5)).clamp(0.0, 1.0)
}

/// The debris' frame: woken where the world changed, moved (awake pieces only, grouped by place so the boxes
/// near them are gathered once a group), fast pieces hurt, old ones and those off the loaded world gone,
/// drawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fly(
    mut commands: Commands,
    time: Res<Time>,
    (level, tuning): (Res<Level>, Res<Tuning>),
    mut debris: ResMut<Debris>,
    mut bits: Query<&mut Transform, (With<Bit>, Without<Player>)>,
    mut cuts: MessageReader<WorldCut>,
    mut player: Single<&mut Player>,
    mut things: Query<
        (Entity, &Transform, &mut Shootable, Option<&Sided>, Has<Pet>),
        (Without<Killed>, Without<Player>, Without<Bit>),
    >,
    (mut world, mut boxes): (Local<Option<u32>>, Local<Vec<Aabb>>),
) {
    let debris = &mut *debris;
    // A new world (N, a rebuilt city) has no debris or bombs of the old one.
    if *world != Some(level.world) {
        *world = Some(level.world);
        let bombs = debris.bombs.drain(..).map(|(e, ..)| e);
        for e in debris.pieces.drain(..).map(|(e, _)| e).chain(bombs) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
    }
    for cut in cuts.read() {
        for (_, p) in debris.pieces.iter_mut().filter(|(_, p)| p.asleep) {
            if cut.near(p.pos, 1.0) {
                p.asleep = false;
                p.still = 0.0;
            }
        }
    }
    let dt = time.delta_secs().min(1.0 / 20.0);
    let g = G * tuning.get(Knob::Gravity);
    let life = tuning.get(Knob::DebrisLife);
    for (_, p) in debris.pieces.iter_mut() {
        age(p, dt, life);
    }
    // The awake pieces by 8 m cells: the boxes of each cell's reach are gathered once.
    let mut cells: HashMap<IVec3, Vec<usize>> = HashMap::new();
    for (i, (_, p)) in debris.pieces.iter().enumerate() {
        if !p.asleep {
            cells
                .entry((p.pos / 8.0).floor().as_ivec3())
                .or_default()
                .push(i);
        }
    }
    let mut moved = Vec::new();
    for list in cells.values() {
        let mut region = debris.pieces[list[0]].1.aabb();
        for &i in list {
            let p = &debris.pieces[i].1;
            let reach = Vec3::splat(p.vel.length() * dt + 0.5);
            region.min = region.min.min(p.pos - p.half - reach);
            region.max = region.max.max(p.pos + p.half + reach);
        }
        level.boxes_touching(&region, &mut boxes);
        for &i in list {
            step(&mut debris.pieces[i].1, &boxes, g, dt);
            moved.push(i);
        }
    }
    // Fast pieces hurt what they hit (once: they lose their speed).
    let rules = Rules {
        friendly_fire: tuning.on(Knob::FriendlyFire),
        self_damage: tuning.on(Knob::SelfDamage),
        god: player.god,
    };
    let body = player.body();
    for &i in &moved {
        let p = &mut debris.pieces[i].1;
        let speed = p.vel.length();
        if p.dust || speed < HURT_SPEED {
            continue;
        }
        let hurt = (speed - HURT_SPEED) * p.size() * HURT;
        let a = p.aabb();
        let knock = p.vel * (p.size() * KNOCK).min(KNOCK_MOST);
        if carve::overlap(&a, &body) && hurts(Target::Player, p.by_player, rules) {
            player.hurt(hurt);
            player.push(knock);
            p.vel *= 0.2;
            continue;
        }
        for (e, tf, mut s, sided, pet) in &mut things {
            if s.hp <= 0.0 || !carve::overlap(&a, &s.aabb(tf.translation)) {
                continue;
            }
            let side = if pet {
                Side::Friend
            } else {
                sided.map_or(Side::Enemy, |x| x.side)
            };
            if hurts(Target::Thing(side), p.by_player, rules) {
                s.hp -= hurt;
                if p.by_player {
                    s.hurt_by = Some(Attacker::Player);
                    s.harm.stray(hurt);
                }
                if s.hp <= 0.0 {
                    commands.entity(e).insert(Killed {
                        by_player: p.by_player,
                        stray: p.by_player,
                        ..default()
                    });
                } else {
                    let v = knock.length();
                    commands
                        .entity(e)
                        .insert(Thrown(knock.normalize_or_zero() * throw_speed(v, s.half)));
                }
                p.vel *= 0.2;
                break;
            }
        }
    }
    // Drawn: the pieces that moved, and those shrinking away.
    let fading = debris
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, (_, p))| p.asleep && p.age > p.life - SINK)
        .map(|(i, _)| i);
    let drawn: Vec<usize> = moved.iter().copied().chain(fading).collect();
    for i in drawn {
        let (e, p) = &debris.pieces[i];
        if let Ok(mut tf) = bits.get_mut(*e) {
            tf.translation = p.pos;
            tf.rotation = Quat::from_axis_angle(p.spin.0, p.spin.2);
            tf.scale = p.half * 2.0 * shrink(p);
        }
    }
    debris.pieces.retain(|(e, p)| {
        let keep = !expired(p) && p.pos.y > -60.0 && level.loaded(p.pos);
        if !keep && let Ok(mut ec) = commands.get_entity(*e) {
            ec.despawn();
        }
        keep
    });
}

/// Bodies in the air fly under gravity (the gravity setting); a wall stops them sideways; on the ground
/// under them they land (hurt over `LAND_SAFE` m/s) and slide to a stop, then their own moves go on.
/// Below the bedrock they are gone (killed).
#[allow(clippy::type_complexity)]
fn throw(
    mut commands: Commands,
    time: Res<Time>,
    (level, tuning): (Res<Level>, Res<Tuning>),
    mut thrown: Query<
        (
            Entity,
            &mut Transform,
            &mut Thrown,
            Option<&mut Shootable>,
            Has<Killed>,
        ),
        (Without<Player>, Without<Bit>),
    >,
) {
    let dt = time.delta_secs().min(1.0 / 20.0);
    let g = 9.81 * tuning.get(Knob::Gravity);
    for (e, mut tf, mut t, shootable, dead) in &mut thrown {
        let pos = tf.translation;
        t.0.y -= g * dt;
        let mut next = pos + t.0 * dt;
        let up = Vec3::Y * 0.5;
        if (next - pos).with_y(0.0).length() > 1e-4
            && level.blocked(pos + up, Vec3::new(next.x, pos.y, next.z) + up)
        {
            (next.x, next.z) = (pos.x, pos.z);
            (t.0.x, t.0.z) = (0.0, 0.0);
        }
        let from = Vec3::new(next.x, pos.y.max(next.y) + 0.5, next.z);
        let reach = from.y - crate::level::BEDROCK + 10.0;
        let ground = level
            .raycast(from, Vec3::NEG_Y, reach)
            .map(|(d, _)| from.y - d);
        if let Some(gy) = ground
            && next.y <= gy
        {
            let hit = -t.0.y;
            next.y = gy;
            t.0.y = 0.0;
            if let Some(mut s) = shootable
                && !dead
                && hit > LAND_SAFE
            {
                s.hp -= (hit - LAND_SAFE) * LAND_HURT;
                if s.hp <= 0.0 {
                    commands.entity(e).insert(Killed::default());
                }
            }
            let slide = (-SLIDE * dt).exp();
            (t.0.x, t.0.z) = (t.0.x * slide, t.0.z * slide);
            if t.0.with_y(0.0).length() < 0.5 {
                commands.entity(e).remove::<Thrown>();
            }
        } else if next.y < crate::level::BEDROCK - 20.0 {
            commands.entity(e).remove::<Thrown>();
            if !dead {
                commands.entity(e).insert(Killed::default());
            }
        }
        tf.translation = next;
    }
}

/// A creature or other player, living or dead, whose ground is gone falls (`Thrown`): where the world was cut
/// (`WorldCut`), near a falling body (its parts are no ground: what stood on a toppling building falls with
/// it instead of hanging where its roof was), and right when it is killed (a flyer shot out of the air, a
/// climber off its wall). Not one holding on by itself (alive on a wall, mid-leap or flying, or on a rope),
/// nor a dead creature already sinking away.
#[allow(clippy::type_complexity)]
fn fall_in(
    mut commands: Commands,
    level: Res<Level>,
    mut cuts: MessageReader<WorldCut>,
    bodies: Query<
        (
            Entity,
            &Transform,
            Option<&Dog>,
            Option<&crate::rivals::Rival>,
            Option<Ref<Killed>>,
        ),
        (
            Or<(With<Dog>, With<crate::rivals::Rival>)>,
            Without<Thrown>,
            Without<Player>,
            Without<Bit>,
        ),
    >,
) {
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    let zones = level.falling_zones(2.0);
    for (e, tf, dog, rival, killed) in &bodies {
        let p = tf.translation;
        let just_killed = killed.as_ref().is_some_and(|k| k.is_added());
        if holds(dog, rival, killed.as_deref())
            || !(just_killed
                || cuts.iter().any(|c| c.near(p, 2.0))
                || zones.iter().any(|z| within(z, p)))
        {
            continue;
        }
        if level
            .raycast_still(p + Vec3::Y * 0.3, Vec3::NEG_Y, 0.6)
            .is_none()
        {
            commands.entity(e).insert(Thrown(Vec3::ZERO));
        }
    }
}

/// Whether a creature or other player stays where it is without ground under it: alive on a wall, mid-leap,
/// flying or on a rope; dead, a creature's body sinking away.
fn holds(dog: Option<&Dog>, rival: Option<&crate::rivals::Rival>, killed: Option<&Killed>) -> bool {
    match killed {
        None => dog.is_some_and(Dog::clings) || rival.is_some_and(crate::rivals::Rival::on_move),
        Some(k) => dog.is_some() && k.t > crate::dogs::SINK_AFTER,
    }
}

/// How many things hang in the air with nothing standing under them (the scripted runs' `hanging`): weapons,
/// supplies and artifacts more than 1.5 m over what stands under their floor, creatures and other players
/// alive or dead (not those that hold on, `holds`), falling ones too.
pub(crate) fn hanging(world: &mut World) -> usize {
    let mut feet = lying_feet::<crate::loot::Pickup>(world);
    feet.extend(lying_feet::<crate::supplies::Supply>(world));
    feet.extend(lying_feet::<crate::artifacts::Artifact>(world));
    let mut q = world.query_filtered::<(
        &Transform,
        Option<&Dog>,
        Option<&crate::rivals::Rival>,
        Option<&Killed>,
    ), (Or<(With<Dog>, With<crate::rivals::Rival>)>, Without<Player>)>();
    feet.extend(
        q.iter(world)
            .filter(|(_, dog, rival, killed)| !holds(*dog, *rival, *killed))
            .map(|(tf, ..)| tf.translation),
    );
    let level = world.resource::<Level>();
    feet.iter()
        .filter(|p| {
            level
                .raycast_still(**p + Vec3::Y * 0.3, Vec3::NEG_Y, 1.8)
                .is_none()
        })
        .count()
}

/// Where the floors of the lying things of a kind are.
fn lying_feet<T: Lying>(world: &mut World) -> Vec<Vec3> {
    world
        .query::<&T>()
        .iter(world)
        .map(|t| t.place() - Vec3::Y * T::LIFT)
        .collect()
}

/// Whether `p` lies in the box.
fn within(b: &Aabb, p: Vec3) -> bool {
    p.cmpge(b.min).all() && p.cmple(b.max).all()
}

/// Something lying in the world `LIFT` m over its floor (a weapon, a supply, an artifact): where it lies.
pub(crate) trait Lying: Component<Mutability = bevy::ecs::component::Mutable> {
    /// How high over its floor it floats.
    const LIFT: f32;
    /// Where it lies (its floating swings about it), to move it.
    fn base(&mut self) -> &mut Vec3;
    /// Where it lies.
    fn place(&self) -> Vec3;
}

/// A lying thing falling to the ground under it: its speed down, m/s.
#[derive(Component)]
struct Dropping(f32);

/// A lying thing whose floor is gone (the world cut there, or a falling body was its floor), or laid where
/// there is none (a player killed on a rope, in flight or over a roof's edge drops its things in the air),
/// falls under gravity to what stands under it and lies there; below the bedrock it is gone.
fn drop_lying<T: Lying>(
    mut commands: Commands,
    time: Res<Time>,
    (level, tuning): (Res<Level>, Res<Tuning>),
    mut cuts: MessageReader<WorldCut>,
    mut items: Query<(Entity, &mut T, Option<&mut Dropping>)>,
) {
    let dt = time.delta_secs().min(1.0 / 20.0);
    let g = 9.81 * tuning.get(Knob::Gravity);
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    let zones = level.falling_zones(2.0);
    for (e, mut item, dropping) in &mut items {
        let new = item.is_added();
        let base = item.base();
        let feet = *base - Vec3::Y * T::LIFT;
        match dropping {
            Some(mut d) => {
                d.0 += g * dt;
                let next = base.y - d.0 * dt;
                let reach = base.y - crate::level::BEDROCK + 10.0;
                let floor = level
                    .raycast_still(*base, Vec3::NEG_Y, reach)
                    .map(|(t, _)| base.y - t);
                match floor {
                    Some(f) if next - T::LIFT <= f => {
                        base.y = f + T::LIFT;
                        commands.entity(e).remove::<Dropping>();
                    }
                    _ if next < crate::level::BEDROCK - 20.0 => commands.entity(e).despawn(),
                    _ => base.y = next,
                }
            }
            None => {
                let near = new
                    || cuts.iter().any(|c| c.near(feet, 2.0))
                    || zones.iter().any(|z| within(z, feet));
                if near
                    && level
                        .raycast_still(feet + Vec3::Y * 0.3, Vec3::NEG_Y, 0.6)
                        .is_none()
                {
                    commands.entity(e).insert(Dropping(0.0));
                }
            }
        }
    }
}

/// The fireballs grow fast, drift and shrink away in `FIRE_LIFE` s; the flashes of light fade in
/// `FLASH_LIFE` s.
fn effects(
    mut commands: Commands,
    time: Res<Time>,
    mut fx: Query<(Entity, &mut Fx, &mut Transform, Option<&mut PointLight>), Without<Player>>,
) {
    let dt = time.delta_secs();
    for (e, mut f, mut tf, light) in &mut fx {
        let over = match &mut *f {
            Fx::Fire { age, size, drift } => {
                *age += dt;
                let t = *age / FIRE_LIFE;
                tf.scale =
                    *size * (t * 5.0).min(1.0) * (1.0 - t).max(0.0).sqrt() + Vec3::splat(0.001);
                tf.translation += *drift * dt * (1.0 - t).max(0.0);
                t >= 1.0
            }
            Fx::Flash { age, peak } => {
                *age += dt;
                let k = (1.0 - *age / FLASH_LIFE).max(0.0);
                if let Some(mut l) = light {
                    l.intensity = *peak * k * k;
                }
                k <= 0.0
            }
        };
        if over {
            commands.entity(e).despawn();
        }
    }
}

/// The camera shakes after a blast near it (not while dead: the camera stands still then).
fn shake(
    time: Res<Time>,
    mut shake: ResMut<Shake>,
    camera: Single<(&Player, &mut Transform)>,
    mut look: ResMut<Look>,
) {
    if shake.0 < 0.005 {
        shake.0 = 0.0;
        return;
    }
    let (player, mut tf) = camera.into_inner();
    if !player.dead {
        let rng = &mut look.rng;
        let r = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        tf.translation += r * shake.0 * 0.4;
    }
    shake.0 *= (-6.0 * time.delta_secs()).exp();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(min: [f32; 3], max: [f32; 3]) -> Aabb {
        Aabb {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        }
    }

    /// A piece thrown over a slab bounces, slides, comes to rest on top of it and sleeps; asleep it no
    /// longer moves.
    #[test]
    fn debris_comes_to_rest_on_a_slab() {
        let slab = [bx([-50.0, -0.2, -50.0], [50.0, 0.0, 50.0])];
        let mut p = Piece::new(
            Vec3::new(0.0, 3.0, 0.0),
            Vec3::splat(0.2),
            Vec3::new(4.0, 6.0, -2.0),
            20.0,
        );
        let dt = 1.0 / 60.0;
        for _ in 0..600 {
            step(&mut p, &slab, G, dt);
        }
        assert!(p.asleep, "{p:?}");
        assert!((p.pos.y - 0.2).abs() < 0.01, "{}", p.pos.y);
        assert!(
            p.pos.x > 1.0 && p.pos.x < 20.0,
            "it slid a little: {}",
            p.pos.x
        );
        let at = p.pos;
        step(&mut p, &slab, G, dt);
        assert_eq!(p.pos, at);
    }

    /// No speed takes a piece through a 0.2 m slab or wall: at 60 m/s down onto a floor, and sideways into
    /// a wall, it stops at the face.
    #[test]
    fn debris_never_tunnels() {
        let floor = [bx([-50.0, 0.0, -50.0], [50.0, 0.2, 50.0])];
        let dt = 1.0 / 60.0;
        for start in [1.1, 3.0, 10.0, 37.3] {
            let mut p = Piece::new(
                Vec3::new(0.0, start, 0.0),
                Vec3::splat(0.075),
                Vec3::new(0.0, -60.0, 0.0),
                20.0,
            );
            for _ in 0..240 {
                step(&mut p, &floor, G, dt);
                assert!(
                    p.pos.y - p.half.y >= 0.2 - 1e-3,
                    "from {start}: {}",
                    p.pos.y
                );
            }
        }
        let wall = [
            bx([5.0, 0.0, -50.0], [5.2, 10.0, 50.0]),
            bx([-50.0, -1.0, -50.0], [50.0, 0.0, 50.0]),
        ];
        let mut p = Piece::new(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::splat(0.075),
            Vec3::new(60.0, 0.0, 0.0),
            20.0,
        );
        for _ in 0..240 {
            step(&mut p, &wall, G, dt);
            assert!(p.pos.x + p.half.x <= 5.0 + 1e-3, "{}", p.pos.x);
        }
        // Born inside a wall, a piece gets out instead of sticking.
        let mut p = Piece::new(
            Vec3::new(5.1, 2.0, 0.0),
            Vec3::splat(0.05),
            Vec3::new(-3.0, 0.0, 0.0),
            20.0,
        );
        for _ in 0..30 {
            step(&mut p, &wall, G, dt);
        }
        assert!(p.pos.x < 5.0, "{}", p.pos.x);
    }

    /// A piece's life ends after `life` seconds; it shrinks away over its last seconds; the cap drops the
    /// oldest so the new ones fit; the cap follows the debris setting (120 as designed).
    #[test]
    fn debris_life_and_cap() {
        let mut p = Piece::new(Vec3::ZERO, Vec3::splat(0.1), Vec3::ZERO, 20.0);
        p.asleep = true;
        let floor: [Aabb; 0] = [];
        for _ in 0..(18.0 * 60.0) as usize {
            step(&mut p, &floor, G, 1.0 / 60.0);
            age(&mut p, 1.0 / 60.0, 1.0);
        }
        assert!(!expired(&p));
        assert_eq!(shrink(&p), 1.0);
        for _ in 0..45 {
            age(&mut p, 1.0 / 60.0, 1.0);
        }
        assert!(shrink(&p) > 0.0 && shrink(&p) < 1.0);
        for _ in 0..90 {
            age(&mut p, 1.0 / 60.0, 1.0);
        }
        assert!(expired(&p));
        // A setting of 0.1 ends a fresh piece's 20 s in 2 s.
        let mut q = Piece::new(Vec3::ZERO, Vec3::splat(0.1), Vec3::ZERO, 20.0);
        for _ in 0..121 {
            age(&mut q, 1.0 / 60.0, 0.1);
        }
        assert!(expired(&q));
        assert_eq!(debris_cap(1.0), 120);
        assert_eq!(over_cap(390, 30, 400), 20);
        assert_eq!(over_cap(10, 30, 400), 0);
        assert_eq!(over_cap(400, 500, 400), 400);
        assert!(debris_cap(0.0) > 0 && debris_cap(3.0) > debris_cap(1.0));
    }

    /// The count follows the cut volume and the debris setting, capped per blast; nothing cut, nothing
    /// thrown.
    #[test]
    fn debris_count_by_volume_and_setting() {
        assert_eq!(debris_count(0.0, 1.0), 0);
        assert_eq!(debris_count(10.0, 0.0), 0);
        assert_eq!(debris_count(f32::NAN, 1.0), 0);
        assert_eq!(debris_count(7.5, 1.0), 8);
        assert_eq!(debris_count(7.5, 2.0), 15);
        assert!(debris_count(2.0, 1.0) < debris_count(8.0, 1.0));
        assert_eq!(debris_count(1000.0, 1.0), 30);
        assert_eq!(debris_count(1000.0, 0.5), 15);
    }

    /// Full damage at the core, falling to none at `REACH` times the radius; none behind a wall (one sight
    /// line test).
    #[test]
    fn blast_falloff_and_cover() {
        assert_eq!(falloff(0.0, 3.0), 1.0);
        assert_eq!(falloff(0.9, 3.0), 1.0);
        assert_eq!(falloff(6.0, 3.0), 0.0);
        assert_eq!(falloff(60.0, 3.0), 0.0);
        assert!(falloff(2.0, 3.0) > falloff(4.0, 3.0) && falloff(4.0, 3.0) > 0.0);
        assert_eq!(falloff(1.0, 0.0), 0.0);
        let b = Blast {
            center: Vec3::new(0.0, 1.0, 0.0),
            radius: 3.0,
            power: 1.0,
            by_player: false,
        };
        let target = Vec3::new(4.0, 1.0, 0.0);
        let wall = [bx([2.0, 0.0, -5.0], [2.3, 3.0, 5.0])];
        let open = crate::level::segment_blocked(&[], target, b.center);
        let behind = crate::level::segment_blocked(&wall, target, b.center);
        assert!(!open && behind);
        let r = Rules::default();
        assert!(damage(Target::Player, &b, 4.0, open, r, 1.0) > 0.0);
        assert_eq!(damage(Target::Player, &b, 4.0, behind, r, 1.0), 0.0);
    }

    /// A blast set off on a wall's face (the point looked at) covers nobody in front of that face, from
    /// either side and along every axis; whoever is behind the wall is covered.
    #[test]
    fn a_blast_on_a_wall_face_covers_nobody_in_front() {
        let wall = bx([10.0, 0.0, 10.0], [10.3, 4.0, 14.0]);
        let level = crate::level::test_level(&[wall]);
        let west = Vec3::new(10.0, 1.5, 12.0);
        let east = Vec3::new(10.3, 1.5, 12.0);
        assert!(!covered(&level, Vec3::new(6.0, 1.0, 12.0), west));
        assert!(!covered(&level, Vec3::new(6.0, 1.0, 9.0), west));
        assert!(covered(&level, Vec3::new(14.0, 1.0, 12.0), west));
        assert!(!covered(&level, Vec3::new(14.0, 1.0, 12.0), east));
        assert!(covered(&level, Vec3::new(6.0, 1.0, 12.0), east));
        let wall = bx([10.0, 0.0, 10.0], [14.0, 4.0, 10.3]);
        let level = crate::level::test_level(&[wall]);
        let south = Vec3::new(12.0, 1.5, 10.0);
        assert!(!covered(&level, Vec3::new(12.0, 1.0, 6.0), south));
        assert!(covered(&level, Vec3::new(12.0, 1.0, 14.0), south));
    }

    /// A new world (N, a rebuilt city) drops the blasts that waited and the tiles of a big one: nothing of
    /// them is cut into the new city.
    #[test]
    fn a_new_world_drops_waiting_blasts() {
        let mut level = crate::level::test_level(&[]);
        let mut blasts = Blasts::default();
        blasts.follow(level.world);
        blasts.push(Blast {
            center: Vec3::ZERO,
            radius: 3.0,
            power: 1.0,
            by_player: true,
        });
        blasts.big.push_back(tiles(Vec3::ZERO, 30.0).into());
        blasts.follow(level.world);
        assert_eq!((blasts.queue.len(), blasts.big.len()), (1, 1));
        crate::level::test_new_world(&mut level);
        blasts.follow(level.world);
        assert!(blasts.queue.is_empty() && blasts.big.is_empty());
    }

    /// Who a blast hurts: the player (not in god mode; its own blasts only with self damage), enemies and
    /// neutrals always, friends and pets by the player's blasts only with friendly fire; the damage setting
    /// scales it.
    #[test]
    fn damage_table() {
        let mine = Blast {
            center: Vec3::ZERO,
            radius: 3.0,
            power: 1.0,
            by_player: true,
        };
        let world = Blast {
            by_player: false,
            ..mine
        };
        let r = Rules {
            friendly_fire: false,
            self_damage: true,
            god: false,
        };
        let d = |t, b: &Blast, r| damage(t, b, 0.5, false, r, 1.0);
        assert_eq!(d(Target::Player, &mine, r), DAMAGE);
        assert_eq!(d(Target::Player, &world, r), DAMAGE);
        assert_eq!(d(Target::Thing(Side::Enemy), &mine, r), DAMAGE);
        assert_eq!(d(Target::Thing(Side::Neutral), &mine, r), DAMAGE);
        assert_eq!(d(Target::Thing(Side::Friend), &mine, r), 0.0);
        assert_eq!(d(Target::Thing(Side::Friend), &world, r), DAMAGE);
        let ff = Rules {
            friendly_fire: true,
            ..r
        };
        assert_eq!(d(Target::Thing(Side::Friend), &mine, ff), DAMAGE);
        let god = Rules { god: true, ..r };
        assert_eq!(d(Target::Player, &world, god), 0.0);
        assert_eq!(d(Target::Player, &mine, god), 0.0);
        let no_self = Rules {
            self_damage: false,
            ..r
        };
        assert_eq!(d(Target::Player, &mine, no_self), 0.0);
        assert_eq!(d(Target::Player, &world, no_self), DAMAGE);
        assert_eq!(
            damage(Target::Player, &world, 0.5, false, r, 2.0),
            2.0 * DAMAGE
        );
        assert_eq!(damage(Target::Player, &world, 0.5, false, r, 0.0), 0.0);
    }

    /// A big blast is cut over several frames in tiles no wider than `TILE`, the nearest first, filling the
    /// blocky ball; a wish above `MOST_RADIUS` is cut to it.
    #[test]
    fn big_blast_is_split_over_frames() {
        let c = Vec3::new(10.0, 2.0, -5.0);
        let t = tiles(c, 30.0);
        let frames = t.len().div_ceil(TILES_PER_FRAME);
        assert!(frames >= 10, "{} tiles", t.len());
        for b in &t {
            let s = b.max - b.min;
            assert!(s.x <= TILE + 1e-3 && s.z <= TILE + 1e-3, "{s}");
        }
        let v: f32 = t.iter().map(carve::volume).sum();
        let ball: f32 = carve::ball(c, 30.0).iter().map(carve::volume).sum();
        assert!((v - ball).abs() < 1e-3 * ball);
        let d = |b: &Aabb| ((b.min + b.max) / 2.0).distance(c);
        assert!(t.windows(2).all(|w| d(&w[0]) <= d(&w[1]) + 1e-4));
        assert_eq!(tiles(c, 80.0).len(), t.len());
        // A small one is one tile a slab.
        assert_eq!(tiles(c, 2.5).len(), carve::ball(c, 2.5).len());
        let mut q = Blasts::default();
        q.push(Blast {
            center: c,
            radius: 80.0,
            power: 1.0,
            by_player: false,
        });
        q.push(Blast {
            center: Vec3::NAN,
            radius: 1.0,
            power: 1.0,
            by_player: false,
        });
        assert_eq!(q.queue.len(), 1);
        assert_eq!(q.queue[0].radius, MOST_RADIUS);
    }

    /// A box falling onto a body crushes it; the floor it stands on does not.
    #[test]
    fn crushed_from_above() {
        let body = bx([-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]);
        assert!(from_above(&bx([-2.0, 1.0, -2.0], [2.0, 1.3, 2.0]), &body));
        assert!(!from_above(&bx([-2.0, -0.3, -2.0], [2.0, 0.0, 2.0]), &body));
        assert!(!from_above(&bx([-2.0, 2.0, -2.0], [2.0, 2.3, 2.0]), &body));
        assert!(!from_above(&bx([1.0, 1.0, -2.0], [2.0, 1.3, 2.0]), &body));
    }

    /// A blast throws a small body at its full push, a big one less by its size.
    #[test]
    fn big_bodies_fly_less() {
        assert_eq!(throw_speed(10.0, 0.3), 10.0);
        assert_eq!(throw_speed(10.0, 0.4), 10.0);
        assert!((throw_speed(10.0, 2.0) - 2.0).abs() < 1e-5);
    }

    /// A standing building on a block at the origin, 20 × 18 m and 22 m high.
    fn building() -> Standing {
        Standing {
            block: Vec3::new(0.0, 0.0, 0.0),
            bound: bx([4.0, 0.0, 4.0], [24.0, 22.0, 22.0]),
            support: 1.0,
        }
    }

    /// A demolition cuts the lowest `CUT_STOREYS` storeys with collapse on, every storey from the top down
    /// with collapse 0; tiles stay at most `TILE` wide and cover the building's plan.
    #[test]
    fn demolition_cuts_the_base_or_every_storey() {
        let s = building();
        let cut = demolition(&s, true);
        assert!(!cut.is_empty());
        for c in &cut {
            assert!(c.max.x - c.min.x <= TILE + 1e-3 && c.max.z - c.min.z <= TILE + 1e-3);
            let hi = CUT_STOREYS * FH - CUT_BELOW;
            assert!((c.min.y - CUT_FROM).abs() < 1e-4 && (c.max.y - hi).abs() < 1e-4);
        }
        let area: f32 = cut
            .iter()
            .map(|c| (c.max.x - c.min.x) * (c.max.z - c.min.z))
            .sum();
        assert!((area - 20.1 * 18.1).abs() < 0.1, "{area}");
        let all = demolition(&s, false);
        let top = all.iter().map(|c| c.max.y).fold(0.0, f32::max);
        let low = all.iter().map(|c| c.min.y).fold(f32::MAX, f32::min);
        assert!(top > 22.0 && (low - CUT_FROM).abs() < 1e-4, "{top} {low}");
        assert!(all.len() > cut.len() * 5);
    }

    /// The building looked at is the one whose block holds the point, from its terrace to its top.
    #[test]
    fn building_at_finds_the_block() {
        let s = [building()];
        assert!(building_at(&s, Vec3::new(10.0, 5.0, 10.0)).is_some());
        assert!(building_at(&s, Vec3::new(-0.5, 0.0, 10.0)).is_some());
        assert!(building_at(&s, Vec3::new(10.0, 30.0, 10.0)).is_none());
        assert!(building_at(&s, Vec3::new(BLOCK + 3.0, 5.0, 10.0)).is_none());
    }

    /// The nearest group of a kind in front is found, its middle and spread; behind, too far, unseen or of
    /// another kind it is not.
    #[test]
    fn group_in_view_takes_the_nearest_seen() {
        let eye =
            Transform::from_xyz(0.0, 1.7, 0.0).looking_at(Vec3::new(0.0, 1.7, -10.0), Vec3::Y);
        let c = |k: &str, x: f32, z: f32| (k.to_string(), Vec3::new(x, 0.0, z));
        let all = vec![
            c("spider", 0.0, -20.0),
            c("spider", 2.0, -20.0),
            c("spider", 0.0, -60.0),
            c("dog", 0.0, -10.0),
            c("spider", 0.0, 10.0),
            c("spider", 0.0, -90.0),
        ];
        let (mid, spread) = group_in_view(&all, &eye, Some("spider"), |_| true).unwrap();
        assert!((mid - Vec3::new(1.0, 0.0, -20.0)).length() < 1e-4 && (spread - 1.0).abs() < 1e-4);
        let (mid, _) = group_in_view(&all, &eye, None, |_| true).unwrap();
        assert!((mid.z + 10.0).abs() < 1e-4);
        let (mid, _) = group_in_view(&all, &eye, Some("spider"), |p| p.z < -50.0).unwrap();
        assert!((mid.z + 60.0).abs() < 1e-4);
        assert!(group_in_view(&all, &eye, Some("bear"), |_| true).is_none());
        assert!(group_in_view(&all, &eye, Some("spider"), |_| false).is_none());
    }

    /// Debris falls slower in low gravity: after the same time a piece dropped on the moon is higher.
    #[test]
    fn low_gravity_slows_debris() {
        let floor = [bx([-50.0, -0.2, -50.0], [50.0, 0.0, 50.0])];
        let drop = |g: f32| {
            let mut p = Piece::new(
                Vec3::new(0.0, 20.0, 0.0),
                Vec3::splat(0.2),
                Vec3::ZERO,
                20.0,
            );
            for _ in 0..60 {
                step(&mut p, &floor, g, 1.0 / 60.0);
            }
            p.pos.y
        };
        assert!(drop(G * 0.17) > drop(G) + 3.0);
    }
}
