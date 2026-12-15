//! The arsenal: weapons as data. A `WeaponDef` is a name (unique, lower case, as spoken: "pistol", "rocket
//! launcher", "shredder"), the preset it was made from (`base`), what it shoots (`Shot`: bullet, pellets,
//! rocket, grenade, beam, melee), what a hit does besides damage (`Effect`), what it uses as ammo (`Ammo`),
//! two colours (the body's and the glow's: tracer, flash, beam, projectile) and the numbers of `WField`
//! (slot, damage, rate, automatic, burst, magazine, reload, reserve, pellets, spread, range, recoil,
//! knockback, projectile speed, gravity, bounces, fuse, homing, blast, blast damage, pierce, kills at once,
//! length, thickness, barrels, ring, scope, pitch, volume, tracer, flash). Each number is a row of
//! `FIELDS` (id, label, words, meaning, form, range) and is designed as its preset has it (`design`); a
//! weapon keeps only what the player set (`own`), so the pistol's designed damage, fire gap, reload time and
//! range stay the live parameters (`params`) they were. `PRESETS` are the weapons one can ask for by name
//! (`from_word`); the first two are the designed pistol and artifact gun.
//! The weapon generator (`random_weapon`) makes the weapons lying in the streets (`loot`): a random preset,
//! a `Rarity`, numbers rolled around its design, traits, colours and a name of its own (`Found`);
//! `Arsenal::take_found` carries one found.
//! `Arsenal` (in `Tuning`, so the game document, undo and saving reach it): the weapons carried (at most
//! `MOST_WEAPONS`, never none; as designed the pistol on 1 and the artifact gun on 2), the one in hand
//! (`equipped`) and the weapon the other players carry (`rival`, None: their own pistol as before).
//! The game document's sections `weapons` (a list patched per item by `name` like the creature kinds),
//! `equipped` and `rival_weapon` are here (`Weapons`, `Equipped`, `RivalWeapon`).
//! Pure pieces of shooting live here too, so they are tested without a game: fire timing (`Trigger`), the
//! rounds of a weapon (`Rounds`), a projectile's flight (`fly`, `steer`), what a bullet passes through
//! (`struck`), a shot's blast (`blast_of`) and its damage (`hit_damage`).

use std::borrow::Cow;

use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::commands::{agent_color, agent_number, color_text};
use crate::game::{Field, Form, Parts, Report, Section, brief, fields_json};

/// At most this many weapons are carried.
pub(crate) const MOST_WEAPONS: usize = 12;
/// At most this many shots leave in one frame (a slow frame of a minigun).
const MOST_PER_FRAME: u32 = 6;
/// The fastest a homing projectile turns at homing 1, rad/s.
const TURN: f32 = 3.0;
/// A grenade's bounce: speed kept along the normal and along the surface; below `SETTLE` m/s it does not
/// count as a bounce and comes to rest on a floor.
const RESTITUTION: f32 = 0.45;
const FRICTION: f32 = 0.75;
const SETTLE: f32 = 3.0;
/// Hit points a blast of power 1 takes at its core (`destruction`), to turn a weapon's blast damage into
/// a blast's power.
const BLAST_HP: f32 = 120.0;
/// The blast power of an explosive bullet (the bullet blast setting) and of an artifact.
const BULLET_POWER: f32 = 0.4;
pub(crate) const ARTIFACT_POWER: f32 = 1.5;

/// What a weapon shoots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shot {
    /// A hitscan bullet (or `pellets` of them).
    Bullet,
    /// Several hitscan pellets per shot.
    Pellets,
    /// A flying projectile that blasts on contact.
    Rocket,
    /// Thrown in an arc, bounces, blasts after its fuse or on a body.
    Grenade,
    /// A continuous ray while the trigger is held; damage per second.
    Beam,
    /// A short swing in front; no ammo.
    Melee,
}

impl Shot {
    pub(crate) const ALL: [Shot; 6] = [
        Shot::Bullet,
        Shot::Pellets,
        Shot::Rocket,
        Shot::Grenade,
        Shot::Beam,
        Shot::Melee,
    ];

    /// Its name in the document.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Shot::Bullet => "bullet",
            Shot::Pellets => "pellets",
            Shot::Rocket => "rocket",
            Shot::Grenade => "grenade",
            Shot::Beam => "beam",
            Shot::Melee => "melee",
        }
    }

    /// The kind a word names ("bullets", "rockets", "laser", "blade").
    pub(crate) fn from_word(word: &str) -> Option<Shot> {
        Some(match word.trim().to_lowercase().as_str() {
            "bullet" | "bullets" | "hitscan" | "round" | "rounds" => Shot::Bullet,
            "pellets" | "pellet" | "buckshot" | "shot" | "shells" | "shell" => Shot::Pellets,
            "rocket" | "rockets" | "missile" | "missiles" | "projectile" | "projectiles" => {
                Shot::Rocket
            }
            "grenade" | "grenades" | "bomb" | "bombs" => Shot::Grenade,
            "beam" | "beams" | "ray" | "rays" | "laser" | "lasers" => Shot::Beam,
            "melee" | "blade" | "swing" | "sword" | "club" => Shot::Melee,
            _ => return None,
        })
    }

    /// Shots that are a ray at once (bullets, pellets), where the bullet blast setting counts.
    pub(crate) fn hitscan(self) -> bool {
        matches!(self, Shot::Bullet | Shot::Pellets)
    }

    /// The names of all kinds, for the agent and the reports ("bullet, pellets, ... or melee").
    fn names() -> String {
        let names: Vec<&str> = Shot::ALL.iter().map(|s| s.name()).collect();
        or_list(&names)
    }
}

/// Names as "a, b or c".
fn or_list(names: &[&str]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.join(""),
    }
}

/// What a hit does to a body besides or instead of damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    /// The creature (and its pack) becomes the player's friend; an enemy player or stranger turns friend.
    Befriend,
    /// A neutral or a friend becomes an enemy.
    Enrage,
    /// The creature's own size × `SHRINK` per hit.
    Shrink,
    /// The creature's own size × `GROW` per hit.
    Grow,
    /// No damage, a strong knockback.
    Push,
    /// Friends and pets get health (the damage is the health given).
    Heal,
}

/// What a shrink and a grow hit do to a creature's size.
pub(crate) const SHRINK: f32 = 0.6;
pub(crate) const GROW: f32 = 1.5;

impl Effect {
    /// The names of all effects ("none, befriend, ... or heal").
    fn names() -> String {
        let names: Vec<&str> = Effect::ALL.iter().map(|e| e.name()).collect();
        or_list(&names)
    }

    pub(crate) const ALL: [Effect; 7] = [
        Effect::None,
        Effect::Befriend,
        Effect::Enrage,
        Effect::Shrink,
        Effect::Grow,
        Effect::Push,
        Effect::Heal,
    ];

    /// Its name in the document.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Effect::None => "none",
            Effect::Befriend => "befriend",
            Effect::Enrage => "enrage",
            Effect::Shrink => "shrink",
            Effect::Grow => "grow",
            Effect::Push => "push",
            Effect::Heal => "heal",
        }
    }

    /// The effect a word names.
    pub(crate) fn from_word(word: &str) -> Option<Effect> {
        Some(match word.trim().to_lowercase().as_str() {
            "none" | "nothing" | "damage" | "normal" => Effect::None,
            "befriend" | "friend" | "friends" | "friendly" | "charm" | "love" => Effect::Befriend,
            "enrage" | "anger" | "angry" | "rage" | "provoke" | "hostile" => Effect::Enrage,
            "shrink" | "shrinks" | "smaller" | "small" => Effect::Shrink,
            "grow" | "grows" | "growth" | "bigger" | "enlarge" => Effect::Grow,
            "push" | "pushes" | "knockback" | "force" | "gravity" | "repel" => Effect::Push,
            "heal" | "heals" | "healing" | "health" | "medic" => Effect::Heal,
            _ => return None,
        })
    }

    /// How a weapon with this effect is said to act on what it hits ("befriends what it hits").
    fn words(self) -> &'static str {
        match self {
            Effect::None => "only hurts what it hits",
            Effect::Befriend => "makes friends of what it hits",
            Effect::Enrage => "makes enemies of what it hits",
            Effect::Shrink => "shrinks what it hits",
            Effect::Grow => "makes what it hits grow",
            Effect::Push => "pushes what it hits away",
            Effect::Heal => "heals your friends and pets",
        }
    }
}

/// What a weapon uses up per shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ammo {
    /// Its own rounds (magazine and reserve).
    Rounds,
    /// The artifacts the player carries (`artifacts::Found`).
    Artifacts,
}

impl Ammo {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Ammo::Rounds => "rounds",
            Ammo::Artifacts => "artifacts",
        }
    }

    pub(crate) fn from_word(word: &str) -> Option<Ammo> {
        Some(match word.trim().to_lowercase().as_str() {
            "rounds" | "round" | "bullets" | "ammo" | "own" | "magazine" => Ammo::Rounds,
            "artifacts" | "artifact" | "anomalies" => Ammo::Artifacts,
            _ => return None,
        })
    }
}

/// A number of a weapon (declared in the order of `FIELDS`, which is its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WField {
    Slot,
    Damage,
    Rate,
    Automatic,
    Burst,
    Magazine,
    Reload,
    Reserve,
    Pellets,
    Spread,
    Range,
    Recoil,
    Knockback,
    Speed,
    Gravity,
    Bounces,
    Fuse,
    Homing,
    Blast,
    BlastDamage,
    Pierce,
    Kills,
    Length,
    Thickness,
    Barrels,
    Ring,
    Scope,
    Pitch,
    Volume,
    Tracer,
    Flash,
}

/// A weapon field's row: id, label ("the magazine"), words a player says for it, meaning for the agent,
/// form and range. Its designed value is its preset's (`design`).
pub(crate) struct WeaponFieldDef {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
    pub(crate) words: &'static [&'static str],
    pub(crate) meaning: &'static str,
    pub(crate) form: Form,
    pub(crate) lo: f32,
    pub(crate) hi: f32,
}

/// One row of `FIELDS`.
const fn row(
    id: &'static str,
    label: &'static str,
    words: &'static [&'static str],
    meaning: &'static str,
    form: Form,
    lo: f32,
    hi: f32,
) -> WeaponFieldDef {
    WeaponFieldDef {
        id,
        label,
        words,
        meaning,
        form,
        lo,
        hi,
    }
}

/// The numbers of a weapon.
pub(crate) const FIELDS: [WeaponFieldDef; WField::COUNT] = [
    row(
        "slot",
        "the slot",
        &["slot", "key"],
        "number key that draws it, 1-9 (10: key 0)",
        Form::Whole,
        1.0,
        10.0,
    ),
    row(
        "damage",
        "the damage",
        &["damage", "power", "strength"],
        "hit points a hit takes (a beam: per second; heal: health given)",
        Form::Number,
        0.0,
        1000.0,
    ),
    row(
        "rate",
        "the fire rate",
        &["rate", "fire rate", "rate of fire"],
        "shots per second",
        Form::Number,
        0.1,
        40.0,
    ),
    row(
        "automatic",
        "automatic fire",
        &["automatic", "auto", "full auto"],
        "fires while the trigger is held",
        Form::Switch,
        0.0,
        1.0,
    ),
    row(
        "burst",
        "the burst",
        &["burst", "bursts"],
        "shots per trigger pull",
        Form::Whole,
        1.0,
        10.0,
    ),
    row(
        "magazine",
        "the magazine",
        &["magazine", "clip", "mag"],
        "rounds in a magazine (0 = none: fires from the reserve)",
        Form::Whole,
        0.0,
        500.0,
    ),
    row(
        "reload",
        "the reload time",
        &["reload", "reload time", "reloading"],
        "seconds a reload takes",
        Form::Number,
        0.0,
        10.0,
    ),
    row(
        "reserve",
        "the reserve",
        &["reserve", "spare rounds", "ammo"],
        "rounds carried besides the magazine (-1 = endless)",
        Form::Whole,
        -1.0,
        9999.0,
    ),
    row(
        "pellets",
        "the pellets",
        &["pellets", "pellet"],
        "bullets per shot",
        Form::Whole,
        1.0,
        30.0,
    ),
    row(
        "spread",
        "the spread",
        &["spread", "scatter"],
        "how far shots scatter (0 = dead straight, 1 = a pistol's)",
        Form::Number,
        0.0,
        10.0,
    ),
    row(
        "range",
        "the range",
        &["range", "reach"],
        "longest shot, m",
        Form::Number,
        1.0,
        1000.0,
    ),
    row(
        "recoil",
        "the recoil",
        &["recoil", "kick"],
        "kick of the weapon and the view (1 = a pistol's)",
        Form::Number,
        0.0,
        5.0,
    ),
    row(
        "knockback",
        "the knockback",
        &["knockback", "push"],
        "how hard a hit pushes, m/s",
        Form::Number,
        0.0,
        60.0,
    ),
    row(
        "speed",
        "the projectile speed",
        &[
            "projectile speed",
            "bullet speed",
            "rocket speed",
            "velocity",
        ],
        "speed of a rocket or grenade, m/s",
        Form::Number,
        1.0,
        300.0,
    ),
    row(
        "gravity",
        "the drop",
        &["drop", "gravity", "arc"],
        "how a projectile falls (0 = straight, 1 = like a thrown thing)",
        Form::Number,
        0.0,
        3.0,
    ),
    row(
        "bounces",
        "the bounces",
        &["bounces", "bounce"],
        "bounces of a grenade before a contact blasts it",
        Form::Whole,
        0.0,
        10.0,
    ),
    row(
        "fuse",
        "the fuse",
        &["fuse", "timer"],
        "seconds until a grenade blasts (0 = on contact)",
        Form::Number,
        0.0,
        20.0,
    ),
    row(
        "homing",
        "the homing",
        &["homing", "guided", "seeking"],
        "how hard a rocket turns toward the creature nearest its line",
        Form::Share,
        0.0,
        1.0,
    ),
    row(
        "blast",
        "the blast radius",
        &["blast", "blast radius", "explosion"],
        "blast radius where a shot ends, m (0 = none)",
        Form::Number,
        0.0,
        30.0,
    ),
    row(
        "blast_damage",
        "the blast damage",
        &["blast damage", "blast power"],
        "hit points its blast takes at the core",
        Form::Number,
        0.0,
        2400.0,
    ),
    row(
        "pierce",
        "the pierce",
        &["pierce", "piercing", "penetration"],
        "bodies a bullet passes through",
        Form::Whole,
        0.0,
        10.0,
    ),
    row(
        "kills",
        "killing at once",
        &["kills at once", "one shot kill", "instant kill"],
        "a hit kills at once",
        Form::Switch,
        0.0,
        1.0,
    ),
    row(
        "length",
        "the length",
        &["length", "long"],
        "length of the model",
        Form::Factor,
        0.3,
        4.0,
    ),
    row(
        "thickness",
        "the thickness",
        &["thickness", "thick"],
        "thickness of the model",
        Form::Factor,
        0.3,
        4.0,
    ),
    row(
        "barrels",
        "the barrels",
        &["barrels", "barrel"],
        "barrels of the model",
        Form::Whole,
        1.0,
        6.0,
    ),
    row(
        "ring",
        "the barrel ring",
        &["ring", "rotary"],
        "barrels in a ring (else side by side)",
        Form::Switch,
        0.0,
        1.0,
    ),
    row(
        "scope",
        "the scope",
        &["scope", "zoom"],
        "the optic opens at this zoom (0 = no scope)",
        Form::Number,
        0.0,
        30.0,
    ),
    row(
        "pitch",
        "the sound pitch",
        &["pitch", "tone"],
        "pitch of its shot (below 1 deeper)",
        Form::Number,
        0.2,
        4.0,
    ),
    row(
        "volume",
        "the volume",
        &["volume", "loudness"],
        "how loud its shot is and how far it is heard",
        Form::Number,
        0.0,
        4.0,
    ),
    row(
        "tracer",
        "the tracers",
        &["tracer", "tracers"],
        "a glowing line shows each shot",
        Form::Switch,
        0.0,
        1.0,
    ),
    row(
        "flash",
        "the muzzle flash",
        &["flash", "muzzle flash"],
        "size of the muzzle flash (0 = none)",
        Form::Number,
        0.0,
        4.0,
    ),
];

