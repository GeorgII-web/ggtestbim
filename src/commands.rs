//! Voice and text commands that change the game. A line counts as a command only with a trigger word
//! (`TRIGGERS`: make, set, more, no, give, turn, want, ...), so "how do dogs find me at night?" stays a question
//! while "make it night" acts.
//! Rules (`parse`, instant and offline) read simple commands: tree crown colour or trees still / changing
//! again, the time of day, any `Knob` of `Tuning` by an amount (`Change`: more / less, double / half, a number,
//! add, on / off, normal), the creatures' species ("turn the dogs into spiders"), fur and eye colour, size,
//! tame ("make the dogs friendly") and pets ("give me a pet"), heal, give artifacts, reset everything, and the
//! saved games (`game_op`: "save game as lava world", "save the game", "load game lava world", "open lava
//! world", "list games", "which games do I have", "delete game lava world", "new game"; the verb must lead the
//! line, so "how do I save a game?" stays a question).
//! The AI agent takes every other command and any compound wish (`is_compound`: "make the dogs giant pink
//! spiders"): it gets every setting with its meaning, range and current value (`agent_prompt`) and answers
//! with JSON naming the new values and a sentence for the player (`agent_reply` turns it into commands): names
//! in `set`, game operations (`save_game`, `load_game`, `delete_game`, `new_game`, `list_games`), and any
//! section of the game document (`game`) under its own key, which becomes a `Command::Patch`.

use bevy::prelude::*;

use crate::creatures::Species;
use crate::game::{self, Games, Parts};
use crate::tuning::{Knob, Unit};

