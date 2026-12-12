//! Dogs: stray dogs in packs (`PACK` dogs each, up to `MAX_PACKS` packs) roam the streets around the player;
//! a pack is spawned out of sight on a street and removed when far behind. None come during the first
//! `GRACE` seconds after a (re)spawn or new world.
//! A pack wanders together (each dog steers toward its pack's center and keeps a little apart). When one dog
//! sees the player (line of sight within `Exposure`), hears a noise the player made (`Noises`: steps,
//! landings, shots) or a stranger calls (`DogCall`), the whole pack barks and gives chase. Sightings are
//! shared: when any dog or stranger sees the player, every dog knows it and chases (`Sighting`): while the
//! player is in sight (and `LIVE` s after) to the player's exact place, then for up to `MEMORY` s to the
//! place the player was last seen (until a dog has been there and found nothing, then the trail), searching a
//! path at once and again every `GUIDE_REPLAN` s or when the target moved `GUIDE_MOVE` m. Dogs see at least
//! `DOG_MIN_SIGHT` m.
//! Chasing: a dog that sees the player runs straight at it; otherwise it sniffs the player's trail (the
//! `Trail` of breadcrumbs the player left, fresh for `SCENT` seconds), from the nearest crumb (one it can
//! see first, else one it smells behind walls, searching a path to it) toward the newest, and so takes the way the player came, also into buildings and up stairs. Without a
//! sight, a sound or a fresh crumb for `LOSE` seconds it gives up; at the end of a cold trail it sniffs
//! around (wanders).
//! A chasing dog that is blocked, makes no progress for `STUCK_CHECK` seconds, or has its target above or
//! below it (a roof, an upper floor, a pit) searches a path (`find_path`: A* over a walkable grid within
//! `SEARCH_RADIUS`, through doors, around buildings, up and down stairs) and follows it. A search that
//! does not reach the target is taken only when it gets the dog `DEAD_END_GAIN` m closer and does not end
//! at a known dead end; otherwise the dog remembers its place as a dead end, runs to a random place
//! `EXPLORE` m away and searches again from there. Dogs never stop: a dog that wants to move but stays
//! within `IDLE_MOVE` for `IDLE_MAX` s runs to a random place the same way; still in place after
//! `IDLE_RELOCATE` s, or finding no way at all twice, it is put on a random street out of the player's
//! sight and searches again from there.
//! Pack brain (utility AI): every `DECIDE_EVERY` s each chasing pack scores its `Strategy` options from
//! a `PackView` (its size, losses, health, smartness, spread, distance; the player's health, artifacts,
//! being indoors or on a rope; whether it knows where the player is) and takes the best (the current one
//! gets `HYSTERESIS`): rope watch (both rope ends), siege (a tracker goes in, the others post round the
//! building), gather, rush (straight in, more leaps), decoy (one barks in front, the others get behind),
//! surround, retreat (back off and circle) or hunt (the tracker on the trail, the others fan out). The
//! pack strategies are shown above the radar.
//! Attack: the members of a pack close in from different sides (surround, `FLANK`), weave sideways to be
//! hard to hit (`WEAVE`) and bark now and then; close to the player half of them leap at the face
//! (`LEAP_*`, faster than running, a harder bite). Packs attack together: a spread-out chasing pack first
//! gathers at its center (at most `GATHER_MAX` s); a lone dog joins the nearest other pack, or stalks the
//! player at `STALK` m and barks without attacking.
//! On a rope the player is out of reach: chasing dogs search a path to the rope end the player is nearer
//! to (the ground under where it was thrown, or under / on the surface it is tied to), wait there, and bite
//! by jumping up to `JUMP_BITE` above them; a dog that reaches a rope end gnaws it through in `ROPE_CHEW` s
//! and the player falls.
//! Next to the player it bites (`BITE_DAMAGE` every `BITE_EVERY` s). Dogs walk on the level boxes: they
//! follow the ground, climb steps up to `STEP`, steer around walls and drop down ledges up to `DROP`.
//! Their eyes glow red. A bullet kills one: it falls on its side, lies and sinks away.
//! The director's `Style` (how the player plays, see `director`) shapes the dogs: Hunters bring one more
//! pack, one more dog per pack, rush and leap more; Stalkers are silent (no barks until close, soft paws),
//! sneak in slower from afar and favour siege, hunt and decoy; Lull brings one pack fewer, smaller packs,
//! half as often, and retreats sooner.
//! Night dogs are worse (`night` 0 by day, 1 at night, when the pack spawns): up to `MAX_PACKS` packs of
//! `PACK_NIGHT` dogs instead of one of `PACK_DAY`, stronger, faster, tougher, leap more often, see farther
//! and chase longer.
//! Every dog is different (`Traits`): fur color, size and strength (bite damage), health, speed, smartness
//! (how soon it notices it is stuck, how far and hard it searches a path, how often a stranger's guidance
//! makes it search anew).
//! The dogs need not be dogs: a creature is of a kind (`Tuning::kinds`, `creatures::Kind`: a body of any
//! form, a size from nano to colossal, its own speed, bite, health, sight, smartness, pack size and voice).
//! Several kinds live at once, a pack is one kind (`spawn_dogs`), pets are the pets' kind; `dress_dogs`
//! builds each creature from its kind and reads what kind and size make of it (`Form`). Size scales the
//! bite reach, how high a hanging player is bitten, the paw stride and volume and the pitch of the voice;
//! movement and the path search stay those of a dog.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use bevy::prelude::*;

use crate::artifacts::Found;
use crate::creatures::{self, Body, BodyField, DOG_REACH, DOG_TALL, Leg, Paints, Tail, Wing};
use crate::daylight::{DayTime, smooth, sun_height};
use crate::director::{Director, Style};
use crate::flashlight::Exposure;
use crate::level::{Aabb, Level, PITCH, Rng, ray_box, segment_blocked};
use crate::player::{HANG, Player, Ride};
use crate::sound::{Noises, Sfx, SoundQueue};
use crate::targets::{Blip, Killed, Kind, Shootable};
use crate::tuning::{Knob, Tuning};
use crate::watchers::DogCall;

pub struct DogsPlugin;

impl Plugin for DogsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DogRng(Rng(0xD065)))
            .insert_resource(Trail::default())
            .insert_resource(DogIntel::default())
            .insert_resource(Orders::default())
            .add_systems(Startup, setup_dogs)
            .add_systems(
                Update,
                (
                    record_trail,
                    spawn_dogs,
                    dress_dogs,
                    run_dogs,
                    sway_dogs,
                    dog_death,
                )
                    .chain()
                    .after(crate::player::PlayerSet),
            );
    }
}

