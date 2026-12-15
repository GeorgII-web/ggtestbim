//! The weapons by rule (`weapon_wish`, read in `read_line` before the destruction's rules; a line that makes a
//! weapon by name, `created`, before anything else in `read`): what a line asks of the arsenal, ending in one
//! `Command::Patch` of `weapons`, `equipped` or `rival_weapon`, the same the AI agent writes.
//! A part of a line is the weapons' only when its subject is a weapon (`aims`): a carried one by its name, a
//! preset by a word of it ("bazooka", "shotguns"), the one in hand ("my gun", "this gun", "the gun", "my
//! weapon", "it" after a part about a weapon), a new one ("a gun that makes creatures friendly"), all of them
//! ("my weapons", "every weapon"), or the carried weapons that shoot rockets or grenades ("faster rockets",
//! "bouncing grenades"); a part with no subject is the weapon in hand only when it is nothing but a wish only
//! a weapon has ("no recoil", "burst of three", "fire twice as fast"). Creatures, players or strangers named
//! before the weapon make the part theirs ("give the dogs a sword" is not read here); the other players with a
//! weapon choose theirs ("give the other players shotguns", "players use pistols again").
//! What a part does (`Act`): get ("give me a rocket launcher", "I want a shotgun", "add a sniper rifle", "give
//! me a laser on key 5", "give me every weapon"), drop ("remove the shotgun", "drop the rifle", "take my
//! weapons away", "no weapons": the pistol stays), keep only one ("only the sword"), draw ("switch to the
//! rocket launcher", "use the shotgun", "equip the laser", "take the pistol", "next weapon"), rename ("rename
//! the pistol to old faithful"), reset ("reset the pistol", "make the shotgun normal again", "normal weapons"),
//! and change (`mods`): damage, fire rate, automatic, burst, magazine, reload, endless ammo, pellets, spread,
//! range, recoil, projectile speed, bounces, homing, blast, kills at once, pierce, barrels, length, scope,
//! volume, tracers, flash, colours, the kind it shoots and the effect of a hit. A weapon that is not carried
//! is answered ("You carry no shotgun. Say \"give me a shotgun\"."), unless the part gives it.
//! What the rules do not read stays in the reading's `rest`; with a negation or an unread first word nothing
//! of the part is done.

use serde_json::{Map, Value, json};

use super::{
    ARTICLES, COLORS, Command, FILL, LEAD, NEGATIONS, OPENERS, RIVAL, Reading, SHADES, STRANGER,
    carry_on, color_text, content, cuts, look_color, mentions, one_number, read_rules, says_how,
    segments, strong, words,
};
use crate::arsenal::{self, Arsenal, EXPLOSIVE, Effect, Shot, WField};
use crate::game::Parts;
use crate::level::TreeLook;
use crate::tuning::{Knob, Tuning};

/// Words for the weapon in hand ("my gun"), or a new one after "a" ("a gun that ...").
const GENERIC: [&str; 3] = ["gun", "weapon", "firearm"];
/// Words for every weapon carried.
const ALL_WORDS: [&str; 5] = ["guns", "weapons", "arsenal", "firearms", "armory"];
/// Verbs of getting a weapon.
const GET_VERBS: [&str; 15] = [
    "give", "get", "add", "want", "need", "bring", "grant", "arm", "hand", "have", "wanna", "like",
    "buy", "fetch", "gimme",
];
/// Words for others a weapon may be given to ("give the enemies rocket launchers"): no wish of the player's
/// own arsenal.
const OTHERS: [&str; 12] = [
    "enemies",
    "enemy",
    "friends",
    "allies",
    "them",
    "everyone",
    "everybody",
    "others",
    "foes",
    "him",
    "her",
    "they",
];
/// Verbs of drawing a carried weapon.
const DRAW_VERBS: [&str; 13] = [
    "switch", "use", "take", "hold", "draw", "wield", "pull", "select", "ready", "grab", "pick",
    "choose", "equip",
];
/// Verbs of dropping a weapon.
const DROP_VERBS: [&str; 12] = [
    "remove", "drop", "lose", "discard", "ditch", "delete", "rid", "throw", "dump", "unequip",
    "toss", "strip",
];
/// Words a dropped weapon may stand with that name no part of it ("get rid of my shotgun").
const DROP_GLUE: [&str; 8] = ["the", "my", "your", "this", "that", "of", "me", "away"];
/// Verbs of changing a weapon that are no words of `FILL`.
const CHANGE_VERBS: [&str; 15] = [
    "put", "upgrade", "boost", "increase", "decrease", "raise", "lower", "reduce", "fit", "mount",
    "attach", "equip", "modify", "tune", "let",
];
/// Words for "as designed".
const NORMAL_WORDS: [&str; 7] = [
    "normal", "default", "designed", "original", "usual", "standard", "reset",
];
/// Little words a weapon wish may have besides what it asks for.
const LITTLE: [&str; 28] = [
    "that", "which", "it", "its", "s", "by", "from", "per", "fire", "fires", "shoot", "shoots",
    "firing", "shooting", "again", "back", "down", "out", "up", "off", "away", "instead", "holds",
    "hold", "has", "have", "carries", "takes",
];
/// Words for what a shot hits ("makes creatures friendly", "pushes things away", "follows the creatures").
const TARGETS: [&str; 16] = [
    "creatures",
    "creature",
    "them",
    "things",
    "thing",
    "everything",
    "everyone",
    "enemies",
    "monsters",
    "animals",
    "targets",
    "bodies",
    "it",
    "anything",
    "what",
    "hits",
];
/// Words for what a weapon fires.
const SHOT_NOUNS: [&str; 9] = [
    "bullets", "rounds", "shots", "shells", "ammo", "pellets", "bullet", "round", "shot",
];
/// Words that make more of a number, and less.
const UP: [&str; 14] = [
    "more", "higher", "bigger", "larger", "longer", "faster", "greater", "extra", "increase",
    "raise", "boost", "stronger", "quicker", "better",
];
const DOWN: [&str; 11] = [
    "less", "lower", "smaller", "shorter", "slower", "decrease", "reduce", "fewer", "weaker",
    "worse", "smaller",
];
/// How far "more" and "less" move a number.
const STEP: f32 = 1.5;

/// The numbers a part may name by a noun, with the nouns (longest first within a field).
const NOUNS: [(WField, &[&str]); 22] = [
    (
        WField::BlastDamage,
        &["blast damage", "explosion damage", "blast power"],
    ),
    (
        WField::Rate,
        &[
            "fire rate",
            "rate of fire",
            "firing rate",
            "fire speed",
            "rate",
        ],
    ),
    (WField::Damage, &["damage", "power"]),
    (WField::Magazine, &["magazine", "clip", "mag", "rounds"]),
    (
        WField::Reload,
        &["reload time", "reloading", "reloads", "reload"],
    ),
    (WField::Reserve, &["spare rounds", "spare ammo", "reserve"]),
    (WField::Pellets, &["pellets", "pellet"]),
    (WField::Spread, &["spread", "scatter"]),
    (WField::Range, &["range", "reach"]),
    (WField::Recoil, &["recoil", "kick"]),
    (WField::Knockback, &["knockback", "knock back"]),
    (
        WField::Speed,
        &[
            "projectile speed",
            "bullet speed",
            "rocket speed",
            "grenade speed",
            "velocity",
        ],
    ),
    (WField::Bounces, &["bounces"]),
    (WField::Fuse, &["fuse", "timer"]),
    (
        WField::Blast,
        &["blast radius", "explosions", "explosion", "blasts", "blast"],
    ),
    (WField::Pierce, &["pierce", "piercing", "penetration"]),
    (WField::Barrels, &["barrels"]),
    (WField::Length, &["barrel length", "barrel"]),
    (WField::Scope, &["scope", "zoom"]),
    (WField::Volume, &["volume", "sound"]),
    (WField::Flash, &["muzzle flash", "flash"]),
    (WField::Burst, &["bursts", "burst"]),
];

/// What a part of a line names as its weapon.
#[derive(Clone, Debug, PartialEq)]
enum Aim {
    /// A weapon the player carries, by its name.
    Carried(String),
    /// A preset the player does not carry.
    Preset(usize),
    /// "a gun": a new one, made by what the part says it does.
    New,
    /// Every weapon carried.
    All,
    /// The carried weapons that shoot these.
    Shots(Shot),
}

/// How a number of a weapon changes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Val {
    /// To this value.
    Set(f32),
    /// Times this factor (from 0 up: a fitting value of its own, `from_zero`).
    Mul(f32),
    /// To at least this value.
    AtLeast(f32),
}

/// What a part asks of a weapon.
#[derive(Clone, Debug, PartialEq)]
enum Mod {
    Num(WField, Val),
    Kind(Shot),
    Effect(Effect),
    Color(String),
    Glow(String),
    /// Its shots explode (`arsenal::EXPLOSIVE` when it has no blast).
    Explode,
}

/// What a part does with its weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Get,
    Draw,
    Drop,
    Only,
    Reset,
    Rename,
    Change,
    /// The next carried weapon (true) or the one before.
    Next(bool),
}

/// How many words of a preset's name stand at `i` (up to three; "artifact" alone is the artifacts, not the
/// gun), or one for a word for the weapon in hand or for all of them; 0 for none. For the subjects of the
/// parts of a line (`subject_of`), which know no carried names.
pub(super) fn weapon_len(w: &[String], i: usize) -> usize {
    if ARTICLES.contains(&w[i].as_str()) {
        return 0;
    }
    let n = preset_len(w, i);
    if n > 0 {
        return n;
    }
    usize::from(GENERIC.contains(&w[i].as_str()) || ALL_WORDS.contains(&w[i].as_str()))
}

/// How many words of a preset's name stand at `i`, the longest first; 0 for none.
fn preset_len(w: &[String], i: usize) -> usize {
    (1..=3.min(w.len() - i))
        .rev()
        .find(|&n| {
            let phrase = w[i..i + n].join(" ");
            let alone = ["artifact", "artifacts", "anomaly", "anomalies", "a", "the"];
            !(n == 1 && alone.contains(&phrase.as_str())) && arsenal::from_word(&phrase).is_some()
        })
        .unwrap_or(0)
}

/// Whether the words at `i` are a name (its last word may be in the plural).
fn name_at(w: &[String], i: usize, name: &[&str]) -> bool {
    i + name.len() <= w.len()
        && name.iter().enumerate().all(|(k, n)| {
            let x = w[i + k].as_str();
            x == *n || (k + 1 == name.len() && x.strip_suffix('s') == Some(n))
        })
}

/// The weapons a part names, each with the place and number of its words, marked as read.
fn aims(w: &[String], used: &mut [bool], a: &Arsenal) -> Vec<(usize, usize, Aim)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if used[i] || ARTICLES.contains(&w[i].as_str()) {
            i += 1;
            continue;
        }
        let carried = a
            .weapons()
            .iter()
            .filter_map(|wd| {
                let name: Vec<&str> = wd.name.split(' ').collect();
                name_at(w, i, &name).then(|| (name.len(), wd.name.clone()))
            })
            .max_by_key(|c| c.0);
        // A kind of shot after a verb of shooting is what a weapon shoots ("shoots lasers"), no weapon.
        let shooting = i.checked_sub(1).is_some_and(|j| {
            [
                "shoot", "shoots", "fire", "fires", "launch", "launches", "throw", "throws",
            ]
            .contains(&w[j].as_str())
        });
        let shot_word = shooting && Shot::from_word(&w[i]).is_some();
        let carried = carried.filter(|_| !shot_word);
        let n = if shot_word { 0 } else { preset_len(w, i) };
        let (len, aim) = match carried {
            Some((len, name)) if len >= n => (len, Aim::Carried(name)),
            _ if n > 0 => {
                let base = arsenal::from_word(&w[i..i + n].join(" ")).unwrap_or(arsenal::PISTOL);
                let name = arsenal::preset_name(base);
                match a.find(name) {
                    Some(_) => (n, Aim::Carried(name.to_string())),
                    None => (n, Aim::Preset(base)),
                }
            }
            _ => {
                let x = w[i].as_str();
                let before = i.checked_sub(1).map(|j| w[j].as_str());
                // Shots after a verb of shooting are what a weapon shoots ("shoots grenades").
                let shot = before.is_some_and(|b| {
                    [
                        "shoot", "shoots", "fire", "fires", "launch", "launches", "throw", "throws",
                    ]
                    .contains(&b)
                });
                if GENERIC.contains(&x) {
                    let new = matches!(before, Some("a" | "an" | "another" | "new" | "second"));
                    let every = matches!(before, Some("every" | "each" | "all"));
                    let aim = if every {
                        Aim::All
                    } else if new {
                        Aim::New
                    } else {
                        Aim::Carried(a.equipped_name().to_string())
                    };
                    (1, aim)
                } else if ALL_WORDS.contains(&x) {
                    (1, Aim::All)
                } else if ["rockets", "missiles"].contains(&x) && !shot {
                    (1, Aim::Shots(Shot::Rocket))
                } else if x == "grenades" && !shot {
                    (1, Aim::Shots(Shot::Grenade))
                } else {
                    i += 1;
                    continue;
                }
            }
        };
        used[i..i + len].fill(true);
        out.push((i, len, aim));
        i += len;
    }
    out
}

/// A number at `j` with the words it takes: a number, "half a" (0.5), "a second" (1).
fn num_at(w: &[String], j: usize) -> Option<(f32, usize)> {
    let x = w.get(j)?.as_str();
    if let Some(n) = one_number(x) {
        return Some((n, 1));
    }
    let next = w.get(j + 1).map(String::as_str);
    match (x, next) {
        // "half a second": the unit must follow, "half a" alone is no number.
        ("half", Some("a" | "an")) if w.get(j + 2).is_some_and(|u| UNITS.contains(&u.as_str())) => {
            Some((0.5, 2))
        }
        ("a" | "an", Some("second" | "sec")) => Some((1.0, 1)),
        _ => None,
    }
}

