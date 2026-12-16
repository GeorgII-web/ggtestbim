//! Other players ("rivals"): armed people who play the game as the player does. Each has a sidearm (a
//! magazine, endless reloads), a rope, a role in its team (`tactics::Role`: soldier, tank, medic, sniper,
//! scout, shown by a mark on the body) and its own random traits (aim, speed, smartness, health, each by its
//! role); most are born with a weapon of their own (`arm`: one of the role's, sometimes a generated one) with
//! a few magazines in reserve: run dry, they fire the sidearm and go for ammo boxes. Medics heal the hurt of
//! their side near them (a friendly one the player too); they shout what happens to them (`callouts`:
//! "Contact!", "Surrender!", "Reloading!", a friend's "Enemy to the north, 125 meters!"); two side rolls make it
//! neutral (below the `RivalNeutral` share: minds its own business, grey jacket), else an enemy (below the
//! `RivalEnemy` share: hunts the player, red jacket) or a friend (fights for the player, blue jacket; with
//! friendly fire off the player's bullets pass it). Its side shows on its armband and gloves: green a
//! friend, yellow neutral, red an enemy. The sides are read live (`rival_side`), so a changed
//! share turns rivals over. Whom a rival shoots is `targets::foe` (enemies and friends fight each other,
//! enemy players also shoot creatures, nobody shoots neutrals); a friend takes on the hostile
//! creatures that hunt the player first. A neutral one shoots only what attacked it (a grudge for `GRUDGE`
//! s); shot by the player, it and the neutral players within `PROVOKE_NEAR` turn enemies for good (with
//! `provoke` off they run for cover). A friend minds the player's hits (`targets::Temper`): it shouts "Check
//! your fire!" and, fed up, "Traitor!" and turns the same way.
//! Tactics (`tactics`): each weighs its side's power near it against the foes' (`stance`): too weak, or
//! nothing to gain, it avoids the fight (hides in a building or behind walls, holds fire unless the foe
//! comes within `HIDE_SHOOT`); hit in the open it ducks into cover (else back and aside) for
//! `tactics::DUCK_TIME`, then fires again from cover or moving sideways. Whom it shoots first is
//! `tactics::priority`: what hit it last (`payback`), the player only when angry at it (the player hurt it
//! or its band: `anger`, `tactics::ANGER` s; a plain enemy minds its own business), one carrying artifacts,
//! what is close. Only angry enemies hunt the player and form the squad.
//! What they do (`think`, every `THINK` s, a goal by priority):
//! - badly hurt with a threat in sight: flee to a spot hidden from it (window, corner), crouch, heal;
//! - a fight it avoids: hide from the foe;
//! - in the enemy squad: the squad's order (`plan_squad`: surround the player from evenly spread slots at a
//!   ring that closes in, siege when the player is indoors (one breaches, the rest hold the ring), regroup
//!   when the squad is beaten; a gang of `RIVALS_DEMOLISH_SQUAD` or more that laid siege for
//!   `RIVALS_DEMOLISH_AFTER` s brings the building down instead: the watch warns the player, the squad
//!   clears out `tactics::DEMOLISH_CLEAR` m beyond the walls and the charge goes off when all are out
//!   (`tactics::DEMOLISH_CLEAR_TIME` s at most), at most once in `RIVALS_DEMOLISH_GAP` s; it is called off
//!   when the player gets out first) - they share where the player was last seen;
//! - aimed at by the player: after a moment it gets off the line of fire (down behind its cover, into
//!   cover, else sideways); a band that lost a mate or is worn down falls back together to regroup;
//! - a medic: to the nearest hurt one of its side when no foe is close;
//! - a target in sight (hostile creatures, rivals of the other side, the player for enemies):
//!   fight it from a post (`Goal::Peek`): a place that sees the target next to one hidden from it (behind a
//!   wall, a parapet or a tree); it waits hidden, steps out for a few shots and hides again, keeping
//!   `tactics::MATE_GAP` from its mates; only with no post or cover it side-steps across the line of fire;
//!   a sniper from far off and high, backing away out of sight from a foe that comes close and firing its
//!   sidearm at one that is close; reloading in the open it ducks behind a wall;
//! - at night (`RivalHide` share): hide in a building at a window, crouched, shooting only what comes close;
//! - a band mate fights: go round its target (`tactics::flank`);
//! - an angry enemy that knows where the player was: hunt there; a friend far from the player: follow;
//! - in a band that saw the player lately: watch that place from cover near its band place;
//! - something worth taking near by (`prize_worth`: god mode, a health pack when hurt, an ammo box when its
//!   own weapon runs low, a better weapon than its own, a jetpack, artifacts; friends only artifacts near
//!   the player, health packs and ammo boxes they need): go and take it. A taken weapon
//!   arms it (`Rival::weapon`), god mode keeps its health out of reach for `supplies::GOD` s, a jetpack flies
//!   it where a rope would take it (`JET_SPEED`). Fallen, all it carried falls out round the body (`die`,
//!   `drops`): artifacts, the weapon it took, an ammo box (its sidearm stays), the jetpack;
//! - else wander, now and then to a roof.
//!   They walk on the level like the dogs (`dogs::step_toward`, paths by `dogs::find_path` with jumps through
//!   windows and over parapets) and throw a rope when a path does not get them up to where they want (another
//!   roof, a ledge): tied at the surface the line hits, they hang on it and move along it, then stand on top.
//!   Shots: a reaction time once a target is in sight, then a shot every `FIRE_GAP`; the hit chance falls with
//!   distance and is lower against a running, jumping or crouching player; a tracer shows every shot; shots
//!   are heard by dogs (`Noises`). Creatures that are its foes bite it (`dogs`).
//!   Every number the player can change is a `tuning::Knob` (count, enemy share, aim, damage, health, speed,
//!   smartness, teamwork share, ropes, night hiding, size: 0.5-3 times the body, its hit box, its eyes' and its
//!   gun's height, read live every frame).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::artifacts::Artifact;
use crate::callouts::Call;
use crate::calls::{Calls, Thing};
use crate::daylight::{DayTime, sun_height};
use crate::dogs::{
    RETURN_GAP, RETURN_ROOM, SEARCH_TIME, Waypoint, clear_way, find_path, ground, return_spot,
    spread_spot, step_toward,
};
use crate::flashlight::Exposure;
use crate::level::{Level, Rng, Spot, SpotKind, TreeTrunks, WorldCut};
use crate::player::{Motion, Player, PlayerSet};
use crate::sound::{HEAR_SHOT, Noises, Sfx, SoundQueue};
use crate::tactics::{Role, Stance};
use crate::targets::{
    Attacker, Blip, Group, Killed, Kind, Mood, RALLY_NEAR, RALLY_RANGE, RALLY_TIME, Rally,
    Reaction, Shootable, Side, Sided, Temper, effective, foe, hit_by_player,
};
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
                away: VecDeque::new(),
            })
            .add_systems(Startup, setup_rivals)
            .add_systems(
                Update,
                (
                    collect_spots,
                    spawn_rivals,
                    take_strikes,
                    answer_deeds.after(crate::deeds::note_deeds),
                    plan_squad,
                    share_in_bands.after(crate::bands::plan_bands),
                    think,
                    effects,
                    die,
                )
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
/// How long a neutral player shoots at what attacked it, how far the neutral players near one the player shot
/// turn against the player too, how long one runs for cover when provoking is off.
/// A friend picks up an artifact this near it (and near the player).
const FRIEND_PICKUP: f32 = 20.0;
const GRUDGE: f32 = 20.0;
const PROVOKE_NEAR: f32 = 40.0;
const SCARED: f32 = 8.0;
/// Magazines in an ammo box a rival takes for its own weapon.
const AMMO_BOX: u32 = 3;
/// The share of born rivals that carry one of the weapon generator's weapons (`arm`).
const RANDOM_ARMS: f32 = 0.3;
/// A band member that saw the player within `WATCH_FRESH` s and `WATCH_NEAR` m watches that place from cover
/// near its place in the band instead of walking in the column.
const WATCH_FRESH: f32 = 20.0;
const WATCH_NEAR: f32 = 80.0;
/// Seconds a fall is remembered for the bands near it (`share_in_bands`).
const FELL_MEMORY: f32 = 1.5;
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
/// A squad of at least `DEMOLISH_SQUAD` that laid siege `DEMOLISH_AFTER` s brings the building down, at most
/// once in `DEMOLISH_GAP` s.
#[allow(non_snake_case)]
#[inline]
fn DEMOLISH_AFTER() -> f32 {
    crate::params::get(crate::params::RIVALS_DEMOLISH_AFTER)
}
#[allow(non_snake_case)]
#[inline]
fn DEMOLISH_SQUAD() -> usize {
    crate::params::get(crate::params::RIVALS_DEMOLISH_SQUAD) as usize
}
#[allow(non_snake_case)]
#[inline]
fn DEMOLISH_GAP() -> f32 {
    crate::params::get(crate::params::RIVALS_DEMOLISH_GAP)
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
/// Tracer life.
#[allow(non_snake_case)]
#[inline]
fn TRACER() -> f32 {
    crate::params::get(crate::params::RIVALS_TRACER)
}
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
    /// On the way to take something lying there (an artifact, a supply, a weapon).
    Grab(Entity, Vec3),
    Fight(Vec3),
    Flee(Vec3),
    Hide(Vec3),
    Hunt(Vec3),
    Follow(Vec3),
    Slot(Vec3),
    Breach(Vec3),
    Regroup(Vec3),
    /// Hit in the open: running into cover (or back).
    Duck(Vec3),
    /// A fighting post (`tactics`): where it shoots from, where it hides next to it, and whether it is out
    /// shooting now (else hidden).
    Peek(Vec3, Vec3, bool),
}

impl Goal {
    fn dest(self) -> Vec3 {
        match self {
            Goal::Wander(p)
            | Goal::Grab(_, p)
            | Goal::Fight(p)
            | Goal::Flee(p)
            | Goal::Hide(p)
            | Goal::Hunt(p)
            | Goal::Follow(p)
            | Goal::Slot(p)
            | Goal::Breach(p)
            | Goal::Regroup(p)
            | Goal::Duck(p) => p,
            Goal::Peek(shoot, hide, out) => {
                if out {
                    shoot
                } else {
                    hide
                }
            }
        }
    }
    /// Where a post shoots from (else its place).
    fn dest_out(self) -> Vec3 {
        match self {
            Goal::Peek(shoot, ..) => shoot,
            g => g.dest(),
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
    /// Rolls against the shares: neutral side, enemy side, teamwork, night hiding, rope use.
    neutral_roll: f32,
    side_roll: f32,
    team_roll: f32,
    hide_roll: f32,
    rope_roll: f32,
    /// Its part in the team (`tactics::Role`) and its own health factor (`tactics::health_roll`).
    pub(crate) role: crate::tactics::Role,
    hp_k: f32,
    /// Spare rounds for its own weapon (the sidearm's are endless); `dry`: they ran out, it fires the
    /// sidearm until it finds an ammo box or another weapon.
    reserve: u32,
    dry: bool,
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
    /// Seconds until it may fire an artifact again.
    blast_in: f32,
    ammo: u32,
    reload: Option<f32>,
    crouch: bool,
    pub(crate) artifacts: u32,
    /// Where the player was last seen and when (game seconds).
    knows: Option<(Vec3, f32)>,
    stuck_from: Vec3,
    stuck_t: f32,
    rng: Rng,
    /// Its side now (`rival_side`, an enemy for good once provoked).
    side: Side,
    provoked: bool,
    /// A friend's heat at the player's hits (friendly fire, `targets::Temper`): fed up, it turns on the player.
    temper: Temper,
    /// The side a weapon's effect put it on (a friend ray: friend; a rage ray: enemy), over the shares; a
    /// provoking hit ends it.
    swayed: Option<Side>,
    /// A neutral one's attacker and the seconds it still shoots at it; seconds left running for cover.
    grudge: Option<(Tgt, f32)>,
    scared: f32,
    /// Seconds it still answers the player's call for help (`targets::Rally`): a friend comes and stays near.
    rally: f32,
    /// Seconds it stays angry at the player (`tactics::ANGER`): the player hurt it or a band mate; only an
    /// angry one hunts the player.
    anger: f32,
    /// The last one that hit it and the seconds it still pays that back first (`tactics::PAYBACK`).
    payback: Option<(Tgt, f32)>,
    /// Seconds left running to cover (`Goal::Duck`).
    duck: f32,
    /// Seconds the player's aim has rested on it, how long it takes it to notice (`tactics::AIM_NOTICE`),
    /// seconds before it minds the aim again, and seconds left down behind its cover (`tactics::HUNKER`).
    aimed: f32,
    notice: f32,
    dodge_cool: f32,
    hunker: f32,
    /// The side it side-steps to next when fighting in the open (it alternates, never standing still).
    strafe_left: bool,
    /// Its post's cycle (`Goal::Peek`): seconds left of this phase (hidden: counted once there), shots fired
    /// and wanted this peek, the game time it last saw its target while at the post.
    peek_t: f32,
    peek_shots: u32,
    peek_want: u32,
    fought: f32,
    /// Rounds left in a sniper's sidearm, drawn at a foe within `tactics::SNIPER_PISTOL`.
    side_ammo: u32,
    /// Its band falls back (`share_in_bands`): its place at the rally point and the seconds left; seconds
    /// before its band may fall back again.
    regroup: Option<(Vec3, f32)>,
    regroup_cool: f32,
    /// It avoids the fight in sight (`tactics::Stance::Avoid`): hides and holds fire unless it comes close;
    /// seconds it still lies low where it hid once the foe is out of sight (`tactics::LIE_LOW`).
    avoiding: bool,
    lie_low: f32,
    /// A weapon it took (lying in the streets, dropped by the fallen) and what it makes of its shots; else
    /// the other players' weapon.
    weapon: Option<(crate::arsenal::Found, RivalGun)>,
    /// Seconds left of a god mode supply (nothing hurts it; its health kept in `god_hp`) and of a jetpack (it
    /// flies where a rope would take it).
    god: f32,
    god_hp: f32,
    jet: f32,
    /// What its band fights (`share_in_bands`): the target's place, its place in the band and the band's size
    /// and centre.
    focus: Option<(Vec3, usize, usize, Vec3)>,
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
    neutral: Handle<StandardMaterial>,
    enemy_band: Handle<StandardMaterial>,
    friend_band: Handle<StandardMaterial>,
    neutral_band: Handle<StandardMaterial>,
    rope: Handle<StandardMaterial>,
    tracer: Handle<StandardMaterial>,
    /// Role marks: a medic's white patch and red cross, a tank's helmet and vest, a scout's cap.
    white: Handle<StandardMaterial>,
    cross: Handle<StandardMaterial>,
    helmet: Handle<StandardMaterial>,
    cap: Handle<StandardMaterial>,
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
pub(crate) struct RivalDirector {
    rng: Rng,
    spawn_in: f32,
    epoch: u32,
    /// The other players the player left far behind, oldest first (at most `AWAY_MOST`): each as it was
    /// (`kept`), back at its place when the player is near again (`spawn_rivals`).
    away: VecDeque<Rival>,
}

impl RivalDirector {
    /// How many other players are remembered (`script` counts them).
    pub(crate) fn away(&self) -> usize {
        self.away.len()
    }
}

/// The most other players remembered at once; the oldest are forgotten first.
const AWAY_MOST: usize = 100;

/// The enemy squad's plan.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Plan {
    #[default]
    None,
    Surround,
    Siege,
    Regroup,
    Demolish,
}

impl Plan {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Plan::None => "none",
            Plan::Surround => "surround",
            Plan::Siege => "siege",
            Plan::Regroup => "regroup",
            Plan::Demolish => "demolish",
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
    /// Seconds the squad has laid siege to the player's building without a break.
    siege_for: f32,
    /// The building it brings down now, and the seconds since it decided to (and since the charge went off).
    demolition: Option<Demolition>,
    /// Seconds before it may bring another building down.
    demolish_gap: f32,
}

/// A building the squad brings down on the player.
#[derive(Clone, Copy)]
struct Demolition {
    building: crate::level::Standing,
    since: f32,
    fired: Option<f32>,
}

/// What the watch tells about rivals.
#[derive(Resource, Default)]
pub(crate) struct RivalIntel {
    pub(crate) enemies_near: usize,
    pub(crate) neutrals_near: usize,
    pub(crate) friends: usize,
    pub(crate) squad: usize,
    pub(crate) plan: Plan,
    pub(crate) hiding: usize,
    /// Rivals that avoid the fight in sight (too weak, or nothing to gain), that run into cover after a
    /// hit, and enemies angry at the player.
    pub(crate) avoiding: usize,
    pub(crate) ducking: usize,
    pub(crate) mad: usize,
    /// How often a rival ran into cover after a hit since the start.
    pub(crate) ducked: u32,
    /// How often one got off the player's line of aim since the start (ran or got down behind cover), and
    /// the rivals falling back to regroup now.
    pub(crate) dodged: u32,
    pub(crate) regrouping: usize,
    /// The roles of the enemies within 60 m (by `tactics::Role::ALL`), and the medics healing now.
    pub(crate) roles: [usize; 5],
    pub(crate) healing: usize,
    pub(crate) carried: u32,
    /// The player made neutral players angry (provoked them) since the watch last told it.
    pub(crate) angry: bool,
    /// An enemy squad started to clear out of the player's building to bring it down (until the watch told
    /// it), and how many buildings squads brought down since the start.
    pub(crate) demolish: bool,
    pub(crate) demolished: u32,
    /// The squad's doctrine changed (`coach`, until the watch told it), and the coach in words for the facts.
    pub(crate) doctrine_news: Option<String>,
    pub(crate) coach: String,
    /// Rivals at a post now (`Goal::Peek`) and the posts taken since the start, rivals with a foe in sight,
    /// rivals fighting from a place with the lower body open to the target, pairs of fighting rivals of one
    /// side closer than `CROWDED`, and the sidearm shots of snipers since the start.
    pub(crate) peeking: usize,
    pub(crate) posts: u32,
    pub(crate) fighting: usize,
    pub(crate) open: usize,
    pub(crate) crowded: usize,
    pub(crate) sidearm: u32,
}

/// Two fighting rivals of one side this close count as crowded (`RivalIntel::crowded`).
const CROWDED: f32 = 2.5;

impl Rival {
    /// A friend's heat at the player's hits (`targets::Temper`).
    pub(crate) fn temper(&self) -> f32 {
        self.temper.heat
    }

    /// Its most health.
    pub(crate) fn max_hp(&self) -> f32 {
        self.max_hp
    }

    /// The name of the weapon it found (none: it has only the sidearm).
    pub(crate) fn weapon_name(&self) -> Option<&str> {
        self.weapon.as_ref().map(|w| w.0.weapon.name.as_str())
    }

    /// Its aim, speed and smartness (the optic's readout, `scope`).
    pub(crate) fn traits(&self) -> [f32; 3] {
        [self.aim, self.speed, self.smart]
    }

    /// The weapon it fires now: its own unless that ran dry, else the other players' weapon (`common`).
    fn gun(&self, common: RivalGun) -> RivalGun {
        self.weapon
            .as_ref()
            .filter(|_| !self.dry)
            .map_or(common, |w| w.1)
    }

    /// Whether it fires a weapon of its own now (born with it or taken), not the sidearm.
    pub(crate) fn armed(&self) -> bool {
        self.weapon.is_some() && !self.dry
    }

    /// Whether it wants an ammo box (`tactics::wants_ammo`).
    fn wants_ammo(&self) -> bool {
        let Some((_, g)) = &self.weapon else {
            return false;
        };
        crate::tactics::wants_ammo(true, if self.dry { 0 } else { self.reserve }, g.magazine)
    }

    /// The newest place and time it saw the player.
    pub(crate) fn knows(&self) -> Option<(Vec3, f32)> {
        self.knows
    }

    /// Whether the player's shots made it an enemy (`deeds`: killing it is no save).
    pub(crate) fn provoked(&self) -> bool {
        self.provoked
    }

    /// On a move of its own (a rope, a jump): the ground under it does not count.
    pub(crate) fn on_move(&self) -> bool {
        self.moving.is_some()
    }
}

impl RivalIntel {
    /// The rivals in words for the watch's facts.
    pub(crate) fn text(&self) -> String {
        let mut s = format!(
            " Other players: {} enemies within 60 m, {} friends with me.",
            self.enemies_near, self.friends
        );
        if self.neutrals_near > 0 {
            s += &format!(" {} neutral players within 60 m.", self.neutrals_near);
        }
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
        if self.avoiding > 0 {
            s += &format!(" {} rivals avoid a fight they would lose.", self.avoiding);
        }
        if self.regrouping > 0 {
            s += &format!(" {} rivals fall back to regroup.", self.regrouping);
        }
        if self.peeking > 0 {
            s += &format!(
                " {} rivals fight from posts behind cover, out only to shoot.",
                self.peeking
            );
        }
        let roles: Vec<String> = Role::ALL
            .iter()
            .zip(self.roles)
            .filter(|(_, n)| *n > 0)
            .map(|(r, n)| format!("{n} {}{}", r.name(), if n == 1 { "" } else { "s" }))
            .collect();
        if !roles.is_empty() {
            s += &format!(" Enemy roles: {}.", roles.join(", "));
        }
        if self.carried > 0 {
            s += &format!(" Rivals carry {} artifacts.", self.carried);
        }
        if self.squad >= 2 || self.mad > 0 {
            s += &self.coach;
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
    let (skin, pants, gun, enemy, friend, neutral, rope) = (
        flat(Color::srgb(0.72, 0.55, 0.42)),
        flat(Color::srgb(0.16, 0.17, 0.2)),
        flat(Color::srgb(0.08, 0.08, 0.09)),
        flat(Color::srgb(0.5, 0.12, 0.1)),
        flat(Color::srgb(0.12, 0.3, 0.55)),
        flat(Color::srgb(0.42, 0.42, 0.4)),
        flat(Color::srgb(0.55, 0.45, 0.3)),
    );
    let (white, cross, helmet, cap) = (
        flat(Color::srgb(0.92, 0.92, 0.9)),
        flat(Color::srgb(0.85, 0.08, 0.08)),
        flat(Color::srgb(0.22, 0.26, 0.2)),
        flat(Color::srgb(0.75, 0.6, 0.2)),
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
        neutral,
        enemy_band: glow(Color::srgb(1.0, 0.2, 0.2), LinearRgba::rgb(8.0, 0.6, 0.6)),
        friend_band: glow(Color::srgb(0.2, 1.0, 0.3), LinearRgba::rgb(0.6, 8.0, 1.0)),
        neutral_band: glow(Color::srgb(1.0, 0.9, 0.1), LinearRgba::rgb(7.0, 6.0, 0.4)),
        rope,
        tracer: glow(Color::srgb(1.0, 0.9, 0.5), LinearRgba::rgb(20.0, 15.0, 5.0)),
        white,
        cross,
        helmet,
        cap,
    });
}

/// Keeps the cover spots of the loaded chunks; all go on N or a city rebuild.
fn collect_spots(
    keys: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    mut spots: ResMut<RivalSpots>,
    mut dir: ResMut<RivalDirector>,
    mut cuts: MessageReader<WorldCut>,
) {
    if keys.just_pressed(KeyCode::KeyN) || dir.epoch != level.epoch {
        spots.0.clear();
    }
    for chunk in std::mem::take(&mut level.rival_spots) {
        spots.0.extend(chunk);
    }
    let level = &*level;
    // Spots where the world changed keep only a floor and escapes that are still there.
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    spots.0.retain_mut(|s| {
        level.loaded(s.pos) && (!cuts.iter().any(|c| c.near(s.pos, 6.0)) || level.keep_spot(s))
    });
    dir.epoch = level.epoch;
}

/// Keeps `BASE_COUNT` x `Rivals` rivals around the player: new ones on a street out of sight, the one of a
/// few farthest from the bodies about (`dogs::spread_spot`); all removed on N or a city rebuild. One the player
/// leaves far behind is remembered (`kept`) and comes back where it was when the player is within
/// `DESPAWN_DIST` - `dogs::RETURN_GAP` again (`dogs::return_spot`).
#[allow(clippy::too_many_arguments)]
fn spawn_rivals(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    tuning: Res<Tuning>,
    assets: Res<RivalAssets>,
    mut dir: ResMut<RivalDirector>,
    camera: Single<(&Transform, &Player), Without<Rival>>,
    rivals: Query<(Entity, &Transform, &Rival, &Shootable, Has<Killed>)>,
    bodies: Query<&Transform, (With<Sided>, Without<Killed>)>,
    mut last_epoch: Local<u32>,
    mut calls: ResMut<Calls>,
) {
    let (camera, player) = *camera;
    let eye = camera.translation;
    let designed = tuning.arsenal.rival_weapon().is_some();
    let reset = keys.just_pressed(KeyCode::KeyN) || *last_epoch != level.epoch;
    *last_epoch = level.epoch;
    let (clear, orders) = calls.take(Thing::Players);
    if reset || clear {
        dir.away.clear();
    }
    let mut alive = 0;
    for (e, tf, r, body, dead) in &rivals {
        let far = tf.translation.distance(eye) > DESPAWN_DIST() || !level.loaded(tf.translation);
        if reset || far || clear {
            if far && !reset && !clear && !dead {
                let fresh = new_rival(&mut dir.rng, tf.translation);
                dir.away.push_back(kept(r, body.hp, fresh));
                if dir.away.len() > AWAY_MOST {
                    dir.away.pop_front();
                }
            }
            commands.entity(e).despawn();
        } else {
            alive += 1;
        }
    }
    // The remembered ones back at their place (the street next to it when a wall stands there now).
    let near = DESPAWN_DIST() - RETURN_GAP;
    let mut i = 0;
    while i < dir.away.len() {
        let at = dir.away[i].stuck_from;
        let spot = (at.distance(eye) < near && level.loaded(at))
            .then(|| return_spot(&level, at, RETURN_ROOM))
            .flatten();
        match spot.and_then(|p| dir.away.remove(i).map(|r| (p, r))) {
            Some((p, mut r)) => {
                r.goal = Goal::Wander(p);
                r.stuck_from = p;
                spawn_rival(&mut commands, &assets, p, r);
                alive += 1;
            }
            None => i += 1,
        }
    }
    // Called ones in front of the player, of the side asked for (`swayed`, over the shares).
    let mut called = 0;
    let mut next = 0;
    for (count, side) in orders {
        let at = crate::calls::places(
            &level,
            player.feet(),
            eye,
            camera.forward().as_vec3(),
            (
                next..next + count,
                8.0 * tuning.get(Knob::RivalSize).max(1.0),
                2.5,
                0.6,
            ),
        );
        next += count;
        for p in at {
            let mut r = new_rival(&mut dir.rng, p);
            arm(&mut r, &mut dir.rng, designed);
            r.swayed = side;
            // Facing the player.
            let to = eye - p;
            r.yaw = (-to.x).atan2(-to.z);
            spawn_rival(&mut commands, &assets, p, r);
            called += 1;
        }
    }
    calls.note(Thing::Players, alive + called);
    let want = (BASE_COUNT() * tuning.get(Knob::Rivals)).round() as usize;
    dir.spawn_in -= time.delta_secs();
    if dir.spawn_in > 0.0 || alive + called >= want {
        return;
    }
    dir.spawn_in = SPAWN_EVERY();
    let rng = &mut dir.rng;
    let others: Vec<Vec3> = bodies.iter().map(|tf| tf.translation).collect();
    let Some((at, _)) = spread_spot(&level, eye, rng, SPAWN_DIST(), &others) else {
        return;
    };
    let mut rival = new_rival(rng, at);
    arm(&mut rival, rng, designed);
    spawn_rival(&mut commands, &assets, at, rival);
}

/// A born rival's own weapon, unless the player chose the other players' weapon (`designed`: all carry
/// that): mostly one of its role's presets (`tactics::Role::weapons`; the pistol means none of its own),
/// sometimes (`RANDOM_ARMS`) one of the weapon generator's (`arsenal::random_weapon`) when it shoots far
/// enough and does damage; one to three magazines in reserve.
fn arm(r: &mut Rival, rng: &mut Rng, designed: bool) {
    use crate::arsenal::{Found, Rarity, WeaponDef, from_word};
    if designed {
        return;
    }
    let random = rng
        .chance(RANDOM_ARMS)
        .then(|| crate::arsenal::random_weapon(rng, &[]))
        .filter(|f| {
            let g = rival_gun(Some(&f.weapon));
            g.range >= 20.0 && g.damage >= 0.3
        });
    let list = r.role.weapons();
    let found = random.or_else(|| {
        let name = list[rng.below(list.len() as u32) as usize];
        from_word(name)
            .filter(|&i| i != crate::arsenal::PISTOL)
            .map(|i| Found {
                weapon: WeaponDef::preset(i),
                rarity: Rarity::Common,
                traits: Vec::new(),
            })
    });
    if let Some(f) = found {
        let g = rival_gun(Some(&f.weapon));
        r.ammo = g.magazine;
        r.reserve = g.magazine * (1 + rng.below(3));
        r.weapon = Some((f, g));
    }
}

/// A rival as it is remembered while the player is far from it (`spawn_rivals`): what makes it itself (rolls,
/// role, traits, health as it was, weapon and ammo, artifacts, side, anger at the player for good) on a
/// `fresh` one (made at its place, which keeps it in `stuck_from`), so it comes back calm, wandering.
fn kept(r: &Rival, hp: f32, fresh: Rival) -> Rival {
    Rival {
        neutral_roll: r.neutral_roll,
        side_roll: r.side_roll,
        team_roll: r.team_roll,
        hide_roll: r.hide_roll,
        rope_roll: r.rope_roll,
        role: r.role,
        hp_k: r.hp_k,
        reserve: r.reserve,
        dry: r.dry,
        aim: r.aim,
        speed: r.speed,
        smart: r.smart,
        max_hp: r.max_hp,
        // In god mode its own health is kept aside.
        last_hp: if r.god > 0.0 { r.god_hp } else { hp },
        yaw: r.yaw,
        react: r.react,
        ammo: r.ammo,
        side_ammo: r.side_ammo,
        artifacts: r.artifacts,
        side: r.side,
        swayed: r.swayed,
        notice: r.notice,
        strafe_left: r.strafe_left,
        weapon: r.weapon.clone(),
        jet: r.jet,
        provoked: r.provoked,
        ..fresh
    }
}

/// A new rival at `at` with fresh rolls and traits, wandering, of the side its rolls give it.
fn new_rival(rng: &mut Rng, at: Vec3) -> Rival {
    let role = crate::tactics::Role::roll(rng.unit());
    let hp_k = crate::tactics::health_roll(role, rng.unit());
    Rival {
        role,
        hp_k,
        reserve: 0,
        dry: false,
        neutral_roll: rng.unit(),
        side_roll: rng.unit(),
        team_roll: rng.unit(),
        hide_roll: rng.unit(),
        rope_roll: rng.unit(),
        aim: (rng.range(0.2, 0.65) * role.aim()).min(0.95),
        speed: rng.range(0.75, 1.3) * role.speed(),
        smart: rng.range(0.35, 1.0),
        max_hp: HP() * hp_k,
        last_hp: HP() * hp_k,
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
        blast_in: 0.0,
        ammo: MAGAZINE,
        reload: None,
        crouch: false,
        artifacts: 0,
        knows: None,
        stuck_from: at,
        stuck_t: 0.0,
        rng: Rng(rng.next() | 1),
        side: Side::Enemy,
        rally: 0.0,
        anger: 0.0,
        payback: None,
        duck: 0.0,
        aimed: 0.0,
        notice: rng.range(crate::tactics::AIM_NOTICE.0, crate::tactics::AIM_NOTICE.1),
        dodge_cool: 0.0,
        hunker: 0.0,
        strafe_left: rng.chance(0.5),
        peek_t: 0.0,
        peek_shots: 0,
        peek_want: 1,
        fought: f32::MIN,
        side_ammo: MAGAZINE,
        regroup: None,
        regroup_cool: 0.0,
        avoiding: false,
        lie_low: 0.0,
        weapon: None,
        god: 0.0,
        god_hp: 0.0,
        jet: 0.0,
        focus: None,
        provoked: false,
        temper: Temper::default(),
        swayed: None,
        grudge: None,
        scared: 0.0,
    }
}

/// What the other players' weapon makes of their shots: factors on the damage, on the gap between shots and
/// on the hit chance (by its spread), the magazine, the reload time, the range, the shot's sound and a blast
/// (radius, power) where a shot ends. Every kind shoots as a hitscan for them (a rocket's or a beam's damage
/// per shot); the effect is ignored.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RivalGun {
    damage: f32,
    gap: f32,
    aim: f32,
    magazine: u32,
    reload: f32,
    range: f32,
    pitch: f32,
    volume: f32,
    blast: Option<(f32, f32)>,
}

/// The other players' weapon: as designed (None) their own pistol, all as before; else the numbers of that
/// weapon measured against the player's designed pistol (damage per shot, rate, spread, range).
fn rival_gun(w: Option<&crate::arsenal::WeaponDef>) -> RivalGun {
    use crate::arsenal::{PISTOL, Shot, WField, design};
    let Some(w) = w else {
        return RivalGun {
            damage: 1.0,
            gap: 1.0,
            aim: 1.0,
            magazine: MAGAZINE,
            reload: RELOAD(),
            range: RANGE(),
            pitch: 1.0,
            volume: 1.0,
            blast: None,
        };
    };
    let per_shot = if w.on(WField::Kills) {
        w.get(WField::Damage).max(100.0) * 4.0
    } else if w.shot == Shot::Beam {
        w.get(WField::Damage) / w.get(WField::Rate)
    } else {
        w.get(WField::Damage) * w.count(WField::Pellets).max(1) as f32
    };
    let pistol = |f| design(PISTOL, f);
    let magazine = w.count(WField::Magazine);
    RivalGun {
        damage: per_shot / pistol(WField::Damage).max(1.0),
        gap: pistol(WField::Rate) / w.get(WField::Rate),
        aim: (1.5 / (0.5 + w.get(WField::Spread))).clamp(0.3, 3.0),
        magazine: if magazine > 0 { magazine } else { MAGAZINE * 2 },
        reload: w.get(WField::Reload),
        range: (RANGE() * w.get(WField::Range) / pistol(WField::Range)).clamp(5.0, 300.0),
        pitch: w.get(WField::Pitch),
        volume: w.get(WField::Volume),
        blast: crate::arsenal::blast_of(w, 0.0, 0.0),
    }
}

/// A weapon's effects on the other players (`targets::Struck`): befriended, a friend from now on (no longer
/// provoked or holding a grudge); enraged, an enemy from now on; healed, health up to the full health.
/// Sizes do not change.
fn take_strikes(
    mut struck: MessageReader<crate::targets::Struck>,
    mut rivals: Query<(&mut Rival, &mut Shootable, &Sided), Without<Killed>>,
) {
    use crate::targets::Strike;
    for s in struck.read() {
        let Ok((mut r, mut body, sided)) = rivals.get_mut(s.target) else {
            continue;
        };
        match s.what {
            Strike::Befriend => {
                r.swayed = Some(Side::Friend);
                r.provoked = false;
                r.grudge = None;
                r.think_in = 0.0;
            }
            Strike::Enrage => {
                r.swayed = Some(Side::Enemy);
                r.think_in = 0.0;
            }
            Strike::Heal(hp) => {
                body.hp = (body.hp + hp).min(r.max_hp.max(body.hp));
                // Healing a neutral one wins it over (`deeds`).
                if sided.side == Side::Neutral {
                    r.swayed = Some(Side::Friend);
                    r.grudge = None;
                    r.think_in = 0.0;
                }
            }
            Strike::Resize(_) => {}
        }
    }
}

/// Band members share (`bands`): an enemy band the newest place it saw the player and its anger at it, a
/// neutral band a grudge against an outsider (they stand by each other); every band what the first member
/// that fights fights (`Rival::focus`: the others go round it, `tactics::flank`). A band that lost a mate
/// near it or is worn down (`tactics::regroup`) falls back together: away from the threat (where it saw the
/// player last, else the player) to a place hidden from it, each member at its place round it
/// (`tactics::huddle`), for `tactics::REGROUP_TIME` s.
#[allow(clippy::type_complexity)]
fn share_in_bands(
    bands: Res<crate::bands::Bands>,
    (time, level, spots): (Res<Time>, Res<Level>, Res<RivalSpots>),
    player: Single<&Player>,
    fallen: Query<&Transform, (With<Rival>, Added<Killed>)>,
    mut rivals: Query<(&mut Rival, &Shootable, &Transform), Without<Killed>>,
    (mut fell, mut callouts): (Local<Vec<(Vec3, f32)>>, ResMut<crate::callouts::Callouts>),
) {
    for (mut r, _, _) in &mut rivals {
        r.focus = None;
    }
    // Where rivals fell lately (a band planned a moment later still learns of it).
    let now = time.elapsed_secs();
    fell.retain(|f| now - f.1 < FELL_MEMORY);
    fell.extend(fallen.iter().map(|tf| (tf.translation, now)));
    for band in &bands.bands {
        if band.side == Side::Friend {
            continue;
        }
        let (mut hp, mut ready) = (0.0, 0usize);
        for m in &band.members {
            if let Ok((r, s, _)) = rivals.get(*m) {
                hp += (s.hp / r.max_hp.max(1.0)).min(1.0);
                ready += usize::from(r.regroup.is_none() && r.regroup_cool <= 0.0);
            }
        }
        let n = band.members.len();
        let mate_fell = fell
            .iter()
            .any(|f| f.0.distance(band.at) < crate::tactics::FALL_NEAR);
        if n == 0 || ready < n || !crate::tactics::regroup(hp / n as f32, mate_fell) {
            continue;
        }
        let threat = band
            .knows
            .filter(|k| now - k.1 < MEMORY())
            .map_or_else(|| player.feet(), |k| k.0);
        let back = crate::tactics::rally_point(band.at, threat, crate::tactics::REGROUP_BACK);
        let at = hidden_spot(&level, &spots.0, back, threat, 15.0)
            .or_else(|| cover_from(&level, back, threat, 10.0, false, &[]))
            .unwrap_or_else(|| on_ground(&level, back));
        for (i, &m) in band.members.iter().enumerate() {
            if let Ok((mut r, _, _)) = rivals.get_mut(m) {
                let place = on_ground(&level, crate::tactics::huddle(at, i));
                r.regroup = Some((place, crate::tactics::REGROUP_TIME));
                r.regroup_cool = crate::tactics::REGROUP_COOL;
                r.think_in = 0.0;
            }
            // The first one shouts the loss (or the order), the next one the order.
            if let (true, Ok((r, _, tf))) = (i < 2, rivals.get(m)) {
                let call = if i == 0 && mate_fell {
                    Call::ManDown
                } else {
                    Call::Regroup
                };
                callouts.shout(m, tf.translation, band.side, r.role, call);
            }
        }
    }
    for band in &bands.bands {
        let n = band.members.len();
        let target = band.members.iter().find_map(|m| {
            rivals
                .get(*m)
                .ok()
                .and_then(|(r, _, _)| r.target.map(|t| t.1))
        });
        let anger = band
            .members
            .iter()
            .filter_map(|m| rivals.get(*m).ok().map(|(r, _, _)| r.anger))
            .fold(0.0f32, f32::max);
        for (i, &m) in band.members.iter().enumerate() {
            if let Ok((mut r, _, _)) = rivals.get_mut(m) {
                r.focus = target.map(|t| (t, i, n, band.at));
                if band.side == Side::Enemy {
                    r.anger = r.anger.max(anger);
                }
            }
        }
        match band.side {
            Side::Enemy => {
                let Some(k) = band.knows else { continue };
                for &m in &band.members {
                    if let Ok((mut r, _, _)) = rivals.get_mut(m)
                        && r.knows.is_none_or(|o| k.1 > o.1)
                    {
                        r.knows = Some(k);
                    }
                }
            }
            Side::Neutral => {
                let grudge = band
                    .members
                    .iter()
                    .filter_map(|m| rivals.get(*m).ok().and_then(|(r, _, _)| r.grudge))
                    .find(|(t, _)| !matches!(t, Tgt::Ent(e) if band.members.contains(e)));
                let Some(g) = grudge else { continue };
                for &m in &band.members {
                    if let Ok((mut r, _, _)) = rivals.get_mut(m)
                        && r.grudge.is_none()
                    {
                        r.grudge = Some(g);
                        r.think_in = 0.0;
                    }
                }
            }
            Side::Friend => {}
        }
    }
}

/// An enemy player below this share of its health with no enemy player this near gives up (m).
const GIVE_UP_HP: f32 = 0.2;
const GIVE_UP_ALONE: f32 = 30.0;

/// How the other players answer the player's deeds (`deeds`): a neutral one saved joins the player, a
/// friendly one that saw murders turns neutral, a beaten enemy alone gives up and runs; told on the watch.
#[allow(clippy::type_complexity)]
fn answer_deeds(
    deeds: Res<crate::deeds::Deeds>,
    mut rivals: Query<(Entity, &mut Rival, &Transform, &Shootable, &Sided), Without<Killed>>,
    mut news: ResMut<crate::watch::News>,
    mut trust: Local<HashMap<Entity, f32>>,
    mut beaten: Local<HashSet<Entity>>,
) {
    use crate::deeds::{TRUST, disgust, gratitude};
    let enemies: Vec<(Entity, Vec3)> = rivals
        .iter()
        .filter(|r| r.4.side == Side::Enemy)
        .map(|r| (r.0, r.2.translation))
        .collect();
    trust.retain(|e, _| rivals.contains(*e));
    beaten.retain(|e| rivals.contains(*e));
    let (mut joined, mut left, mut gave) = (0, 0, 0);
    for (e, mut r, tf, body, sided) in &mut rivals {
        let p = tf.translation;
        let t = trust.entry(e).or_insert(0.0);
        match sided.side {
            Side::Neutral => {
                *t += deeds
                    .saves
                    .iter()
                    .map(|s| gratitude(s.distance(p)))
                    .sum::<f32>();
                if *t >= TRUST {
                    *t = 0.0;
                    r.swayed = Some(Side::Friend);
                    r.provoked = false;
                    r.grudge = None;
                    r.think_in = 0.0;
                    joined += 1;
                }
            }
            Side::Friend => {
                *t -= deeds
                    .murders
                    .iter()
                    .map(|s| disgust(s.distance(p)))
                    .sum::<f32>();
                if *t <= -TRUST {
                    *t = 0.0;
                    r.swayed = Some(Side::Neutral);
                    r.think_in = 0.0;
                    left += 1;
                }
            }
            Side::Enemy => {
                let alone = !enemies
                    .iter()
                    .any(|(o, q)| *o != e && q.distance(p) < GIVE_UP_ALONE);
                if !beaten.contains(&e) && body.hp < r.max_hp * GIVE_UP_HP && alone {
                    beaten.insert(e);
                    r.swayed = Some(Side::Neutral);
                    r.provoked = false;
                    r.grudge = None;
                    r.scared = SCARED * 2.0;
                    r.think_in = 0.0;
                    gave += 1;
                }
            }
        }
    }
    let told = |n: u32, one: &str, many: &str| match n {
        0 => None,
        1 => Some(one.to_string()),
        n => Some(format!("{n} {many}")),
    };
    news.0.extend(told(
        joined,
        "A player joins you: you saved them.",
        "players join you: you saved them.",
    ));
    news.0.extend(told(
        left,
        "A friendly player turned away from you: they saw you kill.",
        "friendly players turned away from you: they saw you kill.",
    ));
    news.0.extend(told(
        gave,
        "An enemy player gives up.",
        "enemy players give up.",
    ));
}

fn spawn_rival(commands: &mut Commands, a: &RivalAssets, at: Vec3, rival: Rival) {
    let role = rival.role;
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
            // Its health now: full when new, as it was when remembered (`kept`).
            Shootable::new(Kind::Rival, HALF, TALL(), rival.last_hp),
            Sided::new(Group::Player, rival.side),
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
                // Gloves in the colour of its side (green friend, yellow neutral, red enemy), like the band.
                c.spawn((
                    part(
                        Vec3::new(x * 0.6, 1.3, -0.52),
                        Vec3::new(0.14, 0.14, 0.12),
                        &a.enemy_band,
                    ),
                    Band,
                ));
            }
            // A sniper's long barrel, a tank's heavy one.
            let (gun_len, gun_wide) = match role {
                Role::Sniper => (0.6, 0.06),
                Role::Tank => (0.36, 0.12),
                _ => (0.24, 0.06),
            };
            c.spawn(part(
                Vec3::new(0.0, 1.36, -0.46 - gun_len / 2.0),
                Vec3::new(gun_wide, 0.13, gun_len),
                &a.gun,
            ));
            // Role marks: the medic's white patch with a red cross front and back, the tank's helmet and
            // vest, the scout's cap with a peak.
            match role {
                Role::Medic => {
                    for z in [-0.145, 0.145] {
                        c.spawn(part(
                            Vec3::new(0.0, 1.22, z),
                            Vec3::new(0.26, 0.26, 0.01),
                            &a.white,
                        ));
                        let z = z + z.signum() * 0.011;
                        c.spawn(part(
                            Vec3::new(0.0, 1.22, z),
                            Vec3::new(0.18, 0.05, 0.01),
                            &a.cross,
                        ));
                        c.spawn(part(
                            Vec3::new(0.0, 1.22, z),
                            Vec3::new(0.05, 0.18, 0.01),
                            &a.cross,
                        ));
                    }
                }
                Role::Tank => {
                    c.spawn(part(
                        Vec3::new(0.0, 1.82, 0.0),
                        Vec3::new(0.32, 0.1, 0.32),
                        &a.helmet,
                    ));
                    c.spawn(part(
                        Vec3::new(0.0, 1.05, 0.0),
                        Vec3::new(0.58, 0.36, 0.34),
                        &a.helmet,
                    ));
                }
                Role::Scout => {
                    c.spawn(part(
                        Vec3::new(0.0, 1.81, 0.0),
                        Vec3::new(0.28, 0.06, 0.28),
                        &a.cap,
                    ));
                    c.spawn(part(
                        Vec3::new(0.0, 1.79, -0.19),
                        Vec3::new(0.24, 0.03, 0.12),
                        &a.cap,
                    ));
                }
                Role::Soldier | Role::Sniper => {}
            }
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
    (mut havoc, mut intel): (ResMut<crate::destruction::Havoc>, ResMut<RivalIntel>),
    coach: Res<crate::coach::Coach>,
    player: Single<&Player, Without<Rival>>,
    rivals: Query<(Entity, &Transform, &Rival, &Shootable), Without<Killed>>,
) {
    let now = time.elapsed_secs();
    let feet = player.feet();
    let team = tuning.get(Knob::RivalTeam);
    let members: Vec<(Entity, Vec3, f32)> = rivals
        .iter()
        .filter(|(_, tf, r, _)| {
            r.side == Side::Enemy
                && (r.anger > 0.0 || r.provoked)
                && r.team_roll < team
                && tf.translation.distance(feet) < SQUAD_RANGE()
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
    squad.demolish_gap = (squad.demolish_gap - time.delta_secs()).max(0.0);
    squad.decide_in -= time.delta_secs();
    if squad.decide_in > 0.0 {
        return;
    }
    squad.decide_in = 1.0;
    squad.orders.clear();
    if members.len() < 2 || player.dead {
        squad.plan = Plan::None;
        squad.ring = RING().0 * coach.orders().ring;
        (squad.siege_for, squad.demolition) = (0.0, None);
        return;
    }
    let Some((seen, _)) = squad.seen else {
        squad.plan = Plan::None;
        squad.ring = RING().0 * coach.orders().ring;
        (squad.siege_for, squad.demolition) = (0.0, None);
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
    // The doctrine the coach picked against the player's style (`coach`).
    let o = coach.orders();
    // Storming takes too long: a gang big enough brings the building down instead.
    squad.siege_for = if plan == Plan::Siege {
        squad.siege_for + 1.0
    } else {
        0.0
    };
    if squad.demolition.is_none()
        && plan == Plan::Siege
        && tuning.on(Knob::Destructible)
        && crate::tactics::demolish(
            squad.siege_for,
            DEMOLISH_AFTER() * o.demolish_after,
            members.len(),
            o.demolish_squad
                .map_or(DEMOLISH_SQUAD(), |m| m.min(DEMOLISH_SQUAD())),
            squad.demolish_gap,
        )
        && let Some(building) = crate::destruction::building_at(&level.standing(), seen)
    {
        squad.demolition = Some(Demolition {
            building,
            since: 0.0,
            fired: None,
        });
        intel.demolish = true;
    }
    if let Some(d) = squad.demolition
        && demolition_step(
            d, indoors, seen, &members, &level, &tuning, &mut squad, &mut havoc, &mut intel,
        )
    {
        return;
    }
    let (far, near) = (RING().0 * o.ring, RING().1 * o.ring);
    if plan != squad.plan {
        squad.ring = far;
    }
    squad.plan = plan;
    squad.ring = (squad.ring - CLOSE_IN() * o.close_in).clamp(near.min(far), far);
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
            // A runner is cut off: the ring is set where it runs to.
            let centre = if plan == Plan::Siege {
                seen
            } else {
                seen + coach.velocity.with_y(0.0) * o.lead
            };
            let mut taken: Vec<Vec3> = Vec::new();
            for (i, (e, _)) in by_angle.iter().enumerate() {
                if breacher.flatten() == Some(*e) {
                    squad.orders.insert(*e, Goal::Breach(seen));
                    continue;
                }
                let a = start + i as f32 * std::f32::consts::TAU / n as f32;
                let slot = centre + Vec3::new(a.cos(), 0.0, a.sin()) * ring;
                let p =
                    cover_near(&spots.0, slot, &taken).unwrap_or_else(|| on_ground(&level, slot));
                taken.push(p);
                squad.orders.insert(*e, Goal::Slot(p));
            }
        }
    }
}

/// A second of a demolition: the squad clears out beyond the walls; once all are out (or the time to clear out
/// is over) the charge is set off, and the squad keeps away until the building is down. Called off when the
/// player is no more inside before the charge. Whether the squad still follows it.
#[allow(clippy::too_many_arguments)]
fn demolition_step(
    mut d: Demolition,
    indoors: bool,
    seen: Vec3,
    members: &[(Entity, Vec3, f32)],
    level: &Level,
    tuning: &Tuning,
    squad: &mut Squad,
    havoc: &mut crate::destruction::Havoc,
    intel: &mut RivalIntel,
) -> bool {
    use crate::tactics::{
        DEMOLISH_AWAY, DEMOLISH_CLEAR, DEMOLISH_CLEAR_TIME, DEMOLISH_FUSE, clear_of, wait_out,
    };
    let b = d.building;
    let (min, max) = (b.bound.min, b.bound.max);
    d.since += 1.0;
    let inside = indoors && crate::destruction::building_at(&[b], seen).is_some();
    if d.fired.is_none() && !inside {
        (squad.demolition, squad.siege_for) = (None, 0.0);
        return false;
    }
    if d.fired.is_none() {
        let out = members
            .iter()
            .all(|m| clear_of(min, max, m.1, DEMOLISH_CLEAR / 2.0));
        if out || d.since >= DEMOLISH_CLEAR_TIME {
            havoc.demolish(&b, tuning, DEMOLISH_FUSE);
            intel.demolished += 1;
            squad.demolish_gap = DEMOLISH_GAP();
            d.fired = Some(d.since);
        }
    }
    if d.fired
        .is_some_and(|f| d.since - f >= DEMOLISH_FUSE + DEMOLISH_AWAY)
    {
        (squad.demolition, squad.siege_for) = (None, 0.0);
        return false;
    }
    squad.demolition = Some(d);
    squad.plan = Plan::Demolish;
    for (e, p, _) in members {
        let street = Vec3::new(p.x, b.block.y + 0.5, p.z);
        let wait = wait_out(min, max, street, DEMOLISH_CLEAR);
        squad
            .orders
            .insert(*e, Goal::Regroup(on_ground(level, wait)));
    }
    true
}

/// A spot near `p` (within `COVER_NEAR`), windows and corners first, not taken by another squad member.
fn cover_near(spots: &[Spot], p: Vec3, taken: &[Vec3]) -> Option<Vec3> {
    spots
        .iter()
        .filter(|s| {
            s.pos.distance(p) < COVER_NEAR()
                && taken
                    .iter()
                    .all(|t| t.distance(s.pos) > crate::tactics::MATE_GAP)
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

/// Where the player is for a path: the feet, or the ground under a flying player (no path leads into the
/// air; they wait below, as for a player on a rope).
fn reachable(level: &Level, player: &Player) -> Vec3 {
    let feet = player.feet();
    if !player.flying() {
        return feet;
    }
    level
        .raycast(feet + Vec3::Y * 0.05, Vec3::NEG_Y, 200.0)
        .map_or(feet, |(t, _)| feet + Vec3::Y * (0.05 - t))
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Something rivals may shoot at: who, center, how far it is seen, its group and side (for `targets::foe`),
/// whether it may be shot at all (the player after its spawn grace), whether it hunts the player (friends
/// take those on first), a priority bonus (m).
struct Seen {
    tgt: Tgt,
    at: Vec3,
    range: f32,
    group: Group,
    side: Side,
    open: bool,
    hunts: bool,
    bonus: f32,
    /// A creature taller than `BIG_BODY`: worth an artifact.
    big: bool,
    /// Its fighting power (`tactics::power`) and whether it carries artifacts (a prize).
    power: f32,
    prize: bool,
}

/// A rival with a jetpack flies at this speed (m/s).
const JET_SPEED: f32 = 9.0;
/// A rival in god mode is held at this health (nothing kills it).
const GOD_HP: f32 = 1.0e9;

/// Something lying there to take: an artifact, a supply, a weapon (its power, `tactics::weapon_power`).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Prize {
    Artifact,
    Supply(crate::supplies::Kind),
    Weapon(f32),
}

/// What a friendly rival takes besides artifacts near the player: a health pack or an ammo box (when it
/// needs it, `prize_worth`); weapons, god mode and jetpacks are left for the player.
fn friend_takes(prize: Prize) -> bool {
    use crate::supplies::Kind;
    matches!(prize, Prize::Supply(Kind::Health | Kind::Ammo))
}

/// What a prize is worth to a rival (m it would go farther for it), None when it does not want it: god mode
/// most, a health pack when hurt, an ammo box when its own weapon runs low (`Rival::wants_ammo`), a better
/// weapon than its own, a jetpack, artifacts; not a health pack when whole, an ammo box with rounds enough or
/// only the sidearm (its rounds are endless), nor a weapon no better than its own, nor a scope box.
fn prize_worth(prize: Prize, hurt: bool, own_power: f32, wants_ammo: bool) -> Option<f32> {
    use crate::supplies::Kind;
    match prize {
        Prize::Supply(Kind::God) => Some(40.0),
        Prize::Supply(Kind::Health) => hurt.then_some(35.0),
        Prize::Weapon(p) => (p > own_power * 1.1).then_some(25.0),
        Prize::Supply(Kind::Jetpack) => Some(15.0),
        Prize::Artifact => Some(0.0),
        Prize::Supply(Kind::Ammo) => wants_ammo.then_some(30.0),
        // A scope box is of no use to them.
        Prize::Supply(Kind::Scope) => None,
    }
}

/// A creature at least this tall is worth an artifact (m); so are `CROWD` foes within the blast's reach.
const BIG_BODY: f32 = 2.0;
const CROWD: usize = 3;
/// Seconds between one player's artifact shots.
const BLAST_GAP: f32 = 8.0;
/// An enemy blasts the wall the player hides behind within this many metres, while its sighting is this
/// many seconds old at most.
const WALL_RANGE: f32 = 35.0;
const WALL_FRESH: f32 = 10.0;
/// A blast's reach in radii (`destruction`: no damage beyond twice the radius).
const BLAST_REACH: f32 = 2.0;
/// An artifact that hits a creature or a player kills it, like the artifact gun.
const ARTIFACT_KILL: f32 = 1.0e6;

/// Whether a foe is worth an artifact: a big creature, or `crowd` foes within the blast's reach.
fn worth_artifact(big: bool, crowd: usize) -> bool {
    big || crowd >= CROWD
}

/// Whether a blast at `at` with reach `reach` spares the shooter at `me` and the player at `feet` (an enemy
/// may hit the player).
fn blast_safe(at: Vec3, me: Vec3, feet: Vec3, reach: f32, may_hit_player: bool) -> bool {
    at.distance(me) > reach && (may_hit_player || at.distance(feet) > reach)
}

/// A rival's side from its rolls and the shares: neutral below the neutral share, else an enemy below the
/// enemy share, else a friend; once provoked an enemy for good.
fn rival_side(neutral_roll: f32, side_roll: f32, neutral: f32, enemy: f32, provoked: bool) -> Side {
    let side = if neutral_roll < neutral {
        Side::Neutral
    } else if side_roll < enemy {
        Side::Enemy
    } else {
        Side::Friend
    };
    effective(side, provoked)
}

/// Whether a provoked rival stays provoked when the shares (neutral, enemy) change from `was` to `now`:
/// only a change of the side its own rolls give it (the player put it on another side) ends it; a change
/// that leaves it where it was ("make the players more hostile" for a neutral one) does not.
fn keeps_grudge(neutral_roll: f32, side_roll: f32, was: (f32, f32), now: (f32, f32)) -> bool {
    rival_side(neutral_roll, side_roll, was.0, was.1, false)
        == rival_side(neutral_roll, side_roll, now.0, now.1, false)
}

/// The rivals' brains: perception, goal, movement, shots; damage is applied after all have acted.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn think(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    (tuning, day, exposure, spots, squad, escort, bands, trunks): (
        Res<Tuning>,
        Res<DayTime>,
        Res<Exposure>,
        Res<RivalSpots>,
        Res<Squad>,
        Res<crate::escort::Escort>,
        Res<crate::bands::Bands>,
        Res<TreeTrunks>,
    ),
    (mut sound, mut noises, mut intel, mut rally): (
        ResMut<SoundQueue>,
        ResMut<Noises>,
        ResMut<RivalIntel>,
        ResMut<Rally>,
    ),
    (mut answered, mut shares, mut blasts): (
        Local<u32>,
        Local<Option<(f32, f32)>>,
        ResMut<crate::destruction::Blasts>,
    ),
    player_q: Single<(&mut Player, &Transform), Without<Rival>>,
    mut rivals: Query<
        (
            Entity,
            &mut Transform,
            &mut Rival,
            &mut Shootable,
            &mut Blip,
            &mut Sided,
        ),
        (
            Without<Killed>,
            Without<Player>,
            Without<crate::destruction::Thrown>,
        ),
    >,
    mut others: Query<
        (Entity, &Transform, &mut Shootable, &Blip, &Sided),
        (Without<Rival>, Without<Killed>, Without<Player>),
    >,
    (artifacts, supplies, weapons): (
        Query<(Entity, &Transform), (With<Artifact>, Without<Rival>, Without<Player>)>,
        Query<(Entity, &crate::supplies::Supply)>,
        Query<(Entity, &crate::loot::Pickup)>,
    ),
    (assets, mut drops, mut callouts): (
        Res<RivalAssets>,
        ResMut<crate::loot::WeaponDrops>,
        ResMut<crate::callouts::Callouts>,
    ),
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
    let neutral_k = tuning.get(Knob::RivalNeutral);
    // The size setting scales the body, the hit box, the eyes' and the gun's height.
    let size = tuning.get(Knob::RivalSize);
    let common_gun = rival_gun(tuning.arsenal.rival_weapon().as_ref());
    let provoke = tuning.on(Knob::Provoke);
    // The player called the friends (once per call).
    let rally_now = rally.call != *answered;
    *answered = rally.call;
    // The player put the other players on other sides: whatever they were, those whose side the shares
    // changed are what the shares say.
    let was = shares.filter(|s| *s != (neutral_k, enemy_k));
    *shares = Some((neutral_k, enemy_k));
    let mut angry = false;

    // Who hit whom: a neutral one holds a grudge against its attacker; the player's shot provokes it and the
    // neutral players near it (or, with provoking off, sends it running for cover). A friend minds the
    // player's hits (`Temper`): it calls out, and fed up it turns on the player the same way.
    let mut provoked_at: Vec<Vec3> = Vec::new();
    for (me, tf, mut r, mut shootable, _, _) in &mut rivals {
        if let Some(was) = was
            && !keeps_grudge(r.neutral_roll, r.side_roll, was, (neutral_k, enemy_k))
        {
            r.provoked = false;
        }
        let side = r.swayed.unwrap_or(rival_side(
            r.neutral_roll,
            r.side_roll,
            neutral_k,
            enemy_k,
            r.provoked,
        ));
        let hurt_by = shootable.hurt_by.take();
        let harm = std::mem::take(&mut shootable.harm);
        r.temper.cool(dt);
        let mood = if side == Side::Friend {
            let max_hp = r.max_hp;
            r.temper.feel(harm, max_hp)
        } else {
            Mood::Calm
        };
        if side == Side::Friend && harm.hits > 0.0 {
            let call = if mood == Mood::FedUp {
                Call::Traitor
            } else {
                Call::CheckFire
            };
            callouts.shout(me, tf.translation, side, r.role, call);
        }
        // Who hit it last is paid back first; the player's hit makes an enemy (or a provoked one) angry.
        match hurt_by {
            Some(Attacker::Player) if side != Side::Friend => {
                r.payback = Some((Tgt::Player, crate::tactics::PAYBACK));
                if side == Side::Enemy || provoke {
                    r.anger = crate::tactics::ANGER;
                }
            }
            Some(Attacker::Ent(e)) => r.payback = Some((Tgt::Ent(e), crate::tactics::PAYBACK)),
            _ => {}
        }
        let reaction = match (hurt_by, mood) {
            (_, Mood::FedUp) if provoke => Reaction::Provoked,
            (_, Mood::FedUp) => Reaction::Flee,
            (Some(Attacker::Player), _) => hit_by_player(side, provoke),
            _ => Reaction::None,
        };
        match reaction {
            Reaction::Provoked => {
                angry |= !r.provoked;
                r.provoked = true;
                r.swayed = None;
                provoked_at.push(tf.translation);
                if side == Side::Friend {
                    r.payback = Some((Tgt::Player, crate::tactics::PAYBACK));
                    r.anger = crate::tactics::ANGER;
                }
            }
            Reaction::Flee => r.scared = SCARED,
            Reaction::None => {}
        }
        match hurt_by {
            Some(Attacker::Ent(e)) if side == Side::Neutral => {
                r.grudge = Some((Tgt::Ent(e), GRUDGE));
            }
            _ => {}
        }
    }
    if !provoked_at.is_empty() {
        for (_, tf, mut r, _, _, _) in &mut rivals {
            let side = r.swayed.unwrap_or(rival_side(
                r.neutral_roll,
                r.side_roll,
                neutral_k,
                enemy_k,
                r.provoked,
            ));
            if side == Side::Neutral
                && provoked_at
                    .iter()
                    .any(|p| p.distance(tf.translation) < PROVOKE_NEAR)
            {
                r.provoked = true;
            }
        }
    }

    // Everything that can be shot at, once per frame.
    let mut seen: Vec<Seen> = Vec::new();
    if !player.dead {
        seen.push(Seen {
            tgt: Tgt::Player,
            at: eye - Vec3::Y * 0.4,
            range: (exposure.0 * SIGHT_FACTOR()).max(MIN_SIGHT()),
            group: Group::Player,
            side: Side::Friend,
            open: player.since_spawn > GRACE(),
            hunts: false,
            bonus: 0.0,
            big: false,
            power: crate::tactics::player_power(
                player.health / player.max_health().max(1.0),
                tuning.arsenal.weapons().len(),
                player.god,
            ),
            prize: false,
        });
    }
    for (e, tf, s, b, sided) in &others {
        let center = s.center(tf.translation);
        // Creatures (not pets).
        if b.0 != Kind::Dog {
            continue;
        }
        let (range, bonus) = (sight * 0.8, 0.0);
        seen.push(Seen {
            tgt: Tgt::Ent(e),
            at: center,
            range,
            group: sided.group,
            side: sided.side,
            open: true,
            hunts: sided.hunts,
            bonus,
            big: b.0 == Kind::Dog && s.height >= BIG_BODY,
            power: match b.0 {
                Kind::Dog if s.height >= BIG_BODY => 1.5,
                Kind::Dog => 0.5,
                _ => 0.3,
            },
            prize: false,
        });
    }
    // Sides from the shares, live; rivals of the other side are targets too.
    let snapshot: Vec<(Entity, Vec3, Side)> = rivals
        .iter()
        .map(|(e, tf, r, _, _, _)| {
            let side = r.swayed.unwrap_or(rival_side(
                r.neutral_roll,
                r.side_roll,
                neutral_k,
                enemy_k,
                r.provoked,
            ));
            (e, tf.translation, side)
        })
        .collect();
    // Each rival's place, side, health share and role (medics look for the hurt), and the healing they give.
    let shares: Vec<(Entity, Vec3, Side, f32, Role)> = rivals
        .iter()
        .filter_map(|(e, tf, r, s, _, _)| {
            let side = snapshot.iter().find(|x| x.0 == e)?.2;
            Some((e, tf.translation, side, s.hp / r.max_hp.max(1.0), r.role))
        })
        .collect();
    let mut heals: Vec<(Entity, f32)> = Vec::new();
    // Where each rival heads (its cover, its slot), so another does not pick the same place.
    let holds: Vec<(Entity, Vec3)> = rivals
        .iter()
        .map(|(e, _, r, _, _, _)| (e, r.goal.dest()))
        .collect();
    for (e, _, r, s, _, _) in &rivals {
        let gun = r.gun(common_gun);
        let gun_power = if r.god > 0.0 {
            100.0
        } else {
            crate::tactics::weapon_power(gun.damage, gun.gap)
        };
        let Some((_, p, side)) = snapshot.iter().find(|x| x.0 == e) else {
            continue;
        };
        seen.push(Seen {
            tgt: Tgt::Ent(e),
            at: *p + Vec3::Y * 1.2,
            range: sight,
            group: Group::Player,
            side: *side,
            open: true,
            hunts: false,
            bonus: 0.0,
            big: false,
            power: crate::tactics::power(s.hp / r.max_hp.max(1.0), gun_power, r.artifacts)
                * r.role.power(),
            prize: r.artifacts > 0,
        });
    }
    let arts: Vec<(Entity, Vec3)> = artifacts
        .iter()
        .map(|(e, tf)| (e, tf.translation))
        .collect();
    // Everything lying there to take: artifacts, supplies, weapons.
    let prizes: Vec<(Entity, Vec3, Prize)> = arts
        .iter()
        .map(|(e, p)| (*e, *p, Prize::Artifact))
        .chain(
            supplies
                .iter()
                .map(|(e, s)| (e, s.base, Prize::Supply(s.kind))),
        )
        .chain(weapons.iter().map(|(e, w)| {
            let g = rival_gun(Some(&w.found().weapon));
            (
                e,
                w.base,
                Prize::Weapon(crate::tactics::weapon_power(g.damage, g.gap)),
            )
        }))
        .collect();

    let mut damage: Vec<(Tgt, f32, Entity)> = Vec::new();
    let mut taken: Vec<Entity> = Vec::new();
    let mut weapon_drops: Vec<(crate::arsenal::Found, Vec3)> = Vec::new();
    let mut searches = 1usize;
    let mut fighting: Vec<(Vec3, Side)> = Vec::new();
    let mut new_intel = RivalIntel {
        plan: squad.plan,
        squad: squad.orders.len(),
        angry: intel.angry || angry,
        ducked: intel.ducked,
        dodged: intel.dodged,
        sidearm: intel.sidearm,
        posts: intel.posts,
        demolish: intel.demolish,
        demolished: intel.demolished,
        doctrine_news: intel.doctrine_news.take(),
        coach: std::mem::take(&mut intel.coach),
        ..default()
    };

    for (me, mut tf, mut r, mut shootable, mut blip, mut sided) in &mut rivals {
        let r = &mut *r;
        let pos = tf.translation;
        let role = r.role;
        // Side, live from the shares.
        let side = r.swayed.unwrap_or(rival_side(
            r.neutral_roll,
            r.side_roll,
            neutral_k,
            enemy_k,
            r.provoked,
        ));
        let enemy = side == Side::Enemy;
        if side != r.side {
            r.side = side;
            r.target = None;
            r.think_in = 0.0;
        }
        blip.1 = !enemy;
        sided.side = side;
        // The player's call: a friend within reach comes and stays near for a while.
        let feet = player.feet();
        if rally_now && side == Side::Friend && pos.distance(feet) < RALLY_RANGE {
            r.rally = RALLY_TIME;
            callouts.shout(me, pos, side, role, Call::Coming);
            r.think_in = 0.0;
        }
        r.rally = (r.rally - dt).max(0.0);
        let rallied = r.rally > 0.0 && side == Side::Friend && !player.dead;
        if let Some((_, left)) = &mut r.grudge {
            *left -= dt;
        }
        if r.grudge.is_some_and(|g| g.1 <= 0.0) || side != Side::Neutral {
            r.grudge = None;
        }
        r.scared = (r.scared - dt).max(0.0);
        r.anger = (r.anger - dt).max(0.0);
        r.duck = (r.duck - dt).max(0.0);
        r.dodge_cool = (r.dodge_cool - dt).max(0.0);
        r.hunker = (r.hunker - dt).max(0.0);
        r.regroup_cool = (r.regroup_cool - dt).max(0.0);
        if let Some((_, left)) = &mut r.regroup {
            *left -= dt;
        }
        if r.regroup.is_some_and(|g| g.1 <= 0.0) || side == Side::Friend {
            r.regroup = None;
        }
        r.lie_low = (r.lie_low - dt).max(0.0);
        r.jet = (r.jet - dt).max(0.0);
        let gun = r.gun(common_gun);
        let ammo = r.wants_ammo();
        // God mode: its health held out of reach, back as it was when the time is up.
        if r.god > 0.0 {
            r.god -= dt;
            if r.god <= 0.0 {
                r.god = 0.0;
                shootable.hp = r.god_hp;
                r.last_hp = r.god_hp;
            } else {
                shootable.hp = GOD_HP;
                r.last_hp = GOD_HP;
            }
        }
        if let Some((_, left)) = &mut r.payback {
            *left -= dt;
        }
        if r.payback.is_some_and(|p| p.1 <= 0.0) {
            r.payback = None;
        }
        let angry = enemy && (r.anger > 0.0 || r.provoked);
        // Health: scaled by the knob, hurt clock, healing.
        let max = HP() * health_k * r.hp_k;
        if r.god <= 0.0 && (max - r.max_hp).abs() > 0.01 {
            shootable.hp *= max / r.max_hp;
            r.max_hp = max;
            r.last_hp = shootable.hp;
        }
        if shootable.hp < r.last_hp - 0.01 {
            r.since_hurt = 0.0;
            // Badly hurt with a medic of its side near: calls it; else now and then "I'm hit!".
            let medic_near = shares.iter().any(|x| {
                x.0 != me && x.2 == side && x.4 == Role::Medic && x.1.distance(pos) < 40.0
            });
            if shootable.hp < r.max_hp * 0.45 && medic_near {
                callouts.shout(me, pos, side, role, Call::Medic);
            } else if r.rng.chance(0.4) {
                callouts.shout(me, pos, side, role, Call::Hit);
            }
        }
        r.since_hurt = (r.since_hurt + dt).min(1e6);
        // A medic heals itself sooner.
        let heal_after = HEAL_AFTER() * if role == Role::Medic { 0.5 } else { 1.0 };
        if r.since_hurt > heal_after && r.god <= 0.0 {
            shootable.hp = (shootable.hp + HEAL_RATE() * dt).min(r.max_hp);
        }
        r.last_hp = shootable.hp;

        let smart = (r.smart * smart_k).min(1.0);
        let my_eye = pos + Vec3::Y * if r.crouch { LOW() - 0.2 } else { EYE() } * size;
        // Perception: the best visible foe by priority (`tactics::priority`: what hit it last, the player
        // only when angry at it, a prize, what is close; a friend takes on what hunts the player first; a
        // neutral one only what attacked it).
        let grudge = r.grudge.map(|g| g.0);
        let payback = r.payback.map(|p| p.0);
        let hostile = |s: &Seen| {
            s.tgt != Tgt::Ent(me)
                && (Some(s.tgt) == grudge
                    || (s.open && foe((Group::Player, side), (s.group, s.side))))
        };
        let foe = seen
            .iter()
            .filter(|s| hostile(s))
            .filter_map(|s| {
                let d = s.at.distance(my_eye);
                let first = if side == Side::Friend && s.hunts {
                    12.0
                } else {
                    0.0
                };
                let value = crate::tactics::priority(
                    d,
                    s.tgt == Tgt::Player,
                    angry,
                    Some(s.tgt) == payback,
                    s.prize,
                ) - s.bonus
                    - first;
                (d < s.range && d < RANGE() && !level.blocked(my_eye, s.at)).then_some((s, value))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| (s.tgt, s.at));
        // The odds near it: its side's power (itself, its side's players, the player for a friend) against
        // the foes' (`tactics::stance`).
        let near = crate::tactics::NEAR;
        let mine: f32 = seen
            .iter()
            .filter(|s| s.at.distance(pos) < near)
            .filter(|s| {
                s.tgt == Tgt::Ent(me)
                    || (s.group == Group::Player
                        && s.side == side
                        && (s.tgt != Tgt::Player || side == Side::Friend))
            })
            .map(|s| s.power)
            .sum();
        let theirs: f32 = seen
            .iter()
            .filter(|s| s.at.distance(pos) < near && hostile(s))
            .map(|s| s.power)
            .sum();
        if enemy
            && seen.first().is_some_and(|s| s.tgt == Tgt::Player)
            && !level.blocked(my_eye, eye)
            && eye.distance(my_eye) < seen[0].range
        {
            r.knows = Some((reachable(&level, &player), now));
        }
        if let (Some(sq), true) = (squad.seen, squad.orders.contains_key(&me)) {
            r.knows = Some(sq);
        }
        match (foe, r.target) {
            (Some((t, _)), Some((old, _))) if t == old => r.seen_for += dt,
            (Some((t, at)), old) => {
                r.seen_for = 0.0;
                r.react = r.rng.range(REACT().0, REACT().1) * (1.6 - smart);
                if enemy && t == Tgt::Player && old.is_none_or(|o| o.0 != Tgt::Player) {
                    callouts.shout(me, pos, side, role, Call::Spotted);
                }
                // A friend that sees a foe the player does not (a wall between, or out of the view):
                // where it is from the player.
                let from = flat(at - eye);
                let unseen = level.blocked(eye, at)
                    || from
                        .normalize_or_zero()
                        .dot(flat(*camera.forward()).normalize_or_zero())
                        < 0.55;
                if side == Side::Friend && !player.dead && unseen {
                    let what = match t {
                        Tgt::Ent(e) => shares
                            .iter()
                            .find(|x| x.0 == e)
                            .map_or("creature".to_string(), |x| format!("enemy {}", x.4.name())),
                        Tgt::Player => "enemy".to_string(),
                    };
                    let pick = r.rng.below(3);
                    callouts.shout_text(
                        me,
                        pos,
                        side,
                        role,
                        Call::Sighting,
                        crate::callouts::sighting(&what, from, from.length(), pick),
                    );
                }
            }
            (None, _) => r.seen_for = 0.0,
        }
        r.target = foe;

        // The player aims at it (the crosshair on or near it, and it sees the player): after a moment
        // (`tactics::AIM_NOTICE`, a dumb one slower) it gets off the line of fire. In cover that hides it
        // crouched it gets down behind it (`tactics::HUNKER`); else it runs into cover hidden from the player,
        // else sideways out of the line. A neutral one that bears no grudge runs away.
        let player_range = seen
            .first()
            .filter(|s| s.tgt == Tgt::Player)
            .map(|s| s.range);
        let body = pos + Vec3::Y * 1.0 * size;
        let aimed = side != Side::Friend
            && r.moving.is_none()
            && player_range.is_some_and(|range| eye.distance(my_eye) < range)
            && crate::tactics::aimed_at(eye, *camera.forward(), body, size)
            && !level.blocked(my_eye, eye);
        r.aimed = if aimed {
            r.aimed + dt
        } else {
            (r.aimed - 2.0 * dt).max(0.0)
        };
        // A scout notices sooner; a tank in the open walks on (it gets down only behind cover).
        let notice = r.notice * (1.6 - smart) * if role == Role::Scout { 0.6 } else { 1.0 };
        let low_cover = level.blocked(eye, pos + Vec3::Y * (LOW() - 0.15) * size);
        if r.aimed > notice
            && r.dodge_cool <= 0.0
            && r.duck <= 0.0
            && (role != Role::Tank || low_cover)
        {
            r.aimed = 0.0;
            r.dodge_cool = crate::tactics::DODGE_COOL;
            r.notice = r
                .rng
                .range(crate::tactics::AIM_NOTICE.0, crate::tactics::AIM_NOTICE.1);
            new_intel.dodged += 1;
            let neutral = side == Side::Neutral && !r.provoked && r.grudge.is_none();
            let call = if neutral {
                Call::DontShoot
            } else {
                Call::Aimed
            };
            callouts.shout(me, pos, side, role, call);
            if neutral {
                r.scared = r.scared.max(SCARED * 0.5);
                r.think_in = 0.0;
            } else if low_cover {
                r.hunker = crate::tactics::HUNKER * r.rng.range(0.8, 1.3);
            } else {
                r.duck = crate::tactics::DUCK_TIME;
                let to = hidden_spot(&level, &spots.0, pos, eye, 8.0 + 10.0 * smart)
                    .or_else(|| cover_from(&level, pos, eye, 8.0, false, &[]))
                    .unwrap_or_else(|| {
                        let dist = r.rng.range(3.5, 6.5);
                        on_ground(
                            &level,
                            crate::tactics::dodge(pos, eye, r.rng.chance(0.5), dist),
                        )
                    });
                r.goal = Goal::Duck(to);
                r.path.clear();
                r.path_to = None;
                r.want_search = None;
                r.think_in = THINK();
            }
        }

        // Decide.
        r.think_in -= dt;
        if r.think_in <= 0.0 {
            r.think_in = THINK() * r.rng.range(0.8, 1.2);
            let hiding = night && r.hide_roll < hide_k;
            let hurt = shootable.hp < r.max_hp * FLEE_HP();
            // Fight, duck or avoid the foe in sight (`tactics::stance`): angry at it, it takes worse odds;
            // a friend near the player stands by it.
            let hit = r.since_hurt < THINK() * 1.5;
            // An enemy that has the player in its sights calls on it to give up when the player is weak or
            // they are three or more near it.
            if enemy && matches!(foe, Some((Tgt::Player, _))) && r.seen_for >= r.react {
                let mates = shares
                    .iter()
                    .filter(|x| x.2 == Side::Enemy && x.1.distance(pos) < 30.0)
                    .count();
                if player.health < player.max_health() * 0.4 || mates >= 3 {
                    callouts.shout(me, pos, side, role, Call::Surrender);
                }
            }
            let stance = foe.map(|(t, at)| {
                let prize = seen.iter().any(|s| s.tgt == t && s.prize);
                let mad = angry
                    || Some(t) == payback
                    || Some(t) == grudge
                    || (side == Side::Friend
                        && !player.dead
                        && player.feet().distance(pos) < crate::tactics::NEAR);
                // In cover: the foe does not see its lower body (a wall, a parapet, a window sill).
                let in_cover = level.blocked(at, pos + Vec3::Y * 0.7 * size);
                role.stance(crate::tactics::stance(
                    mine, theirs, mad, prize, smart, hit, in_cover,
                ))
            });
            r.avoiding = stance == Some(Stance::Avoid);
            if r.avoiding {
                r.lie_low = crate::tactics::LIE_LOW;
            }
            // Places the other rivals near it hold or head for (no two take the same cover).
            let held: Vec<Vec3> = holds
                .iter()
                .filter(|h| h.0 != me && h.1.distance(pos) < 40.0)
                .map(|h| h.1)
                .collect();
            let goal = if let (true, Some((_, at))) = (hurt, foe) {
                // Badly hurt: away into a place hidden from it, else straight away from it.
                hidden_spot(&level, &spots.0, pos, at, 30.0)
                    .or_else(|| cover_from(&level, pos, at, 12.0, false, &held))
                    .map_or_else(
                        || {
                            Goal::Flee(on_ground(
                                &level,
                                pos + flat(pos - at).normalize_or(Vec3::X) * 20.0,
                            ))
                        },
                        Goal::Flee,
                    )
            } else if r.scared > 0.0 {
                // Shot (or aimed at) by the player and not out for a fight: away into cover.
                match r.goal {
                    Goal::Flee(p) => Goal::Flee(p),
                    _ => hidden_spot(&level, &spots.0, pos, eye, 30.0).map_or_else(
                        || {
                            Goal::Flee(on_ground(
                                &level,
                                pos + flat(pos - eye).normalize_or(Vec3::X) * 25.0,
                            ))
                        },
                        Goal::Flee,
                    ),
                }
            } else if let (Goal::Duck(p), true) = (r.goal, r.duck > 0.0) {
                // Still running off the line of fire.
                Goal::Duck(p)
            } else if let (Some(Stance::Duck), Some((_, at)), Some((p, _))) =
                (stance, foe, r.regroup)
            {
                // Hit in the open while falling back: into cover first (else on toward the rally point).
                r.duck = crate::tactics::DUCK_TIME;
                new_intel.ducked += 1;
                Goal::Duck(
                    hidden_spot(&level, &spots.0, pos, at, 10.0 + 10.0 * smart)
                        .or_else(|| cover_from(&level, pos, at, 8.0, false, &held))
                        .unwrap_or(p),
                )
            } else if let Some((p, _)) = r.regroup {
                // The band falls back together (`share_in_bands`), firing at what follows.
                Goal::Regroup(p)
            } else if let (Some(Stance::Avoid), Some((_, at))) = (stance, foe) {
                // Too weak, or nothing to gain: into a building or behind walls, away from it.
                match r.goal {
                    Goal::Hide(p) if level.blocked(at, p + Vec3::Y * 1.2) => Goal::Hide(p),
                    _ => hidden_spot(&level, &spots.0, pos, at, 40.0)
                        .or_else(|| cover_from(&level, pos, at, 12.0, false, &held))
                        .map_or_else(
                            || {
                                Goal::Flee(on_ground(
                                    &level,
                                    pos + flat(pos - at).normalize_or(Vec3::X) * 25.0,
                                ))
                            },
                            Goal::Hide,
                        ),
                }
            } else if let Some(order) = squad.orders.get(&me) {
                match (*order, foe) {
                    // At its slot with the target in sight: fights from a post there, peeking out.
                    (Goal::Slot(slot), Some((_, at))) if slot.distance(pos) < 6.0 => match r.goal {
                        Goal::Peek(c, h, out) if c.distance(slot) < 4.0 => Goal::Peek(c, h, out),
                        _ => post_at(&level, &trunks, slot, at, size).unwrap_or(*order),
                    },
                    (order, _) => order,
                }
            } else if rallied && player.feet().distance(pos) > RALLY_NEAR + 2.0 {
                // Called by the player: next to it, on its own side.
                let back = flat(pos - player.feet()).normalize_or(Vec3::X);
                Goal::Follow(on_ground(&level, player.feet() + back * RALLY_NEAR))
            } else if let Some(p) = (role == Role::Medic)
                .then(|| {
                    shares
                        .iter()
                        .filter(|x| x.0 != me && x.2 == side && x.3 < crate::tactics::MEDIC_HURT)
                        .filter(|x| x.1.distance(pos) < crate::tactics::MEDIC_CALL)
                        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                        .map(|x| x.1)
                })
                .flatten()
                .filter(|p| p.distance(pos) > crate::tactics::MEDIC_REACH * 0.5)
                && foe.is_none_or(|(_, at)| at.distance(pos) > 15.0)
            {
                // A medic goes to the nearest hurt one of its side (no foe close): next to it, on its side.
                Goal::Follow(on_ground(
                    &level,
                    p + flat(pos - p).normalize_or(Vec3::X) * 2.0,
                ))
            } else if let Some((_, at)) = foe
                && !(hiding && at.distance(pos) > HIDE_SHOOT())
            {
                let away = flat(pos - at).normalize_or(Vec3::X);
                let sniper = role == Role::Sniper;
                let aside =
                    Vec3::new(-away.z, 0.0, away.x) * if r.rng.chance(0.5) { 1.0 } else { -1.0 };
                // Its lower body hidden from the target (a wall, a sill, a parapet, a trunk).
                let covered = |p: Vec3| {
                    let q = p + Vec3::Y * 0.7 * size;
                    level.blocked(at, q) || trunks.blocked(at, q)
                };
                let sees = |p: Vec3| sees_from(&level, &trunks, at, p, size);
                let hidden = |p: Vec3| hidden_from(&level, &trunks, at, p, size);
                // How far it looks for cover to fight from: a sniper far, and far from the target.
                let reach = if sniper {
                    crate::tactics::SNIPER_REACH
                } else {
                    12.0 * (0.5 + smart)
                };
                let far_enough = |p: Vec3| !sniper || p.distance(at) >= crate::tactics::SNIPER_FAR;
                // Hidden places to fall back on: a cover spot, a tree, cover found on the spot.
                let hide_near = |radius: f32| {
                    hidden_spot(&level, &spots.0, pos, at, radius)
                        .filter(|p| {
                            held.iter()
                                .all(|h| h.distance(*p) > crate::tactics::MATE_GAP)
                        })
                        .or_else(|| tree_cover(&level, &trunks, pos, at, radius, &held, size))
                        .or_else(|| cover_from(&level, pos, at, radius.min(14.0), false, &held))
                };
                if sniper && at.distance(pos) < crate::tactics::SNIPER_CLOSE {
                    // A sniper with the foe close: backs away out of sight (farther from the foe), else
                    // straight back; it fires its sidearm while it goes (`tactics::sniper_pistol`).
                    r.duck = crate::tactics::DUCK_TIME;
                    Goal::Duck(
                        hidden_spot(&level, &spots.0, pos + away * 12.0, at, 20.0)
                            .or_else(|| {
                                tree_cover(
                                    &level,
                                    &trunks,
                                    pos + away * 10.0,
                                    at,
                                    14.0,
                                    &held,
                                    size,
                                )
                            })
                            .filter(|p| p.distance(at) > at.distance(pos) + 4.0)
                            .unwrap_or_else(|| on_ground(&level, pos + away * 14.0 + aside * 3.0)),
                    )
                } else if stance == Some(Stance::Duck) {
                    // Hit in the open: into cover hidden from it, else back and aside.
                    r.duck = crate::tactics::DUCK_TIME;
                    new_intel.ducked += 1;
                    Goal::Duck(
                        hide_near(10.0 + 10.0 * smart)
                            .unwrap_or_else(|| on_ground(&level, pos + away * 6.0 + aside * 4.0)),
                    )
                } else if let (Some(left), false, true) =
                    (r.reload.map(|t| gun.reload - t), covered(pos), smart > 0.3)
                    && !matches!(r.goal, Goal::Peek(..))
                    && let Some(c) = hide_near(8.0 + 6.0 * smart)
                {
                    // Reloading in the open: behind a wall until the gun is full (at a post it hides there).
                    r.duck = left.max(0.5);
                    Goal::Duck(c)
                } else if let Goal::Peek(c, h, out) = r.goal
                    && c.distance(pos) < reach + 4.0
                    && far_enough(c)
                    && sees(c)
                    && hidden(h)
                {
                    // Its post still sees the target and hides it: it holds it.
                    Goal::Peek(c, h, out)
                } else {
                    // A post to fight from: a cover spot that sees the target (hiding it to the chest first;
                    // a sniper's far off and high), with a hidden place next to it; else a hidden place
                    // (a cover spot, a tree, a wall) with a place next to it that sees the target; it never
                    // stands in the open. Only with nothing of that it side-steps across the line of fire.
                    let near: Vec<Vec3> = spots
                        .0
                        .iter()
                        .map(|s| s.pos)
                        .filter(|p| p.distance(pos) < reach && sees(*p) && far_enough(*p))
                        .filter(|p| {
                            held.iter()
                                .all(|h| h.distance(*p) > crate::tactics::MATE_GAP)
                        })
                        .collect();
                    let best = |only_covered: bool| {
                        near.iter()
                            .copied()
                            .filter(|p| !only_covered || covered(*p))
                            .filter_map(|p| {
                                let score = if sniper {
                                    crate::tactics::sniper_score(
                                        p.distance(pos),
                                        p.distance(at),
                                        p.y - at.y,
                                    )?
                                } else {
                                    p.distance(pos)
                                };
                                Some((p, score))
                            })
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(p, _)| p)
                    };
                    let shoot_from = best(true).or_else(|| best(false)).or_else(|| {
                        cover_from(&level, pos, at, reach.max(6.0), true, &held)
                            .filter(|p| far_enough(*p))
                    });
                    let post = shoot_from
                        .and_then(|c| post_at(&level, &trunks, c, at, size))
                        .or_else(|| {
                            let h = hide_near(reach.max(10.0))?;
                            post_from(&level, &trunks, h, at, size)
                                .filter(|g| far_enough(g.dest_out()))
                        });
                    match (post, shoot_from) {
                        (Some(g), _) => g,
                        (None, _) if sniper && at.distance(pos) < crate::tactics::SNIPER_FAR => {
                            // A sniper too close with no far post: away out of sight to gain distance.
                            r.duck = crate::tactics::DUCK_TIME;
                            Goal::Duck(
                                hidden_spot(&level, &spots.0, pos + away * 15.0, at, 20.0)
                                    .unwrap_or_else(|| on_ground(&level, pos + away * 15.0)),
                            )
                        }
                        (None, Some(c)) => Goal::Fight(c),
                        (None, None) => {
                            r.strafe_left = !r.strafe_left;
                            let side_way = Vec3::new(-away.z, 0.0, away.x)
                                * if r.strafe_left { 1.0 } else { -1.0 };
                            let step = r.rng.range(2.0, 4.5)
                                * (0.6 + 0.4 * smart)
                                * if role == Role::Scout { 1.4 } else { 1.0 };
                            Goal::Fight(on_ground(&level, pos + side_way * step))
                        }
                    }
                }
            } else if let Goal::Peek(c, h, out) = r.goal
                && now - r.fought < crate::tactics::POST_MEMORY
            {
                // Its target out of sight (it hides, or the target does): it holds its post a while,
                // peeking out now and then.
                Goal::Peek(c, h, out)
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
            } else if let (Goal::Hide(p), true) = (r.goal, r.lie_low > 0.0) {
                // Out of the fight it avoided: lies low where it hid for a while.
                Goal::Hide(p)
            } else if let Some(p) = r
                .focus
                .and_then(|(t, i, n, c)| crate::tactics::flank(t, c, i, n))
            {
                // A band mate fights: round its target, from cover near the place (`tactics::flank`).
                Goal::Slot(cover_near(&spots.0, p, &[]).unwrap_or_else(|| on_ground(&level, p)))
            } else if let (true, Some((p, t))) = (angry, r.knows)
                && now - t < MEMORY()
                && p.distance(pos) > 2.0
            {
                // Angry at the player: traces it to kill it; a plain enemy minds its own business.
                Goal::Hunt(p)
            } else if let Some(p) = (side == Side::Friend && !player.dead)
                .then(|| escort.prey.get(&me))
                .flatten()
                .and_then(|f| escort.known.iter().find(|k| k.0 == *f))
                .map(|k| k.1)
            {
                // Sent at an enemy by the escort (`escort`): search and destroy.
                Goal::Hunt(on_ground(&level, p))
            } else if let Some((e, p)) = (side == Side::Friend && !player.dead)
                .then(|| {
                    arts.iter()
                        .filter(|(e, p)| {
                            p.distance(pos) < FRIEND_PICKUP
                                && p.distance(player.feet()) < crate::escort::HUNT
                                && !taken.contains(e)
                        })
                        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                })
                .flatten()
            {
                // A friend picks up an artifact near it, not far from the player.
                Goal::Grab(*e, on_ground(&level, *p))
            } else if let Some(&post) = (side == Side::Friend && !player.dead)
                .then(|| escort.posts.get(&me))
                .flatten()
            {
                // Its post round the player, ahead of its moves (`escort`).
                Goal::Follow(on_ground(&level, post))
            } else if let Some((e, p)) = Some(()).and_then(|_| {
                // What lies near worth taking (`prize_worth`): the nearest by its worth; in a band only
                // what is close to it; a friend only a health pack or rounds it needs, near by (the rest
                // is the player's).
                let reach = if bands.slots.contains_key(&me) || side == Side::Friend {
                    40.0
                } else {
                    120.0
                };
                let hurt = shootable.hp < r.max_hp * 0.7;
                let own = crate::tactics::weapon_power(gun.damage, gun.gap);
                prizes
                    .iter()
                    .filter(|(e, p, _)| p.distance(pos) < reach && !taken.contains(e))
                    .filter(|(_, _, what)| side != Side::Friend || friend_takes(*what))
                    .filter_map(|(e, p, what)| {
                        prize_worth(*what, hurt, own, ammo).map(|w| (*e, *p, p.distance(pos) - w))
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                    .map(|(e, p, _)| (e, p))
            }) {
                Goal::Grab(e, on_ground(&level, p))
            } else if let Some(&p) = bands.slots.get(&me) {
                // In a band (`bands`): the player seen near lately, it watches that place from cover near
                // its place in the band (a spot that hides it to the chest, else cover found on the spot,
                // else wholly hidden); else its place in the column behind the leader.
                let watch = r
                    .knows
                    .filter(|(at, t)| now - t < WATCH_FRESH && at.distance(pos) < WATCH_NEAR);
                let current = r.goal;
                let cover = watch.and_then(|(at, _)| {
                    let at = at + Vec3::Y * 1.2;
                    if let Goal::Slot(c) = current
                        && c.distance(p) < COVER_NEAR() + 4.0
                        && level.blocked(at, c + Vec3::Y * 0.7)
                    {
                        return Some(c);
                    }
                    let mut near: Vec<Vec3> = spots
                        .0
                        .iter()
                        .map(|s| s.pos)
                        .filter(|s| s.distance(p) < COVER_NEAR() && s.distance(at) > 8.0)
                        .filter(|s| held.iter().all(|h| h.distance(*s) > 1.5))
                        .filter(|s| level.blocked(at, *s + Vec3::Y * 0.7))
                        .collect();
                    near.sort_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
                    near.iter()
                        .copied()
                        .find(|s| !level.blocked(*s + Vec3::Y * EYE(), at))
                        .or_else(|| near.first().copied())
                        .or_else(|| cover_from(&level, on_ground(&level, p), at, 8.0, true, &held))
                        .or_else(|| cover_from(&level, on_ground(&level, p), at, 8.0, false, &held))
                });
                match cover {
                    Some(c) => Goal::Slot(c),
                    None => Goal::Follow(on_ground(&level, p)),
                }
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
            if let Goal::Peek(c, ..) = goal
                && !matches!(r.goal, Goal::Peek(old, ..) if old.distance(c) < 1.0)
            {
                // A new post: to its hidden place first, out soon after.
                r.peek_t = r.rng.range(0.3, 0.8);
                r.peek_shots = 0;
                new_intel.posts += 1;
            }
            r.goal = goal;
        }
        if let Goal::Hide(_) = r.goal {
            new_intel.hiding += 1;
        }
        new_intel.avoiding += usize::from(r.avoiding || r.lie_low > 0.0);
        new_intel.ducking += usize::from(matches!(r.goal, Goal::Duck(_)) && r.duck > 0.0);
        new_intel.regrouping += usize::from(r.regroup.is_some());
        if enemy && pos.distance(player.feet()) < 60.0 {
            new_intel.roles[Role::ALL.iter().position(|x| *x == role).unwrap_or(0)] += 1;
        }
        // A medic heals the most hurt one of its side within reach that it sees (a friendly medic the
        // player too, when the player is the most hurt).
        if role == Role::Medic {
            let patient = shares
                .iter()
                .filter(|x| x.0 != me && x.2 == side && x.3 < 0.98)
                .filter(|x| x.1.distance(pos) < crate::tactics::MEDIC_REACH)
                .filter(|x| !level.blocked(my_eye, x.1 + Vec3::Y * 1.2))
                .min_by(|a, b| a.3.total_cmp(&b.3))
                .map(|x| (x.0, x.3));
            let player_share = player.health / player.max_health().max(1.0);
            let heal_player = side == Side::Friend
                && !player.dead
                && player_share < 0.98
                && player.feet().distance(pos) < crate::tactics::MEDIC_REACH
                && patient.is_none_or(|p| player_share < p.1)
                && !level.blocked(my_eye, eye);
            if heal_player {
                player.health =
                    (player.health + crate::tactics::MEDIC_RATE * dt).min(player.max_health());
                new_intel.healing += 1;
                callouts.shout(me, pos, side, role, Call::Healing);
            } else if let Some((e, _)) = patient {
                heals.push((e, crate::tactics::MEDIC_RATE * dt));
                new_intel.healing += 1;
                callouts.shout(me, pos, side, role, Call::Healing);
            }
        }
        new_intel.mad += usize::from(angry);
        // Hunting the player: an enemy aiming at it or on its way to it.
        sided.hunts = enemy
            && (matches!(foe, Some((Tgt::Player, _)))
                || (angry && matches!(r.goal, Goal::Hunt(_)))
                || (squad.orders.contains_key(&me)
                    && matches!(r.goal, Goal::Slot(_) | Goal::Breach(_))));

        // At a post: hidden a while, out for a few shots, hidden again (`tactics::PEEK_HIDE`).
        if foe.is_some() {
            r.fought = now;
        }
        if let Goal::Peek(c, h, out) = r.goal {
            let there = flat(r.goal.dest() - pos).length() < 0.8;
            let flip = if out {
                if there || foe.is_some() {
                    r.peek_t -= dt;
                }
                r.peek_t <= 0.0
                    || r.peek_shots >= r.peek_want
                    || r.reload.is_some()
                    || r.hunker > 0.0
            } else {
                if there {
                    r.peek_t -= dt;
                }
                r.peek_t <= 0.0 && r.reload.is_none() && r.hunker <= 0.0
            };
            if flip {
                if out {
                    r.peek_t = r
                        .rng
                        .range(crate::tactics::PEEK_HIDE.0, crate::tactics::PEEK_HIDE.1)
                        * (1.3 - 0.5 * smart);
                } else {
                    let (few, most) = crate::tactics::PEEK_SHOTS;
                    r.peek_t = crate::tactics::PEEK_OUT + r.react;
                    r.peek_shots = 0;
                    r.peek_want = few + r.rng.below(most - few + 1);
                }
                r.goal = Goal::Peek(c, h, !out);
                r.path.clear();
                r.path_to = None;
            }
            new_intel.peeking += 1;
        }
        if let Some((_, at)) = foe {
            fighting.push((pos, side));
            // Standing where it fights with its lower body in the target's sight (out at a post is fine).
            let q = pos + Vec3::Y * 0.7 * size;
            if !matches!(
                r.goal,
                Goal::Peek(_, _, true) | Goal::Duck(_) | Goal::Flee(_)
            ) && r.moving.is_none()
                && flat(r.goal.dest() - pos).length() < 0.8
                && !level.blocked(at, q)
                && !trunks.blocked(at, q)
            {
                new_intel.open += 1;
            }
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
                let path = find_path(&level, p, to, reach, Instant::now() + SEARCH_TIME);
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
                // With a jetpack it flies there instead (an arc over what is between).
                if short && r.jet > 0.0 {
                    r.path.clear();
                    r.moving = Some(Move {
                        from: p,
                        to,
                        t: 0.0,
                        dur: (to.distance(p) / JET_SPEED).max(0.6),
                        arc: (to.y - p.y).max(0.0) * 0.5 + 4.0,
                        tie: None,
                    });
                } else if let Some(m) = rope {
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
        // Take what lies within reach: a friend only artifacts; a weapon only a better one (the old one is
        // dropped there).
        let hurt = shootable.hp < r.max_hp * 0.7;
        let own = crate::tactics::weapon_power(gun.damage, gun.gap);
        if let Some(&(e, at, what)) = prizes.iter().find(|(e, a, what)| {
            a.distance(p + Vec3::Y * 0.9) < 1.6
                && !taken.contains(e)
                && (side != Side::Friend || *what == Prize::Artifact || friend_takes(*what))
                && (*what == Prize::Artifact || prize_worth(*what, hurt, own, ammo).is_some())
        }) {
            taken.push(e);
            r.think_in = 0.0;
            match what {
                Prize::Artifact => r.artifacts += 1,
                Prize::Supply(kind) => {
                    use crate::supplies::Kind;
                    match kind {
                        Kind::Health => shootable.hp = r.max_hp,
                        Kind::Ammo => match &r.weapon {
                            // Rounds for its own weapon (back to it when it ran dry).
                            Some((_, g)) => {
                                r.reserve += g.magazine * AMMO_BOX;
                                if r.dry {
                                    r.dry = false;
                                    r.ammo = 0;
                                    r.reload = Some(0.0);
                                }
                            }
                            None => r.ammo = gun.magazine,
                        },
                        Kind::Jetpack => r.jet = crate::supplies::JETPACK,
                        Kind::God => {
                            if r.god <= 0.0 {
                                r.god_hp = shootable.hp;
                            }
                            r.god = crate::supplies::GOD;
                        }
                        Kind::Scope => {}
                    }
                }
                Prize::Weapon(_) => {
                    if let Ok((_, w)) = weapons.get(e) {
                        let found = w.found().clone();
                        let g = rival_gun(Some(&found.weapon));
                        if let Some((old, _)) = r.weapon.replace((found, g)) {
                            weapon_drops.push((old, at));
                        }
                        r.ammo = g.magazine;
                        r.reserve = g.magazine * 2;
                        r.dry = false;
                        r.reload = None;
                    }
                }
            }
        }
        new_intel.carried += r.artifacts;

        // Face the target, else the way it goes; crouch while sneaking, hiding or fleeing and not shooting.
        let look = foe.map(|(_, at)| at).unwrap_or(dest);
        let fd = flat(look - p);
        if fd.length() > 0.1 && r.moving.is_none_or(|m| m.tie.is_none()) {
            r.yaw = (-fd.x).atan2(-fd.z);
        }
        // Aimed at in cover, it stays down behind it (`hunker`) whatever it was about to do.
        let shooting_soon = foe.is_some() && r.seen_for > r.react * 0.7;
        r.crouch = r.moving.is_none()
            && (r.hunker > 0.0
                || ((arrived || r.goal.sneaky())
                    && matches!(
                        r.goal,
                        Goal::Hide(_)
                            | Goal::Flee(_)
                            | Goal::Slot(_)
                            | Goal::Fight(_)
                            | Goal::Duck(_)
                            | Goal::Regroup(_)
                            | Goal::Peek(_, _, false)
                    )
                    && !shooting_soon));
        shootable.height = if r.crouch { LOW() } else { TALL() } * size;
        shootable.half = HALF * size;
        tf.translation = p;
        tf.rotation = Quat::from_rotation_y(r.yaw);
        tf.scale = Vec3::new(1.0, if r.crouch { LOW() / TALL() } else { 1.0 }, 1.0) * size;

        // An artifact it carries, fired as a blast: at a big creature or a crowd of foes, by an enemy also at
        // the wall the player hides behind; never with itself in the blast, nor the player unless an enemy
        // fires. A hit kills, like the artifact gun.
        r.blast_in = (r.blast_in - dt).max(0.0);
        if r.artifacts > 0
            && r.blast_in <= 0.0
            && r.reload.is_none()
            && r.moving.is_none()
            && !player.dead
        {
            let radius = tuning.get(Knob::ArtifactBlast).max(1.0) * tuning.get(Knob::BlastSize);
            let reach = radius * BLAST_REACH + 1.0;
            let muzzle = p + Vec3::Y * 1.36 * size;
            let at_foe = foe.filter(|_| r.seen_for >= r.react).and_then(|(tgt, at)| {
                let big = seen.iter().find(|s| s.tgt == tgt)?.big;
                let crowd = seen
                    .iter()
                    .filter(|o| o.tgt != Tgt::Ent(me) && o.at.distance(at) < reach)
                    .filter(|o| crate::targets::foe((Group::Player, side), (o.group, o.side)))
                    .count();
                worth_artifact(big, crowd).then_some((Some(tgt), at))
            });
            let at_wall = || {
                let (place, t) = r.knows.filter(|_| angry && foe.is_none())?;
                if now - t > WALL_FRESH || place.distance(p) > WALL_RANGE {
                    return None;
                }
                let to = place + Vec3::Y * 1.0;
                let dir = (to - muzzle).normalize_or_zero();
                let (hit, _) = level.raycast(muzzle, dir, to.distance(muzzle))?;
                Some((None, muzzle + dir * hit))
            };
            if let Some((tgt, at)) = at_foe.or_else(at_wall)
                && blast_safe(at, p, player.feet(), reach, enemy)
            {
                r.artifacts -= 1;
                r.blast_in = BLAST_GAP;
                r.fire_in = r.fire_in.max(1.0);
                sound.play_pitched(Sfx::Shot, Some(muzzle), 1.0, 0.6);
                noises.make(p, HEAR_SHOT());
                spawn_tracer(&mut commands, &assets, muzzle, at);
                blasts.push(crate::destruction::Blast {
                    center: at,
                    radius,
                    power: crate::arsenal::ARTIFACT_POWER,
                    by_player: false,
                });
                if let Some(t @ Tgt::Ent(_)) = tgt
                    && r.rng.chance((r.aim * aim_k + 0.3).min(0.95))
                {
                    damage.push((t, ARTIFACT_KILL, me));
                }
            }
        }

        // Shoot.
        r.fire_in -= dt;
        // A reload of its own weapon takes the rounds from its reserve; the sidearm's are endless.
        let own = r.weapon.is_some() && !r.dry;
        if let Some(t) = r.reload.as_mut() {
            *t += dt;
            if *t >= gun.reload {
                r.reload = None;
                r.ammo = if own {
                    let take = gun.magazine.min(r.reserve);
                    r.reserve -= take;
                    take
                } else {
                    gun.magazine
                };
            }
        }
        if let Some((tgt, at)) = foe
            && r.seen_for >= r.react
            && !(r.avoiding && at.distance(p) > HIDE_SHOOT())
            && r.hunker <= 0.0
            && r.fire_in <= 0.0
            && r.reload.is_none()
            && r.moving.is_none_or(|m| m.tie.is_none())
            && !matches!(r.goal, Goal::Peek(_, _, false))
        {
            // A sniper with the foe close fires its sidearm (its rounds endless, a magazine at a time).
            let pistol =
                role == Role::Sniper && r.armed() && crate::tactics::sniper_pistol(at.distance(p));
            if pistol {
                if r.side_ammo == 0 {
                    r.side_ammo = common_gun.magazine;
                    r.fire_in = common_gun.reload;
                    continue;
                }
                r.side_ammo -= 1;
                new_intel.sidearm += 1;
            } else if r.ammo == 0 {
                if own && r.reserve == 0 {
                    // Its own weapon ran dry: the sidearm until it finds rounds (`wants_ammo`).
                    r.dry = true;
                    r.ammo = common_gun.magazine;
                    r.think_in = 0.0;
                    callouts.shout(me, pos, side, role, Call::Dry);
                } else {
                    r.reload = Some(0.0);
                    callouts.shout(me, pos, side, role, Call::Reloading);
                }
                continue;
            }
            let gun = if pistol { common_gun } else { gun };
            if !pistol {
                r.ammo = r.ammo.min(gun.magazine) - 1;
            }
            r.peek_shots += 1;
            r.fire_in = r.rng.range(FIRE_GAP().0, FIRE_GAP().1) * gun.gap;
            let muzzle = p
                + (Vec3::Y * 1.36 + Quat::from_rotation_y(r.yaw) * Vec3::new(0.0, 0.0, -0.7))
                    * size;
            let d = at.distance(muzzle);
            let mut chance = r.aim * aim_k * gun.aim * (1.0 - d / (gun.range * 1.4)).max(0.05);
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
            sound.play_pitched(Sfx::Shot, Some(muzzle), 0.55 * gun.volume, gun.pitch);
            noises.make(p, HEAR_SHOT() * gun.volume.max(0.25));
            spawn_tracer(&mut commands, &assets, muzzle, end);
            // A weapon with a blast blasts where the shot ends.
            if let Some((radius, power)) = gun.blast {
                blasts.push(crate::destruction::Blast {
                    center: end,
                    radius: radius * tuning.get(Knob::BlastSize),
                    power,
                    by_player: false,
                });
            }
            if hit {
                let dmg = match tgt {
                    Tgt::Player => DAMAGE(),
                    Tgt::Ent(e) if snapshot.iter().any(|s| s.0 == e) => DAMAGE() * 1.5,
                    Tgt::Ent(_) => CREATURE_DAMAGE(),
                } * dmg_k
                    * gun.damage;
                damage.push((tgt, dmg, me));
                sound.play(Sfx::Hit, Some(at), 0.8);
            }
        }
    }

    // Healing by the medics, then damage, after all have acted.
    for (e, hp) in heals {
        if let Ok((_, _, r, mut s, _, _)) = rivals.get_mut(e)
            && r.god <= 0.0
            && s.hp > 0.0
        {
            s.hp = (s.hp + hp).min(r.max_hp);
        }
    }
    for (tgt, dmg, by) in damage {
        match tgt {
            Tgt::Player => player.hurt(dmg),
            Tgt::Ent(e) => {
                if let Ok((_, tf, _, mut s, _, _)) = rivals.get_mut(e) {
                    if s.hp > 0.0 {
                        s.hp -= dmg;
                        s.hurt_by = Some(Attacker::Ent(by));
                        if s.hp <= 0.0 {
                            commands.entity(e).insert(Killed::default());
                            sound.play(Sfx::Kill, Some(tf.translation), 1.0);
                        }
                    }
                } else if let Ok((_, tf, mut s, _, _)) = others.get_mut(e)
                    && s.hp > 0.0
                {
                    s.hp -= dmg;
                    s.hurt_by = Some(Attacker::Ent(by));
                    if s.hp <= 0.0 {
                        commands.entity(e).insert(Killed::default());
                        sound.play(Sfx::Yelp, Some(tf.translation), 0.9);
                    }
                }
            }
        }
    }
    for e in taken {
        commands.entity(e).try_despawn();
    }
    drops.0.append(&mut weapon_drops);
    let feet = player.feet();
    for (_, p, side) in &snapshot {
        match side {
            Side::Enemy if p.distance(feet) < 60.0 => new_intel.enemies_near += 1,
            Side::Neutral if p.distance(feet) < 60.0 => new_intel.neutrals_near += 1,
            Side::Friend if p.distance(feet) < 40.0 => new_intel.friends += 1,
            _ => {}
        }
    }
    rally.players = snapshot
        .iter()
        .filter(|(_, p, side)| *side == Side::Friend && p.distance(feet) < RALLY_RANGE)
        .count() as u32;
    new_intel.fighting = fighting.len();
    new_intel.crowded = fighting
        .iter()
        .enumerate()
        .map(|(i, a)| {
            fighting[i + 1..]
                .iter()
                .filter(|b| b.1 == a.1 && b.0.distance(a.0) < CROWDED)
                .count()
        })
        .sum();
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

/// Cover found on the spot where no cover spot is near: the nearest place round `pos` (rings at a third, two
/// thirds and all of `radius`, twelve ways each) on the ground at about its height, reached in a straight
/// walk, at least 6 m from `threat`, not within 1.5 m of a place in `taken`, where a wall, a car or a ledge
/// hides it from `threat`: up to the chest so it sees and shoots over it (`peek`), else wholly.
fn cover_from(
    level: &Level,
    pos: Vec3,
    threat: Vec3,
    radius: f32,
    peek: bool,
    taken: &[Vec3],
) -> Option<Vec3> {
    for ring in [radius / 3.0, radius * 2.0 / 3.0, radius] {
        let mut best: Option<(f32, Vec3)> = None;
        for k in 0..12 {
            let a = k as f32 * std::f32::consts::TAU / 12.0;
            let c = on_ground(level, pos + Vec3::new(a.cos(), 0.0, a.sin()) * ring);
            if (c.y - pos.y).abs() > 1.5
                || c.distance(threat) < 6.0
                || taken.iter().any(|t| t.distance(c) < 1.5)
                || !level.blocked(threat, c + Vec3::Y * 0.7)
            {
                continue;
            }
            let ok = if peek {
                !level.blocked(c + Vec3::Y * EYE(), threat)
            } else {
                level.blocked(threat, c + Vec3::Y * 1.6)
            };
            if ok && clear_way(level, pos, c) {
                let d = c.distance(pos);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, c));
                }
            }
        }
        if let Some((_, c)) = best {
            return Some(c);
        }
    }
    None
}

/// Whether a rival at `p` (feet) crouched is hidden from `threat`: a wall or a tree trunk in the way of its
/// head and of its middle.
fn hidden_from(level: &Level, trunks: &TreeTrunks, threat: Vec3, p: Vec3, size: f32) -> bool {
    [LOW() - 0.1, 0.5].iter().all(|h| {
        let q = p + Vec3::Y * h * size;
        level.blocked(threat, q) || trunks.blocked(threat, q)
    })
}

/// Whether a rival standing at `p` (feet) sees `threat` (no wall, no trunk between).
fn sees_from(level: &Level, trunks: &TreeTrunks, threat: Vec3, p: Vec3, size: f32) -> bool {
    let e = p + Vec3::Y * EYE() * size;
    !level.blocked(e, threat) && !trunks.blocked(e, threat)
}

/// A place a step or two round `around` (`tactics::around`) on its floor, a straight walk from it, where `ok`
/// holds.
fn near_place(level: &Level, around: Vec3, ok: impl Fn(Vec3) -> bool) -> Option<Vec3> {
    crate::tactics::around(around, |p| {
        let c = on_ground(level, p);
        ((c.y - around.y).abs() < 0.6 && clear_way(level, around, c) && ok(c)).then_some(c)
    })
}

/// A fighting post round a place it shoots from: the place next to it hidden from `threat`.
fn post_at(
    level: &Level,
    trunks: &TreeTrunks,
    shoot: Vec3,
    threat: Vec3,
    size: f32,
) -> Option<Goal> {
    near_place(level, shoot, |p| {
        hidden_from(level, trunks, threat, p, size)
    })
    .map(|hide| Goal::Peek(shoot, hide, false))
}

/// A fighting post round a hidden place: the place next to it where it steps out to see `threat`.
fn post_from(
    level: &Level,
    trunks: &TreeTrunks,
    hide: Vec3,
    threat: Vec3,
    size: f32,
) -> Option<Goal> {
    near_place(level, hide, |p| sees_from(level, trunks, threat, p, size))
        .map(|shoot| Goal::Peek(shoot, hide, false))
}

/// Cover behind a tree: the nearest trunk within `radius` of `pos` (and 6 m or more from `threat`) with a
/// place on its far side that hides a crouching rival, not within `tactics::MATE_GAP` of a place in `taken`.
fn tree_cover(
    level: &Level,
    trunks: &TreeTrunks,
    pos: Vec3,
    threat: Vec3,
    radius: f32,
    taken: &[Vec3],
    size: f32,
) -> Option<Vec3> {
    trunks
        .boxes
        .iter()
        .filter_map(|t| {
            let c = (t.min + t.max) / 2.0;
            let half = (t.max.x - t.min.x).max(t.max.z - t.min.z) / 2.0;
            let away = flat(c - threat).normalize_or_zero();
            let p = on_ground(level, c.with_y(pos.y + 1.0) + away * (half + 0.45));
            let ok = flat(p - pos).length() < radius
                && p.distance(threat) > 6.0
                && (p.y - pos.y).abs() < 1.5
                && taken
                    .iter()
                    .all(|h| h.distance(p) > crate::tactics::MATE_GAP)
                && hidden_from(level, trunks, threat, p, size);
            ok.then_some(p)
        })
        .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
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
                let want = match (jacket, band, r.side) {
                    (true, _, Side::Enemy) => &assets.enemy,
                    (true, _, Side::Friend) => &assets.friend,
                    (true, _, Side::Neutral) => &assets.neutral,
                    (_, true, Side::Enemy) => &assets.enemy_band,
                    (_, true, Side::Friend) => &assets.friend_band,
                    (_, true, Side::Neutral) => &assets.neutral_band,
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
    (mut artifacts, mut weapons, mut supplies): (
        ResMut<crate::artifacts::ArtifactDrops>,
        ResMut<crate::loot::WeaponDrops>,
        ResMut<crate::supplies::SupplyDrops>,
    ),
    mut dead: Query<(Entity, &mut Transform, &mut Killed, &mut Rival)>,
) {
    for (e, mut tf, mut k, mut r) in &mut dead {
        if k.from.is_none() {
            k.from = Some(tf.rotation);
            r.moving = None;
            tf.scale = Vec3::ONE;
            // Everything it carried falls out round the body (`drop_places`).
            let d = drops(&mut r);
            let places = drop_places(tf.translation, d.count(), r.rng.unit());
            let mut at = places.into_iter();
            for _ in 0..d.artifacts {
                artifacts.0.extend(at.next().map(|p| p + Vec3::Y * 0.9));
            }
            if let Some(w) = d.weapon {
                weapons.0.extend(at.next().map(|p| (w, p + Vec3::Y * 0.9)));
            }
            for kind in d.supplies {
                supplies
                    .0
                    .extend(at.next().map(|p| (kind, p + Vec3::Y * 0.6)));
            }
        }
        k.t += time.delta_secs();
        let fall = (k.t / 0.6).min(1.0);
        tf.rotation = k.from.unwrap_or_default()
            * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 * fall * fall);
        if k.t > BODY_TIME() {
            commands.entity(e).despawn();
        }
    }
}

/// What a fallen player leaves: its artifacts, the weapon it took, its ammo (an ammo box: the sidearm all
/// players carry is not left, it would only crowd the player's weapons) and the jetpack it still had.
struct Drops {
    artifacts: u32,
    weapon: Option<crate::arsenal::Found>,
    supplies: Vec<crate::supplies::Kind>,
}

impl Drops {
    fn count(&self) -> usize {
        self.artifacts as usize + usize::from(self.weapon.is_some()) + self.supplies.len()
    }
}

/// Takes everything a fallen rival carried.
fn drops(r: &mut Rival) -> Drops {
    let mut supplies = vec![crate::supplies::Kind::Ammo];
    if r.jet > 0.0 {
        supplies.push(crate::supplies::Kind::Jetpack);
    }
    r.jet = 0.0;
    Drops {
        artifacts: std::mem::take(&mut r.artifacts),
        weapon: r.weapon.take().map(|w| w.0),
        supplies,
    }
}

/// `n` places round a body at `at` (feet), evenly on a ring 1.2 m out, turned by `turn` (0..1).
fn drop_places(at: Vec3, n: usize, turn: f32) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let a = (turn + i as f32 / n.max(1) as f32) * std::f32::consts::TAU;
            at + Vec3::new(a.cos(), 0.0, a.sin()) * 1.2
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{Aabb, test_building};

    /// A fallen player leaves its artifacts, the weapon it took, an ammo box and its jetpack, each at its own
    /// place round the body; nothing stays with it.
    #[test]
    fn the_fallen_drop_everything() {
        let mut r = new_rival(&mut Rng(3), Vec3::ZERO);
        r.artifacts = 2;
        r.jet = 5.0;
        r.weapon = Some((
            crate::arsenal::random_weapon(&mut Rng(5), &[]),
            rival_gun(None),
        ));
        let d = drops(&mut r);
        assert_eq!(d.artifacts, 2);
        assert!(d.weapon.is_some());
        assert_eq!(
            d.supplies,
            vec![crate::supplies::Kind::Ammo, crate::supplies::Kind::Jetpack]
        );
        assert_eq!(d.count(), 5);
        assert_eq!((r.artifacts, r.weapon.is_none(), r.jet), (0, true, 0.0));
        let places = drop_places(Vec3::new(10.0, 2.0, 0.0), 5, 0.3);
        assert_eq!(places.len(), 5);
        for (i, p) in places.iter().enumerate() {
            assert!((p.distance(Vec3::new(10.0, 2.0, 0.0)) - 1.2).abs() < 1e-4);
            for q in &places[i + 1..] {
                assert!(p.distance(*q) > 1.0, "{p} {q}");
            }
        }
        // A plain one leaves its ammo only.
        assert_eq!(drops(&mut new_rival(&mut Rng(4), Vec3::ZERO)).count(), 1);
    }

    /// God mode first, a health pack only when hurt, a weapon only when better, an ammo box only when its own
    /// weapon runs low; a friend takes only health packs and ammo boxes.
    #[test]
    fn what_is_worth_taking() {
        use crate::supplies::Kind;
        assert!(prize_worth(Prize::Supply(Kind::Health), false, 1.0, false).is_none());
        assert!(prize_worth(Prize::Supply(Kind::Health), true, 1.0, false).is_some());
        assert!(prize_worth(Prize::Supply(Kind::Ammo), true, 1.0, false).is_none());
        assert!(prize_worth(Prize::Supply(Kind::Ammo), false, 1.0, true).is_some());
        assert!(friend_takes(Prize::Supply(Kind::Health)) && !friend_takes(Prize::Weapon(3.0)));
        assert!(prize_worth(Prize::Weapon(1.0), false, 1.0, false).is_none());
        assert!(prize_worth(Prize::Weapon(3.0), false, 1.0, false).is_some());
        let god = prize_worth(Prize::Supply(Kind::God), false, 1.0, false).unwrap();
        assert!(god > prize_worth(Prize::Artifact, false, 1.0, false).unwrap());
    }

    /// An artifact goes at a big creature or a crowd, never into a blast that reaches the shooter, nor the
    /// player unless an enemy fires.
    #[test]
    fn artifacts_fired() {
        assert!(worth_artifact(true, 1));
        assert!(worth_artifact(false, CROWD));
        assert!(!worth_artifact(false, CROWD - 1));
        let (me, feet, reach) = (Vec3::ZERO, Vec3::new(0.0, 0.0, 30.0), 6.0);
        assert!(blast_safe(
            Vec3::new(20.0, 0.0, 0.0),
            me,
            feet,
            reach,
            false
        ));
        assert!(
            !blast_safe(Vec3::new(4.0, 0.0, 0.0), me, feet, reach, true),
            "itself"
        );
        let near_player = Vec3::new(0.0, 0.0, 27.0);
        assert!(
            !blast_safe(near_player, me, feet, reach, false),
            "a friend spares the player"
        );
        assert!(
            blast_safe(near_player, me, feet, reach, true),
            "an enemy does not"
        );
    }

    /// Every role's weapons are presets; born rivals differ in role, health, speed and aim, most carry a
    /// weapon of their own with rounds in reserve, none when the player chose the other players' weapon.
    #[test]
    fn born_rivals_differ() {
        for role in Role::ALL {
            for w in role.weapons() {
                assert!(crate::arsenal::from_word(w).is_some(), "{w}");
            }
        }
        let mut rng = Rng(7);
        let born: Vec<Rival> = (0..200)
            .map(|_| {
                let mut r = new_rival(&mut rng, Vec3::ZERO);
                arm(&mut r, &mut rng, false);
                r
            })
            .collect();
        for role in Role::ALL {
            assert!(born.iter().any(|r| r.role == role), "{}", role.name());
        }
        let spread = |f: fn(&Rival) -> f32| {
            let v: Vec<f32> = born.iter().map(f).collect();
            v.iter().cloned().fold(f32::MIN, f32::max) / v.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(spread(|r| r.max_hp) > 2.0);
        assert!(spread(|r| r.speed) > 1.5);
        assert!(spread(|r| r.aim) > 2.0);
        let armed = born.iter().filter(|r| r.armed()).count();
        assert!(armed > 120, "{armed}");
        assert!(born.iter().filter(|r| r.armed()).all(|r| r.reserve > 0));
        assert!(born.iter().any(|r| {
            r.weapon
                .as_ref()
                .is_some_and(|w| w.0.rarity != crate::arsenal::Rarity::Common)
        }));
        let mut r = new_rival(&mut rng, Vec3::ZERO);
        arm(&mut r, &mut rng, true);
        assert!(r.weapon.is_none());
    }

    /// As designed the other players shoot their own pistol as before; another weapon scales damage, rate,
    /// aim and range against the player's pistol and brings its blast; the pistol itself changes nothing.
    #[test]
    fn rival_weapons() {
        use crate::arsenal::{WeaponDef, from_word};
        let own = rival_gun(None);
        assert_eq!(
            (own.damage, own.gap, own.aim, own.magazine, own.blast),
            (1.0, 1.0, 1.0, MAGAZINE, None)
        );
        assert_eq!((own.reload, own.range), (RELOAD(), RANGE()));
        let pistol = rival_gun(Some(&WeaponDef::preset(0)));
        assert!((pistol.damage - 1.0).abs() < 1e-5 && (pistol.gap - 1.0).abs() < 1e-5);
        assert!((pistol.aim - 1.0).abs() < 1e-5 && (pistol.range - RANGE()).abs() < 1e-3);
        let shotgun = rival_gun(Some(&WeaponDef::preset(from_word("shotgun").unwrap())));
        assert!((shotgun.damage - 12.0 * 9.0 / 25.0).abs() < 1e-4);
        assert!(shotgun.aim < 1.0 && shotgun.gap > 1.0);
        let minigun = rival_gun(Some(&WeaponDef::preset(from_word("minigun").unwrap())));
        assert!(minigun.gap < 0.5 && minigun.magazine == 200);
        let rocket = rival_gun(Some(&WeaponDef::preset(from_word("bazooka").unwrap())));
        assert!(rocket.blast.is_some_and(|b| b.0 == 4.0));
    }

    /// The intel text names enemies, friends, the squad and its plan.
    #[test]
    fn intel_in_words() {
        let i = RivalIntel {
            enemies_near: 3,
            neutrals_near: 2,
            friends: 1,
            squad: 3,
            plan: Plan::Surround,
            hiding: 0,
            avoiding: 2,
            ducking: 0,
            mad: 0,
            ducked: 0,
            dodged: 0,
            regrouping: 3,
            roles: [1, 2, 1, 0, 0],
            healing: 0,
            carried: 2,
            angry: false,
            demolish: false,
            demolished: 0,
            doctrine_news: None,
            coach: String::new(),
            peeking: 2,
            posts: 0,
            fighting: 0,
            open: 0,
            crowded: 0,
            sidearm: 0,
        };
        let t = i.text();
        assert!(t.contains("2 rivals fight from posts"), "{t}");
        assert!(t.contains("3 enemies"), "{t}");
        assert!(t.contains("2 neutral players"), "{t}");
        assert!(t.contains("plan surround"), "{t}");
        assert!(t.contains("2 artifacts"), "{t}");
        assert!(t.contains("2 rivals avoid"), "{t}");
        assert!(t.contains("3 rivals fall back to regroup"), "{t}");
        assert!(
            t.contains("Enemy roles: 1 soldier, 2 tanks, 1 medic."),
            "{t}"
        );
    }

    /// The neutral share comes first; the enemy share counts among the rest as it always did; provoked is an
    /// enemy; the designed shares give 60 % enemies and no neutrals.
    #[test]
    fn neutral_share_of_players() {
        assert_eq!(rival_side(0.9, 0.5, 0.0, 0.6, false), Side::Enemy);
        assert_eq!(rival_side(0.9, 0.7, 0.0, 0.6, false), Side::Friend);
        assert_eq!(rival_side(0.2, 0.5, 0.3, 0.6, false), Side::Neutral);
        assert_eq!(rival_side(0.4, 0.5, 0.3, 0.6, false), Side::Enemy);
        assert_eq!(rival_side(0.2, 0.9, 0.3, 0.6, true), Side::Enemy);
        assert_eq!(rival_side(0.99, 0.0, 1.0, 1.0, false), Side::Neutral);
        let n = 1000;
        let roll = |i: u32| (i as f32 + 0.5) / n as f32;
        let count = |side: Side, neutral: f32| {
            (0..n)
                .filter(|i| rival_side(roll(*i), roll((i * 7919) % n), neutral, 0.6, false) == side)
                .count()
        };
        assert_eq!(count(Side::Neutral, 0.0), 0);
        assert!((570..=630).contains(&count(Side::Enemy, 0.0)));
        assert!((230..=270).contains(&count(Side::Neutral, 0.25)));
        // A provoked neutral one stays provoked when only the enemy share changes; put on another side by
        // the neutral share it is what the shares say.
        assert!(keeps_grudge(0.2, 0.5, (1.0, 0.6), (1.0, 0.7)));
        assert!(keeps_grudge(0.2, 0.5, (1.0, 0.6), (0.5, 0.0)));
        assert!(!keeps_grudge(0.2, 0.5, (1.0, 0.6), (0.0, 0.6)));
    }

    /// Cover near a slot prefers a corner or window over a roof, and skips spots within
    /// `tactics::MATE_GAP` of one already taken.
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
            cover_near(&spots, Vec3::ZERO, &[Vec3::new(-1.0, 0.0, 0.0)]),
            Some(Vec3::new(6.0, 0.0, 0.0))
        );
        assert_eq!(cover_near(&spots, Vec3::new(50.0, 0.0, 0.0), &[]), None);
        // The test building exists for path tests elsewhere; its boxes are valid here too.
        assert!(!test_building(2).is_empty());
    }

    /// A floor to walk on round the origin.
    fn test_floor() -> Aabb {
        Aabb {
            min: Vec3::new(-20.0, -0.5, -20.0),
            max: Vec3::new(40.0, 0.0, 40.0),
        }
    }

    /// A post at a wall's end: the place past the end sees the foe, the place next to it behind the wall
    /// hides it; either one found from the other.
    #[test]
    fn posts_pair_a_place_that_sees_with_one_that_hides() {
        let wall = Aabb {
            min: Vec3::new(-2.0, 0.0, 0.0),
            max: Vec3::new(6.0, 3.0, 0.3),
        };
        let level = crate::level::test_level(&[wall, test_floor()]);
        let trunks = TreeTrunks::default();
        let foe = Vec3::new(2.0, 1.2, 20.0);
        let shoot = Vec3::new(6.8, 0.0, -0.5);
        assert!(sees_from(&level, &trunks, foe, shoot, 1.0));
        let Some(Goal::Peek(c, h, false)) = post_at(&level, &trunks, shoot, foe, 1.0) else {
            panic!("no post at the wall's end");
        };
        assert_eq!(c, shoot);
        assert!(hidden_from(&level, &trunks, foe, h, 1.0), "{h}");
        assert!(h.distance(c) < 3.0, "{h}");
        let hide = Vec3::new(4.0, 0.0, -1.0);
        assert!(hidden_from(&level, &trunks, foe, hide, 1.0));
        let Some(Goal::Peek(c, h, false)) = post_from(&level, &trunks, hide, foe, 1.0) else {
            panic!("no place to step out to");
        };
        assert_eq!(h, hide);
        assert!(sees_from(&level, &trunks, foe, c, 1.0), "{c}");
        // In the open, with nothing round it, no post.
        assert_eq!(
            post_at(&level, &trunks, Vec3::new(30.0, 0.0, 30.0), foe, 1.0),
            None
        );
    }

    /// A tree hides a rival on its far side from the foe, and not a place a mate holds.
    #[test]
    fn trees_are_cover() {
        let level = crate::level::test_level(&[test_floor()]);
        let mut trunks = TreeTrunks::default();
        trunks.boxes.push(Aabb {
            min: Vec3::new(9.8, 0.0, 9.8),
            max: Vec3::new(10.2, 4.0, 10.2),
        });
        let foe = Vec3::new(10.0, 1.2, 20.0);
        let pos = Vec3::new(12.0, 0.0, 5.0);
        let p =
            tree_cover(&level, &trunks, pos, foe, 15.0, &[], 1.0).expect("cover behind the tree");
        assert!(p.z < 10.0 && (p.x - 10.0).abs() < 0.5, "{p}");
        assert!(hidden_from(&level, &trunks, foe, p, 1.0));
        assert_eq!(tree_cover(&level, &trunks, pos, foe, 15.0, &[p], 1.0), None);
        assert_eq!(
            tree_cover(&level, &TreeTrunks::default(), pos, foe, 15.0, &[], 1.0),
            None
        );
    }
}
