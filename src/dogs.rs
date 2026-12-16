//! Dogs: stray dogs in packs (`PACK` dogs each, up to `MAX_PACKS` packs) roam the streets around the player;
//! a pack is spawned out of sight on a street, of a few such places the one farthest from the bodies about
//! (`spread_spot`), so they spread over the map. One the player leaves far behind (or whose chunk unloads)
//! is remembered (`Away`) and comes back where it was when the player returns (`return_spot`: on the street
//! nearby when the rebuilt chunk put a wall there). None come during the first `GRACE` seconds after a
//! (re)spawn or new world.
//! A pack wanders together (each dog steers toward its pack's center and keeps a little apart). When one dog
//! sees the player (line of sight within `Exposure`), hears a noise the player made (`Noises`: steps,
//! landings, shots), the whole pack barks and gives chase. Sightings are
//! shared: when any dog sees the player, every dog knows it and chases (`Sighting`): while the
//! player is in sight (and `LIVE` s after) to the player's exact place, then for up to `MEMORY` s to the
//! place the player was last seen (until a dog has been there and found nothing, then the trail), searching a
//! path at once and again every `GUIDE_REPLAN` s or when the target moved `GUIDE_MOVE` m. Dogs see at least
//! `DOG_MIN_SIGHT` m.
//! Chasing: a dog that sees the player runs straight at it; otherwise it sniffs the player's trail (the
//! `Trail` of breadcrumbs the player left, fresh for `SCENT` seconds), from the nearest crumb (one it can
//! see first, else one it smells behind walls, searching a path to it) toward the newest, and so takes the way the player came, also into buildings and up stairs. Without a
//! sight, a sound or a fresh crumb for `LOSE` seconds it gives up; at the end of a cold trail it sniffs
//! around (wanders).
//! A flyer (wings) neither paths nor leaps: it flies straight at its goal and changes height with it, up to a
//! roof or down to the street (`fly`), and rests on rooftops between flights.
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
//! Next to the player it bites (`BITE_DAMAGE` every `BITE_EVERY` s). A bite moves the whole body (`Act`,
//! `act_pose`): over `BITE_ANIM` s it turns to what it bites, rears back with the head up, lunges past where
//! it stood with the head down and comes back; a creature bitten by another flinches back from the biter
//! over `FLINCH_ANIM` s, turned to it (not while biting itself). The pose is added at the end of
//! `run_dogs` and taken off at its start (`Dog::posed`), so moving, seeing and the hit boxes' logic work
//! from where the creature stands; none on a wall or in a leap. Dogs walk on the level boxes: they
//! follow the ground, climb steps up to `STEP`, steer around walls and drop down ledges up to `DROP`.
//! Their eyes show their side: red enemies, yellow neutral, green friends and pets (a kind's own eye colour,
//! when the player gave one, for enemies). A bullet kills one: it falls on its side, lies and sinks away.
//! The director's `Style` (how the player plays, see `director`) shapes the dogs: Hunters bring one more
//! pack, one more dog per pack, rush and leap more; Stalkers are silent (no barks until close, soft paws),
//! sneak in slower from afar and favour siege, hunt and decoy; Lull brings one pack fewer, smaller packs,
//! half as often, and retreats sooner.
//! Night dogs are worse (`night` 0 by day, 1 at night, when the pack spawns): up to `MAX_PACKS` packs of
//! `PACK_NIGHT` dogs instead of one of `PACK_DAY`, stronger, faster, tougher, leap more often, see farther
//! and chase longer.
//! Every dog is different (`Traits`): fur color, size and strength (bite damage), health, speed, smartness
//! (how soon it notices it is stuck, how far and hard it searches a path, how often new guidance makes it
//! search anew).
//! The dogs need not be dogs: a creature is of a kind (`Tuning::kinds`, `creatures::Kind`: a body of any
//! form, a size from nano to colossal, its own speed, bite, health, sight, smartness, pack size and voice).
//! Several kinds live at once, a pack is one kind (`spawn_dogs`), pets are the pets' kind; `dress_dogs`
//! builds each creature from its kind and reads what kind and size make of it (`Form`). Size scales the
//! bite reach, how high a hanging player is bitten, the paw stride and volume and the pitch of the voice;
//! movement and the path search stay those of a dog.
//! Sides: every pack rolls a side of its kind's `Sides` (read live, so a changed kind turns its living
//! creatures over: eyes and radar follow); the tame share makes that share of the would-be enemies neutral.
//! Enemies are the dogs above. Neutral ones only wander and never see, chase or bite the player. Friends wander
//! too but hunt the player's enemies they see (enemy creatures, enemy players), come when the player is hunted (every friend pack within `HELP_RANGE` of the player goes
//! for the attackers within `TROUBLE` m), and never bite the player. Enemies take on the friends they meet when nearer than the player (pets, friend creatures,
//! friendly players). Each creature chooses its foe every 0.3-0.5 s (`choose_foe`) and bites it with its kind's
//! bite, reach and size (`Form::fight`); bites on other players go through `targets::Hits`. A
//! neutral pack the player hits is provoked: enemies for good (with `provoke` off it runs away for
//! `FLEE_TIME` s); a friendly pack minds the player's hits (`targets::Temper` in `Tempers`, a frame's hits on
//! it as one, the health taken a share of the pack's): it warns the player (`DogIntel::warned`) and, fed up,
//! turns the same way; a neutral pack bitten or shot by another fights that attacker for `GRUDGE` s.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use bevy::prelude::*;

use crate::artifacts::Found;
use crate::creatures::{self, Body, BodyField, DOG_REACH, DOG_TALL, Leg, Paints, Tail, Wing};
use crate::daylight::{DayTime, smooth, sun_height};
use crate::director::{Director, Style};
use crate::flashlight::Exposure;
use crate::level::{Aabb, Level, PITCH, Rng, segment_blocked};
use crate::player::{HANG, Player, Ride};
use crate::sound::{Noises, Sfx, SoundQueue};
use crate::targets::{
    Attacker, Blip, Group, Harm, Hits, Killed, Kind, Mood, RALLY_NEAR, RALLY_RANGE, RALLY_TIME,
    Rally, Reaction, Shootable, Side, Sided, Sides, Temper, foe, hit_by_player,
};
use crate::tuning::{Knob, Tuning};

pub struct DogsPlugin;

impl Plugin for DogsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DogRng(Rng(0xD065)))
            .insert_resource(Trail::default())
            .insert_resource(DogIntel::default())
            .init_resource::<Tempers>()
            .insert_resource(Orders::default())
            .init_resource::<Away>()
            .add_systems(Startup, setup_dogs)
            .add_systems(
                Update,
                (
                    record_trail,
                    spawn_dogs,
                    take_strikes,
                    answer_deeds.after(crate::deeds::note_deeds),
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
/// only at a hunting one within `PET_BARK` m. Above all it hunts the enemy the escort sends it at (`escort`:
/// search and destroy, in pairs). Otherwise it keeps the post the escort gives it, at a distance round the
/// player and ahead of its moves (nearer along the line when the player cannot see the post), at the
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
/// The most time one search takes (with the random runs a dead end makes after it): it ends as one out of
/// nodes. A search runs nearly every frame while many creatures hunt, and a full one over a chunk of
/// towers took 20-100 ms (test `full_search_is_cheap`), which held a scripted run at 9 fps.
pub(crate) const SEARCH_TIME: Duration = Duration::from_millis(8);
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
/// Dogs see this much farther than the player is noticed (`Exposure`), and never less than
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
/// How loud a creature's step is running and walking (a big one up to twice as loud, `Form::loud`).
const PAW_RUN_VOLUME: f32 = 0.2;
const PAW_WALK_VOLUME: f32 = 0.1;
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
/// How far a creature sees a foe (times its sight); how much higher or lower a foe may be.
const FOE_SIGHT: f32 = 30.0;
const FOE_LEVEL: f32 = 6.0;
/// The player is in trouble when something hunts it within `TROUBLE` m: the friend packs within `HELP_RANGE`
/// of the player come.
const TROUBLE: f32 = 80.0;
const HELP_RANGE: f32 = 120.0;
/// A provoked pack with provoking off runs away this long; a neutral pack fights its attacker this long.
const FLEE_TIME: f32 = 6.0;
const GRUDGE: f32 = 20.0;
/// How often a creature chooses its foe (s), and looks again for a foe next to it to bite.
const FOE_EVERY: (f32, f32) = (0.3, 0.5);
const BITE_LOOK: f32 = 0.25;

/// What the dogs are up to, for the watch: per chasing pack its strategy, size and nearest dog's distance to
/// the player; seconds since the player was last seen (shared sighting), if within `MEMORY`.
#[derive(Resource, Default)]
pub(crate) struct DogIntel {
    pub(crate) packs: Vec<(&'static str, u32, f32)>,
    pub(crate) seen_ago: Option<f32>,
    /// The hostile creatures within `INTEL_NEAR` of the player, by the name of their kind.
    pub(crate) near: Vec<(String, u32)>,
    /// The friendly creatures (not pets) and the neutral ones within `INTEL_NEAR`, by kind.
    pub(crate) friends: Vec<(String, u32)>,
    pub(crate) neutrals: Vec<(String, u32)>,
    /// The kinds that have living creatures (not pets) on their kind's sides (not called with a side of
    /// their own), anywhere.
    pub(crate) living: Vec<String>,
    /// The kinds of the packs the player provoked lately (the watch tells it once and takes them).
    pub(crate) angry: Vec<String>,
    /// The kinds of the friendly packs that warn the player of its hits (friendly fire), the same way.
    pub(crate) warned: Vec<String>,
}

/// The friendly packs' heat at the player's hits (friendly fire, `targets::Temper`), by pack; the cool ones
/// drop out.
#[derive(Resource, Default)]
pub(crate) struct Tempers(pub(crate) HashMap<u32, Temper>);

/// What the watch orders of the creatures now (`watch::carry_out`); `spawn_dogs` carries the orders out, so
/// creatures are made in one place only.
#[derive(Resource)]
pub(crate) struct Orders {
    /// The orders not carried out yet.
    list: Vec<Order>,
    /// How many more creatures may live (`MOST_LIVING` less the living ones, as `spawn_dogs` counted them
    /// last, less those ordered since).
    room: u32,
    /// The kinds and sides of the living creatures that keep the side they were called as (`spawn_dogs`
    /// notes them every frame).
    called: Vec<(String, Side)>,
    /// The kinds whose living creatures drop the side they were called as (`dress_dogs` takes them).
    turned: Vec<String>,
}

impl Default for Orders {
    fn default() -> Self {
        Orders {
            list: Vec::new(),
            room: MOST_LIVING as u32,
            called: Vec::new(),
            turned: Vec::new(),
        }
    }
}

/// One order for the creatures.
enum Order {
    /// This many creatures of the kind of this name appear in front of the player, as one pack (of this side,
    /// whatever their kind's sides; None: as the kind's sides roll); `true`: the player called the friends
    /// after ordering them, so the friends among them come to the player at once.
    Spawn(String, u32, Option<Side>, bool),
    /// The living creatures drop dead: all, or those of this kind (pets stay).
    Clear(Option<String>),
    /// The living creatures of this side drop dead (pets stay).
    ClearSide(Side),
}

impl Orders {
    /// Orders creatures of a kind in front of the player as a pack of one side (None: as the kind's sides
    /// roll); how many of them will come: fewer than asked, or none, when `MOST_LIVING` creatures live.
    pub(crate) fn spawn_as(&mut self, kind: &str, count: u32, side: Option<Side>) -> u32 {
        let count = count.min(self.room);
        self.room -= count;
        if count > 0 {
            self.list
                .push(Order::Spawn(kind.to_string(), count, side, false));
            // Known at once, so a side wish right after the spawn turns this pack too (`called_sides`).
            if let Some(side) = side
                && !self.called.contains(&(kind.to_string(), side))
            {
                self.called.push((kind.to_string(), side));
            }
        }
        count
    }

    /// The player calls the friends: the friends among the creatures ordered but not made yet answer the
    /// call too; how many of them there will be (a kind of mixed sides by its share of friends).
    pub(crate) fn rally_ordered(&mut self, kinds: &[creatures::Kind]) -> u32 {
        let mut friends = 0.0;
        for order in &mut self.list {
            if let Order::Spawn(name, count, side, rallied) = order {
                *rallied = true;
                let share = match side {
                    Some(side) => f32::from(u8::from(*side == Side::Friend)),
                    None => kinds
                        .iter()
                        .find(|k| k.name == *name)
                        .map_or(0.0, |k| k.sides.share(Side::Friend)),
                };
                friends += share * *count as f32;
            }
        }
        friends.round() as u32
    }

    /// The sides the living creatures of a kind were called as and keep, other than the kind's own.
    pub(crate) fn called_sides(&self, kind: &str) -> Vec<Side> {
        self.called
            .iter()
            .filter(|c| c.0 == kind)
            .map(|c| c.1)
            .collect()
    }

    /// The living creatures of a kind drop the side they were called as: they are what their kind is
    /// ("make the bears hostile" after "spawn three friendly bears").
    /// Creatures of the kind ordered but not made yet come as their kind is.
    pub(crate) fn turn(&mut self, kind: &str) {
        self.turned.push(kind.to_string());
        for order in &mut self.list {
            if let Order::Spawn(name, _, side, _) = order
                && name == kind
            {
                *side = None;
            }
        }
        self.called.retain(|c| c.0 != kind);
    }

    /// Orders the living creatures dead: all, or those of a kind.
    pub(crate) fn clear(&mut self, kind: Option<&str>) {
        self.list.push(Order::Clear(kind.map(str::to_string)));
    }

    /// Orders the living creatures of a side dead (pets stay).
    pub(crate) fn clear_side(&mut self, side: Side) {
        self.list.push(Order::ClearSide(side));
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
    /// How hard its bites hit other creatures and players: its body's real size against a dog
    /// (`Extent::bulk`: a bear of size 1 bites harder than a rat of size 1; big ones kill small ones fast).
    fight: f32,
    /// Where its size stands between mini (−1) and huge (1), a creature of size 1 at 0 (`tier`): what its
    /// bites do to the player (`bite_by_tier`), and one bite of a huge one kills anybody.
    tier: f32,
    /// How far apart its pack keeps against a designed dog: its span × size.
    gap: f32,
    /// Big enough to live alone (`SOLO_SIZE`): it never joins a pack and attacks by itself.
    solo: bool,
    /// Crawls up and down walls (its preset climbs and it does not hover or fly).
    climbs: bool,
    /// Flies (it has wings): through the air at the height its way and its target need (`fly`).
    flies: bool,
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
            fight: 1.0,
            tier: 0.0,
            gap: 1.0,
            solo: false,
            climbs: false,
            flies: false,
        }
    }
}

#[allow(non_snake_case)]
#[inline]
fn MINI_SIZE() -> f32 {
    crate::params::get(crate::params::DOGS_MINI_SIZE)
}
#[allow(non_snake_case)]
#[inline]
fn HUGE_SIZE() -> f32 {
    crate::params::get(crate::params::DOGS_HUGE_SIZE)
}
#[allow(non_snake_case)]
#[inline]
fn SIZE_SPEED() -> f32 {
    crate::params::get(crate::params::DOGS_SIZE_SPEED)
}
#[allow(non_snake_case)]
#[inline]
fn SOLO_SIZE() -> f32 {
    crate::params::get(crate::params::DOGS_SOLO_SIZE)
}
#[allow(non_snake_case)]
#[inline]
fn HUGE_HEALTH() -> f32 {
    crate::params::get(crate::params::DOGS_HUGE_HEALTH)
}
#[allow(non_snake_case)]
#[inline]
fn MINI_HEALTH() -> f32 {
    crate::params::get(crate::params::DOGS_MINI_HEALTH)
}
#[allow(non_snake_case)]
#[inline]
fn MINI_SWARM() -> f32 {
    crate::params::get(crate::params::DOGS_MINI_SWARM)
}
#[allow(non_snake_case)]
#[inline]
fn MINI_KILL() -> f32 {
    crate::params::get(crate::params::DOGS_MINI_KILL)
}

/// Where a creature of this size (its own × its kind's × the setting) stands: −1 at `MINI_SIZE` and below
/// (mini), 0 at size 1, 1 at `HUGE_SIZE` and above (huge), on a log scale between.
fn tier(size: f32) -> f32 {
    let size = size.max(1e-3);
    if size >= 1.0 {
        (size.ln() / HUGE_SIZE().max(1.001).ln()).min(1.0)
    } else {
        -(size.ln() / MINI_SIZE().clamp(1e-3, 0.999).ln()).min(1.0)
    }
}

/// A factor that is `mini` at tier −1, 1 at tier 0 and `huge` at tier 1, on a log scale between.
fn blend(tier: f32, mini: f32, huge: f32) -> f32 {
    if tier >= 0.0 {
        huge.max(1e-6).powf(tier.min(1.0))
    } else {
        mini.max(1e-6).powf((-tier).min(1.0))
    }
}

/// The health factor of a tier: `MINI_HEALTH` for a mini creature (any hit kills it), `HUGE_HEALTH` for a
/// huge one.
fn health_by_tier(tier: f32) -> f32 {
    blend(tier, MINI_HEALTH(), HUGE_HEALTH())
}

/// A bite on the player: `dog` at tier 0 (a designed bite with all its factors: traits, night, setting,
/// kind), `swarm` at tier −1 (`swarm_bite`), at least `kill` (the player's whole health) at tier 1; on a log
/// scale between. No bite stays none.
fn bite_by_tier(tier: f32, dog: f32, swarm: f32, kill: f32) -> f32 {
    if dog <= 0.0 || dog.is_nan() {
        return 0.0;
    }
    if tier >= 1.0 {
        return kill.max(dog);
    }
    let to = if tier >= 0.0 { kill } else { swarm }.max(1e-6);
    let t = tier.abs();
    (dog.ln() * (1.0 - t) + to.ln() * t).exp()
}

/// The bite of a mini creature for a player of `health`: a swarm of `MINI_SWARM` biting every `BITE_EVERY`
/// kills in `MINI_KILL` s (times the bite setting and its kind's bite).
fn swarm_bite(health: f32) -> f32 {
    health * BITE_EVERY() / (MINI_SWARM() * MINI_KILL()).max(1e-3)
}

/// The speed factor of a creature of this `bulk` (its body against a designed dog of size 1,
/// `Extent::bulk`): small ones fast, big ones slow.
fn speed_by_bulk(bulk: f32) -> f32 {
    bulk.max(0.01).powf(-SIZE_SPEED()).clamp(0.35, 3.0)
}

/// A pack of `n` creatures of this size: more of smaller ones (at most `MINI_SWARM`), fewer of bigger ones,
/// one from `SOLO_SIZE` on (0: packs as designed).
fn pack_by_size(n: u32, size: f32) -> u32 {
    let solo = SOLO_SIZE();
    if solo <= 0.0 {
        n
    } else if size >= solo {
        1
    } else {
        ((n as f32 / size.max(0.01)).round() as u32).clamp(1, n.max(MINI_SWARM() as u32))
    }
}

/// How far apart a pack of this body and size keeps, against a designed dog.
fn pack_gap(extent: &creatures::Extent, scale: f32) -> f32 {
    (extent.span.max(extent.reach) * scale / DOG_REACH).clamp(0.1, 40.0)
}

/// A bite of a huge creature on another creature or player: more than anybody's health.
const KILL: f32 = 1.0e6;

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
    /// A pet of the player (follows and defends it); the roll that makes a would-be enemy neutral when below
    /// the tame share; its pack's roll of its kind's sides, or the side it was called as.
    pet: bool,
    tame_roll: f32,
    side_roll: f32,
    called_as: Option<Side>,
    /// What it is now (`dress_dogs`), and whether the player provoked it (an enemy for good).
    role: Role,
    provoked: bool,
    /// The creature or player it fights, and the time until it chooses again; a neutral pack's
    /// attacker and the seconds it still fights it; seconds left running away from the player.
    foe: Option<Entity>,
    foe_in: f32,
    grudge: Option<(Entity, f32)>,
    flee: f32,
    /// Its natural colour (an index into the species' palette, varied by a factor) and own size.
    fur: (u32, f32),
    size: f32,
    /// Its own size when it was born (its strength's): the size tier counts its kind's size and what rays
    /// did to it, not its own build.
    born: f32,
    /// The health factor its hit points were scaled by, and the look it is built in (rebuilt on a change).
    health_factor: f32,
    dressed: Option<Look>,
    /// Its kind's sides when it was dressed last: when they change, it is no longer provoked and no longer
    /// of the side it was called as (what the player says now counts).
    sides_seen: Option<Sides>,
    /// Seconds it still answers the player's call for help (`targets::Rally`): it comes and stays near.
    rally: f32,
    /// A climb on a wall (`climb_up`, `climb_down`): the waypoints left and the wall's outward side; the
    /// seconds until it may climb again.
    climb: VecDeque<Vec3>,
    wall: Vec3,
    climb_cd: f32,
    /// A flyer: where it rests when it wanders (a rooftop or a street spot) and the seconds it still rests
    /// there; its cruise height and the seconds until it is worked out again (`cruise_height`); in the air.
    perch: Option<(Vec3, f32)>,
    cruise: (f32, f32),
    aloft: bool,
    /// A bite or a flinch under way, and the pose it added this frame (taken off at the start of the next).
    act: Option<Act>,
    posed: Option<(Vec3, Quat)>,
}

/// A short move of the whole body: a bite at what it bites (`bite`), or a flinch from what bit it; `t` runs
/// 0 to 1 over `BITE_ANIM` or `FLINCH_ANIM` s; `at` is where the other one is, `reach` how far it moves at
/// most (its bite reach).
#[derive(Clone, Copy, Debug)]
struct Act {
    bite: bool,
    t: f32,
    at: Vec3,
    reach: f32,
}

impl Act {
    fn bite(at: Vec3, reach: f32) -> Option<Act> {
        Some(Act {
            bite: true,
            t: 0.0,
            at,
            reach,
        })
    }
}

/// How long a bite's lunge and a flinch last, s.
const BITE_ANIM: f32 = 0.4;
const FLINCH_ANIM: f32 = 0.3;

/// The body's pose at `t` 0..1 of a bite or a flinch: how far forward (shares of the reach), how high (the
/// same) and the nose's pitch (radians, up positive). A bite rears back with the head up, strikes forward
/// past where it stood with the head down and comes back; a flinch jerks back with the head up.
fn act_pose(bite: bool, t: f32) -> (f32, f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let smooth = |x: f32| x * x * (3.0 - 2.0 * x);
    let arc = (std::f32::consts::PI * t).sin();
    if !bite {
        return (-0.35 * arc, 0.1 * arc, 0.2 * arc);
    }
    let (fwd, pitch) = if t < 0.3 {
        let s = smooth(t / 0.3);
        (-0.25 * s, 0.25 * s)
    } else if t < 0.5 {
        let s = smooth((t - 0.3) / 0.2);
        (-0.25 + 1.25 * s, 0.25 - 0.6 * s)
    } else {
        let s = smooth((t - 0.5) / 0.5);
        (1.0 - s, -0.35 * (1.0 - s))
    };
    (fwd, 0.15 * arc, pitch)
}

/// Marks a pet: the player's bullets pass it.
#[derive(Component)]
pub(crate) struct Pet;

/// What a creature is: an enemy (hunts the player), neutral (minds its own business), a friend (fights the
/// player's enemies) or the player's pet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Enemy,
    Neutral,
    Friend,
    Pet,
}