/// Unit words after a number, read with it.
const UNITS: [&str; 10] = [
    "m", "meters", "metres", "seconds", "second", "sec", "secs", "x", "times", "s",
];

/// A factor said before `at`: "double", "twice", "triple", "half", "halve", "N times" (and the words).
fn factor_before(w: &[String], at: usize) -> Option<(f32, Vec<usize>)> {
    let j = at.checked_sub(1)?;
    match w[j].as_str() {
        "double" | "twice" | "doubled" => Some((2.0, vec![j])),
        "triple" | "thrice" | "tripled" => Some((3.0, vec![j])),
        "half" | "halve" | "halved" => Some((0.5, vec![j])),
        "times" => {
            let n = one_number(w.get(j.checked_sub(1)?)?)?;
            Some((n, vec![j - 1, j]))
        }
        _ => None,
    }
}

/// A value of its own for a number made more from 0 ("more spread", "bigger explosions").
fn from_zero(f: WField) -> f32 {
    match f {
        WField::Blast => 3.0,
        WField::BlastDamage => EXPLOSIVE.1,
        WField::Spread | WField::Recoil | WField::Flash | WField::Volume => 1.0,
        WField::Scope => 4.0,
        WField::Homing => 1.0,
        WField::Bounces => 3.0,
        WField::Pierce => 2.0,
        WField::Knockback => 8.0,
        WField::Reload => 1.0,
        WField::Fuse => 2.0,
        _ => 1.0,
    }
}

/// Whether a direction word makes more of a field: a faster reload or fuse is a shorter one, a slower one a
/// longer one.
fn more_of(f: WField, x: &str) -> bool {
    if inverse(f) && ["faster", "quicker", "slower"].contains(&x) {
        x == "slower"
    } else {
        UP.contains(&x)
    }
}

/// Whether more of a field is a shorter time ("faster reload": less reload time).
fn inverse(f: WField) -> bool {
    matches!(f, WField::Reload | WField::Fuse)
}

/// Marks the words of a phrase at its first unread place as read; the place.
fn take(w: &[String], used: &mut [bool], phrase: &[&str]) -> Option<usize> {
    let n = phrase.len();
    let at = (0..=w.len().checked_sub(n)?)
        .find(|&i| (0..n).all(|k| !used[i + k] && w[i + k] == phrase[k]))?;
    used[at..at + n].fill(true);
    Some(at)
}

/// Whether an unread word of these stands in the part.
fn has(w: &[String], used: &[bool], list: &[&str]) -> bool {
    (0..w.len()).any(|i| !used[i] && list.contains(&w[i].as_str()))
}

/// The first unread word of these, marked as read.
fn take_any(w: &[String], used: &mut [bool], list: &[&str]) -> Option<usize> {
    let at = (0..w.len()).find(|&i| !used[i] && list.contains(&w[i].as_str()))?;
    used[at] = true;
    Some(at)
}

/// What a part asks of a weapon (`Mod`), each with whether only a weapon has it (a part with no weapon named
/// is the weapon in hand's only with such a wish); the words are marked as read. `beam`: the weapon in
/// question shoots a beam (a plain colour is its glow). `shots_at`: where a word for shots names the weapons
/// that shoot them ("faster rockets").
fn mods(w: &[String], used: &mut [bool], beam: bool, shots_at: &[usize]) -> Vec<(Mod, bool)> {
    let mut out: Vec<(Mod, bool)> = Vec::new();
    let n = w.len();
    let word = |i: usize| w.get(i).map_or("", String::as_str);
    // The key: "on key 5", "slot 3".
    for i in 0..n {
        if !used[i]
            && ["key", "slot"].contains(&word(i))
            && let Some(v) = w.get(i + 1).and_then(|x| one_number(x))
        {
            used[i] = true;
            used[i + 1] = true;
            if i > 0 && word(i - 1) == "on" {
                used[i - 1] = true;
            }
            out.push((
                Mod::Num(WField::Slot, Val::Set(crate::arsenal::slot_of_key(v))),
                true,
            ));
        }
    }
    // Killing with one hit.
    for phrase in [
        &["kill", "with", "one", "shot"][..],
        &["kills", "with", "one", "shot"],
        &["kill", "with", "one", "hit"],
        &["kills", "with", "one", "hit"],
        &["kill", "in", "one", "shot"],
        &["kill", "in", "one", "hit"],
        &["one", "shot", "kills"],
        &["one", "shot", "kill"],
        &["one", "hit", "kill"],
        &["one", "hit", "kills"],
        &["kills", "at", "once"],
        &["kill", "at", "once"],
        &["kills", "instantly"],
        &["kill", "instantly"],
        &["instant", "kill"],
        &["instant", "kills"],
    ] {
        if take(w, used, phrase).is_some() {
            out.push((Mod::Num(WField::Kills, Val::Set(1.0)), true));
        }
    }
    // Bullets that go through bodies.
    for verb in [
        "go", "goes", "pass", "passes", "shoot", "shoots", "fly", "flies",
    ] {
        if let Some(at) = take(w, used, &[verb, "through"]) {
            for j in [at + 2, at + 3] {
                if j < n && !used[j] && (TARGETS.contains(&word(j)) || word(j) == "walls") {
                    used[j] = true;
                    if j == at + 3 && ARTICLES.contains(&word(at + 2)) {
                        used[at + 2] = true;
                    }
                    break;
                }
            }
            if at > 0 && SHOT_NOUNS.contains(&word(at - 1)) {
                used[at - 1] = true;
            }
            out.push((Mod::Num(WField::Pierce, Val::AtLeast(5.0)), true));
        }
    }
    // Endless ammo.
    for i in 0..n {
        let endless = ["endless", "infinite", "unlimited", "bottomless"].contains(&word(i));
        let ammo = ["ammo", "ammunition", "rounds", "bullets", "reserve"].contains(&word(i + 1));
        if !used[i] && endless && ammo && !used[i + 1] {
            used[i] = true;
            used[i + 1] = true;
            out.push((Mod::Num(WField::Reserve, Val::Set(-1.0)), false));
        }
    }
    // Explosive shots.
    for i in 0..n {
        if used[i] {
            continue;
        }
        let x = word(i);
        if ["explosive", "exploding"].contains(&x) {
            used[i] = true;
            if SHOT_NOUNS.contains(&word(i + 1)) || ["rockets", "grenades"].contains(&word(i + 1)) {
                used[i + 1] = true;
            }
            out.push((Mod::Explode, false));
        } else if ["explode", "explodes", "blow"].contains(&x)
            && i > 0
            && (SHOT_NOUNS.contains(&word(i - 1)) || word(i - 1) == "it")
        {
            used[i] = true;
            used[i - 1] = true;
            out.push((Mod::Explode, false));
        }
    }
    // Homing: "homing", "guided", "heat seeking", "that follow the creatures".
    for i in 0..n {
        if used[i] {
            continue;
        }
        let x = word(i);
        if ["homing", "guided", "seeking"].contains(&x) {
            used[i] = true;
            if i > 0 && word(i - 1) == "heat" {
                used[i - 1] = true;
            }
            out.push((Mod::Num(WField::Homing, Val::Set(1.0)), true));
            continue;
        }
        let follows = [
            "follow", "follows", "track", "tracks", "chase", "chases", "seek", "seeks", "hunt",
            "hunts",
        ]
        .contains(&x);
        let home = ["home", "homes"].contains(&x) && word(i + 1) == "in";
        if !(follows || home) {
            continue;
        }
        let from = i + if home { 2 } else { 1 };
        let to = (from..n.min(from + 3)).find(|j| {
            TARGETS.contains(&word(*j))
                || super::creature_word(word(*j))
                || ["players", "strangers"].contains(&word(*j))
        });
        if let Some(to) = to {
            used[i..=to].fill(true);
            out.push((Mod::Num(WField::Homing, Val::Set(1.0)), true));
        }
    }
    effects(w, used, &mut out);
    // The kind it shoots: "shoots grenades", "fires rockets", "with lasers".
    for i in 0..n {
        let verb = [
            "shoot", "shoots", "fire", "fires", "launch", "launches", "throw", "throws",
            "shooting", "firing",
        ]
        .contains(&word(i));
        if used.get(i).is_none_or(|u| *u) || !verb {
            continue;
        }
        let mut j = i + 1;
        if ["a", "an"].contains(&word(j)) {
            j += 1;
        }
        let kind = match word(j) {
            "bullets" | "bullet" => Some(Shot::Bullet),
            "pellets" | "buckshot" | "shells" => Some(Shot::Pellets),
            "rockets" | "rocket" | "missiles" | "missile" => Some(Shot::Rocket),
            "grenades" | "grenade" | "bombs" => Some(Shot::Grenade),
            "lasers" | "laser" | "beams" | "beam" | "rays" | "ray" => Some(Shot::Beam),
            _ => None,
        };
        if let Some(kind) = kind
            && !used[j]
        {
            used[i..=j].fill(true);
            if word(j + 1) == "beams" || word(j + 1) == "beam" {
                used[j + 1] = true;
            }
            out.push((Mod::Kind(kind), true));
        }
    }
    // "reload in half a second", "reload in 2 seconds".
    for i in 0..n {
        if used[i] || !["reload", "reloads", "reloading"].contains(&word(i)) {
            continue;
        }
        let mut j = i + 1;
        if ["in", "within", "takes", "time"].contains(&word(j)) {
            j += 1;
        }
        if let Some((v, k)) = num_at(w, j) {
            used[i..j + k].fill(true);
            if UNITS.contains(&word(j + k)) {
                used[j + k] = true;
            }
            out.push((Mod::Num(WField::Reload, Val::Set(v)), true));
        }
    }
    // Bursts: "burst of three", "three round burst", "bursts of 4".
    for i in 0..n {
        if used[i] || !["burst", "bursts"].contains(&word(i)) {
            continue;
        }
        let after = (word(i + 1) == "of")
            .then(|| one_number(word(i + 2)).map(|v| (v, i + 2)))
            .flatten();
        let before = (i >= 2 && ["round", "shot"].contains(&word(i - 1)))
            .then(|| one_number(word(i - 2)).map(|v| (v, i - 2)))
            .flatten();
        let fire = word(i + 1) == "fire";
        let (v, from, to) = match (after, before) {
            (Some((v, j)), _) => (v, i, j),
            (_, Some((v, j))) => (v, j, i),
            _ => (3.0, i, i + usize::from(fire)),
        };
        used[from..=to].fill(true);
        out.push((Mod::Num(WField::Burst, Val::Set(v)), true));
    }
    // Barrels: "double barrel", "a longer barrel".
    for i in 0..n {
        if used[i] || !["barrel", "barreled", "barrelled"].contains(&word(i)) {
            continue;
        }
        let b = i.checked_sub(1).map_or("", |j| word(j));
        let m = match b {
            "double" => Some(Mod::Num(WField::Barrels, Val::Set(2.0))),
            "triple" => Some(Mod::Num(WField::Barrels, Val::Set(3.0))),
            "longer" | "long" => Some(Mod::Num(WField::Length, Val::Mul(STEP))),
            "shorter" | "short" => Some(Mod::Num(WField::Length, Val::Mul(1.0 / STEP))),
            _ => one_number(b).map(|v| Mod::Num(WField::Barrels, Val::Set(v))),
        };
        if let Some(m) = m {
            used[i - 1] = true;
            used[i] = true;
            out.push((m, true));
        }
    }
    nouns(w, used, &mut out);
    adjectives(w, used, shots_at, &mut out);
    colours(w, used, beam, &mut out);
    // A barrel named next to a length said elsewhere is what is long ("make the barrel of my gun longer").
    if out
        .iter()
        .any(|(m, _)| matches!(m, Mod::Num(WField::Length, _)))
    {
        for (x, read) in w.iter().zip(used.iter_mut()) {
            if ["barrel", "barrels"].contains(&x.as_str()) {
                *read = true;
            }
        }
    }
    out
}

/// Words of a barrel's length: "longer barrels", "the barrels shorter" are the length, not how many.
const LENGTHS: [&str; 4] = ["longer", "shorter", "long", "short"];