impl WField {
    pub(crate) const COUNT: usize = 31;
    pub(crate) const ALL: [WField; WField::COUNT] = [
        WField::Slot,
        WField::Damage,
        WField::Rate,
        WField::Automatic,
        WField::Burst,
        WField::Magazine,
        WField::Reload,
        WField::Reserve,
        WField::Pellets,
        WField::Spread,
        WField::Range,
        WField::Recoil,
        WField::Knockback,
        WField::Speed,
        WField::Gravity,
        WField::Bounces,
        WField::Fuse,
        WField::Homing,
        WField::Blast,
        WField::BlastDamage,
        WField::Pierce,
        WField::Kills,
        WField::Length,
        WField::Thickness,
        WField::Barrels,
        WField::Ring,
        WField::Scope,
        WField::Pitch,
        WField::Volume,
        WField::Tracer,
        WField::Flash,
    ];

    /// Its row.
    pub(crate) fn def(self) -> &'static WeaponFieldDef {
        &FIELDS[self as usize]
    }

    /// The field an id or one of its words names ("fire rate", "clip", "blast radius").
    pub(crate) fn from_word(text: &str) -> Option<WField> {
        let t = text.trim().to_lowercase().replace('_', " ");
        WField::ALL
            .into_iter()
            .find(|f| f.def().id.replace('_', " ") == t || f.def().words.contains(&t.as_str()))
    }
}

/// Other names a patch may give a weapon's fields.
const ALIASES: [(&str, &str); 16] = [
    ("auto", "automatic"),
    ("fire_rate", "rate"),
    ("rounds", "magazine"),
    ("clip", "magazine"),
    ("reload_time", "reload"),
    ("ammo_reserve", "reserve"),
    ("projectile_speed", "speed"),
    ("drop", "gravity"),
    ("blast_radius", "blast"),
    ("explosion", "blast"),
    ("blast_power", "blast_damage"),
    ("kills_at_once", "kills"),
    ("zoom", "scope"),
    ("colour", "color"),
    ("glow_color", "glow"),
    ("type", "kind"),
];

/// A preset weapon: its name, the words that name it, what it shoots, its effect, ammo, body and glow colour
/// and the numbers that differ from `BASE`.
struct Preset {
    name: &'static str,
    words: &'static [&'static str],
    shot: Shot,
    effect: Effect,
    ammo: Ammo,
    color: [f32; 3],
    glow: [f32; 3],
    nums: &'static [(WField, f32)],
}

/// The numbers every preset starts from (the pistol's, with its constants; the pistol itself takes damage,
/// fire rate, reload time and range from the live parameters).
const BASE: [f32; WField::COUNT] = [
    1.0, 25.0, 8.0, 0.0, 1.0, 12.0, 1.3, -1.0, 1.0, 1.0, 150.0, 1.0, 0.0, 60.0, 0.0, 0.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0,
];

/// Dark steel and the muzzle's flame: the pistol's colours.
const STEEL: [f32; 3] = [0.12, 0.12, 0.13];
const FLAME: [f32; 3] = [1.0, 0.75, 0.3];

/// The number key of a slot: 1-9, and 0 for slot 10.
pub(crate) fn key_of(slot: u32) -> u32 {
    slot % 10
}

/// The slot a number key names: 0 is slot 10.
pub(crate) fn slot_of_key(key: f32) -> f32 {
    if key == 0.0 { 10.0 } else { key }
}

/// Index of the pistol and the artifact gun in `PRESETS`.
pub(crate) const PISTOL: usize = 0;
pub(crate) const ARTIFACT_GUN: usize = 1;

use WField as F;

/// The weapons one can ask for by name. The first two are the designed arsenal.
const PRESETS: [Preset; 30] = [
    Preset {
        name: "pistol",
        words: &["pistol", "handgun", "sidearm"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: STEEL,
        glow: FLAME,
        nums: &[],
    },
    Preset {
        name: "artifact gun",
        words: &["artifact gun", "artifact", "artifact rifle", "anomaly gun"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Artifacts,
        color: [0.35, 0.15, 0.55],
        glow: [0.7, 0.4, 1.0],
        nums: &[
            (F::Slot, 2.0),
            (F::Damage, 100.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Kills, 1.0),
        ],
    },
    Preset {
        name: "shotgun",
        words: &["shotgun", "scattergun", "boomstick", "shot gun"],
        shot: Shot::Pellets,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.25, 0.16, 0.1],
        glow: FLAME,
        nums: &[
            (F::Slot, 5.0),
            (F::Damage, 12.0),
            (F::Rate, 1.2),
            (F::Magazine, 6.0),
            (F::Reload, 2.2),
            (F::Reserve, 36.0),
            (F::Pellets, 9.0),
            (F::Spread, 6.0),
            (F::Range, 60.0),
            (F::Recoil, 2.5),
            (F::Knockback, 4.0),
            (F::Length, 1.8),
            (F::Thickness, 1.2),
            (F::Barrels, 2.0),
            (F::Pitch, 0.7),
            (F::Volume, 1.6),
            (F::Flash, 1.8),
        ],
    },
    Preset {
        name: "rifle",
        words: &["rifle", "assault rifle", "carbine", "ak"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.16, 0.17, 0.14],
        glow: FLAME,
        nums: &[
            (F::Slot, 5.0),
            (F::Damage, 22.0),
            (F::Rate, 10.0),
            (F::Automatic, 1.0),
            (F::Magazine, 30.0),
            (F::Reload, 2.0),
            (F::Reserve, 180.0),
            (F::Spread, 0.8),
            (F::Range, 250.0),
            (F::Recoil, 0.8),
            (F::Length, 2.2),
            (F::Pitch, 0.85),
            (F::Volume, 1.3),
            (F::Tracer, 1.0),
        ],
    },
    Preset {
        name: "sniper",
        words: &["sniper", "sniper rifle", "marksman rifle"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.2, 0.22, 0.16],
        glow: FLAME,
        nums: &[
            (F::Slot, 6.0),
            (F::Damage, 150.0),
            (F::Rate, 0.8),
            (F::Magazine, 5.0),
            (F::Reload, 2.8),
            (F::Reserve, 30.0),
            (F::Spread, 0.0),
            (F::Range, 600.0),
            (F::Recoil, 3.0),
            (F::Knockback, 3.0),
            (F::Pierce, 2.0),
            (F::Length, 2.8),
            (F::Scope, 12.0),
            (F::Pitch, 0.6),
            (F::Volume, 2.0),
            (F::Tracer, 1.0),
        ],
    },
    Preset {
        name: "minigun",
        words: &["minigun", "gatling", "chaingun", "machine gun", "mini gun"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.18, 0.18, 0.19],
        glow: FLAME,
        nums: &[
            (F::Slot, 7.0),
            (F::Damage, 12.0),
            (F::Rate, 25.0),
            (F::Automatic, 1.0),
            (F::Magazine, 200.0),
            (F::Reload, 4.0),
            (F::Reserve, 1000.0),
            (F::Spread, 2.0),
            (F::Range, 200.0),
            (F::Recoil, 0.4),
            (F::Length, 2.2),
            (F::Thickness, 1.6),
            (F::Barrels, 6.0),
            (F::Ring, 1.0),
            (F::Pitch, 1.2),
            (F::Volume, 1.3),
            (F::Tracer, 1.0),
        ],
    },
    Preset {
        name: "smg",
        words: &["smg", "submachine gun", "uzi", "machine pistol"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.1, 0.1, 0.11],
        glow: FLAME,
        nums: &[
            (F::Slot, 5.0),
            (F::Damage, 14.0),
            (F::Rate, 14.0),
            (F::Automatic, 1.0),
            (F::Magazine, 35.0),
            (F::Reload, 1.6),
            (F::Reserve, 210.0),
            (F::Spread, 1.6),
            (F::Range, 100.0),
            (F::Recoil, 0.6),
            (F::Length, 1.3),
            (F::Pitch, 1.15),
        ],
    },
    Preset {
        name: "revolver",
        words: &["revolver", "magnum", "six shooter"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.45, 0.45, 0.47],
        glow: FLAME,
        nums: &[
            (F::Slot, 5.0),
            (F::Damage, 60.0),
            (F::Rate, 2.0),
            (F::Magazine, 6.0),
            (F::Reload, 2.4),
            (F::Reserve, 36.0),
            (F::Spread, 0.6),
            (F::Range, 180.0),
            (F::Recoil, 2.2),
            (F::Knockback, 2.0),
            (F::Length, 1.2),
            (F::Pitch, 0.75),
            (F::Volume, 1.5),
        ],
    },
    Preset {
        name: "rocket launcher",
        words: &[
            "rocket launcher",
            "bazooka",
            "rpg",
            "rocket gun",
            "missile launcher",
        ],
        shot: Shot::Rocket,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.22, 0.27, 0.18],
        glow: [1.0, 0.55, 0.15],
        nums: &[
            (F::Slot, 8.0),
            (F::Damage, 60.0),
            (F::Rate, 0.8),
            (F::Magazine, 1.0),
            (F::Reload, 2.5),
            (F::Reserve, 12.0),
            (F::Spread, 0.3),
            (F::Range, 300.0),
            (F::Recoil, 3.0),
            (F::Speed, 35.0),
            (F::Blast, 4.0),
            (F::BlastDamage, 150.0),
            (F::Length, 2.6),
            (F::Thickness, 2.6),
            (F::Pitch, 0.5),
            (F::Volume, 2.0),
            (F::Flash, 2.5),
        ],
    },
    Preset {
        name: "grenade launcher",
        words: &["grenade launcher", "grenade gun", "launcher"],
        shot: Shot::Grenade,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.2, 0.2, 0.17],
        glow: [0.4, 1.0, 0.3],
        nums: &[
            (F::Slot, 8.0),
            (F::Damage, 40.0),
            (F::Rate, 1.2),
            (F::Magazine, 6.0),
            (F::Reload, 3.0),
            (F::Reserve, 24.0),
            (F::Spread, 0.5),
            (F::Range, 200.0),
            (F::Recoil, 2.0),
            (F::Speed, 22.0),
            (F::Gravity, 1.0),
            (F::Bounces, 3.0),
            (F::Fuse, 2.5),
            (F::Blast, 3.5),
            (F::BlastDamage, 120.0),
            (F::Length, 1.6),
            (F::Thickness, 2.0),
            (F::Pitch, 0.55),
            (F::Volume, 1.3),
        ],
    },
    Preset {
        name: "laser",
        words: &[
            "laser",
            "laser gun",
            "laser rifle",
            "beam gun",
            "lazer",
            "lazer gun",
        ],
        shot: Shot::Beam,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.75, 0.75, 0.8],
        glow: [1.0, 0.1, 0.1],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 60.0),
            (F::Rate, 10.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 200.0),
            (F::Recoil, 0.0),
            (F::Length, 1.5),
            (F::Pitch, 2.5),
            (F::Volume, 0.5),
            (F::Flash, 0.6),
        ],
    },
    Preset {
        name: "plasma gun",
        words: &["plasma gun", "plasma", "plasma rifle", "blaster"],
        shot: Shot::Rocket,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.3, 0.32, 0.38],
        glow: [0.2, 0.9, 1.0],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 30.0),
            (F::Rate, 4.0),
            (F::Automatic, 1.0),
            (F::Magazine, 40.0),
            (F::Reload, 2.2),
            (F::Reserve, 200.0),
            (F::Spread, 0.5),
            (F::Range, 150.0),
            (F::Recoil, 0.6),
            (F::Speed, 25.0),
            (F::Blast, 1.5),
            (F::BlastDamage, 50.0),
            (F::Length, 1.4),
            (F::Thickness, 1.4),
            (F::Pitch, 1.6),
        ],
    },
    Preset {
        name: "cannon",
        words: &["cannon", "flak", "flak cannon", "hand cannon"],
        shot: Shot::Rocket,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.08, 0.08, 0.08],
        glow: [1.0, 0.6, 0.2],
        nums: &[
            (F::Slot, 8.0),
            (F::Damage, 150.0),
            (F::Rate, 0.4),
            (F::Magazine, 1.0),
            (F::Reload, 3.5),
            (F::Reserve, 10.0),
            (F::Spread, 0.3),
            (F::Range, 400.0),
            (F::Recoil, 5.0),
            (F::Knockback, 10.0),
            (F::Speed, 80.0),
            (F::Gravity, 0.4),
            (F::Blast, 7.0),
            (F::BlastDamage, 300.0),
            (F::Length, 2.4),
            (F::Thickness, 3.5),
            (F::Pitch, 0.3),
            (F::Volume, 4.0),
            (F::Flash, 4.0),
        ],
    },
    Preset {
        name: "friend ray",
        words: &[
            "friend ray",
            "friendship ray",
            "befriend ray",
            "love ray",
            "charm ray",
        ],
        shot: Shot::Beam,
        effect: Effect::Befriend,
        ammo: Ammo::Rounds,
        color: [0.9, 0.85, 0.9],
        glow: [1.0, 0.35, 0.75],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 0.0),
            (F::Rate, 2.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 80.0),
            (F::Recoil, 0.0),
            (F::Pitch, 2.0),
            (F::Volume, 0.4),
            (F::Flash, 0.5),
        ],
    },
    Preset {
        name: "shrink ray",
        words: &["shrink ray", "shrinker", "shrinking ray", "shrink gun"],
        shot: Shot::Beam,
        effect: Effect::Shrink,
        ammo: Ammo::Rounds,
        color: [0.7, 0.75, 0.8],
        glow: [0.3, 0.5, 1.0],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 0.0),
            (F::Rate, 2.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 80.0),
            (F::Recoil, 0.0),
            (F::Pitch, 2.2),
            (F::Volume, 0.4),
            (F::Flash, 0.5),
        ],
    },
    Preset {
        name: "growth ray",
        words: &[
            "growth ray",
            "grow ray",
            "enlarger",
            "growing ray",
            "grow gun",
        ],
        shot: Shot::Beam,
        effect: Effect::Grow,
        ammo: Ammo::Rounds,
        color: [0.7, 0.8, 0.7],
        glow: [0.3, 1.0, 0.4],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 0.0),
            (F::Rate, 2.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 80.0),
            (F::Recoil, 0.0),
            (F::Pitch, 1.4),
            (F::Volume, 0.4),
            (F::Flash, 0.5),
        ],
    },
    Preset {
        name: "push gun",
        words: &["push gun", "gravity gun", "force gun", "repulsor", "pusher"],
        shot: Shot::Bullet,
        effect: Effect::Push,
        ammo: Ammo::Rounds,
        color: [0.3, 0.3, 0.35],
        glow: [0.6, 0.85, 1.0],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 0.0),
            (F::Rate, 2.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 30.0),
            (F::Recoil, 1.5),
            (F::Knockback, 25.0),
            (F::Thickness, 1.6),
            (F::Pitch, 0.5),
            (F::Volume, 0.8),
            (F::Flash, 1.5),
        ],
    },
    Preset {
        name: "sword",
        words: &["sword", "blade", "katana", "machete", "knife"],
        shot: Shot::Melee,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.75, 0.77, 0.8],
        glow: [1.0, 1.0, 1.0],
        nums: &[
            (F::Slot, 10.0),
            (F::Damage, 50.0),
            (F::Rate, 2.5),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 2.4),
            (F::Knockback, 4.0),
            (F::Pitch, 1.6),
            (F::Volume, 0.3),
            (F::Flash, 0.0),
        ],
    },
    Preset {
        name: "club",
        words: &["club", "bat", "baseball bat", "hammer", "mace"],
        shot: Shot::Melee,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.4, 0.26, 0.14],
        glow: [1.0, 1.0, 1.0],
        nums: &[
            (F::Slot, 10.0),
            (F::Damage, 40.0),
            (F::Rate, 1.6),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 2.2),
            (F::Knockback, 9.0),
            (F::Thickness, 1.8),
            (F::Pitch, 0.8),
            (F::Volume, 0.3),
            (F::Flash, 0.0),
        ],
    },
    Preset {
        name: "healing gun",
        words: &[
            "healing gun",
            "heal gun",
            "medic gun",
            "healing ray",
            "heal ray",
        ],
        shot: Shot::Beam,
        effect: Effect::Heal,
        ammo: Ammo::Rounds,
        color: [0.9, 0.9, 0.9],
        glow: [0.3, 1.0, 0.5],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 25.0),
            (F::Rate, 2.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 40.0),
            (F::Recoil, 0.0),
            (F::Pitch, 1.8),
            (F::Volume, 0.3),
            (F::Flash, 0.5),
        ],
    },
    Preset {
        name: "rage ray",
        words: &["rage ray", "anger ray", "enrage ray", "hate ray"],
        shot: Shot::Beam,
        effect: Effect::Enrage,
        ammo: Ammo::Rounds,
        color: [0.3, 0.1, 0.1],
        glow: [1.0, 0.3, 0.0],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 0.0),
            (F::Rate, 2.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 80.0),
            (F::Recoil, 0.0),
            (F::Pitch, 0.8),
            (F::Volume, 0.4),
            (F::Flash, 0.5),
        ],
    },
    Preset {
        name: "flamethrower",
        words: &["flamethrower", "flame thrower", "flamer", "fire thrower"],
        shot: Shot::Pellets,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.35, 0.12, 0.08],
        glow: [1.0, 0.45, 0.05],
        nums: &[
            (F::Slot, 6.0),
            (F::Damage, 5.0),
            (F::Rate, 15.0),
            (F::Automatic, 1.0),
            (F::Magazine, 120.0),
            (F::Reload, 3.0),
            (F::Reserve, 360.0),
            (F::Pellets, 5.0),
            (F::Spread, 7.0),
            (F::Range, 14.0),
            (F::Recoil, 0.2),
            (F::Knockback, 0.5),
            (F::Tracer, 1.0),
            (F::Length, 1.6),
            (F::Thickness, 1.6),
            (F::Pitch, 0.4),
            (F::Flash, 3.0),
        ],
    },
    Preset {
        name: "railgun",
        words: &["railgun", "rail gun", "gauss gun", "gauss rifle"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.2, 0.22, 0.3],
        glow: [0.3, 0.6, 1.0],
        nums: &[
            (F::Slot, 7.0),
            (F::Damage, 160.0),
            (F::Rate, 0.7),
            (F::Magazine, 4.0),
            (F::Reload, 2.8),
            (F::Reserve, 24.0),
            (F::Spread, 0.0),
            (F::Range, 500.0),
            (F::Recoil, 3.0),
            (F::Knockback, 8.0),
            (F::Pierce, 6.0),
            (F::Tracer, 1.0),
            (F::Length, 2.6),
            (F::Thickness, 1.3),
            (F::Pitch, 1.8),
            (F::Volume, 1.6),
            (F::Flash, 2.0),
        ],
    },
    Preset {
        name: "crossbow",
        words: &["crossbow", "cross bow"],
        shot: Shot::Rocket,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.36, 0.24, 0.12],
        glow: [0.9, 0.9, 0.8],
        nums: &[
            (F::Slot, 6.0),
            (F::Damage, 95.0),
            (F::Rate, 0.9),
            (F::Magazine, 1.0),
            (F::Reload, 1.4),
            (F::Reserve, 30.0),
            (F::Spread, 0.1),
            (F::Range, 200.0),
            (F::Recoil, 0.8),
            (F::Knockback, 3.0),
            (F::Speed, 70.0),
            (F::Gravity, 0.35),
            (F::Length, 1.4),
            (F::Thickness, 1.1),
            (F::Pitch, 1.3),
            (F::Volume, 0.35),
            (F::Flash, 0.0),
        ],
    },
    Preset {
        name: "lightning gun",
        words: &[
            "lightning gun",
            "tesla gun",
            "tesla",
            "shock gun",
            "electric gun",
        ],
        shot: Shot::Beam,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.25, 0.25, 0.35],
        glow: [0.6, 0.7, 1.0],
        nums: &[
            (F::Slot, 9.0),
            (F::Damage, 90.0),
            (F::Rate, 8.0),
            (F::Automatic, 1.0),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 35.0),
            (F::Recoil, 0.0),
            (F::Knockback, 1.5),
            (F::Pierce, 3.0),
            (F::Pitch, 3.0),
            (F::Volume, 0.8),
            (F::Flash, 1.5),
        ],
    },
    Preset {
        name: "burst rifle",
        words: &["burst rifle", "battle rifle", "burst gun"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.18, 0.2, 0.22],
        glow: FLAME,
        nums: &[
            (F::Slot, 5.0),
            (F::Damage, 26.0),
            (F::Rate, 12.0),
            (F::Burst, 3.0),
            (F::Magazine, 30.0),
            (F::Reload, 2.0),
            (F::Reserve, 180.0),
            (F::Spread, 0.6),
            (F::Range, 260.0),
            (F::Recoil, 0.9),
            (F::Length, 2.1),
            (F::Pitch, 0.9),
            (F::Volume, 1.3),
        ],
    },
    Preset {
        name: "nailgun",
        words: &["nailgun", "nail gun", "nailer"],
        shot: Shot::Bullet,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.85, 0.55, 0.1],
        glow: [0.9, 0.9, 0.9],
        nums: &[
            (F::Slot, 6.0),
            (F::Damage, 11.0),
            (F::Rate, 14.0),
            (F::Automatic, 1.0),
            (F::Magazine, 60.0),
            (F::Reload, 2.4),
            (F::Reserve, 300.0),
            (F::Spread, 1.4),
            (F::Range, 80.0),
            (F::Recoil, 0.3),
            (F::Tracer, 1.0),
            (F::Length, 1.3),
            (F::Thickness, 1.3),
            (F::Pitch, 1.4),
            (F::Volume, 0.6),
            (F::Flash, 0.3),
        ],
    },
    Preset {
        name: "battle axe",
        words: &["battle axe", "axe", "hatchet", "war axe"],
        shot: Shot::Melee,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.55, 0.55, 0.58],
        glow: [1.0, 1.0, 1.0],
        nums: &[
            (F::Slot, 10.0),
            (F::Damage, 85.0),
            (F::Rate, 1.1),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 2.6),
            (F::Knockback, 6.0),
            (F::Thickness, 1.5),
            (F::Pitch, 0.9),
            (F::Volume, 0.35),
            (F::Flash, 0.0),
        ],
    },
    Preset {
        name: "war hammer",
        words: &["war hammer", "warhammer", "sledgehammer", "sledge hammer"],
        shot: Shot::Melee,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.3, 0.3, 0.32],
        glow: [1.0, 1.0, 1.0],
        nums: &[
            (F::Slot, 10.0),
            (F::Damage, 70.0),
            (F::Rate, 0.8),
            (F::Magazine, 0.0),
            (F::Reload, 0.0),
            (F::Spread, 0.0),
            (F::Range, 2.5),
            (F::Knockback, 22.0),
            (F::Thickness, 2.4),
            (F::Pitch, 0.6),
            (F::Volume, 0.4),
            (F::Flash, 0.0),
        ],
    },
    Preset {
        name: "hand grenade",
        words: &["hand grenade", "frag grenade", "frag", "pineapple"],
        shot: Shot::Grenade,
        effect: Effect::None,
        ammo: Ammo::Rounds,
        color: [0.25, 0.3, 0.18],
        glow: [1.0, 0.6, 0.2],
        nums: &[
            (F::Slot, 8.0),
            (F::Damage, 30.0),
            (F::Rate, 1.0),
            (F::Magazine, 1.0),
            (F::Reload, 0.8),
            (F::Reserve, 10.0),
            (F::Spread, 0.4),
            (F::Range, 60.0),
            (F::Recoil, 0.5),
            (F::Speed, 16.0),
            (F::Gravity, 1.0),
            (F::Bounces, 4.0),
            (F::Fuse, 3.0),
            (F::Blast, 4.5),
            (F::BlastDamage, 160.0),
            (F::Length, 0.5),
            (F::Thickness, 1.6),
            (F::Pitch, 0.6),
            (F::Volume, 1.2),
            (F::Flash, 0.0),
        ],
    },
];