/// A change the player asked for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Command {
    /// Paint every tree crown this colour (name, colour), or None: back to normal, changing at random.
    TreeColor(Option<(&'static str, Color)>),
    /// Trees stop changing (true) or change again (false).
    TreesStill(bool),
    /// Jump to this hour (name, hour).
    Time(&'static str, f32),
    /// Change a setting.
    Tune(Knob, Change),
    /// Change a fine parameter (`params`, by index).
    Param(usize, Change),
    /// Full health.
    Heal,
    /// This many artifacts more.
    GiveArtifacts(u32),
    /// Every setting back to normal.
    ResetAll,
    /// The creatures become this species.
    Species(Species),
    /// Fur colour of the creatures (name, colour), or None: natural.
    CreatureColor(Option<(&'static str, Color)>),
    /// Eye colour of the hostile creatures, or None: red as designed.
    EyeColor(Option<(&'static str, Color)>),
    /// Any change of the game document (`game::apply`): only the keys it has change.
    Patch(serde_json::Value),
    /// A saved game: save, load, delete, list, or a new game.
    Game(GameOp),
}

/// What to do with the saved games.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GameOp {
    /// Save the game under this name, or None: under the name it has.
    Save(Option<String>),
    /// Load the saved game of this name (said loosely).
    Load(String),
    /// Delete the saved game of this name.
    Delete(String),
    /// Name the saved games.
    List,
    /// Everything back to the design, the name forgotten.
    New,
}

/// How a setting changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    /// Times this factor.
    Mul(f32),
    /// To this value.
    Set(f32),
    /// Plus this much.
    Add(f32),
    On,
    Off,
    Normal,
}

/// Words that make a line a command (with a setting, a tree or a time word).
const TRIGGERS: [&str; 39] = [
    "want",
    "become",
    "transform",
    "bring",
    "spawn",
    "make",
    "set",
    "skip",
    "turn",
    "change",
    "switch",
    "paint",
    "color",
    "colour",
    "go",
    "stop",
    "freeze",
    "start",
    "let",
    "more",
    "less",
    "fewer",
    "no",
    "give",
    "heal",
    "double",
    "half",
    "triple",
    "disable",
    "enable",
    "increase",
    "decrease",
    "reset",
    "remove",
    "add",
    "low",
    "high",
    "infinite",
    "unlimited",
];
/// Words that make a line a command about saved games, unless it asks ("how do I save a game?").
const GAME_TRIGGERS: [&str; 5] = ["save", "load", "delete", "erase", "store"];
/// First words of a question.
const ASKS: [&str; 15] = [
    "how", "why", "what", "when", "where", "who", "which", "is", "are", "do", "does", "did",
    "should", "was", "were",
];
/// Polite and filler words that may stand before a game operation's verb ("can you save...", "I want to...").
const LEAD: [&str; 27] = [
    "please", "can", "could", "would", "will", "you", "i", "we", "want", "wanna", "need", "to",
    "like", "d", "let", "lets", "s", "us", "me", "now", "ok", "okay", "hey", "watch", "and",
    "then", "just",
];
/// Words that may stand between them and "new game" ("start a new game").
const BEFORE_NEW: [&str; 8] = [
    "start", "begin", "create", "make", "play", "a", "the", "another",
];
const TREES: [&str; 6] = ["tree", "trees", "leaves", "forest", "crown", "crowns"];
const COLORS: [(&str, &str, (f32, f32, f32)); 16] = [
    ("red", "red", (0.85, 0.12, 0.1)),
    ("crimson", "red", (0.85, 0.12, 0.1)),
    ("blue", "blue", (0.15, 0.3, 0.9)),
    ("green", "green", (0.32, 0.56, 0.26)),
    ("yellow", "yellow", (0.95, 0.85, 0.15)),
    ("gold", "gold", (0.9, 0.7, 0.15)),
    ("orange", "orange", (0.95, 0.5, 0.1)),
    ("purple", "purple", (0.55, 0.2, 0.75)),
    ("violet", "purple", (0.55, 0.2, 0.75)),
    ("pink", "pink", (0.95, 0.45, 0.7)),
    ("white", "white", (0.92, 0.92, 0.92)),
    ("black", "black", (0.05, 0.05, 0.05)),
    ("grey", "grey", (0.45, 0.45, 0.45)),
    ("gray", "grey", (0.45, 0.45, 0.45)),
    ("brown", "brown", (0.45, 0.28, 0.12)),
    ("cyan", "cyan", (0.1, 0.8, 0.85)),
];
const TIMES: [(&str, &str, f32); 12] = [
    ("midnight", "midnight", 0.0),
    ("night", "night", 22.0),
    ("dawn", "dawn", 6.0),
    ("sunrise", "dawn", 6.0),
    ("morning", "morning", 7.5),
    ("noon", "noon", 12.0),
    ("midday", "noon", 12.0),
    ("day", "day", 10.0),
    ("afternoon", "afternoon", 15.0),
    ("evening", "evening", 18.5),
    ("dusk", "dusk", 18.0),
    ("sunset", "dusk", 18.0),
];

const DOG: [&str; 6] = ["dog", "dogs", "pack", "packs", "hound", "hounds"];
/// Words for the creatures besides the species names.
const CREATURE: [&str; 13] = [
    "they",
    "their",
    "creature",
    "creatures",
    "monster",
    "monsters",
    "animal",
    "animals",
    "beast",
    "beasts",
    "enemy",
    "enemies",
    "them",
];
/// Other players (`rivals`); "player" alone is the player.
const RIVAL: [&str; 12] = [
    "rival",
    "rivals",
    "players",
    "opponents",
    "soldiers",
    "gunmen",
    "shooters",
    "bots",
    "humans",
    "people",
    "mercenaries",
    "others",
];
const PET: [&str; 6] = ["pet", "pets", "companion", "companions", "buddy", "buddies"];
const FRIENDLY: [&str; 8] = [
    "friendly", "friend", "friends", "tame", "peaceful", "calm", "nice", "kind",
];
const HOSTILE: [&str; 6] = ["hostile", "wild", "aggressive", "angry", "evil", "mean"];
const BIG: [&str; 7] = [
    "giant", "huge", "enormous", "big", "bigger", "larger", "large",
];
const SMALL: [&str; 6] = ["tiny", "small", "smaller", "little", "mini", "miniature"];
const STRANGER: [&str; 6] = [
    "stranger",
    "strangers",
    "watcher",
    "watchers",
    "people",
    "men",
];
const SPEED: [&str; 9] = [
    "fast", "faster", "slow", "slower", "speed", "quick", "quicker", "run", "running",
];
const BITE: [&str; 11] = [
    "bite",
    "bites",
    "damage",
    "strong",
    "stronger",
    "weak",
    "weaker",
    "harmless",
    "deadly",
    "dangerous",
    "danger",
];
const UP: [&str; 22] = [
    "more", "faster", "higher", "stronger", "bigger", "increase", "up", "longer", "farther",
    "further", "quicker", "deadly", "high", "extra", "smarter", "cleverer", "tougher", "another",
    "taller", "deeper", "denser", "tall",
];
const DOWN: [&str; 18] = [
    "less",
    "fewer",
    "slower",
    "lower",
    "weaker",
    "smaller",
    "decrease",
    "down",
    "shorter",
    "closer",
    "low",
    "little",
    "dumber",
    "stupider",
    "softer",
    "shallower",
    "flatter",
    "sparser",
];
const OFF: [&str; 10] = [
    "off", "no", "disable", "none", "without", "remove", "harmless", "zero", "silent", "quiet",
];
const ON: [&str; 6] = [
    "on",
    "enable",
    "infinite",
    "unlimited",
    "activate",
    "endless",
];
const NORMAL: [&str; 4] = ["normal", "default", "reset", "usual"];
const NUMBERS: [(&str, f32); 10] = [
    ("one", 1.0),
    ("two", 2.0),
    ("three", 3.0),
    ("four", 4.0),
    ("five", 5.0),
    ("six", 6.0),
    ("seven", 7.0),
    ("eight", 8.0),
    ("nine", 9.0),
    ("ten", 10.0),
];

/// The words of a line, lower case.
fn words(line: &str) -> Vec<String> {
    line.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The words of a line as typed (case kept), split like `words`.
fn raw_words(line: &str) -> Vec<&str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether the line is meant as a command: it has a trigger word or is a game operation. A question about
/// saved games ("how do I save a game?", "how do I start a new game?") is none.
pub(crate) fn is_command_like(line: &str) -> bool {
    if game_op(line).is_some() {
        return true;
    }
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let about_games = has(&GAME_TRIGGERS)
        || has(&["saved", "games"])
        || w.windows(2).any(|p| p[0] == "new" && p[1] == "game");
    if about_games && w.first().is_some_and(|x| ASKS.contains(&x.as_str())) {
        return false;
    }
    has(&TRIGGERS) || has(&GAME_TRIGGERS)
}

/// The game operation a line asks for: "save game as lava world", "save this as lava world", "save the game"
/// (under its name), "load game lava world", "open lava world", "list games", "which games do I have", "delete
/// game lava world", "new game". The verb must lead the line (after polite words), so questions stay
/// questions and older commands keep their meaning; a name is taken as typed.
fn game_op(line: &str) -> Option<GameOp> {
    let raw = raw_words(line);
    let w: Vec<String> = raw.iter().map(|x| x.to_lowercase()).collect();
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let has = |list: &[&str]| (0..w.len()).any(|i| is(i, list));
    let verb = (0..w.len()).find(|i| !is(*i, &LEAD))?;
    if has(&["games", "saves"])
        && (is(verb, &["list", "show", "tell", "name"])
            || (is(0, &["which", "what"])
                && has(&["have", "saved", "there", "are", "exist", "got"])))
    {
        return Some(GameOp::List);
    }
    if let Some(i) = (verb..w.len()).find(|i| is(*i, &["new", "fresh"]) && is(i + 1, &["game"]))
        && (verb..i).all(|j| is(j, &BEFORE_NEW))
    {
        return Some(GameOp::New);
    }
    // Where the line ends without its thanks.
    let mut end = w.len();
    while end > verb + 1 && is(end - 1, &["please", "thanks"]) {
        end -= 1;
    }
    if end > verb + 2 && is(end - 2, &["thank"]) && is(end - 1, &["you"]) {
        end -= 2;
    }
    let rest = verb + 1;
    // The words `from..to` as typed: a name (None when there are none).
    let named = |from: usize, to: usize| {
        (from < to).then(|| {
            let at = |word: &str| word.as_ptr() as usize - line.as_ptr() as usize;
            line[at(raw[from])..at(raw[to - 1]) + raw[to - 1].len()].to_string()
        })
    };
    // The place after the first of these words; the first place that is none of these words.
    let after = |list: &[&str]| (rest..end).find(|i| is(*i, list)).map(|i| i + 1);
    let skip = |list: &[&str]| (rest..end).find(|i| !is(*i, list)).unwrap_or(end);
    if is(verb, &["save", "store"]) {
        if let Some(from) = after(&["as", "called", "named"]) {
            return Some(GameOp::Save(named(from, end)));
        }
        // Without "as": a name only after a word for the game ("save game lava world"; not "save me").
        let from = skip(&[
            "the", "this", "that", "it", "my", "a", "game", "world", "current", "under", "with",
            "name",
        ]);
        let noun = (rest..from).any(|i| is(i, &["game", "world", "this", "that", "it"]));
        return match named(from, end) {
            None => Some(GameOp::Save(None)),
            Some(name) if noun => Some(GameOp::Save(Some(name))),
            Some(_) => None,
        };
    }
    if is(verb, &["load", "open"]) {
        let from = after(&["called", "named"])
            .unwrap_or_else(|| skip(&["the", "my", "a", "an", "game", "saved", "save", "old"]));
        // "open the lava world game".
        let to = if end > from + 1 && is(end - 1, &["game"]) {
            end - 1
        } else {
            end
        };
        return Some(GameOp::Load(named(from, to).unwrap_or_default()));
    }
    if is(verb, &["delete", "erase"]) {
        // Only with a word for the game: "delete game lava world", "delete the lava world game".
        let from = skip(&["the", "my", "a", "saved", "game", "save"]);
        let last = end > from + 1 && is(end - 1, &["game"]);
        let noun = last || (rest..from).any(|i| is(i, &["game", "save"]));
        let to = if last { end - 1 } else { end };
        return noun.then(|| GameOp::Delete(named(from, to).unwrap_or_default()));
    }
    None
}

/// A number in the line (digits or a word).
fn number(w: &[String]) -> Option<f32> {
    w.iter().find_map(|x| {
        x.parse::<f32>()
            .ok()
            .or_else(|| NUMBERS.iter().find(|n| n.0 == x).map(|n| n.1))
    })
}

/// The amount a line asks for: normal, double / triple / half, a number (`times` or `x`: a factor), on / off,
/// more / less.
pub(crate) fn change_in(line: &str) -> Option<Change> {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    if has(&NORMAL) {
        return Some(Change::Normal);
    }
    if has(&["double", "twice"]) {
        return Some(Change::Mul(2.0));
    }
    if has(&["triple"]) {
        return Some(Change::Mul(3.0));
    }
    if has(&["half"]) {
        return Some(Change::Mul(0.5));
    }
    if let Some(n) = number(&w) {
        return Some(if has(&["times", "x"]) {
            Change::Mul(n)
        } else {
            Change::Set(n)
        });
    }
    if has(&OFF) {
        return Some(Change::Off);
    }
    if has(&ON) {
        return Some(Change::On);
    }
    if has(&UP) {
        return Some(Change::Mul(1.5));
    }
    if has(&DOWN) {
        return Some(Change::Mul(1.0 / 1.5));
    }
    None
}

/// The creatures are named: a dog word, a creature word or a species.
fn creatures_named(w: &[String]) -> bool {
    w.iter().any(|x| {
        DOG.contains(&x.as_str())
            || CREATURE.contains(&x.as_str())
            || Species::from_word(x).is_some()
    })
}

/// The last species the line names, if any.
fn species_in(w: &[String]) -> Option<Species> {
    w.iter().rev().find_map(|x| Species::from_word(x))
}

/// A colour the line names (the first one).
fn color_in(w: &[String]) -> Option<(&'static str, Color)> {
    COLORS
        .iter()
        .find(|c| w.iter().any(|x| x == c.0))
        .map(|(_, name, (r, g, b))| (*name, Color::srgb(*r, *g, *b)))
}

/// The setting a line is about, by its words.
fn knob_in(w: &[String]) -> Option<Knob> {
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    if has(&PET) {
        return Some(Knob::Pets);
    }
    if has(&RIVAL) {
        return Some(
            if has(&[
                "team", "teams", "teamwork", "together", "squad", "squads", "surround", "gang",
            ]) {
                Knob::RivalTeam
            } else if has(&FRIENDLY) || has(&HOSTILE) || has(&["enemies", "enemy", "friends"]) {
                Knob::RivalEnemy
            } else if has(&["aim", "accurate", "accuracy", "sniper", "snipers", "miss"]) {
                Knob::RivalAim
            } else if has(&[
                "damage", "stronger", "weaker", "power", "powerful", "deadly", "deadlier",
            ]) {
                Knob::RivalDamage
            } else if has(&["health", "tough", "tougher", "hp", "armor", "armour"]) {
                Knob::RivalHealth
            } else if has(&SPEED) {
                Knob::RivalSpeed
            } else if has(&[
                "smart", "smarter", "clever", "cleverer", "dumb", "dumber", "stupid", "tactics",
            ]) {
                Knob::RivalSmart
            } else if has(&["rope", "ropes", "climb", "climbing"]) {
                Knob::RivalRopes
            } else if has(&["hide", "hiding", "hides", "night"]) {
                Knob::RivalHide
            } else {
                Knob::Rivals
            },
        );
    }
    if creatures_named(w) {
        if has(&["pack", "packs"]) && has(&["size", "bigger", "smaller", "larger"]) {
            return Some(Knob::PackSize);
        }
        if has(&FRIENDLY) || has(&HOSTILE) {
            return Some(Knob::Tame);
        }
        if has(&BIG) || has(&SMALL) {
            return Some(Knob::Size);
        }
        return Some(if has(&SPEED) {
            Knob::DogSpeed
        } else if has(&BITE) {
            Knob::DogBite
        } else if has(&["health", "tough", "tougher", "hp", "strength"]) {
            Knob::DogHealth
        } else if has(&["sight", "see", "vision", "blind"]) {
            Knob::DogSight
        } else if has(&["jump", "jumps", "leap", "leaps", "leaping", "jumping"]) {
            Knob::DogLeap
        } else if has(&[
            "smart", "smarter", "clever", "cleverer", "dumb", "dumber", "stupid",
        ]) {
            Knob::DogSmart
        } else if has(&["bark", "barks", "barking", "silent", "quiet", "loud"]) {
            Knob::Barking
        } else if has(&["chase", "chasing", "persistent", "follow"]) {
            Knob::DogChase
        } else {
            Knob::Dogs
        });
    }
    if has(&STRANGER) {
        return Some(Knob::Strangers);
    }
    // The city.
    if has(&["pit", "pits", "hole", "holes", "crater", "craters"]) {
        return Some(
            if has(&["deep", "deeper", "shallow", "shallower", "depth"]) {
                Knob::PitDepth
            } else {
                Knob::Pits
            },
        );
    }
    if has(&[
        "bridge",
        "bridges",
        "passage",
        "passages",
        "corridor",
        "corridors",
    ]) {
        return Some(Knob::Passages);
    }
    if has(&["hill", "hills", "terrain", "terraces", "flat", "flatter"]) {
        return Some(Knob::Hills);
    }
    if has(&["tower", "towers", "skyscraper", "skyscrapers"]) {
        return Some(if has(&["taller", "higher", "height", "tall"]) {
            Knob::BuildingHeight
        } else {
            Knob::Towers
        });
    }
    if has(&["wing", "wings", "shapes", "shaped"]) {
        return Some(Knob::Wings);
    }
    if has(&["building", "buildings", "house", "houses", "city"]) {
        return Some(
            if has(&[
                "taller", "higher", "height", "tall", "high", "low", "lower", "shorter",
            ]) {
                Knob::BuildingHeight
            } else {
                Knob::BuildingDensity
            },
        );
    }
    if has(&["god", "immortal", "invincible", "invulnerable"]) {
        return Some(Knob::God);
    }
    if has(&[
        "regen",
        "regenerate",
        "regeneration",
        "regrow",
        "recover",
        "recovery",
    ]) {
        return Some(Knob::Regen);
    }
    if has(&["pistol", "gun"]) && has(&["damage", "stronger", "weaker", "power", "powerful"]) {
        return Some(Knob::PistolDamage);
    }
    if has(&["ammo", "ammunition", "bullets"]) {
        return Some(Knob::Ammo);
    }
    if has(&["gravity"]) {
        return Some(Knob::Gravity);
    }
    if has(&["jump", "jumps", "jumping"]) {
        return Some(Knob::Jump);
    }
    if has(&["fog", "mist", "haze", "visibility"]) {
        return Some(Knob::Fog);
    }
    if has(&["stick", "sticks", "lightstick", "lightsticks", "glowstick"]) {
        return Some(Knob::Sticks);
    }
    if has(&["flashlight", "torch", "lamp"]) {
        return Some(Knob::Flashlight);
    }
    if has(&["time", "clock", "days"])
        && has(&[
            "speed", "fast", "faster", "slow", "slower", "stop", "pause", "freeze",
        ])
    {
        return Some(Knob::TimeSpeed);
    }
    if has(&["me", "i", "player", "my", "myself"]) && has(&SPEED) {
        return Some(Knob::RunSpeed);
    }
    None
}

/// The line asks for several things at once (species, colour, size, friendliness, pets, speed, bite...):
/// one for the AI agent, the rules would catch only one of them.
pub(crate) fn is_compound(line: &str) -> bool {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let other_species = w
        .iter()
        .any(|x| Species::from_word(x).is_some_and(|s| s != Species::Dog));
    let parts = [
        other_species,
        color_in(&w).is_some() && !has(&TREES),
        has(&BIG) || has(&SMALL),
        has(&FRIENDLY) || has(&HOSTILE),
        has(&PET),
        has(&SPEED),
        has(&BITE),
    ];
    parts.iter().filter(|p| **p).count() >= 2
}

/// The command in a line of speech or text, if the rules understand it.
pub(crate) fn parse(line: &str) -> Option<Command> {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    // Saved games first: a name may hold any words ("save game as normal game").
    if let Some(op) = game_op(line) {
        return Some(Command::Game(op));
    }
    if !is_command_like(line) {
        return None;
    }
    if has(&["reset", "normal", "default"]) && has(&["everything", "all", "game", "settings"]) {
        return Some(Command::ResetAll);
    }
    // A fine parameter named clearly ("set dogs chase speed to 12", "watchers flee 10") wins over the
    // coarse settings; a weaker match only when no setting fits (below).
    let param = crate::params::find(line);
    if let Some((i, score)) = param
        && score >= 2.5
        && let Some(c) = change_in(line)
    {
        return Some(Command::Param(i, c));
    }
    if has(&["heal", "medkit"]) || (has(&["full", "restore"]) && has(&["health"])) {
        return Some(Command::Heal);
    }
    if has(&["artifact", "artifacts"]) && has(&["give", "add", "more"]) {
        let n = number(&w).map_or(3, |n| n.clamp(1.0, 50.0) as u32);
        return Some(Command::GiveArtifacts(n));
    }
    if has(&TREES) {
        if has(&["stop", "freeze", "still"]) {
            return Some(Command::TreesStill(true));
        }
        if has(&["random", "normal", "natural", "original", "crazy"]) {
            return Some(Command::TreeColor(None));
        }
        if let Some(c) = color_in(&w) {
            return Some(Command::TreeColor(Some(c)));
        }
        if has(&["start", "again"]) {
            return Some(Command::TreesStill(false));
        }
        return None;
    }
    // Pets: a number of them, one more ("a pet", "another pet"), or none.
    if has(&PET) {
        let c = if has(&OFF) {
            Change::Off
        } else if let Some(n) = number(&w) {
            Change::Set(n)
        } else if has(&NORMAL) {
            Change::Normal
        } else {
            Change::Add(1.0)
        };
        return Some(Command::Tune(Knob::Pets, c));
    }
    // Other players friendly or hostile ("make the players friends", "all rivals enemies").
    if has(&RIVAL) && !has(&["team", "teamwork", "together", "squad", "surround"]) {
        if has(&FRIENDLY) {
            return Some(Command::Tune(Knob::RivalEnemy, Change::Off));
        }
        if has(&HOSTILE) || has(&["enemies", "enemy"]) {
            return Some(Command::Tune(Knob::RivalEnemy, Change::On));
        }
    }
    if creatures_named(&w) {
        // Colours: of the eyes, else of the fur ("natural" / "normal" brings the design back).
        let natural = has(&["natural", "normal", "original", "usual"]);
        if has(&["eye", "eyes"]) && (color_in(&w).is_some() || natural) {
            return Some(Command::EyeColor(color_in(&w)));
        }
        if let Some(c) = color_in(&w) {
            return Some(Command::CreatureColor(Some(c)));
        }
        if natural && has(&["color", "colour", "colors", "colours", "fur"]) {
            return Some(Command::CreatureColor(None));
        }
        if has(&FRIENDLY) {
            return Some(Command::Tune(Knob::Tame, Change::On));
        }
        if has(&HOSTILE) {
            return Some(Command::Tune(Knob::Tame, Change::Off));
        }
        if !(has(&["pack", "packs"]) && has(&["size", "bigger", "smaller", "larger"])) {
            if has(&["giant", "huge", "enormous"]) {
                return Some(Command::Tune(Knob::Size, Change::Mul(2.0)));
            }
            if has(&["tiny", "mini", "miniature"]) {
                return Some(Command::Tune(Knob::Size, Change::Mul(0.5)));
            }
        }
        // A species without an amount ("turn the dogs into spiders", "make them dogs again").
        if let Some(sp) = species_in(&w)
            && (sp != Species::Dog || has(&["back", "again", "into"]))
            && (change_in(line).is_none() || has(&["into", "become", "transform"]))
        {
            return Some(Command::Species(sp));
        }
    }
    if let Some(k) = knob_in(&w) {
        // Stopping time or barking, or a flat city, is 0; a switch named alone ("god mode", "infinite ammo") turns on.
        let change = if (matches!(k, Knob::TimeSpeed | Knob::Barking)
            && has(&["stop", "pause", "freeze"]))
            || (k == Knob::Hills && has(&["flat"]))
        {
            Some(Change::Off)
        } else if k == Knob::Size && has(&BIG) {
            Some(Change::Mul(1.5))
        } else if k == Knob::Size && has(&SMALL) {
            Some(Change::Mul(1.0 / 1.5))
        } else {
            change_in(line).or(k.is_switch().then_some(Change::On))
        };
        return change.map(|c| Command::Tune(k, c));
    }
    if let Some((i, _)) = param
        && let Some(c) = change_in(line)
    {
        return Some(Command::Param(i, c));
    }
    TIMES
        .iter()
        .find(|t| has(&[t.0]))
        .map(|(_, name, hour)| Command::Time(name, *hour))
}

/// The value a change gives a knob that is at `now`: a factor multiplies, a switch turns on or off, a share
/// moves by halves, a count by one.
pub(crate) fn changed(k: Knob, now: f32, c: Change) -> f32 {
    let unit = k.unit();
    match c {
        Change::Mul(f) if unit == Unit::Switch => f32::from(u8::from(f >= 1.0)),
        Change::Mul(f) if unit == Unit::Share => now + if f >= 1.0 { 0.5 } else { -0.5 },
        Change::Mul(f) if unit == Unit::Count => now + if f >= 1.0 { 1.0 } else { -1.0 },
        Change::Mul(f) => now.max(0.1) * f,
        Change::Set(v) => v,
        Change::Add(v) => now + v,
        Change::On if unit == Unit::Count => now.max(1.0),
        Change::On => 1.0,
        Change::Off => 0.0,
        Change::Normal => k.default_value(),
    }
}

/// The value a change gives fine parameter `i` that is at `now` (kept in its range by `params::set`).
pub(crate) fn param_changed(i: usize, now: f32, c: Change) -> f32 {
    let d = &crate::params::DEFS[i];
    match c {
        Change::Mul(f) => now * f,
        Change::Set(v) => v,
        Change::Add(v) => now + v,
        Change::On => d.default.max(1.0),
        Change::Off => d.lo,
        Change::Normal => d.default,
    }
}

/// The watch's answer to a command it carried out (`value`: the setting's new value, for a `Tune`).
pub(crate) fn confirm(c: &Command, value: f32) -> String {
    match c {
        Command::TreeColor(Some((name, _))) => format!("Done. Every tree is {name} now."),
        Command::TreeColor(None) => "Done. The trees are back to their strange ways.".into(),
        Command::TreesStill(true) => "Done. The trees hold still now.".into(),
        Command::TreesStill(false) => "Done. The trees start changing again.".into(),
        Command::Time(name, _) => format!("Done. Time jumps to {name}."),
        Command::Tune(Knob::Pets, _) if value == 0.0 => "Done. No pets now.".into(),
        Command::Tune(Knob::Pets, _) if value == 1.0 => {
            "Done. A pet is coming to you: green eyes, it fights for you.".into()
        }
        Command::Tune(Knob::Pets, _) => {
            format!("Done. {value:.0} pets follow you and fight for you.")
        }
        Command::Param(i, _) => format!(
            "Done. {} is {} now (normal {}).",
            crate::params::DEFS[*i].id.replace('_', " "),
            crate::params::short(value),
            crate::params::short(crate::params::DEFS[*i].default)
        ),
        Command::Tune(Knob::RivalEnemy, _) if value >= 1.0 => {
            "Done. Every other player is your enemy now.".into()
        }
        Command::Tune(Knob::RivalEnemy, _) if value == 0.0 => {
            "Done. Every other player is your friend now: blue jackets, they fight for you.".into()
        }
        Command::Tune(Knob::RivalEnemy, _) => format!(
            "Done. {:.0} percent of the other players are enemies.",
            value * 100.0
        ),
        Command::Tune(Knob::Tame, _) if value >= 1.0 => {
            "Done. Every creature is tame now: they leave you alone.".into()
        }
        Command::Tune(Knob::Tame, _) if value == 0.0 => {
            "Done. The creatures are wild again.".into()
        }
        Command::Tune(Knob::Tame, _) => format!(
            "Done. {:.0} percent of the creatures are tame.",
            value * 100.0
        ),
        Command::Tune(k, _) if k.is_switch() => {
            format!(
                "Done. {} is {}.",
                capital(k.label()),
                if value > 0.5 { "on" } else { "off" }
            )
        }
        Command::Tune(k, _) if value == 0.0 => format!("Done. {} is zero now.", capital(k.label())),
        Command::Tune(k, _) => format!(
            "Done. {} is at {value:.1} times normal.",
            capital(k.label())
        ),
        Command::Heal => "Done. You are fully healed.".into(),
        Command::GiveArtifacts(n) => format!("Done. {n} artifacts added."),
        Command::ResetAll => "Done. Everything is back to normal.".into(),
        Command::Species(s) => format!("Done. The creatures are {} now.", s.plural()),
        Command::CreatureColor(Some((name, _))) => format!("Done. The creatures are {name} now."),
        Command::CreatureColor(None) => "Done. The creatures have their natural colours.".into(),
        Command::EyeColor(Some((name, _))) => format!("Done. Their eyes glow {name}."),
        Command::EyeColor(None) => "Done. Their eyes glow red again.".into(),
        // Answered by the watch from what happened (`game::Report::confirm`, `game::run`).
        Command::Patch(_) | Command::Game(_) => "Done.".into(),
    }
}

/// The AI agent's instructions.
pub(crate) const AGENT_SYSTEM: &str = "You change a survival game for its player. Reply with only one JSON \
object and nothing else: {\"set\": {\"<name>\": <value>, ...}, \"<section>\": {\"<field>\": <value>, ...}, \
\"say\": \"<one short sentence to the player>\"}. \"set\" takes the names listed, values within their ranges. \
A section is a part of the game that the list shows under its own key: give it only when the list has one, \
with only the fields that change. Change only what the player asks for, but everything they ask for; for more \
or less pick a new value relative to the current one. If nothing fits, reply {\"set\": {}, \"say\": \
\"<why>\"}.";

/// The colour names the agent may use.
pub(crate) fn color_names() -> String {
    let mut names: Vec<&str> = COLORS.iter().map(|c| c.1).collect();
    names.dedup();
    names.join(", ")
}

/// A colour as the game document writes it: "natural", its name, else "#rrggbb".
pub(crate) fn color_text(c: Option<Color>) -> String {
    let Some(c) = c else {
        return "natural".into();
    };
    if let Some((_, name, _)) = COLORS
        .iter()
        .find(|(_, _, (r, g, b))| Color::srgb(*r, *g, *b) == c)
    {
        return (*name).into();
    }
    let c = c.to_srgba();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(c.red),
        byte(c.green),
        byte(c.blue)
    )
}

/// The agent's prompt: every section of the game with its current values, meanings and ranges
/// (`game::schema`), the actions, the saved games and how to save and load, the wish.
pub(crate) fn agent_prompt(parts: &Parts, games: &Games, line: &str) -> String {
    let saved = games.list();
    let saved = if saved.is_empty() {
        "none".to_string()
    } else {
        saved.join(", ")
    };
    format!(
        "{}Actions, only when asked: heal = true (full health); give_artifacts = 1 to 50; hour = 0 to 24 (time \
         of day); reset_all = true (all settings normal).\n\
         Saved games, only when asked: save_game = \"<name>\" (saves the game as it is now under that name; \
         true: under the name it has); load_game = \"<name>\"; delete_game = \"<name>\"; list_games = true; \
         new_game = true (everything as designed, the name forgotten). {} Saved games: {saved}.\n\
         The player says: \"{line}\"",
        game::schema(parts, line),
        games.describe(),
    )
}

/// A colour value from the agent: a known name, "#rrggbb", or natural / normal / random (None).
pub(crate) fn agent_color(v: &serde_json::Value) -> Option<Option<(&'static str, Color)>> {
    let s = v.as_str()?.trim().to_lowercase();
    if ["natural", "normal", "random", "default", "none", "red eyes"].contains(&s.as_str()) {
        return Some(None);
    }
    if let Some(hex) = s.strip_prefix('#')
        && hex.len() == 6
        && let Ok(n) = u32::from_str_radix(hex, 16)
    {
        let [_, r, g, b] = n.to_be_bytes();
        return Some(Some(("that colour", Color::srgb_u8(r, g, b))));
    }
    color_in(&words(&s)).map(Some)
}

/// A number from the agent (a number, a numeric string, or true / false / on / off as 1 / 0); never
/// infinite or not a number.
pub(crate) fn agent_number(v: &serde_json::Value) -> Option<f32> {
    match v {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as f32),
        serde_json::Value::Bool(b) => Some(f32::from(u8::from(*b))),
        serde_json::Value::String(s) => match s.trim().to_lowercase().as_str() {
            "true" | "on" | "yes" => Some(1.0),
            "false" | "off" | "no" => Some(0.0),
            t => t.trim_end_matches('x').parse().ok(),
        },
        _ => None,
    }
    .filter(|n: &f32| n.is_finite())
}

/// The agent's answer as commands and its sentence for the player (unknown names and bad values are
/// skipped; the JSON may be wrapped in other text or a code fence). Names are read from `set` and from next to
/// it; a section of the game document becomes one `Command::Patch`. A reset, a new or a loaded game comes
/// first and a save last, so the rest of the answer applies between them.
pub(crate) fn agent_reply(text: &str) -> (Vec<Command>, Option<String>) {
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(a), Some(b)) if b > a => &text[a..=b],
        _ => return (Vec::new(), None),
    };
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return (Vec::new(), None);
    };
    let say = root
        .get("say")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let set = root.get("set").and_then(|v| v.as_object());
    let names = set
        .into_iter()
        .flatten()
        .chain(root.iter().filter(|(k, _)| *k != "set" && *k != "say"));
    let mut commands = Vec::new();
    for (name, v) in names {
        let truthy = agent_number(v).is_some_and(|n| n > 0.5);
        let cmd = match name.as_str() {
            key if game::is_section(key) => {
                let mut patch = serde_json::Map::new();
                patch.insert(name.clone(), v.clone());
                Some(Command::Patch(serde_json::Value::Object(patch)))
            }
            "save_game" => match v.as_str().map(str::trim) {
                Some(name) => Some(GameOp::Save((!name.is_empty()).then(|| name.to_string()))),
                None => truthy.then_some(GameOp::Save(None)),
            }
            .map(Command::Game),
            "load_game" => v
                .as_str()
                .map(|name| Command::Game(GameOp::Load(name.trim().to_string()))),
            "delete_game" => v
                .as_str()
                .map(|name| Command::Game(GameOp::Delete(name.trim().to_string()))),
            "new_game" => truthy.then_some(Command::Game(GameOp::New)),
            "list_games" => truthy.then_some(Command::Game(GameOp::List)),
            "species" => v
                .as_str()
                .and_then(Species::from_word)
                .map(Command::Species),
            "creature_color" => agent_color(v).map(Command::CreatureColor),
            "eye_color" => agent_color(v).map(Command::EyeColor),
            "tree_color" => agent_color(v).map(Command::TreeColor),
            "trees_still" => agent_number(v).map(|n| Command::TreesStill(n > 0.5)),
            "heal" => truthy.then_some(Command::Heal),
            "reset_all" => truthy.then_some(Command::ResetAll),
            "give_artifacts" => {
                agent_number(v).map(|n| Command::GiveArtifacts(n.clamp(1.0, 50.0) as u32))
            }
            "hour" => {
                agent_number(v).map(|h| Command::Time("the hour you asked", h.rem_euclid(24.0)))
            }
            id => match Knob::ALL.iter().find(|k| k.id() == id) {
                Some(k) => agent_number(v).map(|n| Command::Tune(*k, Change::Set(n))),
                None => crate::params::by_id(id)
                    .zip(agent_number(v))
                    .map(|(i, n)| Command::Param(i, Change::Set(n))),
            },
        };
        commands.extend(cmd);
    }
    commands.sort_by_key(|c| match c {
        Command::ResetAll | Command::Game(GameOp::New | GameOp::Load(_)) => 0,
        Command::Game(GameOp::Save(_)) => 2,
        _ => 1,
    });
    (commands, say)
}