/// No dogs this long after a (re)spawn or a new world.
#[allow(non_snake_case)]
#[inline]
fn GRACE() -> f32 {
    crate::params::get(crate::params::DOGS_GRACE)
}
/// Pets: a missing pet joins every `PET_EVERY` s, one killed comes back after `PET_RESPAWN` s. A pet fights
/// hostile creatures that hunt the player within `PET_GUARD` m, or any closer than `PET_CLOSE` m, and barks
/// only at a hunting one within `PET_BARK` m. Otherwise it patrols: its post on a ring `PET_RING` m around
/// the player (pets spread round it, the ring turning `PET_PATROL` rad/s while the player moves), at the
/// player's pace (silent paws unless the player runs); when the player stands, it stands at its post and
/// looks around for threats (within `PET_NEAR` m of the player when its post is behind a wall). It runs at most
/// `PET_PACE` times as fast as a dog, bites `PET_BITE` times as hard, and is brought back next to the player
/// beyond `PET_LEASH` m.
#[allow(non_snake_case)]
#[inline]
fn PET_EVERY() -> f32 {
    crate::params::get(crate::params::DOGS_PET_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn PET_RESPAWN() -> f32 {
    crate::params::get(crate::params::DOGS_PET_RESPAWN)
}
#[allow(non_snake_case)]
#[inline]
fn PET_GUARD() -> f32 {
    crate::params::get(crate::params::DOGS_PET_GUARD)
}
#[allow(non_snake_case)]
#[inline]
fn PET_CLOSE() -> f32 {
    crate::params::get(crate::params::DOGS_PET_CLOSE)
}
#[allow(non_snake_case)]
#[inline]
fn PET_BARK() -> f32 {
    crate::params::get(crate::params::DOGS_PET_BARK)
}
#[allow(non_snake_case)]
#[inline]
fn PET_NEAR() -> f32 {
    crate::params::get(crate::params::DOGS_PET_NEAR)
}
#[allow(non_snake_case)]
#[inline]
fn PET_RING() -> f32 {
    crate::params::get(crate::params::DOGS_PET_RING)
}
#[allow(non_snake_case)]
#[inline]
fn PET_PATROL() -> f32 {
    crate::params::get(crate::params::DOGS_PET_PATROL)
}
#[allow(non_snake_case)]
#[inline]
fn PET_PACE() -> f32 {
    crate::params::get(crate::params::DOGS_PET_PACE)
}
#[allow(non_snake_case)]
#[inline]
fn PET_BITE() -> f32 {
    crate::params::get(crate::params::DOGS_PET_BITE)
}
#[allow(non_snake_case)]
#[inline]
fn PET_LEASH() -> f32 {
    crate::params::get(crate::params::DOGS_PET_LEASH)
}
/// Packs at once by day and at night, dogs per pack by day and at night (random in the range).
const MAX_PACKS: (usize, usize) = (1, 3);
#[allow(non_snake_case)]
#[inline]
fn PACK_DAY() -> (u32, u32) {
    (
        crate::params::get(crate::params::DOGS_PACK_DAY_LO)
            .round()
            .max(0.0) as u32,
        crate::params::get(crate::params::DOGS_PACK_DAY_HI)
            .round()
            .max(0.0) as u32,
    )
}
#[allow(non_snake_case)]
#[inline]
fn PACK_NIGHT() -> (u32, u32) {
    (
        crate::params::get(crate::params::DOGS_PACK_NIGHT_LO)
            .round()
            .max(0.0) as u32,
        crate::params::get(crate::params::DOGS_PACK_NIGHT_HI)
            .round()
            .max(0.0) as u32,
    )
}
/// Health range of a dog (times its strength factor and its night factor).
#[allow(non_snake_case)]
#[inline]
fn HEALTH() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_HEALTH_LO),
        crate::params::get(crate::params::DOGS_HEALTH_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn SPAWN_EVERY() -> f32 {
    crate::params::get(crate::params::DOGS_SPAWN_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn SPAWN_DIST() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_SPAWN_DIST_LO),
        crate::params::get(crate::params::DOGS_SPAWN_DIST_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn DESPAWN_DIST() -> f32 {
    crate::params::get(crate::params::DOGS_DESPAWN_DIST)
}
/// Speeds of an average dog (times its `Traits::speed`).
#[allow(non_snake_case)]
#[inline]
fn WANDER_SPEED() -> f32 {
    crate::params::get(crate::params::DOGS_WANDER_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn CHASE_SPEED() -> f32 {
    crate::params::get(crate::params::DOGS_CHASE_SPEED)
}
/// Trait ranges: strength (bite damage factor, also the size), speed factor, smartness 0..1.
#[allow(non_snake_case)]
#[inline]
fn STRENGTH() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_STRENGTH_LO),
        crate::params::get(crate::params::DOGS_STRENGTH_HI),
    )
}
const SPEED: (f32, f32) = (0.75, 1.3);
/// Without seeing or hearing the player or smelling a fresh crumb this long, a chasing dog gives up.
#[allow(non_snake_case)]
#[inline]
fn LOSE() -> f32 {
    crate::params::get(crate::params::DOGS_LOSE)
}
/// A trail crumb can be smelled this long after the player left it.
#[allow(non_snake_case)]
#[inline]
fn SCENT() -> f32 {
    crate::params::get(crate::params::DOGS_SCENT)
}
/// Path search: grid step, reach around the dog (and up and down), node budget, searches per frame (all
/// dogs together); a path is dropped after `PATH_MAX` seconds and searched anew if still needed.
#[allow(non_snake_case)]
#[inline]
fn GRID() -> f32 {
    crate::params::get(crate::params::DOGS_GRID)
}
#[allow(non_snake_case)]
#[inline]
fn SEARCH_RADIUS() -> f32 {
    crate::params::get(crate::params::DOGS_SEARCH_RADIUS)
}
/// Up and down: the deepest pit (32 m) and the roof of the highest tower (18 floors, 63 m).
#[allow(non_snake_case)]
#[inline]
fn SEARCH_HEIGHT() -> f32 {
    crate::params::get(crate::params::DOGS_SEARCH_HEIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn SEARCH_NODES() -> usize {
    crate::params::get(crate::params::DOGS_SEARCH_NODES)
        .round()
        .max(0.0) as usize
}
/// Weight on the remaining-distance estimate (weighted A*: faster, paths a little longer).
#[allow(non_snake_case)]
#[inline]
fn GREED() -> f32 {
    crate::params::get(crate::params::DOGS_GREED)
}
#[allow(non_snake_case)]
#[inline]
fn SEARCHES_PER_FRAME() -> usize {
    crate::params::get(crate::params::DOGS_SEARCHES_PER_FRAME)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn PATH_MAX() -> f32 {
    crate::params::get(crate::params::DOGS_PATH_MAX)
}
/// Never stopping: wanting to move but staying within `IDLE_MOVE` m for `IDLE_MAX` s sends the dog on a
/// random run; after `IDLE_RELOCATE` s, or `FAILS` failed searches in a row, it is put on a street
/// `RELOCATE_DIST` from the player, out of sight.
#[allow(non_snake_case)]
#[inline]
fn IDLE_MOVE() -> f32 {
    crate::params::get(crate::params::DOGS_IDLE_MOVE)
}
#[allow(non_snake_case)]
#[inline]
fn IDLE_MAX() -> f32 {
    crate::params::get(crate::params::DOGS_IDLE_MAX)
}
#[allow(non_snake_case)]
#[inline]
fn IDLE_RELOCATE() -> f32 {
    crate::params::get(crate::params::DOGS_IDLE_RELOCATE)
}
#[allow(non_snake_case)]
#[inline]
fn FAILS() -> u32 {
    crate::params::get(crate::params::DOGS_FAILS)
        .round()
        .max(0.0) as u32
}
#[allow(non_snake_case)]
#[inline]
fn RELOCATE_DIST() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_RELOCATE_DIST_LO),
        crate::params::get(crate::params::DOGS_RELOCATE_DIST_HI),
    )
}
/// A search that does not reach the target must get the dog this much closer (else it is a dead end);
/// dead ends remembered per dog; how far a random run from a dead end goes (and at least `EXPLORE_MIN`).
#[allow(non_snake_case)]
#[inline]
fn DEAD_END_GAIN() -> f32 {
    crate::params::get(crate::params::DOGS_DEAD_END_GAIN)
}
#[allow(non_snake_case)]
#[inline]
fn DEAD_ENDS() -> usize {
    crate::params::get(crate::params::DOGS_DEAD_ENDS)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn EXPLORE() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_EXPLORE_LO),
        crate::params::get(crate::params::DOGS_EXPLORE_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn EXPLORE_MIN() -> f32 {
    crate::params::get(crate::params::DOGS_EXPLORE_MIN)
}
/// How high above itself a dog bites a player hanging on a rope (it jumps); gnawing a rope through.
#[allow(non_snake_case)]
#[inline]
fn JUMP_BITE() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_BITE)
}
#[allow(non_snake_case)]
#[inline]
fn ROPE_CHEW() -> f32 {
    crate::params::get(crate::params::DOGS_ROPE_CHEW)
}
/// Surround: pack members run in at `FLANK` degrees apart (at most `FLANK_MAX` off the straight line),
/// fully beyond `FLANK_FAR` m, straight within `FLANK_NEAR` m; beyond `WEAVE_NEAR` m they weave sideways
/// (`WEAVE` times the smartness, at least 0.3).
#[allow(non_snake_case)]
#[inline]
fn FLANK() -> f32 {
    crate::params::get(crate::params::DOGS_FLANK)
}
#[allow(non_snake_case)]
#[inline]
fn FLANK_MAX() -> f32 {
    crate::params::get(crate::params::DOGS_FLANK_MAX)
}
#[allow(non_snake_case)]
#[inline]
fn FLANK_FAR() -> f32 {
    crate::params::get(crate::params::DOGS_FLANK_FAR)
}
#[allow(non_snake_case)]
#[inline]
fn FLANK_NEAR() -> f32 {
    crate::params::get(crate::params::DOGS_FLANK_NEAR)
}
#[allow(non_snake_case)]
#[inline]
fn WEAVE() -> f32 {
    crate::params::get(crate::params::DOGS_WEAVE)
}
#[allow(non_snake_case)]
#[inline]
fn WEAVE_NEAR() -> f32 {
    crate::params::get(crate::params::DOGS_WEAVE_NEAR)
}
/// Leap at the face: from `LEAP_RANGE` m (once per approach, half the time), at `LEAP_SPEED` with a
/// `LEAP_HEIGHT` arc; the bite does `LEAP_DAMAGE` times the normal one; then `LEAP_COOLDOWN` s.
#[allow(non_snake_case)]
#[inline]
fn LEAP_RANGE() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_LEAP_RANGE_LO),
        crate::params::get(crate::params::DOGS_LEAP_RANGE_HI),
    )
}
#[allow(non_snake_case)]
#[inline]
fn LEAP_SPEED() -> f32 {
    crate::params::get(crate::params::DOGS_LEAP_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn LEAP_HEIGHT() -> f32 {
    crate::params::get(crate::params::DOGS_LEAP_HEIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn LEAP_DAMAGE() -> f32 {
    crate::params::get(crate::params::DOGS_LEAP_DAMAGE)
}
#[allow(non_snake_case)]
#[inline]
fn LEAP_COOLDOWN() -> f32 {
    crate::params::get(crate::params::DOGS_LEAP_COOLDOWN)
}
/// Packs: a chasing pack spread wider than `GATHER_SPREAD` m with no dog within `GATHER_NEAR` m of the
/// player gathers first (at most `GATHER_MAX` s); a lone dog joins a pack within `JOIN_RANGE` m, else
/// stalks at `STALK` m.
#[allow(non_snake_case)]
#[inline]
fn GATHER_SPREAD() -> f32 {
    crate::params::get(crate::params::DOGS_GATHER_SPREAD)
}
#[allow(non_snake_case)]
#[inline]
fn GATHER_NEAR() -> f32 {
    crate::params::get(crate::params::DOGS_GATHER_NEAR)
}
const GATHER_MAX: f32 = 6.0;
#[allow(non_snake_case)]
#[inline]
fn JOIN_RANGE() -> f32 {
    crate::params::get(crate::params::DOGS_JOIN_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn STALK() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_STALK_LO),
        crate::params::get(crate::params::DOGS_STALK_HI),
    )
}
/// Pack brain: how often a pack decides, the bonus that keeps its current strategy, siege posts around the
/// player, the decoy's distance, how far a retreat goes, the hunt fan-out.
#[allow(non_snake_case)]
#[inline]
fn DECIDE_EVERY() -> f32 {
    crate::params::get(crate::params::DOGS_DECIDE_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn HYSTERESIS() -> f32 {
    crate::params::get(crate::params::DOGS_HYSTERESIS)
}
#[allow(non_snake_case)]
#[inline]
fn SIEGE_RADIUS() -> f32 {
    crate::params::get(crate::params::DOGS_SIEGE_RADIUS)
}
#[allow(non_snake_case)]
#[inline]
fn DECOY_DIST() -> f32 {
    crate::params::get(crate::params::DOGS_DECOY_DIST)
}
#[allow(non_snake_case)]
#[inline]
fn BEHIND() -> f32 {
    crate::params::get(crate::params::DOGS_BEHIND)
}
#[allow(non_snake_case)]
#[inline]
fn RETREAT_DIST() -> f32 {
    crate::params::get(crate::params::DOGS_RETREAT_DIST)
}
#[allow(non_snake_case)]
#[inline]
fn FAN() -> f32 {
    crate::params::get(crate::params::DOGS_FAN)
}
/// Stalkers: silent beyond `STALKER_QUIET` m, where they sneak at `STALKER_SNEAK` of the chase speed.
#[allow(non_snake_case)]
#[inline]
fn STALKER_QUIET() -> f32 {
    crate::params::get(crate::params::DOGS_STALKER_QUIET)
}
#[allow(non_snake_case)]
#[inline]
fn STALKER_SNEAK() -> f32 {
    crate::params::get(crate::params::DOGS_STALKER_SNEAK)
}
/// Barks while chasing every this many seconds (random).
#[allow(non_snake_case)]
#[inline]
fn BARK_EVERY() -> (f32, f32) {
    (
        crate::params::get(crate::params::DOGS_BARK_EVERY_LO),
        crate::params::get(crate::params::DOGS_BARK_EVERY_HI),
    )
}
/// Dogs see this much farther than strangers notice the player (`Exposure`), and never less than
/// `DOG_MIN_SIGHT` m.
#[allow(non_snake_case)]
#[inline]
fn DOG_SIGHT() -> f32 {
    crate::params::get(crate::params::DOGS_DOG_SIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn DOG_MIN_SIGHT() -> f32 {
    crate::params::get(crate::params::DOGS_DOG_MIN_SIGHT)
}
/// Jumps in a path (through a window, over a ledge or sill, down onto a lower roof): over obstacles below the
/// line `JUMP_CLEAR` m above the dog, `JUMP_DIST` m far, landing up to `JUMP_UP` m higher or `JUMP_DROP` m
/// lower; the leap flies at `JUMP_SPEED` with a `JUMP_ARC` m arc and costs `JUMP_COST` m extra in the search.
#[allow(non_snake_case)]
#[inline]
fn JUMP_CLEAR() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_CLEAR)
}
const JUMP_DIST: [f32; 3] = [1.4, 2.4, 3.4];
#[allow(non_snake_case)]
#[inline]
fn JUMP_UP() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_UP)
}
#[allow(non_snake_case)]
#[inline]
fn JUMP_DROP() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_DROP)
}
#[allow(non_snake_case)]
#[inline]
fn JUMP_SPEED() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn JUMP_ARC() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_ARC)
}
#[allow(non_snake_case)]
#[inline]
fn JUMP_COST() -> f32 {
    crate::params::get(crate::params::DOGS_JUMP_COST)
}
/// A stranger's call about a noise reaches dogs within this distance of it.
#[allow(non_snake_case)]
#[inline]
fn CALL_RANGE() -> f32 {
    crate::params::get(crate::params::DOGS_CALL_RANGE)
}
/// Shared sightings: the exact place while seen and `LIVE` s after, the last-seen place up to `MEMORY` s;
/// the path to the target is searched anew every `GUIDE_REPLAN` s or when it moved `GUIDE_MOVE` m.
#[allow(non_snake_case)]
#[inline]
fn LIVE() -> f32 {
    crate::params::get(crate::params::DOGS_LIVE)
}
#[allow(non_snake_case)]
#[inline]
fn MEMORY() -> f32 {
    crate::params::get(crate::params::DOGS_MEMORY)
}
#[allow(non_snake_case)]
#[inline]
fn GUIDE_REPLAN() -> f32 {
    crate::params::get(crate::params::DOGS_GUIDE_REPLAN)
}
#[allow(non_snake_case)]
#[inline]
fn GUIDE_MOVE() -> f32 {
    crate::params::get(crate::params::DOGS_GUIDE_MOVE)
}
#[allow(non_snake_case)]
#[inline]
fn BITE_RANGE() -> f32 {
    crate::params::get(crate::params::DOGS_BITE_RANGE)
}
#[allow(non_snake_case)]
#[inline]
fn BITE_DAMAGE() -> f32 {
    crate::params::get(crate::params::DOGS_BITE_DAMAGE)
}
#[allow(non_snake_case)]
#[inline]
fn BITE_EVERY() -> f32 {
    crate::params::get(crate::params::DOGS_BITE_EVERY)
}
/// Highest step up and deepest drop a dog takes.
#[allow(non_snake_case)]
#[inline]
fn STEP() -> f32 {
    crate::params::get(crate::params::DOGS_STEP)
}
#[allow(non_snake_case)]
#[inline]
fn DROP() -> f32 {
    crate::params::get(crate::params::DOGS_DROP)
}
/// Eye height of a dog, for its line of sight.
#[allow(non_snake_case)]
#[inline]
fn EYE() -> f32 {
    crate::params::get(crate::params::DOGS_EYE)
}
#[allow(non_snake_case)]
#[inline]
fn SIGHT_EVERY() -> f32 {
    crate::params::get(crate::params::DOGS_SIGHT_EVERY)
}
/// A paw sound every this many meters, walking and running.
#[allow(non_snake_case)]
#[inline]
fn PAW_STRIDE_WALK() -> f32 {
    crate::params::get(crate::params::DOGS_PAW_STRIDE_WALK)
}
#[allow(non_snake_case)]
#[inline]
fn PAW_STRIDE_RUN() -> f32 {
    crate::params::get(crate::params::DOGS_PAW_STRIDE_RUN)
}
/// Pack: wander back toward the center beyond `COHESION`, keep `SPACING` from each other.
#[allow(non_snake_case)]
#[inline]
fn COHESION() -> f32 {
    crate::params::get(crate::params::DOGS_COHESION)
}
#[allow(non_snake_case)]
#[inline]
fn SPACING() -> f32 {
    crate::params::get(crate::params::DOGS_SPACING)
}
/// Trail: a crumb every `CRUMB` meters the player walks on the ground, at most `CRUMBS` kept; a dog picks
/// up the trail at a visible crumb within `PICKUP`.
#[allow(non_snake_case)]
#[inline]
fn CRUMB() -> f32 {
    crate::params::get(crate::params::DOGS_CRUMB)
}
#[allow(non_snake_case)]
#[inline]
fn CRUMBS() -> usize {
    crate::params::get(crate::params::DOGS_CRUMBS)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn PICKUP() -> f32 {
    crate::params::get(crate::params::DOGS_PICKUP)
}
/// Stuck: less than `PROGRESS` m closer to the target in `STUCK_CHECK` s.
#[allow(non_snake_case)]
#[inline]
fn STUCK_CHECK() -> f32 {
    crate::params::get(crate::params::DOGS_STUCK_CHECK)
}
#[allow(non_snake_case)]
#[inline]
fn PROGRESS() -> f32 {
    crate::params::get(crate::params::DOGS_PROGRESS)
}
#[derive(Resource)]
struct DogRng(Rng);

/// Breadcrumbs of the player's path on the ground, oldest first; each has a running id and the time it
/// was left.
#[derive(Resource, Default)]
struct Trail {
    crumbs: VecDeque<(u64, Vec3, f32)>,
    next: u64,
}

impl Trail {
    /// A crumb that still smells to a dog that smells crumbs `scent` seconds old.
    fn get(&self, id: u64, now: f32, scent: f32) -> Option<Vec3> {
        let first = self.crumbs.front()?.0;
        self.crumbs
            .get(id.checked_sub(first)? as usize)
            .filter(|c| now - c.2 < scent)
            .map(|c| c.1)
    }
}

#[derive(Resource)]
struct DogAssets {
    cube: Handle<Mesh>,
    dark: Handle<StandardMaterial>,
}

enum Mode {
    Wander {
        heading: f32,
        turn_in: f32,
    },
    Chase {
        last_seen: Vec3,
        lost: f32,
        bark_in: f32,
    },
}

/// A pack's plan, chosen by `choose`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Strategy {
    Surround,
    Rush,
    Siege,
    Decoy,
    Gather,
    Retreat,
    Hunt,
    RopeWatch,
}

const STRATEGIES: [Strategy; 8] = [
    Strategy::Surround,
    Strategy::Rush,
    Strategy::Siege,
    Strategy::Decoy,
    Strategy::Gather,
    Strategy::Retreat,
    Strategy::Hunt,
    Strategy::RopeWatch,
];

impl Strategy {
    fn name(self) -> &'static str {
        match self {
            Strategy::Surround => "surround",
            Strategy::Rush => "rush",
            Strategy::Siege => "siege",
            Strategy::Decoy => "decoy",
            Strategy::Gather => "gather",
            Strategy::Retreat => "retreat",
            Strategy::Hunt => "hunt",
            Strategy::RopeWatch => "rope watch",
        }
    }
}

/// What a pack decides on: its dogs now and at the start, their mean health share (0..1), smartness and
/// night factor, its spread and its nearest dog to the player, how long it has gathered; whether it knows
/// where the player is; the player indoors (a roof above), on a rope, the player's health share, artifacts.
#[derive(Clone, Copy, Default)]
struct PackView {
    size: u32,
    start: u32,
    health: f32,
    smart: f32,
    night: f32,
    spread: f32,
    nearest: f32,
    gathered: f32,
    knows: bool,
    indoor: bool,
    rope: bool,
    player_health: f32,
    artifacts: u32,
    /// The director's style.
    style: Style,
}

/// The director's push on a strategy: Hunters fight openly, Stalkers creep and surround, Lull backs off.
fn style_bonus(s: Strategy, style: Style) -> f32 {
    match (style, s) {
        (Style::Hunters, Strategy::Rush) => 0.15,
        (Style::Hunters, Strategy::Surround) => 0.05,
        (Style::Stalkers, Strategy::Siege | Strategy::Hunt | Strategy::Decoy) => 0.15,
        (Style::Stalkers, Strategy::Rush) => -0.2,
        (Style::Lull, Strategy::Retreat) => 0.15,
        _ => 0.0,
    }
}

/// How good a strategy looks now (0 = not possible).
fn score(s: Strategy, v: &PackView) -> f32 {
    let base = base_score(s, v);
    if base > 0.0 {
        (base + style_bonus(s, v.style)).max(0.01)
    } else {
        0.0
    }
}

fn base_score(s: Strategy, v: &PackView) -> f32 {
    let fight = v.knows && !v.indoor && !v.rope;
    let lost = 1.0 - v.size as f32 / v.start.max(1) as f32;
    match s {
        Strategy::RopeWatch if v.rope => 1.0,
        Strategy::Siege if v.knows && v.indoor && !v.rope && v.size >= 2 => {
            0.7 + 0.05 * v.size.min(4) as f32
        }
        Strategy::Gather
            if v.size >= 2
                && v.spread > GATHER_SPREAD()
                && v.nearest > GATHER_NEAR()
                && v.gathered < GATHER_MAX =>
        {
            0.6 + 0.3 * ((v.spread - GATHER_SPREAD()) / 10.0).clamp(0.0, 1.0)
        }
        Strategy::Retreat if v.knows && !v.rope => {
            let danger = (v.artifacts as f32 / 5.0).min(1.0);
            0.5 * danger + 0.4 * (1.0 - v.health) + 0.4 * lost - 0.2 * v.night
        }
        Strategy::Rush if fight => {
            0.3 + 0.4 * (1.0 - v.player_health)
                + if v.size >= 4 { 0.15 } else { 0.0 }
                + 0.15 * v.night
        }
        Strategy::Decoy if fight && v.size >= 3 => 0.35 + 0.3 * v.smart,
        Strategy::Surround if fight => 0.5,
        Strategy::Hunt if !v.knows && !v.rope => 0.6,
        _ => 0.0,
    }
}