/// A preset's name.
pub(crate) fn preset_name(base: usize) -> &'static str {
    PRESETS[base.min(PRESETS.len() - 1)].name
}

/// How many presets there are.
pub(crate) fn preset_count() -> usize {
    PRESETS.len()
}

/// The first preset with this effect (the friend ray for befriend), None for no effect.
pub(crate) fn preset_with(effect: Effect) -> Option<usize> {
    (effect != Effect::None)
        .then(|| PRESETS.iter().position(|p| p.effect == effect))
        .flatten()
}

/// The preset a weapon of this kind is made like ("rocket launcher" for rockets).
pub(crate) fn preset_of(shot: Shot) -> usize {
    from_word(kind_numbers(shot).0).unwrap_or(PISTOL)
}

/// The preset a name or a near word names ("bazooka", "shotguns", "a laser gun").
pub(crate) fn from_word(text: &str) -> Option<usize> {
    let name = crate::creatures::clean_name(text)?;
    let name = name
        .strip_prefix("a ")
        .or_else(|| name.strip_prefix("an "))
        .or_else(|| name.strip_prefix("the "))
        .unwrap_or(&name);
    let find = |n: &str| {
        PRESETS
            .iter()
            .position(|p| p.name == n)
            .or_else(|| PRESETS.iter().position(|p| p.words.contains(&n)))
    };
    find(name).or_else(|| name.strip_suffix('s').and_then(find))
}

/// The value of a field as its preset designs it; the pistol's (and the artifact gun's) damage, fire rate,
/// reload time and range are the live parameters.
pub(crate) fn design(base: usize, f: WField) -> f32 {
    let base = base.min(PRESETS.len() - 1);
    let live = match (base, f) {
        (PISTOL, F::Damage) => Some(crate::weapon::PISTOL_DAMAGE()),
        (PISTOL, F::Reload) => Some(crate::weapon::RELOAD_TIME()),
        (PISTOL | ARTIFACT_GUN, F::Rate) => Some(1.0 / crate::weapon::FIRE_GAP().max(0.025)),
        (PISTOL | ARTIFACT_GUN, F::Range) => Some(crate::weapon::RANGE()),
        _ => None,
    };
    let d = f.def();
    let v = live.unwrap_or_else(|| {
        PRESETS[base]
            .nums
            .iter()
            .find(|n| n.0 == f)
            .map_or(BASE[f as usize], |n| n.1)
    });
    v.clamp(d.lo, d.hi)
}

/// A colour of three sRGB numbers.
fn rgb(c: [f32; 3]) -> Color {
    // Whole bytes, so a colour reads back the same from the document ("#1f1f21").
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::srgb_u8(byte(c[0]), byte(c[1]), byte(c[2]))
}

/// How rare a weapon found in the world is: how often it comes, how much stronger than its preset and how
/// many traits it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
            Rarity::Legendary => "legendary",
        }
    }

    /// The colour of its beacon and radar dot: white, blue, violet, gold.
    pub(crate) fn color(self) -> Color {
        match self {
            Rarity::Common => Color::srgb(0.9, 0.9, 0.9),
            Rarity::Rare => Color::srgb(0.3, 0.6, 1.0),
            Rarity::Epic => Color::srgb(0.75, 0.35, 1.0),
            Rarity::Legendary => Color::srgb(1.0, 0.75, 0.15),
        }
    }

    /// By a roll 0..1: common 55 %, rare 30 %, epic 12 %, legendary 3 %.
    fn roll(u: f32) -> Rarity {
        match u {
            u if u < 0.55 => Rarity::Common,
            u if u < 0.85 => Rarity::Rare,
            u if u < 0.97 => Rarity::Epic,
            _ => Rarity::Legendary,
        }
    }

    /// The damage factor's range.
    fn power(self) -> (f32, f32) {
        match self {
            Rarity::Common => (0.8, 1.05),
            Rarity::Rare => (1.0, 1.3),
            Rarity::Epic => (1.25, 1.6),
            Rarity::Legendary => (1.6, 2.1),
        }
    }

    /// The words its names start with (none a command word: a found weapon is called by its name).
    fn words(self) -> &'static [&'static str] {
        match self {
            Rarity::Common => &["rusty", "old", "worn", "dented"],
            Rarity::Rare => &["fine", "tuned", "sturdy", "keen"],
            Rarity::Epic => &["fierce", "deadly", "brutal", "wicked"],
            Rarity::Legendary => &["mythic", "ancient", "titan", "phantom"],
        }
    }
}

/// Something a found weapon does better than its preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trait {
    Automatic,
    Burst,
    Explosive,
    Homing,
    Pierce,
    Drum,
    Fast,
    Reach,
    Heavy,
    Endless,
}

impl Trait {
    const ALL: [Trait; 10] = [
        Trait::Automatic,
        Trait::Burst,
        Trait::Explosive,
        Trait::Homing,
        Trait::Pierce,
        Trait::Drum,
        Trait::Fast,
        Trait::Reach,
        Trait::Heavy,
        Trait::Endless,
    ];

    /// Whether it fits a weapon (an endless reserve only from epic up).
    fn fits(self, w: &WeaponDef, rarity: Rarity) -> bool {
        let s = w.shot;
        match self {
            Trait::Automatic => {
                matches!(s, Shot::Bullet | Shot::Pellets | Shot::Rocket) && !w.on(F::Automatic)
            }
            Trait::Burst => s == Shot::Bullet && !w.on(F::Automatic) && w.count(F::Burst) < 2,
            Trait::Explosive => s.hitscan() && w.get(F::Blast) == 0.0,
            Trait::Homing => matches!(s, Shot::Rocket | Shot::Grenade) && w.get(F::Homing) == 0.0,
            Trait::Pierce => matches!(s, Shot::Bullet | Shot::Beam),
            Trait::Drum => w.count(F::Magazine) > 1,
            Trait::Fast => true,
            Trait::Reach => s != Shot::Melee && s != Shot::Grenade,
            Trait::Heavy => true,
            Trait::Endless => {
                rarity >= Rarity::Epic
                    && w.ammo == Ammo::Rounds
                    && w.reserve().is_some()
                    && s != Shot::Melee
            }
        }
    }

    /// Gives it to the weapon; what it does, as the find is told.
    fn give(self, w: &mut WeaponDef) -> &'static str {
        match self {
            Trait::Automatic => {
                w.set(F::Automatic, 1.0);
                w.set(F::Rate, w.get(F::Rate) * 1.3);
                "automatic"
            }
            Trait::Burst => {
                w.set(F::Burst, 3.0);
                "fires bursts of three"
            }
            Trait::Explosive => {
                let pellets = w.shot == Shot::Pellets;
                w.set(F::Blast, if pellets { 0.8 } else { 1.5 });
                w.set(F::BlastDamage, if pellets { 25.0 } else { 50.0 });
                "explosive"
            }
            Trait::Homing => {
                w.set(F::Homing, 0.6);
                "homing"
            }
            Trait::Pierce => {
                w.set(F::Pierce, w.get(F::Pierce) + 3.0);
                "shoots through bodies"
            }
            Trait::Drum => {
                w.set(F::Magazine, w.get(F::Magazine) * 2.0);
                "a big magazine"
            }
            Trait::Fast => {
                w.set(F::Rate, w.get(F::Rate) * 1.5);
                if w.shot == Shot::Melee {
                    "swings fast"
                } else {
                    "fires fast"
                }
            }
            Trait::Reach => {
                w.set(F::Range, w.get(F::Range) * 1.6);
                if w.shot == Shot::Bullet && w.get(F::Range) > 150.0 && w.get(F::Scope) == 0.0 {
                    w.set(F::Scope, 3.0);
                }
                "long range"
            }
            Trait::Heavy => {
                w.set(F::Knockback, w.get(F::Knockback) + 6.0);
                "throws what it hits"
            }
            Trait::Endless => {
                w.set(F::Reserve, -1.0);
                "endless ammo"
            }
        }
    }
}