/// The numbers a part names by a noun (`NOUNS`): a number after it ("a magazine of 100", "set the damage to
/// 500", "range 300 m") or before it ("50 rounds", "three barrels", "20 pellets"), a factor ("double the
/// rifle damage"), a direction ("more spread", "faster reload", "bigger explosions") or "no" ("no
/// recoil"); some nouns alone ("a scope", "tracers", "burst").
fn nouns(w: &[String], used: &mut [bool], out: &mut Vec<(Mod, bool)>) {
    let word = |i: usize| w.get(i).map_or("", String::as_str);
    for (f, list) in NOUNS {
        for noun in list.iter() {
            let phrase: Vec<&str> = noun.split(' ').collect();
            while let Some(at) = take(w, used, &phrase) {
                let end = at + phrase.len();
                // "zoom in", "zoom out" ask for the view, not for a scope: not read here.
                if *noun == "zoom" && ["in", "out"].contains(&word(end)) {
                    used[at..end].fill(false);
                    break;
                }
                let mut val = None;
                // The barrels longer or shorter: their length.
                let f = if f == WField::Barrels
                    && (LENGTHS.contains(&word(end))
                        || at
                            .checked_sub(1)
                            .is_some_and(|b| LENGTHS.contains(&word(b))))
                {
                    WField::Length
                } else {
                    f
                };
                // After it: "of", "to", "at", "is" and the number.
                let mut j = end;
                while ["of", "to", "at", "is", "be", "set"].contains(&word(j)) && j < end + 2 {
                    j += 1;
                }
                if let Some((v, k)) = num_at(w, j) {
                    used[end..j + k].fill(true);
                    if UNITS.contains(&word(j + k)) && !used[j + k] {
                        used[j + k] = true;
                    }
                    val = Some(Val::Set(v));
                } else if (UP.contains(&word(end)) || DOWN.contains(&word(end))) && !used[end] {
                    // Right after it: "bounces more", "the recoil lower", "the barrel longer".
                    used[end] = true;
                    let more = more_of(f, word(end));
                    val = Some(Val::Mul(if more { STEP } else { 1.0 / STEP }));
                }
                // Before it, past the weapon's name and little words.
                let mut b = at;
                while b > 0
                    && (used[b - 1] && !is_mod_word(word(b - 1))
                        || ARTICLES.contains(&word(b - 1))
                        || ["s", "its", "of", "the"].contains(&word(b - 1)))
                {
                    b -= 1;
                }
                if val.is_none()
                    && let Some(q) = b.checked_sub(1)
                    && !used[q]
                {
                    let x = word(q);
                    let up = UP.contains(&x);
                    let down = DOWN.contains(&x);
                    if let Some(v) = one_number(x) {
                        used[q] = true;
                        val = Some(Val::Set(v));
                    } else if ["no", "without", "zero"].contains(&x)
                        || (f == WField::Reload
                            && ["instant", "instantly", "immediate"].contains(&x))
                    {
                        used[q] = true;
                        val = Some(Val::Set(0.0));
                    } else if up || down {
                        used[q] = true;
                        let more = more_of(f, x);
                        // "ten times more damage".
                        let by = factor_before(w, q)
                            .filter(|(_, at)| at.iter().all(|k| !used[*k]))
                            .map_or(STEP, |(v, at)| {
                                for k in at {
                                    used[k] = true;
                                }
                                v
                            });
                        val = Some(Val::Mul(if more { by } else { 1.0 / by }));
                    } else if let Some((v, at)) = factor_before(w, q + 1) {
                        for k in at {
                            used[k] = true;
                        }
                        val = Some(Val::Mul(v));
                    }
                }
                if val.is_none()
                    && let Some((v, at)) = factor_before(w, b)
                    && at.iter().all(|k| !used[*k])
                {
                    for k in at {
                        used[k] = true;
                    }
                    val = Some(Val::Mul(v));
                }
                // Alone: a scope, tracers, a burst, bounces.
                let alone = match f {
                    WField::Scope => Some(Val::AtLeast(4.0)),
                    WField::Bounces => Some(Val::AtLeast(3.0)),
                    WField::Burst => Some(Val::Set(3.0)),
                    WField::Pierce => Some(Val::AtLeast(5.0)),
                    _ => None,
                };
                match val.or(alone) {
                    // "no clip" is also the ghost mode's word: not a weapon's alone.
                    Some(v) => out.push((Mod::Num(f, v), only_weapons(f) && *noun != "clip")),
                    // Not read: the noun stays unread.
                    None => {
                        used[at..end].fill(false);
                        break;
                    }
                }
            }
        }
    }
}

/// Whether only a weapon has a number of this field by its noun (a wish for "bigger explosions", "more
/// damage" or "louder" with no weapon named is another thing's; "longer range" is the weapon's, the
/// flashlight's is said with the flashlight).
fn only_weapons(f: WField) -> bool {
    !matches!(
        f,
        WField::Damage
            | WField::Blast
            | WField::BlastDamage
            | WField::Volume
            | WField::Speed
            | WField::Knockback
            | WField::Reserve
    )
}

/// Whether a read word is one of a wish's own (a direction, a number), which stops the look back from a
/// noun.
fn is_mod_word(x: &str) -> bool {
    UP.contains(&x) || DOWN.contains(&x) || one_number(x).is_some()
}

/// Words that say how a weapon is, without a noun: automatic, accurate, quiet or silent, bouncing, tracers,
/// faster or slower (its fire rate; a shot's speed before "rockets" or "grenades"), stronger or weaker (its
/// damage), bigger, smaller, longer, shorter, thicker, thinner (its model), each with a factor ("fire twice
/// as fast").
fn adjectives(w: &[String], used: &mut [bool], shots_at: &[usize], out: &mut Vec<(Mod, bool)>) {
    let n = w.len();
    let word = |i: usize| w.get(i).map_or("", String::as_str);
    for i in 0..n {
        if used[i] {
            continue;
        }
        let x = word(i);
        let semi = i > 0 && word(i - 1) == "semi" && !used[i - 1];
        let m: Option<(Vec<(WField, Val)>, bool)> = match x {
            "automatic" | "auto" if semi => {
                used[i - 1] = true;
                Some((vec![(WField::Automatic, Val::Set(0.0))], true))
            }
            "semiautomatic" => Some((vec![(WField::Automatic, Val::Set(0.0))], true)),
            "automatic" | "auto" => {
                if i > 0 && ["full", "fully"].contains(&word(i - 1)) {
                    used[i - 1] = true;
                }
                Some((vec![(WField::Automatic, Val::Set(1.0))], true))
            }
            "single" if ["shot", "shots", "fire"].contains(&word(i + 1)) => {
                used[i + 1] = true;
                Some((vec![(WField::Automatic, Val::Set(0.0))], true))
            }
            "accurate" | "precise" | "pinpoint" => {
                let less = i > 0 && word(i - 1) == "less" && !used[i - 1];
                let more = i > 0 && word(i - 1) == "more" && !used[i - 1];
                if i > 0 && ["perfectly", "dead", "very", "totally", "fully"].contains(&word(i - 1))
                {
                    used[i - 1] = true;
                }
                let v = if less {
                    used[i - 1] = true;
                    Val::Mul(STEP)
                } else if more {
                    used[i - 1] = true;
                    Val::Mul(1.0 / STEP)
                } else {
                    Val::Set(0.0)
                };
                Some((vec![(WField::Spread, v)], true))
            }
            "quieter" | "quiet" | "softer" => Some((vec![(WField::Volume, Val::Mul(0.5))], false)),
            "silent" | "silenced" | "silencer" | "suppressor" | "suppressed" | "noiseless" => {
                Some((vec![(WField::Volume, Val::Set(0.0))], true))
            }
            "louder" | "loud" => Some((vec![(WField::Volume, Val::Mul(2.0))], false)),
            // "bounce more", "bounce less": the number of bounces.
            "bounce" if ["more", "less", "fewer"].contains(&word(i + 1)) && !used[i + 1] => {
                used[i + 1] = true;
                let by = if word(i + 1) == "more" {
                    STEP
                } else {
                    1.0 / STEP
                };
                Some((vec![(WField::Bounces, Val::Mul(by))], true))
            }
            "bouncing" | "bouncy" | "bounce" => {
                Some((vec![(WField::Bounces, Val::AtLeast(3.0))], true))
            }
            "tracers" | "tracer" => {
                let no = i > 0 && word(i - 1) == "no" && !used[i - 1];
                if no {
                    used[i - 1] = true;
                }
                Some((
                    vec![(WField::Tracer, Val::Set(f32::from(u8::from(!no))))],
                    true,
                ))
            }
            "faster" | "slower" | "quicker" | "fast" | "slow" | "rapid" => {
                let up = ["faster", "quicker", "fast", "rapid"].contains(&x);
                // "twice as fast", "three times faster".
                let by = if i >= 2 && word(i - 1) == "as" && !used[i - 2] {
                    let (v, k) = match word(i - 2) {
                        "twice" | "double" => (Some(2.0), 2),
                        "half" => (Some(0.5), 2),
                        "thrice" => (Some(3.0), 2),
                        "times" => (w.get(i.wrapping_sub(3)).and_then(|y| one_number(y)), 3),
                        _ => (None, 0),
                    };
                    v.inspect(|_| {
                        used[i - k..i].fill(true);
                    })
                } else {
                    factor_before(w, i)
                        .filter(|(_, at)| at.iter().all(|k| !used[*k]))
                        .map(|(v, at)| {
                            for k in at {
                                used[k] = true;
                            }
                            v
                        })
                };
                let f = if by == Some(0.5) {
                    0.5
                } else {
                    let by = by.unwrap_or(STEP);
                    if up { by } else { 1.0 / by }
                };
                // Before the word for the shots, it is their speed ("faster rockets").
                let field = if shots_at.contains(&(i + 1)) {
                    WField::Speed
                } else {
                    WField::Rate
                };
                if x == "fast" || x == "slow" {
                    // "fast" alone is no wish of a number; only with a factor ("twice as fast").
                    by.map(|_| (vec![(field, Val::Mul(f))], true))
                } else {
                    Some((vec![(field, Val::Mul(f))], false))
                }
            }
            "stronger" | "weaker" | "deadlier" | "powerful" => {
                let more = i > 0 && word(i - 1) == "more" && !used[i - 1];
                if more {
                    used[i - 1] = true;
                }
                let up = x != "weaker";
                let by = factor_before(w, i)
                    .filter(|(_, at)| at.iter().all(|k| !used[*k]))
                    .map_or(STEP, |(v, at)| {
                        for k in at {
                            used[k] = true;
                        }
                        v
                    });
                Some((
                    vec![(WField::Damage, Val::Mul(if up { by } else { 1.0 / by }))],
                    false,
                ))
            }
            "bigger" | "larger" | "smaller" | "huge" | "tiny" => {
                let up = ["bigger", "larger", "huge"].contains(&x);
                let by = factor_before(w, i)
                    .filter(|(_, at)| at.iter().all(|k| !used[*k]))
                    .map_or(STEP, |(v, at)| {
                        for k in at {
                            used[k] = true;
                        }
                        v
                    });
                let f = if up { by } else { 1.0 / by };
                // Said of the shots ("make the rockets bigger", "bigger grenades") or of how they explode
                // ("the rockets explode bigger"), it is their blast; else the gun's model.
                let blasts = ["explode", "explodes", "explosion", "explosions", "blast"];
                let explode = i > 0 && blasts.contains(&word(i - 1)) && !used[i - 1];
                if explode {
                    used[i - 1] = true;
                }
                if explode || !shots_at.is_empty() {
                    Some((vec![(WField::Blast, Val::Mul(f))], false))
                } else {
                    Some((
                        vec![
                            (WField::Length, Val::Mul(f)),
                            (WField::Thickness, Val::Mul(f)),
                        ],
                        false,
                    ))
                }
            }
            "longer" | "shorter" => Some((
                vec![(
                    WField::Length,
                    Val::Mul(if x == "longer" { STEP } else { 1.0 / STEP }),
                )],
                false,
            )),
            "thicker" | "thinner" => Some((
                vec![(
                    WField::Thickness,
                    Val::Mul(if x == "thicker" { STEP } else { 1.0 / STEP }),
                )],
                false,
            )),
            _ => None,
        };
        if let Some((list, only)) = m {
            used[i] = true;
            for (f, v) in list {
                out.push((Mod::Num(f, v), only));
            }
        }
    }
}

/// What a hit does besides damage: "makes creatures friendly", "makes them my friends", "befriends", "shrinks
/// creatures", "makes them grow", "pushes things away", "heals", "makes them angry", "normal shots".
fn effects(w: &[String], used: &mut [bool], out: &mut Vec<(Mod, bool)>) {
    let n = w.len();
    let word = |i: usize| w.get(i).map_or("", String::as_str);
    /// Words of an effect as a verb of its own ("shrinks creatures").
    const VERBS: [(&str, Effect); 18] = [
        ("befriends", Effect::Befriend),
        ("befriend", Effect::Befriend),
        ("charms", Effect::Befriend),
        ("shrinks", Effect::Shrink),
        ("shrink", Effect::Shrink),
        ("shrinking", Effect::Shrink),
        ("grows", Effect::Grow),
        ("enlarges", Effect::Grow),
        ("growing", Effect::Grow),
        ("pushes", Effect::Push),
        ("push", Effect::Push),
        ("pushing", Effect::Push),
        ("repels", Effect::Push),
        ("heals", Effect::Heal),
        ("heal", Effect::Heal),
        ("healing", Effect::Heal),
        ("enrages", Effect::Enrage),
        ("angers", Effect::Enrage),
    ];
    /// Words of what a hit makes of its target ("makes them friendly").
    const BECOME: [(&str, Effect); 15] = [
        ("friendly", Effect::Befriend),
        ("friends", Effect::Befriend),
        ("friend", Effect::Befriend),
        ("allies", Effect::Befriend),
        ("peaceful", Effect::Befriend),
        ("smaller", Effect::Shrink),
        ("small", Effect::Shrink),
        ("tiny", Effect::Shrink),
        ("shrink", Effect::Shrink),
        ("grow", Effect::Grow),
        ("bigger", Effect::Grow),
        ("giant", Effect::Grow),
        ("angry", Effect::Enrage),
        ("hostile", Effect::Enrage),
        ("enemies", Effect::Enrage),
    ];
    for i in 0..n {
        if used[i] {
            continue;
        }
        let x = word(i);
        // "makes creatures friendly", "turns them into friends", "makes them grow".
        if ["make", "makes", "turn", "turns", "making"].contains(&x) {
            let mut j = i + 1;
            let mut target = false;
            while j < n && j < i + 4 {
                let y = word(j);
                if TARGETS.contains(&y) || super::creature_word(y) {
                    target = true;
                } else if !(ARTICLES.contains(&y)
                    || ["into", "my", "your", "all", "s"].contains(&y))
                {
                    break;
                }
                j += 1;
            }
            if let Some((_, e)) = BECOME.iter().find(|b| b.0 == word(j))
                && target
                && !used[j]
            {
                used[i..=j].fill(true);
                out.push((Mod::Effect(*e), false));
            }
            continue;
        }
        if let Some((_, e)) = VERBS.iter().find(|v| v.0 == x) {
            // A verb of its own needs what it does it to, or stands after "that" / "which" / the weapon.
            let target = (i + 1..n.min(i + 4)).find(|j| {
                TARGETS.contains(&word(*j))
                    || super::creature_word(word(*j))
                    || ["friends", "pets", "allies"].contains(&word(*j))
            });
            let that = i > 0 && ["that", "which", "it"].contains(&word(i - 1));
            if target.is_none() && !that {
                continue;
            }
            used[i] = true;
            if let Some(t) = target {
                used[i..=t].fill(true);
            }
            if *e == Effect::Push && ["away", "back"].contains(&word(target.unwrap_or(i) + 1)) {
                used[target.unwrap_or(i) + 1] = true;
            }
            out.push((Mod::Effect(*e), false));
        }
    }
    // "normal shots", "no effect": back to only hurting.
    if let Some(at) = take(w, used, &["no", "effect"]) {
        let _ = at;
        out.push((Mod::Effect(Effect::None), false));
    }
}