/// The best strategy for the view; the current one gets `HYSTERESIS` so packs do not flip back and forth.
fn choose(v: &PackView, current: Option<Strategy>) -> Strategy {
    STRATEGIES
        .iter()
        .map(|&s| {
            let bonus = if Some(s) == current {
                HYSTERESIS()
            } else {
                0.0
            };
            (s, score(s, v) + bonus)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Strategy::Surround, |(s, _)| s)
}

#[derive(Component)]
struct PackText;

/// How far from the player the watch counts the hostile creatures by kind.
const INTEL_NEAR: f32 = 60.0;

/// What the dogs are up to, for the watch: per chasing pack its strategy, size and nearest dog's distance to
/// the player; seconds since the player was last seen (shared sighting), if within `MEMORY`.
#[derive(Resource, Default)]
pub(crate) struct DogIntel {
    pub(crate) packs: Vec<(&'static str, u32, f32)>,
    pub(crate) seen_ago: Option<f32>,
    /// The hostile creatures within `INTEL_NEAR` of the player, by the name of their kind.
    pub(crate) near: Vec<(String, u32)>,
    /// How far the pets' patrol ring has turned (radians).
    patrol: f32,
}

/// What the watch orders of the creatures now (`watch::carry_out`); `spawn_dogs` carries the orders out, so
/// creatures are made in one place only.
#[derive(Resource)]
pub(crate) struct Orders {
    /// The orders not carried out yet.
    list: Vec<Order>,
    /// How many more creatures may live (`MOST_LIVING` less the living ones, as `spawn_dogs` counted them
    /// last, less those ordered since).
    room: u32,
}

impl Default for Orders {
    fn default() -> Self {
        Orders {
            list: Vec::new(),
            room: MOST_LIVING as u32,
        }
    }
}

/// One order for the creatures.
enum Order {
    /// This many creatures of the kind of this name appear in front of the player, as one pack.
    Spawn(String, u32),
    /// The living creatures drop dead: all, or those of this kind (pets stay).
    Clear(Option<String>),
}

impl Orders {
    /// Orders creatures of a kind in front of the player; how many of them will come: fewer than asked, or
    /// none, when `MOST_LIVING` creatures live.
    pub(crate) fn spawn(&mut self, kind: &str, count: u32) -> u32 {
        let count = count.min(self.room);
        self.room -= count;
        if count > 0 {
            self.list.push(Order::Spawn(kind.to_string(), count));
        }
        count
    }

    /// Orders the living creatures dead: all, or those of a kind.
    pub(crate) fn clear(&mut self, kind: Option<&str>) {
        self.list.push(Order::Clear(kind.map(str::to_string)));
    }
}

/// The most creatures that live at once when the player calls more (`Orders::spawn`).
pub(crate) const MOST_LIVING: usize = 100;
/// How far in front of the player called creatures appear at least (their own span on top), and how far
/// apart at least; small ones come nearer and closer together (`call_near`), or nobody would see them.
const CALL_DIST: f32 = 6.0;
const CALL_GAP: f32 = 1.6;
/// How long a called creature stands where it appeared before it wanders off, seconds (one that hunts the
/// player does not wait).
const CALL_STAY: f32 = 2.5;
/// The most room a called creature's body asks for on every side of its place, metres (a street is narrow).
const CALL_ROOM: f32 = 4.0;

/// The share of `CALL_DIST` and `CALL_GAP` for creatures of a scale: 1 from normal size on, down to 0.4 for
/// the smallest.
fn call_near(scale: f32) -> f32 {
    scale.max(0.0).sqrt().clamp(0.4, 1.0)
}

/// Where the creatures of one call stand: the place of number `i` of `n` as (metres ahead of the player's
/// feet, metres to the right), for a body's `span` and `reach` at its scale. Rows across the view, the first
/// far enough that the nearest part of the body keeps `CALL_DIST` (a share of it for small ones), bodies a
/// span apart.
fn call_place(i: u32, n: u32, span: f32, scale: f32) -> (f32, f32) {
    let near = call_near(scale);
    let gap = (CALL_GAP * near).max(span * scale * 1.8);
    let across = ((n as f32 * 1.5).sqrt().ceil() as u32).max(1);
    let (row, col) = (i / across, i % across);
    let in_row = across.min(n - row * across);
    (
        CALL_DIST * near + span * scale + row as f32 * gap,
        (col as f32 - (in_row - 1) as f32 / 2.0) * gap,
    )
}

/// What makes a dog different: bite damage factor (and size), speed factor, smartness 0..1, and how much
/// of a night dog it is (0 day, 1 night: bites harder, runs faster, leaps more, sees farther, chases longer).
#[derive(Clone, Copy)]
struct Traits {
    strength: f32,
    speed: f32,
    smart: f32,
    night: f32,
}

impl Traits {
    /// How long without progress before it searches a path.
    fn stuck_check(&self) -> f32 {
        STUCK_CHECK() * (1.8 - self.smart)
    }
    /// Reach and node budget of its path searches.
    fn search(&self) -> (f32, usize) {
        (
            SEARCH_RADIUS() * (0.5 + 0.6 * self.smart),
            (SEARCH_NODES() as f32 * (0.3 + 0.7 * self.smart)) as usize,
        )
    }
    fn guide_replan(&self) -> f32 {
        GUIDE_REPLAN() * (2.0 - self.smart)
    }
    /// Bite damage factor: strength, 0.7 by day to 1.2 at night.
    fn bite(&self) -> f32 {
        self.strength * (0.7 + 0.5 * self.night)
    }
    /// Chance to leap at the face on an approach: 30 % by day, 70 % at night.
    fn leap_chance(&self) -> f32 {
        0.3 + 0.4 * self.night
    }
    /// Sight factor (0.8 by day, 1 at night) and how long it chases without a trace (15 s day, 30 s night).
    fn sight(&self) -> f32 {
        0.8 + 0.2 * self.night
    }
    fn lose(&self) -> f32 {
        LOSE() * (1.0 + self.night)
    }
}

/// What a creature's kind and size make of it (`dress_dogs` reads them live): its factors on top of the
/// settings (speed, bite, sight, smartness), how much farther than a designed dog it reaches to bite (m),
/// how tall it is against one (the height it bites and looks from), how much longer and louder its steps
/// are, the pitch of its voice, whether its steps are heard at all (legs on the ground), its hover height.
#[derive(Clone, Copy)]
struct Form {
    speed: f32,
    bite: f32,
    sight: f32,
    smart: f32,
    reach: f32,
    tall: f32,
    stride: f32,
    loud: f32,
    pitch: f32,
    paws: bool,
    hover: f32,
}

impl Default for Form {
    /// A designed dog of size 1.
    fn default() -> Self {
        Form {
            speed: 1.0,
            bite: 1.0,
            sight: 1.0,
            smart: 1.0,
            reach: 0.0,
            tall: 1.0,
            stride: 1.0,
            loud: 1.0,
            pitch: 1.0,
            paws: true,
            hover: 0.0,
        }
    }
}

/// The scale a creature is drawn and measured in stays in here, whatever its own size, its kind's and the
/// size setting multiply to.
const SCALE: (f32, f32) = (0.03, 40.0);
/// How bright a glowing body shines in its colour.
const GLOW: f32 = 6.0;

/// A creature of a kind (`Tuning::kinds`): a dog as designed.
#[derive(Component)]
pub(crate) struct Dog {
    /// Its kind by name, and the roll that picks another kind when that one is removed (the same for a
    /// whole pack, so it stays one kind).
    kind: String,
    kind_roll: f32,
    /// What its kind and size make of it, and what its body measures at size 1.
    form: Form,
    extent: creatures::Extent,
    pack: u32,
    /// Called by the player (`Orders::spawn`): stays through the quiet time after a spawn and with packs
    /// switched off.
    called: bool,
    /// Seconds a called creature still stands where it appeared before it wanders off.
    stay: f32,
    traits: Traits,
    mode: Mode,
    bite_in: f32,
    sight_in: f32,
    sees: bool,
    /// Gait phase for the legs.
    gait: f32,
    /// Meters since the last paw sound.
    walked: f32,
    /// The trail crumb it heads for, when following the trail.
    crumb: Option<u64>,
    /// Stuck check: time since the last check and the distance to the target then.
    check_t: f32,
    check_dist: f32,
    /// Turn bias around small obstacles (+1 left first, -1 right first), flipped on each search.
    bias: f32,
    /// A searched path (waypoints, next first; `true`: reached by a jump), its age, and a search wanted toward
    /// this target.
    path: VecDeque<Waypoint>,
    path_age: f32,
    search: Option<Vec3>,
    /// Failed searches in a row.
    fails: u32,
    /// Idle watch: where it was when it last moved `IDLE_MOVE` m, and the time since.
    idle_from: Vec3,
    idle_t: f32,
    /// The target its guided path was searched to; the sighting (its time) it has checked and found empty.
    guide_to: Vec3,
    checked: f32,
    /// Places where searches led nowhere, newest last; on a random run away from one.
    dead_ends: VecDeque<Vec3>,
    exploring: bool,
    /// A random run wanted (it stood still).
    unstick: bool,
    /// Place in its pack (index, size) for the side it attacks from; weaving rate and phase.
    slot: (u32, u32),
    weave: (f32, f32),
    /// A leap in the air, the time until the next, and this approach's coin (None: not tossed yet).
    leap: Option<Leap>,
    leap_cd: f32,
    leap_roll: Option<bool>,
    /// Seconds spent gnawing at a rope end.
    chew: f32,
    /// Health at the start (for the pack's health share).
    max_hp: f32,
    /// A pet of the player (follows and defends it); the roll that makes it tame when below the tame share.
    pet: bool,
    tame_roll: f32,
    /// Its natural colour (an index into the species' palette, varied by a factor) and own size.
    fur: (u32, f32),
    size: f32,
    /// The health factor its hit points were scaled by, and the look it is built in (rebuilt on a change).
    health_factor: f32,
    dressed: Option<Look>,
}

/// Marks a pet: the player's bullets pass it.
#[derive(Component)]
pub(crate) struct Pet;

/// What a creature is: hostile, tame (never hunts the player) or the player's pet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Wild,
    Tame,
    Pet,
}

impl Dog {
    /// The name of its kind.
    pub(crate) fn kind(&self) -> &str {
        &self.kind
    }

    fn role(&self, tuning: &Tuning) -> Role {
        if self.pet {
            Role::Pet
        } else if self.tame_roll < tuning.get(Knob::Tame) {
            Role::Tame
        } else {
            Role::Wild
        }
    }
}

/// The look a creature is built in: its kind's body (form and colours), role (eye colour), the scale it is
/// drawn in and the health factor.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Look {
    body: Body,
    role: Role,
    scale: f32,
    health: f32,
}

/// A path waypoint and whether it is reached by a jump.
pub(crate) type Waypoint = (Vec3, bool);

/// A leap from `from` to `to` taking `dur` s, `t` s into it, with an `arc` m high arc: an attack (bites the
/// face, stopped by walls) or a jump along a path (checked by the search, lands exactly at `to`).
struct Leap {
    from: Vec3,
    to: Vec3,
    t: f32,
    dur: f32,
    arc: f32,
    attack: bool,
}

fn setup_dogs(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // The pack strategies, above the radar.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.55, 0.45)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            bottom: Val::Px(192.0),
            ..default()
        },
        PackText,
    ));
    commands.insert_resource(DogAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        dark: materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.05, 0.04),
            perceptual_roughness: 1.0,
            ..default()
        }),
    });
}

/// Ground height under `p` (the top of the highest box below `p + up`), if any within `DROP + up`.
pub(crate) fn ground(level: &Level, p: Vec3, up: f32) -> Option<f32> {
    level
        .raycast(p + Vec3::Y * up, Vec3::NEG_Y, up + DROP())
        .map(|(t, _)| p.y + up - t)
}