/// The finishes a found weapon's body may have (a legendary one is gold).
const FINISHES: [[f32; 3]; 8] = [
    [0.12, 0.12, 0.13],
    [0.05, 0.05, 0.05],
    [0.2, 0.24, 0.14],
    [0.55, 0.45, 0.3],
    [0.75, 0.77, 0.8],
    [0.85, 0.85, 0.85],
    [0.5, 0.08, 0.06],
    [0.1, 0.18, 0.45],
];
const GOLD: [f32; 3] = [0.85, 0.65, 0.15];

/// A weapon found in the world, as the generator made it.
#[derive(Clone, Debug)]
pub(crate) struct Found {
    pub(crate) weapon: WeaponDef,
    pub(crate) rarity: Rarity,
    /// What its traits do, in words ("explosive", "fires fast").
    pub(crate) traits: Vec<&'static str>,
}

impl Found {
    /// What the watch says when it is taken: "You found a rare keen shotgun: explosive. Key 5."
    pub(crate) fn told(&self, name: &str, dropped: Option<&str>) -> String {
        let mut out = format!("You found {} {name}", a_name(self.rarity.name()));
        if !self.traits.is_empty() {
            out += &format!(": {}", self.traits.join(", "));
        }
        out += &format!(". Key {}.", key_of(self.weapon.count(F::Slot)));
        if let Some(d) = dropped {
            out += &format!(" You dropped the {d}.");
        }
        out
    }
}

/// The weapon generator: a random preset (never the designed pistol or artifact gun), a rarity, every number
/// rolled around its design (damage by the rarity's power, the others a little either way, so no two look,
/// sound or shoot quite alike), traits by the rarity (a common one none or one, rare 1, epic 2, legendary 3),
/// a finish and glow of its own, and a name of the rarity's words and the preset's ("rusty shotgun"); a name
/// in `taken` is avoided by another word, then by a number.
pub(crate) fn random_weapon(rng: &mut crate::level::Rng, taken: &[&str]) -> Found {
    let base = 2 + rng.below(PRESETS.len() as u32 - 2) as usize;
    let rarity = Rarity::roll(rng.unit());
    let mut w = WeaponDef::preset(base);
    let (lo, hi) = rarity.power();
    let power = rng.range(lo, hi);
    let mut jitter = |w: &mut WeaponDef, f: WField, a: f32, b: f32| {
        let v = w.get(f);
        if v > 0.0 {
            w.set(f, v * rng.range(a, b));
        }
    };
    jitter(&mut w, F::Damage, power, power);
    jitter(&mut w, F::BlastDamage, power, power);
    jitter(&mut w, F::Rate, 0.85, 1.2);
    jitter(&mut w, F::Reload, 0.8, 1.2);
    jitter(&mut w, F::Spread, 0.7, 1.3);
    jitter(&mut w, F::Range, 0.8, 1.3);
    if !matches!(w.shot, Shot::Melee | Shot::Beam) {
        jitter(&mut w, F::Recoil, 0.8, 1.2);
    }
    if matches!(w.shot, Shot::Rocket | Shot::Grenade) {
        jitter(&mut w, F::Speed, 0.85, 1.3);
    }
    jitter(&mut w, F::Length, 0.85, 1.2);
    jitter(&mut w, F::Thickness, 0.85, 1.2);
    jitter(&mut w, F::Pitch, 0.85, 1.2);
    if w.count(F::Magazine) > 1 {
        jitter(&mut w, F::Magazine, 0.75, 1.4);
    }
    if w.reserve().is_some() {
        jitter(&mut w, F::Reserve, 0.7, 1.5);
    }
    if w.get(F::Blast) > 0.0 {
        jitter(&mut w, F::Blast, 0.9, 1.0 + 0.15 * rarity as u8 as f32);
    }
    let n = match rarity {
        Rarity::Common => usize::from(rng.chance(0.3)),
        Rarity::Rare => 1,
        Rarity::Epic => 2,
        Rarity::Legendary => 3,
    };
    let mut traits = Vec::new();
    for _ in 0..n {
        let fit: Vec<Trait> = Trait::ALL
            .into_iter()
            .filter(|t| t.fits(&w, rarity))
            .collect();
        if fit.is_empty() {
            break;
        }
        let t = fit[rng.below(fit.len() as u32) as usize];
        traits.push(t.give(&mut w));
    }
    if w.shot != Shot::Melee && rng.chance(0.15) {
        w.set(F::Barrels, w.get(F::Barrels) + 1.0);
    }
    let finish = if rarity == Rarity::Legendary {
        GOLD
    } else if rng.chance(0.4) {
        PRESETS[base].color
    } else {
        FINISHES[rng.below(FINISHES.len() as u32) as usize]
    };
    w.color = rgb(finish);
    if w.shot != Shot::Melee {
        w.glow = Color::hsl(rng.range(0.0, 360.0), 0.9, 0.6);
        let c = w.glow.to_srgba();
        w.glow = rgb([c.red, c.green, c.blue]);
    }
    let words = rarity.words();
    let first = rng.below(words.len() as u32) as usize;
    let names: Vec<String> = (0..words.len())
        .map(|i| {
            format!(
                "{} {}",
                words[(first + i) % words.len()],
                PRESETS[base].name
            )
        })
        .collect();
    w.name = names
        .iter()
        .find(|n| !taken.contains(&n.as_str()))
        .cloned()
        .unwrap_or_else(|| {
            (2..)
                .map(|k| format!("{} {k}", names[0]))
                .find(|n| !taken.contains(&n.as_str()))
                .unwrap_or_default()
        });
    Found {
        weapon: w,
        rarity,
        traits,
    }
}

/// One weapon: its name, the preset it is made from, what it shoots, its effect, ammo, colours, and the
/// numbers the player set (None: as the preset designs it). Two are equal when every value is.
#[derive(Clone, Debug)]
pub(crate) struct WeaponDef {
    pub(crate) name: String,
    pub(crate) base: usize,
    pub(crate) shot: Shot,
    pub(crate) effect: Effect,
    pub(crate) ammo: Ammo,
    pub(crate) color: Color,
    pub(crate) glow: Color,
    own: [Option<f32>; WField::COUNT],
}

impl WeaponDef {
    /// A preset under its own name.
    pub(crate) fn preset(base: usize) -> WeaponDef {
        WeaponDef::named(preset_name(base), base)
    }

    /// A preset under a name.
    pub(crate) fn named(name: &str, base: usize) -> WeaponDef {
        let p = &PRESETS[base.min(PRESETS.len() - 1)];
        WeaponDef {
            name: name.to_string(),
            base: base.min(PRESETS.len() - 1),
            shot: p.shot,
            effect: p.effect,
            ammo: p.ammo,
            color: rgb(p.color),
            glow: rgb(p.glow),
            own: [None; WField::COUNT],
        }
    }

    /// A number of it.
    pub(crate) fn get(&self, f: WField) -> f32 {
        self.own[f as usize].unwrap_or_else(|| design(self.base, f))
    }

    /// Sets a number, kept in its range (whole where whole, a switch 0 or 1); not a number changes nothing.
    pub(crate) fn set(&mut self, f: WField, v: f32) {
        if !v.is_finite() {
            return;
        }
        let d = f.def();
        let v = v.clamp(d.lo, d.hi);
        let v = match d.form {
            Form::Whole => v.round(),
            Form::Switch => f32::from(u8::from(v > 0.5)),
            _ => v,
        };
        // The designed value is kept as None, so the pistol's stays the live parameter.
        self.own[f as usize] = (v != design(self.base, f)).then_some(v);
    }

    /// A switch is on.
    pub(crate) fn on(&self, f: WField) -> bool {
        self.get(f) > 0.5
    }

    /// A whole number of it.
    pub(crate) fn count(&self, f: WField) -> u32 {
        self.get(f).round().max(0.0) as u32
    }

    /// Seconds between two shots.
    pub(crate) fn gap(&self) -> f32 {
        1.0 / self.get(F::Rate).max(0.01)
    }

    /// The reserve: None endless.
    pub(crate) fn reserve(&self) -> Option<u32> {
        let r = self.get(F::Reserve);
        (r >= 0.0).then(|| r.round() as u32)
    }

    /// Whether it looks as its preset does (colours and the model's numbers).
    pub(crate) fn looks_designed(&self) -> bool {
        let p = WeaponDef::named(&self.name, self.base);
        self.shot == p.shot
            && self.color == p.color
            && self.glow == p.glow
            && [
                F::Length,
                F::Thickness,
                F::Barrels,
                F::Ring,
                F::Scope,
                F::Magazine,
            ]
            .iter()
            .all(|f| self.get(*f) == p.get(*f))
    }

    /// Back to its preset's design (the name stays).
    pub(crate) fn reset(&mut self) {
        *self = WeaponDef::named(&self.name, self.base);
    }

    /// As its preset designs it.
    pub(crate) fn designed(&self) -> bool {
        *self == WeaponDef::named(&self.name, self.base)
    }
}

impl PartialEq for WeaponDef {
    fn eq(&self, o: &WeaponDef) -> bool {
        (
            &self.name,
            self.base,
            self.shot,
            self.effect,
            self.ammo,
            self.color,
            self.glow,
        ) == (&o.name, o.base, o.shot, o.effect, o.ammo, o.color, o.glow)
            && WField::ALL.iter().all(|f| self.get(*f) == o.get(*f))
    }
}

/// The weapons carried, the one in hand and the other players' weapon.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Arsenal {
    weapons: Vec<WeaponDef>,
    /// The name of the weapon in hand (None: the pistol when carried, else the first).
    equipped: Option<String>,
    /// The weapon the other players carry, by name (a carried weapon's, else a preset's; None: their own
    /// pistol as before).
    rival: Option<String>,
}

impl Default for Arsenal {
    fn default() -> Self {
        Arsenal {
            weapons: Arsenal::designed_weapons(),
            equipped: None,
            rival: None,
        }
    }
}

impl Arsenal {
    /// The designed weapons: the pistol and the artifact gun.
    fn designed_weapons() -> Vec<WeaponDef> {
        vec![WeaponDef::preset(PISTOL), WeaponDef::preset(ARTIFACT_GUN)]
    }

    /// The weapons carried.
    pub(crate) fn weapons(&self) -> &[WeaponDef] {
        &self.weapons
    }

    /// The carried weapon of this name.
    pub(crate) fn find(&self, name: &str) -> Option<&WeaponDef> {
        self.weapons.iter().find(|w| w.name == name)
    }

    /// Sets the weapons: one per name (the later wins), at most `MOST_WEAPONS`; none brings the designed
    /// pistol back. The weapon in hand stays when it is still carried.
    pub(crate) fn set_weapons(&mut self, list: Vec<WeaponDef>) {
        let mut out: Vec<WeaponDef> = Vec::new();
        for w in list {
            match out.iter().position(|o| o.name == w.name) {
                Some(i) => out[i] = w,
                None if out.len() < MOST_WEAPONS => out.push(w),
                None => {}
            }
        }
        if out.is_empty() {
            out.push(WeaponDef::preset(PISTOL));
        }
        self.weapons = out;
        if self
            .equipped
            .as_ref()
            .is_some_and(|e| self.find(e).is_none())
        {
            self.equipped = None;
        }
    }

    /// The name of the weapon in hand.
    pub(crate) fn equipped_name(&self) -> &str {
        &self.equipped().name
    }

    /// The weapon in hand.
    pub(crate) fn equipped(&self) -> &WeaponDef {
        self.equipped
            .as_ref()
            .and_then(|e| self.find(e))
            .or_else(|| self.find(preset_name(PISTOL)))
            .unwrap_or(&self.weapons[0])
    }

    /// Takes a carried weapon in hand; false when none is called so.
    pub(crate) fn equip(&mut self, name: &str) -> bool {
        if self.find(name).is_none() {
            return false;
        }
        let default = Arsenal {
            equipped: None,
            ..self.clone()
        };
        self.equipped = (default.equipped_name() != name).then(|| name.to_string());
        true
    }

    /// A weapon found in the world: carried under a name no carried weapon has ("rusty shotgun 2" when one is
    /// so called) and taken in hand. With `MOST_WEAPONS` carried it takes the place of the one in hand, which is
    /// given back to be dropped where the found one lay.
    pub(crate) fn take_found(&mut self, mut found: WeaponDef) -> Option<WeaponDef> {
        let stem = found.name.clone();
        let mut n = 1;
        while self.find(&found.name).is_some() {
            n += 1;
            found.name = format!("{stem} {n}");
        }
        let name = found.name.clone();
        let dropped = if self.weapons.len() >= MOST_WEAPONS {
            let now = self.equipped_name().to_string();
            let i = self.weapons.iter().position(|w| w.name == now)?;
            Some(std::mem::replace(&mut self.weapons[i], found))
        } else {
            self.weapons.push(found);
            None
        };
        self.equip(&name);
        dropped
    }

    /// The weapon a slot key draws: the first weapon on that slot, or the next after the one in hand when it
    /// is on that slot already (two weapons on one key cycle).
    pub(crate) fn on_slot(&self, slot: u32) -> Option<&str> {
        let on: Vec<&WeaponDef> = self
            .weapons
            .iter()
            .filter(|w| w.count(F::Slot) == slot)
            .collect();
        let now = self.equipped_name();
        let at = on.iter().position(|w| w.name == now);
        let next = match at {
            Some(i) => on.get((i + 1) % on.len()),
            None => on.first(),
        };
        next.map(|w| w.name.as_str())
    }

    /// The other players' weapon: None as designed (their own pistol), else the carried weapon of that name
    /// or the preset it names.
    pub(crate) fn rival_weapon(&self) -> Option<WeaponDef> {
        let name = self.rival.as_ref()?;
        self.find(name)
            .cloned()
            .or_else(|| from_word(name).map(WeaponDef::preset))
    }

    /// The name of the other players' weapon (None as designed).
    pub(crate) fn rival_name(&self) -> Option<&str> {
        self.rival.as_deref()
    }

    /// Whether the weapons carried are the designed ones.
    pub(crate) fn designed_weapons_carried(&self) -> bool {
        self.weapons == Arsenal::designed_weapons()
    }