impl Role {
    /// Its side (a pet is a friend).
    fn side(self) -> Side {
        match self {
            Role::Enemy => Side::Enemy,
            Role::Neutral => Side::Neutral,
            Role::Friend | Role::Pet => Side::Friend,
        }
    }
}

/// A weapon's effects on the creatures (`targets::Struck`): befriended, a creature's whole pack is the
/// player's friend (as if called so) and no longer provoked; enraged, its whole pack is provoked (an enemy for
/// good); a resize changes its own size (its whole size kept in `SCALE`; `dress_dogs` rebuilds it); a heal
/// gives health up to its full health. Pets are only healed.
fn take_strikes(
    mut struck: MessageReader<crate::targets::Struck>,
    tuning: Res<Tuning>,
    mut dogs: Query<(Entity, &mut Dog, &mut Shootable), Without<Killed>>,
) {
    use crate::targets::Strike;
    let mut packs: Vec<(u32, Strike)> = Vec::new();
    for s in struck.read() {
        let Ok((_, mut dog, mut body)) = dogs.get_mut(s.target) else {
            continue;
        };
        match s.what {
            Strike::Heal(hp) => {
                body.hp = (body.hp + hp).min(dog.max_hp.max(body.hp));
                // Healing a neutral one wins its pack over (`deeds`).
                if !dog.pet && dog.role == Role::Neutral {
                    packs.push((dog.pack, Strike::Befriend));
                }
            }
            _ if dog.pet => {}
            Strike::Resize(f) => {
                let kinds = tuning.kinds();
                let kind = &kinds[creatures::kind_for(kinds, &dog.kind, dog.kind_roll)];
                let whole = kind.size * tuning.get(Knob::Size);
                dog.size = crate::arsenal::resized(dog.size, f, whole, SCALE.0, SCALE.1);
            }
            what => packs.push((dog.pack, what)),
        }
    }
    if packs.is_empty() {
        return;
    }
    for (_, mut dog, _) in &mut dogs {
        let Some((_, what)) = packs.iter().find(|p| p.0 == dog.pack) else {
            continue;
        };
        if dog.pet {
            continue;
        }
        if *what == Strike::Befriend {
            dog.called_as = Some(Side::Friend);
            dog.provoked = false;
            dog.grudge = None;
            dog.flee = 0.0;
        } else {
            dog.provoked = true;
        }
    }
}

/// The side rolls of `n` creatures called at once: one in each `1/n` stretch of 0..1, shuffled, so a kind of
/// mixed sides comes by its shares (ten spiders half friends: five friends, five enemies), never by luck all
/// of one side, and the sides stand mixed in the rows.
fn side_rolls(n: u32, rng: &mut Rng) -> Vec<f32> {
    let mut rolls: Vec<f32> = (0..n)
        .map(|i| ((i as f32 + rng.unit()) / n as f32).min(1.0 - f32::EPSILON))
        .collect();
    for i in (1..rolls.len()).rev() {
        rolls.swap(i, rng.below(i as u32 + 1) as usize);
    }
    rolls
}

/// A creature's side: provoked, an enemy; else the side it was called as, or its pack's roll of its kind's
/// sides, where the tame share makes that share of the enemies neutral (its own roll below the share).
fn creature_side(
    sides: Sides,
    side_roll: f32,
    called_as: Option<Side>,
    tame_roll: f32,
    tame: f32,
    provoked: bool,
) -> Side {
    if provoked {
        return Side::Enemy;
    }
    if let Some(side) = called_as {
        return side;
    }
    match sides.pick(side_roll) {
        Side::Enemy if tame_roll < tame => Side::Neutral,
        side => side,
    }
}

impl Dog {
    /// The name of its kind.
    /// Its most health.
    pub(crate) fn max_hp(&self) -> f32 {
        self.max_hp
    }

    pub(crate) fn kind(&self) -> &str {
        &self.kind
    }

    /// Its pack (none for a pet).
    pub(crate) fn pack(&self) -> Option<u32> {
        (!self.pet).then_some(self.pack)
    }

    /// Whether the player's hits made it an enemy (`deeds`: killing it is no save).
    pub(crate) fn provoked(&self) -> bool {
        self.provoked
    }

    /// Holding on by itself: climbing a wall or leaping (the ground under it does not count).
    pub(crate) fn clings(&self) -> bool {
        !self.climb.is_empty() || self.leap.is_some() || self.form.flies
    }

    /// A flyer in the air now.
    pub(crate) fn aloft(&self) -> bool {
        self.aloft
    }

    /// A flyer resting where it landed when wandering (`perch`), this high up (m).
    pub(crate) fn perched(&self) -> Option<f32> {
        self.perch
            .filter(|p| p.1 > 0.0 && !self.aloft)
            .map(|p| p.0.y)
    }

    /// In a bite's lunge now.
    pub(crate) fn biting(&self) -> bool {
        self.act.is_some_and(|a| a.bite)
    }

    /// Its own size (1 = its kind's, changed by a shrink or growth ray).
    pub(crate) fn size(&self) -> f32 {
        self.size
    }