/// A colour: the body's, or the glow's (of the beam, the tracers, the flash) next to a glow word or for a
/// weapon that shoots a beam.
fn colours(w: &[String], used: &mut [bool], beam: bool, out: &mut Vec<(Mod, bool)>) {
    let glows = has(
        w,
        used,
        &[
            "glow", "glowing", "glows", "beam", "beams", "tracers", "light",
        ],
    );
    for i in 0..w.len() {
        if used[i] || !COLORS.iter().any(|c| c.0 == w[i].as_str()) {
            continue;
        }
        let shade = i > 0 && !used[i - 1] && SHADES.contains(&w[i - 1].as_str());
        let phrase = if shade {
            format!("{} {}", w[i - 1], w[i])
        } else {
            w[i].clone()
        };
        let Some((_, c)) = look_color(&phrase) else {
            continue;
        };
        if shade {
            used[i - 1] = true;
        }
        used[i] = true;
        let text = color_text(Some(c));
        if glows || beam {
            take_any(
                w,
                used,
                &[
                    "glow", "glowing", "glows", "beam", "beams", "tracers", "light",
                ],
            );
            out.push((Mod::Glow(text), false));
        } else {
            out.push((Mod::Color(text), false));
        }
    }
}

/// A wish for a part of a weapon turned into that part taken off (`base`: the weapon's preset): a scope,
/// homing, bounces, piercing, a blast, tracers, a flash, spread, recoil, knockback, kills at once, automatic
/// fire or a burst to none, a silencer or endless ammo to the design, an effect to none. None for a part that
/// cannot be taken off (a kind, a colour, a number every weapon needs).
fn taken_off(m: &Mod, base: usize) -> Option<Mod> {
    match m {
        Mod::Num(
            f @ (WField::Scope
            | WField::Homing
            | WField::Bounces
            | WField::Pierce
            | WField::Blast
            | WField::BlastDamage
            | WField::Tracer
            | WField::Flash
            | WField::Spread
            | WField::Recoil
            | WField::Knockback
            | WField::Kills
            | WField::Automatic
            | WField::Burst),
            _,
        ) => Some(Mod::Num(*f, Val::Set(0.0))),
        Mod::Num(f @ (WField::Volume | WField::Reserve), _) => {
            Some(Mod::Num(*f, Val::Set(arsenal::design(base, *f))))
        }
        Mod::Explode => Some(Mod::Num(WField::Blast, Val::Set(0.0))),
        Mod::Effect(_) => Some(Mod::Effect(Effect::None)),
        _ => None,
    }
}

/// The value of a number of a weapon after a change.
fn value(now: f32, f: WField, v: Val) -> f32 {
    match v {
        Val::Set(x) => x,
        Val::AtLeast(x) => now.max(x),
        Val::Mul(x) if now == 0.0 && x > 1.0 => from_zero(f),
        Val::Mul(x) => now * x,
    }
}

/// A number for the game document, three decimals at most.
fn num(v: f32) -> Value {
    super::dec(v)
}

/// The patch item of a weapon's changes (its name with the fields); a field asked twice takes the last.
fn item(
    name: &str,
    def: Option<&arsenal::WeaponDef>,
    base: usize,
    ms: &[Mod],
) -> Map<String, Value> {
    let fresh = arsenal::WeaponDef::named(name, base);
    let def = def.unwrap_or(&fresh);
    let mut map = Map::new();
    map.insert("name".into(), name.into());
    for m in ms {
        match m {
            Mod::Num(f, v) => {
                let now = map
                    .get(f.def().id)
                    .and_then(Value::as_f64)
                    .map_or(def.get(*f), |x| x as f32);
                let new = value(now, *f, *v);
                let new = if f.def().form == crate::game::Form::Switch {
                    json!(new > 0.5)
                } else {
                    num(new)
                };
                map.insert(f.def().id.into(), new);
            }
            Mod::Kind(s) => {
                map.insert("kind".into(), s.name().into());
            }
            Mod::Effect(e) => {
                map.insert("effect".into(), e.name().into());
            }
            Mod::Color(c) => {
                map.insert("color".into(), c.clone().into());
            }
            Mod::Glow(c) => {
                map.insert("glow".into(), c.clone().into());
            }
            Mod::Explode => {
                if def.get(WField::Blast) > 0.0 || map.contains_key("blast") {
                    let now = map
                        .get("blast")
                        .and_then(Value::as_f64)
                        .map_or(def.get(WField::Blast), |x| x as f32);
                    map.insert("blast".into(), num(now.max(EXPLOSIVE.0)));
                } else {
                    map.insert("blast".into(), num(EXPLOSIVE.0));
                }
                if def.get(WField::BlastDamage) <= 0.0 && !map.contains_key("blast_damage") {
                    map.insert("blast_damage".into(), num(EXPLOSIVE.1));
                }
            }
        }
    }
    map
}

/// The answer for a weapon that is not carried.
fn not_carried(name: &str) -> Command {
    Command::Say(format!(
        "You carry no {name}. Say \"give me {}\".",
        arsenal::a_name(name)
    ))
}

/// A reading of one patch, whole.
fn patched(doc: Value) -> Reading {
    Reading {
        commands: vec![Command::Patch(doc)],
        whole: true,
        rest: Vec::new(),
    }
}

/// What one part of a line asks of the weapons, and the weapon it is about (for a later "it"); None when
/// the part is about something else. `it`: the weapon a part before it was about.
fn weapon_part(part: &str, t: &Tuning, it: Option<&str>) -> Option<(Reading, Option<String>)> {
    let w = words(part);
    if w.is_empty()
        || (says_how(&w) && !w.iter().any(|x| strong(x)))
        || super::world_rules::about_loot(&w)
    {
        return None;
    }
    let a = &t.arsenal;
    let mut used = vec![false; w.len()];
    let found = aims(&w, &mut used, a);
    // Creatures, players or strangers named before the weapon make the part theirs; players with a weapon
    // choose their weapon.
    let first = found.first().map_or(w.len(), |f| f.0);
    let creature = mentions(&w, t.kinds())
        .iter()
        .any(|m| m.0 < first && !found.iter().any(|f| (f.0..f.0 + f.1).contains(&m.0)));
    let rival = (0..first).find(|i| RIVAL.contains(&w[*i].as_str()));
    let stranger = (0..first).any(|i| STRANGER.contains(&w[i].as_str()));
    if let Some(r) = rival {
        return (!found.is_empty()).then(|| rival_part(&w, &mut used, r, &found));
    }
    if creature || stranger {
        return None;
    }
    let mut aim = found.first().map(|f| f.2.clone());
    // "it" after a part about a weapon.
    if aim.is_none()
        && let Some(it) = it
        && let Some(at) = (0..w.len()).find(|i| ["it", "its"].contains(&w[*i].as_str()))
    {
        used[at] = true;
        aim = a.find(it).map(|_| Aim::Carried(it.to_string()));
    }
    let weak = aim.is_none();
    let aim = aim.unwrap_or_else(|| Aim::Carried(a.equipped_name().to_string()));
    let shots_at: Vec<usize> = found
        .iter()
        .filter(|f| matches!(f.2, Aim::Shots(_)))
        .map(|f| f.0)
        .collect();
    let beam = match &aim {
        Aim::Carried(n) => a.find(n).is_some_and(|d| d.shot == Shot::Beam),
        Aim::Preset(b) => arsenal::WeaponDef::preset(*b).shot == Shot::Beam,
        _ => false,
    };
    // A wish to make one by name is `created`'s.
    if w.iter().any(|x| x == "called" || x == "named") {
        return None;
    }
    let mut act = act_of(&w, &mut used, &found);
    // A preset that no carried weapon is called is the one carried weapon of that preset under another name
    // ("a quieter pistol" after "rename the pistol to old faithful"), unless one more is asked for.
    let aim = match aim {
        Aim::Preset(b) if act != Act::Get => {
            let mine: Vec<&arsenal::WeaponDef> =
                a.weapons().iter().filter(|d| d.base == b).collect();
            match mine.as_slice() {
                [one] => Aim::Carried(one.name.clone()),
                _ => Aim::Preset(b),
            }
        }
        other => other,
    };
    // A preset named with what it is like and no verb is asked for ("a red laser", "shrink ray"); "for the
    // rifle" or a verb asks for a change of one carried.
    let verbless = !(0..w.len()).any(|i| {
        let x = w[i].as_str();
        !used[i]
            && (strong(x)
                || [
                    "make", "set", "turn", "change", "let", "paint", "for", "to", "on", "put",
                    "double", "triple", "halve",
                ]
                .contains(&x))
    });
    if act == Act::Change && verbless && matches!(aim, Aim::Preset(_)) {
        act = Act::Get;
    }
    // "pick up a machine gun", "grab a shotgun": a weapon not carried, after "a", is got.
    let article = first
        .checked_sub(1)
        .is_some_and(|j| ["a", "an", "another"].contains(&w[j].as_str()));
    if act == Act::Draw && article && matches!(aim, Aim::Preset(_)) {
        act = Act::Get;
    }
    // "give the enemies rocket launchers": a weapon for others is no wish of the player's arsenal; the line
    // stays unread.
    if act == Act::Get && !weak && (0..first).any(|i| OTHERS.contains(&w[i].as_str())) {
        return Some((
            Reading {
                commands: Vec::new(),
                whole: false,
                rest: content(part),
            },
            None,
        ));
    }
    // "weapon 3", "switch to gun 2": the weapon on that key.
    if let Some(&(i, 1, _)) = found.first()
        && GENERIC.contains(&w[i].as_str())
        && let Some(slot) = w.get(i + 1).and_then(|x| one_number(x))
        && (0..w.len()).all(|k| {
            let x = w[k].as_str();
            k == i
                || k == i + 1
                || FILL.contains(&x)
                || DRAW_VERBS.contains(&x)
                || ARTICLES.contains(&x)
                || ["to", "my", "number", "the"].contains(&x)
        })
    {
        let reading = match a.on_slot(crate::arsenal::slot_of_key(slot).max(0.0) as u32) {
            Some(name) => patched(json!({ "equipped": name })),
            None => Reading {
                commands: vec![Command::Say(format!(
                    "No weapon is on key {}.",
                    crate::game::plain(slot)
                ))],
                whole: false,
                rest: Vec::new(),
            },
        };
        return Some((reading, None));
    }
    let ms = mods(&w, &mut used, beam, &shots_at);
    // The old setting by its own name, "pistol damage" ("set pistol damage to 2", "double the pistol
    // damage"): the damage factor of every weapon, read by the old rules; hit points above that setting's
    // range are the pistol's own ("set the pistol damage to 40").
    let setting = (1..w.len()).any(|i| w[i - 1] == "pistol" && w[i] == "damage");
    let hit_points = ms.iter().any(|m| {
        matches!(m.0, Mod::Num(WField::Damage, Val::Set(v)) if v > Knob::PistolDamage.range().1)
    });
    if setting && !hit_points {
        return None;
    }
    if weak && (ms.is_empty() || !ms.iter().any(|m| m.1)) {
        return None;
    }
    let mut ms: Vec<Mod> = ms.into_iter().map(|m| m.0).collect();
    // Taking a part off a weapon ("remove the scope from the pistol", "take the explosive bullets off the
    // rifle", "remove the silencer"): the drop's object is no weapon, so that part goes, never the weapon.
    // A part that cannot go (a kind, a colour, a word not read) leaves the line unread.
    let object = !ms.is_empty()
        || (0..first).any(|i| {
            let x = w[i].as_str();
            !used[i] && !DROP_GLUE.contains(&x) && !FILL.contains(&x) && !ARTICLES.contains(&x)
        })
        || first
            .checked_sub(1)
            .is_some_and(|j| ["from", "off"].contains(&w[j].as_str()));
    if act == Act::Drop && object {
        let base = match &aim {
            Aim::Carried(n) => a.find(n).map_or(arsenal::PISTOL, |d| d.base),
            Aim::Preset(b) => *b,
            _ => arsenal::PISTOL,
        };
        let off: Vec<Option<Mod>> = ms.iter().map(|m| taken_off(m, base)).collect();
        if off.is_empty() || off.iter().any(Option::is_none) {
            return Some((
                Reading {
                    commands: Vec::new(),
                    whole: false,
                    rest: content(part),
                },
                None,
            ));
        }
        ms = off.into_iter().flatten().collect();
        act = Act::Change;
        for i in 0..w.len() {
            if ["from", "off", "of"].contains(&w[i].as_str()) {
                used[i] = true;
            }
        }
    }
    // A new name is read whole: what follows "to" / "as" / "into", else the weapon's name.
    if act == Act::Rename {
        let from = w
            .iter()
            .rposition(|x| ["to", "as", "into"].contains(&x.as_str()))
            .or_else(|| used.iter().rposition(|u| *u))
            .map_or(w.len(), |i| i + 1);
        used[from..].iter_mut().for_each(|u| *u = true);
    }
    // What is left unread: content words of no list of a weapon wish.
    let left: Vec<String> = (0..w.len())
        .filter(|i| {
            let x = w[*i].as_str();
            !used[*i]
                && !FILL.contains(&x)
                && !OPENERS.contains(&x)
                && !LEAD.contains(&x)
                && !LITTLE.contains(&x)
                && !GET_VERBS.contains(&x)
                && !CHANGE_VERBS.contains(&x)
                && !ARTICLES.contains(&x)
        })
        .map(|i| w[i].clone())
        .collect();
    if weak && !left.is_empty() {
        return None;
    }
    let about = match &aim {
        Aim::Carried(n) => Some(n.clone()),
        Aim::Preset(b) => Some(arsenal::preset_name(*b).to_string()),
        _ => None,
    };
    // A negation or an unread first word: nothing of the part is done.
    let lead = (0..w.len()).find(|i| {
        let x = w[*i].as_str();
        !OPENERS.contains(&x) && !LEAD.contains(&x) && !ARTICLES.contains(&x)
    });
    let refused = left.iter().any(|x| NEGATIONS.contains(&x.as_str()))
        || lead.is_some_and(|i| left.contains(&w[i]) && !used[i]);
    if refused {
        return Some((
            Reading {
                commands: Vec::new(),
                whole: false,
                rest: content(part),
            },
            about,
        ));
    }
    // A weapon named with words the rules do not read ("make the pistol dance"): they are named.
    let Some(mut reading) = carry(&w, act, &aim, &ms, a, part) else {
        return (!weak && !left.is_empty()).then(|| {
            let rest = Reading {
                commands: Vec::new(),
                whole: false,
                rest: left,
            };
            (rest, about)
        });
    };
    if !left.is_empty() {
        reading.whole = false;
        reading.rest = left;
    }
    Some((reading, about))
}