    /// The weapons in words ("pistol on 1, artifact gun on 2"), for the watch's facts.
    pub(crate) fn text(&self) -> String {
        self.weapons
            .iter()
            .map(|w| format!("{} on {}", w.name, key_of(w.count(F::Slot))))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// A weapon's numbers as a table for the game document; the words name the weapon ("the magazine of the
/// pistol").
fn weapon_fields(w: &WeaponDef) -> Vec<Field<WeaponDef>> {
    WField::ALL
        .iter()
        .map(|f| {
            let d = f.def();
            Field {
                id: d.id,
                label: Cow::Owned(format!("{} of the {}", d.label, w.name)),
                meaning: d.meaning,
                form: d.form,
                lo: d.lo,
                hi: d.hi,
                default: design(w.base, *f),
                tag: *f as usize,
                get: |w: &WeaponDef, i| w.get(WField::ALL[i]),
                set: |w: &mut WeaponDef, i, v| w.set(WField::ALL[i], v),
            }
        })
        .collect()
}

/// A weapon as JSON: its name and preset, and the rest: all of it (`full`), else what differs from the
/// preset's design.
pub(crate) fn weapon_json(w: &WeaponDef, full: bool) -> Value {
    let p = WeaponDef::named(&w.name, w.base);
    let mut map = Map::new();
    map.insert("name".into(), w.name.clone().into());
    map.insert("base".into(), preset_name(w.base).into());
    if full || w.shot != p.shot {
        map.insert("kind".into(), w.shot.name().into());
    }
    if full || w.effect != p.effect {
        map.insert("effect".into(), w.effect.name().into());
    }
    if full || w.ammo != p.ammo {
        map.insert("ammo".into(), w.ammo.name().into());
    }
    if full || w.color != p.color {
        map.insert("color".into(), color_text(Some(w.color)).into());
    }
    if full || w.glow != p.glow {
        map.insert("glow".into(), color_text(Some(w.glow)).into());
    }
    map.extend(fields_json(&weapon_fields(w), w, full));
    // A kind or an effect of its own sets numbers of its own when applied (`weapon_patch`); a number the
    // player set back to the preset's design is written, so loading does not set it again.
    if !full {
        let mut own: Vec<WField> = Vec::new();
        if w.shot != p.shot {
            own.extend_from_slice(kind_numbers(w.shot).1);
        }
        if w.effect != p.effect {
            own.push(F::Damage);
        }
        let rows = weapon_fields(w);
        for f in own {
            let row = &rows[f as usize];
            map.entry(row.id).or_insert_with(|| row.json(w.get(f)));
        }
    }
    Value::Object(map)
}

/// Whether a patch value says yes.
fn yes(v: Option<&Value>) -> bool {
    v.and_then(agent_number).is_some_and(|n| n > 0.5)
}

/// What a number of a weapon is now, said of the weapon ("is automatic", "holds 50 rounds").
fn said(f: WField, now: f32, shot: Shot) -> String {
    let n = crate::game::plain(now);
    let on = now > 0.5;
    match f {
        F::Slot => format!("is on key {}", key_of(now.round() as u32)),
        F::Damage if shot == Shot::Beam => format!("does {n} damage a second"),
        F::Damage => format!("does {n} damage a hit"),
        F::Rate => format!("fires {n} shots a second"),
        F::Automatic if on => "is automatic".into(),
        F::Automatic => "fires one shot a pull".into(),
        F::Burst if now <= 1.0 => "fires single shots".into(),
        F::Burst => format!("fires bursts of {n}"),
        F::Magazine if now == 0.0 => "has no magazine".into(),
        F::Magazine if now == 1.0 => "holds 1 round".into(),
        F::Magazine => format!("holds {n} rounds"),
        F::Reload if now == 0.0 => "reloads at once".into(),
        F::Reload => format!("reloads in {n} s"),
        F::Reserve if now < 0.0 => "has endless ammo".into(),
        F::Reserve => format!("has {n} spare rounds"),
        F::Pellets => format!("fires {n} pellets a shot"),
        F::Spread if now == 0.0 => "shoots dead straight".into(),
        F::Spread => format!("has a spread of {n}"),
        F::Range => format!("reaches {n} m"),
        F::Recoil if now == 0.0 => "has no recoil".into(),
        F::Recoil => format!("has a recoil of {n}"),
        F::Knockback if now == 0.0 => "pushes nothing back".into(),
        F::Knockback => format!("knocks back at {n} m/s"),
        F::Speed => format!("shoots at {n} m/s"),
        F::Gravity if now == 0.0 => "shoots straight, without drop".into(),
        F::Gravity => format!("has a drop of {n}"),
        F::Bounces if now == 0.0 => "does not bounce".into(),
        F::Bounces => format!("bounces {n} times"),
        F::Fuse if now == 0.0 => "goes off on contact".into(),
        F::Fuse => format!("has a fuse of {n} s"),
        F::Homing if now == 0.0 => "does not home in".into(),
        F::Homing => format!("homes in on creatures ({:.0} percent)", now * 100.0),
        F::Blast if now == 0.0 => "does not explode".into(),
        F::Blast => format!("has a blast of {n} m"),
        F::BlastDamage => format!("has a blast damage of {n}"),
        F::Pierce if now == 0.0 => "stops at the first body".into(),
        F::Pierce => format!("goes through {n} bodies"),
        F::Kills if on => "kills with one hit".into(),
        F::Kills => "no longer kills with one hit".into(),
        F::Length => format!("has a length of {n}"),
        F::Thickness => format!("has a thickness of {n}"),
        F::Barrels if now == 1.0 => "has 1 barrel".into(),
        F::Barrels => format!("has {n} barrels"),
        F::Ring if on => "has its barrels in a ring".into(),
        F::Ring => "has its barrels side by side".into(),
        F::Scope if now == 0.0 => "has no scope".into(),
        F::Scope => format!("has a scope ({n}x)"),
        F::Pitch => format!("sounds at {n} times the pitch"),
        F::Volume if now == 0.0 => "is silent".into(),
        F::Volume => format!("is {n} times as loud"),
        F::Tracer if on => "shows tracers".into(),
        F::Tracer => "shows no tracers".into(),
        F::Flash if now == 0.0 => "has no muzzle flash".into(),
        F::Flash => format!("has a muzzle flash of {n}"),
    }
}

/// The numbers a weapon takes from the preset of a kind when it is turned to that kind and has them as its
/// own preset designs them (a pistol that shoots grenades throws them in an arc, bounces them and blasts).
fn kind_numbers(s: Shot) -> (&'static str, &'static [WField]) {
    match s {
        Shot::Bullet => ("rifle", &[]),
        Shot::Pellets => ("shotgun", &[F::Pellets, F::Spread]),
        Shot::Rocket => (
            "rocket launcher",
            &[F::Speed, F::Gravity, F::Blast, F::BlastDamage],
        ),
        Shot::Grenade => (
            "grenade launcher",
            &[
                F::Speed,
                F::Gravity,
                F::Bounces,
                F::Fuse,
                F::Blast,
                F::BlastDamage,
            ],
        ),
        Shot::Beam => ("laser", &[F::Automatic]),
        Shot::Melee => ("sword", &[F::Range, F::Knockback]),
    }
}

/// The blast an explosive shot gets when it has none (m), and its damage at the core.
pub(crate) const EXPLOSIVE: (f32, f32) = (2.0, 80.0);

/// Changes the fields of a weapon a patch item names. What changed is said of the weapon (`preds`: "is
/// automatic", "holds 50 rounds"); what was skipped and what was so already go into the report.
fn weapon_patch(
    w: &mut WeaponDef,
    map: &Map<String, Value>,
    preds: &mut Vec<String>,
    report: &mut Report,
) {
    // The fields the item names itself (a kind's numbers do not overwrite them).
    let named: Vec<WField> = map
        .keys()
        .filter_map(|k| {
            let k = ALIASES
                .iter()
                .find(|a| a.0 == k)
                .map_or(k.as_str(), |a| a.1);
            WField::from_word(k)
        })
        .collect();
    for (id, value) in map {
        let id = ALIASES
            .iter()
            .find(|a| a.0 == id)
            .map_or(id.as_str(), |a| a.1);
        match id {
            "name" | "base" | "remove" | "reset" | "rename" => {}
            "kind" | "shot" => match value.as_str().and_then(Shot::from_word) {
                Some(s) if s == w.shot => report.same += 1,
                Some(s) => {
                    w.shot = s;
                    let (preset, fields) = kind_numbers(s);
                    let from = from_word(preset).unwrap_or(PISTOL);
                    for f in fields {
                        if w.own[*f as usize].is_none() && !named.contains(f) {
                            w.set(*f, design(from, *f));
                        }
                    }
                    preds.push(format!("shoots {} now", plural_shot(s)));
                }
                None => {
                    report
                        .skipped
                        .push(format!("kind: {} is not {}", brief(value), Shot::names()))
                }
            },
            "effect" => match value.as_str().and_then(Effect::from_word) {
                Some(e) if e == w.effect => report.same += 1,
                Some(e) => {
                    w.effect = e;
                    // A ray that befriends, resizes or pushes hurts no more, unless the item says how much.
                    let mild = matches!(
                        e,
                        Effect::Befriend | Effect::Shrink | Effect::Grow | Effect::Push
                    );
                    if mild && w.own[F::Damage as usize].is_none() && !named.contains(&F::Damage) {
                        w.set(F::Damage, 0.0);
                    }
                    preds.push(format!("{} now", e.words()));
                }
                None => report.skipped.push(format!(
                    "effect: {} is not {}",
                    brief(value),
                    Effect::names()
                )),
            },
            // Ammo: what it uses ("rounds", "artifacts"), endless, or a number for the magazine.
            "ammo" => {
                let word = value.as_str().map(|s| s.trim().to_lowercase());
                let endless = word
                    .as_deref()
                    .is_some_and(|s| ["endless", "infinite", "unlimited"].contains(&s));
                if endless {
                    number_patch(w, F::Reserve, &Value::from(-1), preds, report);
                } else if let Some(a) = word.as_deref().and_then(Ammo::from_word) {
                    if a == w.ammo {
                        report.same += 1;
                    } else {
                        w.ammo = a;
                        preds.push(format!("uses {} now", a.name()));
                    }
                } else if agent_number(value).is_some() {
                    number_patch(w, F::Magazine, value, preds, report);
                } else {
                    report
                        .skipped
                        .push(format!("ammo: {} is not rounds or artifacts", brief(value)));
                }
            }
            // Explosive shots: a blast where they end (with damage), or none.
            "explosive" | "explodes" => match agent_number(value) {
                Some(n) if n > 0.5 => {
                    if w.get(F::Blast) > 0.0 {
                        report.same += 1;
                    } else {
                        w.set(F::Blast, EXPLOSIVE.0);
                        if w.get(F::BlastDamage) <= 0.0 {
                            w.set(F::BlastDamage, EXPLOSIVE.1);
                        }
                        preds.push(said(F::Blast, w.get(F::Blast), w.shot));
                    }
                }
                Some(_) => number_patch(w, F::Blast, &Value::from(0), preds, report),
                None => report
                    .skipped
                    .push(format!("explosive: {} is not true or false", brief(value))),
            },
            "color" | "glow" => {
                let Some(color) = agent_color(value) else {
                    report
                        .skipped
                        .push(format!("{id}: {} is not a colour", brief(value)));
                    continue;
                };
                let p = WeaponDef::named(&w.name, w.base);
                let (slot, natural) = if id == "color" {
                    (&mut w.color, p.color)
                } else {
                    (&mut w.glow, p.glow)
                };
                let new = color.map_or(natural, |c| c.1);
                if *slot == new {
                    report.same += 1;
                    continue;
                }
                *slot = new;
                let name = color.map_or("as designed", |c| c.0);
                preds.push(if id == "color" {
                    format!("is {name}")
                } else {
                    format!("glows {name}")
                });
            }
            _ => match WField::from_word(id) {
                // A field's id, or a word for it ("fire rate", "clip").
                Some(f) => number_patch(w, f, value, preds, report),
                None => report.skipped.push(format!("unknown weapon field {id}")),
            },
        }
    }
}

/// Sets a number of a weapon from a patch value, kept in its range: what it is now is said (`preds`), a value
/// beyond the range says so, one that is so already counts as the same.
fn number_patch(
    w: &mut WeaponDef,
    f: WField,
    value: &Value,
    preds: &mut Vec<String>,
    report: &mut Report,
) {
    let d = f.def();
    let Some(want) = agent_number(value) else {
        let kind = if d.form == Form::Switch {
            "true or false"
        } else {
            "a number"
        };
        report
            .skipped
            .push(format!("{}: {} is not {kind}", d.id, brief(value)));
        return;
    };
    let limit = match d.form {
        Form::Switch => "",
        _ if want > d.hi => " (the highest it goes)",
        _ if want < d.lo => " (the lowest it goes)",
        _ => "",
    };
    let before = w.get(f);
    w.set(f, want);
    let now = w.get(f);
    if now != before {
        preds.push(format!("{}{limit}", said(f, now, w.shot)));
    } else if !limit.is_empty() {
        report.skipped.push(format!(
            "{} of the {} is already at its limit of {}",
            d.label,
            w.name,
            crate::game::plain(now)
        ));
    } else {
        report.same += 1;
    }
}

/// What a weapon's changes say, in one sentence: "the pistol is automatic and holds 50 rounds"; a blast
/// alone on a weapon that shot without one, "the rifle's bullets explode".
fn weapon_sentence(name: &str, shot: Shot, preds: &[String], blasted: bool) -> String {
    let list = |preds: &[&String]| match preds.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!(
            "{} and {last}",
            rest.iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => preds.iter().map(|p| p.as_str()).collect(),
    };
    if blasted && shot != Shot::Beam && shot != Shot::Melee {
        let shots = match shot {
            Shot::Pellets => "pellets",
            Shot::Rocket => "rockets",
            Shot::Grenade => "grenades",
            _ => "bullets",
        };
        // The blast's own numbers are what "explode" says.
        let others: Vec<&String> = preds
            .iter()
            .filter(|p| !p.starts_with("has a blast"))
            .collect();
        return match others.is_empty() {
            true => format!("the {name}'s {shots} explode"),
            false => format!("the {name}'s {shots} explode and it {}", list(&others)),
        };
    }
    let all: Vec<&String> = preds.iter().collect();
    format!("the {name} {}", list(&all))
}

/// A kind of shot for several of them ("rockets").
fn plural_shot(s: Shot) -> &'static str {
    match s {
        Shot::Bullet => "bullets",
        Shot::Pellets => "pellets",
        Shot::Rocket => "rockets",
        Shot::Grenade => "grenades",
        Shot::Beam => "a beam",
        Shot::Melee => "nothing, it strikes",
    }
}

/// Patches the weapons with a list of items, each a weapon by its `name`: a new name adds one (made from the
/// preset `base` names, else the one its name names, else the pistol), a known one changes the fields the item
/// has (`rename` gives it another name), `"remove": true` removes it, `"reset": true` makes it as its preset
/// designs it (before the item's other fields). With `replace` the list becomes exactly the items. Removing
/// the last weapon brings the designed pistol back.
fn weapons_patch(a: &mut Arsenal, items: &[Value], replace: bool, report: &mut Report) {
    let old: Vec<WeaponDef> = a.weapons.clone();
    let held = a.equipped_name().to_string();
    let mut list: Vec<WeaponDef> = if replace { Vec::new() } else { old.clone() };
    let mut renamed: Vec<(String, String)> = Vec::new();
    // What new weapons are like, said after they are given.
    let mut fresh_said: Vec<(String, String)> = Vec::new();
    for item in items {
        let Some(map) = item.as_object() else {
            report
                .skipped
                .push(format!("weapons: {} is not a weapon", brief(item)));
            continue;
        };
        let name = map
            .get("name")
            .and_then(Value::as_str)
            .and_then(crate::creatures::clean_name);
        let Some(name) = name else {
            report
                .skipped
                .push(format!("weapons: the weapon {} has no name", brief(item)));
            continue;
        };
        // A word for the weapon in hand ("my gun") is that weapon, unless one is called so.
        let name = if HELD_WORDS.contains(&name.as_str()) && !list.iter().any(|w| w.name == name) {
            held.clone()
        } else {
            name
        };
        let at = list.iter().position(|w| w.name == name);
        if yes(map.get("remove")) {
            match at {
                Some(i) => {
                    list.remove(i);
                }
                None => report.skipped.push(format!("you carry no {name}")),
            }
            continue;
        }
        let base = match map.get("base") {
            None => None,
            Some(b) => {
                let base = b.as_str().and_then(from_word);
                if base.is_none() {
                    report
                        .skipped
                        .push(format!("base: {} is not a weapon I know", brief(b)));
                }
                base
            }
        };
        let was = at
            .map(|i| list[i].clone())
            .or_else(|| old.iter().find(|w| w.name == name).cloned());
        let known = was.is_some();
        let mut w = match was {
            Some(w) => w,
            None if list.len() >= MOST_WEAPONS => {
                report.skipped.push(format!(
                    "no room for the {name}: at most {MOST_WEAPONS} weapons"
                ));
                continue;
            }
            None => WeaponDef::named(&name, base.or_else(|| from_word(&name)).unwrap_or(PISTOL)),
        };
        let mut fields = Report::default();
        let mut preds = Vec::new();
        let had_blast = w.get(F::Blast) > 0.0;
        if yes(map.get("reset")) {
            if w.designed() {
                fields.same += 1;
            } else {
                w.reset();
                fields
                    .changed
                    .push(format!("the {} is as designed again", w.name));
            }
        }
        if let Some(base) = base.filter(|b| known && *b != w.base) {
            let mut made = WeaponDef::named(&w.name, base);
            made.color = w.color;
            made.glow = w.glow;
            w = made;
            fields.changed.push(format!(
                "the {} is made like a {} now",
                name,
                preset_name(base)
            ));
        }
        weapon_patch(&mut w, map, &mut preds, &mut fields);
        if !preds.is_empty() {
            let blasted = !had_blast && w.get(F::Blast) > 0.0;
            fields
                .changed
                .push(weapon_sentence(&w.name, w.shot, &preds, blasted));
        }
        if let Some(to) = map.get("rename") {
            match to.as_str().and_then(crate::creatures::clean_name) {
                Some(to) if to == w.name => fields.same += 1,
                Some(to) if list.iter().any(|o| o.name == to) => fields
                    .skipped
                    .push(format!("rename: you carry {} already", a_name(&to))),
                Some(to) => {
                    fields
                        .changed
                        .push(format!("the {} is called {to} now", w.name));
                    renamed.push((w.name.clone(), to.clone()));
                    w.name = to;
                }
                None => fields
                    .skipped
                    .push(format!("rename: {} is not a name", brief(to))),
            }
        }
        if known || replace {
            report.changed.append(&mut fields.changed);
            report.same += fields.same;
        } else {
            // What a new weapon is like besides its key is said after it is given.
            let preds: Vec<String> = preds
                .into_iter()
                .filter(|p| !p.starts_with("is on key"))
                .collect();
            if !preds.is_empty() {
                let blasted =
                    w.get(F::Blast) > 0.0 && WeaponDef::named(&w.name, w.base).get(F::Blast) <= 0.0;
                fresh_said.push((
                    w.name.clone(),
                    weapon_sentence(&w.name, w.shot, &preds, blasted),
                ));
            }
        }
        report.skipped.append(&mut fields.skipped);
        match at {
            Some(i) => list[i] = w,
            None => list.push(w),
        }
    }
    // The weapon in hand follows its new name.
    for (from, to) in &renamed {
        if *from == held {
            a.equipped = Some(to.clone());
        }
    }
    a.set_weapons(list);
    // The weapon in hand stays in hand while it is carried (a pistol given back does not take its place).
    let held = renamed
        .iter()
        .find(|(from, _)| *from == held)
        .map_or(held.clone(), |(_, to)| to.clone());
    if a.find(&held).is_some() && a.equipped_name() != held {
        a.equipped = Some(held);
    }
    // The other players' weapon follows a rename; a weapon of the player's own that is gone leaves them its
    // preset.
    if let Some(r) = a.rival.clone() {
        if let Some((_, to)) = renamed.iter().find(|(from, _)| *from == r) {
            a.rival = Some(to.clone());
        } else if a.find(&r).is_none()
            && from_word(&r).is_none()
            && let Some(was) = old.iter().find(|w| w.name == r)
        {
            let to = preset_name(was.base);
            a.rival = Some(to.to_string());
            report
                .changed
                .push(format!("the other players carry {} now", a_name(to)));
        }
    }
    let new = &a.weapons;
    if *new == old {
        report.same += 1;
        return;
    }
    if replace {
        report
            .changed
            .insert(0, format!("you carry {}", a.text_names()));
        return;
    }
    for w in &old {
        let gone = new.iter().all(|n| n.name != w.name)
            && !renamed.iter().any(|(from, _)| *from == w.name);
        if gone {
            report.changed.push(format!("the {} is gone", w.name));
        }
    }
    for w in new {
        let fresh =
            old.iter().all(|o| o.name != w.name) && !renamed.iter().any(|(_, to)| *to == w.name);
        if fresh && w.name == preset_name(w.base) {
            report.changed.push(format!(
                "you have {} on key {}",
                a_name(&w.name),
                key_of(w.count(F::Slot))
            ));
        } else if fresh {
            report.changed.push(format!(
                "new weapon: {}, on key {}",
                w.name,
                key_of(w.count(F::Slot))
            ));
        }
        if fresh && let Some((_, said)) = fresh_said.iter().find(|(n, _)| *n == w.name) {
            report.changed.push(said.clone());
        }
    }
}

/// Words for the weapon in hand an item may name it by ("my gun").
const HELD_WORDS: [&str; 12] = [
    "my gun",
    "my weapon",
    "the gun",
    "the weapon",
    "gun",
    "weapon",
    "this gun",
    "this weapon",
    "current weapon",
    "my current weapon",
    "equipped",
    "held",
];

/// A weapon's name with its article: "a pistol", "an artifact gun", "an smg" (a first word with no vowel is
/// said letter by letter).
pub(crate) fn a_name(name: &str) -> String {
    let first = name.split(' ').next().unwrap_or(name);
    let spelled = !first.contains(['a', 'e', 'i', 'o', 'u', 'y']);
    let an = if spelled {
        first.starts_with(['a', 'e', 'f', 'h', 'i', 'l', 'm', 'n', 'o', 'r', 's', 'x'])
    } else {
        name.starts_with(['a', 'e', 'i', 'o', 'u'])
    };
    format!("{} {name}", if an { "an" } else { "a" })
}

impl Arsenal {
    /// The names of the weapons ("a pistol and an artifact gun").
    fn text_names(&self) -> String {
        let names: Vec<String> = self.weapons.iter().map(|w| a_name(&w.name)).collect();
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.join(""),
        }
    }
}