    /// What it is with its kind's sides and the tame share.
    fn role_with(&self, sides: Sides, tame: f32) -> Role {
        if self.pet {
            return Role::Pet;
        }
        match creature_side(
            sides,
            self.side_roll,
            self.called_as,
            self.tame_roll,
            tame,
            self.provoked,
        ) {
            Side::Enemy => Role::Enemy,
            Side::Neutral => Role::Neutral,
            Side::Friend => Role::Friend,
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

/// Whether a creature (not a pet) goes for a quiet time: at the player's death the enemies, called or not
/// (the player's friends and neutrals stay, so an army made by voice outlives a death); in the grace after a
/// spawn every one neither called nor a friend; with packs off every one not called.
fn quiet_gone(dead: bool, grace: bool, packs_off: bool, called: bool, side: Side) -> bool {
    if dead {
        side == Side::Enemy
    } else {
        !called && (packs_off || (grace && side != Side::Friend))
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
    bodies: Query<(&Sided, &Shootable, &Transform, Has<Killed>)>,
    mut away: ResMut<Away>,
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
    let grace = player.since_spawn < GRACE();
    let packs_off = tuning.get(Knob::Dogs) <= 0.0;
    // A new world or a rebuilt city forgets the creatures left far behind.
    if new_world || away.epoch != level.epoch {
        away.list.clear();
        away.epoch = level.epoch;
    }
    // Spawn grace, death, new world or far away: gone (pets only in a new world; the player's friends and
    // neutrals stay through a death, called ones through the grace and with packs off; enemies go at a death).
    // A living one gone only for being far is remembered.
    let mut left: Vec<Entity> = Vec::new();
    for (e, tf, dog, dead) in &dogs {
        let (side, hp) = bodies
            .get(e)
            .map_or((Side::Enemy, 0.0), |b| (b.0.side, b.1.hp));
        let far = tf.translation.distance(eye) > DESPAWN_DIST() || !level.loaded(tf.translation);
        let quiet = quiet_gone(player.dead, grace, packs_off, dog.called, side) || new_world;
        let gone = if dog.pet {
            new_world || !level.loaded(tf.translation)
        } else {
            quiet || far
        };
        if gone {
            if far && !quiet && !dog.pet && !dead {
                away.keep(Gone::of(dog, tf, hp, side));
            }
            commands.entity(e).despawn();
            left.push(e);
        }
    }
    let rng = &mut rng.0;
    // The watch's orders: creatures called in front of the player, the living ones dead.
    let mut living = dogs.iter().filter(|d| !d.3 && !left.contains(&d.0)).count();
    // The remembered ones go as the living would (a death the enemies, packs off those not called), and come
    // back at their place when the player is near again; in the quiet time after a spawn only those it lets
    // stay (called ones, friends).
    away.list
        .retain(|g| !(player.dead && g.side == Side::Enemy) && !(packs_off && !g.new.called));
    let back_within = DESPAWN_DIST() - RETURN_GAP;
    let mut i = 0;
    while i < away.list.len() {
        let g = &away.list[i];
        let back = living < MOST_LIVING
            && !quiet_gone(player.dead, grace, packs_off, g.new.called, g.side)
            && g.new.at.distance(eye) < back_within
            && level.loaded(g.new.at);
        let spot = back
            .then(|| return_spot(&level, g.new.at, RETURN_ROOM))
            .flatten();
        match spot.and_then(|p| away.list.remove(i).map(|g| (p, g))) {
            Some((p, mut g)) => {
                g.new.at = p;
                put_dog(&mut commands, g.new, g.own, g.side);
                living += 1;
            }
            None => i += 1,
        }
    }
    let orders = orders.bypass_change_detection();
    // The kinds and sides of the creatures made now with a side of their own.
    let mut made: Vec<(String, Side)> = Vec::new();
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
            Order::ClearSide(side) => {
                for (e, _, dog, dead) in &dogs {
                    if dog.role.side() == side && !dog.pet && !dead && !left.contains(&e) {
                        commands.entity(e).insert(Killed::default());
                        left.push(e);
                        living -= 1;
                    }
                }
            }
            Order::Spawn(name, count, called_as, rallied) => {
                let Some(kind) = tuning.kinds().iter().find(|k| k.name == name) else {
                    continue;
                };
                let n = count.min(MOST_LIVING.saturating_sub(living) as u32);
                living += n as usize;
                if let Some(side) = called_as
                    && n > 0
                    && !made.contains(&(name.clone(), side))
                {
                    made.push((name.clone(), side));
                }
                // One pack per side: a kind of mixed sides comes as a pack of each side it rolls (each
                // creature rolls its own), so pack mates never fight each other.
                let first_pack = *next_pack;
                *next_pack += Side::ALL.len() as u32;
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
                let rolls = side_rolls(n, rng);
                for (i, side_roll) in (0..n).zip(rolls) {
                    let rolled = called_as.unwrap_or_else(|| kind.sides.pick(side_roll));
                    let pack = first_pack + rolled as u32;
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
                            side_roll,
                            called_as,
                            called: true,
                            rally: if rallied { RALLY_TIME } else { 0.0 },
                        },
                    );
                }
            }
        }
    }
    orders.room = MOST_LIVING.saturating_sub(living) as u32;
    // Who keeps the side it was called as, for a side wish about its kind (`Orders::turn`): the living ones
    // and those made this frame (not in the query yet).
    orders.called = made;
    for (e, _, dog, dead) in &dogs {
        if let Some(side) = dog
            .called_as
            .filter(|_| !dead && !dog.provoked && !left.contains(&e))
            && !orders.called.contains(&(dog.kind.clone(), side))
        {
            orders.called.push((dog.kind.clone(), side));
        }
    }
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
                side_roll: 0.0,
                called_as: None,
                called: false,
                rally: 0.0,
            },
        );
    }
    *timer -= time.delta_secs();
    if grace || player.dead || packs_off || *timer > 0.0 {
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
    let Some(i) = creatures::pick(kinds, &living, rng.unit()) else {
        return;
    };
    let kind = &kinds[i];
    let kind_size = (kind.size * tuning.get(Knob::Size)).clamp(SCALE.0, SCALE.1);
    let gap = pack_gap(&kind.body.extent(), kind_size);
    let kind_roll = rng.unit();
    let side_roll = rng.unit();
    let others: Vec<Vec3> = bodies
        .iter()
        .filter(|b| !b.3)
        .map(|b| b.2.translation)
        .collect();
    if let Some((p, along_z)) = spread_spot(&level, eye, rng, SPAWN_DIST(), &others) {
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
        // Big ones come in smaller packs, the biggest alone; small ones in swarms, closer together.
        let n = pack_by_size(n, kind_size);
        let heading = rng.range(0.0, std::f32::consts::TAU);
        for i in 0..n {
            let off = (i as f32 - n as f32 / 2.0) * 1.6 * gap;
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
                        side_roll,
                        called_as: None,
                        called: false,
                        rally: 0.0,
                    },
                );
            }
        }
    }
}

/// A place on the ground for a creature the player called: at `want` when the player sees it and it is
/// about on the player's level, else nearer along the same line, else at the player's feet. Places with
/// `room` for the body on every side first (not inside a wall next to it), then any.
pub(crate) fn called_spot(level: &Level, feet: Vec3, eye: Vec3, want: Vec3, room: f32) -> Vec3 {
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

/// How many street places a new pack or player picks from (`spread_spot`).
const SPREAD_TRIES: usize = 6;

/// As `street_spot`, the best of `SPREAD_TRIES`: the one farthest from the bodies already about (`others`),
/// so packs and other players spread over the map instead of bunching round the player.
pub(crate) fn spread_spot(
    level: &Level,
    eye: Vec3,
    rng: &mut Rng,
    dist: (f32, f32),
    others: &[Vec3],
) -> Option<(Vec3, bool)> {
    let room = |p: Vec3| {
        others
            .iter()
            .map(|o| o.distance(p))
            .fold(f32::MAX, f32::min)
    };
    (0..SPREAD_TRIES)
        .filter_map(|_| street_spot(level, eye, rng, dist))
        .max_by(|a, b| room(a.0).total_cmp(&room(b.0)))
}

/// A remembered body comes back this much nearer than it was forgotten (m), so it does not flicker at the
/// edge; it wants this much room round its feet (m).
pub(crate) const RETURN_GAP: f32 = 25.0;
pub(crate) const RETURN_ROOM: f32 = 0.6;

/// Where a body remembered at `at` (its feet) comes back: there when the ground is about as high and no wall
/// stands there (the chunk may have been built anew since), else on the nearest street, half a metre off its
/// middle to the place's side (a chunk's ground ends on some middles), else on the other street near it.
pub(crate) fn return_spot(level: &Level, at: Vec3, room: f32) -> Option<Vec3> {
    if let Some(g) = ground(level, at, 1.5)
        && (g - at.y).abs() < 2.0
    {
        let q = Vec3::new(at.x, g, at.z);
        let mid = q + Vec3::Y * 0.5;
        // From outside in: a wall the place is in stops every way to it.
        let free = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .iter()
            .all(|side| !level.blocked(mid + *side * room, mid));
        if free {
            return Some(q);
        }
    }
    let (dx, dz) = (
        at.x - (at.x / PITCH).round() * PITCH,
        at.z - (at.z / PITCH).round() * PITCH,
    );
    let across_x = Vec3::new(at.x - dx + 0.5 * dx.signum(), 0.0, at.z);
    let across_z = Vec3::new(at.x, 0.0, at.z - dz + 0.5 * dz.signum());
    let order = if dx.abs() < dz.abs() {
        [across_x, across_z]
    } else {
        [across_z, across_x]
    };
    order
        .into_iter()
        .find_map(|p| ground(level, p, 0.5).map(|g| Vec3::new(p.x, g, p.z)))
}

/// The most creatures remembered at once (`Away`); the oldest are forgotten first.
const AWAY_MOST: usize = 300;

/// The creatures the player left far behind (beyond `DESPAWN_DIST`, or their chunk unloaded), oldest first,
/// and the city's epoch they belong to. Each comes back as it was (kind, pack, side, health, traits) when the
/// player is within `DESPAWN_DIST` - `RETURN_GAP` of its place again and its chunk is loaded (`spawn_dogs`).
#[derive(Resource, Default)]
pub(crate) struct Away {
    list: VecDeque<Gone>,
    epoch: u32,
}

impl Away {
    /// How many are remembered (`script` counts them).
    pub(crate) fn count(&self) -> usize {
        self.list.len()
    }

    fn keep(&mut self, gone: Gone) {
        self.list.push_back(gone);
        if self.list.len() > AWAY_MOST {
            self.list.pop_front();
        }
    }
}

/// A creature left behind: how it starts again (its place updated on its return), what makes it itself, and
/// its side when it went.
struct Gone {
    new: NewDog,
    own: Own,
    side: Side,
}

impl Gone {
    fn of(dog: &Dog, tf: &Transform, hp: f32, side: Side) -> Gone {
        Gone {
            new: NewDog {
                at: tf.translation,
                heading: tf.rotation.to_euler(EulerRot::YXZ).0,
                pack: dog.pack,
                slot: dog.slot,
                night: dog.traits.night,
                pet: false,
                kind: dog.kind.clone(),
                kind_roll: dog.kind_roll,
                side_roll: dog.side_roll,
                called_as: dog.called_as,
                called: dog.called,
                rally: 0.0,
            },
            own: Own {
                traits: dog.traits,
                hp,
                max_hp: dog.max_hp,
                health_factor: dog.health_factor,
                size: dog.size,
                born: dog.born,
                weave: dog.weave,
                tame_roll: dog.tame_roll,
                fur: dog.fur,
                provoked: dog.provoked,
            },
            side,
        }
    }
}

/// What makes a creature itself besides its kind, pack and place: rolled at its birth (`spawn_dog`), kept
/// while it is away (`Gone`).
#[derive(Clone, Copy)]
struct Own {
    traits: Traits,
    hp: f32,
    max_hp: f32,
    health_factor: f32,
    size: f32,
    born: f32,
    weave: (f32, f32),
    tame_roll: f32,
    fur: (u32, f32),
    provoked: bool,
}

/// Where and how a new dog starts: place, heading, pack, place in the pack (index, size), night 0..1, a pet,
/// its kind and the roll for another kind when that one is removed, the roll of its kind's sides (one of each
/// per pack) and the side it was called as.
struct NewDog {
    at: Vec3,
    heading: f32,
    pack: u32,
    slot: (u32, u32),
    night: f32,
    pet: bool,
    kind: String,
    kind_roll: f32,
    side_roll: f32,
    called_as: Option<Side>,
    /// Called by the player (`Orders::spawn`).
    called: bool,
    /// Seconds it answers the player's call for the friends at once (made after the call).
    rally: f32,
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
    let (night, pet) = (new.night, new.pet);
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
    // In this order, as they always were drawn.
    let weave = (rng.range(1.2, 2.2), rng.range(0.0, std::f32::consts::TAU));
    let tame_roll = rng.unit();
    let fur = (rng.below(64), rng.range(0.8, 1.2));
    let own = Own {
        traits,
        hp,
        max_hp: hp,
        health_factor: 1.0,
        size,
        born: size,
        weave,
        tame_roll,
        fur,
        provoked: false,
    };
    put_dog(
        commands,
        new,
        own,
        if pet { Side::Friend } else { Side::Enemy },
    );
}

/// A creature into the world: how it starts, what makes it itself and its side until `dress_dogs` reads it.
fn put_dog(commands: &mut Commands, new: NewDog, own: Own, side: Side) {
    let NewDog {
        at,
        heading,
        pack,
        slot,
        night: _,
        pet,
        kind,
        kind_roll,
        side_roll,
        called_as,
        called,
        rally,
    } = new;
    let Own {
        traits,
        hp,
        max_hp,
        health_factor,
        size,
        born,
        weave,
        tame_roll,
        fur,
        provoked,
    } = own;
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
            weave,
            leap: None,
            leap_cd: 0.0,
            leap_roll: None,
            chew: 0.0,
            max_hp,
            pet,
            tame_roll,
            side_roll,
            called_as,
            role: if pet { Role::Pet } else { Role::Enemy },
            provoked,
            foe: None,
            foe_in: 0.0,
            grudge: None,
            flee: 0.0,
            fur,
            size,
            born,
            health_factor,
            dressed: None,
            sides_seen: None,
            rally,
            climb: VecDeque::new(),
            wall: Vec3::Z,
            climb_cd: 0.0,
            perch: None,
            cruise: (0.0, 0.0),
            aloft: false,
            act: None,
            posed: None,
        },
        Shootable::new(Kind::Dog, 0.4 * size, 0.9 * size, hp),
        Blip(Kind::Dog, false),
        Sided::new(Group::Creature, side),
    ));
    if pet {
        e.insert(Pet);
    }
}

/// A friendly pack this near the player teams up with it (m): it hunts the enemies the escort knows within
/// `TEAM_HUNT` m of it and wanders no farther than `TEAM_NEAR` m (and its spacing) from the player; a pack in
/// a band (`bands`) wanders within `BAND_NEAR` m of its leader.
const TEAM_UP: f32 = 45.0;
const TEAM_HUNT: f32 = 30.0;
const TEAM_NEAR: f32 = 14.0;
const BAND_NEAR: f32 = 8.0;

/// Seconds a pack that gave up runs from the player.
const GIVE_UP_FLEE: f32 = 8.0;

/// A pack as the player's deeds see it: its role and kind, what each save and murder of the frame means
/// to it (its nearest member's), how many came and live, their health and full health.
struct Seen {
    role: Role,
    kind: String,
    saves: Vec<f32>,
    murders: Vec<f32>,
    came: u32,
    left: u32,
    hp: f32,
    max: f32,
}

/// How creatures answer the player's deeds (`deeds`): a neutral pack saved joins the player, a friendly one
/// that saw murders turns neutral, a beaten enemy pack gives up and runs; told on the watch.
#[allow(clippy::type_complexity)]
fn answer_deeds(
    deeds: Res<crate::deeds::Deeds>,
    mut dogs: Query<(&mut Dog, &Transform, &Shootable), Without<Killed>>,
    mut news: ResMut<crate::watch::News>,
    mut trust: Local<HashMap<u32, f32>>,
    mut beaten: Local<HashSet<u32>>,
) {
    use crate::deeds::{TRUST, disgust, gives_up, gratitude};
    let mut packs: HashMap<u32, Seen> = HashMap::new();
    for (dog, tf, body) in &dogs {
        if dog.pet {
            continue;
        }
        let p = tf.translation;
        let seen = packs.entry(dog.pack).or_insert_with(|| Seen {
            role: dog.role,
            kind: dog.kind.clone(),
            saves: vec![0.0; deeds.saves.len()],
            murders: vec![0.0; deeds.murders.len()],
            came: dog.slot.1,
            left: 0,
            hp: 0.0,
            max: 0.0,
        });
        seen.left += 1;
        seen.hp += body.hp.max(0.0);
        seen.max += dog.max_hp;
        for (g, s) in seen.saves.iter_mut().zip(&deeds.saves) {
            *g = g.max(gratitude(s.distance(p)));
        }
        for (g, s) in seen.murders.iter_mut().zip(&deeds.murders) {
            *g = g.max(disgust(s.distance(p)));
        }
    }
    trust.retain(|id, _| packs.contains_key(id));
    beaten.retain(|id| packs.contains_key(id));
    let mut turn: Vec<(u32, Side, bool)> = Vec::new();
    for (&id, seen) in &packs {
        let t = trust.entry(id).or_insert(0.0);
        let they = creatures::plural(&seen.kind);
        match seen.role {
            Role::Neutral => {
                *t += seen.saves.iter().sum::<f32>();
                if *t >= TRUST {
                    *t = 0.0;
                    turn.push((id, Side::Friend, false));
                    news.0
                        .push(format!("The {they} are on your side now: you saved them."));
                }
            }
            Role::Friend => {
                *t -= seen.murders.iter().sum::<f32>();
                if *t <= -TRUST {
                    *t = 0.0;
                    turn.push((id, Side::Neutral, false));
                    news.0.push(format!(
                        "The {they} turned away from you: they saw you kill."
                    ));
                }
            }
            Role::Enemy => {
                if !beaten.contains(&id)
                    && gives_up(seen.came, seen.left, seen.hp / seen.max.max(1e-3))
                {
                    beaten.insert(id);
                    turn.push((id, Side::Neutral, true));
                    news.0.push(format!("The {they} give up."));
                }
            }
            Role::Pet => {}
        }
    }
    for (mut dog, _, _) in &mut dogs {
        if let Some(&(_, side, beaten)) = turn.iter().find(|t| t.0 == dog.pack) {
            dog.called_as = Some(side);
            dog.provoked = false;
            dog.grudge = None;
            dog.foe = None;
            dog.flee = if beaten { GIVE_UP_FLEE } else { 0.0 };
        }
    }
}