/// What a part does with its weapon, by its verb (the verb's words marked as read).
fn act_of(w: &[String], used: &mut [bool], found: &[(usize, usize, Aim)]) -> Act {
    let first = found.first().map_or(w.len(), |f| f.0);
    let at = |list: &[&str]| (0..w.len()).find(|i| list.contains(&w[*i].as_str()));
    let mark = |used: &mut [bool], i: usize| used[i] = true;
    // "next weapon", "the previous gun".
    if let Some(i) = at(&["next", "previous", "last", "other"])
        && found.iter().any(|f| {
            f.0 == i + 1 && matches!(f.2, Aim::Carried(_)) && GENERIC.contains(&w[f.0].as_str())
        })
    {
        mark(used, i);
        return Act::Next(w[i] != "previous" && w[i] != "last");
    }
    // Dropping: a verb of it, "take ... away", "no shotgun", "get rid of".
    let away = at(&["away"]);
    let no = first > 0 && ["no", "without"].contains(&w[first - 1].as_str()) && !used[first - 1];
    if let Some(i) = at(&DROP_VERBS) {
        mark(used, i);
        if let Some(j) = away {
            mark(used, j);
        }
        return Act::Drop;
    }
    if let Some(j) = away
        && let Some(i) = at(&["take", "put", "get"])
    {
        mark(used, i);
        mark(used, j);
        return Act::Drop;
    }
    // "take the scope off the pistol", "pull the silencer off".
    if let Some(j) = at(&["off"])
        && let Some(i) = at(&["take", "get", "pull"])
        && i < j
    {
        mark(used, i);
        mark(used, j);
        return Act::Drop;
    }
    if no {
        mark(used, first - 1);
        return Act::Drop;
    }
    if let Some(i) = at(&["rename", "call"]) {
        mark(used, i);
        return Act::Rename;
    }
    // "only the sword", "just the sword".
    if let Some(i) = at(&["only", "solely"]).or_else(|| {
        (first > 0
            && w[..first]
                .iter()
                .all(|x| ["just", "the", "a", "my"].contains(&x.as_str())))
        .then(|| at(&["just"]))
        .flatten()
    }) && i < first
    {
        mark(used, i);
        if let Some(k) = at(&["keep"]) {
            mark(used, k);
        }
        return Act::Only;
    }
    if let Some(i) = at(&["reset", "restore"]) {
        mark(used, i);
        return Act::Reset;
    }
    if let Some(i) = at(&NORMAL_WORDS) {
        mark(used, i);
        for x in ["again", "back"] {
            if let Some(j) = at(&[x]) {
                mark(used, j);
            }
        }
        return Act::Reset;
    }
    // "equip me with a laser" gets one; "equip the laser" draws it.
    if let Some(i) = at(&DRAW_VERBS) {
        let me = w
            .get(i + 1)
            .is_some_and(|x| ["me", "myself", "us"].contains(&x.as_str()));
        if !(w[i] == "equip" && me) {
            mark(used, i);
            for x in ["to", "out", "up"] {
                if w.get(i + 1).is_some_and(|y| y == x) {
                    mark(used, i + 1);
                }
            }
            return Act::Draw;
        }
    }
    // "change to the shotgun", "swap to the shotgun", "go back to the pistol".
    if let Some(i) = at(&["change", "swap", "go", "back"])
        && w.get(i + 1).is_some_and(|x| x == "to" || x == "back")
    {
        used[i..(i + 2).min(w.len())].fill(true);
        return Act::Draw;
    }
    if at(&GET_VERBS).is_some() {
        return Act::Get;
    }
    Act::Change
}

/// The other players' weapon: "give the other players shotguns", "the players have rocket launchers",
/// "players use pistols again".
fn rival_part(
    w: &[String],
    used: &mut [bool],
    at: usize,
    found: &[(usize, usize, Aim)],
) -> (Reading, Option<String>) {
    used[at] = true;
    for i in 0..w.len() {
        if [
            "other", "enemy", "give", "have", "use", "carry", "arm", "get", "again", "with", "all",
        ]
        .contains(&w[i].as_str())
        {
            used[i] = true;
        }
    }
    let name = match &found[0].2 {
        Aim::Carried(n) => n.clone(),
        Aim::Preset(b) => arsenal::preset_name(*b).to_string(),
        _ => {
            return (
                Reading {
                    commands: Vec::new(),
                    whole: false,
                    rest: content(&w.join(" ")),
                },
                None,
            );
        }
    };
    let left: Vec<String> = (0..w.len())
        .filter(|i| {
            let x = w[*i].as_str();
            !used[*i] && !FILL.contains(&x) && !LEAD.contains(&x) && !RIVAL.contains(&x)
        })
        .map(|i| w[i].clone())
        .collect();
    if !left.is_empty() {
        return (
            Reading {
                commands: Vec::new(),
                whole: false,
                rest: left,
            },
            None,
        );
    }
    (patched(json!({ "rival_weapon": name })), None)
}

/// The commands of a part: its act on its weapon with its changes. None when it asks nothing of a weapon.
fn carry(
    w: &[String],
    act: Act,
    aim: &Aim,
    ms: &[Mod],
    a: &Arsenal,
    part: &str,
) -> Option<Reading> {
    let held = a.equipped_name().to_string();
    let say = |c: Command| Reading {
        commands: vec![c],
        whole: false,
        rest: Vec::new(),
    };
    // A weapon asked for that the player has: the answer is all the part asks, no word of it unread.
    let told = |c: Command| Reading {
        commands: vec![c],
        whole: true,
        rest: Vec::new(),
    };
    match (act, aim) {
        (Act::Next(forward), _) => {
            let list = a.weapons();
            let at = list.iter().position(|d| d.name == held).unwrap_or(0);
            let n = list.len();
            let next = if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            };
            Some(patched(json!({ "equipped": list[next].name })))
        }
        (Act::Get, Aim::All) => {
            // Every preset not carried, up to the most weapons carried.
            let mut items = Vec::new();
            let mut count = a.weapons().len();
            for b in 0..arsenal::preset_count() {
                let name = arsenal::preset_name(b);
                if count >= arsenal::MOST_WEAPONS {
                    break;
                }
                if a.find(name).is_none() {
                    items.push(json!({"name": name}));
                    count += 1;
                }
            }
            Some(patched(json!({ "weapons": items })))
        }
        (Act::Drop | Act::Only, Aim::All) | (Act::Only, _) => {
            // Only one weapon stays: the one named, or the pistol for "no weapons".
            let keep = match aim {
                Aim::Carried(n) => a
                    .find(n)
                    .map_or_else(|| json!({"name": n}), |d| arsenal::weapon_json(d, false)),
                Aim::Preset(b) => json!({"name": arsenal::preset_name(*b)}),
                _ => a.find(arsenal::preset_name(arsenal::PISTOL)).map_or_else(
                    || json!({"name": "pistol"}),
                    |d| arsenal::weapon_json(d, false),
                ),
            };
            Some(patched(
                json!({ "weapons": {"replace": true, "weapons": [keep]} }),
            ))
        }
        (Act::Drop, Aim::Carried(n)) => {
            Some(patched(json!({ "weapons": [{"name": n, "remove": true}] })))
        }
        (Act::Drop | Act::Draw | Act::Rename | Act::Reset | Act::Change, Aim::Preset(b)) => {
            Some(say(not_carried(arsenal::preset_name(*b))))
        }
        (Act::Draw, Aim::Carried(n)) => Some(patched(json!({ "equipped": n }))),
        (Act::Reset, Aim::All) => Some(patched(json!({
            "weapons": {"replace": true, "weapons": [
                {"name": "pistol", "reset": true},
                {"name": "artifact gun", "reset": true},
            ]},
            "equipped": "pistol",
        }))),
        (Act::Reset, Aim::Carried(n)) => {
            let mut it = item(n, a.find(n), 0, ms);
            it.insert("reset".into(), true.into());
            Some(patched(json!({ "weapons": [Value::Object(it)] })))
        }
        (Act::Rename, Aim::Carried(n)) => {
            let to = rename_to(part, n)?;
            Some(patched(json!({ "weapons": [{"name": n, "rename": to}] })))
        }
        (Act::Get, Aim::Carried(n)) if ms.is_empty() => {
            let d = a.find(n)?;
            Some(told(Command::Say(format!(
                "You have the {n} already, on key {}.",
                crate::arsenal::key_of(d.count(WField::Slot))
            ))))
        }
        (Act::Get, Aim::Preset(b)) => {
            let name = arsenal::preset_name(*b);
            Some(patched(
                json!({ "weapons": [Value::Object(item(name, None, *b, ms))] }),
            ))
        }
        (Act::Get | Act::Change, Aim::New) => {
            // A new gun by what it does: the preset with that effect or kind, else the pistol.
            let effect = ms.iter().find_map(|m| match m {
                Mod::Effect(e) => arsenal::preset_with(*e),
                _ => None,
            });
            let kind = ms.iter().find_map(|m| match m {
                Mod::Kind(s) => Some(arsenal::preset_of(*s)),
                _ => None,
            });
            let base = effect.or(kind).unwrap_or(arsenal::PISTOL);
            let name = arsenal::preset_name(base);
            let rest: Vec<Mod> = ms
                .iter()
                .filter(|m| !matches!(m, Mod::Effect(_)) || effect.is_none())
                .filter(|m| !matches!(m, Mod::Kind(_)) || kind.is_none() || effect.is_some())
                .cloned()
                .collect();
            match a.find(name) {
                Some(d) if rest.is_empty() => Some(told(Command::Say(format!(
                    "You have the {name} already, on key {}.",
                    crate::arsenal::key_of(d.count(WField::Slot))
                )))),
                Some(d) => Some(patched(
                    json!({ "weapons": [Value::Object(item(name, Some(d), base, &rest))] }),
                )),
                None => Some(patched(
                    json!({ "weapons": [Value::Object(item(name, None, base, &rest))] }),
                )),
            }
        }
        (Act::Get | Act::Change, Aim::Shots(s)) if ms.is_empty() => {
            let _ = s;
            None
        }
        (Act::Get | Act::Change, Aim::Shots(s)) => {
            let list: Vec<&arsenal::WeaponDef> =
                a.weapons().iter().filter(|d| d.shot == *s).collect();
            if list.is_empty() {
                let name = arsenal::preset_name(arsenal::preset_of(*s));
                return Some(say(Command::Say(format!(
                    "You carry no weapon that shoots {}s. Say \"give me a {name}\".",
                    s.name()
                ))));
            }
            let items: Vec<Value> = list
                .iter()
                .map(|d| Value::Object(item(&d.name, Some(d), d.base, ms)))
                .collect();
            Some(patched(json!({ "weapons": items })))
        }
        (Act::Change | Act::Draw, Aim::All) => {
            if ms.is_empty() {
                return None;
            }
            let items: Vec<Value> = a
                .weapons()
                .iter()
                .map(|d| Value::Object(item(&d.name, Some(d), d.base, ms)))
                .collect();
            Some(patched(json!({ "weapons": items })))
        }
        (Act::Get | Act::Change, Aim::Carried(n)) => {
            if ms.is_empty() {
                // A carried weapon named alone is drawn ("the shotgun"); a verb with nothing to change asks
                // nothing of it.
                let bare = w.iter().all(|x| {
                    FILL.contains(&x.as_str())
                        || ARTICLES.contains(&x.as_str())
                        || n.split(' ')
                            .any(|y| y == x || x.strip_suffix('s') == Some(y))
                        || GENERIC.contains(&x.as_str())
                });
                return bare.then(|| patched(json!({ "equipped": n })));
            }
            let d = a.find(n)?;
            Some(patched(
                json!({ "weapons": [Value::Object(item(n, Some(d), d.base, ms))] }),
            ))
        }
        (Act::Draw | Act::Rename | Act::Reset | Act::Drop, Aim::New | Aim::Shots(_)) => None,
        (Act::Rename, Aim::All) => None,
    }
}