/// Words that make a wish about weapons (its schema then goes into the agent's prompt).
const WEAPON_WORDS: [&str; 26] = [
    "weapon",
    "weapons",
    "gun",
    "guns",
    "arsenal",
    "shoot",
    "shoots",
    "shooting",
    "fire",
    "fires",
    "ammo",
    "magazine",
    "rounds",
    "reload",
    "equipped",
    "equip",
    "recoil",
    "scope",
    "pellets",
    "tracer",
    "tracers",
    "barrels",
    "barrel",
    "projectile",
    "projectiles",
    "melee",
];

/// Whether a wish is about weapons: a weapon word or a preset's name or word.
pub(crate) fn about(line: &str) -> bool {
    let lower = line.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().any(|w| WEAPON_WORDS.contains(w))
        || PRESETS.iter().any(|p| {
            // "Artifacts" alone are the pits' and the goal's, not the artifact gun.
            std::iter::once(&p.name)
                .chain(p.words.iter())
                .any(|n| *n != "artifact" && contains_words(&words, n))
        })
}

/// Whether the words hold a phrase as whole words (a plural too).
fn contains_words(words: &[&str], phrase: &str) -> bool {
    let want: Vec<&str> = phrase.split(' ').collect();
    words.windows(want.len()).any(|win| {
        win.iter()
            .zip(&want)
            .enumerate()
            .all(|(i, (w, p))| w == p || (i + 1 == want.len() && w.strip_suffix('s') == Some(p)))
    })
}

/// `weapons`: the weapons carried. The document writes `{"replace": true, "weapons": [...]}` (each with its
/// `name`, `base` preset and what differs from that preset) when they differ from the design. A patch may
/// be that (without `replace` only the weapons it names change), a plain list, or one weapon.
pub(crate) struct Weapons;

impl Section for Weapons {
    fn key(&self) -> &'static str {
        "weapons"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let a = &p.tuning.arsenal;
        if !full && a.designed_weapons_carried() {
            return Value::Null;
        }
        let list: Vec<Value> = a.weapons.iter().map(|w| weapon_json(w, full)).collect();
        serde_json::json!({ "replace": true, "weapons": list })
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let a = &mut p.tuning.arsenal;
        match v {
            Value::Array(items) => weapons_patch(a, items, false, report),
            Value::Object(map) if map.contains_key("name") => {
                weapons_patch(a, std::slice::from_ref(v), false, report);
            }
            Value::Object(map) => {
                let replace = yes(map.get("replace"));
                match map.get("weapons").or_else(|| map.get("list")) {
                    Some(Value::Array(items)) => weapons_patch(a, items, replace, report),
                    Some(other) => report.skipped.push(format!(
                        "weapons: {} is not a list of weapons",
                        brief(other)
                    )),
                    None if replace => weapons_patch(a, &[], true, report),
                    None => report
                        .skipped
                        .push(format!("weapons: {} is not a list of weapons", brief(v))),
                }
                for key in map.keys() {
                    if !["replace", "weapons", "list"].contains(&key.as_str()) {
                        report.skipped.push(format!("unknown weapons field {key}"));
                    }
                }
            }
            _ => report
                .skipped
                .push(format!("weapons: {} is not a list of weapons", brief(v))),
        }
    }

    fn reset(&self, p: &mut Parts) {
        let a = &mut p.tuning.arsenal;
        a.weapons = Arsenal::designed_weapons();
        a.equipped = None;
    }

    /// The weapons as they are and, for a wish about weapons, how to change them: every field once.
    fn schema(&self, p: &Parts, line: &str) -> String {
        if !about(line) {
            return String::new();
        }
        let a = &p.tuning.arsenal;
        let now: Vec<Value> = a.weapons.iter().map(|w| weapon_json(w, false)).collect();
        let presets: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        let mut text = format!(
            "Weapons now: {}; in hand: {}; the other players carry: {}\n\
             \"weapons\" is a list changed per item by \"name\" (at most {MOST_WEAPONS}): a new name adds one \
             (\"base\": a preset, one of {}), a known name changes only the fields given, \"rename\": a new \
             name, \"remove\": true, \"reset\": true. \"equipped\": the name of a carried weapon to hold. \
             \"rival_weapon\": the weapon the other players carry. Fields (name: meaning; range):\n\
             kind: {}\neffect: {}\nammo: rounds or artifacts\ncolor, glow: a colour or \"#rrggbb\"\n",
            Value::Array(now),
            a.equipped_name(),
            a.rival.as_deref().unwrap_or("their pistol"),
            presets.join(", "),
            Shot::names(),
            Effect::names(),
        );
        text.push_str(&fields_schema_rows());
        let held = a.equipped_name();
        text.push_str(&format!(
            "Examples: a new weapon: {{\"weapons\": [{{\"name\": \"shredder\", \"base\": \"minigun\", \
             \"color\": \"red\", \"blast\": 2, \"barrels\": 3}}]}}; the weapon in hand (\"my gun\"): \
             {{\"weapons\": [{{\"name\": \"{held}\", \"automatic\": true, \"magazine\": 50}}]}}; a weapon \
             gone: {{\"weapons\": [{{\"name\": \"shotgun\", \"remove\": true}}]}}. To draw one: \
             {{\"equipped\": \"shotgun\"}}.\n",
        ));
        text
    }
}

/// The weapon fields for the agent, compact: "id: meaning; lo-hi".
fn fields_schema_rows() -> String {
    FIELDS
        .iter()
        .map(|d| {
            let range = match d.form {
                Form::Switch => "true or false".to_string(),
                _ => format!("{}-{}", d.lo, d.hi),
            };
            format!("{}: {}; {range}\n", d.id, d.meaning)
        })
        .collect()
}

/// `equipped`: the name of the weapon in hand (as designed the pistol).
pub(crate) struct Equipped;

impl Section for Equipped {
    fn key(&self) -> &'static str {
        "equipped"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let a = &p.tuning.arsenal;
        if full || a.equipped.is_some() || a.equipped_name() != preset_name(PISTOL) {
            a.equipped_name().into()
        } else {
            Value::Null
        }
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let a = &mut p.tuning.arsenal;
        let Some(name) = v.as_str().and_then(crate::creatures::clean_name) else {
            report
                .skipped
                .push(format!("equipped: {} is not a name", brief(v)));
            return;
        };
        // A preset's word for a carried weapon of that preset ("bazooka" for the rocket launcher).
        let name = if a.find(&name).is_some() {
            name
        } else {
            match from_word(&name).and_then(|b| a.weapons.iter().find(|w| w.base == b)) {
                Some(w) => w.name.clone(),
                None => {
                    report.skipped.push(format!("you carry no {name}"));
                    return;
                }
            }
        };
        if a.equipped_name() == name {
            report.same += 1;
        } else if a.equip(&name) {
            report.changed.push(format!("you hold the {name}"));
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.arsenal.equipped = None;
    }

    fn schema(&self, _p: &Parts, _line: &str) -> String {
        String::new()
    }
}

/// `rival_weapon`: the weapon the other players carry, by name (written only when chosen).
pub(crate) struct RivalWeapon;

impl Section for RivalWeapon {
    fn key(&self) -> &'static str {
        "rival_weapon"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        match &p.tuning.arsenal.rival {
            Some(name) => name.clone().into(),
            None if full => "pistol".into(),
            None => Value::Null,
        }
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let a = &mut p.tuning.arsenal;
        let Some(name) = v.as_str().and_then(crate::creatures::clean_name) else {
            report
                .skipped
                .push(format!("rival_weapon: {} is not a name", brief(v)));
            return;
        };
        let want = if ["pistol", "natural", "normal", "default", "none"].contains(&name.as_str()) {
            None
        } else if a.find(&name).is_some() {
            Some(name)
        } else if let Some(base) = from_word(&name) {
            Some(preset_name(base).to_string())
        } else {
            report
                .skipped
                .push(format!("rival_weapon: I know no weapon called {name}"));
            return;
        };
        if want == a.rival {
            report.same += 1;
            return;
        }
        report.changed.push(match &want {
            Some(n) => format!("the other players carry {}", a_name(n)),
            None => "the other players carry their pistols again".into(),
        });
        a.rival = want;
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.arsenal.rival = None;
    }

    fn schema(&self, _p: &Parts, _line: &str) -> String {
        String::new()
    }
}

/// Fire timing of a trigger: the time until the next shot may leave and the shots left of a burst.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Trigger {
    pub(crate) cooldown: f32,
    pub(crate) burst_left: u32,
}

impl Trigger {
    /// The shots that leave this frame. A pull (`pressed`) with the weapon ready starts a burst of `burst`
    /// shots, one every `gap` s; a pull while not ready is lost (as the pistol's always was); held, an
    /// automatic weapon starts the next burst as soon as it is ready. Continuous fire keeps the time over a
    /// frame, so the rate holds at any frame rate.
    pub(crate) fn step(
        &mut self,
        gap: f32,
        automatic: bool,
        burst: u32,
        pressed: bool,
        held: bool,
        dt: f32,
    ) -> u32 {
        self.cooldown = (self.cooldown - dt).max(-dt);
        if self.burst_left == 0 && self.cooldown <= 0.0 && pressed {
            self.cooldown = 0.0;
            self.burst_left = burst.max(1);
        }
        let mut n = 0;
        while self.cooldown <= 0.0 && n < MOST_PER_FRAME {
            if self.burst_left == 0 {
                if automatic && held {
                    self.burst_left = burst.max(1);
                } else {
                    break;
                }
            }
            n += 1;
            self.burst_left -= 1;
            self.cooldown += gap.max(0.001);
        }
        n
    }

    /// The burst ends (empty, reloading, another weapon).
    pub(crate) fn stop(&mut self) {
        self.burst_left = 0;
    }

    /// Another weapon is drawn: the burst ends and the new weapon is ready at once (the fire gap belongs to
    /// the weapon that shot).
    pub(crate) fn draw(&mut self) {
        *self = Trigger::default();
    }
}

/// The rounds of one carried weapon while the game runs (not saved): in the magazine and in reserve (None:
/// endless).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rounds {
    pub(crate) mag: u32,
    pub(crate) reserve: Option<u32>,
}