/// Gives every creature its kind (a pet the pet kind; one whose kind was removed another, by its pack's
/// roll), reads what the kind and its size make of it, and builds its body in its current look (the kind's
/// body and colours, role, size): rebuilt only when that look changed, so a change of one kind rebuilds
/// only the creatures of that kind. Its hit points follow the health factors; its side (its kind's sides,
/// read live) shows in its eyes, on the radar and in `Sided`.
#[allow(clippy::type_complexity)]
fn dress_dogs(
    mut commands: Commands,
    tuning: Res<Tuning>,
    assets: Res<DogAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut dogs: Query<
        (
            Entity,
            &mut Dog,
            &mut Transform,
            &mut Shootable,
            &mut Blip,
            &mut Sided,
        ),
        Without<Killed>,
    >,
    mut orders: ResMut<Orders>,
    mut bulks: Local<(Vec<creatures::Body>, Vec<f32>)>,
) {
    let kinds = tuning.kinds();
    let tame = tuning.get(Knob::Tame);
    // Every kind's bulk at a scale of 1 (bulk grows with the scale), measured again only when a body changed.
    if bulks.0.len() != kinds.len() || bulks.0.iter().zip(kinds).any(|(b, k)| *b != k.body) {
        bulks.0 = kinds.iter().map(|k| k.body).collect();
        bulks.1 = kinds.iter().map(|k| k.body.extent().bulk(1.0)).collect();
    }
    // The kinds a side wish was about: their creatures drop the side they were called as.
    let turned = std::mem::take(&mut orders.bypass_change_detection().turned);
    for (e, mut dog, mut tf, mut body, mut blip, mut sided) in &mut dogs {
        let dog = &mut *dog;
        let kind = if dog.pet {
            tuning.pet_kind()
        } else {
            &kinds[creatures::kind_for(kinds, &dog.kind, dog.kind_roll)]
        };
        if dog.kind != kind.name {
            dog.kind.clone_from(&kind.name);
        }
        // The player put the kind on other sides, or said its side again: whatever it was, it is what the
        // kind is now.
        if turned.contains(&dog.kind) {
            dog.called_as = None;
        }
        if dog.sides_seen.is_some_and(|s| s != kind.sides) {
            dog.provoked = false;
            dog.called_as = None;
        }
        dog.sides_seen = Some(kind.sides);
        let role = dog.role_with(kind.sides, tame);
        dog.role = role;
        sided.side = role.side();
        // Hunting the player: an enemy on the chase without a foe of its own.
        sided.hunts =
            role == Role::Enemy && matches!(dog.mode, Mode::Chase { .. }) && dog.foe.is_none();
        let scale = (dog.size * kind.size * tuning.get(Knob::Size)).clamp(SCALE.0, SCALE.1);
        let at = kinds.iter().position(|k| k.name == kind.name);
        let unit = match at {
            Some(i) => bulks.1[i],
            None => kind.body.extent().bulk(1.0),
        };
        let bulk = unit * scale;
        let rank = tier(kind.size * tuning.get(Knob::Size) * dog.size / dog.born.max(1e-3));
        let look = Look {
            body: kind.body,
            role,
            scale,
            health: tuning.get(Knob::DogHealth) * kind.health * health_by_tier(rank),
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
            // Eyes show the side: green for a pet or a friend, yellow for a neutral one, red for an enemy (or
            // the eye colour the player gave its kind).
            let eye = match role {
                Role::Pet | Role::Friend => Color::srgb(0.2, 1.0, 0.3),
                Role::Neutral => Color::srgb(1.0, 0.9, 0.1),
                Role::Enemy => look.body.eyes.unwrap_or(Color::srgb(1.0, 0.1, 0.05)),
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
                Role::Neutral | Role::Friend => Blip(Kind::Dog, true),
                Role::Enemy => Blip(Kind::Dog, false),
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
            speed: kind.speed * speed_by_bulk(bulk),
            bite: kind.bite,
            sight: kind.sight,
            smart: kind.smart,
            reach: dog.extent.reach * scale - DOG_REACH,
            tall: (tall / DOG_TALL).clamp(0.1, 60.0),
            stride: scale.clamp(0.3, 12.0),
            loud: scale.clamp(0.15, 2.0),
            pitch: kind.pitch(tall),
            paws: look.body.get(BodyField::Legs) > 0.0 && look.body.get(BodyField::Hover) == 0.0,
            hover: look.body.get(BodyField::Hover),
            fight: bulk.clamp(0.2, 8.0),
            tier: rank,
            gap: pack_gap(&dog.extent, scale),
            solo: SOLO_SIZE() > 0.0 && scale >= SOLO_SIZE(),
            climbs: look.body.base.climbs()
                && look.body.get(BodyField::Hover) == 0.0
                && look.body.get(BodyField::Wings) == 0.0,
            flies: look.body.get(BodyField::Wings) > 0.0,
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
/// Flying: a flyer is `FLY_PACE` times as fast as it runs; it climbs and sinks at most `CLIMB_SHARE` of its
/// speed (sinks a third faster); it cruises `CRUISE_CLEAR` m (times its height, at least) over the highest
/// top along its way (`cruise_height`, sampled every `CRUISE_STEP` m up to `CRUISE_LOOK` m ahead, worked out
/// every `CRUISE_EVERY` s), and comes down to its goal's height within `DESCEND` m of it (farther the higher
/// it is over it); it is in the air above `ALOFT` m over what is under it. Wandering it rests `PERCH_REST` s
/// where it landed, a rooftop `ROOF_LOVE` of the time (`pick_perch`, `PERCH_DIST` m from its pack).
const FLY_PACE: f32 = 1.3;
const CLIMB_SHARE: f32 = 0.6;
const CRUISE_CLEAR: f32 = 3.0;
const CRUISE_STEP: f32 = 4.0;
const CRUISE_LOOK: f32 = 40.0;
const CRUISE_EVERY: f32 = 0.5;
const DESCEND: f32 = 6.0;
const ALOFT: f32 = 0.25;
const PERCH_REST: (f32, f32) = (8.0, 20.0);
const ROOF_LOVE: f32 = 0.7;
const PERCH_DIST: (f32, f32) = (10.0, 40.0);

/// One frame of a flight: where it is now, which way it heads (flat; zero: it only rose or sank), how its
/// nose is pitched (rad, up positive) and whether it is in the air.
struct Flight {
    at: Vec3,
    heading: Vec3,
    pitch: f32,
    aloft: bool,
}

/// How high a flyer cruises from `pos` toward `goal`: `CRUISE_CLEAR` m (times its height) over the highest
/// top under it and along the way (every `CRUISE_STEP` m, up to `CRUISE_LOOK` m, stopping `DESCEND` m short of
/// the goal, where it comes down to it anyway).
fn cruise_height(level: &Level, pos: Vec3, goal: Vec3, tall: f32) -> f32 {
    let to = (goal - pos).with_y(0.0);
    let d = to.length();
    let dir = to.normalize_or_zero();
    let reach = (d - DESCEND).clamp(0.0, CRUISE_LOOK);
    let mut top = level.top(pos.x, pos.z).unwrap_or(pos.y).min(pos.y + 0.5);
    let mut k = CRUISE_STEP;
    while k <= reach {
        let p = pos + dir * k;
        if let Some(t) = level.top(p.x, p.z) {
            top = top.max(t);
        }
        k += CRUISE_STEP;
    }
    top + CRUISE_CLEAR * tall.max(1.0)
}

/// A flyer at `pos` flies `dt` toward `goal` at `speed` m/s (0: it holds its place in the air or on the
/// ground). Far from the goal it rises or sinks to `cruise`, within `DESCEND` m (more when high over it) to
/// the goal's height; across first, but when something is in the way it climbs on the spot (up over a
/// parapet even when it wants to come down), else it turns aside (`bias`), else it waits. It never goes into what is under it: it lands there.
fn fly(
    level: &Level,
    pos: Vec3,
    goal: Vec3,
    speed: f32,
    dt: f32,
    cruise: f32,
    bias: f32,
) -> Flight {
    let to = (goal - pos).with_y(0.0);
    let d = to.length();
    let near = d < DESCEND + (pos.y - goal.y).max(0.0);
    let want_y = if near || speed <= 0.0 {
        goal.y
    } else {
        cruise.max(goal.y)
    };
    let climb = speed.max(1.0) * CLIMB_SHARE;
    let vy = ((want_y - pos.y) * 2.0).clamp(-climb * 1.3, climb);
    let across = if d > 1e-3 && speed > 0.0 {
        to / d * speed.min(d / dt.max(1e-4))
    } else {
        Vec3::ZERO
    };
    let body = Vec3::Y * 0.4;
    let free = |next: Vec3| !level.blocked(pos + body, next + body);
    let mut moves: Vec<Vec3> = vec![across + Vec3::Y * vy];
    if vy > 0.0 {
        moves.push(Vec3::Y * vy);
    }
    // Something in the way (a parapet, a wall it wants to come down past): up over it.
    if across != Vec3::ZERO {
        moves.push(Vec3::Y * climb);
    }
    for turn in [35.0f32, -35.0, 70.0, -70.0, 110.0, -110.0] {
        moves.push(
            Quat::from_rotation_y((turn * bias).to_radians()) * across + Vec3::Y * vy.max(0.0),
        );
    }
    let v = moves
        .into_iter()
        .find(|v| *v != Vec3::ZERO && free(pos + *v * dt))
        .unwrap_or(Vec3::ZERO);
    let mut at = pos + v * dt;
    // On what is under it: a floor met is landed on (`ALOFT` over it is in the air).
    let floor = level
        .raycast(at + Vec3::Y * 0.6, Vec3::NEG_Y, 400.0)
        .map(|(t, _)| at.y + 0.6 - t);
    // Coming down to it (or into it): it lands.
    if let Some(f) = floor
        && (at.y < f || ((want_y - f).abs() < ALOFT && at.y < f + ALOFT))
    {
        at.y = f;
    }
    let flat = v.with_y(0.0);
    let heading = flat.normalize_or_zero();
    Flight {
        at,
        heading,
        pitch: (v.y.atan2(flat.length().max(0.5)) * 0.6).clamp(-0.6, 0.6),
        aloft: floor.is_none_or(|f| at.y > f + ALOFT),
    }
}

/// Where a wandering flyer rests next: a place `PERCH_DIST` m from `home`, on top of what stands there; a
/// rooftop (higher than 2.5 m over `home`) `ROOF_LOVE` of the time when one is found. None: nothing loaded
/// there.
fn pick_perch(level: &Level, home: Vec3, rng: &mut crate::level::Rng) -> Option<Vec3> {
    let roof = rng.chance(ROOF_LOVE);
    let mut any = None;
    for _ in 0..8 {
        let a = rng.range(0.0, std::f32::consts::TAU);
        let r = rng.range(PERCH_DIST.0, PERCH_DIST.1);
        let (x, z) = (home.x + a.cos() * r, home.z + a.sin() * r);
        let Some(top) = level.top(x, z) else {
            continue;
        };
        let p = Vec3::new(x, top, z);
        if !roof || top > home.y + 2.5 {
            return Some(p);
        }
        any.get_or_insert(p);
    }
    any
}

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

/// Climbing: speed on a wall against running, the highest wall climbed, how far (flat) a target above or
/// below may be for a straight climb and how much higher or lower, seconds before the next climb, the
/// share of climbers that take walls when wandering.
const CLIMB_PACE: f32 = 0.7;
const CLIMB_MAX: f32 = 80.0;
const CLIMB_REACH: f32 = 40.0;
const CLIMB_DIFF: f32 = 2.5;
const CLIMB_AGAIN: f32 = 3.0;
const WALL_LOVERS: f32 = 0.6;

/// A climb up the wall straight ahead of `pos` along `dir` (within `ahead` m): to its face, up to where it
/// ends (the top, or a window when no target above it is wanted, `want_y`), onto what is there; the
/// waypoints and the wall's outward side. None: no wall, a big overhang, too high, nothing to stand on.
fn climb_up(
    level: &Level,
    pos: Vec3,
    dir: Vec3,
    ahead: f32,
    want_y: Option<f32>,
) -> Option<(Vec<Vec3>, Vec3)> {
    let from = pos + Vec3::Y * 0.3;
    let (t, n) = level.raycast(from, dir, ahead)?;
    let out = Vec3::new(n.x, 0.0, n.z);
    if n.y.abs() > 0.3 || out.length() < 0.5 {
        return None;
    }
    let out = out.normalize();
    let face = from + dir * t + out * 0.05;
    let into = |y: f32| {
        level
            .raycast(Vec3::new(face.x, y, face.z), -out, 0.4)
            .is_some()
    };
    let mut h = 0.5;
    let top = loop {
        if h > CLIMB_MAX {
            return None;
        }
        let y = pos.y + h;
        // The wall ends here: its top, or a window, passed when the target is higher and the wall goes on.
        let higher = want_y.is_some_and(|w| y < w - 2.0);
        if !into(y) && !(higher && (1..=6).any(|i| into(y + i as f32 * 0.5))) {
            break y;
        }
        h += 0.5;
    };
    // A big overhang (a balcony, a wing's roof) stops it.
    let off = Vec3::new(face.x, pos.y + 0.5, face.z) + out * 0.6;
    if level
        .raycast(off, Vec3::Y, (top - pos.y - 1.0).max(0.1))
        .is_some()
    {
        return None;
    }
    for k in [0.4, 0.8, 1.3] {
        let q = Vec3::new(face.x, top + 0.6, face.z) - out * k;
        if let Some((d, _)) = level.raycast(q, Vec3::NEG_Y, 1.6) {
            let g = q.y - d;
            return Some((
                vec![
                    Vec3::new(face.x, pos.y, face.z),
                    Vec3::new(face.x, g + 0.05, face.z),
                    Vec3::new(q.x, g, q.z),
                ],
                out,
            ));
        }
    }
    None
}

/// A climb down from the edge ahead of `pos` along `dir` (a drop deeper than `DROP` within 2 m, over a
/// parapet or railing up to 1.6 m high): over the edge, down the wall, a step out onto the ground; the
/// waypoints and the wall's outward side.
fn climb_down(level: &Level, pos: Vec3, dir: Vec3) -> Option<(Vec<Vec3>, Vec3)> {
    let dir = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
    let mut k = 0.4;
    while k <= 2.0 {
        let p = pos + dir * k;
        let over = (0..=8).map(|i| pos.y + i as f32 * 0.2).find(|&y| {
            !level.blocked(
                Vec3::new(pos.x, y + 0.2, pos.z),
                Vec3::new(p.x, y + 0.2, p.z),
            )
        })?;
        let fall = level
            .raycast(Vec3::new(p.x, over + 0.3, p.z), Vec3::NEG_Y, CLIMB_MAX)
            .map(|(d, _)| over + 0.3 - d);
        match fall {
            Some(g) if pos.y - g <= DROP() => k += 0.4,
            Some(g) => {
                let mut way = Vec::new();
                if over > pos.y + 0.1 {
                    way.push(Vec3::new(pos.x, over, pos.z) + dir * (k - 0.4).max(0.0));
                }
                way.push(Vec3::new(p.x, over, p.z));
                way.push(Vec3::new(p.x, g, p.z));
                way.push(Vec3::new(p.x, g, p.z) + dir * 0.5);
                return Some((way, dir));
            }
            None => return None,
        }
    }
    None
}

/// The pose on a climb from `a` to `b` on a wall whose outward side is `out`: nose up facing the wall going
/// up, nose down facing away going down, level along the way otherwise.
fn climb_pose(a: Vec3, b: Vec3, out: Vec3) -> Quat {
    let d = b - a;
    let flat = Vec2::new(d.x, d.z).length();
    let yaw = |v: Vec3| Quat::from_rotation_y((-v.x).atan2(-v.z));
    if d.y > flat {
        yaw(-out) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
    } else if -d.y > flat {
        yaw(out) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
    } else {
        yaw(d)
    }
}

/// Moves `pos` `step` m along a climb's waypoints (those reached are dropped); the pose on the part it is
/// on.
fn crawl(pos: &mut Vec3, way: &mut VecDeque<Vec3>, out: Vec3, mut step: f32) -> Quat {
    let mut pose = None;
    while let Some(&w) = way.front() {
        let to = w - *pos;
        let l = to.length();
        if l > 1e-4 {
            pose = Some(climb_pose(*pos, w, out));
        }
        if l <= step {
            *pos = w;
            step -= l;
            way.pop_front();
        } else {
            *pos += to / l * step;
            break;
        }
    }
    pose.unwrap_or_else(|| climb_pose(Vec3::ZERO, -out, out))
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

/// Where dogs wait for a flying player more than `JUMP_BITE` above the ground under it: that ground, as both
/// "rope ends" (no path leads into the air).
fn below_flyer(level: &Level, player: &Player) -> Option<[Vec3; 2]> {
    if !player.flying() {
        return None;
    }
    let feet = player.feet();
    let (t, _) = level.raycast(feet + Vec3::Y * 0.05, Vec3::NEG_Y, 200.0)?;
    (t > JUMP_BITE()).then(|| {
        let g = feet + Vec3::Y * 0.05 - Vec3::Y * t;
        [g, g]
    })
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
    until: Instant,
) -> Option<Vec<Waypoint>> {
    for _ in 0..4 {
        if Instant::now() >= until {
            break;
        }
        let a = rng.range(0.0, std::f32::consts::TAU);
        let to = from
            + Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(EXPLORE().0, EXPLORE().1).min(radius);
        if let Some(path) = find_path(level, from, to, (radius, nodes / 2), until)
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
            .filter_map(|&o| ground_under(boxes, next + d * o + Vec3::Y * up, up + DROP()))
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

/// The highest top of `boxes` straight under `top` within `range` m: what a ray down (`ray_box`) hits first,
/// without its divisions (a path search casts millions of them).
fn ground_under(boxes: &[Aabb], top: Vec3, range: f32) -> Option<f32> {
    boxes
        .iter()
        .filter(|b| {
            top.x > b.min.x
                && top.x < b.max.x
                && top.z > b.min.z
                && top.z < b.max.z
                && b.max.y < top.y
                && top.y - b.max.y <= range
        })
        .map(|b| b.max.y)
        .max_by(f32::total_cmp)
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
        let g = ground_under(boxes, over + h, JUMP_CLEAR() + JUMP_DROP())?;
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
    until: Instant,
) -> Option<Vec<Waypoint>> {
    let reach = Vec3::new(radius, SEARCH_HEIGHT(), radius);
    path_over(
        &level.boxes_in(from - reach, from + reach),
        from,
        to,
        reach,
        (nodes, Some(until)),
    )
}

/// `find_path` over the given boxes: at most `max_nodes` nodes, and none after `until` when given (a search
/// cut short ends as one out of nodes: at the reachable place nearest the target).
fn path_over(
    boxes: &[Aabb],
    from: Vec3,
    to: Vec3,
    reach: Vec3,
    (max_nodes, until): (usize, Option<Instant>),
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
    // The boxes by place, so a node takes those around it without testing all of them (a carved chunk
    // has thousands of parts, a search thousands of nodes).
    let mut grid = crate::carve::Grid::new(boxes);
    let mut near = Vec::new();
    let mut local: Vec<Aabb> = Vec::new();
    // Of those, what a step may meet (a diagonal step, the look ahead and the paws' rays on the ground plan)
    // and what a jump along one direction may meet (a band along it): a node in a tower has hundreds of
    // boxes around it, a step or a jump a few of them.
    let side = GRID() * std::f32::consts::SQRT_2 + 0.5;
    let mut close: Vec<Aabb> = Vec::new();
    let mut band: Vec<Aabb> = Vec::new();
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
        if closed.len() > max_nodes
            || (closed.len().is_multiple_of(32) && until.is_some_and(|t| Instant::now() >= t))
        {
            break;
        }
        // Only the boxes around this node: those of its steps, and those of its jumps once one is needed.
        let (lo, hi) = (
            p - Vec3::new(4.0, JUMP_DROP() + 0.5, 4.0),
            p + Vec3::new(4.0, JUMP_CLEAR() + 0.5, 4.0),
        );
        let (clo, chi) = (
            Vec3::new(p.x - side, lo.y, p.z - side),
            Vec3::new(p.x + side, hi.y, p.z + side),
        );
        grid.near(&Aabb { min: clo, max: chi }, &mut near);
        close.clear();
        close.extend(
            near.iter()
                .map(|&j| boxes[j as usize])
                .filter(|b| b.max.cmpgt(clo).all() && b.min.cmplt(chi).all()),
        );
        let mut gathered = false;
        for &(d, len) in &dirs {
            // A walk, else a jump (through a window, over a ledge, down onto a lower roof).
            let (n, len, jump) = match step_in(&close, p, d, len) {
                Some(n) => (n, len, false),
                None => {
                    if !gathered {
                        gathered = true;
                        grid.near(&Aabb { min: lo, max: hi }, &mut near);
                        local.clear();
                        local.extend(
                            near.iter()
                                .map(|&j| boxes[j as usize])
                                .filter(|b| b.max.cmpgt(lo).all() && b.min.cmplt(hi).all()),
                        );
                    }
                    let far = p + d * (JUMP_DIST[JUMP_DIST.len() - 1] + 0.3);
                    let (blo, bhi) = (p.min(far) - 0.3, p.max(far) + 0.3);
                    band.clear();
                    band.extend(local.iter().filter(|b| {
                        b.max.x > blo.x && b.min.x < bhi.x && b.max.z > blo.z && b.min.z < bhi.z
                    }));
                    match jump_in(&band, p, d) {
                        Some((n, dist)) => (n, dist + JUMP_COST(), true),
                        None => continue,
                    }
                }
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
    (trail, noises): (Res<Trail>, Res<Noises>),
    mut player: Single<(&mut Player, &Transform)>,
    mut dogs: Query<
        (Entity, &mut Dog, &mut Transform, &Children, &mut Shootable),
        (
            Without<Killed>,
            Without<Player>,
            Without<crate::destruction::Thrown>,
        ),
    >,
    mut legs: Query<(&Leg, &mut Transform), (Without<Dog>, Without<Player>, Without<Sided>)>,
    mut rng: ResMut<DogRng>,
    mut sound: ResMut<SoundQueue>,
    (mut gather_t, mut sighting, mut tempers): (
        Local<HashMap<u32, f32>>,
        Local<Option<(Vec3, f32)>>,
        ResMut<Tempers>,
    ),
    mut brain: Local<HashMap<u32, (Strategy, f32)>>,
    (director, found, mut intel, tuning): (
        Res<Director>,
        Res<Found>,
        ResMut<DogIntel>,
        Res<Tuning>,
    ),
    mut pack_text: Single<&mut Text, With<PackText>>,
    mut commands: Commands,
    (others, mut hits, mut rally, mut answered, escort, bands): (
        Query<(Entity, &Transform, &Sided), (Without<Dog>, Without<Killed>, Without<Player>)>,
        ResMut<Hits>,
        ResMut<Rally>,
        Local<u32>,
        Res<crate::escort::Escort>,
        Res<crate::bands::Bands>,
    ),
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    // The player called the friends (once per call); how many friends are within reach.
    let rally_now = rally.call != *answered;
    *answered = rally.call;
    let mut in_reach = 0;
    let (player, camera) = &mut *player;
    let eye = camera.translation;
    let feet = player.feet();
    // A player flying out of reach is waited for below, as one on a rope.
    let ends = player
        .rope
        .map(|r| rope_ends(&level, &r))
        .or_else(|| below_flyer(&level, player));
    // The end the player is nearer to.
    let near_end = player
        .rope
        .zip(ends)
        .map(|(r, e)| if r.t < 0.5 { e[0] } else { e[1] });
    let indoor = level.raycast(eye, Vec3::Y, 8.0).is_some();
    let silent = director.style == Style::Stalkers;
    let barking = tuning.get(Knob::Barking);
    let provoke = tuning.on(Knob::Provoke);
    // A friendly pack's heat at the player's hits (`Temper`) cools.
    for t in tempers.0.values_mut() {
        t.cool(dt);
    }
    tempers.0.retain(|_, t| t.heat > 0.0);
    // Everything alive that takes sides (creatures, other players): who, where, its group and side,
    // whether it hunts the player. Foes are chosen from these.
    let mut beings: Vec<(Entity, Vec3, Group, Side, bool)> = others
        .iter()
        .map(|(e, tf, s)| (e, tf.translation, s.group, s.side, s.hunts))
        .collect();
    // Hostile creatures: place and whether they are hunting; those near the player by kind, and the friendly
    // and neutral ones near; bites between creatures this frame (whom, damage, by whom).
    let mut hostiles: Vec<(Entity, Vec3, bool)> = Vec::new();
    let mut close: Vec<(String, u32)> = Vec::new();
    let mut friends_near: Vec<(String, u32)> = Vec::new();
    let mut neutrals_near: Vec<(String, u32)> = Vec::new();
    let mut living: Vec<String> = Vec::new();
    let mut bites: Vec<(Entity, f32, Entity, Vec3)> = Vec::new();
    // Packs the player provoked (or scared off), and the attacker of a neutral pack.
    let mut provoked_packs: HashSet<u32> = HashSet::new();
    let mut scared_packs: HashSet<u32> = HashSet::new();
    let mut grudges: HashMap<u32, Entity> = HashMap::new();
    let mut enemy_packs: HashSet<u32> = HashSet::new();
    // The player's hits on each friendly pack this frame (the most on one of it, the shares of health taken).
    let mut pack_harm: HashMap<u32, (Harm, String)> = HashMap::new();

    // The pose of the last frame (a bite, a flinch) comes off first: what follows sees where each stands.
    for (_, mut dog, mut tf, _, _) in &mut dogs {
        if let Some((off, rest)) = dog.posed.take() {
            tf.translation -= off;
            tf.rotation = rest;
        }
    }
    // Pass 1: who sees or hears; the pack follows its first alerted dog.
    let mut pack_alert: HashMap<u32, (Vec3, bool)> = HashMap::new();
    let mut pack_pos: HashMap<u32, (Vec3, f32)> = HashMap::new();
    let mut positions: Vec<Vec3> = Vec::new();
    let mut members: Vec<(u32, Vec3, bool)> = Vec::new();
    let mut seen_now = false;
    // Per pack: (health share sum, smartness sum, night sum, start size, knows), tracker (lowest slot, place).
    let mut stats: HashMap<u32, (f32, f32, f32, u32, bool)> = HashMap::new();
    let mut trackers: HashMap<u32, (u32, Vec3)> = HashMap::new();
    for (e, mut dog, tf, _, mut body) in &mut dogs {
        let pos = tf.translation;
        positions.push(pos);
        let role = dog.role;
        let hunting = matches!(dog.mode, Mode::Chase { .. }) && dog.foe.is_none();
        beings.push((
            e,
            pos,
            Group::Creature,
            role.side(),
            role == Role::Enemy && hunting,
        ));
        // Who hit it: the player provokes a neutral pack or scares it off (a friendly pack minds its hits
        // below); another's bite or shot makes a neutral pack fight that attacker.
        let harm = std::mem::take(&mut body.harm);
        if role == Role::Friend && harm != Harm::default() {
            let (h, _) = pack_harm
                .entry(dog.pack)
                .or_insert((Harm::default(), dog.kind.clone()));
            h.hits = h.hits.max(harm.hits);
            h.damage += harm.damage / dog.max_hp.max(1.0e-3);
        }
        let reaction = match body.hurt_by.take() {
            Some(Attacker::Player) if role != Role::Pet => hit_by_player(role.side(), provoke),
            Some(Attacker::Ent(by)) if role == Role::Neutral => {
                grudges.insert(dog.pack, by);
                Reaction::None
            }
            _ => Reaction::None,
        };
        match reaction {
            Reaction::Provoked => {
                provoked_packs.insert(dog.pack);
            }
            Reaction::Flee => {
                scared_packs.insert(dog.pack);
            }
            Reaction::None => {}
        }
        if role == Role::Pet {
            continue;
        }
        if dog.called_as.is_none() && !living.contains(&dog.kind) {
            living.push(dog.kind.clone());
        }
        let near_list = match role {
            Role::Enemy => {
                hostiles.push((e, pos, matches!(dog.mode, Mode::Chase { .. })));
                enemy_packs.insert(dog.pack);
                &mut close
            }
            Role::Friend => &mut friends_near,
            _ => &mut neutrals_near,
        };
        if pos.distance(feet) < INTEL_NEAR {
            match near_list.iter_mut().find(|n| n.0 == dog.kind) {
                Some(n) => n.1 += 1,
                None => near_list.push((dog.kind.clone(), 1)),
            }
        }
        members.push((dog.pack, pos, role == Role::Enemy && hunting));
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
        // Only an enemy looks for the player.
        if role != Role::Enemy {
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
        seen_now |= dog.sees;
        let alert = if dog.sees {
            Some((feet, true))
        } else {
            heard.map(|p| (p, false))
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
        for &pack in &enemy_packs {
            pack_alert.entry(pack).or_insert((target, false));
        }
    }
    // A band's enemy pack (`bands`): where its band saw the player.
    for (&pack, &i) in &bands.of_pack {
        if let Some((place, at)) = bands.bands[i].knows
            && bands.bands[i].side == Side::Enemy
            && now - at < MEMORY()
        {
            pack_alert.entry(pack).or_insert((place, false));
        }
    }
    // A friendly pack takes the player's hits of a frame as one (`Temper`): a blast on all of it is one hit,
    // the health taken a share of the pack's. It warns the player, and fed up it turns on the player (or runs
    // off with provoking off).
    for (pack, (harm, kind)) in pack_harm {
        let members = pack_pos.get(&pack).map_or(1.0, |p| p.1.max(1.0));
        let harm = Harm {
            hits: harm.hits,
            damage: harm.damage / members,
        };
        match tempers.0.entry(pack).or_default().feel(harm, 1.0) {
            Mood::FedUp if provoke => {
                provoked_packs.insert(pack);
            }
            Mood::FedUp => {
                scared_packs.insert(pack);
            }
            Mood::Warns if !intel.warned.contains(&kind) => intel.warned.push(kind),
            _ => {}
        }
    }
    // A provoked pack knows where the player is at once.
    for &pack in &provoked_packs {
        pack_alert.insert(pack, (feet, true));
    }
    // Where each living thing is, by entity; what hunts the player near it (friends come for those).
    let where_is: HashMap<Entity, (Vec3, Group, Side)> =
        beings.iter().map(|b| (b.0, (b.1, b.2, b.3))).collect();
    let attackers: Vec<(Entity, Vec3)> = beings
        .iter()
        .filter(|b| b.3 == Side::Enemy && b.4 && b.1.distance(feet) < TROUBLE)
        .map(|b| (b.0, b.1))
        .collect();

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
            player_health: player.health / player.max_health(),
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
    intel.friends = friends_near;
    intel.neutrals = neutrals_near;
    intel.living = living;
    pack_text.0 = shown
        .iter()
        .map(|(_, s)| format!("pack: {}", s.name()))
        .collect::<Vec<_>>()
        .join("\n");

    let player_speed = player.ground_speed();
    let player_runs = player.motion() == crate::player::Motion::Run;
    let mut searches = 0;
    for (me, mut dog, mut tf, children, _) in &mut dogs {
        let dog = &mut *dog;
        let pos = tf.translation;
        let mut traits = dog.traits;
        let form = dog.form;
        traits.smart = (traits.smart * tuning.get(Knob::DogSmart) * form.smart).clamp(0.0, 1.0);
        // What the pack's hits made of it: provoked (an enemy for good), scared off, or angry at an attacker.
        if provoked_packs.contains(&dog.pack) {
            if !dog.provoked && !intel.angry.contains(&dog.kind) {
                intel.angry.push(dog.kind.clone());
            }
            dog.provoked = true;
            dog.role = Role::Enemy;
            dog.grudge = None;
            dog.foe = None;
        }
        if scared_packs.contains(&dog.pack) {
            dog.flee = FLEE_TIME;
            dog.foe = None;
        }
        if let Some(&by) = grudges.get(&dog.pack) {
            dog.grudge = Some((by, GRUDGE));
            dog.foe = Some(by);
            dog.foe_in = FOE_EVERY.1;
        }
        let role = dog.role;
        let pet = role == Role::Pet;
        // The player's call: a friend within reach comes and stays near for a while.
        if role == Role::Friend && pos.distance(feet) < RALLY_RANGE {
            in_reach += 1;
            if rally_now {
                dog.rally = RALLY_TIME;
            }
        }
        dog.rally = (dog.rally - dt).max(0.0);
        let rallied = dog.rally > 0.0 && role == Role::Friend && !player.dead;
        dog.flee = (dog.flee - dt).max(0.0);
        if let Some((by, left)) = &mut dog.grudge {
            *left -= dt;
            if *left <= 0.0 || role != Role::Neutral || !where_is.contains_key(by) {
                dog.grudge = None;
            }
        }
        // Its foe: kept while it lives, chosen again every few tenths of a second.
        if dog.foe.is_some_and(|f| !where_is.contains_key(&f)) {
            dog.foe = None;
            dog.foe_in = 0.0;
        }
        dog.foe_in -= dt;
        if !pet && dog.foe_in <= 0.0 {
            dog.foe_in = rng.0.range(FOE_EVERY.0, FOE_EVERY.1);
            let sight = FOE_SIGHT * tuning.get(Knob::DogSight) * form.sight * traits.sight();
            let eyes = pos + Vec3::Y * (EYE() * form.tall + form.hover);
            dog.foe = choose_foe(&Chooser {
                role,
                me,
                pos,
                feet,
                player_alive: !player.dead,
                sight,
                grudge: dog.grudge.map(|g| g.0),
                beings: &beings,
                attackers: &attackers,
                sees: &|p: Vec3| !level.blocked(eyes, p + Vec3::Y * 0.5),
            });
        }
        if dog.flee > 0.0 {
            dog.foe = None;
        }
        // How close it must be to bite: a designed dog's range and what its body reaches farther (or less).
        let bite_range = (BITE_RANGE() + form.reach).max(0.3);

        // In a leap: along the arc; a bite in the face ends it, so does a wall; it lands on the ground.
        if !dog.climb.is_empty() {
            dog.leap = None;
        }
        dog.climb_cd -= dt;
        if let Some(leap) = &mut dog.leap {
            leap.t += dt;
            let k = (leap.t / leap.dur).min(1.0);
            let next = leap.from.lerp(leap.to, k) + Vec3::Y * (leap.arc * 4.0 * k * (1.0 - k));
            let wall = leap.attack && level.blocked(pos + Vec3::Y * 0.5, next + Vec3::Y * 0.5);
            let face = next + Vec3::Y * 0.8;
            let hit = leap.attack
                && !player.dead
                && role == Role::Enemy
                && (face.distance(eye) < 1.0 || face.distance(feet + Vec3::Y * 1.0) < 0.9);
            if !wall {
                tf.translation = next;
            }
            if hit {
                let k = tuning.get(Knob::DogBite) * form.bite;
                let health = player.max_health();
                player.hurt(bite_by_tier(
                    form.tier,
                    BITE_DAMAGE() * traits.bite() * LEAP_DAMAGE() * k,
                    swarm_bite(health) * k,
                    health,
                ));
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
                dog.bite_in = BITE_EVERY();
                dog.act = Act::bite(feet, bite_range);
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
            dog.climb.clear();
            dog.path.clear();
            dog.search = None;
            dog.idle_from = tf.translation;
            continue;
        }
        // A friendly pack (not a pet) near the player is on its team.
        let team_up = !pet && role == Role::Friend && !player.dead && pos.distance(feet) < TEAM_UP;
        // A pet's post from the escort's plan (`escort`): at a distance round the player, ahead of its moves;
        // nearer along the same line when the player cannot see it, on the ground.
        let pet_post = pet.then(|| escort.posts.get(&me)).flatten().and_then(|&p| {
            [1.0, 0.6, 0.3].into_iter().find_map(|k| {
                let q = feet.lerp(Vec3::new(p.x, feet.y, p.z), k);
                ground(&level, q, 1.5)
                    .map(|g| Vec3::new(q.x, g, q.z))
                    .filter(|q| !level.blocked(feet + Vec3::Y * 0.8, *q + Vec3::Y * 0.8))
            })
        });
        // The threat a pet takes on: the enemy the escort sent it at (search and destroy), else one hunting
        // the player within reach or anything very close; any other creature's foe.
        let enemy = if pet {
            escort
                .prey
                .get(&me)
                .and_then(|f| where_is.get(f).map(|w| (*f, w.0, true)))
                .or_else(|| {
                    hostiles
                        .iter()
                        .filter(|(_, p, hunting)| {
                            let d = p.distance(feet);
                            (*hunting && d < PET_GUARD()) || d < PET_CLOSE()
                        })
                        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                        .map(|(e, p, hunting)| (*e, *p, *hunting))
                })
        } else {
            // A friendly pack near the player teams up with it: it takes on the enemies the escort knows.
            dog.foe
                .and_then(|f| where_is.get(&f).map(|w| (f, w.0, true)))
                .or_else(|| {
                    escort
                        .known
                        .iter()
                        .filter(|k| team_up && k.1.distance(pos) < TEAM_HUNT)
                        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                        .map(|k| (k.0, k.1, true))
                })
        };
        // A pet is always on the go, and so is a friend the player called; any creature with a foe goes for
        // it (barking when it starts).
        if (pet || rallied || enemy.is_some()) && matches!(dog.mode, Mode::Wander { .. }) {
            if !pet && !rallied && barking > 0.0 && !silent {
                sound.play_pitched(Sfx::Bark, Some(pos), 1.0, form.pitch);
            }
            dog.mode = Mode::Chase {
                last_seen: enemy.map_or(feet, |f| f.1),
                lost: 0.0,
                bark_in: rng.0.range(BARK_EVERY().0, BARK_EVERY().1),
            };
            dog.path.clear();
        }
        // A neutral or friendly one without a foe, or one running away, goes back to its own life.
        let calm = matches!(role, Role::Neutral | Role::Friend) && enemy.is_none() && !rallied;
        if (calm || dog.flee > 0.0) && matches!(dog.mode, Mode::Chase { .. }) {
            dog.mode = Mode::Wander {
                heading: rng.0.range(0.0, std::f32::consts::TAU),
                turn_in: 3.0,
            };
            dog.path.clear();
        }

        // A lone dog joins the nearest other pack, else it stays alone (and does not attack); a creature big
        // enough to live alone (`Form::solo`) does neither.
        let mut alone =
            role == Role::Enemy && !form.solo && packs.get(&dog.pack).is_some_and(|p| p.1 == 1);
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
        let on_rope = ends.filter(|_| !pet && !rallied).map(|e| {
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
        if role == Role::Enemy
            && dog.flee <= 0.0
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
        // A target above or below that a climber goes for straight over a wall (`climb_up`, `climb_down`).
        let mut wall_up: Option<f32> = None;
        let mut wall_down = false;
        // Where a flyer flies (its target, or where it rests when wandering).
        let mut fly_goal: Option<Vec3> = None;
        let (want, speed) = match &mut dog.mode {
            Mode::Wander { .. } if staying => (Vec3::ZERO, 0.0),
            Mode::Wander { .. } if form.flies => {
                // A flyer wanders from rest to rest: a rooftop (mostly) or a street spot near its pack,
                // resting there a while.
                let home = pack_pos.get(&dog.pack).map_or(pos, |(sum, n)| *sum / *n);
                if dog.perch.is_none() {
                    dog.perch = pick_perch(&level, home, &mut rng.0).map(|p| (p, 0.0));
                }
                match &mut dog.perch {
                    Some((at, rest)) => {
                        let to = (*at - pos).with_y(0.0);
                        let there = to.length() < 0.8 && (at.y - pos.y).abs() < 0.6;
                        if *rest > 0.0 {
                            *rest -= dt;
                            if *rest <= 0.0 {
                                dog.perch = None;
                            }
                            (Vec3::ZERO, 0.0)
                        } else if there {
                            *rest = rng.0.range(PERCH_REST.0, PERCH_REST.1);
                            (Vec3::ZERO, 0.0)
                        } else {
                            fly_goal = Some(*at);
                            (to.normalize_or_zero(), wander_speed * FLY_PACE)
                        }
                    }
                    None => (Vec3::ZERO, 0.0),
                }
            }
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
                    if flat.length() > COHESION() * form.gap.sqrt().max(form.gap * 0.5) {
                        want = (want + flat.normalize() * 1.5).normalize();
                    }
                }
                // In a band (`bands`): near its leader; a friendly pack on the player's team near the
                // player, not too close.
                let lead = bands
                    .of_pack(dog.pack)
                    .map(|b| (b.at, BAND_NEAR))
                    .or_else(|| team_up.then_some((feet, TEAM_NEAR)));
                if let Some((at, near)) = lead {
                    let to = (at - pos).with_y(0.0);
                    if to.length() > near + 4.0 * form.gap {
                        want = (want + to.normalize() * 2.0).normalize();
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
                let guided = pet
                    || rallied
                    || live
                    || remembered.is_some()
                    || on_rope.is_some()
                    || enemy.is_some();
                let target = if let Some((_, foe, _)) = enemy {
                    dog.crumb = None;
                    foe
                } else if pet {
                    dog.crumb = None;
                    pet_post.unwrap_or(feet)
                } else if rallied {
                    // Called: to a place `RALLY_NEAR` m from the player on its own side, else the player.
                    dog.crumb = None;
                    let p = feet + flat_dir(feet, pos) * RALLY_NEAR;
                    ground(&level, Vec3::new(p.x, feet.y, p.z), 1.5)
                        .map(|g| Vec3::new(p.x, g, p.z))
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
                    // Fighting a foe: no post.
                    _ if enemy.is_some() || rallied => None,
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
                if form.flies {
                    fly_goal = Some(target);
                    dog.perch = None;
                }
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
                    // A creature bites the foe it reached (a pet harder, by `PET_BITE`; size matters).
                    if let Some((foe, at, _)) = enemy {
                        if d < bite_range && level_diff < 1.2 {
                            if dog.bite_in <= 0.0 {
                                dog.bite_in = BITE_EVERY();
                                dog.act = Act::bite(at, bite_range);
                                let k = if pet {
                                    PET_BITE()
                                } else {
                                    tuning.get(Knob::DogBite)
                                };
                                let damage = if form.tier >= 1.0 && k > 0.0 {
                                    KILL
                                } else {
                                    BITE_DAMAGE() * traits.strength * k * form.bite * form.fight
                                };
                                match where_is.get(&foe) {
                                    Some((_, Group::Creature, _)) => {
                                        bites.push((foe, damage, me, pos))
                                    }
                                    _ => hits.0.push((foe, damage, Attacker::Ent(me))),
                                }
                                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
                            }
                            break 'decide (Vec3::ZERO, 0.0);
                        }
                    } else if (pet || rallied)
                        && d < if target == feet { PET_NEAR() } else { 1.2 }
                        && level_diff < 1.5
                    {
                        break 'decide (Vec3::ZERO, 0.0);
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
                    // A flyer goes straight for the target through the air, no path, no leap (`fly`).
                    if form.flies {
                        dog.path.clear();
                        dog.search = None;
                        break 'decide (to.normalize_or_zero(), chase_speed * FLY_PACE);
                    }
                    // Close to the player on open ground: half of the approaches end in a leap at the face
                    // (an enemy's only: a friend called to the player never leaps at it).
                    if direct
                        && role == Role::Enemy
                        && !rallied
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

                    // A climber goes straight for a target above it (up the wall in its way) or below it
                    // (down over the edge), no path.
                    if form.climbs && d > 0.8 && d < CLIMB_REACH && level_diff > CLIMB_DIFF {
                        dog.path.clear();
                        dog.search = None;
                        if target.y > pos.y {
                            wall_up = Some(target.y);
                        } else {
                            wall_down = true;
                        }
                        break 'decide (to.normalize_or_zero(), chase_speed);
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
        // Scared off by the player's shot: away from the player.
        let (want, speed) = if dog.flee > 0.0 {
            (flat_dir(feet, pos), chase_speed)
        } else {
            (want, speed)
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
                    let until = Instant::now() + SEARCH_TIME;
                    if let Some(path) = explore(&level, pos, &mut rng.0, traits.search(), until) {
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
            let until = Instant::now() + SEARCH_TIME;
            let useful = find_path(&level, pos, target, traits.search(), until).filter(|path| {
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
                    match explore(&level, pos, &mut rng.0, traits.search(), until) {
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
                let apart = SPACING() * form.gap;
                if l > 0.01 && l < apart {
                    want = (want + d / l * (apart - l)).normalize_or_zero();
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
        // A hostile creature bites the player (not when alone), else a foe next to it: a pet, a friend, another
        // player (a quick look now and then).
        if role == Role::Enemy && dog.bite_in <= 0.0 && dog.flee <= 0.0 {
            let k = tuning.get(Knob::DogBite) * form.bite;
            let bite = BITE_DAMAGE() * traits.bite() * k;
            if !alone && !player.dead && flat < bite_range && rise < up && rise > -down {
                dog.bite_in = BITE_EVERY();
                dog.act = Act::bite(feet, bite_range);
                let health = player.max_health();
                player.hurt(bite_by_tier(
                    form.tier,
                    bite,
                    swarm_bite(health) * k,
                    health,
                ));
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
            } else if let Some(&(it, at, group, _, _)) = beings.iter().find(|b| {
                b.0 != me
                    && foe((Group::Creature, Side::Enemy), (b.2, b.3))
                    && Vec2::new(b.1.x - pos.x, b.1.z - pos.z).length() < bite_range
                    && (b.1.y - pos.y).abs() < down
            }) {
                dog.bite_in = BITE_EVERY();
                dog.act = Act::bite(at, bite_range);
                let damage = if form.tier >= 1.0 {
                    KILL
                } else {
                    bite * form.fight
                };
                if group == Group::Creature {
                    bites.push((it, damage, me, pos));
                } else {
                    hits.0.push((it, damage, Attacker::Ent(me)));
                }
                sound.play_pitched(Sfx::Bite, Some(pos), 1.0, form.pitch);
            } else {
                dog.bite_in = BITE_LOOK;
            }
        }
        let mut moving = false;
        // A hostile creature stops at the player to bite; others go where they want.
        let at_player = role == Role::Enemy && enemy.is_none() && flat <= bite_range * 0.8;
        // A climber the wall or the drop ahead stops takes it: up toward a target above, down toward one
        // below, either way when wandering (most of them like walls).
        let wandering = matches!(dog.mode, Mode::Wander { .. }) && dog.tame_roll < WALL_LOVERS;
        let start = if form.climbs
            && dog.climb.is_empty()
            && dog.climb_cd <= 0.0
            && dog.leap.is_none()
            && speed > 0.0
            && want != Vec3::ZERO
            && !at_player
            && (wall_up.is_some() || wall_down || wandering)
            && try_step(&level, pos, want, (speed * dt).max(0.05)).is_none()
        {
            let up = if wall_down {
                None
            } else {
                climb_up(&level, pos, want, speed * dt + 0.5, wall_up)
            };
            up.or_else(|| {
                if wall_up.is_some() {
                    None
                } else {
                    climb_down(&level, pos, want)
                }
            })
        } else {
            None
        };
        if let Some((way, out)) = start {
            dog.climb = way.into();
            dog.wall = out;
        }
        if form.flies {
            // In the air: toward its goal (or where its wish points, at its goal's height); still, it hovers
            // where it is in a fight and else settles on what is under it. A flyer flaps while in the air.
            let goal = match fly_goal {
                Some(t) if speed > 0.0 && want != Vec3::ZERO => {
                    let to = (t - pos).with_y(0.0).normalize_or_zero();
                    if to == Vec3::ZERO || want.dot(to) > 0.7 {
                        t
                    } else {
                        Vec3::new(pos.x + want.x * 6.0, t.y, pos.z + want.z * 6.0)
                    }
                }
                _ if speed > 0.0 && want != Vec3::ZERO => pos + want * 6.0,
                _ if matches!(dog.mode, Mode::Chase { .. }) => pos,
                _ => pos.with_y(f32::MIN),
            };
            dog.cruise.1 -= dt;
            if dog.cruise.1 <= 0.0 {
                dog.cruise = (cruise_height(&level, pos, goal, form.tall), CRUISE_EVERY);
            }
            let flight = fly(&level, pos, goal, speed, dt, dog.cruise.0, dog.bias);
            tf.translation = flight.at;
            dog.aloft = flight.aloft;
            if flight.heading != Vec3::ZERO {
                let yaw = (-flight.heading.x).atan2(-flight.heading.z);
                tf.rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(flight.pitch);
            }
            moving = flight.aloft || flight.at.distance(pos) > 1e-3;
            if moving {
                dog.idle_from = tf.translation;
                dog.idle_t = 0.0;
            }
        } else if !dog.climb.is_empty() {
            // On a wall: it crawls along its climb, nothing else moves it.
            let pace = speed.max(wander_speed) * CLIMB_PACE;
            tf.rotation = crawl(&mut tf.translation, &mut dog.climb, dog.wall, pace * dt);
            moving = true;
            dog.idle_from = tf.translation;
            dog.idle_t = 0.0;
            if dog.climb.is_empty() {
                dog.climb_cd = CLIMB_AGAIN;
                dog.path.clear();
            }
        } else if speed > 0.0 && want != Vec3::ZERO && !at_player {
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
            dog.climb.clear();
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
            // A flyer in the air beats its wings at least as when walking (also hanging in the air).
            let beat = if dog.aloft {
                speed.max(wander_speed)
            } else {
                speed
            };
            dog.gait += dt * beat * 4.0;
            dog.walked += speed * dt;
            let (stride, volume) = if speed > wander_speed {
                (PAW_STRIDE_RUN(), PAW_RUN_VOLUME)
            } else {
                (PAW_STRIDE_WALK(), PAW_WALK_VOLUME)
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
                if form.paws && !dog.aloft {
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
        // A bite lunges at what it bites, a bite taken jerks the body back from the biter (`act_pose`), turned
        // to face the other one; not on a wall or in a leap.
        if let Some(mut act) = dog.act {
            act.t += dt / if act.bite { BITE_ANIM } else { FLINCH_ANIM };
            dog.act = (act.t < 1.0).then_some(act);
            if dog.act.is_some() && dog.climb.is_empty() && dog.leap.is_none() {
                let to = Vec3::new(
                    act.at.x - tf.translation.x,
                    0.0,
                    act.at.z - tf.translation.z,
                );
                let rest = if to.length() > 0.05 {
                    Quat::from_rotation_y((-to.x).atan2(-to.z))
                } else {
                    tf.rotation
                };
                let (fwd, lift, pitch) = act_pose(act.bite, act.t);
                let off = (rest * Vec3::NEG_Z * fwd + Vec3::Y * lift) * act.reach;
                tf.translation += off;
                tf.rotation = rest * Quat::from_rotation_x(pitch);
                dog.posed = Some((off, rest));
            }
        }
    }
    rally.creatures = in_reach;
    // Bites between creatures: hit points off, the attacker remembered, a yelp, killed at 0; the bitten one
    // flinches unless it is biting itself.
    for (foe, damage, by, from) in bites {
        if let Ok((_, mut dog, tf, _, mut body)) = dogs.get_mut(foe)
            && body.hp > 0.0
        {
            if !dog.act.is_some_and(|a| a.bite) {
                dog.act = Some(Act {
                    bite: false,
                    t: 0.0,
                    at: from,
                    reach: (BITE_RANGE() + dog.form.reach).max(0.3),
                });
            }
            body.hp -= damage;
            body.hurt_by = Some(Attacker::Ent(by));
            sound.play(Sfx::Yelp, Some(tf.translation), 0.6);
            if body.hp <= 0.0 {
                commands.entity(foe).insert(Killed::default());
            }
        }
    }
}

/// What a creature knows when it chooses its foe: what it is, itself, where it and the player are, whether
/// the player lives, how far it sees, the attacker of its pack (a neutral one), everything alive, what hunts
/// the player near it, and whether it sees a place.
struct Chooser<'a> {
    role: Role,
    me: Entity,
    pos: Vec3,
    feet: Vec3,
    player_alive: bool,
    sight: f32,
    grudge: Option<Entity>,
    beings: &'a [(Entity, Vec3, Group, Side, bool)],
    attackers: &'a [(Entity, Vec3)],
    sees: &'a dyn Fn(Vec3) -> bool,
}

/// The foe a creature fights now: a neutral one only its pack's attacker; a friend the nearest attacker of the
/// player when the player is in trouble and it is within `HELP_RANGE`, else the nearest enemy it sees; an
/// enemy the nearest friend it sees when that is nearer than the player. None: it lives its own life (an
/// enemy hunts the player).
fn choose_foe(c: &Chooser) -> Option<Entity> {
    if let Some(attacker) = c.grudge {
        return Some(attacker);
    }
    match c.role {
        Role::Neutral | Role::Pet => None,
        Role::Friend => {
            if c.pos.distance(c.feet) < HELP_RANGE
                && let Some(a) = c
                    .attackers
                    .iter()
                    .min_by(|a, b| a.1.distance(c.pos).total_cmp(&b.1.distance(c.pos)))
            {
                return Some(a.0);
            }
            seen_foe(c, f32::MAX)
        }
        Role::Enemy => {
            let player = if c.player_alive {
                c.pos.distance(c.feet)
            } else {
                f32::MAX
            };
            seen_foe(c, player)
        }
    }
}

/// The nearest foe of a creature it sees within its sight and nearer than `limit` (nothing far above or
/// below); of the three nearest the first in view. An enemy goes only
/// for the player's friends: other enemies (enemy players) it bites only when they stand next to it, as
/// before.
fn seen_foe(c: &Chooser, limit: f32) -> Option<Entity> {
    let me = (Group::Creature, c.role.side());
    let mut near: Vec<(Entity, Vec3, f32)> = c
        .beings
        .iter()
        .filter(|b| {
            b.0 != c.me && foe(me, (b.2, b.3)) && (c.role != Role::Enemy || b.3 == Side::Friend)
        })
        .map(|b| (b.0, b.1, b.1.distance(c.pos)))
        .filter(|(_, p, d)| *d < c.sight.min(limit) && (p.y - c.pos.y).abs() < FOE_LEVEL)
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    near.iter()
        .take(3)
        .find(|(_, p, _)| (c.sees)(*p))
        .map(|f| f.0)
}

/// Seconds after its death a creature's body starts sinking into the ground.
pub(crate) const SINK_AFTER: f32 = 2.0;

/// Falls on its side, lies, sinks, removed. Killed on a wall or in the air it drops to the ground first
/// (`destruction::fall_in`).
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
        if k.t > SINK_AFTER {
            tf.translation.y -= 0.2 * time.delta_secs();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body remembered in the street comes back right there; one whose place a rebuilt chunk filled with a
    /// wall comes back on the middle of the nearest street, out of the wall.
    #[test]
    fn the_remembered_come_back_clear_of_walls() {
        let level = crate::level::test_world(11, 1, &crate::level::City::default());
        let street = Vec3::new(30.0, 0.0, 45.0);
        let street = Vec3::new(street.x, ground(&level, street, 0.5).unwrap(), street.z);
        assert_eq!(return_spot(&level, street, RETURN_ROOM), Some(street));
        let on_line = |v: f32| ((v / PITCH).round() * PITCH - v).abs() < 0.51;
        let walls: Vec<Aabb> = level
            .boxes_in(Vec3::new(-60.0, -1.0, -60.0), Vec3::new(120.0, 3.0, 120.0))
            .into_iter()
            .filter(|b| {
                let size = b.max - b.min;
                b.min.y < 0.5
                    && b.max.y > 2.5
                    && (size.x < 0.8) != (size.z < 0.8)
                    && size.x.max(size.z) > 3.0
            })
            .collect();
        assert!(walls.len() > 10, "{} walls", walls.len());
        for w in walls.iter().take(40) {
            let mid = (w.min + w.max) * 0.5;
            let at = Vec3::new(mid.x, w.min.y.max(0.0), mid.z);
            let p = return_spot(&level, at, RETURN_ROOM).expect("a place");
            let inside = p.x > w.min.x && p.x < w.max.x && p.z > w.min.z && p.z < w.max.z;
            assert!(!inside, "{at} came back in its wall at {p}");
            assert!(
                on_line(p.x) || on_line(p.z),
                "{at} came back off the street at {p}"
            );
        }
    }

    /// New packs and players keep away from the crowd: of a few street places the one farthest from the bodies
    /// about, so on average far farther from them than a plain street place.
    #[test]
    fn spawns_spread_from_the_bodies_about() {
        let level = crate::level::test_world(5, 2, &crate::level::City::default());
        let eye = Vec3::new(30.0, 1.6, 30.0);
        let crowd = [Vec3::new(110.0, 0.0, 30.0)];
        let mut rng = Rng(9);
        let mean = |spots: Vec<Vec3>| {
            assert!(spots.len() > 20, "{} spots", spots.len());
            spots.iter().map(|p| p.distance(crowd[0])).sum::<f32>() / spots.len() as f32
        };
        let plain = mean(
            (0..40)
                .filter_map(|_| street_spot(&level, eye, &mut rng, (60.0, 140.0)))
                .map(|s| s.0)
                .collect(),
        );
        let spread = mean(
            (0..40)
                .filter_map(|_| spread_spot(&level, eye, &mut rng, (60.0, 140.0), &crowd))
                .map(|s| s.0)
                .collect(),
        );
        assert!(
            spread > plain + 30.0,
            "spread {spread:.0} m, plain {plain:.0} m"
        );
    }

    /// A bite starts and ends where the creature stands, rears back with the head up first, strikes past
    /// where it stood with the head down; a flinch jerks back with the head up.
    #[test]
    fn bite_lunges_and_flinch_jerks_back() {
        for bite in [true, false] {
            for t in [0.0, 1.0] {
                let (f, l, p) = act_pose(bite, t);
                assert!(
                    f.abs() < 1e-4 && l.abs() < 1e-4 && p.abs() < 1e-4,
                    "{bite} {t}"
                );
            }
        }
        let (back, _, up) = act_pose(true, 0.3);
        assert!(back < -0.2 && up > 0.2);
        let (strike, lift, down) = act_pose(true, 0.5);
        assert!(strike > 0.95 && lift > 0.1 && down < -0.3);
        let (away, _, up) = act_pose(false, 0.5);
        assert!(away < -0.3 && up > 0.15);
    }

    /// Size tiers: a creature of size 1 as designed; a mini one dies from any hit and a swarm of
    /// `MINI_SWARM` kills the player in `MINI_KILL` s; a huge one has `HUGE_HEALTH` times the health and one
    /// bite kills; between them on a log scale. Big ones come in small packs, the biggest alone, small ones in
    /// swarms; a pack keeps apart by its size; small ones are fast, big ones slow.
    #[test]
    fn size_tiers() {
        assert_eq!(tier(1.0), 0.0);
        assert_eq!((tier(0.3), tier(0.05)), (-1.0, -1.0));
        assert_eq!((tier(3.0), tier(30.0)), (1.0, 1.0));
        let (small, big) = (tier(0.6), tier(2.0));
        assert!(-1.0 < small && small < 0.0 && 0.0 < big && big < 1.0);
        assert!((health_by_tier(0.0) - 1.0).abs() < 1e-6);
        assert!((health_by_tier(1.0) - 10.0).abs() < 1e-4);
        let (h_small, h_big) = (health_by_tier(small), health_by_tier(big));
        assert!(MINI_HEALTH() < h_small && h_small < 1.0 && 1.0 < h_big && h_big < 10.0);
        // The toughest mini creature (most health, strongest, at night) still dies from a hit of 1.
        let toughest = HEALTH().1 * STRENGTH().1 * 1.2 * health_by_tier(-1.0);
        assert!(toughest < 1.0, "{toughest}");
        // Bites on the player: a dog's as designed, a mini one's a swarm's share, a huge one's a kill.
        let (dog, swarm, kill) = (12.0, swarm_bite(100.0), 100.0);
        assert!((bite_by_tier(0.0, dog, swarm, kill) - dog).abs() < 1e-4);
        assert!((bite_by_tier(-1.0, dog, swarm, kill) - swarm).abs() < 1e-6);
        assert!(bite_by_tier(1.0, dog, swarm, kill) >= kill);
        assert_eq!(
            bite_by_tier(1.0, 0.0, swarm, kill),
            0.0,
            "no bite stays none"
        );
        let mid = bite_by_tier(big, dog, swarm, kill);
        assert!(dog < mid && mid < kill, "{mid}");
        let killed = swarm * MINI_SWARM() * MINI_KILL() / BITE_EVERY();
        assert!(
            (killed - 100.0).abs() < 0.01,
            "a swarm kills in MINI_KILL: {killed}"
        );
        // Packs: more of small ones (a swarm at most), fewer of big ones, a colossal one alone.
        assert_eq!(pack_by_size(3, 1.0), 3);
        assert_eq!(pack_by_size(3, 0.1), 30);
        assert_eq!(pack_by_size(6, 0.1), 30, "a swarm at most");
        assert_eq!(pack_by_size(3, 0.3), 10);
        assert_eq!(pack_by_size(3, 2.0), 2);
        assert_eq!(pack_by_size(3, 3.0), 1);
        assert_eq!(pack_by_size(6, 8.0), 1, "colossal alone");
        assert!(speed_by_bulk(4.0) < 0.6 && speed_by_bulk(0.25) > 1.9);
        let e = creatures::Body::preset(creatures::Species::Dog).extent();
        let gap = pack_gap(&e, 1.0);
        assert!((0.8..1.3).contains(&gap), "{gap}");
        assert!((pack_gap(&e, 0.1) - gap * 0.1).abs() < 1e-3);
        assert!(pack_gap(&e, 8.0) > 6.0);
    }

    /// A flyer on the street flies to the middle of a 4-storey roof: it rises over the street on its way,
    /// climbs over the wall instead of into it, and lands on the roof; from there it flies down to a street
    /// spot on the other side, over the building, never through it, and lands there.
    #[test]
    fn flyers_rise_to_roofs_and_come_down() {
        let boxes = crate::level::test_building(4);
        let level = crate::level::test_level(&boxes);
        let roof_goal = Vec3::new(9.0, level.top(9.0, 8.0).unwrap(), 8.0);
        assert!(roof_goal.y > 3.0 * crate::level::FH, "{roof_goal}");
        let run = |from: Vec3, goal: Vec3| {
            let (mut pos, mut highest, mut cruise) = (from, from.y, (0.0, 0.0));
            for _ in 0..60 * 30 {
                cruise.1 -= 1.0 / 60.0;
                if cruise.1 <= 0.0 {
                    cruise = (cruise_height(&level, pos, goal, 1.0), CRUISE_EVERY);
                }
                let f = fly(&level, pos, goal, 6.0, 1.0 / 60.0, cruise.0, 1.0);
                assert!(
                    !level.blocked(pos + Vec3::Y * 0.4, f.at + Vec3::Y * 0.4),
                    "through a wall at {pos}"
                );
                pos = f.at;
                highest = highest.max(pos.y);
                if pos.distance(goal) < 0.3 && !f.aloft {
                    return (pos, highest);
                }
            }
            panic!("never got from {from} to {goal}: at {pos}");
        };
        let (on_roof, high) = run(Vec3::new(9.0, 0.0, -15.0), roof_goal);
        assert!(on_roof.y > 3.0 * crate::level::FH, "{on_roof}");
        assert!(high >= roof_goal.y, "{high}");
        let street = Vec3::new(9.0, 0.0, 30.0);
        let (down, high) = run(on_roof, street);
        assert!(down.y.abs() < 0.1, "{down}");
        assert!(
            high > roof_goal.y,
            "it must rise over the roof's parapet first: {high}"
        );
    }

    /// A wandering flyer rests mostly on rooftops near its pack.
    #[test]
    fn perches_are_mostly_roofs() {
        let boxes = crate::level::test_building(4);
        let level = crate::level::test_level(&boxes);
        let mut rng = crate::level::Rng(5);
        let home = Vec3::new(9.0, 0.0, -12.0);
        let roofs = (0..100)
            .filter_map(|_| pick_perch(&level, home, &mut rng))
            .filter(|p| p.y > 2.5)
            .count();
        assert!(roofs > 40, "{roofs} of 100 on roofs");
    }

    /// A climber goes up a building's wall to its roof (past the windows when the roof is wanted), crawls
    /// nose up on the way, and comes down over the edge to the street.
    #[test]
    fn climbers_go_up_and_down_walls() {
        let boxes = crate::level::test_building(3);
        let level = crate::level::test_level(&boxes);
        let roof = 3.0 * crate::level::FH;
        let mut up = 0;
        for x in [2.5, 5.0, 13.0, 15.5] {
            let Some((way, out)) =
                climb_up(&level, Vec3::new(x, 0.0, -2.0), Vec3::Z, 2.5, Some(roof))
            else {
                continue;
            };
            up += 1;
            assert!(out.z < -0.9, "{out}");
            let end = *way.last().unwrap();
            assert!(end.y > roof - 0.5 && end.y < roof + 1.6, "{x}: {way:?}");
            assert!(end.z > 0.0, "{x}: onto the roof {way:?}");
            let mut pos = Vec3::new(x, 0.0, -2.0);
            let mut way: VecDeque<Vec3> = way.into();
            let pose = crawl(&mut pos, &mut way, out, 2.5);
            assert!((pose * Vec3::NEG_Z).y > 0.9, "nose up");
            assert!((pose * Vec3::Y).z < -0.9, "back away from the wall");
            while !way.is_empty() {
                crawl(&mut pos, &mut way, out, 0.5);
            }
            assert_eq!(pos, end);
        }
        assert!(up >= 2, "{up} of 4 climbs up");
        // Nothing ahead: no climb.
        assert!(climb_up(&level, Vec3::new(9.0, 0.0, -10.0), Vec3::NEG_Z, 2.5, None).is_none());
        // Down from the roof over its edge to the street (away from the stairwell's opening).
        let mut down = 0;
        for x in [9.0, 11.0, 13.0, 15.5] {
            let Some((way, out)) = climb_down(&level, Vec3::new(x, roof, 1.2), Vec3::NEG_Z) else {
                continue;
            };
            down += 1;
            let end = *way.last().unwrap();
            assert!(end.y.abs() < 0.2 && end.z < 0.0, "{x}: {way:?}");
            let mut pos = Vec3::new(x, roof, 1.2);
            let mut way: VecDeque<Vec3> = way.into();
            let mut nose_down = false;
            while !way.is_empty() {
                let pose = crawl(&mut pos, &mut way, out, 0.3);
                nose_down |= (pose * Vec3::NEG_Z).y < -0.9;
            }
            assert!(nose_down);
        }
        assert!(down >= 2, "{down} of 4 climbs down");
        // On open ground there is no edge to climb down.
        assert!(climb_down(&level, Vec3::new(9.0, 0.0, -10.0), Vec3::NEG_Z).is_none());
    }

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
        let path = path_over(boxes, from, to, reach, (SEARCH_NODES(), None)).expect("a path");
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
            (SEARCH_NODES(), None),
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

    /// From the street up to the top of a stepped building (in through its door, up past its setbacks), of
    /// one on stilts (under its open ground floor, into its core) and of a pyramid and a ruin.
    #[test]
    fn path_up_every_style() {
        use crate::form::{Roof, Style};
        for style in [Style::Stepped, Style::Stilts, Style::Pyramid, Style::Ruin] {
            let t = crate::level::test_styled(style, Roof::Flat, 4);
            assert_walkable(&t.boxes, Vec3::new(-6.0, 0.0, 8.0), t.top);
        }
    }

    /// `ground_under` finds what a ray straight down finds (`ray_box`), over the boxes of a chunk of towers.
    #[test]
    fn ground_under_is_a_ray_down() {
        let boxes = crate::level::test_tower_chunk(3);
        let mut r = Rng(5);
        for _ in 0..3000 {
            let top = Vec3::new(r.range(0.0, 60.0), r.range(-2.0, 60.0), r.range(0.0, 60.0));
            let range = r.range(0.5, 6.0);
            let ray = boxes
                .iter()
                .filter_map(|b| crate::level::ray_box(top, Vec3::NEG_Y, range, b))
                .map(|h| top.y - h.0)
                .max_by(f32::total_cmp);
            let g = ground_under(&boxes, top, range);
            assert_eq!(ray.is_some(), g.is_some(), "{top} {range}");
            if let (Some(a), Some(b)) = (ray, g) {
                assert!((a - b).abs() < 1e-4, "{a} {b}");
            }
        }
    }

    /// A full search (every node used: the target hangs in the air over a chunk of towers) stays cheap, as
    /// one runs nearly every frame while many creatures hunt (printed; before the steps and jumps took only
    /// the boxes they may meet it took 90-540 ms, which held a scripted run at 9 fps with thirty rats), and a
    /// search given `SEARCH_TIME` ends in about that time with the nearest place it reached.
    #[test]
    fn full_search_is_cheap() {
        let mut worst = 0.0f32;
        for seed in [3, 40, 90] {
            let boxes = crate::level::test_tower_chunk(seed);
            let reach = Vec3::new(SEARCH_RADIUS(), SEARCH_HEIGHT(), SEARCH_RADIUS());
            let (from, to) = (Vec3::new(2.0, 0.0, 2.0), Vec3::new(30.0, 80.0, 30.0));
            let start = Instant::now();
            let path = path_over(&boxes, from, to, reach, (SEARCH_NODES(), None));
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            let start = Instant::now();
            let cut = path_over(
                &boxes,
                from,
                to,
                reach,
                (SEARCH_NODES(), Some(start + SEARCH_TIME)),
            );
            let cut_ms = start.elapsed().as_secs_f32() * 1000.0;
            println!(
                "full search over {} boxes: {ms:.1} ms, {} waypoints; cut short: {cut_ms:.1} ms, {} waypoints",
                boxes.len(),
                path.map_or(0, |p| p.len()),
                cut.as_ref().map_or(0, |p| p.len()),
            );
            assert!(cut.is_some_and(|p| !p.is_empty()));
            // On a machine busy with another game the times are only printed.
            assert!(
                !crate::script::times_count() || cut_ms < SEARCH_TIME.as_secs_f32() * 1000.0 + 6.0,
                "{cut_ms} ms"
            );
            worst = worst.max(ms);
        }
        assert!(!crate::script::times_count() || worst < 250.0, "{worst} ms");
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
        assert_eq!(orders.spawn_as("dog", 30, None), 30);
        orders.room = 7;
        assert_eq!(orders.spawn_as("dog", 30, None), 7);
        assert_eq!(orders.spawn_as("dog", 30, None), 0);
        assert_eq!(orders.list.len(), 2);
    }

    /// Creatures called at once come by their kind's shares, whatever the seed: ten spiders half friends are
    /// five of each, a third friends of nine three; the rolls stay in 0..1 and are not in row order.
    #[test]
    fn called_creatures_come_by_shares() {
        let half = Sides::new(1.0, 0.0, 1.0).unwrap();
        let third = Sides::new(2.0, 0.0, 1.0).unwrap();
        for seed in 0..200 {
            let mut rng = Rng(seed);
            let rolls = side_rolls(10, &mut rng);
            assert_eq!(rolls.len(), 10);
            assert!(rolls.iter().all(|r| (0.0..1.0).contains(r)));
            let friends = rolls
                .iter()
                .filter(|r| half.pick(**r) == Side::Friend)
                .count();
            assert_eq!(friends, 5, "seed {seed}");
            let rolls = side_rolls(9, &mut rng);
            let friends = rolls
                .iter()
                .filter(|r| third.pick(**r) == Side::Friend)
                .count();
            assert_eq!(friends, 3, "seed {seed}");
        }
        let mut rng = Rng(7);
        let rolls = side_rolls(10, &mut rng);
        assert!(rolls.windows(2).any(|w| w[0] > w[1]));
        assert!(side_rolls(0, &mut rng).is_empty());
    }

    /// A call for the friends counts the friends ordered but not made yet (a mixed kind by its share) and
    /// makes them answer it; a side wish turns those called with a side of their own.
    #[test]
    fn orders_answer_the_call() {
        let mut orders = Orders::default();
        let mut bear = creatures::Kind::named("bear", creatures::Species::Bear);
        bear.sides = Sides::new(1.0, 0.0, 1.0).unwrap();
        orders.spawn_as("bear", 3, Some(Side::Friend));
        orders.spawn_as("rat", 5, Some(Side::Enemy));
        orders.spawn_as("bear", 4, None);
        assert_eq!(orders.rally_ordered(std::slice::from_ref(&bear)), 5);
        assert!(
            orders
                .list
                .iter()
                .all(|o| matches!(o, Order::Spawn(_, _, _, true)))
        );
        orders.called = vec![("bear".into(), Side::Friend)];
        assert_eq!(orders.called_sides("bear"), vec![Side::Friend]);
        assert!(orders.called_sides("rat").is_empty());
        orders.turn("bear");
        assert_eq!(orders.turned, vec!["bear".to_string()]);
    }

    /// A death takes only the enemies: friends and neutrals, called or not, outlive it; the grace after a
    /// spawn takes every one neither called nor a friend, packs off every one not called.
    #[test]
    fn a_death_keeps_the_players_army() {
        use Side::{Enemy, Friend, Neutral};
        // (dead, grace, packs off, called, side) -> gone
        let cases = [
            (
                (true, true, false, true, Friend),
                false,
                "a called friend stays at a death",
            ),
            (
                (true, true, false, false, Friend),
                false,
                "a friendly pack stays at a death",
            ),
            (
                (true, true, false, true, Neutral),
                false,
                "called neutrals stay at a death",
            ),
            (
                (true, true, false, true, Enemy),
                true,
                "called enemies go at a death",
            ),
            (
                (false, true, false, false, Enemy),
                true,
                "enemies go in the grace",
            ),
            (
                (false, true, false, false, Neutral),
                true,
                "neutral packs go in the grace",
            ),
            (
                (false, true, false, true, Enemy),
                false,
                "called ones stay in the grace",
            ),
            (
                (false, true, false, false, Friend),
                false,
                "friends stay in the grace",
            ),
            (
                (false, false, true, false, Friend),
                true,
                "packs off: every one not called goes",
            ),
            (
                (false, false, false, false, Enemy),
                false,
                "no quiet time: nobody goes",
            ),
        ];
        for ((dead, grace, off, called, side), gone, what) in cases {
            assert_eq!(quiet_gone(dead, grace, off, called, side), gone, "{what}");
        }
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

    /// A creature's side: its pack's roll of its kind's sides; the tame share makes that share of the
    /// enemies neutral (never a friend); a called side wins over both; provoked is an enemy.
    #[test]
    fn tame_share_on_top_of_sides() {
        let mix = Sides::new(1.0, 0.0, 1.0).unwrap();
        assert_eq!(
            creature_side(Sides::ENEMY, 0.3, None, 0.9, 0.0, false),
            Side::Enemy
        );
        assert_eq!(
            creature_side(Sides::ENEMY, 0.3, None, 0.2, 0.5, false),
            Side::Neutral
        );
        assert_eq!(
            creature_side(Sides::ENEMY, 0.3, None, 0.7, 0.5, false),
            Side::Enemy
        );
        assert_eq!(
            creature_side(mix, 0.2, None, 0.1, 0.5, false),
            Side::Neutral
        );
        assert_eq!(creature_side(mix, 0.8, None, 0.1, 1.0, false), Side::Friend);
        let friends = Sides::pure(Side::Friend);
        assert_eq!(
            creature_side(friends, 0.5, None, 0.0, 1.0, false),
            Side::Friend
        );
        assert_eq!(
            creature_side(Sides::ENEMY, 0.5, Some(Side::Friend), 0.0, 1.0, false),
            Side::Friend
        );
        assert_eq!(
            creature_side(friends, 0.5, None, 0.0, 0.0, true),
            Side::Enemy
        );
        assert_eq!(
            creature_side(friends, 0.5, Some(Side::Neutral), 0.0, 0.0, true),
            Side::Enemy
        );
    }

    /// Foes: a friend takes on the nearest enemy it sees, the attackers of
    /// the player first when it is near the player; an enemy a friend only when that is nearer than the
    /// player; a neutral only its attacker; nothing it does not see.
    #[test]
    fn foes_chosen() {
        let e = |n: u32| Entity::from_raw_u32(n).unwrap();
        let at = |x: f32| Vec3::new(x, 0.0, 0.0);
        let beings = vec![
            (e(1), at(10.0), Group::Creature, Side::Enemy, false),
            (e(2), at(2.0), Group::Creature, Side::Neutral, false),
            (e(3), at(-8.0), Group::Creature, Side::Enemy, false),
            (e(4), at(-28.0), Group::Creature, Side::Enemy, false),
            (e(5), at(6.0), Group::Creature, Side::Friend, false),
            (e(6), at(-12.0), Group::Player, Side::Enemy, true),
            (e(9), at(0.0), Group::Creature, Side::Friend, false),
        ];
        let all = |_: Vec3| true;
        let base = Chooser {
            role: Role::Friend,
            me: e(9),
            pos: Vec3::ZERO,
            feet: at(200.0),
            player_alive: true,
            sight: 30.0,
            grudge: None,
            beings: &beings,
            attackers: &[],
            sees: &all,
        };
        // A friend far from the player: the nearest enemy in view (the one at 8 m), not the neutral.
        assert_eq!(choose_foe(&base), Some(e(3)));
        // Not seeing that one, the next one.
        let not_it = |p: Vec3| p.x > -9.0 && p.x != -8.0;
        assert_eq!(
            choose_foe(&Chooser {
                sees: &not_it,
                ..base
            }),
            Some(e(1))
        );
        // The player in trouble near by: its attacker first, also out of sight.
        let attackers = [(e(6), at(-12.0))];
        let near_player = Chooser {
            feet: at(20.0),
            attackers: &attackers,
            ..base
        };
        assert_eq!(choose_foe(&near_player), Some(e(6)));
        // Seeing nothing: no foe.
        let none = |_: Vec3| false;
        assert_eq!(
            choose_foe(&Chooser {
                sees: &none,
                ..base
            }),
            None
        );
        // An enemy: the friend at 6 m when the player is farther, else the player.
        let enemy = Chooser {
            role: Role::Enemy,
            me: e(1),
            pos: at(10.0),
            feet: at(40.0),
            ..base
        };
        assert_eq!(choose_foe(&enemy), Some(e(5)));
        assert_eq!(
            choose_foe(&Chooser {
                feet: at(12.0),
                ..enemy
            }),
            None
        );
        // An enemy never goes for an enemy player it sees, nearer than the player or not (it bites one only
        // next to it, as before); with no friend about it keeps to the player.
        let enemies_only = |p: Vec3| p.x != 6.0 && p.x != 0.0;
        assert_eq!(
            choose_foe(&Chooser {
                pos: at(-10.0),
                sees: &enemies_only,
                ..enemy
            }),
            None
        );
        // A neutral one fights only its pack's attacker.
        let neutral = Chooser {
            role: Role::Neutral,
            me: e(2),
            pos: at(2.0),
            ..base
        };
        assert_eq!(choose_foe(&neutral), None);
        assert_eq!(
            choose_foe(&Chooser {
                grudge: Some(e(6)),
                ..neutral
            }),
            Some(e(6))
        );
    }
}