/// The new name of a rename ("rename the pistol to old faithful", "call my gun peacemaker"): the words
/// after "to" / "as", else after the weapon's name, as typed.
fn rename_to(part: &str, old: &str) -> Option<String> {
    let lower = part.to_lowercase();
    let last = old.split(' ').next_back()?;
    let after = [" to ", " as ", " into "]
        .iter()
        .filter_map(|k| lower.rfind(k).map(|at| at + k.len()))
        .max()
        .or_else(|| lower.rfind(last).map(|at| at + last.len()))?;
    let name = crate::creatures::clean_name(part.get(after..)?)?;
    let name = name
        .strip_prefix("the ")
        .or_else(|| name.strip_prefix("a "))
        .unwrap_or(&name)
        .to_string();
    (!name.is_empty() && name != old).then_some(name)
}

/// A line that makes a weapon by name: "create a gun called shredder: a minigun with explosive bullets and
/// three barrels", "add a weapon called peacemaker, a friend ray with a scope", "make a minigun named
/// shredder". The name follows "called" / "named" up to a colon, a comma, "with", "that", "from" or "a"; the preset is
/// the first one the line names (else the one its effect or kind makes, else the pistol); everything after
/// the name is what it is like, read as one part. None for any other line.
pub(super) fn created(line: &str, t: &Tuning) -> Option<Reading> {
    let lower = line.to_lowercase();
    let w = words(&lower);
    let at = w.iter().position(|x| x == "called" || x == "named")?;
    let verb = w[..at].iter().any(|x| {
        [
            "create", "make", "add", "give", "build", "forge", "craft", "design", "invent", "want",
            "new", "need", "get",
        ]
        .contains(&x.as_str())
    });
    let mut used = vec![false; w.len()];
    let before = aims(&w[..at], &mut used[..at], &t.arsenal);
    let weapon = before
        .iter()
        .any(|f| matches!(f.2, Aim::New | Aim::Preset(_)) || GENERIC.contains(&w[f.0].as_str()));
    if !verb || !weapon || super::asks(line) {
        return None;
    }
    // The name, as typed: after "called" / "named" up to a colon, comma, "with", "that", "which", "from" or "a".
    let key = if lower.contains(" called ") {
        " called "
    } else {
        " named "
    };
    let from = lower.find(key)? + key.len();
    let tail = &line[from..];
    let stop = [':', ',', ';', '-']
        .iter()
        .filter_map(|c| tail.find(*c))
        .chain(
            [
                " with ", " that ", " which ", " a ", " an ", " and ", " from ", " out of ",
                " like ",
            ]
            .iter()
            .filter_map(|k| tail.to_lowercase().find(k)),
        )
        .min()
        .unwrap_or(tail.len());
    let name = crate::creatures::clean_name(&tail[..stop])?;
    let spec = &tail[stop..];
    let sw = words(spec);
    let mut sused = vec![false; sw.len()];
    // The preset: the first the spec names, else the one before the name.
    let specs = aims(&sw, &mut sused, &t.arsenal);
    let named_base = |aim: &Aim| match aim {
        Aim::Preset(b) => Some(*b),
        Aim::Carried(n) => t.arsenal.find(n).map(|d| d.base),
        _ => None,
    };
    let base_aim = specs
        .iter()
        .find_map(|f| named_base(&f.2))
        .or_else(|| before.iter().find_map(|f| named_base(&f.2)));
    let beam = base_aim.is_some_and(|b| arsenal::WeaponDef::preset(b).shot == Shot::Beam);
    let ms = mods(&sw, &mut sused, beam, &[]);
    let ms: Vec<Mod> = ms.into_iter().map(|m| m.0).collect();
    let base = base_aim
        .or_else(|| {
            ms.iter().find_map(|m| match m {
                Mod::Effect(e) => arsenal::preset_with(*e),
                Mod::Kind(s) => Some(arsenal::preset_of(*s)),
                _ => None,
            })
        })
        .unwrap_or(arsenal::PISTOL);
    let left: Vec<String> = (0..sw.len())
        .filter(|i| {
            let x = sw[*i].as_str();
            !sused[*i]
                && !FILL.contains(&x)
                && !LITTLE.contains(&x)
                && !ARTICLES.contains(&x)
                && !GENERIC.contains(&x)
        })
        .map(|i| sw[i].clone())
        .collect();
    let def = t.arsenal.find(&name);
    let mut it = item(&name, def, base, &ms);
    it.insert("base".into(), arsenal::preset_name(base).into());
    let mut reading = patched(json!({ "weapons": [Value::Object(it)] }));
    if !left.is_empty() {
        reading.whole = false;
        reading.rest = left;
    }
    Some(reading)
}

/// Whether every part of a line is about weapons (`weapon_part` takes it, or it leans on a part that is), so
/// the words in it are the weapons' ("shoot slugs that go through walls" names no creature and no wall of
/// the city): the agent's prompt then needs no creature or city fields.
pub(super) fn weapons_only(line: &str, t: &Tuning) -> bool {
    if created(line, t).is_some() {
        return true;
    }
    let mut it: Option<String> = None;
    for part in segments(line) {
        match weapon_part(&part, t, it.as_deref()) {
            Some((_, about)) => {
                if about.is_some() {
                    it = about;
                }
            }
            None if it.is_some() && !stands_alone(&part, t) => {}
            None => return false,
        }
    }
    it.is_some()
}

/// Whether a part of a line has a subject of its own or a verb (then it does not lean on the part before).
fn stands_alone(said: &str, t: &Tuning) -> bool {
    let w = words(said);
    super::subject_of(&w, t.kinds()).is_some() || w.iter().any(|x| strong(x))
}