impl Rounds {
    /// A full weapon.
    pub(crate) fn full(w: &WeaponDef) -> Rounds {
        Rounds {
            mag: w.count(F::Magazine),
            reserve: w.reserve(),
        }
    }

    /// Kept within the weapon's numbers after a change (a smaller magazine, a new reserve).
    pub(crate) fn fit(&mut self, w: &WeaponDef, was: &WeaponDef) {
        self.mag = self.mag.min(w.count(F::Magazine));
        if w.reserve() != was.reserve() {
            self.reserve = w.reserve();
        }
        if w.count(F::Magazine) > was.count(F::Magazine) && self.mag == was.count(F::Magazine) {
            self.mag = w.count(F::Magazine);
        }
    }

    /// Whether a shot may leave: melee always; artifacts when one is carried; else a round in the magazine,
    /// or with no magazine one in reserve.
    pub(crate) fn ready(&self, w: &WeaponDef, artifacts: u32) -> bool {
        match (w.shot, w.ammo) {
            (Shot::Melee, _) => true,
            (_, Ammo::Artifacts) => artifacts > 0,
            _ if w.count(F::Magazine) > 0 => self.mag > 0,
            _ => self.reserve.is_none_or(|r| r > 0),
        }
    }

    /// Uses one round for a shot (nothing with infinite ammo; artifacts are the caller's).
    pub(crate) fn take(&mut self, w: &WeaponDef, infinite: bool) {
        if infinite || w.shot == Shot::Melee || w.ammo == Ammo::Artifacts {
            return;
        }
        if w.count(F::Magazine) > 0 {
            self.mag = self.mag.saturating_sub(1);
        } else if let Some(r) = self.reserve.as_mut() {
            *r = r.saturating_sub(1);
        }
    }

    /// Whether a reload makes sense: a magazine not full and rounds in reserve.
    pub(crate) fn can_reload(&self, w: &WeaponDef) -> bool {
        w.ammo == Ammo::Rounds
            && w.shot != Shot::Melee
            && self.mag < w.count(F::Magazine)
            && self.reserve.is_none_or(|r| r > 0)
    }

    /// A finished reload: the magazine filled from the reserve.
    pub(crate) fn reload(&mut self, w: &WeaponDef) {
        let need = w.count(F::Magazine).saturating_sub(self.mag);
        let got = self.reserve.map_or(need, |r| r.min(need));
        self.mag += got;
        if let Some(r) = self.reserve.as_mut() {
            *r -= got;
        }
    }

    /// The rounds for the HUD: "7 / 12", with a reserve "7 / 30 +90", with no magazine the reserve
    /// ("endless": the default UI font has no "∞").
    pub(crate) fn text(&self, w: &WeaponDef, artifacts: u32) -> String {
        let reserve = self
            .reserve
            .map_or("endless".to_string(), |r| r.to_string());
        match (w.shot, w.ammo) {
            (Shot::Melee, _) => String::new(),
            (_, Ammo::Artifacts) => format!("artifacts {artifacts}"),
            _ if w.count(F::Magazine) == 0 => reserve,
            _ if self.reserve.is_none() => format!("{} / {}", self.mag, w.count(F::Magazine)),
            _ => format!("{} / {}  +{reserve}", self.mag, w.count(F::Magazine)),
        }
    }
}

/// A projectile in flight: where, how fast, the bounces it has left, whether it lies still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flight {
    pub(crate) pos: Vec3,
    pub(crate) vel: Vec3,
    pub(crate) bounces: u32,
    pub(crate) resting: bool,
}

/// One step of a flight: falls by `g` (m/s² down), moves along its speed with a ray `cast(from, dir, len)`
/// against the world (so nothing tunnels between frames). Without `bouncy` the first contact ends it; a
/// grenade bounces with loss while it has bounces (a slow contact is no bounce: on a floor it comes to rest)
/// and ends on a fast contact after its last bounce. Returns where and on what face it ended.
pub(crate) fn fly(
    f: &mut Flight,
    dt: f32,
    g: f32,
    bouncy: bool,
    cast: impl Fn(Vec3, Vec3, f32) -> Option<(f32, Vec3)>,
) -> Option<(Vec3, Vec3)> {
    if f.resting {
        // Still lies on something; falls again when that is gone.
        if cast(f.pos, Vec3::NEG_Y, 0.15).is_some() {
            return None;
        }
        f.resting = false;
    }
    f.vel.y -= g * dt;
    let step = f.vel * dt;
    let len = step.length();
    if len < 1e-6 {
        return None;
    }
    let dir = step / len;
    let Some((t, n)) = cast(f.pos, dir, len) else {
        f.pos += step;
        return None;
    };
    let hit = f.pos + dir * t;
    if !bouncy {
        f.pos = hit;
        return Some((hit, n));
    }
    let speed = f.vel.length();
    if speed > SETTLE && f.bounces == 0 {
        f.pos = hit;
        return Some((hit, n));
    }
    let along = f.vel.dot(n);
    let normal = n * along;
    f.vel = (f.vel - normal) * FRICTION - normal * RESTITUTION;
    f.pos = hit + n * 0.05;
    if speed > SETTLE {
        f.bounces -= 1;
    } else if n.y > 0.5 {
        f.vel = Vec3::ZERO;
        f.resting = true;
    }
    None
}

/// A homing projectile's new velocity: turned toward `to` (a direction) by at most `homing` × `TURN` rad/s,
/// its speed kept.
pub(crate) fn steer(vel: Vec3, to: Vec3, homing: f32, dt: f32) -> Vec3 {
    let speed = vel.length();
    let (Some(dir), Some(want)) = (vel.try_normalize(), to.try_normalize()) else {
        return vel;
    };
    let angle = dir.angle_between(want);
    let most = homing.clamp(0.0, 1.0) * TURN * dt;
    if angle <= most {
        return want * speed;
    }
    let axis = dir.cross(want).try_normalize().unwrap_or(Vec3::Y);
    Quat::from_axis_angle(axis, most) * dir * speed
}

/// What a bullet strikes: the bodies hit along its ray (distance, which), nearest first, before the wall at
/// `wall`, at most `1 + pierce` of them.
pub(crate) fn struck<T>(mut hits: Vec<(f32, T)>, wall: f32, pierce: u32) -> Vec<(f32, T)> {
    hits.retain(|h| h.0 < wall);
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits.truncate(1 + pierce as usize);
    hits
}

/// The blast where a shot ends: its radius (before the blast size setting) and power, or None. The
/// weapon's own blast, or the bullet blast setting for bullets and pellets, or the artifact blast setting
/// for a weapon that shoots artifacts: the larger radius counts.
pub(crate) fn blast_of(w: &WeaponDef, bullet: f32, artifact: f32) -> Option<(f32, f32)> {
    let own = w.get(F::Blast);
    let (knob, power) = if w.ammo == Ammo::Artifacts {
        (artifact, ARTIFACT_POWER)
    } else if w.shot.hitscan() {
        (bullet, BULLET_POWER)
    } else {
        (0.0, 0.0)
    };
    if own <= 0.0 && knob <= 0.0 {
        return None;
    }
    Some(if own >= knob {
        (own, w.get(F::BlastDamage) / BLAST_HP)
    } else {
        (knob, power)
    })
}

/// Hit points one hit (one pellet) takes, times the damage setting: all of them when it kills at once.
pub(crate) fn hit_damage(w: &WeaponDef, setting: f32) -> f32 {
    if w.on(F::Kills) {
        f32::INFINITY
    } else {
        w.get(F::Damage) * setting
    }
}