/// A crumb every `CRUMB` meters of the player's walk on the ground; cleared on a new spawn.
fn record_trail(time: Res<Time>, player: Single<&Player>, mut trail: ResMut<Trail>) {
    if player.since_spawn < 0.1 {
        trail.crumbs.clear();
    }
    if player.motion() == crate::player::Motion::Air || player.dead {
        return;
    }
    let feet = player.feet();
    let far = trail
        .crumbs
        .back()
        .is_none_or(|c| c.1.distance(feet) >= CRUMB());
    if far {
        let id = trail.next;
        trail.next += 1;
        trail.crumbs.push_back((id, feet, time.elapsed_secs()));
        if trail.crumbs.len() > CRUMBS() {
            trail.crumbs.pop_front();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_dogs(
    mut commands: Commands,
    director: Res<Director>,
    tuning: Res<Tuning>,
    day: Res<DayTime>,
    time: Res<Time>,
    level: Res<Level>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Single<(&Transform, &Player)>,
    dogs: Query<(Entity, &Transform, &Dog, Has<Killed>)>,
    mut rng: ResMut<DogRng>,
    mut orders: ResMut<Orders>,
    mut timer: Local<f32>,
    mut next_pack: Local<u32>,
    mut pet_state: Local<(f32, usize)>,
) {
    let (camera, player) = *camera;
    let eye = camera.translation;
    let new_world = keys.just_pressed(KeyCode::KeyN);
    // Grace after a spawn, or dogs switched off by the player.
    let grace = player.since_spawn < GRACE() || player.dead || tuning.get(Knob::Dogs) <= 0.0;
    // Spawn grace, new world or far away: gone (pets only at death or in a new world; called ones stay
    // through the grace).
    let mut left: Vec<Entity> = Vec::new();
    for (e, tf, dog, _) in &dogs {
        let gone = if dog.pet {
            player.dead || new_world || !level.loaded(tf.translation)
        } else {
            (grace && !(dog.called && !player.dead))
                || new_world
                || tf.translation.distance(eye) > DESPAWN_DIST()
                || !level.loaded(tf.translation)
        };
        if gone {
            commands.entity(e).despawn();
            left.push(e);
        }
    }
    let rng = &mut rng.0;
    // The watch's orders: creatures called in front of the player, the living ones dead.
    let mut living = dogs.iter().filter(|d| !d.3 && !left.contains(&d.0)).count();
    let orders = orders.bypass_change_detection();
    for order in orders.list.drain(..) {
        match order {
            Order::Clear(kind) => {
                for (e, _, dog, dead) in &dogs {
                    let meant = kind.as_ref().is_none_or(|k| *k == dog.kind);
                    if meant && !dog.pet && !dead && !left.contains(&e) {
                        commands.entity(e).insert(Killed::default());
                        left.push(e);
                        living -= 1;
                    }
                }
            }
            Order::Spawn(name, count) => {
                let Some(kind) = tuning.kinds().iter().find(|k| k.name == name) else {
                    continue;
                };
                let n = count.min(MOST_LIVING.saturating_sub(living) as u32);
                living += n as usize;
                let pack = *next_pack;
                *next_pack += 1;
                let kind_roll = rng.unit();
                let night = smooth(0.1, -0.15, sun_height(day.hour));
                // In rows across the view, wide bodies farther away and farther apart.
                let scale = (kind.size * tuning.get(Knob::Size)).clamp(SCALE.0, SCALE.1);
                let extent = kind.body.extent();
                let span = extent.span.max(extent.reach);
                let room = (extent.half * scale).min(CALL_ROOM);
                let ahead = flat_dir(Vec3::ZERO, camera.rotation * Vec3::NEG_Z);
                let side = Vec3::new(-ahead.z, 0.0, ahead.x);
                let feet = player.feet();
                for i in 0..n {
                    let (front, right) = call_place(i, n, span, scale);
                    let want = feet + ahead * front + side * right;
                    let at = called_spot(&level, feet, eye, want, room);
                    // Half turned to the player, so the whole body shows.
                    let to_player = flat_dir(at, feet);
                    let heading = (-to_player.x).atan2(-to_player.z) + 1.0;
                    spawn_dog(
                        &mut commands,
                        rng,
                        NewDog {
                            at,
                            heading,
                            pack,
                            slot: (i, n),
                            night,
                            pet: false,
                            kind: kind.name.clone(),
                            kind_roll,
                            called: true,
                        },
                    );
                }
            }
        }
    }
    orders.room = MOST_LIVING.saturating_sub(living) as u32;
    // Pets: as many as the setting asks; a missing one joins next to the player (a killed one after a while).
    let want = tuning.get(Knob::Pets) as usize;
    let pets: Vec<Entity> = dogs
        .iter()
        .filter(|d| d.2.pet && !d.3)
        .map(|d| d.0)
        .collect();
    let (pet_timer, last_pets) = &mut *pet_state;
    if pets.len() < *last_pets && want >= *last_pets {
        *pet_timer = PET_RESPAWN();
    }
    *pet_timer -= time.delta_secs();
    for e in pets.iter().skip(want) {
        commands.entity(*e).despawn();
    }
    *last_pets = pets.len().min(want);
    if pets.len() < want && *pet_timer <= 0.0 && !player.dead && !new_world {
        *pet_timer = PET_EVERY();
        let at = near(&level, player.feet(), rng);
        let heading = rng.range(0.0, std::f32::consts::TAU);
        spawn_dog(
            &mut commands,
            rng,
            NewDog {
                at,
                heading,
                pack: u32::MAX,
                slot: (pets.len() as u32, want as u32),
                night: 0.0,
                pet: true,
                kind: tuning.pet_kind().name.clone(),
                kind_roll: 0.0,
                called: false,
            },
        );
    }
    *timer -= time.delta_secs();
    if grace || *timer > 0.0 {
        return;
    }
    *timer = if director.style == Style::Lull {
        SPAWN_EVERY() * 2.0
    } else {
        SPAWN_EVERY()
    };
    let mut packs: Vec<u32> = dogs.iter().filter(|d| !d.2.pet).map(|d| d.2.pack).collect();
    packs.sort_unstable();
    packs.dedup();
    let night = smooth(0.1, -0.15, sun_height(day.hour));
    let max_packs = match director.style {
        Style::Hunters => 1,
        Style::Lull => -1,
        _ => 0,
    } + if night > 0.5 {
        MAX_PACKS.1
    } else {
        MAX_PACKS.0
    } as i32;
    let max_packs = ((max_packs.max(1) as f32 * tuning.get(Knob::Dogs)).round() as usize).max(1);
    // Every kind that comes by itself may have a pack out there, so several kinds live at once.
    let kinds = tuning.kinds();
    let coming = kinds.iter().filter(|k| k.share > 0.0).count();
    if packs.len() >= max_packs.max(coming.min(MAX_PACKS.1)) {
        return;
    }
    // The pack's kind: by share, first one that has no pack yet. No kind with a share: nothing comes.
    let living: Vec<&str> = dogs
        .iter()
        .filter(|d| !d.2.pet && !d.3)
        .map(|d| d.2.kind.as_str())
        .collect();
    let Some(kind) = creatures::pick(kinds, &living, rng.unit()) else {
        return;
    };
    let kind = &kinds[kind];
    let kind_roll = rng.unit();
    if let Some((p, along_z)) = street_spot(&level, eye, rng, SPAWN_DIST()) {
        // The pack: dogs a meter or two apart along the street.
        let pack = *next_pack;
        *next_pack += 1;
        let size = if night > 0.5 {
            PACK_NIGHT()
        } else {
            PACK_DAY()
        };
        let n = (size.0 + rng.below(size.1 - size.0 + 1)) as i32
            + match director.style {
                Style::Hunters => 1,
                Style::Lull => -1,
                _ => 0,
            };
        let n = ((n.max(1) as f32
            * tuning.get(Knob::Dogs).sqrt()
            * tuning.get(Knob::PackSize)
            * kind.pack)
            .round() as u32)
            .max(1);
        let heading = rng.range(0.0, std::f32::consts::TAU);
        for i in 0..n {
            let off = (i as f32 - n as f32 / 2.0) * 1.6;
            let mut q = p + if along_z {
                Vec3::Z * off
            } else {
                Vec3::X * off
            };
            if let Some(g) = ground(&level, q, 0.5) {
                q.y = g;
                spawn_dog(
                    &mut commands,
                    rng,
                    NewDog {
                        at: q,
                        heading,
                        pack,
                        slot: (i, n),
                        night,
                        pet: false,
                        kind: kind.name.clone(),
                        kind_roll,
                        called: false,
                    },
                );
            }
        }
    }
}

/// A place on the ground for a creature the player called: at `want` when the player sees it and it is
/// about on the player's level, else nearer along the same line, else at the player's feet. Places with
/// `room` for the body on every side first (not inside a wall next to it), then any.
fn called_spot(level: &Level, feet: Vec3, eye: Vec3, want: Vec3, room: f32) -> Vec3 {
    for room in [room, 0.0] {
        for share in [1.0, 0.75, 0.5, 0.3] {
            let p = feet + (want - feet) * share;
            if let Some(g) = ground(level, p, 1.5)
                && (g - feet.y).abs() < 2.5
            {
                let q = Vec3::new(p.x, g, p.z);
                let mid = q + Vec3::Y * 0.5;
                let free = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
                    .iter()
                    .all(|side| room <= 0.0 || !level.blocked(mid, mid + *side * room));
                if free && !level.blocked(eye, mid) {
                    return q;
                }
            }
        }
    }
    feet
}

/// A place on the middle of a street `dist` from `eye`, loaded, with ground, out of the player's sight (up to
/// 8 tries); and whether the street runs along z.
pub(crate) fn street_spot(
    level: &Level,
    eye: Vec3,
    rng: &mut Rng,
    dist: (f32, f32),
) -> Option<(Vec3, bool)> {
    for _ in 0..8 {
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let d = rng.range(dist.0, dist.1);
        let mut p = eye + Vec3::new(angle.cos(), 0.0, angle.sin()) * d;
        // Onto the middle of the nearest street (streets run along x and z at multiples of PITCH).
        let (sx, sz) = ((p.x / PITCH).round() * PITCH, (p.z / PITCH).round() * PITCH);
        let along_z = (p.x - sx).abs() < (p.z - sz).abs();
        if along_z {
            p.x = sx;
        } else {
            p.z = sz;
        }
        p.y = 0.0;
        if !level.loaded(p) || !level.blocked(eye, p + Vec3::Y * EYE()) {
            continue;
        }
        if let Some(g) = ground(level, p, 0.5) {
            return Some((Vec3::new(p.x, g, p.z), along_z));
        }
    }
    None
}

/// Where and how a new dog starts: place, heading, pack, place in the pack (index, size), night 0..1, a pet,
/// its kind and the roll for another kind when that one is removed (one roll per pack).
struct NewDog {
    at: Vec3,
    heading: f32,
    pack: u32,
    slot: (u32, u32),
    night: f32,
    pet: bool,
    kind: String,
    kind_roll: f32,
    /// Called by the player (`Orders::spawn`).
    called: bool,
}

/// A spot on the ground 2-4 m from `feet` that a dog can reach in a straight line (else `feet`).
fn near(level: &Level, feet: Vec3, rng: &mut Rng) -> Vec3 {
    for _ in 0..12 {
        let a = rng.range(0.0, std::f32::consts::TAU);
        let p = feet + Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(2.0, 4.0);
        if let Some(g) = ground(level, p, 1.0) {
            let q = Vec3::new(p.x, g, p.z);
            if (g - feet.y).abs() < 1.0 && clear_way(level, feet, q) {
                return q;
            }
        }
    }
    feet
}

fn spawn_dog(commands: &mut Commands, rng: &mut Rng, new: NewDog) {
    let NewDog {
        at,
        heading,
        pack,
        slot,
        night,
        pet,
        kind,
        kind_roll,
        called,
    } = new;
    let traits = Traits {
        strength: rng.range(STRENGTH().0, STRENGTH().1),
        speed: rng.range(SPEED.0, SPEED.1) * (0.9 + 0.15 * night),
        // Pets are clever.
        smart: if pet { rng.range(0.7, 1.0) } else { rng.unit() },
        night,
    };
    let hp =
        rng.range(HEALTH().0, HEALTH().1) * (0.6 + 0.4 * traits.strength) * (0.7 + 0.5 * night);
    // Stronger dogs are bigger; the body is built by `dress_dogs`.
    let size = 0.75 + 0.4 * (traits.strength - STRENGTH().0) / (STRENGTH().1 - STRENGTH().0);
    let mut e = commands.spawn((
        Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(heading))
            .with_scale(Vec3::splat(size)),
        Visibility::default(),
        Dog {
            kind,
            kind_roll,
            form: Form::default(),
            extent: creatures::Extent {
                half: 0.32,
                top: DOG_TALL,
                reach: DOG_REACH,
                span: DOG_REACH,
            },
            pack,
            called,
            stay: if called { CALL_STAY } else { 0.0 },
            traits,
            mode: Mode::Wander {
                heading,
                turn_in: 3.0,
            },
            bite_in: 0.0,
            sight_in: 0.0,
            sees: false,
            gait: 0.0,
            walked: 0.0,
            crumb: None,
            check_t: 0.0,
            check_dist: f32::MAX,
            bias: 1.0,
            path: VecDeque::new(),
            path_age: 0.0,
            search: None,
            fails: 0,
            idle_from: at,
            idle_t: 0.0,
            guide_to: at,
            checked: f32::MIN,
            dead_ends: VecDeque::new(),
            exploring: false,
            unstick: false,
            slot,
            weave: (rng.range(1.2, 2.2), rng.range(0.0, std::f32::consts::TAU)),
            leap: None,
            leap_cd: 0.0,
            leap_roll: None,
            chew: 0.0,
            max_hp: hp,
            pet,
            tame_roll: rng.unit(),
            fur: (rng.below(64), rng.range(0.8, 1.2)),
            size,
            health_factor: 1.0,
            dressed: None,
        },
        Shootable {
            kind: Kind::Dog,
            half: 0.4 * size,
            base: 0.0,
            height: 0.9 * size,
            hp,
        },
        Blip(Kind::Dog, false),
    ));
    if pet {
        e.insert(Pet);
    }
}

/// Gives every creature its kind (a pet the pet kind; one whose kind was removed another, by its pack's
/// roll), reads what the kind and its size make of it, and builds its body in its current look (the kind's
/// body and colours, role, size): rebuilt only when that look changed, so a change of one kind rebuilds
/// only the creatures of that kind. Its hit points follow the health factors, the radar shows its role.
fn dress_dogs(
    mut commands: Commands,
    tuning: Res<Tuning>,
    assets: Res<DogAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut dogs: Query<(Entity, &mut Dog, &mut Transform, &mut Shootable, &mut Blip), Without<Killed>>,
) {
    let kinds = tuning.kinds();
    for (e, mut dog, mut tf, mut body, mut blip) in &mut dogs {
        let dog = &mut *dog;
        let kind = if dog.pet {
            tuning.pet_kind()
        } else {
            &kinds[creatures::kind_for(kinds, &dog.kind, dog.kind_roll)]
        };
        if dog.kind != kind.name {
            dog.kind.clone_from(&kind.name);
        }
        let role = dog.role(&tuning);
        let scale = (dog.size * kind.size * tuning.get(Knob::Size)).clamp(SCALE.0, SCALE.1);
        let look = Look {
            body: kind.body,
            role,
            scale,
            health: tuning.get(Knob::DogHealth) * kind.health,
        };
        if dog.dressed != Some(look) {
            dog.dressed = Some(look);
            if dog.health_factor != look.health {
                let r = look.health / dog.health_factor;
                body.hp *= r;
                dog.max_hp *= r;
                dog.health_factor = look.health;
            }
            let (r, g, b) = match look.body.color {
                Some(c) => {
                    let c = c.to_srgba();
                    (c.red, c.green, c.blue)
                }
                None => {
                    let palette = look.body.base.palette();
                    palette[dog.fur.0 as usize % palette.len()]
                }
            };
            let k = dog.fur.1;
            let metal = look.body.metal();
            let coat = |color: Color| StandardMaterial {
                base_color: color,
                perceptual_roughness: if metal { 0.35 } else { 1.0 },
                metallic: if metal { 0.9 } else { 0.0 },
                ..default()
            };
            // A glowing body shines in its colour, seen best in the dark.
            let fur_color = Color::srgb(r * k, g * k, b * k);
            let fur = materials.add(StandardMaterial {
                emissive: fur_color.to_linear() * (look.body.get(BodyField::Glow) * GLOW),
                ..coat(fur_color)
            });
            // Legs, snout and horns: the kind's second colour, else dark.
            let second = match look.body.second {
                Some(c) => materials.add(coat(c)),
                None => assets.dark.clone(),
            };
            // Eyes: green for a pet, amber for a tame one, else the kind's colour (red as designed).
            let eye = match role {
                Role::Pet => Color::srgb(0.2, 1.0, 0.3),
                Role::Tame => Color::srgb(1.0, 0.75, 0.2),
                Role::Wild => look.body.eyes.unwrap_or(Color::srgb(1.0, 0.1, 0.05)),
            };
            let l = eye.to_linear();
            let eyes = materials.add(StandardMaterial {
                base_color: eye,
                emissive: LinearRgba::rgb(l.red * 40.0, l.green * 40.0, l.blue * 40.0),
                unlit: true,
                ..default()
            });
            // The hit box follows the body's real extent and floats with it.
            tf.scale = Vec3::splat(scale);
            dog.extent = look.body.extent();
            let hover = look.body.get(BodyField::Hover);
            (body.half, body.base, body.height) = look.body.hitbox(scale);
            *blip = match role {
                Role::Pet => Blip(Kind::Pet, false),
                Role::Tame => Blip(Kind::Dog, true),
                Role::Wild => Blip(Kind::Dog, false),
            };
            let paints = Paints {
                body: &fur,
                second: &second,
                eyes: &eyes,
            };
            commands.entity(e).despawn_children().with_children(|c| {
                creatures::build(c, &assets.cube, &look.body, hover / scale, &paints);
            });
        }
        // What its kind and size make of it, read live: the kind's factors, and how far it reaches, how
        // tall it stands and how it sounds against a designed dog of size 1.
        let tall = dog.extent.top * scale;
        dog.form = Form {
            speed: kind.speed,
            bite: kind.bite,
            sight: kind.sight,
            smart: kind.smart,
            reach: dog.extent.reach * scale - DOG_REACH,
            tall: (tall / DOG_TALL).clamp(0.1, 60.0),
            stride: scale.clamp(0.3, 12.0),
            loud: scale.clamp(0.15, 3.0),
            pitch: kind.pitch(tall),
            paws: look.body.get(BodyField::Legs) > 0.0 && look.body.get(BodyField::Hover) == 0.0,
            hover: look.body.get(BodyField::Hover),
        };
    }
}

/// Wings flap and tails sway with a creature's gait (a hovering one keeps flapping when it stands).
fn sway_dogs(
    time: Res<Time>,
    dogs: Query<(&Dog, &Children), Without<Killed>>,
    mut wings: Query<(&Wing, &mut Transform), Without<Tail>>,
    mut tails: Query<(&Tail, &mut Transform), Without<Wing>>,
) {
    let now = time.elapsed_secs();
    for (dog, children) in &dogs {
        let Some(look) = dog.dressed else {
            continue;
        };
        if look.body.get(BodyField::Wings) <= 0.0 && look.body.get(BodyField::TailLength) <= 0.0 {
            continue;
        }
        for c in children.iter() {
            if let Ok((wing, mut tf)) = wings.get_mut(c) {
                let idle = if wing.hovers { now * 7.0 } else { 0.0 };
                (tf.translation, tf.rotation) = wing.pose((dog.gait * 0.5 + idle) * wing.flap);
            } else if let Ok((tail, mut tf)) = tails.get_mut(c) {
                (tf.translation, tf.rotation) = tail.pose(dog.gait * 0.35);
            }
        }
    }
}

/// Tries to move `step` meters along `dir`, turning up to 110 degrees around obstacles (first to the side
/// of `bias`); the new position (on the ground) and the direction taken, or None when every way is blocked.
pub(crate) fn step_toward(
    level: &Level,
    pos: Vec3,
    dir: Vec3,
    step: f32,
    bias: f32,
) -> Option<(Vec3, Vec3)> {
    [0.0f32, 35.0, -35.0, 70.0, -70.0, 110.0, -110.0]
        .into_iter()
        .map(|turn| Quat::from_rotation_y((turn * bias).to_radians()) * dir)
        .find_map(|d| try_step(level, pos, d, step).map(|p| (p, d)))
}

/// One step straight along `d`: body height clear ahead (above a step) and ground there not too high or
/// too deep; the new position on the ground.
fn try_step(level: &Level, pos: Vec3, d: Vec3, step: f32) -> Option<Vec3> {
    let look = pos + d * (step + 0.35);
    if level.blocked(
        pos + Vec3::Y * (STEP() + 0.1),
        look + Vec3::Y * (STEP() + 0.1),
    ) {
        return None;
    }
    let next = pos + d * step;
    let g = ground(level, next, STEP() + 0.05)?;
    if g - pos.y > STEP() || pos.y - g > DROP() {
        return None;
    }
    Some(Vec3::new(next.x, g, next.z))
}

/// A straight walk to `target` looks possible: nothing in the way at body height and the first step works.
pub(crate) fn clear_way(level: &Level, pos: Vec3, target: Vec3) -> bool {
    let to = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let h = Vec3::Y * (STEP() + 0.1);
    !level.blocked(pos + h, target + h)
        && (to.length() < 0.5 || try_step(level, pos, to.normalize(), 0.6).is_some())
}

/// The nearest fresh trail crumb within `PICKUP` (the newest among equals): one the dog can see, else the
/// nearest it smells (behind a wall, in a building; it searches a path there).
fn pick_crumb(level: &Level, trail: &Trail, pos: Vec3, now: f32, scent: f32) -> Option<u64> {
    let mut near: Vec<(f32, u64, Vec3)> = trail
        .crumbs
        .iter()
        .filter(|c| now - c.2 < scent)
        .map(|&(id, p, _)| (p.distance(pos), id, p))
        .filter(|c| c.0 < PICKUP())
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    near.iter()
        .take(10)
        .find(|c| !level.blocked(pos + Vec3::Y * EYE(), c.2 + Vec3::Y * EYE()))
        .or(near.first())
        .map(|c| c.1)
}

/// Where dogs wait for a player on a rope, at both ends: the ground under where it was thrown, and the floor
/// or roof it is tied to (or the ground in front of the wall it is tied to).
fn rope_ends(level: &Level, r: &Ride) -> [Vec3; 2] {
    let under = |p: Vec3| {
        level
            .raycast(p, Vec3::NEG_Y, 80.0)
            .map_or(p, |h| p - Vec3::Y * h.0)
    };
    let b = if r.nb.y > 0.5 {
        r.b
    } else {
        under(r.b + Vec3::new(r.nb.x, 0.0, r.nb.z).normalize_or_zero() * 0.6)
    };
    [under(r.a - Vec3::Y * (HANG() - 0.2)), b]
}

/// Flat unit direction from `from` to `to` (or +z when they share x and z).
fn flat_dir(from: Vec3, to: Vec3) -> Vec3 {
    Vec3::new(to.x - from.x, 0.0, to.z - from.z).normalize_or(Vec3::Z)
}

/// A random run from a dead end: a path toward a random place `EXPLORE` m away (up to four directions),
/// taken when it leads at least `EXPLORE_MIN` m away.
fn explore(
    level: &Level,
    from: Vec3,
    rng: &mut Rng,
    (radius, nodes): (f32, usize),
) -> Option<Vec<Waypoint>> {
    for _ in 0..4 {
        let a = rng.range(0.0, std::f32::consts::TAU);
        let to = from
            + Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(EXPLORE().0, EXPLORE().1).min(radius);
        if let Some(path) = find_path(level, from, to, (radius, nodes / 2))
            && path.last().is_some_and(|(e, _)| {
                Vec2::new(e.x - from.x, e.z - from.z).length() >= EXPLORE_MIN()
            })
        {
            return Some(path);
        }
    }
    None
}

/// One move straight along `d` over the given boxes (for path searches), in sub-steps of at most 0.35 m so
/// each climbs at most one stair step: body height clear just ahead, ground not too high or too deep.
fn step_in(boxes: &[Aabb], pos: Vec3, d: Vec3, step: f32) -> Option<Vec3> {
    let n = (step / 0.35).ceil().max(1.0);
    let sub = step / n;
    let h = Vec3::Y * (STEP() + 0.1);
    let up = STEP() + 0.05;
    let mut p = pos;
    for _ in 0..n as usize {
        let next = p + d * sub;
        // The highest ground under the paws (three rays along the body, so a step edge is never missed).
        let g = [-0.15, 0.0, 0.15]
            .iter()
            .filter_map(|&o| {
                let top = next + d * o + Vec3::Y * up;
                boxes
                    .iter()
                    .filter_map(|b| ray_box(top, Vec3::NEG_Y, up + DROP(), b))
                    .map(|h| top.y - h.0)
                    .max_by(f32::total_cmp)
            })
            .max_by(f32::total_cmp)?;
        if g - p.y > STEP() || p.y - g > DROP() {
            return None;
        }
        let at = Vec3::new(next.x, g, next.z);
        if segment_blocked(boxes, p + h, at + d * 0.3 + h) {
            return None;
        }
        p = at;
    }
    Some(p)
}

/// A jump along `d` where walking fails: the line `JUMP_CLEAR` m above the dog is free (over a sill, through a
/// window, over a parapet), and there is ground `JUMP_DIST` m away no more than `JUMP_UP` higher or `JUMP_DROP`
/// lower with room for the dog; the nearest such landing and its distance.
fn jump_in(boxes: &[Aabb], pos: Vec3, d: Vec3) -> Option<(Vec3, f32)> {
    let h = Vec3::Y * JUMP_CLEAR();
    JUMP_DIST.iter().find_map(|&dist| {
        let over = pos + d * dist;
        if segment_blocked(boxes, pos + h, over + h) {
            return None;
        }
        let top = over + h;
        let g = boxes
            .iter()
            .filter_map(|b| ray_box(top, Vec3::NEG_Y, JUMP_CLEAR() + JUMP_DROP(), b))
            .map(|r| top.y - r.0)
            .max_by(f32::total_cmp)?;
        let land = Vec3::new(over.x, g, over.z);
        let room = !segment_blocked(boxes, land + Vec3::Y * 0.1, land + Vec3::Y * (STEP() + 0.3));
        (g - pos.y <= JUMP_UP() && pos.y - g <= JUMP_DROP() && room).then_some((land, dist))
    })
}

/// Grid cell of a walkable place (x, z by `GRID`, height by a quarter meter).
fn cell(p: Vec3) -> (i32, i32, i32) {
    (
        (p.x / GRID()).round() as i32,
        (p.z / GRID()).round() as i32,
        (p.y / 0.25).round() as i32,
    )
}

/// Weighted A* from `from` toward `to` over walkable grid steps (8 directions, steps up to `STEP`, drops up to
/// `DROP`) within `radius` (at most `SEARCH_RADIUS` for the smartest dog) and `nodes` nodes. The waypoints to the target, or to the
/// reachable place nearest it; None when no step at all is possible.
pub(crate) fn find_path(
    level: &Level,
    from: Vec3,
    to: Vec3,
    (radius, nodes): (f32, usize),
) -> Option<Vec<Waypoint>> {
    let reach = Vec3::new(radius, SEARCH_HEIGHT(), radius);
    path_over(
        &level.boxes_in(from - reach, from + reach),
        from,
        to,
        reach,
        nodes,
    )
}

/// `find_path` over the given boxes.
fn path_over(
    boxes: &[Aabb],
    from: Vec3,
    to: Vec3,
    reach: Vec3,
    max_nodes: usize,
) -> Option<Vec<Waypoint>> {
    let h = |p: Vec3| Vec2::new(to.x - p.x, to.z - p.z).length() + 1.5 * (to.y - p.y).abs();
    let goal =
        |p: Vec3| Vec2::new(to.x - p.x, to.z - p.z).length() < 1.0 && (to.y - p.y).abs() < 1.0;
    // Nodes: position, parent, cost so far, reached by a jump.
    let mut nodes: Vec<(Vec3, usize, f32, bool)> = vec![(from, usize::MAX, 0.0, false)];
    let mut best_of: HashMap<(i32, i32, i32), usize> = HashMap::from([(cell(from), 0)]);
    let mut closed: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut open = BinaryHeap::from([Reverse(((h(from) * 100.0) as u32, 0usize))]);
    let (mut best, mut best_h) = (0, h(from));
    let dirs: Vec<(Vec3, f32)> = (0..8)
        .map(|i| {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let len = if i % 2 == 0 {
                GRID()
            } else {
                GRID() * std::f32::consts::SQRT_2
            };
            (Vec3::new(a.cos(), 0.0, a.sin()), len)
        })
        .collect();
    while let Some(Reverse((_, i))) = open.pop() {
        let (p, _, g, _) = nodes[i];
        let k = cell(p);
        if best_of.get(&k) != Some(&i) || !closed.insert(k) {
            continue;
        }
        let hp = h(p);
        if hp < best_h {
            (best, best_h) = (i, hp);
        }
        if goal(p) {
            best = i;
            break;
        }
        if closed.len() > max_nodes {
            break;
        }
        // Only the boxes around this node for its steps.
        let (lo, hi) = (
            p - Vec3::new(4.0, JUMP_DROP() + 0.5, 4.0),
            p + Vec3::new(4.0, JUMP_CLEAR() + 0.5, 4.0),
        );
        let local: Vec<Aabb> = boxes
            .iter()
            .filter(|b| b.max.cmpgt(lo).all() && b.min.cmplt(hi).all())
            .copied()
            .collect();
        for &(d, len) in &dirs {
            // A walk, else a jump (through a window, over a ledge, down onto a lower roof).
            let (n, len, jump) = match step_in(&local, p, d, len) {
                Some(n) => (n, len, false),
                None => match jump_in(&local, p, d) {
                    Some((n, dist)) => (n, dist + JUMP_COST(), true),
                    None => continue,
                },
            };
            if (n - from).abs().cmpgt(reach).any() {
                continue;
            }
            let kn = cell(n);
            if closed.contains(&kn) {
                continue;
            }
            let ng = g + len + 0.5 * (n.y - p.y).abs();
            if best_of.get(&kn).is_some_and(|&j| nodes[j].2 <= ng) {
                continue;
            }
            nodes.push((n, i, ng, jump));
            let j = nodes.len() - 1;
            best_of.insert(kn, j);
            open.push(Reverse((((ng + GREED() * h(n)) * 100.0) as u32, j)));
        }
    }
    if best == 0 {
        return None;
    }
    let mut path = Vec::new();
    let mut i = best;
    while i != 0 {
        path.push((nodes[i].0, nodes[i].3));
        i = nodes[i].1;
    }
    path.reverse();
    Some(path)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run_dogs(
    time: Res<Time>,
    level: Res<Level>,
    exposure: Res<Exposure>,
    trail: Res<Trail>,
    noises: Res<Noises>,
    mut call: ResMut<DogCall>,
    mut player: Single<(&mut Player, &Transform)>,
    mut dogs: Query<
        (Entity, &mut Dog, &mut Transform, &Children, &mut Shootable),
        (Without<Killed>, Without<Player>),
    >,
    mut legs: Query<(&Leg, &mut Transform), (Without<Dog>, Without<Player>)>,
    mut rng: ResMut<DogRng>,
    mut sound: ResMut<SoundQueue>,
    (mut gather_t, mut sighting): (Local<HashMap<u32, f32>>, Local<Option<(Vec3, f32)>>),
    mut brain: Local<HashMap<u32, (Strategy, f32)>>,
    (director, found, mut intel, tuning): (
        Res<Director>,
        Res<Found>,
        ResMut<DogIntel>,
        Res<Tuning>,
    ),
    mut pack_text: Single<&mut Text, With<PackText>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let (player, camera) = &mut *player;
    let eye = camera.translation;
    let feet = player.feet();
    let called = call.0.take();
    let ends = player.rope.map(|r| rope_ends(&level, &r));
    // The end the player is nearer to.
    let near_end = player
        .rope
        .zip(ends)
        .map(|(r, e)| if r.t < 0.5 { e[0] } else { e[1] });
    let indoor = level.raycast(eye, Vec3::Y, 8.0).is_some();
    let silent = director.style == Style::Stalkers;
    let barking = tuning.get(Knob::Barking);
    // Pets and hostile creatures (tame ones are neither), and bites between them this frame.
    let mut pets: Vec<(Entity, Vec3)> = Vec::new();
    // Hostile creatures: place and whether they are hunting; those near the player by kind.
    let mut hostiles: Vec<(Entity, Vec3, bool)> = Vec::new();
    let mut close: Vec<(String, u32)> = Vec::new();
    let mut bites: Vec<(Entity, f32)> = Vec::new();

    // Pass 1: who sees, hears or is called; the pack follows its first alerted dog.
    let mut pack_alert: HashMap<u32, (Vec3, bool)> = HashMap::new();
    let mut pack_pos: HashMap<u32, (Vec3, f32)> = HashMap::new();
    let mut positions: Vec<Vec3> = Vec::new();
    let mut members: Vec<(u32, Vec3, bool)> = Vec::new();
    // A stranger that sees the player counts as a sighting too.
    let mut seen_now = called.is_some_and(|c| c.2);
    // Per pack: (health share sum, smartness sum, night sum, start size, knows), tracker (lowest slot, place).
    let mut stats: HashMap<u32, (f32, f32, f32, u32, bool)> = HashMap::new();
    let mut trackers: HashMap<u32, (u32, Vec3)> = HashMap::new();
    for (e, mut dog, tf, _, body) in &mut dogs {
        let pos = tf.translation;
        positions.push(pos);
        let role = dog.role(&tuning);
        if role == Role::Pet {
            pets.push((e, pos));
            continue;
        }
        if role == Role::Wild {
            hostiles.push((e, pos, matches!(dog.mode, Mode::Chase { .. })));
            if pos.distance(feet) < INTEL_NEAR {
                match close.iter_mut().find(|n| n.0 == dog.kind) {
                    Some(n) => n.1 += 1,
                    None => close.push((dog.kind.clone(), 1)),
                }
            }
        }
        members.push((dog.pack, pos, matches!(dog.mode, Mode::Chase { .. })));
        let st = stats.entry(dog.pack).or_insert((0.0, 0.0, 0.0, 0, false));
        st.0 += (body.hp / dog.max_hp).clamp(0.0, 1.0);
        st.1 += dog.traits.smart;
        st.2 += dog.traits.night;
        st.3 = st.3.max(dog.slot.1);
        st.4 |= dog.sees;
        let tr = trackers.entry(dog.pack).or_insert((dog.slot.0, pos));
        if dog.slot.0 < tr.0 {
            *tr = (dog.slot.0, pos);
        }
        let c = pack_pos.entry(dog.pack).or_insert((Vec3::ZERO, 0.0));
        c.0 += pos;
        c.1 += 1.0;
        // A tame creature does not look for the player.
        if role == Role::Tame {
            dog.sees = false;
            continue;
        }
        dog.sight_in -= dt;
        if dog.sight_in <= 0.0 {
            dog.sight_in = SIGHT_EVERY();
            // A tall or hovering creature looks from higher up.
            let sight = tuning.get(Knob::DogSight) * dog.form.sight;
            let eyes = EYE() * dog.form.tall + dog.form.hover;
            dog.sees = !player.dead
                && pos.distance(eye)
                    < (exposure.0 * DOG_SIGHT() * dog.traits.sight() * sight)
                        .max(DOG_MIN_SIGHT() * sight)
                && !level.blocked(pos + Vec3::Y * eyes, eye);
        }
        let heard = noises
            .0
            .iter()
            .filter(|n| n.0.distance(pos) < n.1)
            .map(|n| n.0)
            .next();
        let called_here = called
            .filter(|&(_, from, seen)| !seen && from.distance(pos) < CALL_RANGE())
            .map(|c| c.0);
        seen_now |= dog.sees;
        let alert = if dog.sees {
            Some((feet, true))
        } else {
            heard.or(called_here).map(|p| (p, false))
        };
        if let Some(a) = alert {
            let e = pack_alert.entry(dog.pack).or_insert(a);
            // A sight beats a sound.
            if a.1 && !e.1 {
                *e = a;
            }
        }
    }

    // Shared sighting: every pack chases while it is fresh.
    if seen_now && !player.dead {
        *sighting = Some((feet, now));
    }
    let sight = sighting.filter(|s| now - s.1 < MEMORY());
    if let Some((place, at)) = sight {
        let target = if now - at < LIVE() { feet } else { place };
        for &pack in pack_pos.keys() {
            pack_alert.entry(pack).or_insert((target, false));
        }
    }

    // Packs: center, size, spread, nearest dog to the player; a spread-out chasing pack gathers first.
    let mut packs: HashMap<u32, (Vec3, u32, f32, f32, bool)> = HashMap::new();
    for &(pack, _, chasing) in &members {
        let (sum, n) = pack_pos[&pack];
        let e = packs
            .entry(pack)
            .or_insert((sum / n, n as u32, 0.0, f32::MAX, false));
        e.4 |= chasing;
    }
    for &(pack, pos, _) in &members {
        let e = packs.get_mut(&pack).expect("pack of a member");
        e.2 = e.2.max(pos.distance(e.0));
        e.3 = e.3.min(pos.distance(feet));
    }
    // Pack brain: each chasing pack scores its strategies every `DECIDE_EVERY` s.
    brain.retain(|k, _| packs.contains_key(k));
    let mut shown: Vec<(u32, Strategy)> = Vec::new();
    let mut intel_packs = Vec::new();
    for (&pack, &(_, size, spread, nearest, chasing)) in &packs {
        let t = gather_t.entry(pack).or_insert(0.0);
        if !chasing {
            *t = 0.0;
            brain.remove(&pack);
            continue;
        }
        let (health, smart, night, start, knows) = stats[&pack];
        let n = size as f32;
        let view = PackView {
            size,
            start: start.max(size),
            health: health / n,
            smart: smart / n,
            night: night / n,
            spread,
            nearest,
            gathered: *t,
            knows: knows || sight.is_some() || ends.is_some(),
            indoor: indoor && ends.is_none(),
            rope: ends.is_some(),
            player_health: player.health / crate::player::MAX_HEALTH,
            artifacts: found.0,
            style: director.style,
        };
        let entry = brain.entry(pack).or_insert((choose(&view, None), 0.0));
        entry.1 += dt;
        if entry.1 >= DECIDE_EVERY() {
            entry.0 = choose(&view, Some(entry.0));
            entry.1 = 0.0;
        }
        if entry.0 == Strategy::Gather {
            *t += dt;
        }
        shown.push((pack, entry.0));
        intel_packs.push((entry.0.name(), size, nearest));
    }
    shown.sort_by_key(|p| p.0);
    intel.packs = intel_packs;
    intel.seen_ago = sight.map(|s| now - s.1);
    intel.near = close;
    pack_text.0 = shown
        .iter()
        .map(|(_, s)| format!("pack: {}", s.name()))
        .collect::<Vec<_>>()
        .join("\n");

    // The pets' patrol ring turns while the player moves.
    let player_speed = player.ground_speed();
    if player_speed > 0.5 {
        intel.patrol = (intel.patrol + dt * PET_PATROL()).rem_euclid(std::f32::consts::TAU);
    }
    let patrol = intel.patrol;
    let player_runs = player.motion() == crate::player::Motion::Run;
    let mut searches = 0;
    for (_, mut dog, mut tf, children, _) in &mut dogs {
        let dog = &mut *dog;
        let pos = tf.translation;
        let mut traits = dog.traits;
        let form = dog.form;
        traits.smart = (traits.smart * tuning.get(Knob::DogSmart) * form.smart).clamp(0.0, 1.0);
        let role = dog.role(&tuning);
        let pet = role == Role::Pet;
        // How close it must be to bite: a designed dog's range and what its body reaches farther (or less).
        let bite_range = (BITE_RANGE() + form.reach).max(0.3);

        // In a leap: along the arc; a bite in the face ends it, so does a wall; it lands on the ground.
        if let Some(leap) = &mut dog.leap {
            leap.t += dt;
            let k = (leap.t / leap.dur).min(1.0);
            let next = leap.from.lerp(leap.to, k) + Vec3::Y * (leap.arc * 4.0 * k * (1.0 - k));
            let wall = leap.attack && level.blocked(pos + Vec3::Y * 0.5, next + Vec3::Y * 0.5);
            let face = next + Vec3::Y * 0.8;
            let hit = leap.attack
                && !player.dead
                && (face.distance(eye) < 1.0 || face.distance(feet + Vec3::Y * 1.0) < 0.9);
            if !wall {
                tf.translation = next;
            }
            if hit {
                player.hurt(
                    BITE_DAMAGE()
                        * traits.bite()
                        * LEAP_DAMAGE()
                        * tuning.get(Knob::DogBite)
                        * form.bite,
                );
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
                dog.bite_in = BITE_EVERY();
            }
            if hit || wall || k >= 1.0 {
                if leap.attack {
                    let p = tf.translation;
                    if let Some(g) = ground(&level, p, 2.0) {
                        tf.translation.y = g;
                    }
                    dog.leap_cd = LEAP_COOLDOWN();
                } else {
                    tf.translation = leap.to;
                }
                dog.leap = None;
            }
            dog.idle_from = tf.translation;
            dog.idle_t = 0.0;
            continue;
        }
        dog.leap_cd -= dt;

        // A pet left far behind comes back next to the player; it is always on the go (chasing mode, its
        // target the player or a hostile creature near the player). A tame creature only wanders.
        if pet && pos.distance(feet) > PET_LEASH() {
            tf.translation = near(&level, feet, &mut rng.0);
            dog.path.clear();
            dog.search = None;
            dog.idle_from = tf.translation;
            continue;
        }
        if pet && matches!(dog.mode, Mode::Wander { .. }) {
            dog.mode = Mode::Chase {
                last_seen: feet,
                lost: 0.0,
                bark_in: rng.0.range(BARK_EVERY().0, BARK_EVERY().1),
            };
        }
        if role == Role::Tame && matches!(dog.mode, Mode::Chase { .. }) {
            dog.mode = Mode::Wander {
                heading: rng.0.range(0.0, std::f32::consts::TAU),
                turn_in: 3.0,
            };
            dog.path.clear();
        }
        // A pet's post on the patrol ring, spread round the player by its place among the pets, on the ground.
        let pet_post = pet
            .then(|| {
                let f = camera.forward();
                let a = f.z.atan2(f.x)
                    + patrol
                    + std::f32::consts::TAU * (dog.slot.0 as f32 + 0.5) / dog.slot.1.max(1) as f32;
                let p = feet + Vec3::new(a.cos(), 0.0, a.sin()) * PET_RING();
                ground(&level, Vec3::new(p.x, feet.y, p.z), 1.5).map(|g| Vec3::new(p.x, g, p.z))
            })
            .flatten();
        // The threat a pet takes on: hunting the player within reach, or anything very close.
        let enemy = if pet {
            hostiles
                .iter()
                .filter(|(_, p, hunting)| {
                    let d = p.distance(feet);
                    (*hunting && d < PET_GUARD()) || d < PET_CLOSE()
                })
                .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                .map(|(e, p, hunting)| (*e, *p, *hunting))
        } else {
            None
        };

        // A lone dog joins the nearest other pack, else it stays alone (and does not attack).
        let mut alone = role == Role::Wild && packs.get(&dog.pack).is_some_and(|p| p.1 == 1);
        if alone
            && let Some((&other, o)) = packs
                .iter()
                .filter(|(k, v)| **k != dog.pack && v.0.distance(pos) < JOIN_RANGE())
                .min_by(|a, b| a.1.0.distance(pos).total_cmp(&b.1.0.distance(pos)))
        {
            dog.pack = other;
            dog.slot = (o.1, o.1 + 1);
            alone = false;
        }
        let center = packs.get(&dog.pack).map_or(pos, |p| p.0);
        let size = packs.get(&dog.pack).map_or(1, |p| p.1);
        let strategy = brain.get(&dog.pack).map(|b| b.0);
        let tracker = trackers.get(&dog.pack).copied();
        let is_tracker = tracker.is_none_or(|t| t.0 == dog.slot.0);
        // Rope: the pack splits between both ends; a dog alone goes to the nearer one.
        let on_rope = ends.filter(|_| !pet).map(|e| {
            if strategy == Some(Strategy::RopeWatch) && size >= 2 {
                e[(dog.slot.0 % 2) as usize]
            } else {
                near_end.unwrap_or(e[0])
            }
        });
        let scent = SCENT();
        let pace = traits.speed
            * tuning.get(Knob::DogSpeed)
            * form.speed
            * if pet { PET_PACE() } else { 1.0 };
        let (wander_speed, chase_speed) = (WANDER_SPEED() * pace, CHASE_SPEED() * pace);

        // Alerts: start or refresh the chase.
        if role == Role::Wild
            && let Some(&(target, _)) = pack_alert.get(&dog.pack)
        {
            let target = if dog.sees { feet } else { target };
            match &mut dog.mode {
                Mode::Chase {
                    last_seen, lost, ..
                } => {
                    *last_seen = target;
                    *lost = 0.0;
                }
                Mode::Wander { .. } => {
                    if !silent && barking > 0.0 {
                        sound.play_pitched(Sfx::Bark, Some(pos), 1.0, form.pitch);
                    }
                    dog.mode = Mode::Chase {
                        last_seen: target,
                        lost: 0.0,
                        bark_in: rng.0.range(BARK_EVERY().0, BARK_EVERY().1),
                    };
                    dog.crumb = None;
                    dog.path.clear();
                    dog.check_t = 0.0;
                    dog.check_dist = f32::MAX;
                }
            }
        }

        // A creature the player just called stands to be looked at.
        dog.stay = (dog.stay - dt).max(0.0);
        let staying = dog.stay > 0.0;
        let (want, speed) = match &mut dog.mode {
            Mode::Wander { .. } if staying => (Vec3::ZERO, 0.0),
            Mode::Wander { heading, turn_in } => {
                *turn_in -= dt;
                if *turn_in <= 0.0 {
                    *turn_in = rng.0.range(2.0, 6.0);
                    *heading += rng.0.range(-1.5, 1.5);
                }
                let mut want = Vec3::new(-heading.sin(), 0.0, -heading.cos());
                // Back toward the pack when straying.
                if let Some((sum, n)) = pack_pos.get(&dog.pack) {
                    let to = *sum / *n - pos;
                    let flat = Vec3::new(to.x, 0.0, to.z);
                    if flat.length() > COHESION() {
                        want = (want + flat.normalize() * 1.5).normalize();
                    }
                }
                (want, wander_speed)
            }
            Mode::Chase {
                last_seen,
                lost,
                bark_in,
            } => {
                *bark_in -= dt;
                if *bark_in <= 0.0 {
                    *bark_in = rng.0.range(BARK_EVERY().0, BARK_EVERY().1) / barking.max(0.05);
                    // Stalkers stay silent until close; a pet barks only in a fight.
                    let quiet = if pet {
                        !enemy
                            .is_some_and(|(_, p, hunting)| hunting && p.distance(feet) < PET_BARK())
                    } else {
                        silent && pos.distance(feet) >= STALKER_QUIET()
                    };
                    if barking > 0.0 && !quiet {
                        sound.play_pitched(Sfx::Bark, Some(pos), 1.0, form.pitch);
                    }
                }
                // Where to run: straight at a visible player; else along the player's trail toward the
                // newest crumb; else to where the player was last seen or heard.
                // Shared sighting: live, or the last-seen place this dog has not checked yet.
                let live = sight.is_some_and(|s| now - s.1 < LIVE());
                let remembered = sight.filter(|s| s.1 != dog.checked).map(|s| s.0);
                let guided = pet || live || remembered.is_some() || on_rope.is_some();
                let target = if let Some((_, foe, _)) = enemy {
                    dog.crumb = None;
                    foe
                } else if pet {
                    dog.crumb = None;
                    pet_post
                        .filter(|p| !level.blocked(feet + Vec3::Y * 0.8, *p + Vec3::Y * 0.8))
                        .unwrap_or(feet)
                } else if let Some(end) = on_rope {
                    dog.crumb = None;
                    end
                } else if dog.sees || live {
                    dog.crumb = None;
                    feet
                } else if let Some(place) = remembered {
                    dog.crumb = None;
                    // There and nothing found: the trail from here on.
                    if place.distance(pos) < 1.5 {
                        dog.checked = sight.map_or(f32::MIN, |s| s.1);
                    }
                    place
                } else {
                    if dog.crumb.and_then(|id| trail.get(id, now, scent)).is_none() {
                        dog.crumb = pick_crumb(&level, &trail, pos, now, scent);
                    }
                    match dog
                        .crumb
                        .and_then(|id| trail.get(id, now, scent).map(|p| (id, p)))
                    {
                        Some((id, p)) => {
                            let flat = Vec2::new(p.x - pos.x, p.z - pos.z).length();
                            if flat < 1.2 && (p.y - pos.y).abs() < 1.5 {
                                dog.crumb = trail.get(id + 1, now, scent).map(|_| id + 1);
                            }
                            dog.crumb
                                .and_then(|id| trail.get(id, now, scent))
                                .unwrap_or(*last_seen)
                        }
                        None => *last_seen,
                    }
                };
                // The scent keeps the chase going.
                if !dog.sees && dog.crumb.is_none() && !guided {
                    *lost += dt;
                }
                // The pack's strategy may give this dog a post instead (`true`: wait there, circling).
                let ground_at = |p: Vec3| {
                    let top = Vec3::new(p.x, feet.y + 0.5, p.z);
                    level
                        .raycast(top, Vec3::NEG_Y, 80.0)
                        .map_or(Vec3::new(p.x, feet.y, p.z), |h| top - Vec3::Y * h.0)
                };
                let post: Option<(Vec3, bool)> = match strategy {
                    Some(Strategy::Siege) if !is_tracker => {
                        let k = dog.slot.0 as f32;
                        let a =
                            k * std::f32::consts::TAU / (size.max(2) - 1) as f32 + dog.pack as f32;
                        Some((
                            ground_at(feet + Vec3::new(a.cos(), 0.0, a.sin()) * SIEGE_RADIUS()),
                            true,
                        ))
                    }
                    Some(Strategy::Decoy) if is_tracker => {
                        Some((ground_at(feet + flat_dir(feet, pos) * DECOY_DIST()), true))
                    }
                    Some(Strategy::Decoy) => {
                        let decoy = tracker.map_or(pos, |t| t.1);
                        let behind = ground_at(feet + flat_dir(decoy, feet) * BEHIND());
                        (Vec2::new(behind.x - pos.x, behind.z - pos.z).length() > 2.5)
                            .then_some((behind, false))
                    }
                    Some(Strategy::Retreat) => Some((
                        ground_at(feet + flat_dir(feet, center) * RETREAT_DIST()),
                        true,
                    )),
                    Some(Strategy::Hunt) if !is_tracker => {
                        let a = dog.slot.0 as f32 * 2.1 + dog.pack as f32;
                        Some((target + Vec3::new(a.cos(), 0.0, a.sin()) * FAN(), true))
                    }
                    Some(Strategy::Gather) => Some((center, true)),
                    _ => None,
                };
                let target = post.map_or(target, |p| p.0);
                let hold = post.is_some_and(|p| p.1);
                if hold && strategy == Some(Strategy::Decoy) && *bark_in > 1.2 {
                    *bark_in = 1.2;
                }
                let to = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
                let d = to.length();
                let level_diff = (target.y - pos.y).abs();
                let direct = target.distance(feet) < 0.5;
                if d > 6.0 {
                    dog.leap_roll = None;
                }
                'decide: {
                    // A pet bites the hostile creature it reached, or sits by the player.
                    if pet {
                        if let Some((foe, _, _)) = enemy {
                            if d < bite_range && level_diff < 1.2 {
                                if dog.bite_in <= 0.0 {
                                    dog.bite_in = BITE_EVERY();
                                    bites.push((
                                        foe,
                                        BITE_DAMAGE() * traits.strength * PET_BITE() * form.bite,
                                    ));
                                    sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
                                }
                                break 'decide (Vec3::ZERO, 0.0);
                            }
                        } else if d < if target == feet { PET_NEAR() } else { 1.2 }
                            && level_diff < 1.5
                        {
                            break 'decide (Vec3::ZERO, 0.0);
                        }
                    }
                    // At a rope end it can reach: gnaws it through, the player falls.
                    if on_rope.is_some() && d < 1.2 && level_diff < 1.2 {
                        dog.chew += dt;
                        if dog.chew > ROPE_CHEW() && player.rope.is_some() {
                            player.rope = None;
                            sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
                        }
                        break 'decide (Vec3::ZERO, 0.0);
                    }
                    dog.chew = 0.0;
                    // Alone: stalks around the player at a distance, never closer.
                    if alone && on_rope.is_none() && direct && level_diff < 1.2 {
                        let dir = to.normalize_or_zero();
                        let around = Vec3::new(-dir.z, 0.0, dir.x);
                        let want = if d < STALK().0 {
                            (around - dir).normalize_or_zero()
                        } else if d > STALK().1 {
                            (dir + around * 0.3).normalize_or_zero()
                        } else {
                            around
                        };
                        break 'decide (want, wander_speed * 2.0);
                    }
                    // At its post: waits there, circling slowly (never standing).
                    if hold && d < 2.0 && level_diff < 1.5 {
                        let a = now * 1.5 + dog.slot.0 as f32;
                        break 'decide (Vec3::new(a.cos(), 0.0, a.sin()), wander_speed * 0.6);
                    }
                    // Close to the player on open ground: half of the approaches end in a leap at the face.
                    if direct
                        && !pet
                        && on_rope.is_none()
                        && level_diff < 1.0
                        && (LEAP_RANGE().0..LEAP_RANGE().1).contains(&d)
                        && dog.leap_cd <= 0.0
                        && clear_way(&level, pos, feet)
                    {
                        let chance = (traits.leap_chance()
                            + if director.style == Style::Hunters {
                                0.15
                            } else {
                                0.0
                            }
                            + if strategy == Some(Strategy::Rush) {
                                0.3
                            } else {
                                0.0
                            })
                            * tuning.get(Knob::DogLeap);
                        let roll = *dog.leap_roll.get_or_insert_with(|| rng.0.chance(chance));
                        if roll {
                            dog.leap_roll = Some(false);
                            let flat = to.normalize();
                            let end = Vec3::new(feet.x, pos.y, feet.z) + flat * 0.8;
                            dog.leap = Some(Leap {
                                from: pos,
                                to: end,
                                t: 0.0,
                                dur: pos.distance(end) / LEAP_SPEED(),
                                arc: LEAP_HEIGHT(),
                                attack: true,
                            });
                            sound.play_pitched(Sfx::Bark, Some(pos), 1.0, form.pitch);
                            break 'decide (Vec3::ZERO, 0.0);
                        }
                    }

                    // Guided (or the player on a rope): a fresh path to the exact target, unless it can run
                    // straight there, is already there, or is on a random run from a dead end.
                    if guided
                        && dog.search.is_none()
                        && !dog.exploring
                        && !(d < 2.0 && level_diff < 1.2)
                    {
                        let due = dog.path.is_empty()
                            || dog.path_age > traits.guide_replan()
                            || target.distance(dog.guide_to) > GUIDE_MOVE();
                        let straight = level_diff < 1.0 && clear_way(&level, pos, target);
                        if due && !straight {
                            dog.search = Some(target);
                            dog.guide_to = target;
                        }
                    }

                    // On a path: drop the waypoints reached; leave it when it is old or the way is clear.
                    if !dog.path.is_empty() {
                        dog.path_age += dt;
                        while dog.path.front().is_some_and(|(w, _)| {
                            Vec2::new(w.x - pos.x, w.z - pos.z).length() < 0.45
                                && (w.y - pos.y).abs() < 0.8
                        }) {
                            dog.path.pop_front();
                        }
                        // A jump next: leap to it from here.
                        if let Some(&(w, true)) = dog.path.front() {
                            dog.path_age = 0.0;
                            dog.leap = Some(Leap {
                                from: pos,
                                to: w,
                                t: 0.0,
                                dur: (pos.distance(w) / JUMP_SPEED()).max(0.3),
                                arc: JUMP_ARC(),
                                attack: false,
                            });
                            dog.path.pop_front();
                            break 'decide (Vec3::ZERO, 0.0);
                        }
                        let clear = dog.path_age > 1.0
                            && level_diff < 1.0
                            && clear_way(&level, pos, target);
                        if dog.path_age > PATH_MAX() || clear {
                            dog.path.clear();
                            dog.check_t = 0.0;
                            dog.check_dist = f32::MAX;
                        }
                    }
                    if let Some((w, _)) = dog.path.front() {
                        let to = Vec3::new(w.x - pos.x, 0.0, w.z - pos.z);
                        (to.normalize_or_zero(), chase_speed)
                    } else if dog.exploring {
                        // At the end of a random run: search the way to the target again from here.
                        dog.exploring = false;
                        dog.search = Some(target);
                        (Vec3::ZERO, 0.0)
                    } else {
                        // Stuck check: not getting closer.
                        dog.check_t += dt;
                        let stuck = dog.check_t > traits.stuck_check() && {
                            let s = d > bite_range * 2.0 && dog.check_dist - d < PROGRESS();
                            dog.check_t = 0.0;
                            dog.check_dist = d;
                            s
                        };
                        // Above or below: the way there must be searched.
                        let other_level = d < 2.0 && level_diff >= 1.2;
                        if stuck || other_level {
                            dog.search = Some(target);
                        }
                        if *lost > traits.lose() * tuning.get(Knob::DogChase) {
                            let heading = rng.0.range(0.0, std::f32::consts::TAU);
                            dog.mode = Mode::Wander {
                                heading,
                                turn_in: 3.0,
                            };
                            (Vec3::ZERO, 0.0)
                        } else if d < 0.8 && level_diff < 1.2 {
                            if !pet && !dog.sees && dog.crumb.is_none() && on_rope.is_none() {
                                // End of a cold trail: sniff around.
                                let heading = rng.0.range(0.0, std::f32::consts::TAU);
                                dog.mode = Mode::Wander {
                                    heading,
                                    turn_in: 2.0,
                                };
                            }
                            (Vec3::ZERO, 0.0)
                        } else if d < 0.8 {
                            // Right above or below: circle while the way is searched.
                            let a = now * 2.0 + dog.pack as f32;
                            (Vec3::new(a.cos(), 0.0, a.sin()), wander_speed)
                        } else {
                            // Running in: from its own side of the pack (surround), weaving.
                            let mut dir = to.normalize();
                            if direct && strategy != Some(Strategy::Rush) {
                                let k = ((d - FLANK_NEAR()) / (FLANK_FAR() - FLANK_NEAR()))
                                    .clamp(0.0, 1.0);
                                let (i, n) = dog.slot;
                                let side = ((i as f32 - (n as f32 - 1.0) / 2.0) * FLANK())
                                    .clamp(-FLANK_MAX(), FLANK_MAX());
                                dir = Quat::from_rotation_y(side.to_radians() * k) * dir;
                                if d > WEAVE_NEAR() {
                                    let perp = Vec3::new(-dir.z, 0.0, dir.x);
                                    let w = WEAVE() * traits.smart.max(0.3);
                                    dir = (dir
                                        + perp * w * (now * dog.weave.0 + dog.weave.1).sin())
                                    .normalize();
                                }
                            }
                            // Stalkers sneak in from afar.
                            let sneak = silent && direct && d > STALKER_QUIET();
                            (
                                dir,
                                if sneak {
                                    chase_speed * STALKER_SNEAK()
                                } else {
                                    chase_speed
                                },
                            )
                        }
                    }
                }
            }
        };

        // A patrolling pet keeps the player's pace (catching up when behind its post).
        let speed = match (pet, enemy, pet_post) {
            (true, None, Some(post)) if speed > 0.0 => {
                let behind = Vec2::new(post.x - pos.x, post.z - pos.z).length();
                (player_speed * 1.2 + behind * 0.8).clamp(1.5, speed)
            }
            _ => speed,
        };

        // Stood still: a random run (chasing) or a new heading (wandering).
        let mut relocate = false;
        if dog.unstick && searches < SEARCHES_PER_FRAME() {
            dog.unstick = false;
            match &mut dog.mode {
                Mode::Wander { heading, .. } => *heading += rng.0.range(1.5, 4.7),
                Mode::Chase { .. } => {
                    searches += 1;
                    dog.search = None;
                    dog.dead_ends.push_back(pos);
                    if dog.dead_ends.len() > DEAD_ENDS() {
                        dog.dead_ends.pop_front();
                    }
                    if let Some(path) = explore(&level, pos, &mut rng.0, traits.search()) {
                        dog.path = path.into();
                        dog.path_age = 0.0;
                        dog.exploring = true;
                    }
                }
            }
        }
        // A wanted search, within the frame's budget; two failures in a row put the dog elsewhere.
        if let Some(target) = dog.search
            && searches < SEARCHES_PER_FRAME()
            && matches!(dog.mode, Mode::Chase { .. })
        {
            searches += 1;
            dog.search = None;
            dog.bias = -dog.bias;
            // Remaining way (vertical counts more); a path is taken when it reaches the target or gets
            // clearly closer without ending at a known dead end.
            let left = |p: Vec3| {
                Vec2::new(target.x - p.x, target.z - p.z).length() + 1.5 * (target.y - p.y).abs()
            };
            let useful = find_path(&level, pos, target, traits.search()).filter(|path| {
                let end = path.last().map_or(pos, |w| w.0);
                left(end) < 2.5
                    || (left(pos) - left(end) > DEAD_END_GAIN()
                        && !dog.dead_ends.iter().any(|d| d.distance(end) < 3.0))
            });
            match useful {
                Some(path) => {
                    if path.last().is_some_and(|&(e, _)| left(e) < 2.5) {
                        dog.dead_ends.clear();
                    }
                    dog.path = path.into();
                    dog.path_age = 0.0;
                    dog.fails = 0;
                    dog.exploring = false;
                }
                None => {
                    // A dead end: remember it and run to a random place, then search again.
                    dog.dead_ends.push_back(pos);
                    if dog.dead_ends.len() > DEAD_ENDS() {
                        dog.dead_ends.pop_front();
                    }
                    match explore(&level, pos, &mut rng.0, traits.search()) {
                        Some(path) => {
                            dog.path = path.into();
                            dog.path_age = 0.0;
                            dog.fails = 0;
                            dog.exploring = true;
                        }
                        None => {
                            dog.fails += 1;
                            relocate = dog.fails >= FAILS();
                        }
                    }
                }
            }
            dog.check_t = 0.0;
            dog.check_dist = f32::MAX;
        }

        // Keep a little apart from the others.
        let mut want = want;
        if want != Vec3::ZERO {
            for p in &positions {
                let d = Vec3::new(pos.x - p.x, 0.0, pos.z - p.z);
                let l = d.length();
                if l > 0.01 && l < SPACING() {
                    want = (want + d / l * (SPACING() - l)).normalize_or_zero();
                }
            }
        }

        // Bite when next to the player.
        dog.bite_in -= dt;
        let flat = Vec2::new(feet.x - pos.x, feet.z - pos.z).length();
        // A player on a rope is bitten by a jump. A tall creature bites higher up, a small one not far up.
        let up = if player.rope.is_some() {
            JUMP_BITE()
        } else {
            1.2
        } * form.tall.max(0.25);
        let down = 1.2 * form.tall.max(1.0);
        let rise = feet.y - pos.y;
        // A hostile creature bites the player, else a pet next to it.
        if role == Role::Wild && !alone && dog.bite_in <= 0.0 {
            let bite = BITE_DAMAGE() * traits.bite() * tuning.get(Knob::DogBite) * form.bite;
            if !player.dead && flat < bite_range && rise < up && rise > -down {
                dog.bite_in = BITE_EVERY();
                player.hurt(bite);
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
            } else if let Some(&(foe, _)) = pets.iter().find(|(_, p)| {
                Vec2::new(p.x - pos.x, p.z - pos.z).length() < bite_range
                    && (p.y - pos.y).abs() < down
            }) {
                dog.bite_in = BITE_EVERY();
                bites.push((foe, bite));
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
            }
        }
        let mut moving = false;
        if speed > 0.0 && want != Vec3::ZERO && flat > bite_range * 0.8 {
            match step_toward(&level, pos, want, speed * dt, dog.bias) {
                Some((next, d)) => {
                    tf.translation = next;
                    tf.rotation = Quat::from_rotation_y((-d.x).atan2(-d.z));
                    moving = true;
                    if let Mode::Wander { heading, .. } = &mut dog.mode {
                        *heading = (-d.x).atan2(-d.z);
                    }
                }
                None => match &mut dog.mode {
                    Mode::Wander { heading, .. } => *heading += std::f32::consts::PI * 0.75,
                    Mode::Chase { last_seen, .. } => {
                        // Blocked, even on a path: search (again) from here.
                        let target = dog.path.back().map_or(*last_seen, |w| w.0);
                        dog.path.clear();
                        if dog.search.is_none() {
                            dog.search = Some(target);
                        }
                    }
                },
            }
        }
        // Never stopping: wanting to move but staying in place for a second sends it on a random run;
        // still there after a few seconds, it is put elsewhere.
        if speed > 0.0 && want != Vec3::ZERO {
            if tf.translation.distance(dog.idle_from) > IDLE_MOVE() {
                dog.idle_from = tf.translation;
                dog.idle_t = 0.0;
            } else {
                let before = dog.idle_t;
                dog.idle_t += dt;
                if before <= IDLE_MAX() && dog.idle_t > IDLE_MAX() {
                    dog.unstick = true;
                }
            }
        } else {
            dog.idle_from = tf.translation;
            dog.idle_t = 0.0;
        }
        let stuck_for_good = relocate || dog.idle_t > IDLE_RELOCATE();
        let elsewhere = if !stuck_for_good {
            None
        } else if pet {
            Some(near(&level, feet, &mut rng.0))
        } else {
            street_spot(&level, eye, &mut rng.0, RELOCATE_DIST()).map(|s| s.0)
        };
        if let Some(p) = elsewhere {
            tf.translation = p;
            dog.idle_from = p;
            dog.idle_t = 0.0;
            dog.fails = 0;
            dog.path.clear();
            dog.search = None;
            dog.crumb = None;
            dog.check_t = 0.0;
            dog.check_dist = f32::MAX;
            moving = false;
        }
        if pet && !moving && enemy.is_none() {
            // A pet at its post looks around for threats, mostly outward.
            let out = flat_dir(feet, pos);
            let yaw = (-out.x).atan2(-out.z) + (now * 0.6 + dog.slot.0 as f32 * 1.7).sin() * 1.4;
            tf.rotation = Quat::from_rotation_y(yaw);
        } else if !moving && flat < 3.0 {
            // Face the player when close.
            let to = feet - pos;
            tf.rotation = Quat::from_rotation_y((-to.x).atan2(-to.z));
        }
        // Legs swing in a trot, faster when running; a paw pat every stride (longer when running).
        if moving {
            dog.gait += dt * speed * 4.0;
            dog.walked += speed * dt;
            let (stride, volume) = if speed > wander_speed {
                (PAW_STRIDE_RUN(), 0.5)
            } else {
                (PAW_STRIDE_WALK(), 0.25)
            };
            // A big creature takes long, loud, deep steps; one without legs on the ground none.
            let (stride, volume) = (stride * form.stride, volume * form.loud);
            if dog.walked >= stride {
                dog.walked -= stride;
                // Stalkers pad softly; a patrolling pet is silent unless the player runs.
                let soft = if pet && enemy.is_none() {
                    if player_runs { 0.3 } else { 0.0 }
                } else if silent {
                    0.3
                } else {
                    1.0
                };
                if form.paws {
                    sound.play_pitched(Sfx::Paw, Some(tf.translation), volume * soft, form.pitch);
                }
            }
        }
        for c in children.iter() {
            if let Ok((leg, mut ltf)) = legs.get_mut(c) {
                let swing = if moving {
                    (dog.gait + leg.phase).sin() * 0.6
                } else {
                    0.0
                };
                ltf.rotation = leg.base * Quat::from_rotation_x(swing);
            }
        }
    }
    // Bites between pets and hostile creatures: hit points off, a yelp, killed at 0.
    for (foe, damage) in bites {
        if let Ok((_, _, tf, _, mut body)) = dogs.get_mut(foe) {
            body.hp -= damage;
            sound.play(Sfx::Yelp, Some(tf.translation), 0.6);
            if body.hp <= 0.0 {
                commands.entity(foe).insert(Killed::default());
            }
        }
    }
}

/// Falls on its side, lies, sinks, removed.
fn dog_death(
    time: Res<Time>,
    mut commands: Commands,
    mut dead: Query<(Entity, &mut Killed, &mut Transform), With<Dog>>,
) {
    for (e, mut k, mut tf) in &mut dead {
        if k.from.is_none() {
            k.from = Some(tf.rotation);
        }
        k.t += time.delta_secs();
        if k.t > 4.0 {
            commands.entity(e).despawn();
            continue;
        }
        let fall = (k.t / 0.4).min(1.0);
        tf.rotation = k.from.unwrap_or(tf.rotation)
            * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 * fall);
        if k.t > 2.0 {
            tf.translation.y -= 0.2 * time.delta_secs();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Crumbs are found by id after old ones are dropped from the front.
    #[test]
    fn trail_lookup_by_id() {
        let mut t = Trail::default();
        for i in 0..5u64 {
            t.crumbs
                .push_back((i + 10, Vec3::X * i as f32, i as f32 * 10.0));
        }
        t.crumbs.pop_front();
        assert_eq!(t.get(10, 0.0, SCENT()), None);
        assert_eq!(t.get(11, 0.0, SCENT()), Some(Vec3::X));
        assert_eq!(t.get(14, 0.0, SCENT()), Some(Vec3::X * 4.0));
        assert_eq!(t.get(15, 0.0, SCENT()), None);
        // Scent gone: crumb 11 was left at 10 s.
        assert_eq!(t.get(11, 10.0 + SCENT(), SCENT()), None);
        assert_eq!(t.get(14, 10.0 + SCENT(), SCENT()), Some(Vec3::X * 4.0));
    }

    /// The path ends at the target, and each waypoint is one walkable step from the one before.
    fn assert_walkable(boxes: &[Aabb], from: Vec3, to: Vec3) {
        let reach = Vec3::new(SEARCH_RADIUS(), SEARCH_HEIGHT(), SEARCH_RADIUS());
        let path = path_over(boxes, from, to, reach, SEARCH_NODES()).expect("a path");
        let end = path.last().unwrap().0;
        assert!(
            Vec2::new(end.x - to.x, end.z - to.z).length() < 1.0 && (end.y - to.y).abs() < 1.0,
            "path ends at {end:?}, target {to:?}"
        );
        let mut p = from;
        for &(w, jump) in &path {
            let d = w - p;
            let flat = Vec3::new(d.x, 0.0, d.z);
            let n = if jump {
                jump_in(boxes, p, flat.normalize()).expect("a jump").0
            } else {
                step_in(boxes, p, flat.normalize(), flat.length()).expect("walkable step")
            };
            assert!((n - w).length() < 0.05, "step to {w:?} lands at {n:?}");
            p = w;
        }
    }

    /// From the roof of a 2-story building over the parapet down onto a lower platform beside it that no walk
    /// reaches (like the roof of a corridor between buildings): the path has a jump.
    #[test]
    fn path_jumps_down_to_a_lower_roof() {
        let mut boxes = crate::level::test_building(2);
        let roof = 2.0 * crate::level::FH;
        boxes.push(Aabb {
            min: Vec3::new(19.0, roof - 3.2, 3.0),
            max: Vec3::new(24.0, roof - 3.0, 9.0),
        });
        let target = Vec3::new(21.5, roof - 3.0, 6.0);
        let reach = Vec3::new(SEARCH_RADIUS(), SEARCH_HEIGHT(), SEARCH_RADIUS());
        let path = path_over(
            &boxes,
            Vec3::new(15.0, roof, 6.0),
            target,
            reach,
            SEARCH_NODES(),
        )
        .unwrap();
        assert!(path.iter().any(|w| w.1), "no jump in {path:?}");
        assert_walkable(&boxes, Vec3::new(15.0, roof, 6.0), target);
    }

    /// From the street in front of a 3-story building, in through its door, up the stairwell to the roof.
    #[test]
    fn path_up_to_a_roof() {
        let boxes = crate::level::test_building(3);
        let roof = 3.0 * crate::level::FH;
        assert_walkable(
            &boxes,
            Vec3::new(-6.0, 0.0, 8.0),
            Vec3::new(12.0, roof, 10.0),
        );
    }

    /// A pack of four healthy dogs that knows where the player is, close by, outdoors.
    fn view() -> PackView {
        PackView {
            size: 4,
            start: 4,
            health: 1.0,
            smart: 0.5,
            night: 0.0,
            spread: 3.0,
            nearest: 15.0,
            gathered: 0.0,
            knows: true,
            indoor: false,
            rope: false,
            player_health: 1.0,
            artifacts: 0,
            style: Style::Balanced,
        }
    }

    /// Each situation leads to its strategy, and the current one holds against a small difference.
    #[test]
    fn pack_strategies_fit_the_situation() {
        let v = view();
        assert!(matches!(
            choose(&v, None),
            Strategy::Surround | Strategy::Decoy
        ));
        assert_eq!(
            choose(&PackView { rope: true, ..v }, None),
            Strategy::RopeWatch
        );
        assert_eq!(
            choose(&PackView { indoor: true, ..v }, None),
            Strategy::Siege
        );
        assert_eq!(
            choose(&PackView { knows: false, ..v }, None),
            Strategy::Hunt
        );
        assert_eq!(
            choose(
                &PackView {
                    spread: 15.0,
                    nearest: 30.0,
                    ..v
                },
                None
            ),
            Strategy::Gather
        );
        // Gathered long enough: it attacks.
        assert_ne!(
            choose(
                &PackView {
                    spread: 15.0,
                    nearest: 30.0,
                    gathered: GATHER_MAX,
                    ..v
                },
                None
            ),
            Strategy::Gather
        );
        assert_eq!(
            choose(
                &PackView {
                    player_health: 0.2,
                    night: 1.0,
                    ..v
                },
                None
            ),
            Strategy::Rush
        );
        let beaten = PackView {
            size: 1,
            start: 4,
            health: 0.3,
            artifacts: 5,
            ..v
        };
        assert_eq!(choose(&beaten, None), Strategy::Retreat);
        // The director's style tips the choice: stalkers creep (decoy), hunters rush.
        assert_eq!(
            choose(
                &PackView {
                    style: Style::Stalkers,
                    ..v
                },
                None
            ),
            Strategy::Decoy
        );
        assert_eq!(
            choose(
                &PackView {
                    style: Style::Hunters,
                    player_health: 0.7,
                    ..v
                },
                None
            ),
            Strategy::Rush
        );
        // Rush and surround about even: the current strategy stays.
        let even = PackView {
            player_health: 0.8,
            smart: 0.0,
            ..v
        };
        assert_eq!(choose(&even, Some(Strategy::Surround)), Strategy::Surround);
        assert_eq!(choose(&even, Some(Strategy::Rush)), Strategy::Rush);
    }

    /// In random pits (all sizes, depths, stair layouts and floor features) a dog finds its way from the
    /// street to every artifact (to the floor or the platform under it).
    #[test]
    fn paths_to_artifacts_in_random_pits() {
        for seed in 0..60u64 {
            let (boxes, start, artifacts) = crate::level::test_random_pit(seed * 7 + 1);
            assert!(!artifacts.is_empty());
            for a in artifacts {
                let t = a - Vec3::Y * 1.1;
                assert_walkable(&boxes, start, t);
            }
        }
    }

    /// From the street down the stairs to the floor of a 20 m pit.
    #[test]
    fn path_down_into_a_pit() {
        let (boxes, (x0, z0, x1, z1)) = crate::level::test_pit(20.0);
        let floor = Vec3::new((x0 + x1) / 2.0, -20.0, (z0 + z1) / 2.0);
        assert_walkable(&boxes, Vec3::new(x0 + 2.0, 0.0, z0 - 2.0), floor);
    }

    /// An order says how many creatures come: all asked for while there is room, then the rest, then none.
    #[test]
    fn orders_keep_to_the_room() {
        let mut orders = Orders::default();
        assert_eq!(orders.spawn("dog", 30), 30);
        orders.room = 7;
        assert_eq!(orders.spawn("dog", 30), 7);
        assert_eq!(orders.spawn("dog", 30), 0);
        assert_eq!(orders.list.len(), 2);
    }

    /// Called creatures stand in front of the player: ordinary ones 6 to 13 m away, nano ones at the feet,
    /// colossal ones far enough to be seen whole, nobody inside another, the rows centred on the view.
    #[test]
    fn called_creatures_stand_in_rows() {
        let places = |n: u32, span: f32, scale: f32| -> Vec<(f32, f32)> {
            (0..n).map(|i| call_place(i, n, span, scale)).collect()
        };
        // Up to 30 dogs.
        for n in [1, 2, 5, 10, 30] {
            let p = places(n, 0.6, 1.0);
            assert_eq!(p.len() as u32, n);
            for (front, right) in &p {
                assert!((6.0..13.5).contains(front), "{n}: {front} m ahead");
                assert!(right.abs() < 6.0, "{n}: {right} m aside");
            }
            for (i, a) in p.iter().enumerate() {
                for b in &p[i + 1..] {
                    let apart = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                    assert!(apart >= CALL_GAP - 1e-3, "{n}: {apart} m apart");
                }
            }
            // Every row is centred.
            let first: f32 = p.iter().filter(|q| q.0 == p[0].0).map(|q| q.1).sum();
            assert!(first.abs() < 1e-3, "{n}: first row off centre by {first}");
        }
        assert_eq!(call_place(0, 1, 0.6, 1.0), (6.6, 0.0));
        // Nano: near and close together. Colossal: its whole span away, and apart by more than its span.
        let nano = places(5, 0.6, 0.05);
        assert!(
            nano.iter().all(|p| p.0 < 3.5 && p.1.abs() < 1.5),
            "{nano:?}"
        );
        let huge = places(2, 2.5, 30.0);
        assert!(huge.iter().all(|p| p.0 >= 6.0 + 75.0), "{huge:?}");
        assert!((huge[0].1 - huge[1].1).abs() >= 75.0, "{huge:?}");
        // No size makes a wrong number.
        for scale in [0.0, 0.05, 1.0, 30.0, 1e6] {
            let (front, right) = call_place(0, 1, 1.0, scale);
            assert!(front.is_finite() && right.is_finite(), "{scale}");
        }
    }
}