/// The reading of a line with parts about weapons: each part by `weapon_part` in the game the parts before
/// leave, a part that names nothing after one about a weapon as the wish spelled out about that weapon ("and
/// three barrels": "make the shredder three barrels"), accepted when read whole; the other parts by the other
/// rules. None when no part is about weapons.
pub(super) fn weapon_wish(line: &str, t: &Tuning) -> Option<Reading> {
    if let Some(r) = created(line, t) {
        return Some(r);
    }
    let parts = segments(line);
    let spans = cuts(line);
    let mut game = t.clone();
    let mut look = TreeLook::default();
    let mut it: Option<String> = None;
    let mut readings: Vec<Option<Reading>> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let said = spans
            .get(i)
            .map_or(part.as_str(), |&(from, to)| line[from..to].trim());
        let mut got = weapon_part(part, &game, it.as_deref());
        if !got.as_ref().is_some_and(|g| g.0.whole)
            && said != part
            && let Some(alone) = weapon_part(said, &game, it.as_deref()).filter(|g| g.0.whole)
        {
            got = Some(alone);
        }
        // A part that leans on the weapon before it, spelled out.
        if got.is_none()
            && let Some(name) = &it
            && !stands_alone(said, &game)
            && let Some(spelled) =
                weapon_part(&format!("make the {name} {said}"), &game, None).filter(|g| g.0.whole)
        {
            got = Some(spelled);
        }
        match got {
            Some((reading, about)) => {
                carry_on(
                    &reading.commands,
                    &mut Parts {
                        tuning: &mut game,
                        look: &mut look,
                    },
                );
                if about.is_some() {
                    it = about;
                }
                readings.push(Some(reading));
            }
            None => {
                it = None;
                readings.push(None);
            }
        }
    }
    if readings.iter().all(Option::is_none) {
        return None;
    }
    if let [Some(one)] = readings.as_slice() {
        return Some(one.clone());
    }
    // The other parts by the other rules, in the game the parts before leave.
    let mut game = t.clone();
    let mut look = TreeLook::default();
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    for (i, (part, reading)) in parts.iter().zip(readings).enumerate() {
        // A part as said first ("hunter mode" after "give me a shotgun"), with the lent verb when that is not
        // read whole.
        let said = spans
            .get(i)
            .map_or(part.as_str(), |&(from, to)| line[from..to].trim());
        let mut reading = reading.unwrap_or_else(|| {
            (said != part)
                .then(|| read_rules(said, &game))
                .filter(|r| r.whole && !r.commands.is_empty())
                .unwrap_or_else(|| read_rules(part, &game))
        });
        let says = !reading.commands.is_empty()
            && reading
                .commands
                .iter()
                .all(|c| matches!(c, Command::Say(_)));
        if says {
            reading.whole = false;
        }
        if reading.commands.is_empty() && reading.rest.is_empty() {
            reading.rest = content(part);
        }
        all.whole &= reading.whole && !reading.commands.is_empty();
        carry_on(
            &reading.commands,
            &mut Parts {
                tuning: &mut game,
                look: &mut look,
            },
        );
        all.commands.extend(reading.commands);
        for x in reading.rest {
            if !all.rest.contains(&x) {
                all.rest.push(x);
            }
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::super::{Action, read};
    use super::*;
    use crate::arsenal::WeaponDef;
    use crate::game::{self, Design};

    /// The game after lines read by the rules in turn (their patches applied), and the last line's reading
    /// with the report of its patches.
    fn after(lines: &[&str]) -> (Design, Reading, String) {
        let mut d = Design::default();
        let mut last = (Reading::default(), String::new());
        for line in lines {
            let r = read(line, &d.tuning);
            let mut said = Vec::new();
            for c in &r.commands {
                match c {
                    Command::Patch(doc) => said.push(game::apply(doc, &mut d.parts()).confirm()),
                    Command::Say(text) => said.push(text.clone()),
                    _ => {}
                }
            }
            last = (r, said.join(" "));
        }
        (d, last.0, last.1)
    }

    /// The carried weapon of a name.
    fn gun(d: &Design, name: &str) -> WeaponDef {
        d.tuning
            .arsenal
            .find(name)
            .unwrap_or_else(|| panic!("no {name}: {}", d.tuning.arsenal.text()))
            .clone()
    }

    /// The names of the carried weapons.
    fn names(d: &Design) -> Vec<String> {
        d.tuning
            .arsenal
            .weapons()
            .iter()
            .map(|w| w.name.clone())
            .collect()
    }

    /// The newer presets by any of their words; a weapon found in the streets is drawn by its name.
    #[test]
    fn newer_presets_and_found_weapons() {
        for (line, name) in [
            ("give me a flamethrower", "flamethrower"),
            ("I want a railgun", "railgun"),
            ("give me a crossbow", "crossbow"),
            ("give me a tesla gun", "lightning gun"),
            ("add a burst rifle", "burst rifle"),
            ("give me a nail gun", "nailgun"),
            ("give me an axe", "battle axe"),
            ("give me a sledgehammer", "war hammer"),
            ("give me a hand grenade", "hand grenade"),
        ] {
            let (d, r, said) = after(&[line]);
            assert!(r.whole, "{line}: {r:?}");
            assert!(d.tuning.arsenal.find(name).is_some(), "{line}: {said}");
        }
        for line in ["switch to the keen shotgun", "use the keen shotgun"] {
            let mut e = Design::default();
            let mut keen = WeaponDef::preset(2);
            keen.name = "keen shotgun".into();
            e.tuning.arsenal.take_found(keen);
            e.tuning.arsenal.equip("pistol");
            let r = read(line, &e.tuning);
            assert!(r.whole, "{line}: {r:?}");
            for c in &r.commands {
                if let Command::Patch(doc) = c {
                    game::apply(doc, &mut e.parts());
                }
            }
            assert_eq!(e.tuning.arsenal.equipped_name(), "keen shotgun", "{line}");
        }
    }

    /// Getting, dropping, keeping one, drawing.
    #[test]
    fn get_drop_and_draw() {
        for line in [
            "give me a rocket launcher",
            "I want a rocket launcher",
            "add a rocket launcher",
            "can I have a bazooka",
            "a rocket launcher please",
        ] {
            let (d, r, said) = after(&[line]);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(gun(&d, "rocket launcher").base, 8, "{line}");
            assert_eq!(said, "Done. You have a rocket launcher on key 8.", "{line}");
        }
        let (d, r, _) = after(&["add a sniper rifle"]);
        assert!(r.whole && d.tuning.arsenal.find("sniper").is_some());
        let (d, _, said) = after(&["give me a laser on key 5"]);
        assert_eq!(gun(&d, "laser").count(WField::Slot), 5);
        assert_eq!(said, "Done. You have a laser on key 5.");
        let (d, r, _) = after(&["give me every weapon"]);
        assert!(r.whole);
        assert_eq!(names(&d).len(), arsenal::MOST_WEAPONS);
        let (d, _, _) = after(&["give me all weapons"]);
        assert_eq!(names(&d).len(), arsenal::MOST_WEAPONS);
        // Dropping.
        let (d, r, said) = after(&["give me a shotgun", "remove the shotgun"]);
        assert!(r.whole && d.tuning.arsenal.find("shotgun").is_none());
        assert_eq!(said, "Done. The shotgun is gone.");
        let (d, _, _) = after(&["give me a rifle", "drop the rifle"]);
        assert_eq!(names(&d), ["pistol", "artifact gun"]);
        for line in ["take my weapons away", "no weapons"] {
            let (d, r, _) = after(&["give me a shotgun", line]);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(names(&d), ["pistol"], "{line}");
        }
        let (d, _, _) = after(&["give me a shotgun", "only the sword"]);
        assert_eq!(names(&d), ["sword"]);
        // Drawing.
        for line in [
            "switch to the rocket launcher",
            "use the rocket launcher",
            "equip the rocket launcher",
            "take the rocket launcher",
        ] {
            let (d, r, said) = after(&["give me a rocket launcher", line]);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(
                d.tuning.arsenal.equipped_name(),
                "rocket launcher",
                "{line}"
            );
            assert_eq!(said, "Done. You hold the rocket launcher.", "{line}");
        }
        let (d, _, _) = after(&["give me a shotgun", "use the shotgun", "take the pistol"]);
        assert_eq!(d.tuning.arsenal.equipped_name(), "pistol");
        let (d, _, _) = after(&["next weapon"]);
        assert_eq!(d.tuning.arsenal.equipped_name(), "artifact gun");
        // A weapon not carried is answered.
        let (d, r, said) = after(&["use the shotgun"]);
        assert!(!r.whole && d.tuning.arsenal.equipped_name() == "pistol");
        assert_eq!(said, "You carry no shotgun. Say \"give me a shotgun\".");
        let (_, _, said) = after(&["make the shotgun fire 20 pellets"]);
        assert!(said.starts_with("You carry no shotgun"), "{said}");
    }

    /// Changes of a named weapon or the one in hand, each with its intended number.
    #[test]
    fn changes_of_a_weapon() {
        let check = |lines: &[&str], name: &str, f: WField, want: f32| {
            let (d, r, said) = after(lines);
            let line = lines.last().unwrap();
            assert!(r.whole, "{line}: {r:?}");
            let got = gun(&d, name).get(f);
            assert!(
                (got - want).abs() < 0.01,
                "{line}: {} is {got}, not {want} ({said})",
                f.def().id
            );
        };
        let p = |f: WField| arsenal::design(arsenal::PISTOL, f);
        check(
            &["make the pistol automatic"],
            "pistol",
            WField::Automatic,
            1.0,
        );
        check(&["pistol with 50 rounds"], "pistol", WField::Magazine, 50.0);
        check(&["a magazine of 100"], "pistol", WField::Magazine, 100.0);
        check(
            &["my gun holds 30 rounds"],
            "pistol",
            WField::Magazine,
            30.0,
        );
        let shotgun = ["give me a shotgun"];
        check(
            &[shotgun[0], "make the shotgun fire 20 pellets"],
            "shotgun",
            WField::Pellets,
            20.0,
        );
        let rifle = arsenal::design(3, WField::Damage);
        check(
            &["give me a rifle", "double the rifle damage"],
            "rifle",
            WField::Damage,
            rifle * 2.0,
        );
        check(
            &["give me a sniper rifle", "set the sniper damage to 500"],
            "sniper",
            WField::Damage,
            500.0,
        );
        check(
            &["faster fire rate"],
            "pistol",
            WField::Rate,
            p(WField::Rate) * STEP,
        );
        check(
            &["fire twice as fast"],
            "pistol",
            WField::Rate,
            p(WField::Rate) * 2.0,
        );
        check(
            &["make my gun slower"],
            "pistol",
            WField::Rate,
            p(WField::Rate) / STEP,
        );
        check(&["no reload"], "pistol", WField::Reload, 0.0);
        check(&["instant reload"], "pistol", WField::Reload, 0.0);
        check(&["reload in half a second"], "pistol", WField::Reload, 0.5);
        check(
            &[
                "give me every weapon",
                "give the minigun a magazine of 20 and make it reload in half a second",
            ],
            "minigun",
            WField::Reload,
            0.5,
        );
        check(
            &["faster reload"],
            "pistol",
            WField::Reload,
            p(WField::Reload) / STEP,
        );
        check(&["no recoil"], "pistol", WField::Recoil, 0.0);
        check(&["no spread"], "pistol", WField::Spread, 0.0);
        check(
            &["make my gun perfectly accurate"],
            "pistol",
            WField::Spread,
            0.0,
        );
        check(&["more spread"], "pistol", WField::Spread, STEP);
        check(
            &["longer range for my gun"],
            "pistol",
            WField::Range,
            p(WField::Range) * STEP,
        );
        check(&["burst of three"], "pistol", WField::Burst, 3.0);
        check(
            &["longer range"],
            "pistol",
            WField::Range,
            p(WField::Range) * STEP,
        );
        check(&["three barrels"], "pistol", WField::Barrels, 3.0);
        check(&["a longer barrel"], "pistol", WField::Length, STEP);
        check(&["put a scope on the pistol"], "pistol", WField::Scope, 4.0);
        check(
            &["make my gun red and put a scope on it"],
            "pistol",
            WField::Scope,
            4.0,
        );
        check(
            &["make the pistol red and give it a scope"],
            "pistol",
            WField::Scope,
            4.0,
        );
        check(&["a quieter pistol"], "pistol", WField::Volume, 0.5);
        check(&["make the pistol silent"], "pistol", WField::Volume, 0.0);
        check(
            &["make my gun kill with one shot"],
            "pistol",
            WField::Kills,
            1.0,
        );
        check(
            &["bullets go through creatures"],
            "pistol",
            WField::Pierce,
            5.0,
        );
        check(
            &["give me a minigun", "endless ammo for the minigun"],
            "minigun",
            WField::Reserve,
            -1.0,
        );
        check(
            &["give me a rifle", "explosive bullets for the rifle"],
            "rifle",
            WField::Blast,
            EXPLOSIVE.0,
        );
        let rocket = arsenal::design(8, WField::Blast);
        check(
            &[
                "give me a rocket launcher",
                "bigger explosions for the rocket launcher",
            ],
            "rocket launcher",
            WField::Blast,
            rocket * STEP,
        );
        check(
            &[
                "give me a rocket launcher",
                "rockets that follow the creatures",
            ],
            "rocket launcher",
            WField::Homing,
            1.0,
        );
        let speed = arsenal::design(8, WField::Speed);
        check(
            &["give me a rocket launcher", "faster rockets"],
            "rocket launcher",
            WField::Speed,
            speed * STEP,
        );
        check(
            &["give me a grenade launcher", "bouncing grenades"],
            "grenade launcher",
            WField::Bounces,
            arsenal::design(9, WField::Bounces).max(3.0),
        );
        // Kinds, colours, effects.
        let (d, r, _) = after(&["my gun shoots grenades"]);
        assert!(r.whole, "{r:?}");
        let p = gun(&d, "pistol");
        assert_eq!(p.shot, Shot::Grenade);
        assert!(p.get(WField::Blast) > 0.0 && p.get(WField::Gravity) > 0.0);
        let (d, _, _) = after(&["my gun shoots lasers"]);
        assert_eq!(gun(&d, "pistol").shot, Shot::Beam);
        let (d, r, said) = after(&["make the pistol red"]);
        assert!(r.whole);
        assert_eq!(gun(&d, "pistol").color, look_color("red").unwrap().1);
        assert_eq!(said, "Done. The pistol is red.");
        let (d, _, _) = after(&["give me a laser", "glowing blue laser"]);
        assert_eq!(gun(&d, "laser").glow, look_color("blue").unwrap().1);
        let (d, _, said) = after(&["my gun makes them my friends"]);
        assert_eq!(gun(&d, "pistol").effect, Effect::Befriend, "{said}");
        assert_eq!(gun(&d, "pistol").get(WField::Damage), 0.0);
        let (d, _, _) = after(&["my gun shrinks creatures"]);
        assert_eq!(gun(&d, "pistol").effect, Effect::Shrink);
        for (line, name) in [
            ("a gun that makes creatures friendly", "friend ray"),
            ("shrink ray", "shrink ray"),
            ("growth ray", "growth ray"),
            ("a gun that pushes things away", "push gun"),
            ("healing gun", "healing gun"),
        ] {
            let (d, r, _) = after(&[line]);
            assert!(r.whole, "{line}: {r:?}");
            assert!(
                d.tuning.arsenal.find(name).is_some(),
                "{line}: {:?}",
                names(&d)
            );
        }
        // Several changes in one sentence.
        let (_, _, said) = after(&["make the pistol automatic with 50 rounds"]);
        assert_eq!(said, "Done. The pistol is automatic and holds 50 rounds.");
        let (_, _, said) = after(&["give me a rifle", "explosive bullets for the rifle"]);
        assert_eq!(said, "Done. The rifle's bullets explode.");
    }

    /// Weapons made by name, renamed, reset; the other players' weapon; a line that does nothing.
    #[test]
    fn named_reset_and_rivals() {
        let (d, r, said) = after(&[
            "create a gun called shredder: a minigun with explosive bullets and three barrels",
        ]);
        assert!(r.whole, "{r:?}");
        let s = gun(&d, "shredder");
        assert_eq!(arsenal::preset_name(s.base), "minigun");
        assert_eq!(s.count(WField::Barrels), 3);
        assert!(s.get(WField::Blast) > 0.0);
        assert!(
            said.starts_with("Done. New weapon: shredder, on key"),
            "{said}"
        );
        let (d, r, _) = after(&["add a weapon called peacemaker, a friend ray with a scope"]);
        assert!(r.whole, "{r:?}");
        let p = gun(&d, "peacemaker");
        assert_eq!(p.effect, Effect::Befriend);
        assert!(p.get(WField::Scope) > 0.0);
        let (d, r, said) = after(&["rename the pistol to old faithful"]);
        assert!(r.whole, "{r:?}");
        assert!(d.tuning.arsenal.find("old faithful").is_some(), "{said}");
        let (d, r, _) = after(&["make the pistol automatic", "reset the pistol"]);
        assert!(r.whole && gun(&d, "pistol").designed());
        let (d, _, _) = after(&[
            "give me a shotgun",
            "make the shotgun fire 20 pellets",
            "make the shotgun normal again",
        ]);
        assert!(gun(&d, "shotgun").designed());
        for line in ["normal weapons", "reset my weapons"] {
            let (d, r, _) = after(&["give me a shotgun", "make the pistol automatic", line]);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(names(&d), ["pistol", "artifact gun"], "{line}");
            assert!(gun(&d, "pistol").designed(), "{line}");
            assert_eq!(d.tuning.arsenal.equipped_name(), "pistol", "{line}");
        }
        for (line, want) in [
            ("give the other players shotguns", Some("shotgun")),
            ("the players have rocket launchers", Some("rocket launcher")),
        ] {
            let (d, r, _) = after(&[line]);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(d.tuning.arsenal.rival_name(), want, "{line}");
        }
        let (d, _, _) = after(&[
            "give the other players shotguns",
            "players use pistols again",
        ]);
        assert_eq!(d.tuning.arsenal.rival_name(), None);
    }

    /// Words other rules share keep their meaning; questions, remarks and negations change no weapon.
    #[test]
    fn shared_words_keep_their_meaning() {
        let t = Tuning::default();
        let weapons = |r: &Reading| {
            r.commands.iter().any(|c| {
                matches!(c, Command::Patch(doc) if doc.get("weapons").is_some()
                    || doc.get("equipped").is_some() || doc.get("rival_weapon").is_some())
            })
        };
        for line in [
            "give me five spiders",
            "give me 5 artifacts",
            "make the spiders friendly",
            "drop a bomb there",
            "explosive bullets",
            "my bullets explode",
            "infinite ammo",
            "bigger explosions",
            "make the dogs faster",
            "make me faster",
            "make the buildings stronger",
            "make the trees red",
            "heal me",
            "make it night",
            "how do I get a shotgun?",
            "is the shotgun automatic?",
            "the shotgun is too weak",
            "don't give me a shotgun",
            "give the dogs a sword",
        ] {
            let r = read(line, &t);
            assert!(!weapons(&r), "{line}: {r:?}");
        }
        let r = read("give me five spiders", &t);
        assert!(
            r.commands
                .iter()
                .any(|c| matches!(c, Command::Act(Action::Spawn { .. }))),
            "{r:?}"
        );
        assert_eq!(
            read("give me 5 artifacts", &t).commands,
            [Command::GiveArtifacts(5)]
        );
        // Two wishes in one line: each part its own.
        let (d, r, _) = after(&["give me a shotgun and make the dogs faster"]);
        assert!(r.whole, "{r:?}");
        assert!(d.tuning.arsenal.find("shotgun").is_some());
        let dogs = read("make the dogs faster", &t).commands;
        assert!(dogs.iter().all(|c| r.commands.contains(c)), "{r:?}");
        let (d, r, _) = after(&["give me a laser on key 5 and make it red"]);
        assert!(r.whole, "{r:?}");
        assert_eq!(gun(&d, "laser").glow, look_color("red").unwrap().1);
        // A part the rules do not read is named, and an unread first word does nothing.
        let (d, r, _) = after(&["make the pistol dance"]);
        assert!(!r.whole && r.rest.contains(&"dance".to_string()), "{r:?}");
        assert!(gun(&d, "pistol").designed());
    }

    /// The agent's answers about weapons, realistic and sloppy, checked on the arsenal they make.
    #[test]
    fn agent_answers_about_weapons() {
        let answer = |d: &mut Design, text: &str| {
            let (cmds, sentence) = super::super::agent_reply(text);
            let mut said = Vec::new();
            for c in &cmds {
                if let Command::Patch(doc) = c {
                    said.push(game::apply(doc, &mut d.parts()).confirm());
                }
            }
            (sentence, said.join(" "))
        };
        let mut d = Design::default();
        let (sentence, said) = answer(
            &mut d,
            "Sure! {\"say\": \"Here is your shredder.\", \"weapons\": [{\"name\": \"shredder\", \"base\": \"minigun\", \"color\": \"red\", \"blast\": 2, \"barrels\": 3}], \"equipped\": \"shredder\"}",
        );
        assert_eq!(sentence.as_deref(), Some("Here is your shredder."));
        let s = gun(&d, "shredder");
        assert_eq!((s.base, s.count(WField::Barrels)), (5, 3));
        assert_eq!(d.tuning.arsenal.equipped_name(), "shredder");
        assert!(
            said.to_lowercase().contains("new weapon: shredder"),
            "{said}"
        );
        // Numbers as strings, other words for the fields, no base, an unknown field.
        let mut d = Design::default();
        let (_, said) = answer(
            &mut d,
            r#"{"weapons": [{"name": "pistol", "automatic": "true", "rounds": "50", "fire_rate": "8", "explosive": true, "sparkles": 3}]}"#,
        );
        let p = gun(&d, "pistol");
        assert!(p.on(WField::Automatic));
        assert_eq!(p.count(WField::Magazine), 50);
        assert_eq!(p.get(WField::Rate), 8.0);
        assert_eq!(p.get(WField::Blast), EXPLOSIVE.0);
        assert!(said.contains("sparkles"), "{said}");
        for key in ["ammo", "clip", "magazine"] {
            let mut d = Design::default();
            answer(
                &mut d,
                &format!(r#"{{"weapons": [{{"name": "pistol", "{key}": 30}}]}}"#),
            );
            assert_eq!(gun(&d, "pistol").count(WField::Magazine), 30, "{key}");
        }
        // A new weapon with no base: its name's preset, else the pistol.
        let mut d = Design::default();
        answer(
            &mut d,
            r#"{"weapons": [{"name": "laser"}, {"name": "zapper", "kind": "beam"}]}"#,
        );
        assert_eq!(gun(&d, "laser").shot, Shot::Beam);
        assert_eq!(gun(&d, "zapper").shot, Shot::Beam);
        // One item instead of a list, the other players' weapon, a removal.
        let mut d = Design::default();
        answer(
            &mut d,
            r#"{"weapons": {"name": "shotgun"}, "rival_weapon": "shotgun"}"#,
        );
        assert!(d.tuning.arsenal.find("shotgun").is_some());
        assert_eq!(d.tuning.arsenal.rival_name(), Some("shotgun"));
        answer(
            &mut d,
            r#"{"weapons": [{"name": "shotgun", "remove": true}]}"#,
        );
        assert!(d.tuning.arsenal.find("shotgun").is_none());
    }

    /// The prompt of a weapon wish carries every field, the presets, the carried weapons, the one in hand and
    /// examples, under 9800 characters; a prompt about something else carries none of it.
    #[test]
    fn agent_prompt_about_weapons() {
        let mut d = Design::default();
        let games = game::Games::at(std::env::temp_dir().join("ggtestbim-no-games"));
        let prompt = super::super::agent_prompt(
            &d.parts(),
            &games,
            "make my gun shoot glowing green rockets that follow the creatures",
        );
        for f in WField::ALL {
            assert!(
                prompt.contains(&format!("\n{}: ", f.def().id)),
                "{}",
                f.def().id
            );
        }
        for b in 0..arsenal::preset_count() {
            assert!(
                prompt.contains(arsenal::preset_name(b)),
                "{}",
                arsenal::preset_name(b)
            );
        }
        for part in [
            "Weapons now: ",
            "in hand: pistol",
            "Examples: a new weapon",
            "\"equipped\"",
        ] {
            assert!(prompt.contains(part), "{part}");
        }
        assert!(prompt.len() < 9800, "{} characters", prompt.len());
        let named =
            "create a gun called shredder: a minigun with exploding bullets and three barrels";
        let prompt = super::super::agent_prompt(&d.parts(), &games, named);
        assert!(prompt.len() < 9800, "{} characters", prompt.len());
        let slugs = "make the shotgun shoot slugs that go through walls";
        let prompt = super::super::agent_prompt(&d.parts(), &games, slugs);
        assert!(prompt.len() < 9800, "{} characters", prompt.len());
        assert!(!prompt.contains("leg_length") && !prompt.contains("Groups:"));
        let other = super::super::agent_prompt(&d.parts(), &games, "make the dogs purple");
        assert!(!other.contains("Weapons now: "));
    }

    /// What the review of step 5 found read wrongly: a part taken off a weapon never drops the weapon, "take
    /// ... off" takes it off, the old "pistol damage" setting, bounces, others given a weapon, a draw of a
    /// weapon not carried, a key by number, a name before "from", confirmations of a give line, "an smg".
    #[test]
    fn weapon_wordings_after_review() {
        // Taking a part off: the weapon stays, the part goes.
        let (d, r, said) = after(&[
            "put a scope on the pistol",
            "remove the scope from the pistol",
        ]);
        assert_eq!(names(&d), ["pistol", "artifact gun"], "{r:?}");
        assert_eq!(gun(&d, "pistol").get(WField::Scope), 0.0, "{said}");
        let (d, r, said) = after(&["put a scope on the pistol", "take the scope off my gun"]);
        assert_eq!(gun(&d, "pistol").get(WField::Scope), 0.0, "{r:?} {said}");
        let (d, _, _) = after(&[
            "give me a rocket launcher",
            "make the rocket launcher homing",
            "remove the homing from the rocket launcher",
        ]);
        let rl = gun(&d, "rocket launcher");
        assert_eq!(rl.get(WField::Homing), 0.0);
        let (d, r, said) = after(&[
            "give me a rifle",
            "explosive bullets for the rifle",
            "take the explosive bullets off the rifle",
        ]);
        assert_eq!(gun(&d, "rifle").get(WField::Blast), 0.0, "{r:?} {said}");
        let (d, r, _) = after(&["remove the silencer from the pistol"]);
        assert_eq!(names(&d), ["pistol", "artifact gun"], "{r:?}");
        // A part that cannot go is not read, and nothing is dropped.
        let (d, r, _) = after(&["remove the colour from the pistol"]);
        assert_eq!(names(&d), ["pistol", "artifact gun"], "{r:?}");
        assert!(!r.whole);
        // Dropping a weapon still drops it.
        let (d, _, said) = after(&["give me a shotgun", "get rid of the shotgun"]);
        assert!(d.tuning.arsenal.find("shotgun").is_none(), "{said}");
        // The old setting "pistol damage" keeps its meaning; hit points are the pistol's own.
        let mut d = Design::default();
        let r = read("set pistol damage to 2", &d.tuning);
        carry_on(&r.commands, &mut d.parts());
        assert_eq!(d.tuning.get(Knob::PistolDamage), 2.0, "{r:?}");
        assert!(r.whole, "{r:?}");
        assert_eq!(
            gun(&d, "pistol").get(WField::Damage),
            WeaponDef::preset(arsenal::PISTOL).get(WField::Damage)
        );
        let (d, _, _) = after(&["set the pistol damage to 40"]);
        assert_eq!(gun(&d, "pistol").get(WField::Damage), 40.0);
        assert_eq!(d.tuning.get(Knob::PistolDamage), 1.0);
        // The barrel is the weapon's, never a creature's body.
        let (d, r, said) = after(&["make the barrel longer"]);
        let pistol = WeaponDef::preset(arsenal::PISTOL);
        assert!(
            gun(&d, "pistol").get(WField::Length) > pistol.get(WField::Length),
            "{r:?} {said}"
        );
        assert_eq!(d.tuning.kinds(), Design::default().tuning.kinds());
        // Bounces more.
        let (d, _, said) = after(&[
            "give me a grenade launcher",
            "make the grenades bounce more",
        ]);
        let before =
            WeaponDef::preset(arsenal::from_word("grenade launcher").unwrap()).get(WField::Bounces);
        assert!(
            gun(&d, "grenade launcher").get(WField::Bounces) > before,
            "{said}"
        );
        // A weapon for others is no give of the player's own.
        let (d, r, _) = after(&["give the enemies rocket launchers"]);
        assert!(d.tuning.arsenal.find("rocket launcher").is_none() && !r.whole);
        // Picking up one not carried gets it; a key by number draws.
        let (d, _, said) = after(&["pick up a machine gun"]);
        assert!(d.tuning.arsenal.find("minigun").is_some(), "{said}");
        let (d, _, said) = after(&["give me a shotgun", "weapon 2"]);
        assert_eq!(d.tuning.arsenal.equipped_name(), "artifact gun", "{said}");
        let (d, _, _) = after(&["gimme a minigun"]);
        assert!(d.tuning.arsenal.find("minigun").is_some());
        let (d, _, _) = after(&["give me a lazer"]);
        assert!(d.tuning.arsenal.find("laser").is_some());
        // The name stops before "from".
        let (d, _, said) = after(&["make a weapon named bob from a shotgun"]);
        assert_eq!(
            gun(&d, "bob").base,
            arsenal::from_word("shotgun").unwrap(),
            "{said}"
        );
        // A give line says what else it changed.
        let (_, _, said) = after(&["give me a sniper rifle with fifty rounds"]);
        assert!(said.contains("50 rounds"), "{said}");
        let (_, _, said) = after(&["give me a red shotgun"]);
        assert!(said.contains("red"), "{said}");
        let (_, _, said) = after(&["i want an uzi"]);
        assert!(said.contains("an smg"), "{said}");
    }

    /// The arsenal by patches: "my gun" is the weapon in hand, the hand stays when a pistol comes back, the
    /// other players' weapon follows a rename and a drop, a field set back to the design after a new kind or
    /// effect is saved and loaded.
    #[test]
    fn arsenal_patches_after_review() {
        let apply =
            |d: &mut Design, v: serde_json::Value| game::apply(&v, &mut d.parts()).confirm();
        let mut d = Design::default();
        apply(
            &mut d,
            json!({"weapons": [{"name": "my gun", "damage": 99}]}),
        );
        assert_eq!(names(&d), ["pistol", "artifact gun"]);
        assert_eq!(gun(&d, "pistol").get(WField::Damage), 99.0);
        // The hand stays.
        let mut d = Design::default();
        apply(
            &mut d,
            json!({"weapons": {"replace": true, "weapons": [{"name": "shotgun"}]}}),
        );
        assert_eq!(d.tuning.arsenal.equipped_name(), "shotgun");
        apply(&mut d, json!({"weapons": [{"name": "pistol"}]}));
        assert_eq!(d.tuning.arsenal.equipped_name(), "shotgun");
        // The other players' weapon follows.
        let mut d = Design::default();
        apply(
            &mut d,
            json!({"weapons": [{"name": "shredder", "base": "minigun"}], "rival_weapon": "shredder"}),
        );
        apply(
            &mut d,
            json!({"weapons": [{"name": "shredder", "rename": "bob"}]}),
        );
        assert_eq!(d.tuning.arsenal.rival_name(), Some("bob"));
        apply(
            &mut d,
            json!({"weapons": [{"name": "bob", "remove": true}]}),
        );
        assert_eq!(d.tuning.arsenal.rival_name(), Some("minigun"));
        // Save and load keep a number set back to the design after a new kind.
        let mut d = Design::default();
        apply(
            &mut d,
            json!({"weapons": [{"name": "pistol", "kind": "grenade"}]}),
        );
        assert!(gun(&d, "pistol").get(WField::Bounces) > 0.0);
        apply(
            &mut d,
            json!({"weapons": [{"name": "pistol", "bounces": 0}]}),
        );
        let doc = game::document(&d.parts(), false);
        let mut e = Design::default();
        game::apply(&doc, &mut e.parts());
        assert_eq!(gun(&e, "pistol").get(WField::Bounces), 0.0, "{doc}");
        assert_eq!(gun(&e, "pistol"), gun(&d, "pistol"));
    }

    /// What the final review found: size words said of the shots or of how they explode are the blast, not
    /// the gun's model; "zoom in" / "zoom out" put no scope on; a renamed weapon is still its preset's.
    #[test]
    fn final_review_weapon_lines() {
        let rocket = arsenal::design(8, WField::Blast);
        for line in [
            "make the rockets bigger",
            "make the rockets explode bigger",
            "bigger rockets",
        ] {
            let (d, r, said) = after(&["give me a rocket launcher", line]);
            let gun = gun(&d, "rocket launcher");
            assert_eq!(
                gun.get(WField::Blast),
                rocket * STEP,
                "{line}: {r:?} {said}"
            );
            assert_eq!(
                gun.get(WField::Length),
                arsenal::design(8, WField::Length),
                "{line}"
            );
            assert!(r.whole, "{line}: {r:?}");
        }
        // The gun itself still grows when it is named.
        let (d, _, _) = after(&[
            "give me a rocket launcher",
            "make the rocket launcher bigger",
        ]);
        assert!(
            gun(&d, "rocket launcher").get(WField::Length) > arsenal::design(8, WField::Length)
        );
        for line in ["zoom out", "zoom in"] {
            let (d, r, said) = after(&[line]);
            assert_eq!(
                gun(&d, "pistol").get(WField::Scope),
                0.0,
                "{line}: {r:?} {said}"
            );
        }
        // After a rename the pistol is the renamed one: changed, not got again.
        let (d, r, said) = after(&["rename the pistol to old faithful", "a quieter pistol"]);
        assert_eq!(names(&d), ["old faithful", "artifact gun"], "{r:?} {said}");
        assert_eq!(gun(&d, "old faithful").get(WField::Volume), 0.5, "{said}");
        // Asked for, another pistol comes.
        let (d, _, _) = after(&["rename the pistol to old faithful", "give me a pistol"]);
        assert_eq!(names(&d).len(), 3, "{}", d.tuning.arsenal.text());
    }
}