/// A creature's own size after a shrink or grow hit, kept where its whole size stays in `lo..hi` (`whole` is
/// the size of the rest: kind × setting).
pub(crate) fn resized(own: f32, factor: f32, whole: f32, lo: f32, hi: f32) -> f32 {
    let whole = whole.max(1e-3);
    (own * factor).clamp(lo / whole, hi / whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{self, Parts};
    use crate::level::TreeLook;
    use crate::tuning::Tuning;

    /// The generator never makes the designed pistol or artifact gun, makes every rarity and many presets,
    /// a rarer weapon hits harder than its preset, the traits are as many as the rarity gives, the name is
    /// a rarity word and the preset's, and a name in use is avoided.
    #[test]
    fn random_weapons_vary() {
        let mut rng = crate::level::Rng(5);
        let mut rarities = std::collections::HashSet::new();
        let mut bases = std::collections::HashSet::new();
        for _ in 0..600 {
            let f = random_weapon(&mut rng, &[]);
            let w = &f.weapon;
            assert!(w.base >= 2, "{}", w.name);
            rarities.insert(f.rarity);
            bases.insert(w.base);
            let most = match f.rarity {
                Rarity::Common => 1,
                Rarity::Rare => 1,
                Rarity::Epic => 2,
                Rarity::Legendary => 3,
            };
            assert!(f.traits.len() <= most, "{:?} {:?}", f.rarity, f.traits);
            assert!(
                f.rarity
                    .words()
                    .iter()
                    .any(|r| w.name == format!("{r} {}", preset_name(w.base))),
                "{}",
                w.name
            );
            let design = design(w.base, F::Damage);
            if f.rarity == Rarity::Legendary && design > 0.0 {
                assert!(w.get(F::Damage) >= design * 1.59, "{}", w.name);
            }
            for fld in WField::ALL {
                let d = fld.def();
                assert!((d.lo..=d.hi).contains(&w.get(fld)), "{} {}", w.name, d.id);
            }
        }
        assert_eq!(rarities.len(), 4);
        assert!(bases.len() >= 20, "{}", bases.len());
        let mut again = crate::level::Rng(5);
        let first = random_weapon(&mut again, &[]).weapon.name;
        let mut again = crate::level::Rng(5);
        let other = random_weapon(&mut again, &[first.as_str()]).weapon.name;
        assert!(other != first && other.ends_with(&first[first.find(' ').unwrap()..]));
    }

    /// A found weapon is carried and in hand; one of a carried name gets a number; with the arsenal full it
    /// takes the place of the one in hand, which comes back to be dropped. The watch's words name it.
    #[test]
    fn found_weapons_are_taken() {
        let mut a = Arsenal::default();
        let found = |name: &str| {
            let mut w = WeaponDef::preset(2);
            w.name = name.into();
            w
        };
        assert!(a.take_found(found("keen shotgun")).is_none());
        assert_eq!(a.weapons().len(), 3);
        assert_eq!(a.equipped_name(), "keen shotgun");
        assert!(a.take_found(found("keen shotgun")).is_none());
        assert_eq!(a.equipped_name(), "keen shotgun 2");
        for i in 0..MOST_WEAPONS {
            a.take_found(found(&format!("old shotgun {i}")));
        }
        assert_eq!(a.weapons().len(), MOST_WEAPONS);
        let now = a.equipped_name().to_string();
        let back = a.take_found(found("mythic shotgun")).unwrap();
        assert_eq!(back.name, now);
        assert_eq!(a.weapons().len(), MOST_WEAPONS);
        assert_eq!(a.equipped_name(), "mythic shotgun");
        let f = Found {
            weapon: found("keen shotgun"),
            rarity: Rarity::Rare,
            traits: vec!["explosive", "fires fast"],
        };
        assert_eq!(
            f.told("keen shotgun 2", Some("pistol")),
            "You found a rare keen shotgun 2: explosive, fires fast. Key 5. You dropped the pistol."
        );
    }

    /// Every preset is named by its name and its words, and the presets are distinct, with every designed
    /// number inside its range.
    #[test]
    fn presets_are_named_valid_and_distinct() {
        assert!(PRESETS.len() >= 16);
        for (i, p) in PRESETS.iter().enumerate() {
            assert_eq!(from_word(p.name), Some(i), "{}", p.name);
            for w in p.words {
                assert_eq!(from_word(w), Some(i), "{w}");
            }
            assert_eq!(
                from_word(&format!("the {}s", p.name)),
                Some(i),
                "{}",
                p.name
            );
            let w = WeaponDef::preset(i);
            for f in WField::ALL {
                let (v, d) = (w.get(f), f.def());
                assert!((d.lo..=d.hi).contains(&v), "{} {}: {v}", p.name, d.id);
            }
            for (j, q) in PRESETS.iter().enumerate().skip(i + 1) {
                assert_ne!(w, WeaponDef::preset(j), "{} = {}", p.name, q.name);
            }
        }
        // No word names two presets.
        let mut all: Vec<&str> = PRESETS
            .iter()
            .flat_map(|p| {
                std::iter::once(p.name).chain(p.words.iter().copied().filter(|w| *w != p.name))
            })
            .collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        assert_eq!(from_word("bazooka"), from_word("rocket launcher"));
        assert_eq!(from_word("unicorn"), None);
    }

    /// The designed arsenal is the old pistol and artifact gun: the pistol's damage, fire gap, reload,
    /// magazine, spread and range are the old parameters and constants.
    #[test]
    fn designed_arsenal_is_the_old_one() {
        let a = Arsenal::default();
        assert_eq!(a.weapons().len(), 2);
        let p = a.equipped();
        assert_eq!(p.name, "pistol");
        assert_eq!(p.get(F::Damage), crate::weapon::PISTOL_DAMAGE());
        assert!((p.gap() - crate::weapon::FIRE_GAP()).abs() < 1e-6);
        assert_eq!(p.get(F::Reload), crate::weapon::RELOAD_TIME());
        assert_eq!(p.count(F::Magazine), 12);
        assert_eq!(p.get(F::Spread), 1.0);
        assert_eq!(p.get(F::Range), crate::weapon::RANGE());
        assert_eq!(p.reserve(), None);
        assert_eq!(
            (p.shot, p.effect, p.ammo),
            (Shot::Bullet, Effect::None, Ammo::Rounds)
        );
        assert!(!p.on(F::Automatic) && p.count(F::Burst) == 1 && p.count(F::Pellets) == 1);
        assert_eq!(p.count(F::Slot), 1);
        let g = &a.weapons()[1];
        assert_eq!(g.name, "artifact gun");
        assert_eq!(g.count(F::Slot), 2);
        assert_eq!(g.ammo, Ammo::Artifacts);
        assert!(g.on(F::Kills));
        assert_eq!(hit_damage(g, 1.0), f32::INFINITY);
        assert!((g.gap() - crate::weapon::FIRE_GAP()).abs() < 1e-6);
        assert_eq!(g.get(F::Range), crate::weapon::RANGE());
        // Blasts: a pistol bullet only with the bullet blast setting, the artifact gun with its own.
        assert_eq!(blast_of(p, 0.0, 2.5), None);
        assert_eq!(blast_of(p, 1.0, 2.5), Some((1.0, BULLET_POWER)));
        assert_eq!(blast_of(g, 0.0, 2.5), Some((2.5, ARTIFACT_POWER)));
        // Keys: 1 the pistol, 2 the artifact gun; 3 and 4 are the bombs' and the light sticks' (`weapon`);
        // the other presets are on 5 to 0 (slot 10), which the key 0 names.
        assert_eq!(a.on_slot(1), Some("pistol"));
        assert_eq!(a.on_slot(2), Some("artifact gun"));
        assert_eq!(a.on_slot(3), None);
        for i in 2..preset_count() {
            let slot = WeaponDef::preset(i).count(F::Slot);
            assert!((5..=10).contains(&slot), "{} on {slot}", preset_name(i));
        }
        assert_eq!(
            (key_of(10), key_of(5), slot_of_key(0.0), slot_of_key(7.0)),
            (0, 5, 10.0, 7.0)
        );
        assert!(a.rival_weapon().is_none());
    }

    /// A game's parts over a tuning, for the section tests.
    fn with<R>(t: &mut Tuning, f: impl FnOnce(&mut Parts) -> R) -> R {
        let mut look = TreeLook::default();
        let mut parts = Parts {
            tuning: t,
            look: &mut look,
        };
        f(&mut parts)
    }

    /// Three weapons with every field set go into the document and come back the same, saved and in full.
    #[test]
    fn weapons_round_trip() {
        let mut t = Tuning::default();
        let mut list = Vec::new();
        for (k, base) in [PISTOL, 8, 13].into_iter().enumerate() {
            let mut w = WeaponDef::named(&format!("gun {k}"), base);
            for (i, f) in WField::ALL.into_iter().enumerate() {
                let d = f.def();
                let v = d.lo + (d.hi - d.lo) * ((i * 7 + k * 3) % 10) as f32 / 10.0;
                w.set(f, v);
            }
            w.shot = Shot::ALL[k + 2];
            w.effect = Effect::ALL[k + 3];
            w.ammo = if k == 1 {
                Ammo::Artifacts
            } else {
                Ammo::Rounds
            };
            w.color = Color::srgb_u8(200, 10, 30 * k as u8);
            w.glow = Color::srgb_u8(10, 200, 40);
            list.push(w);
        }
        t.arsenal.set_weapons(list);
        t.arsenal.equip("gun 1");
        t.arsenal.rival = Some("sniper".into());
        for full in [false, true] {
            let doc = with(&mut t, |p| game::document(p, full));
            let mut back = Tuning::default();
            let report = with(&mut back, |p| game::apply(&doc, p));
            assert!(report.skipped.is_empty(), "{:?}", report.skipped);
            assert_eq!(back.arsenal, t.arsenal, "full {full}: {doc}");
        }
        // The design saves nothing.
        let mut d = Tuning::default();
        let doc = with(&mut d, |p| game::document(p, false));
        for key in ["weapons", "equipped", "rival_weapon"] {
            assert!(doc.get(key).is_none(), "{doc}");
        }
    }

    /// Weapons patched by name: a change, a new one from a preset or its own name, remove, reset, rename,
    /// replace, the last weapon, the cap; reports in words.
    #[test]
    fn weapons_patch_by_name() {
        let mut t = Tuning::default();
        let patch = |t: &mut Tuning, v: Value| with(t, |p| game::apply(&v, p));
        let r = patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "pistol", "automatic": true, "magazine": 50}]}),
        );
        let p = t.arsenal.find("pistol").unwrap();
        assert!(p.on(F::Automatic) && p.count(F::Magazine) == 50);
        assert_eq!(
            r.changed,
            ["the pistol is automatic and holds 50 rounds"],
            "{:?}",
            r.changed
        );
        // New ones: by preset name, by base, by an unknown name (a pistol).
        let r = patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "bazooka"}, {"name": "shredder", "base": "minigun", "color": "red"}, {"name": "zapper"}], "equipped": "shredder"}),
        );
        assert_eq!(t.arsenal.find("bazooka").unwrap().base, 8);
        assert_eq!(t.arsenal.find("shredder").unwrap().base, 5);
        assert_eq!(t.arsenal.find("zapper").unwrap().base, PISTOL);
        assert_eq!(t.arsenal.equipped_name(), "shredder");
        assert!(
            r.changed
                .contains(&"new weapon: shredder, on key 7".to_string()),
            "{:?}",
            r.changed
        );
        assert!(r.changed.contains(&"you hold the shredder".to_string()));
        // Rename follows the hand; remove; reset.
        patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "shredder", "rename": "Big Bertha"}]}),
        );
        assert_eq!(t.arsenal.equipped_name(), "big bertha");
        let r = patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "zapper", "remove": true}]}),
        );
        assert!(t.arsenal.find("zapper").is_none());
        assert!(r.changed.contains(&"the zapper is gone".to_string()));
        let r = patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "pistol", "reset": true}]}),
        );
        assert!(t.arsenal.find("pistol").unwrap().designed());
        assert!(
            r.changed
                .contains(&"the pistol is as designed again".to_string())
        );
        // An unknown field, a bad kind and a missing weapon are skipped and named.
        let r = patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "pistol", "wobble": 3, "kind": "banana"}, {"name": "ghost gun", "remove": true}]}),
        );
        assert_eq!(r.skipped.len(), 3, "{:?}", r.skipped);
        // Replace: exactly these.
        patch(
            &mut t,
            serde_json::json!({"weapons": {"replace": true, "weapons": [{"name": "laser"}, {"name": "sword"}]}}),
        );
        let names: Vec<&str> = t
            .arsenal
            .weapons()
            .iter()
            .map(|w| w.name.as_str())
            .collect();
        assert_eq!(names, ["laser", "sword"]);
        assert_eq!(t.arsenal.equipped_name(), "laser");
        // Removing the last weapons brings the designed pistol back.
        patch(
            &mut t,
            serde_json::json!({"weapons": [{"name": "laser", "remove": true}, {"name": "sword", "remove": true}]}),
        );
        assert_eq!(t.arsenal.weapons(), [WeaponDef::preset(PISTOL)]);
        // The cap.
        let many: Vec<Value> = (0..20)
            .map(|i| serde_json::json!({"name": format!("gun {i}")}))
            .collect();
        let r = patch(&mut t, serde_json::json!({ "weapons": many }));
        assert_eq!(t.arsenal.weapons().len(), MOST_WEAPONS);
        assert!(
            r.skipped.iter().any(|s| s.contains("no room")),
            "{:?}",
            r.skipped
        );
        // Reset of the whole game: the pistol and the artifact gun again.
        with(&mut t, game::reset);
        assert_eq!(t.arsenal, Arsenal::default());
    }

    /// The other players' weapon: a preset, a carried weapon, their pistol again.
    #[test]
    fn rival_weapon_by_name() {
        let mut t = Tuning::default();
        let r = with(&mut t, |p| {
            game::apply(&serde_json::json!({"rival_weapon": "shotgun"}), p)
        });
        assert_eq!(t.arsenal.rival_weapon().unwrap().base, 2);
        assert_eq!(r.changed, ["the other players carry a shotgun"]);
        with(&mut t, |p| {
            game::apply(&serde_json::json!({"rival_weapon": "pistol"}), p)
        });
        assert!(t.arsenal.rival_weapon().is_none());
        let r = with(&mut t, |p| {
            game::apply(&serde_json::json!({"rival_weapon": "spoon"}), p)
        });
        assert_eq!(r.skipped.len(), 1);
    }

    /// Fire timing: a pull fires once and a pull too soon is lost; automatic fire holds its rate at 60 fps;
    /// a burst fires its shots one gap apart.
    #[test]
    fn fire_timing() {
        let dt = 1.0 / 60.0;
        let mut t = Trigger::default();
        assert_eq!(t.step(0.12, false, 1, true, true, dt), 1);
        // Held, not automatic: no more.
        let held: u32 = (0..60)
            .map(|_| t.step(0.12, false, 1, false, true, dt))
            .sum();
        assert_eq!(held, 0);
        // A pull 0.05 s after a shot is lost.
        let mut t = Trigger::default();
        t.step(0.12, false, 1, true, true, dt);
        for _ in 0..3 {
            t.step(0.12, false, 1, false, false, dt);
        }
        assert_eq!(t.step(0.12, false, 1, true, true, dt), 0);
        // Automatic at 25 per second for one second.
        let mut t = Trigger::default();
        let mut n = t.step(0.04, true, 1, true, true, dt);
        for _ in 1..60 {
            n += t.step(0.04, true, 1, false, true, dt);
        }
        assert!((24..=26).contains(&n), "{n}");
        // A burst of 3 from one pull: 3 shots over two gaps, then nothing.
        let mut t = Trigger::default();
        let mut times = Vec::new();
        for i in 0..60 {
            for _ in 0..t.step(0.1, false, 3, i == 0, i == 0, dt) {
                times.push(i);
            }
        }
        assert_eq!(times.len(), 3);
        assert!((5..=7).contains(&(times[1] - times[0])), "{times:?}");
        // A slow frame of a minigun lets several leave at once, never more than the cap.
        let mut t = Trigger::default();
        t.step(0.04, true, 1, true, true, dt);
        assert!(t.step(0.04, true, 1, false, true, 0.5) <= MOST_PER_FRAME);
        // A rocket's long gap does not hold back the weapon drawn next.
        let mut t = Trigger::default();
        t.step(2.0, false, 1, true, true, dt);
        t.draw();
        assert_eq!(t.step(0.8, false, 1, true, true, dt), 1);
    }

    /// Rounds: a magazine empties and reloads from the reserve; no magazine fires from the reserve; endless
    /// reserves; artifacts; infinite ammo.
    #[test]
    fn rounds_are_used_and_reloaded() {
        let mut w = WeaponDef::preset(2);
        let mut r = Rounds::full(&w);
        assert_eq!((r.mag, r.reserve), (6, Some(36)));
        for _ in 0..6 {
            assert!(r.ready(&w, 0));
            r.take(&w, false);
        }
        assert!(!r.ready(&w, 0) && r.can_reload(&w));
        r.reload(&w);
        assert_eq!((r.mag, r.reserve), (6, Some(30)));
        r.take(&w, true);
        assert_eq!(r.mag, 6);
        w.set(F::Magazine, 0.0);
        w.set(F::Reserve, 1.0);
        let mut r = Rounds::full(&w);
        assert!(r.ready(&w, 0));
        r.take(&w, false);
        assert!(!r.ready(&w, 0));
        let pistol = WeaponDef::preset(PISTOL);
        let mut r = Rounds::full(&pistol);
        r.mag = 0;
        r.reload(&pistol);
        assert_eq!((r.mag, r.reserve), (12, None));
        assert_eq!(r.text(&pistol, 0), "12 / 12");
        let gun = WeaponDef::preset(ARTIFACT_GUN);
        assert!(!Rounds::full(&gun).ready(&gun, 0) && Rounds::full(&gun).ready(&gun, 1));
        let sword = WeaponDef::preset(from_word("sword").unwrap());
        assert!(Rounds::full(&sword).ready(&sword, 0));
        let laser = WeaponDef::preset(from_word("laser").unwrap());
        assert_eq!(Rounds::full(&laser).text(&laser, 0), "endless");
    }

    /// A wall in the x = 5 plane, faces toward -x, and the ground at y = 0.
    fn world(from: Vec3, dir: Vec3, len: f32) -> Option<(f32, Vec3)> {
        let mut best: Option<(f32, Vec3)> = None;
        if dir.x > 0.0 && from.x < 5.0 {
            let t = (5.0 - from.x) / dir.x;
            if t <= len {
                best = Some((t, Vec3::NEG_X));
            }
        }
        if dir.y < 0.0 && from.y > 0.0 {
            let t = from.y / -dir.y;
            if t <= len && best.is_none_or(|b| t < b.0) {
                best = Some((t, Vec3::Y));
            }
        }
        best
    }

    /// A fast rocket hits a wall it would cross between two frames.
    #[test]
    fn rocket_hits_the_wall_it_would_cross() {
        let mut f = Flight {
            pos: Vec3::new(0.0, 1.0, 0.0),
            vel: Vec3::new(300.0, 0.0, 0.0),
            bounces: 0,
            resting: false,
        };
        let hit = fly(&mut f, 1.0 / 30.0, 0.0, false, world);
        let (at, n) = hit.expect("hits the wall");
        assert!((at.x - 5.0).abs() < 1e-3 && n == Vec3::NEG_X, "{at}");
    }

    /// A grenade thrown in an arc bounces off the ground with loss and comes to rest without blasting.
    #[test]
    fn grenade_bounces_and_rests() {
        let mut f = Flight {
            pos: Vec3::new(-20.0, 1.5, 0.0),
            vel: Vec3::new(1.0, 8.0, 0.0),
            bounces: 3,
            resting: false,
        };
        let mut highest_after_bounce = 0.0f32;
        let mut bounced = false;
        for _ in 0..600 {
            let was = f.vel.y;
            assert!(fly(&mut f, 1.0 / 60.0, 9.8, true, world).is_none());
            if was < 0.0 && f.vel.y > 0.0 {
                bounced = true;
            }
            if bounced {
                highest_after_bounce = highest_after_bounce.max(f.pos.y);
            }
            assert!(f.pos.y > -0.01);
        }
        assert!(
            bounced && highest_after_bounce < 4.0,
            "{highest_after_bounce}"
        );
        assert!(f.resting, "{f:?}");
        // With no bounces left a fast contact blasts it.
        let mut f = Flight {
            pos: Vec3::new(0.0, 1.0, 0.0),
            vel: Vec3::new(0.0, -10.0, 0.0),
            bounces: 0,
            resting: false,
        };
        let mut hit = None;
        for _ in 0..30 {
            hit = hit.or(fly(&mut f, 1.0 / 60.0, 9.8, true, world));
        }
        assert!(hit.is_some());
    }

    /// Homing turns toward the target by at most its limit per step, and keeps the speed.
    #[test]
    fn homing_turns_within_its_limit() {
        let v = Vec3::new(0.0, 0.0, -30.0);
        let to = Vec3::X;
        let dt = 0.1;
        let turned = steer(v, to, 0.5, dt);
        let angle = v.angle_between(turned);
        assert!((angle - 0.5 * TURN * dt).abs() < 1e-3, "{angle}");
        assert!((turned.length() - 30.0).abs() < 1e-3);
        assert_eq!(steer(v, to, 0.0, dt), v);
        // Close to the target it turns onto it exactly.
        let near = Vec3::new(0.01, 0.0, -1.0);
        assert!(
            steer(v, near, 1.0, dt)
                .normalize()
                .abs_diff_eq(near.normalize(), 1e-4)
        );
    }

    /// Pellets, pierce, effects and sizes as pure functions: a bullet strikes the nearest bodies before the
    /// wall, as many as it pierces; damage is per pellet times the setting; shrink and grow stay in range.
    #[test]
    fn damage_paths() {
        let hits = vec![(9.0, 'c'), (3.0, 'a'), (5.0, 'b'), (12.0, 'd')];
        let one: Vec<char> = struck(hits.clone(), 10.0, 0)
            .into_iter()
            .map(|h| h.1)
            .collect();
        assert_eq!(one, ['a']);
        let two: Vec<char> = struck(hits.clone(), 10.0, 1)
            .into_iter()
            .map(|h| h.1)
            .collect();
        assert_eq!(two, ['a', 'b']);
        let all: Vec<char> = struck(hits, 10.0, 9).into_iter().map(|h| h.1).collect();
        assert_eq!(all, ['a', 'b', 'c']);
        let shotgun = WeaponDef::preset(2);
        assert_eq!(hit_damage(&shotgun, 2.0), 24.0);
        assert_eq!(shotgun.count(F::Pellets), 9);
        assert_eq!(resized(1.0, SHRINK, 1.0, 0.03, 40.0), 0.6);
        assert_eq!(resized(0.04, SHRINK, 1.0, 0.03, 40.0), 0.03);
        assert_eq!(resized(30.0, GROW, 1.0, 0.03, 40.0), 40.0);
        assert_eq!(resized(1.0, GROW, 2.0, 0.03, 40.0), 1.5);
        // A rocket's own blast; its power from the blast damage.
        let rocket = WeaponDef::preset(8);
        assert_eq!(blast_of(&rocket, 2.0, 2.5), Some((4.0, 150.0 / BLAST_HP)));
        // Effects by word.
        assert_eq!(Effect::from_word("friendly"), Some(Effect::Befriend));
        assert_eq!(Shot::from_word("rockets"), Some(Shot::Rocket));
        assert_eq!(
            WeaponDef::preset(from_word("friend ray").unwrap()).effect,
            Effect::Befriend
        );
    }

    /// A wish about weapons carries the weapons' schema, another wish nothing of it.
    #[test]
    fn schema_only_for_weapon_wishes() {
        let mut t = Tuning::default();
        let s = with(&mut t, |p| Weapons.schema(p, "make the pistol automatic"));
        assert!(s.contains("Weapons now") && s.contains("homing"));
        assert!(about("give me a rocket launcher"));
        assert!(about("two shotguns please"));
        assert!(!about("giant purple spiders"));
        assert!(with(&mut t, |p| Weapons.schema(p, "red buildings")).is_empty());
    }
}