/// The text with a capital first letter.
pub(crate) fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Design;

    /// No saved games: a folder that is not there.
    fn no_games() -> Games {
        Games::at(std::env::temp_dir().join("ggtestbim-no-games"))
    }

    /// Commands are read from free wording; questions stay questions.
    #[test]
    fn commands_and_questions() {
        assert!(matches!(
            parse("Make the trees red, please"),
            Some(Command::TreeColor(Some(("red", _))))
        ));
        assert_eq!(
            parse("stop the trees changing"),
            Some(Command::TreesStill(true))
        );
        assert_eq!(parse("make it night"), Some(Command::Time("night", 22.0)));
        assert_eq!(
            parse("Skip to the morning."),
            Some(Command::Time("morning", 7.5))
        );
        assert_eq!(parse("How do the dogs find me at night?"), None);
        assert_eq!(parse("Are the trees red?"), None);
    }

    /// Settings by free wording, with their amounts.
    #[test]
    fn settings_by_voice() {
        use Change::*;
        assert_eq!(
            parse("more dogs"),
            Some(Command::Tune(Knob::Dogs, Mul(1.5)))
        );
        assert_eq!(
            parse("no dogs please"),
            Some(Command::Tune(Knob::Dogs, Off))
        );
        assert_eq!(
            parse("make the dogs slower"),
            Some(Command::Tune(Knob::DogSpeed, Mul(1.0 / 1.5)))
        );
        assert_eq!(
            parse("make dogs harmless"),
            Some(Command::Tune(Knob::DogBite, Off))
        );
        assert_eq!(
            parse("no strangers"),
            Some(Command::Tune(Knob::Strangers, Off))
        );
        assert_eq!(
            parse("double my jump"),
            Some(Command::Tune(Knob::Jump, Mul(2.0)))
        );
        assert_eq!(
            parse("set gravity low"),
            Some(Command::Tune(Knob::Gravity, Mul(1.0 / 1.5)))
        );
        assert_eq!(
            parse("turn on god mode"),
            Some(Command::Tune(Knob::God, On))
        );
        assert_eq!(
            parse("give me infinite ammo"),
            Some(Command::Tune(Knob::Ammo, On))
        );
        assert_eq!(
            parse("stop time"),
            Some(Command::Tune(Knob::TimeSpeed, Off))
        );
        assert_eq!(
            parse("make time 3 times faster"),
            Some(Command::Tune(Knob::TimeSpeed, Mul(3.0)))
        );
        assert_eq!(
            parse("turn the fog off"),
            Some(Command::Tune(Knob::Fog, Off))
        );
        assert_eq!(
            parse("make me run faster"),
            Some(Command::Tune(Knob::RunSpeed, Mul(1.5)))
        );
        assert_eq!(
            parse("set dogs back to normal"),
            Some(Command::Tune(Knob::Dogs, Normal))
        );
        assert_eq!(parse("heal me"), Some(Command::Heal));
        assert_eq!(
            parse("give me 5 artifacts"),
            Some(Command::GiveArtifacts(5))
        );
        assert_eq!(parse("reset everything"), Some(Command::ResetAll));
        assert_eq!(
            parse("make the hounds less dangerous"),
            Some(Command::Tune(Knob::DogBite, Mul(1.0 / 1.5)))
        );
        assert_eq!(parse("why are the dogs so fast?"), None);
        // A command the rules cannot place: for the AI.
        assert!(
            parse("make the world friendlier").is_none()
                && is_command_like("make the world friendlier")
        );
    }

    /// Amounts apply as factors, values, switches and normal.
    #[test]
    fn changes_apply() {
        assert_eq!(changed(Knob::Dogs, 2.0, Change::Mul(1.5)), 3.0);
        assert_eq!(changed(Knob::Gravity, 1.0, Change::Normal), 1.0);
        assert_eq!(changed(Knob::God, 0.0, Change::Mul(1.5)), 1.0);
        assert_eq!(changed(Knob::God, 1.0, Change::Normal), 0.0);
        assert_eq!(changed(Knob::Pets, 0.0, Change::Add(1.0)), 1.0);
        assert_eq!(changed(Knob::Pets, 2.0, Change::Mul(1.5)), 3.0);
        assert_eq!(changed(Knob::Tame, 0.0, Change::Mul(1.5)), 0.5);
        assert_eq!(changed(Knob::Pets, 3.0, Change::Normal), 0.0);
    }

    /// Creatures by voice: species, colours, size, tame, pets; compound wishes go to the agent.
    #[test]
    fn creatures_by_voice() {
        use Change::*;
        assert_eq!(
            parse("turn the dogs into spiders"),
            Some(Command::Species(Species::Spider))
        );
        assert_eq!(
            parse("make them dogs again"),
            Some(Command::Species(Species::Dog))
        );
        assert!(matches!(
            parse("make the dogs pink"),
            Some(Command::CreatureColor(Some(("pink", _))))
        ));
        assert!(matches!(
            parse("make their eyes blue"),
            Some(Command::EyeColor(Some(("blue", _))))
        ));
        assert_eq!(
            parse("make the dogs giant"),
            Some(Command::Tune(Knob::Size, Mul(2.0)))
        );
        assert_eq!(
            parse("make all dogs friendly"),
            Some(Command::Tune(Knob::Tame, On))
        );
        assert_eq!(
            parse("give me a pet"),
            Some(Command::Tune(Knob::Pets, Add(1.0)))
        );
        assert_eq!(
            parse("I want 3 pets"),
            Some(Command::Tune(Knob::Pets, Set(3.0)))
        );
        assert_eq!(parse("no more pets"), Some(Command::Tune(Knob::Pets, Off)));
        assert_eq!(
            parse("make the spiders faster"),
            Some(Command::Tune(Knob::DogSpeed, Mul(1.5)))
        );
        assert_eq!(
            parse("make the dogs stop barking"),
            Some(Command::Tune(Knob::Barking, Off))
        );
        assert_eq!(
            parse("make the dogs tougher"),
            Some(Command::Tune(Knob::DogHealth, Mul(1.5)))
        );
        assert_eq!(
            parse("make the buildings taller"),
            Some(Command::Tune(Knob::BuildingHeight, Mul(1.5)))
        );
        assert_eq!(
            parse("make buildings 3 times higher"),
            Some(Command::Tune(Knob::BuildingHeight, Mul(3.0)))
        );
        assert_eq!(parse("no pits"), Some(Command::Tune(Knob::Pits, Off)));
        assert_eq!(
            parse("make the pits deeper"),
            Some(Command::Tune(Knob::PitDepth, Mul(1.5)))
        );
        assert_eq!(
            parse("more towers"),
            Some(Command::Tune(Knob::Towers, Mul(1.5)))
        );
        assert_eq!(
            parse("make the city flat"),
            Some(Command::Tune(Knob::Hills, Off))
        );
        assert_eq!(
            parse("remove all bridges"),
            Some(Command::Tune(Knob::Passages, Off))
        );
        assert_eq!(
            parse("fewer buildings"),
            Some(Command::Tune(Knob::BuildingDensity, Mul(1.0 / 1.5)))
        );
        assert!(is_compound("make the dogs giant pink spiders"));
        assert!(is_compound("I want a friendly bear as my pet"));
        assert!(!is_compound("make the trees red"));
        assert!(!is_compound("make the dogs slower"));
    }

    /// The agent's JSON becomes commands; junk around it, unknown names and bad values are skipped.
    #[test]
    fn agent_answers_become_commands() {
        let (cmds, say) = agent_reply(
            r##"Sure!
```json
{"set": {"species": "bear", "creature_color": "#ff8800", "pets": 2, "god_mode": true,
"creature_speed": "0.5", "bogus": 3, "tame_share": "lots"}, "say": "Two bear friends for you."}
```"##,
        );
        assert_eq!(say.as_deref(), Some("Two bear friends for you."));
        assert!(cmds.contains(&Command::Species(Species::Bear)));
        assert!(cmds.contains(&Command::Tune(Knob::Pets, Change::Set(2.0))));
        assert!(cmds.contains(&Command::Tune(Knob::God, Change::Set(1.0))));
        assert!(cmds.contains(&Command::Tune(Knob::DogSpeed, Change::Set(0.5))));
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::CreatureColor(Some(("that colour", _)))))
        );
        assert_eq!(cmds.len(), 5);
        let (cmds, _) = agent_reply(r#"{"set": {"pets": 1, "reset_all": true}, "say": "ok"}"#);
        assert_eq!(cmds[0], Command::ResetAll);
        assert!(agent_reply("no json here").0.is_empty());
        // Every setting is offered with its current value.
        let prompt = agent_prompt(&Design::default().parts(), &no_games(), "make them spiders");
        assert!(Knob::ALL.iter().all(|k| prompt.contains(k.id())));
        assert!(prompt.contains("species = dog") && prompt.contains("make them spiders"));
    }

    /// Fine parameters by voice: a clear name wins over the coarse settings, ids work, the agent can set one.
    #[test]
    fn fine_parameters_by_voice() {
        use crate::params::by_id;
        let id = |n: &str| by_id(n).unwrap();
        assert_eq!(
            parse("set dogs chase speed to 12"),
            Some(Command::Param(id("dogs_chase_speed"), Change::Set(12.0)))
        );
        assert_eq!(
            parse("set rivals fire gap hi to 2"),
            Some(Command::Param(id("rivals_fire_gap_hi"), Change::Set(2.0)))
        );
        assert_eq!(
            parse("double the strangers run speed"),
            Some(Command::Param(id("watchers_run_speed"), Change::Mul(2.0)))
        );
        // Coarse settings stay as they were.
        assert_eq!(
            parse("make the dogs faster"),
            Some(Command::Tune(Knob::DogSpeed, Change::Mul(1.5)))
        );
        let (cmds, _) = agent_reply(r#"{"set": {"player_gravity": 5}}"#);
        assert_eq!(
            cmds,
            vec![Command::Param(id("player_gravity"), Change::Set(5.0))]
        );
        let i = id("player_jump");
        assert_eq!(param_changed(i, 2.0, Change::Mul(2.0)), 4.0);
        let prompt = agent_prompt(&Design::default().parts(), &no_games(), "dogs bite harder");
        assert!(prompt.contains("dogs_bite_damage"));
    }

    /// Saved games by voice in many wordings; questions about them stay questions; a wish the rules do not
    /// read goes to the AI agent; older commands keep their meaning.
    #[test]
    fn games_by_voice() {
        let op = |line: &str| match parse(line) {
            Some(Command::Game(op)) => Some(op),
            _ => None,
        };
        let save = |name: &str| Some(GameOp::Save(Some(name.into())));
        assert_eq!(op("save game as lava world"), save("lava world"));
        assert_eq!(op("save this as lava world"), save("lava world"));
        assert_eq!(op("Save this as Lava World."), save("Lava World"));
        assert_eq!(
            op("please save the game as lava world, thanks"),
            save("lava world")
        );
        assert_eq!(op("save it under the name lava world"), save("lava world"));
        assert_eq!(op("save game lava world"), save("lava world"));
        assert_eq!(op("save as Bob's place"), save("Bob's place"));
        assert_eq!(op("save game as my world"), save("my world"));
        assert_eq!(
            op("save game as giant pink spiders"),
            save("giant pink spiders")
        );
        assert_eq!(op("save game as normal game"), save("normal game"));
        assert_eq!(op("save the game"), Some(GameOp::Save(None)));
        assert_eq!(op("save"), Some(GameOp::Save(None)));
        assert_eq!(
            op("Can you save the game, please?"),
            Some(GameOp::Save(None))
        );
        let load = |name: &str| Some(GameOp::Load(name.into()));
        assert_eq!(op("load game lava world"), load("lava world"));
        assert_eq!(op("open lava world"), load("lava world"));
        assert_eq!(op("load my game lava world"), load("lava world"));
        assert_eq!(op("load lava world"), load("lava world"));
        assert_eq!(
            op("I want to load the game called Lava World"),
            load("Lava World")
        );
        assert_eq!(op("open the lava world game"), load("lava world"));
        assert_eq!(op("load game"), load(""));
        assert_eq!(op("list games"), Some(GameOp::List));
        assert_eq!(op("list my saved games"), Some(GameOp::List));
        assert_eq!(op("which games do I have"), Some(GameOp::List));
        assert_eq!(op("Which games do I have?"), Some(GameOp::List));
        assert_eq!(op("what games are there"), Some(GameOp::List));
        assert_eq!(op("show my games"), Some(GameOp::List));
        assert_eq!(op("show me my saved games"), Some(GameOp::List));
        let delete = |name: &str| Some(GameOp::Delete(name.into()));
        assert_eq!(op("delete game lava world"), delete("lava world"));
        assert_eq!(op("delete the game lava world"), delete("lava world"));
        assert_eq!(op("delete the lava world game"), delete("lava world"));
        assert_eq!(op("new game"), Some(GameOp::New));
        assert_eq!(op("start a new game"), Some(GameOp::New));
        assert_eq!(op("Let's start a new game!"), Some(GameOp::New));
        assert_eq!(op("I want a new game"), Some(GameOp::New));
        for line in [
            "save game as lava world",
            "open lava world",
            "which games do I have",
            "show my games",
            "new game",
        ] {
            assert!(is_command_like(line), "{line}");
        }
        // Questions stay questions.
        for question in [
            "how do I save a game?",
            "How do I load a game?",
            "how do I start a new game?",
            "how do I delete a saved game?",
            "what is a saved game?",
            "did you save the game?",
            "which game is this?",
            "is this a new game?",
        ] {
            assert_eq!(parse(question), None, "{question}");
            assert!(!is_command_like(question), "{question}");
        }
        // Not read by the rules, but meant as a command: for the AI agent.
        for wish in ["save lava world", "delete lava world", "save me"] {
            assert!(parse(wish).is_none() && is_command_like(wish), "{wish}");
        }
        // Older commands keep their meaning.
        assert_eq!(
            parse("remove all bridges"),
            Some(Command::Tune(Knob::Passages, Change::Off))
        );
        assert_eq!(parse("reset the game"), Some(Command::ResetAll));
        assert_eq!(
            parse("start the trees again"),
            Some(Command::TreesStill(false))
        );
        assert_eq!(
            parse("give me a pet"),
            Some(Command::Tune(Knob::Pets, Change::Add(1.0)))
        );
    }

    /// The agent's game operations and sections of the game document become commands: a new or loaded game
    /// first, a save last; its prompt names the saved games.
    #[test]
    fn agent_games_and_sections() {
        use serde_json::json;
        let (cmds, say) = agent_reply(
            r#"{"set": {"gravity": 0.5, "save_game": "Moon Base"}, "trees": {"color": "red"},
            "bogus": {"x": 1}, "say": "Saved."}"#,
        );
        assert_eq!(say.as_deref(), Some("Saved."));
        assert_eq!(
            cmds,
            vec![
                Command::Tune(Knob::Gravity, Change::Set(0.5)),
                Command::Patch(json!({"trees": {"color": "red"}})),
                Command::Game(GameOp::Save(Some("Moon Base".into()))),
            ]
        );
        let (cmds, _) = agent_reply(
            r#"{"settings": {"pets": 2}, "load_game": " lava world ", "pets": 1, "say": "ok"}"#,
        );
        assert_eq!(
            cmds,
            vec![
                Command::Game(GameOp::Load("lava world".into())),
                Command::Tune(Knob::Pets, Change::Set(1.0)),
                Command::Patch(json!({"settings": {"pets": 2}})),
            ]
        );
        let (cmds, _) = agent_reply(
            r#"{"set": {"save_game": true, "new_game": true, "list_games": "yes", "delete_game": "old one"}}"#,
        );
        assert_eq!(cmds[0], Command::Game(GameOp::New));
        assert!(cmds.contains(&Command::Game(GameOp::List)));
        assert!(cmds.contains(&Command::Game(GameOp::Delete("old one".into()))));
        assert_eq!(cmds[3], Command::Game(GameOp::Save(None)));
        assert!(
            agent_reply(r#"{"new_game": false, "load_game": 3, "save_game": null}"#)
                .0
                .is_empty()
        );
        assert!(
            agent_reply(r#"{"set": {"gravity": "nan", "hour": "inf"}}"#)
                .0
                .is_empty()
        );
        // The prompt names the saved games and how to save and load.
        let dir = std::env::temp_dir().join(format!("ggtestbim-prompt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut games = Games::at(dir.clone());
        games.save("lava world", &json!({"version": 1})).unwrap();
        let prompt = agent_prompt(&Design::default().parts(), &games, "save this");
        for part in [
            "save_game",
            "load_game",
            "delete_game",
            "new_game",
            "list_games",
            "Saved games: lava world.",
            "This game is saved as \"lava world\".",
            "tree_color = natural",
            "trees_still = false",
            "god_mode = false",
        ] {
            assert!(prompt.contains(part), "{part} is not in the prompt");
        }
        let prompt = agent_prompt(&Design::default().parts(), &no_games(), "save this");
        assert!(prompt.contains("Saved games: none."));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
