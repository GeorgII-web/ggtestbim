//! Voice and text commands that change the game. A line counts as a command only with a trigger word
//! (`TRIGGERS`: make, set, more, no, give, turn, want, ...), so "how do dogs find me at night?" stays a question
//! while "make it night" acts. A question is never carried out, whatever words it has (`asks`: it starts with
//! a question word, asks how or why, or ends with "?" without a command word: "how do I add spiders?").
//! Rules (`parse`, instant and offline) read simple commands: tree crown colour or trees still / changing
//! again, the time of day, any `Knob` of `Tuning` by an amount (`Change`: more / less, double / half, a number,
//! add, on / off, normal), the creatures' species ("turn the dogs into spiders"), fur and eye colour, size,
//! tame ("make the dogs friendly") and pets ("give me a pet"), heal, give artifacts, reset everything, and the
//! saved games (`game_op`: "save game as lava world", "save the game", "load game lava world", "open lava
//! world", "list games", "which games do I have", "delete game lava world", "new game"; the verb must lead the
//! line, so "how do I save a game?" stays a question).
//! The kinds of creatures (`creature_wish`, which knows the kinds that live, so the full reading is `read`;
//! `parse` is the part that needs no game): a kind is named by its name, its plural or a word of its preset,
//! "them" and "the creatures" are all kinds. A kind next to the others ("add giant spiders", "I also want
//! bears", "purple spiders"), gone ("remove the spiders", "no more bears"), its size by word or number
//! (`SIZES`: nano to "godzilla sized", "twice as big", "size 5"), its body ("give the spiders ten legs", "dogs
//! with two heads", "long necks", "no tails", "add wings", "horns", "fat", "make them stand upright", "make
//! the dogs metal", "glowing", "flying dogs", "walk on the ground again"), its colours ("with black legs",
//! "blue eyes"), its strength ("make the spiders faster", "spiders bite harder"), its share of the packs
//! ("more spiders than dogs", "mostly spiders", "only a few bears", "half spiders half dogs"), the pets' kind
//! ("give me a pet dragon", "my pets are cats"), and what happens now (`Command::Act`): "spawn five giant
//! spiders", "put ten rats in front of me", "give me five spiders" (a number of them asked for in any way),
//! "kill all creatures". They end in a `Command::Patch` of the `creatures` section, the same the AI agent
//! writes. With one kind only, the old wordings keep meaning the settings of all creatures ("make the dogs
//! giant" is the size setting); a kind named among several changes alone ("set the health of the spiders to
//! 2", "turn the spiders into wolves", "reset the spiders"), and a line the rules do not read never falls to
//! a setting of all creatures. A kind that is not there is said so (`Command::Say`: "There are no wolves."),
//! never removed as all creatures or put on the others. A wish for creatures needs no trigger word when the
//! line is nothing but the wish ("purple spiders", "three heads", "five spiders please"); a remark ("there
//! are spiders here", "the dogs are too fast") is none. A line with several wishes is read part by part
//! (`clauses`: "make the dogs purple and the spiders green", "add wolves, rats and bears"), each part in the
//! game as the parts before leave it. A `Reading` says whether the rules understood the whole line; what
//! they did not read goes to the AI agent when it is there; an unknown verb at the start or an unread "not"
//! makes the rules do nothing (the wish might be the opposite).
//! The AI agent takes every other command and any compound wish (`is_compound`: "make the dogs giant pink
//! spiders"): it gets every setting with its meaning, range and current value (`agent_prompt`) and answers
//! with JSON naming the new values and a sentence for the player (`agent_reply` turns it into commands): names
//! in `set`, game operations (`save_game`, `load_game`, `delete_game`, `new_game`, `list_games`), any
//! section of the game document (`game`) under its own key, which becomes a `Command::Patch`, and what
//! happens now under `do` (`Action`: spawn creatures, clear them).

use bevy::prelude::*;

use serde_json::{Map, Value, json};

use crate::creatures::{self, BodyField, Kind, Species};
use crate::game::{self, Games, Parts};
use crate::level::TreeLook;
use crate::tuning::{Knob, Tuning, Unit};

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
    /// Something that happens in the world now.
    Act(Action),
    /// Nothing changes: the watch says this ("There are no wolves.").
    Say(String),
}

/// What happens in the world at once, carried out by the module that owns it (no setting, not saved).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// This many creatures (1 to `SPAWN_MOST`) of the kind of this name appear in front of the player, as
    /// one pack.
    Spawn { kind: String, count: u32 },
    /// The living creatures drop dead: all of them, or those of the kind of this name. Pets stay; new
    /// packs keep coming by the settings.
    ClearCreatures(Option<String>),
}

/// The most creatures one spawn brings.
pub(crate) const SPAWN_MOST: u32 = 30;

/// What the rules make of a line: the commands, in the order to carry them out; whether they are all the
/// line asks for (else the AI agent reads it better, when it is there); the words the rules did not read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub(crate) commands: Vec<Command>,
    pub(crate) whole: bool,
    pub(crate) rest: Vec<String>,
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
/// Verbs of the creatures' rules that are no trigger words: a line with one of them is a wish too.
const VERBS: [&str; 32] = [
    "summon",
    "conjure",
    "release",
    "unleash",
    "send",
    "put",
    "place",
    "drop",
    "kill",
    "slay",
    "exterminate",
    "wipe",
    "despawn",
    "clear",
    "annihilate",
    "destroy",
    "delete",
    "ban",
    "banish",
    "rid",
    "lose",
    "introduce",
    "include",
    "create",
    "wanna",
    "shrink",
    "enlarge",
    "halve",
    "take",
    "replace",
    "swap",
    "dismiss",
];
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
/// Words for tame ("kind" too, but not as "a kind of creature": `friendly`).
const FRIENDLY: [&str; 7] = [
    "friendly", "friend", "friends", "tame", "peaceful", "calm", "nice",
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
const NUMBERS: [(&str, f32); 29] = [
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
    ("eleven", 11.0),
    ("twelve", 12.0),
    ("dozen", 12.0),
    ("thirteen", 13.0),
    ("fourteen", 14.0),
    ("fifteen", 15.0),
    ("sixteen", 16.0),
    ("seventeen", 17.0),
    ("eighteen", 18.0),
    ("nineteen", 19.0),
    ("twenty", 20.0),
    ("thirty", 30.0),
    ("forty", 40.0),
    ("fifty", 50.0),
    ("sixty", 60.0),
    ("seventy", 70.0),
    ("eighty", 80.0),
    ("ninety", 90.0),
    ("hundred", 100.0),
];

/// The words of a line, lower case; "don't" reads "do not", a number said in two words is one word in
/// digits ("twenty five" is "25", "two dozen" is "24").
fn words(line: &str) -> Vec<String> {
    let line = line
        .to_lowercase()
        .replace('\u{2019}', "'")
        .replace("n't", " not");
    let w: Vec<String> = line
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.').to_string())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |x: &str| NUMBERS.iter().find(|n| n.0 == x).map(|n| n.1);
    let mut out: Vec<String> = Vec::with_capacity(w.len());
    let mut i = 0;
    while i < w.len() {
        let next = w.get(i + 1).map(String::as_str);
        // "twenty five"; "two dozen", "three hundred".
        let tens = word(&w[i]).filter(|t| (20.0..100.0).contains(t) && t % 10.0 == 0.0);
        let unit = next.and_then(word).filter(|u| *u < 10.0);
        let times = match next {
            Some("dozen") => Some(12.0),
            Some("hundred") => Some(100.0),
            _ => None,
        };
        let both = tens
            .zip(unit)
            .map(|(t, u)| t + u)
            .or_else(|| one_number(&w[i]).zip(times).map(|(n, m)| n * m));
        match both {
            Some(n) => {
                out.push(format!("{n}"));
                i += 2;
            }
            None => {
                out.push(w[i].clone());
                i += 1;
            }
        }
    }
    out
}

/// A friendly word in the line; "kind" only as in "make the dogs kind", not as "a kind of creature".
fn friendly(w: &[String]) -> bool {
    const BEFORE: [&str; 20] = [
        "a", "an", "new", "the", "this", "that", "another", "every", "each", "one", "which",
        "what", "of", "any", "no", "other", "same", "my", "their", "its",
    ];
    w.iter().enumerate().any(|(i, x)| {
        FRIENDLY.contains(&x.as_str())
            || (x == "kind"
                && i > 0
                && !BEFORE.contains(&w[i - 1].as_str())
                && w.get(i + 1)
                    .is_none_or(|n| !["of", "called", "named"].contains(&n.as_str())))
    })
}

/// "Can we have ...", "could I get ...": a wish said as a question ("can dogs have wings?" is none).
fn polite(w: &[String]) -> bool {
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    (0..w.len()).any(|i| {
        is(i, &["can", "could", "may"])
            && is(i + 1, &["i", "we", "you"])
            && (i + 2..w.len()).any(|j| is(j, &["have", "get"]))
    })
}

/// Whether a line asks something instead of wishing it: it starts with a question word ("how do I add
/// spiders?", "did you remove the spiders"), asks how or why anywhere ("tell me how to remove the
/// spiders"), or ends with a question mark and has no command word. Such a line is never carried out.
fn asks(line: &str) -> bool {
    const BEFORE: [&str; 10] = [
        "please", "hey", "ok", "okay", "watch", "so", "and", "but", "well", "then",
    ];
    let w = words(line);
    let first = w.iter().find(|x| !BEFORE.contains(&x.as_str()));
    let verb = polite(&w)
        || w.iter().any(|x| {
            let x = x.as_str();
            TRIGGERS.contains(&x) || VERBS.contains(&x) || GAME_TRIGGERS.contains(&x)
        });
    first.is_some_and(|x| ASKS.contains(&x.as_str()))
        || w.iter().any(|x| x == "how" || x == "why")
        || (line.trim_end().ends_with('?') && !verb)
}

/// The words of a line as typed (case kept), split like `words`.
fn raw_words(line: &str) -> Vec<&str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether the line is meant as a command: it has a trigger word or is a game operation. A question
/// (`asks`: "how do I add spiders?", "how do I save a game?", "how do I start a new game?") is none.
pub(crate) fn is_command_like(line: &str) -> bool {
    if game_op(line).is_some() {
        return true;
    }
    if asks(line) {
        return false;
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

/// A number in the line (digits or a word; never infinite or "nan").
fn number(w: &[String]) -> Option<f32> {
    w.iter().find_map(|x| one_number(x))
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
            } else if friendly(w) || has(&HOSTILE) || has(&["enemies", "enemy", "friends"]) {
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
        if friendly(w) || has(&HOSTILE) {
            return Some(Knob::Tame);
        }
        if has(&BIG) || has(&SMALL) || has(&["size", "sized", "sizes"]) {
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
        friendly(&w) || has(&HOSTILE),
        has(&PET),
        has(&SPEED),
        has(&BITE),
    ];
    parts.iter().filter(|p| **p).count() >= 2
}

/// The command in a line of speech or text, if the rules that need no game understand it (`read` also
/// knows the kinds of creatures).
pub(crate) fn parse(line: &str) -> Option<Command> {
    rule(line, true)
}

/// The command in a line by the rules that need no game; `loose`: also a fine parameter named only
/// vaguely, when nothing else fits.
fn rule(line: &str, loose: bool) -> Option<Command> {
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
        if friendly(&w) {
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
        if friendly(&w) {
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
    if loose
        && let Some((i, _)) = param
        && let Some(c) = change_in(line)
    {
        return Some(Command::Param(i, c));
    }
    TIMES
        .iter()
        .find(|t| has(&[t.0]))
        .map(|(_, name, hour)| Command::Time(name, *hour))
}

/// Verbs that put creatures in front of the player now ("put" and its like only with a place: "here", "in
/// front of me").
const SPAWN: [&str; 6] = ["spawn", "summon", "conjure", "release", "unleash", "send"];
const PUT: [&str; 3] = ["put", "place", "drop"];
const PLACE: [&str; 5] = ["here", "front", "near", "around", "beside"];
/// Words that add a kind next to the others ("want" and "need" only right before the creatures: `wants`).
const ADD: [&str; 11] = [
    "add",
    "also",
    "too",
    "bring",
    "introduce",
    "include",
    "create",
    "another",
    "new",
    "join",
    "plus",
];
/// Words that take a kind away.
const REMOVE: [&str; 8] = [
    "remove", "delete", "ban", "banish", "rid", "without", "no", "lose",
];
/// Words that say a kind leaves ("make the spiders go away").
const GONE: [&str; 5] = ["away", "gone", "disappear", "vanish", "leave"];
/// Words before "pet" that send the pets away ("remove my pet dog", "get rid of my pets").
const NO_PETS: [&str; 13] = [
    "remove", "delete", "ban", "banish", "rid", "lose", "no", "without", "kill", "slay", "dismiss",
    "drop", "destroy",
];
/// Verbs that end the living creatures.
const KILL: [&str; 8] = [
    "kill",
    "slay",
    "exterminate",
    "wipe",
    "despawn",
    "clear",
    "annihilate",
    "destroy",
];
/// Words that turn a wish around: one of them left unread, and the rules do nothing.
const NEGATIONS: [&str; 8] = [
    "not", "never", "except", "cannot", "dont", "unless", "neither", "nor",
];
/// Sizes of a kind by name.
const SIZES: [(&[&str], f32); 9] = [
    (&["nano", "micro", "microscopic"], 0.1),
    (&["tiny", "mini", "miniature"], 0.3),
    (&["small", "little"], 0.6),
    (&["big", "large"], 1.5),
    (&["giant", "gigantic"], 2.0),
    (&["huge"], 3.0),
    (&["enormous", "massive"], 4.0),
    (&["colossal", "titanic", "monstrous"], 8.0),
    (&["godzilla", "kaiju"], 15.0),
];
/// Words for a kind's strength: the words, the field of the kind, more of it (else less).
const QUALITIES: [(&[&str], &str, bool); 10] = [
    (
        &["fast", "faster", "quick", "quicker", "swift", "speedy"],
        "speed",
        true,
    ),
    (&["slow", "slower", "sluggish"], "speed", false),
    (
        &[
            "strong",
            "stronger",
            "harder",
            "deadly",
            "deadlier",
            "dangerous",
            "vicious",
            "powerful",
        ],
        "bite",
        true,
    ),
    (&["weak", "weaker", "softer", "gentle"], "bite", false),
    (
        &["tough", "tougher", "sturdy", "sturdier", "healthier"],
        "health",
        true,
    ),
    (&["fragile", "frail"], "health", false),
    (
        &["smart", "smarter", "clever", "cleverer"],
        "smartness",
        true,
    ),
    (
        &["dumb", "dumber", "stupid", "stupider"],
        "smartness",
        false,
    ),
    (&["farther", "further", "sharper"], "sight", true),
    (&["shortsighted", "nearsighted"], "sight", false),
];
/// Words that make an adjective count double ("very fast").
const VERY: [&str; 8] = [
    "very",
    "really",
    "super",
    "extremely",
    "much",
    "far",
    "way",
    "incredibly",
];
/// Words that carry no wish by themselves: what is left of a line besides them was not understood.
const FILL: &[&str] = &[
    "the", "a", "an", "my", "me", "i", "we", "you", "your", "to", "of", "for", "in", "on", "at",
    "with", "and", "or", "but", "please", "thanks", "thank", "make", "made", "give", "gives",
    "let", "lets", "set", "change", "turn", "turns", "want", "wants", "would", "like", "need",
    "have", "has", "having", "get", "gets", "got", "be", "is", "are", "am", "it", "its", "that",
    "this", "these", "those", "all", "every", "each", "some", "any", "also", "too", "now", "then",
    "just", "so", "as", "up", "there", "here", "front", "can", "could", "will", "should", "do",
    "kind", "kinds", "called", "named", "new", "one", "ones", "again", "really", "very", "much",
    "even", "bit", "lot", "lots", "which", "who", "look", "looks", "become", "becomes", "grow",
    "s", "d", "ll", "hey", "ok", "okay", "watch", "than", "into", "only", "both", "bite", "bites",
    "run", "runs", "see", "sees", "sized", "times", "more", "add", "bring", "wanna", "them",
    "they", "stand", "stands", "walk", "walks", "go", "goes", "appear", "appears", "come", "comes",
    "take", "back", "may", "us", "world", "game", "instead", "shall", "must", "does", "um", "uh",
    "er", "erm", "hm", "hmm", "oh", "well", "alright", "right", "yes", "yeah", "sure", "paint",
    "color", "colour", "sorts", "types",
];
/// The little words a wish without any command word may have besides what it asks for ("spiders with ten
/// legs please", "five spiders in front of me"); any other word left over makes such a line a remark
/// ("there are spiders here", "the dogs are too fast"), which is no wish.
const GLUE: &[&str] = &[
    "the", "a", "an", "with", "and", "or", "of", "for", "please", "thanks", "thank", "you", "some",
    "all", "every", "each", "have", "has", "having", "should", "must", "be", "to", "on", "in",
    "at", "their", "its", "than", "as", "only", "just", "again", "now", "very", "really", "much",
    "even", "bit", "lot", "lots", "both", "so", "bite", "bites", "run", "runs", "see", "sees",
    "stand", "stands", "walk", "walks", "sized", "times", "called", "named", "kind", "kinds",
    "new", "one", "ones", "s", "front", "me", "here", "too", "also", "get", "gets", "grow", "need",
    "needs",
];

/// A part of a body, as spoken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Limb {
    Legs,
    Heads,
    Neck,
    Wings,
    Tail,
    Horns,
    Spikes,
    Eyes,
    Ears,
    Snout,
    Arms,
    Body,
    Segments,
    Pack,
}

/// The words for the parts of a body ("two headed", "winged" too).
const LIMBS: [(Limb, &[&str]); 14] = [
    (Limb::Legs, &["leg", "legs", "legged", "paws", "feet"]),
    (Limb::Heads, &["head", "heads", "headed"]),
    (Limb::Neck, &["neck", "necks", "necked"]),
    (Limb::Wings, &["wing", "wings", "winged"]),
    (Limb::Tail, &["tail", "tails", "tailed"]),
    (
        Limb::Horns,
        &["horn", "horns", "horned", "antlers", "antenna", "antennae"],
    ),
    (
        Limb::Spikes,
        &["spike", "spikes", "spiked", "spiky", "spines", "thorns"],
    ),
    (Limb::Eyes, &["eye", "eyes", "eyed"]),
    (Limb::Ears, &["ear", "ears", "eared"]),
    (
        Limb::Snout,
        &[
            "snout", "snouts", "nose", "noses", "beak", "beaks", "trunk", "trunks",
        ],
    ),
    (Limb::Arms, &["arm", "arms", "claw", "claws", "pincers"]),
    (Limb::Body, &["body", "bodies", "torso"]),
    (Limb::Segments, &["segment", "segments"]),
    (Limb::Pack, &["pack", "packs"]),
];

/// The part of a body a word names.
fn limb(x: &str) -> Option<Limb> {
    LIMBS.iter().find(|l| l.1.contains(&x)).map(|l| l.0)
}

/// A number as a word or in digits (never infinite).
fn one_number(x: &str) -> Option<f32> {
    x.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .or_else(|| NUMBERS.iter().find(|n| n.0 == x).map(|n| n.1))
}

/// A number for the game document: whole without a fraction, else three decimals.
fn dec(v: f32) -> Value {
    let v = (f64::from(v) * 1000.0).round() / 1000.0;
    if v.fract() == 0.0 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

/// A creature a line names.
#[derive(Clone, Debug, PartialEq)]
enum Named {
    /// A kind that lives, by its index.
    Kind(usize),
    /// A preset no kind is built on, and the word for one of them as said ("tiger").
    New(Species, String),
}

/// The creatures a line names, each with the place and number of its words: a kind by its name (up to three
/// words, also in the plural), else a preset by one of its words: the kinds built on it, or a new one.
fn mentions(w: &[String], kinds: &[Kind]) -> Vec<(usize, usize, Named)> {
    let mut out = Vec::new();
    let mut i = 0;
    'words: while i < w.len() {
        for n in (1..=3.min(w.len() - i)).rev() {
            if let Some(k) = creatures::named(kinds, &w[i..i + n].join(" ")) {
                out.push((i, n, Named::Kind(k)));
                i += n;
                continue 'words;
            }
        }
        if let Some(base) = Species::from_word(&w[i]) {
            let built: Vec<usize> = (0..kinds.len())
                .filter(|k| kinds[*k].body.base == base)
                .collect();
            if built.is_empty() {
                out.push((i, 1, Named::New(base, creatures::singular(&w[i]))));
            }
            out.extend(built.into_iter().map(|k| (i, 1, Named::Kind(k))));
        }
        i += 1;
    }
    out
}

/// Whether a line names creatures: a kind, a preset, or a word for all of them.
fn about_creatures(w: &[String], kinds: &[Kind]) -> bool {
    !mentions(w, kinds).is_empty()
        || w.iter()
            .any(|x| CREATURE.contains(&x.as_str()) || PET.contains(&x.as_str()))
}

/// Words a factor ("twice", "three times") may be about.
fn multiplied(x: &str) -> bool {
    limb(x).is_some()
        || QUALITIES.iter().any(|q| q.0.contains(&x))
        || [
            "big", "bigger", "large", "larger", "small", "smaller", "size", "sized", "many",
            "long", "longer", "short", "shorter", "tall", "taller", "fat", "fatter", "thick",
            "thicker", "thin", "thinner", "wide", "wider", "speed", "health", "damage", "sight",
            "higher", "lower",
        ]
        .contains(&x)
}

/// The factors a line names ("twice", "half", "ten times", "3x"), each at the word it is about (the next
/// such word within five); their own words are marked as read.
fn multipliers(w: &[String], used: &mut [bool]) -> Vec<Option<f32>> {
    let mut by = vec![None; w.len()];
    for i in 0..w.len() {
        let times = w.get(i + 1).is_some_and(|t| t == "times");
        let (factor, len) = match w[i].as_str() {
            "twice" | "double" | "doubled" => (2.0, 1),
            "triple" | "tripled" | "thrice" => (3.0, 1),
            "half" | "halve" | "halved" => (0.5, 1),
            x => match (one_number(x), x.strip_suffix('x').map(str::parse::<f32>)) {
                (Some(n), _) if times => (n, 2),
                (None, Some(Ok(n))) if n.is_finite() => (n, 1),
                _ => continue,
            },
        };
        let from = i + len;
        if let Some(at) = (from..w.len().min(from + 5)).find(|j| multiplied(&w[*j])) {
            by[at] = Some(factor);
            used[i..from].fill(true);
        }
    }
    by
}

/// What stands around a body part's word.
#[derive(Default, Debug)]
struct Mods {
    /// A number of them, said in pairs ("three pairs of eyes").
    num: Option<f32>,
    pairs: bool,
    /// None of it; more or fewer of it.
    none: bool,
    more: bool,
    fewer: bool,
    /// Longer or bigger by this factor (below 1: shorter, smaller); thicker by this factor.
    grow: Option<f32>,
    wide: Option<f32>,
    /// Its colour.
    color: Option<&'static str>,
    /// Where these words stand.
    read: Vec<usize>,
}

impl Mods {
    /// Nothing stands there but the part itself ("horns", "with wings").
    fn bare(&self) -> bool {
        self.read.is_empty()
    }

    /// Takes the word at `j` in when it says something about a part; `near`: any such word, else only a
    /// "no" or "remove" (the look has passed the creatures' name). False: the look ends here.
    fn take(&mut self, w: &[String], j: usize, by: &[Option<f32>], near: bool) -> bool {
        let x = w[j].as_str();
        let very = j > 0 && VERY.contains(&w[j - 1].as_str());
        // A size word as a factor: the one a "twice" gives it, doubled by a "very".
        let factor = |f: f32| match by[j] {
            Some(times) if f >= 1.0 => times,
            Some(times) => 1.0 / times.max(0.01),
            None if very => f * f,
            None => f,
        };
        match x {
            "no" | "without" | "zero" | "remove" | "lose" | "away" | "off" => self.none = true,
            _ if !near => return false,
            "more" | "extra" | "additional" | "many" => self.more = true,
            "fewer" | "less" => self.fewer = true,
            "long" | "big" | "large" | "tall" => self.grow = Some(factor(1.6)),
            "longer" | "bigger" | "larger" | "taller" => self.grow = Some(factor(1.4)),
            "huge" | "giant" | "enormous" | "massive" => self.grow = Some(factor(2.5)),
            "short" | "small" | "little" => self.grow = Some(factor(0.55)),
            "shorter" | "smaller" => self.grow = Some(factor(0.7)),
            "tiny" => self.grow = Some(factor(0.35)),
            "thick" | "thicker" | "fat" | "fatter" | "wide" | "wider" => {
                self.wide = Some(factor(1.6));
            }
            "thin" | "thinner" | "skinny" | "slim" | "narrow" => self.wide = Some(factor(0.6)),
            _ => {
                if let Some(n) = one_number(x) {
                    self.num = Some(n);
                } else if let Some(c) = COLORS.iter().find(|c| c.0 == x) {
                    self.color = Some(c.1);
                } else {
                    return false;
                }
            }
        }
        self.read.push(j);
        true
    }
}

/// The words around the body part at `at`: those right before it ("ten black legs", "no wings", and a "remove"
/// before the creatures' name: "remove the spiders' legs"), else the one after it ("make the legs longer",
/// "eyes blue"). `past`: the words that name creatures; `by`: the factors; `used`: words read already.
fn mods_at(w: &[String], at: usize, past: &[bool], by: &[Option<f32>], used: &[bool]) -> Mods {
    const BEFORE: [&str; 9] = [
        "the", "their", "its", "a", "an", "of", "some", "pair", "pairs",
    ];
    const AFTER: [&str; 16] = [
        "are", "is", "be", "a", "bit", "much", "even", "very", "really", "should", "as", "become",
        "get", "grow", "of", "the",
    ];
    let mut m = Mods::default();
    let mut near = true;
    for j in (at.saturating_sub(6)..at).rev() {
        let x = w[j].as_str();
        if past[j] {
            near = false;
        } else if x == "pair" || x == "pairs" {
            m.pairs = true;
            m.read.push(j);
        } else if used[j] || !(BEFORE.contains(&x) || VERY.contains(&x) || m.take(w, j, by, near)) {
            break;
        }
    }
    if m.bare() {
        for j in at + 1..w.len().min(at + 6) {
            let x = w[j].as_str();
            if past[j] || used[j] || AFTER.contains(&x) {
                continue;
            }
            // "take the wings off".
            if ["off", "away"].contains(&x) {
                m.none = true;
                m.read.push(j);
                break;
            }
            // Only how it is ("longer", "blue"), and not what stands before the next part ("horns, long tails").
            let next_part = w.get(j + 1).is_some_and(|n| limb(n).is_some());
            if !next_part && one_number(x).is_none() && !["more", "fewer", "less"].contains(&x) {
                m.take(w, j, by, true);
                m.none = false;
            }
            break;
        }
    }
    m
}

/// A count of parts by the words around it: none, a number, more or fewer by `step`, else (the part named
/// alone) at least `least`.
fn count(now: f32, m: &Mods, step: f32, least: f32) -> Option<f32> {
    if m.none {
        Some(0.0)
    } else if let Some(n) = m.num {
        Some(n)
    } else if m.more {
        Some((now + step).max(least))
    } else if m.fewer {
        Some((now - step).max(0.0))
    } else if m.bare() && now < least {
        Some(least)
    } else {
        None
    }
}

/// A length by the words around its part: none of it, longer or shorter, else (the part named alone, or
/// "more") there at all: `floor`.
fn length(now: f32, m: &Mods, floor: f32) -> Option<f32> {
    if m.none {
        Some(0.0)
    } else if let Some(g) = m.grow {
        Some(if g >= 1.0 {
            (now * g).max(floor * g / 1.6)
        } else {
            now * g
        })
    } else if m.more {
        Some((now * 1.4).max(floor))
    } else if now == 0.0 {
        Some(floor)
    } else {
        None
    }
}

/// What a line asks of one kind.
#[derive(Default)]
struct Traits {
    /// The fields of the kind's item in a patch of the creatures.
    fields: Map<String, Value>,
    /// A size by name or number was given ("colossal", "size 5").
    sized: bool,
}

/// What the words of a line ask of a kind, as the fields of its patch item; the words read are marked in
/// `used`. `past`: the words that name creatures; `by`: the factors (`multipliers`). `own`: also the
/// wordings the old rules read as the settings of all creatures (plain size words, speed, bite, health,
/// body and eye colour); without it those words stay unread.
fn traits_in(
    w: &[String],
    past: &[bool],
    by: &[Option<f32>],
    used: &mut [bool],
    kind: &Kind,
    own: bool,
) -> Traits {
    use BodyField as F;
    let b = &kind.body;
    let mut t = Traits::default();
    let put = |t: &mut Traits, f: F, v: f32| {
        t.fields.insert(f.def().id.into(), dec(v));
    };
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let not = |i: usize| i > 0 && is(i - 1, &["no", "not", "stop", "never", "dont", "without"]);
    // What a noun at `i` is set to ("size 3", "the speed of the spiders to 2": that number, exactly) or how
    // it moves from `now` ("increase the health", "less speed", "normal size"), and where the words that
    // say so stand.
    let amount = |i: usize, now: f32, used: &[bool]| -> Option<(f32, bool, usize)> {
        const BETWEEN: [&str; 9] = ["to", "of", "the", "at", "is", "be", "as", "should", "s"];
        let mut j = i + 1;
        while j < w.len() && j <= i + 6 && (past[j] || BETWEEN.contains(&w[j].as_str())) {
            j += 1;
        }
        if let Some(n) = w.get(j).and_then(|x| one_number(x))
            && !used[j]
            && !is(j + 1, &["times", "x"])
        {
            return Some((n, true, j));
        }
        let word =
            |list: &[&str]| (0..w.len()).find(|j| !used[*j] && list.contains(&w[*j].as_str()));
        if let Some(j) = word(&["normal", "default", "usual", "regular", "reset"]) {
            return Some((1.0, true, j));
        }
        if let Some(j) = word(&["increase", "raise", "boost", "more", "higher", "extra"]) {
            return Some((if now < 0.1 { 1.0 } else { now * 1.5 }, false, j));
        }
        word(&["decrease", "reduce", "lower", "less"]).map(|j| (now / 1.5, false, j))
    };
    // How it stands and moves, what it is made of.
    for i in 0..w.len() {
        if used[i] {
            continue;
        }
        let read = match w[i].as_str() {
            // "on two legs", "on their hind legs", "on all fours".
            "legs"
                if is(i.wrapping_sub(1), &["two", "hind"]) && w[..i].iter().any(|x| x == "on") =>
            {
                put(&mut t, F::Upright, 1.0);
                2
            }
            "fours" => {
                put(&mut t, F::Upright, 0.0);
                2
            }
            "upright" | "erect" | "bipedal" => {
                put(&mut t, F::Upright, if not(i) { 0.0 } else { 1.0 });
                1
            }
            "fly" | "flies" | "flying" | "float" | "floats" | "floating" | "hover" | "hovers"
            | "hovering" | "levitate" | "airborne" => {
                let now = b.get(F::Hover);
                let high = w.iter().any(|x| x == "higher" || x == "high");
                let low = w.iter().any(|x| x == "lower" || x == "low");
                put(
                    &mut t,
                    F::Hover,
                    match (not(i), now > 0.0) {
                        (true, _) => 0.0,
                        (_, false) => 2.0,
                        (_, true) if high => now * 1.5,
                        (_, true) if low => now / 1.5,
                        (_, true) => now,
                    },
                );
                1
            }
            "ground" | "land" | "grounded" => {
                put(&mut t, F::Hover, 0.0);
                1
            }
            "metal" | "metallic" | "robotic" | "steel" | "chrome" | "iron" => {
                put(&mut t, F::Metal, if not(i) { 0.0 } else { 1.0 });
                1
            }
            "furry" | "fur" if !w.iter().any(|x| x == "color" || x == "colour") => {
                put(&mut t, F::Metal, 0.0);
                1
            }
            "glow" | "glows" | "glowing" | "shine" | "shining" | "luminous" => {
                put(&mut t, F::Glow, if not(i) { 0.0 } else { 0.8 });
                1
            }
            _ => 0,
        };
        if read > 0 {
            used[i + 1 - read.min(i + 1)..=i].fill(true);
        }
        if read > 0 && not(i) {
            used[i - 1] = true;
        }
    }
    // The parts of the body, each with the words around it.
    let long = b.get(F::BodyLength);
    let counts = [
        (Limb::Legs, F::Legs, 2.0, 0.0),
        (Limb::Heads, F::Heads, 1.0, 0.0),
        (Limb::Horns, F::Horns, 2.0, 2.0),
        (Limb::Spikes, F::Spikes, 3.0, 6.0),
        (Limb::Eyes, F::EyePairs, 1.0, 0.0),
        (Limb::Arms, F::Arms, 1.0, 1.0),
        (Limb::Segments, F::Segments, 1.0, 0.0),
    ];
    let lengths = [
        (Limb::Neck, F::NeckLength, 0.6 * long),
        (Limb::Wings, F::Wings, 2.3 * long + 0.6),
        (Limb::Tail, F::TailLength, 0.5 * long),
        (Limb::Ears, F::Ears, 0.15 * long),
        (Limb::Snout, F::Snout, 0.25 * long),
    ];
    let grows = [
        (Limb::Legs, F::LegLength),
        (Limb::Heads, F::HeadSize),
        (Limb::Horns, F::HornLength),
        (Limb::Eyes, F::EyeSize),
        (Limb::Body, F::BodyLength),
    ];
    let wides = [(Limb::Legs, F::LegThickness), (Limb::Body, F::BodyWidth)];
    let mut colors: Vec<(&str, &str)> = Vec::new();
    for at in 0..w.len() {
        let Some(part) = limb(&w[at]).filter(|_| !used[at]) else {
            continue;
        };
        let m = mods_at(w, at, past, by, used);
        if part == Limb::Pack {
            // "bigger packs" of a kind; the word alone is a word for the creatures.
            if let Some(g) = m.grow.filter(|_| own) {
                let f = if g >= 1.0 { 1.5 } else { 1.0 / 1.5 };
                t.fields.insert("pack_size".into(), dec(kind.pack * f));
                used[at] = true;
                m.read.iter().for_each(|j| used[*j] = true);
            }
            continue;
        }
        // The eyes' colour alone is the old rules' wish for all creatures.
        let only_color = m.color.is_some() && m.read.len() == 1;
        if part == Limb::Eyes && only_color && !own {
            continue;
        }
        used[at] = true;
        m.read.iter().for_each(|j| used[*j] = true);
        if let Some((_, f, step, least)) = counts.iter().find(|c| c.0 == part) {
            let now = b.get(*f);
            // Eyes and arms come in pairs, legs are counted one by one.
            let per_pair = matches!(part, Limb::Eyes | Limb::Arms);
            let num = m.num.map(|n| match (per_pair, m.pairs) {
                (true, false) => (n / 2.0).ceil(),
                (false, true) => n * 2.0,
                _ => n,
            });
            let asked = Mods {
                num,
                none: m.none,
                more: m.more,
                fewer: m.fewer,
                read: m.read.clone(),
                ..Mods::default()
            };
            let value = match by[at] {
                Some(times) => Some(now * times),
                None => count(now, &asked, *step, *least),
            };
            // Long horns on a head without any: two of them.
            let grown = m.grow.is_some() && now < *least;
            if let Some(v) = value.or(grown.then_some(*least)) {
                put(&mut t, *f, v);
            }
        }
        if let Some((_, f, floor)) = lengths.iter().find(|l| l.0 == part)
            && let Some(v) = length(b.get(*f), &m, *floor)
        {
            put(&mut t, *f, v);
        }
        if let Some(g) = m.grow
            && let Some((_, f)) = grows.iter().find(|g| g.0 == part)
        {
            put(&mut t, *f, b.get(*f) * g);
        }
        if let Some(wide) = m.wide
            && let Some((_, f)) = wides.iter().find(|x| x.0 == part)
        {
            put(&mut t, *f, b.get(*f) * wide);
        }
        if let Some(c) = m.color {
            colors.push((
                if part == Limb::Eyes {
                    "eye_color"
                } else {
                    "second_color"
                },
                c,
            ));
        }
    }
    // Its size: a number, a name, bigger or smaller.
    let mut size = None;
    for i in 0..w.len() {
        if used[i] {
            continue;
        }
        let x = w[i].as_str();
        let old = BIG.contains(&x) || SMALL.contains(&x);
        let very = i > 0 && VERY.contains(&w[i - 1].as_str());
        let now = size.unwrap_or(kind.size);
        let named = SIZES.iter().find(|s| s.0.contains(&x)).map(|s| s.1);
        let next = w
            .get(i + 1)
            .and_then(|n| one_number(n))
            .filter(|_| !used[i + 1]);
        // "set the size of the spiders to 3", "increase the size of the dogs".
        let asked = (own && x == "size").then(|| amount(i, now, used)).flatten();
        let (new, sized, read) = match (x, by[i]) {
            ("size" | "sized", Some(times)) => (now * times, false, 1),
            ("size", None) if next.is_some() => (next.unwrap_or(1.0), true, 2),
            ("size" | "sized", None) if i > 0 && is(i - 1, &["normal", "usual", "regular"]) => {
                used[i - 1] = true;
                (1.0, true, 1)
            }
            ("size", None) if asked.is_some() => {
                let (value, exact, at) = asked.unwrap_or((now, false, i));
                used[at] = true;
                (value, exact, 1)
            }
            ("shrink", _) => (now / by[i].unwrap_or(1.5), false, 1),
            ("enlarge", _) => (now * by[i].unwrap_or(1.5), false, 1),
            ("big" | "bigger" | "large" | "larger", Some(times)) => (now * times, false, 1),
            ("small" | "smaller", Some(times)) => (now / times.max(0.01), false, 1),
            ("bigger" | "larger", None) if own => (now * if very { 2.0 } else { 1.5 }, false, 1),
            ("smaller", None) if own => (now / if very { 2.0 } else { 1.5 }, false, 1),
            (_, None) if named.is_some() && (own || !old) => (named.unwrap_or(1.0), true, 1),
            _ => continue,
        };
        size = Some(new);
        t.sized |= sized;
        used[i..i + read].fill(true);
    }
    if let Some(size) = size {
        t.fields.insert("size".into(), dec(size));
    }
    // The whole body: fat or thin, long or short, tall.
    for i in 0..w.len() {
        if used[i] {
            continue;
        }
        let times = by[i].unwrap_or(1.5);
        let (f, factor) = match w[i].as_str() {
            "fat" | "fatter" | "chubby" | "wide" | "wider" => (F::BodyWidth, times),
            "thin" | "thinner" | "skinny" | "slim" | "slimmer" => (F::BodyWidth, 1.0 / times),
            "long" | "longer" => (F::BodyLength, times),
            "short" | "shorter" => (F::BodyLength, 1.0 / times),
            "tall" | "taller" => (F::LegLength, times),
            _ => continue,
        };
        put(&mut t, f, b.get(f) * factor);
        used[i] = true;
    }
    // Its strength, as factors of the kind.
    for i in 0..w.len() {
        if used[i] || !own {
            continue;
        }
        let x = w[i].as_str();
        let very = i > 0 && VERY.contains(&w[i - 1].as_str());
        let step = by[i].unwrap_or(if very { 2.0 } else { 1.5 });
        // "more health", "less speed", "double the damage", "set the speed of the spiders to 2".
        let noun = match x {
            "speed" => Some("speed"),
            "health" | "hp" => Some("health"),
            "damage" | "bite" => Some("bite"),
            "sight" | "vision" => Some("sight"),
            "smartness" | "intelligence" => Some("smartness"),
            _ => None,
        };
        let now_of = |field: &str| match field {
            "speed" => kind.speed,
            "bite" => kind.bite,
            "health" => kind.health,
            "sight" => kind.sight,
            _ => kind.smart,
        };
        let less = i > 0 && is(i - 1, &["less", "lower", "fewer"]);
        let (field, value) =
            if let Some((_, field, up)) = QUALITIES.iter().find(|q| q.0.contains(&x)) {
                // From nothing ("harmless") a "deadly" is normal strength and more.
                if *up && now_of(field) < 0.1 {
                    t.fields.insert((*field).into(), dec(step));
                    used[i] = true;
                    continue;
                }
                (*field, if *up { step } else { 1.0 / step })
            } else if let Some(field) = noun {
                let now = now_of(field);
                if let Some(times) = by[i] {
                    (field, if less { 1.0 / times.max(0.01) } else { times })
                } else if let Some((value, _, at)) = amount(i, now, used) {
                    used[at] = true;
                    used[i] = true;
                    t.fields.insert(field.into(), dec(value));
                    continue;
                } else {
                    continue;
                }
            } else if x == "harmless" {
                t.fields.insert("bite".into(), dec(0.0));
                used[i] = true;
                continue;
            } else if x == "blind" {
                t.fields.insert("sight".into(), dec(0.2));
                used[i] = true;
                continue;
            } else {
                continue;
            };
        t.fields.insert(field.into(), dec(now_of(field) * value));
        used[i] = true;
    }
    // Its colours: of the parts, then of the body (a second one: legs, snout, horns).
    let natural = w
        .iter()
        .enumerate()
        .find(|(i, x)| !used[*i] && ["natural", "normal", "original"].contains(&x.as_str()));
    let about_color = |x: &String| ["color", "colour", "colors", "colours"].contains(&x.as_str());
    if own
        && let Some((i, _)) = natural
        && w.iter().any(about_color)
    {
        colors.push(("color", "natural"));
        used[i] = true;
        (0..w.len())
            .filter(|j| about_color(&w[*j]))
            .for_each(|j| used[j] = true);
    }
    for i in 0..w.len() {
        let Some(c) = COLORS.iter().find(|c| !used[i] && c.0 == w[i]) else {
            continue;
        };
        let taken = colors.iter().any(|(id, _)| *id == "color");
        if !taken && !own {
            continue;
        }
        colors.push((if taken { "second_color" } else { "color" }, c.1));
        used[i] = true;
    }
    for (id, color) in colors {
        t.fields.entry(id).or_insert_with(|| color.into());
    }
    t
}

/// A name a line gives a new kind ("a creature called shredder: ..."): up to three words after "called" or
/// "named", ended by a comma, a colon or a little word. Its words are marked as read.
fn called_name(line: &str, w: &[String], used: &mut [bool]) -> Option<String> {
    const END: [&str; 16] = [
        "with", "that", "which", "who", "and", "it", "is", "as", "a", "an", "the", "of", "in",
        "here", "please", "having",
    ];
    let lower = line.to_lowercase();
    let bare = |t: &str| t.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let mut tokens = lower.split_whitespace();
    tokens
        .by_ref()
        .find(|t| ["called", "named"].contains(&bare(t).as_str()))?;
    let mut name: Vec<String> = Vec::new();
    for t in tokens {
        let word = bare(t);
        if word.is_empty() || END.contains(&word.as_str()) || name.len() == 3 {
            break;
        }
        name.push(word);
        if t.ends_with([':', ',', ';', '.', '!']) {
            break;
        }
    }
    let name = creatures::clean_name(&name.join(" "))?;
    let at = w.iter().position(|x| x == "called" || x == "named")?;
    let end = (at + 1 + name.split(' ').count()).min(w.len());
    used[at..end].fill(true);
    Some(name)
}

/// How many creatures a spawn asks for: a number not read yet, a word for some, else three of a plural and
/// one of a singular (`several`).
fn spawn_count(w: &[String], used: &mut [bool], several: bool) -> u32 {
    const SOME: [(&str, f32); 8] = [
        ("few", 3.0),
        ("some", 3.0),
        ("several", 4.0),
        ("pack", 4.0),
        ("many", 8.0),
        ("swarm", 12.0),
        ("horde", 15.0),
        ("army", 20.0),
    ];
    let said = (0..w.len()).filter(|i| !used[*i]).find_map(|i| {
        let n = one_number(&w[i]).or_else(|| SOME.iter().find(|s| s.0 == w[i]).map(|s| s.1))?;
        Some((i, n))
    });
    let n = match said {
        Some((i, n)) => {
            used[i] = true;
            n
        }
        None if several => 3.0,
        None => 1.0,
    };
    n.round().clamp(1.0, SPAWN_MOST as f32) as u32
}

/// "I want (some giant) spiders", "we need bears", "I would like a dragon": a wish for the creatures named
/// right after it, with nothing but what they are like between ("I need help with the dogs" is none).
fn wants(w: &[String], past: &[bool]) -> bool {
    (0..w.len()).any(|i| {
        let x = w[i].as_str();
        let wish = ["want", "need", "wanna"].contains(&x)
            || (x == "like" && i > 0 && ["would", "d"].contains(&w[i - 1].as_str()));
        let like = |j: &usize| {
            let x = w[*j].as_str();
            FILL.contains(&x)
                || one_number(x).is_some()
                || COLORS.iter().any(|c| c.0 == x)
                || SIZES.iter().any(|s| s.0.contains(&x))
                || BIG.contains(&x)
                || SMALL.contains(&x)
        };
        wish && (i + 1..w.len().min(i + 7))
            .find(|j| past[*j] || !like(j))
            .is_some_and(|j| past[j])
    })
}

/// "There are no wolves."
fn none_of(name: &str) -> String {
    format!("There are no {}.", creatures::plural(name))
}

/// Whether "the dogs" of a line are all creatures: the game's old word for them, when no kind is one of
/// dogs ("make the dogs pink" after "turn the dogs into spiders") and the line neither brings dogs in nor
/// sends them off.
fn dogs_mean_all(w: &[String], kinds: &[Kind]) -> bool {
    const BRING: [&str; 7] = [
        "add",
        "bring",
        "introduce",
        "include",
        "create",
        "another",
        "new",
    ];
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let named = mentions(w, kinds);
    let mut past = vec![false; w.len()];
    for (at, len, _) in &named {
        past[*at..at + len].fill(true);
    }
    for (i, x) in w.iter().enumerate() {
        past[i] |= CREATURE.contains(&x.as_str()) || PET.contains(&x.as_str());
    }
    let parts = w.iter().any(|x| limb(x).is_some_and(|l| l != Limb::Pack));
    let leave = (has(&REMOVE) || has(&GONE)) && !parts;
    let brings = has(&BRING)
        || wants(w, &past)
        || polite(w)
        || has(&["there"])
        || has(&SPAWN)
        || has(&PUT)
        || has(&PET)
        || has(&KILL)
        || leave;
    !brings
        && named.iter().any(|(at, _, n)| {
            matches!(n, Named::New(Species::Dog, _))
                && DOG.contains(&w[*at].as_str())
                && (at.saturating_sub(3)..*at)
                    .rev()
                    .take_while(|j| !past[*j])
                    .any(|j| ["the", "these", "those"].contains(&w[j].as_str()))
        })
}

/// What a line asks of the kinds of creatures that the old rules cannot say: a kind added, removed, changed
/// in its body, size, colours, strength or share, the pets' kind, creatures spawned or cleared. None when
/// the line asks nothing of that (the old rules read it then). `force`: also when all it asks is what the
/// old rules read as settings of all creatures ("the creatures twice as fast"), put on the kinds instead.
/// A line without any command word is a wish only when it is nothing but what it asks for ("purple
/// spiders", "three heads", "five spiders please"); a remark ("there are spiders here") is none.
fn creature_wish(line: &str, tuning: &Tuning, force: bool) -> Option<Reading> {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let place = |list: &[&str]| w.iter().position(|x| list.contains(&x.as_str()));
    // Trees, people and clearly named fine parameters have their own rules.
    if has(&TREES)
        || has(&RIVAL)
        || has(&STRANGER)
        || (crate::params::find(line).is_some_and(|(_, score)| score >= 2.5)
            && change_in(line).is_some())
    {
        return None;
    }
    let kinds = tuning.kinds();
    let named = mentions(&w, kinds);
    let mut used = vec![false; w.len()];
    let mut past = vec![false; w.len()];
    for (at, len, _) in &named {
        past[*at..at + len].fill(true);
    }
    for (i, x) in w.iter().enumerate() {
        if CREATURE.contains(&x.as_str()) || PET.contains(&x.as_str()) {
            past[i] = true;
        }
    }
    let all_dogs = dogs_mean_all(&w, kinds);
    let everyone = all_dogs || w.iter().any(|x| CREATURE.contains(&x.as_str()));
    let subject = past.iter().any(|p| *p);
    // Without a creature named, a wish about the player is none about creatures.
    if !subject && has(&["me", "i", "my", "myself", "player"]) {
        return None;
    }
    let mut old: Vec<usize> = Vec::new();
    let mut new: Vec<(Species, String)> = Vec::new();
    for (_, _, n) in &named {
        match n {
            Named::Kind(k) if !old.contains(k) => old.push(*k),
            Named::New(base, _) if all_dogs && *base == Species::Dog => {}
            Named::New(base, name) if new.iter().all(|n| n.1 != *name) => {
                new.push((*base, name.clone()));
            }
            _ => {}
        }
    }
    // A command word makes a line a wish; without one it must be nothing but what it asks for.
    let wanted = wants(&w, &past);
    // "Let there be elephants", "there should be ghosts".
    let there_be = (0..w.len()).any(|i| {
        is(i, &["there"])
            && (is(i + 1, &["be"])
                || (is(i + 1, &["should", "must", "shall"]) && is(i + 2, &["be"])))
    });
    let verbal = has(&TRIGGERS) || has(&VERBS) || polite(&w) || wanted || there_be;
    // The words read so far: the creatures' names. What is left at the end was not understood.
    let finish = |mut commands: Vec<Command>, mut used: Vec<bool>| {
        for (i, p) in past.iter().enumerate() {
            used[i] |= *p;
        }
        // A remark: no command word, and words that are no part of a wish.
        if !verbal && (0..w.len()).any(|i| !used[i] && !GLUE.contains(&w[i].as_str())) {
            return None;
        }
        let unread = |i: usize| !used[i] && !FILL.contains(&w[i].as_str());
        let rest: Vec<String> = (0..w.len())
            .filter(|i| unread(*i))
            .map(|i| w[i].clone())
            .collect();
        // A verb the rules do not know, or a "not" they did not read, may turn the wish around: they do
        // nothing then.
        const HM: [&str; 13] = [
            "um", "uh", "er", "erm", "hm", "hmm", "oh", "well", "alright", "right", "yes", "yeah",
            "sure",
        ];
        let lead = (0..w.len()).find(|i| !is(*i, &LEAD) && !is(*i, &HM));
        if lead.is_some_and(unread) || rest.iter().any(|x| NEGATIONS.contains(&x.as_str())) {
            commands.clear();
        }
        Some(Reading {
            commands,
            whole: rest.is_empty(),
            rest,
        })
    };
    let mark = |used: &mut Vec<bool>, list: &[&str]| {
        for (i, x) in w.iter().enumerate() {
            used[i] |= list.contains(&x.as_str());
        }
    };
    let patch = |items: Vec<Value>| Command::Patch(json!({ "creatures": items }));
    let item = |name: &str, fields: Map<String, Value>| {
        let mut map = Map::new();
        map.insert("name".into(), name.into());
        map.extend(fields);
        Value::Object(map)
    };

    // The eyes' colour and the natural colours with no creature named are all creatures', as the old
    // commands have them: "blue eyes", "natural colours".
    if !subject && !w.iter().any(|x| one_number(x).is_some()) {
        let eyes = has(&["eye", "eyes"]);
        let colours = ["color", "colour", "colors", "colours", "fur"];
        let natural = has(&["natural", "original"]) || (has(&["normal"]) && has(&colours));
        let lone = w.iter().filter(|x| limb(x).is_some()).count() == usize::from(eyes);
        let command = match (eyes, color_in(&w), natural && (eyes || has(&colours))) {
            _ if !lone => None,
            (true, Some(c), _) => Some(Command::EyeColor(Some(c))),
            (true, None, true) => Some(Command::EyeColor(None)),
            (false, None, true) => Some(Command::CreatureColor(None)),
            _ => None,
        };
        if let Some(command) = command {
            mark(&mut used, &["eye", "eyes", "natural", "original", "normal"]);
            mark(&mut used, &colours);
            for (i, x) in w.iter().enumerate() {
                used[i] |= COLORS.iter().any(|c| c.0 == x);
            }
            return finish(vec![command], used);
        }
    }

    // The pets go: "remove my pet dog", "get rid of my pets", "no more pet spiders". Never the kind.
    if let Some(pet) = place(&PET)
        && !has(&["except", "but"])
        && let Some(verb) = w[..pet].iter().rposition(|x| NO_PETS.contains(&x.as_str()))
        && w[verb..pet].iter().all(|x| limb(x).is_none())
    {
        mark(&mut used, &NO_PETS);
        mark(&mut used, &["more", "any", "anymore", "away"]);
        return finish(vec![Command::Tune(Knob::Pets, Change::Off)], used);
    }

    // The living ones drop dead: "kill all creatures", "kill the spiders", "remove all creatures now".
    let now = has(&["remove", "delete"]) && has(&["now"]) && everyone;
    if (has(&KILL) || now) && (subject || has(&["everything", "everyone"])) {
        mark(&mut used, &KILL);
        mark(
            &mut used,
            &[
                "remove",
                "delete",
                "everything",
                "everyone",
                "living",
                "alive",
                "except",
                "but",
            ],
        );
        let clear = |kind: Option<String>| Command::Act(Action::ClearCreatures(kind));
        let mut commands = Vec::new();
        if everyone || named.is_empty() {
            commands.push(clear(None));
        } else {
            commands.extend(old.iter().map(|k| clear(Some(kinds[*k].name.clone()))));
            commands.extend(new.iter().map(|n| Command::Say(none_of(&n.1))));
        }
        return finish(commands, used);
    }

    let by = multipliers(&w, &mut used);
    let called = called_name(line, &w, &mut used);
    // The kinds to make: one with a name given, else every preset named that no kind is built on.
    let fresh: Vec<(Option<Species>, String)> = match &called {
        Some(name) if creatures::named(kinds, name).is_none() => {
            let base = new.first().map(|n| n.0);
            let base = base.or_else(|| old.first().map(|k| kinds[*k].body.base));
            vec![(base.or_else(|| creatures::base_of(name)), name.clone())]
        }
        Some(_) => Vec::new(),
        None => new.iter().map(|(b, n)| (Some(*b), n.clone())).collect(),
    };
    // The items of the first `most` kinds to make, each with what the line says of it (they all read the
    // same words).
    let fresh_items = |used: &mut Vec<bool>, share: Option<f32>, most: usize| -> Vec<Value> {
        let start = used.clone();
        let mut made = Vec::new();
        for (base, name) in fresh.iter().take(most) {
            let model = Kind::named(name, base.unwrap_or_default());
            let mut mine = start.clone();
            let mut fields = traits_in(&w, &past, &by, &mut mine, &model, true).fields;
            used.iter_mut().zip(mine).for_each(|(u, m)| *u |= m);
            if let Some(base) = base.filter(|b| creatures::base_of(name) != Some(*b)) {
                fields.insert("base".into(), base.name().into());
            }
            if let Some(share) = share {
                fields.insert("share".into(), dec(share));
            }
            made.push(item(name, fields));
        }
        made
    };
    // What the line says of kinds that live, each reading the same words; `own`: by all its wordings.
    let said_of = |used: &mut Vec<bool>, who: &[usize], own: bool| -> Vec<(usize, Traits)> {
        let start = used.clone();
        let mut said = Vec::new();
        for k in who {
            let mut mine = start.clone();
            said.push((*k, traits_in(&w, &past, &by, &mut mine, &kinds[*k], own)));
            used.iter_mut().zip(mine).for_each(|(u, m)| *u |= m);
        }
        said
    };

    // One creature becomes another: "turn the dogs into spiders", "change the spiders to wolves", "make
    // them spiders", "replace the dogs with bears".
    let to = has(&["turn", "change", "transform", "convert"]) && has(&["to"]);
    let swap = has(&["replace", "swap"]) && has(&["with", "by", "for"]);
    let into = has(&["into", "become", "becomes"]) || to || swap;

    // Creatures in front of the player now: "spawn five giant spiders", "put ten rats in front of me", and a
    // number of them asked for in any way: "give me five spiders", "five spiders please".
    let counted = (0..w.len()).any(|i| {
        const NOT_BETWEEN: [&str; 16] = [
            "as", "than", "of", "size", "sized", "to", "times", "and", "or", "with", "for", "in",
            "kind", "kinds", "sorts", "types",
        ];
        let about = i > 0
            && is(
                i - 1,
                &["size", "speed", "health", "bite", "damage", "sight", "by"],
            );
        let kind = (i + 1..w.len().min(i + 5)).find(|j| named.iter().any(|n| n.0 == *j));
        !used[i]
            && one_number(&w[i]).is_some()
            && !about
            && !is(i + 1, &["times", "x", "percent"])
            && kind
                .is_some_and(|j| (i + 1..j).all(|m| limb(&w[m]).is_none() && !is(m, &NOT_BETWEEN)))
    });
    let summon = (has(&SPAWN) && !has(&GONE))
        || (has(&PUT) && has(&PLACE))
        || (counted
            && !has(&PET)
            && !into
            && !has(&["remove", "delete", "ban", "banish", "rid", "lose"]));
    if summon {
        mark(&mut used, &SPAWN);
        mark(&mut used, &PUT);
        mark(&mut used, &PLACE);
        // "create five wolves", "add ten rats": that many, now.
        if counted {
            mark(&mut used, &ADD);
        }
        let mut commands = Vec::new();
        let mut who: Vec<String> = Vec::new();
        // Kinds that are not there are made, to come only when called.
        let made = fresh_items(&mut used, Some(0.0), fresh.len());
        if !made.is_empty() {
            commands.push(patch(made));
            who.extend(fresh.iter().map(|f| f.1.clone()));
        }
        let mut items = Vec::new();
        for (k, traits) in said_of(&mut used, &old, true) {
            if !traits.fields.is_empty() {
                items.push(item(&kinds[k].name, traits.fields));
            }
            who.push(kinds[k].name.clone());
        }
        if !items.is_empty() {
            commands.push(patch(items));
        }
        if who.is_empty() && everyone {
            who.push(tuning.main_kind().name.clone());
        }
        if who.is_empty() {
            return None;
        }
        // One of a singular ("a dragon"), some of a plural.
        let said = named.first().map(|(at, len, _)| w[at + len - 1].clone());
        let several = said.is_none_or(|x| creatures::singular(&x) != x);
        let count = spawn_count(&w, &mut used, several);
        commands.extend(
            who.into_iter()
                .map(|kind| Command::Act(Action::Spawn { kind, count })),
        );
        return finish(commands, used);
    }

    // The pets' kind: "give me a pet dragon", "my pets are cats", "two pet spiders".
    if has(&PET) && (!fresh.is_empty() || !old.is_empty()) {
        let mut commands = Vec::new();
        let mut doc = Map::new();
        let name = if let Some(made) = fresh_items(&mut used, Some(0.0), 1).pop() {
            doc.insert("creatures".into(), json!([made]));
            fresh[0].1.clone()
        } else {
            let kind = &kinds[old[0]];
            let fields = traits_in(&w, &past, &by, &mut used, kind, true).fields;
            if !fields.is_empty() {
                doc.insert("creatures".into(), json!([item(&kind.name, fields)]));
            }
            kind.name.clone()
        };
        if tuning.pet_kind().name != name {
            doc.insert("pet_kind".into(), name.into());
        }
        if !doc.is_empty() {
            commands.push(Command::Patch(Value::Object(doc)));
        }
        // "two pet spiders": that many; "a pet dragon": one more; "my pets are cats": those there are, at
        // least one.
        let number = (0..w.len()).find(|i| !used[*i] && one_number(&w[*i]).is_some());
        let pets = tuning.get(Knob::Pets);
        if let Some(i) = number {
            used[i] = true;
            let n = one_number(&w[i]).unwrap_or(1.0);
            commands.push(Command::Tune(Knob::Pets, Change::Set(n)));
        } else if has(&["pet", "companion", "buddy"]) && !has(&["is", "become", "into"]) {
            commands.push(Command::Tune(Knob::Pets, Change::Add(1.0)));
        } else if pets < 1.0 {
            commands.push(Command::Tune(Knob::Pets, Change::Set(1.0)));
        }
        mark(&mut used, &FRIENDLY);
        mark(&mut used, &["my", "our", "are", "is"]);
        if commands.is_empty() {
            return None;
        }
        return finish(commands, used);
    }
    // A pet of a creature nobody knows ("give me a pet unicorn"): no pet of another kind instead.
    if verbal
        && let Some(pet) = place(&PET)
        && let Some(x) = w.get(pet + 1).map(String::as_str)
    {
        const KNOWN: [&[&str]; 9] = [
            &TRIGGERS, &OFF, &ON, &NORMAL, &UP, &DOWN, &PET, &FRIENDLY, &HOSTILE,
        ];
        let known = FILL.contains(&x)
            || KNOWN.iter().any(|list| list.contains(&x))
            || one_number(x).is_some()
            || ["count", "number", "mode", "limit", "amount"].contains(&x);
        if !known {
            return Some(Reading {
                commands: vec![Command::Say(format!("I know no creature called {x}."))],
                whole: false,
                rest: Vec::new(),
            });
        }
    }

    // Where the wording turns ("into"), and what the creatures become: the first one named after it;
    // without such a word ("make them spiders") the last one named, with creatures named before it and
    // nothing between them but what it is like.
    let pivot = place(&["into", "become", "becomes"])
        .or_else(|| place(&["to"]).filter(|_| to))
        .or_else(|| place(&["with", "by", "for"]).filter(|_| swap));
    let target = match pivot {
        Some(p) => named.iter().find(|n| n.0 > p),
        None if has(&["make", "turn", "change"]) => named.last().filter(|n| {
            const NOT_BETWEEN: [&str; 14] = [
                "than", "as", "and", "or", "of", "for", "with", "from", "at", "near", "plus", "to",
                "in", "by",
            ];
            (0..n.0).rev().find(|j| past[*j]).is_some_and(|b| {
                (b + 1..n.0).all(|j| !is(j, &NOT_BETWEEN) && limb(&w[j]).is_none())
            })
        }),
        None => None,
    };
    if called.is_none()
        && let Some((target_at, _, what)) = target
    {
        let before = pivot.unwrap_or(*target_at);
        let sources: Vec<&Named> = named
            .iter()
            .filter(|n| n.0 < before)
            .map(|n| &n.2)
            .collect();
        // "The dogs", "them", "the creatures" are all creatures, as the old command has it ("turn the dogs
        // into spiders"); another kind named among several is that kind alone, and so is a kind of dogs in
        // the new wordings ("replace the dogs with wolves").
        let dogs = named.iter().any(|n| {
            n.0 < before
                && DOG.contains(&w[n.0].as_str())
                && !(swap && matches!(n.2, Named::Kind(_)))
        });
        let all = everyone || dogs || sources.is_empty() || kinds.len() == 1;
        mark(
            &mut used,
            &["transform", "convert", "replace", "swap", "instead"],
        );
        if let Some(p) = pivot {
            used[p] = true;
        }
        // The kinds that go, and the ones spoken of that are not there.
        let mut leave: Vec<usize> = Vec::new();
        let mut absent: Vec<Command> = Vec::new();
        for source in &sources {
            match source {
                Named::Kind(k) if !all && !leave.contains(k) => leave.push(*k),
                Named::New(_, name) if !all => absent.push(Command::Say(none_of(name))),
                _ => {}
            }
        }
        let gone = |leave: &[usize]| -> Vec<Value> {
            leave
                .iter()
                .map(|k| json!({"name": kinds[*k].name, "remove": true}))
                .collect()
        };
        match what {
            Named::New(base, name) => {
                let model = Kind::named(name, *base);
                let mut fields = traits_in(&w, &past, &by, &mut used, &model, true).fields;
                if all && fields.is_empty() && *base.name() == **name {
                    return finish(vec![Command::Species(*base)], used);
                }
                if all {
                    // In the colours the creatures had, as the old rule keeps them.
                    let was = tuning.main_kind().body;
                    for (id, color) in [("color", was.color), ("eye_color", was.eyes)] {
                        if color.is_some() {
                            fields.entry(id).or_insert_with(|| color_text(color).into());
                        }
                    }
                    let doc =
                        json!({"creatures": {"replace": true, "kinds": [item(name, fields)]}});
                    return finish(vec![Command::Patch(doc)], used);
                }
                let mut commands = absent;
                if !leave.is_empty() {
                    let mut items = gone(&leave);
                    items.push(item(name, fields));
                    commands.insert(0, patch(items));
                }
                return finish(commands, used);
            }
            Named::Kind(k) => {
                let kind = &kinds[*k];
                let fields = traits_in(&w, &past, &by, &mut used, kind, true).fields;
                if all && fields.is_empty() && *kind == Kind::preset(kind.body.base) {
                    return finish(vec![Command::Species(kind.body.base)], used);
                }
                if all {
                    leave = (0..kinds.len()).filter(|i| i != k).collect();
                }
                leave.retain(|i| i != k);
                let mut items = gone(&leave);
                if !fields.is_empty() || items.is_empty() {
                    items.push(item(&kind.name, fields));
                }
                let mut commands = absent;
                commands.insert(0, patch(items));
                return finish(commands, used);
            }
        }
    }

    let parts = w.iter().any(|x| limb(x).is_some_and(|l| l != Limb::Pack));
    let several = kinds.len() > 1;
    // Only these kinds stay: "only spiders", "no dogs, only spiders", "remove everything except the spiders".
    let only = place(&["only", "except", "solely", "exclusively"]).or_else(|| {
        w.windows(2)
            .position(|p| {
                ["nothing", "everything", "all", "anything"].contains(&p[0].as_str())
                    && p[1] == "but"
            })
            .map(|i| i + 1)
    });
    if let Some(only) = only
        && !parts
        && called.is_none()
        && !has(&["few", "rare", "rarely", "hardly", "seldom"])
    {
        let denied =
            |at: usize| (at.saturating_sub(2)..at).any(|j| is(j, &["no", "not", "without"]));
        let mut stay: Vec<String> = Vec::new();
        for (at, _, what) in named.iter().filter(|n| n.0 > only && !denied(n.0)) {
            let name = match what {
                Named::Kind(k) => &kinds[*k].name,
                Named::New(_, name) => name,
            };
            if !stay.contains(name) && *at > only {
                stay.push(name.clone());
            }
        }
        // Nothing else is asked of them ("make only the spiders giant" is no such wish).
        let model = stay
            .first()
            .map(|name| match creatures::named(kinds, name) {
                Some(k) => kinds[k].clone(),
                None => Kind::named(name, creatures::base_of(name).unwrap_or_default()),
            });
        let plain = model.is_some_and(|model| {
            traits_in(&w, &past, &by, &mut used.clone(), &model, true)
                .fields
                .is_empty()
        });
        if plain {
            mark(&mut used, &REMOVE);
            mark(
                &mut used,
                &[
                    "only",
                    "except",
                    "solely",
                    "exclusively",
                    "but",
                    "nothing",
                    "everything",
                    "anything",
                    "keep",
                    "leave",
                    "more",
                ],
            );
            let items: Vec<Value> = stay.iter().map(|name| json!({"name": name})).collect();
            let doc = json!({"creatures": {"replace": true, "kinds": items}});
            return finish(vec![Command::Patch(doc)], used);
        }
    }

    // A kind goes: "remove the spiders", "no more bears", "get rid of the dogs", "make the spiders go away",
    // "drop the snakes". All of them, or the only kind: no creatures at all, as the old rule has it. One that
    // is not there: said so.
    let leaves = has(&REMOVE) || has(&GONE) || (has(&["drop"]) && !has(&PLACE));
    if leaves && !parts && called.is_none() && (!named.is_empty() || everyone) {
        mark(&mut used, &REMOVE);
        mark(&mut used, &GONE);
        mark(
            &mut used,
            &["more", "get", "any", "anymore", "drop", "take", "send"],
        );
        let mut commands = Vec::new();
        if everyone || (!old.is_empty() && old.len() >= kinds.len()) {
            commands.push(Command::Tune(Knob::Dogs, Change::Off));
        } else if !old.is_empty() {
            let items = old
                .iter()
                .map(|k| json!({"name": kinds[*k].name, "remove": true}))
                .collect();
            commands.push(patch(items));
        }
        if !everyone {
            commands.extend(new.iter().map(|n| Command::Say(none_of(&n.1))));
        }
        return finish(commands, used);
    }

    // A kind that is not there, spoken of as one that is ("give the spiders ten legs" with only dogs): the
    // other kinds are not meant, and nothing is made. The AI agent reads it better when it is there.
    let has_add =
        has(&ADD) || wanted || polite(&w) || (has(&["put", "place"]) && !has(&PLACE)) || there_be;
    let the = |at: usize| {
        (at.saturating_sub(3)..at)
            .rev()
            .take_while(|j| !past[*j])
            .any(|j| is(j, &["the", "these", "those"]))
    };
    let absent: Vec<&String> = named
        .iter()
        .filter_map(|n| match &n.2 {
            Named::New(base, _) if all_dogs && *base == Species::Dog => None,
            Named::New(_, name) if the(n.0) || has(&["fewer", "less"]) => Some(name),
            _ => None,
        })
        .collect();
    if !has_add
        && called.is_none()
        && let Some(name) = absent.first()
    {
        if !verbal {
            return None;
        }
        let many = creatures::plural(name);
        let text = format!("There are no {many}. Say \"add {many}\" to bring them in.");
        return Some(Reading {
            commands: vec![Command::Say(text)],
            whole: false,
            rest: Vec::new(),
        });
    }

    // Who the line is about: the kinds it names; the kinds it adds (with an add word, or named plainly with
    // what they shall be like: "purple spiders"); else every kind.
    let mut items: Vec<Value> = Vec::new();
    let mut settings = Map::new();
    let mut took = false;
    // "add two kinds: crabs and ants": the number counts the kinds.
    for i in 0..w.len() {
        used[i] |= one_number(&w[i]).is_some() && is(i + 1, &["kind", "kinds", "sorts", "types"]);
    }
    let made = fresh_items(&mut used, None, fresh.len());
    // A name alone asks nothing ("spiders").
    let bare = |made: &Value| {
        made.as_object()
            .is_some_and(|m| m.keys().all(|k| k == "name" || k == "base"))
    };
    if !verbal && !has_add && made.iter().any(bare) {
        return None;
    }
    // Made without an add word: only when the rules read the whole line (below).
    let implied = !has_add && called.is_none() && !made.is_empty();
    took |= !made.is_empty();
    items.extend(made);
    // "add spiders" when there are spiders: the old rules would turn every creature into one.
    took |= has_add && !old.is_empty() && matches!(parse(line), None | Some(Command::Species(_)));
    mark(&mut used, &ADD);
    mark(&mut used, &["put", "place"]);
    let specific = several && !old.is_empty();
    // "more spiders than dogs" is about their shares; "make the spiders bigger than the dogs" about the
    // first of the two only.
    let share_form = has(&["than"])
        && (0..w.len())
            .any(|i| is(i, &["more", "fewer", "less"]) && past.get(i + 1) == Some(&true));
    let compared = has(&["than"]) && old.len() == 2 && !share_form;
    let targets: Vec<usize> = if compared {
        vec![old[0]]
    } else if !old.is_empty() {
        old.clone()
    } else if items.is_empty() {
        (0..kinds.len()).collect()
    } else {
        Vec::new()
    };
    // What the line says of the kinds: by all its wordings for kinds named among several; for all kinds
    // first only by what the settings cannot do.
    let before = used.clone();
    let mut said = said_of(&mut used, &targets, specific);
    if !specific && (used != before || took || force) && subject {
        used.clone_from(&before);
        said = said_of(&mut used, &targets, true);
    }
    took |= used != before;
    // More, or less, than the other kind has: from the higher, or the lower, of the two.
    if compared && let Some((_, traits)) = said.first_mut() {
        let (mine, other) = (&kinds[old[0]], &kinds[old[1]]);
        let theirs = traits_in(&w, &past, &by, &mut before.clone(), other, true).fields;
        for (id, now) in [
            ("size", mine.size),
            ("speed", mine.speed),
            ("bite", mine.bite),
            ("health", mine.health),
            ("sight", mine.sight),
            ("smartness", mine.smart),
        ] {
            let value = |fields: &Map<String, Value>| fields.get(id).and_then(Value::as_f64);
            if let (Some(a), Some(b)) = (value(&traits.fields), value(&theirs)) {
                let v = if a >= f64::from(now) {
                    a.max(b)
                } else {
                    a.min(b)
                };
                traits.fields.insert(id.into(), dec(v as f32));
            }
        }
    }
    // The mix of the packs: shares of the kinds named, among several.
    let mut shares: Vec<(usize, f32)> = Vec::new();
    if specific && !parts {
        let share = |k: usize| kinds[k].share;
        let others = (0..kinds.len())
            .filter(|k| !old.contains(k))
            .map(share)
            .fold(0.0, f32::max);
        let unread = |x: &str| w.iter().enumerate().any(|(i, y)| y == x && !used[i]);
        let many = w.iter().position(|x| x == "many").and_then(|i| by[i]);
        if w.iter().filter(|x| *x == "half").count() == 2 && old.len() == 2 {
            shares.extend((0..kinds.len()).map(|k| (k, f32::from(u8::from(old.contains(&k))))));
            mark(&mut used, &["half"]);
        } else if share_form && old.len() == 2 {
            let (a, b) = (old[0], old[1]);
            shares.push(if has(&["more"]) {
                (a, share(a).max(share(b) * 2.0).max(1.0))
            } else {
                (a, share(a).min(share(b) / 2.0))
            });
            mark(&mut used, &["more", "fewer", "less", "than"]);
        } else if let Some(times) = many.filter(|_| old.len() == 2 && has(&["as", "than"])) {
            // "twice as many spiders as dogs".
            shares.push((old[0], share(old[1]).max(0.25) * times));
            mark(&mut used, &["many"]);
        } else if has(&["mostly", "mainly", "most"]) {
            shares.extend(old.iter().map(|k| (*k, (others * 4.0).clamp(1.0, 10.0))));
            mark(&mut used, &["mostly", "mainly", "most"]);
        } else if has(&["few", "rare", "rarely", "hardly", "seldom"]) {
            shares.extend(old.iter().map(|k| (*k, (others * 0.25).max(0.05))));
            mark(
                &mut used,
                &["few", "rare", "rarely", "hardly", "seldom", "only"],
            );
        } else if let Some(times) = many {
            shares.extend(old.iter().map(|k| (*k, share(*k).max(0.25) * times)));
            mark(&mut used, &["many"]);
        } else if unread("more") || has(&["many", "lots"]) {
            shares.extend(old.iter().map(|k| (*k, share(*k).max(0.5) * 1.5)));
            mark(&mut used, &["more", "many", "lots"]);
        } else if unread("fewer") || unread("less") {
            shares.extend(old.iter().map(|k| (*k, share(*k) / 1.5)));
            mark(&mut used, &["fewer", "less"]);
        }
        took |= !shares.is_empty();
    }
    // A kind as designed again: "reset the spiders", "make the spiders normal again".
    let again = ["reset", "normal", "default", "original", "usual"];
    if specific
        && items.is_empty()
        && shares.is_empty()
        && said.iter().all(|(_, traits)| traits.fields.is_empty())
        && (0..w.len()).any(|i| !used[i] && is(i, &again))
    {
        mark(&mut used, &again);
        let items = old
            .iter()
            .map(|k| json!({"name": kinds[*k].name, "reset": true}))
            .collect();
        return finish(vec![patch(items)], used);
    }
    if !took {
        return None;
    }
    // A size by name is that size: the size setting of all creatures goes back to normal with it.
    if !specific && said.iter().any(|(_, t)| t.sized) && tuning.get(Knob::Size) != 1.0 {
        settings.insert(Knob::Size.id().into(), json!(1));
    }
    for (k, traits) in said {
        let mut fields = traits.fields;
        if let Some((_, share)) = shares.iter().find(|s| s.0 == k) {
            fields.insert("share".into(), dec(*share));
        }
        // "add spiders" for a kind that only came when called: it comes by itself now.
        if has_add && old.contains(&k) && kinds[k].share == 0.0 {
            fields.entry("share").or_insert_with(|| json!(1));
        }
        if !fields.is_empty() {
            items.push(item(&kinds[k].name, fields));
        }
    }
    for (k, share) in &shares {
        if !targets.contains(k) {
            items.push(json!({"name": kinds[*k].name, "share": dec(*share)}));
        }
    }
    // Nothing to change in the kinds named ("add spiders" when there are spiders): they are named still.
    if items.is_empty() {
        items.extend(old.iter().map(|k| item(&kinds[*k].name, Map::new())));
    }
    let mut doc = Map::new();
    if !settings.is_empty() {
        doc.insert("settings".into(), Value::Object(settings));
    }
    doc.insert("creatures".into(), Value::Array(items));
    let mut reading = finish(vec![Command::Patch(Value::Object(doc))], used)?;
    // A kind nobody asked to add comes only with a line the rules read whole ("let spiders sleep" adds
    // none).
    if implied && !reading.whole {
        reading.commands.clear();
    }
    Some(reading)
}

/// The settings of all creatures that a kind has a number of its own for, and those it has none for.
const OWN_KNOBS: [Knob; 8] = [
    Knob::Dogs,
    Knob::PackSize,
    Knob::DogSpeed,
    Knob::DogBite,
    Knob::DogHealth,
    Knob::DogSight,
    Knob::DogSmart,
    Knob::Size,
];
const ALL_KNOBS: [Knob; 4] = [Knob::Tame, Knob::DogLeap, Knob::DogChase, Knob::Barking];

/// What the rules make of one wish in the game as it is: what it asks of the kinds of creatures
/// (`creature_wish`), else the rules that need no game (`parse`). A line that names creatures is read as a
/// wish about the kinds first; any other line by the old rules first, so "no wings" stays the buildings'
/// (unless a kind has wings: then the buildings' need their word). The old rules never turn all creatures
/// into one species here (every such wording is read with the kinds), and they do not change a setting of
/// all creatures for a line that names one kind among several or a kind that is not there.
fn read_one(line: &str, tuning: &Tuning) -> Reading {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let kinds = tuning.kinds();
    let named = mentions(&w, kinds);
    let specific = kinds.len() > 1 && named.iter().any(|n| matches!(n.2, Named::Kind(_)));
    // "The dogs" as the old word for all creatures is no kind that is missing.
    let all_dogs = dogs_mean_all(&w, kinds);
    let absent = named.iter().any(|n| match n.2 {
        Named::New(base, _) => !(all_dogs && base == Species::Dog),
        Named::Kind(_) => false,
    });
    let plain = |loose: bool| -> Option<Reading> {
        let found = if loose {
            parse(line)
        } else {
            rule(line, false)
        }?;
        let commands = match &found {
            Command::Species(_) => return None,
            Command::Tune(k, _) if OWN_KNOBS.contains(k) && (specific || absent) => return None,
            Command::CreatureColor(_) | Command::EyeColor(_) if specific || absent => return None,
            Command::Tune(k, _) if ALL_KNOBS.contains(k) && specific => {
                let text = format!(
                    "{} is a setting of all creatures: ask it of the creatures, not of one kind.",
                    capital(k.label())
                );
                return Some(Reading {
                    commands: vec![Command::Say(text)],
                    whole: false,
                    rest: Vec::new(),
                });
            }
            _ => vec![found],
        };
        Some(Reading {
            commands,
            whole: !is_compound(line),
            rest: Vec::new(),
        })
    };
    let winged = has(&["wing", "wings"])
        && !has(&[
            "building",
            "buildings",
            "house",
            "houses",
            "city",
            "tower",
            "towers",
        ])
        && kinds.iter().any(|k| k.body.get(BodyField::Wings) > 0.0);
    let found = if about_creatures(&w, kinds) || winged {
        creature_wish(line, tuning, false)
            .or_else(|| plain(true))
            .or_else(|| creature_wish(line, tuning, true))
    } else {
        plain(false)
            .or_else(|| creature_wish(line, tuning, false))
            .or_else(|| plain(true))
    };
    let mut reading = found.unwrap_or_default();
    // "reset the spiders" with one kind: the number of packs as before, and the kind as designed again.
    if reading.commands == [Command::Tune(Knob::Dogs, Change::Normal)]
        && let [kind] = kinds
        && !named.is_empty()
        && *kind != Kind::named(&kind.name, kind.body.base)
    {
        let item = json!({"name": kind.name, "reset": true});
        reading
            .commands
            .push(Command::Patch(json!({ "creatures": [item] })));
    }
    reading
}

/// The parts of a line that each say something of creatures of their own ("make the dogs purple and the
/// spiders green", "add giant wolves and tiny rats"), in order, each a line to read by itself; one part:
/// the line as it is. Parts are cut at commas, "and", "then" and "plus". A part without creatures of its
/// own belongs to the one before ("... with wings and two heads, very fast"); one that only names
/// creatures belongs to the next when that has no command word ("the dogs and the spiders ...", "add
/// wolves, rats and bears"); else a part without a command word gets the verb the part before starts
/// with ("give the dogs wings and the spiders horns").
fn clauses(line: &str, kinds: &[Kind]) -> Vec<String> {
    /// Verbs a part hands on to the next.
    const CARRY: [&str; 34] = [
        "make",
        "give",
        "add",
        "turn",
        "set",
        "change",
        "spawn",
        "summon",
        "conjure",
        "release",
        "unleash",
        "send",
        "put",
        "place",
        "bring",
        "remove",
        "delete",
        "kill",
        "slay",
        "destroy",
        "paint",
        "create",
        "introduce",
        "include",
        "ban",
        "banish",
        "increase",
        "decrease",
        "double",
        "triple",
        "halve",
        "shrink",
        "enlarge",
        "want",
    ];
    // Where the parts are cut.
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for token in line.split_whitespace() {
        let at = token.as_ptr() as usize - line.as_ptr() as usize;
        let bare = token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if ["and", "then", "plus"].contains(&bare.as_str()) {
            cuts.push((start, at));
            start = at + token.len();
        } else if token.ends_with([',', ';']) {
            cuts.push((start, at + token.len()));
            start = at + token.len();
        }
    }
    cuts.push((start, line.len()));
    cuts.retain(|(from, to)| line[*from..*to].chars().any(char::is_alphanumeric));
    // A part: whether it names creatures of its own (not only "them"), has a command word, and has nothing
    // but those; the verb it starts with.
    struct Part {
        subject: bool,
        verbal: bool,
        bare: bool,
        verb: Option<String>,
    }
    let part = |text: &str| -> Part {
        let w = words(text);
        let mut names = vec![false; w.len()];
        for (at, len, _) in mentions(&w, kinds) {
            names[at..at + len].fill(true);
        }
        let noun = |x: &str| {
            PET.contains(&x) || (CREATURE.contains(&x) && !["they", "their", "them"].contains(&x))
        };
        let verb = |x: &str| TRIGGERS.contains(&x) || VERBS.contains(&x);
        let mut lead = None;
        for (i, x) in w.iter().enumerate() {
            let x = x.as_str();
            if names[i] || one_number(x).is_some() {
                break;
            }
            if CARRY.contains(&x) {
                lead = Some(x.to_string());
            } else if !(LEAD.contains(&x) || FILL.contains(&x)) {
                break;
            }
        }
        Part {
            subject: names.iter().any(|n| *n) || w.iter().any(|x| noun(x)),
            verbal: w.iter().any(|x| verb(x)),
            bare: (0..w.len()).all(|i| {
                let x = w[i].as_str();
                names[i] || noun(x) || verb(x) || FILL.contains(&x)
            }),
            verb: lead,
        }
    };
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for (from, to) in cuts {
        let this = part(&line[from..to]);
        let joined = parts.last().is_some_and(|last| {
            let before = part(&line[last.0..last.1]);
            !this.subject || !before.subject || (before.bare && !this.verbal)
        });
        match parts.last_mut().filter(|_| joined) {
            Some(last) => last.1 = to,
            None => parts.push((from, to)),
        }
    }
    if parts.len() < 2 {
        return vec![line.to_string()];
    }
    let mut out = Vec::new();
    let mut verb: Option<String> = None;
    for (from, to) in parts {
        let text = line[from..to].trim().trim_end_matches([',', ';']);
        let this = part(text);
        out.push(match (&verb, this.verbal) {
            (Some(verb), false) => format!("{verb} {text}"),
            _ => text.to_string(),
        });
        if this.verbal {
            verb = this.verb.or(verb);
        }
    }
    out
}

/// What the rules make of a line in the game as it is: a saved game; nothing for a question (`asks`);
/// else its wishes (`read_one`), each part of a line with several (`clauses`) read in the game as the parts
/// before leave it, so "add giant spiders and make the dogs tiny" changes the dogs alone.
pub(crate) fn read(line: &str, tuning: &Tuning) -> Reading {
    if let Some(op) = game_op(line) {
        return Reading {
            commands: vec![Command::Game(op)],
            whole: true,
            rest: Vec::new(),
        };
    }
    if asks(line) {
        return Reading::default();
    }
    let parts = clauses(line, tuning.kinds());
    if parts.len() < 2 {
        return read_one(line, tuning);
    }
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    for part in &parts {
        let mut reading = read_one(part, &game);
        // A part the rules do not read at all is named by its words.
        if reading.commands.is_empty() && reading.rest.is_empty() {
            reading.rest = words(part)
                .into_iter()
                .filter(|x| !FILL.contains(&x.as_str()))
                .collect();
        }
        all.whole &= reading.whole && !reading.commands.is_empty();
        for cmd in &reading.commands {
            match cmd {
                Command::Patch(doc) => {
                    let mut parts = Parts {
                        tuning: &mut game,
                        look: &mut look,
                    };
                    game::apply(doc, &mut parts);
                }
                Command::Tune(k, c) => game.set(*k, changed(*k, game.get(*k), *c)),
                Command::Species(s) => game.set_species(*s),
                Command::CreatureColor(c) => game.paint_creatures(c.map(|c| c.1)),
                Command::EyeColor(c) => game.paint_eyes(c.map(|c| c.1)),
                _ => {}
            }
        }
        all.commands.append(&mut reading.commands);
        all.rest.append(&mut reading.rest);
    }
    all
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
        Command::Act(Action::Spawn { kind, count: 1 }) => {
            format!("Done. {} {kind} is in front of you.", article(kind))
        }
        Command::Act(Action::Spawn { kind, count }) => format!(
            "Done. {} {} are in front of you.",
            capital(&count_word(*count)),
            creatures::plural(kind)
        ),
        Command::Act(Action::ClearCreatures(None)) => {
            "Done. Every creature around you drops dead.".into()
        }
        Command::Act(Action::ClearCreatures(Some(kind))) => format!(
            "Done. The {} around you drop dead.",
            creatures::plural(kind)
        ),
        Command::Say(text) => text.clone(),
        // Answered by the watch from what happened (`game::Report::confirm`, `game::run`).
        Command::Patch(_) | Command::Game(_) => "Done.".into(),
    }
}

/// The AI agent's instructions.
pub(crate) const AGENT_SYSTEM: &str = "You change a survival game for its player. Reply with only one JSON \
object and nothing else: {\"set\": {\"<name>\": <value>, ...}, \"<section>\": {\"<field>\": <value>, ...}, \
\"do\": [<action>, ...], \"say\": \"<one short sentence to the player>\"}. \"set\" takes the names listed, \
values within their ranges. A section is a part of the game that the list shows under its own key: give it \
only when the list has one, with only the fields that change. \"do\" takes the listed things that happen \
once, now. Change only what the player asks for, but everything they ask for; for more or less pick a new \
value relative to the current one. If nothing fits, reply {\"set\": {}, \"say\": \"<why>\"}.";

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
         In \"do\", only when asked: {{\"spawn\": {{\"kind\": \"<name of a kind>\", \"count\": 1 to \
         {SPAWN_MOST}}}}} puts creatures of a kind in front of the player now (a kind that is not there yet: \
         add it under \"creatures\" with \"share\": 0 in the same reply); \"clear_creatures\" lets the \
         living creatures drop dead.\n\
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

/// What the agent's `do` asks for, however it is written: a list of actions or one alone; an action as its
/// name ("clear_creatures") or as an object ({"spawn": {"kind": "spider", "count": 5}}, {"spawn": "spider"},
/// {"action": "spawn", "kind": "spider"}). Unknown ones are skipped.
fn agent_actions(v: &Value) -> Vec<Action> {
    let list = match v {
        Value::Array(list) => list.as_slice(),
        one => std::slice::from_ref(one),
    };
    let clears = |name: &str| {
        ["clear_creatures", "kill_creatures", "kill_all", "clear"].contains(&name.trim())
    };
    let count = |v: Option<&Value>| {
        let n = v.and_then(agent_number).unwrap_or(1.0);
        n.round().clamp(1.0, SPAWN_MOST as f32) as u32
    };
    let named = |v: &Value| v.as_str().and_then(creatures::clean_name);
    // The kind to clear; a word for all of them is no kind.
    let of_kind = |v: &Value| {
        named(v).filter(|k| !["all", "every", "everything", "creatures"].contains(&k.as_str()))
    };
    let mut out = Vec::new();
    for action in list {
        match action {
            Value::String(name) if clears(name) => out.push(Action::ClearCreatures(None)),
            Value::Object(map) => {
                let what = map.get("action").or_else(|| map.get("do"));
                let what = what.and_then(Value::as_str).unwrap_or_default();
                if let Some(spawn) = map.get("spawn").or((what == "spawn").then_some(action)) {
                    let kind = spawn.get("kind").or_else(|| spawn.get("name"));
                    let kind = kind.and_then(named).or_else(|| named(spawn));
                    let n = spawn.get("count").or_else(|| map.get("count"));
                    out.extend(kind.map(|kind| Action::Spawn {
                        kind,
                        count: count(n),
                    }));
                } else if let Some(v) = map.iter().find(|(k, _)| clears(k)).map(|(_, v)| v) {
                    // All of them (true), or those of a kind by its name.
                    match agent_number(v) {
                        Some(n) if n > 0.5 => out.push(Action::ClearCreatures(None)),
                        Some(_) => {}
                        None => {
                            out.push(Action::ClearCreatures(of_kind(v.get("kind").unwrap_or(v))))
                        }
                    }
                } else if clears(what) {
                    out.push(Action::ClearCreatures(map.get("kind").and_then(of_kind)));
                }
            }
            _ => {}
        }
    }
    out
}

/// The agent's answer as commands and its sentence for the player (unknown names and bad values are
/// skipped; the JSON may be wrapped in other text or a code fence). Names are read from `set` and from next to
/// it; a section of the game document becomes one `Command::Patch`; `do` (also `spawn` and
/// `clear_creatures` next to it) becomes `Command::Act`s. A reset, a new or a loaded game comes first, what
/// happens now after the changes, and a save last, so the rest of the answer applies between them.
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
            "do" | "actions" => {
                commands.extend(agent_actions(v).into_iter().map(Command::Act));
                None
            }
            "spawn" | "clear_creatures" => {
                let mut action = Map::new();
                action.insert(name.clone(), v.clone());
                let action = Value::Object(action);
                commands.extend(agent_actions(&action).into_iter().map(Command::Act));
                None
            }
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
        Command::Act(_) => 2,
        Command::Game(GameOp::Save(_)) => 3,
        _ => 1,
    });
    (commands, say)
}

/// A count in words where there is one word for it ("five", "thirty"), else in digits.
pub(crate) fn count_word(n: u32) -> String {
    NUMBERS
        .iter()
        .find(|(word, value)| *value == n as f32 && !["dozen", "hundred"].contains(word))
        .map_or_else(|| n.to_string(), |(word, _)| (*word).to_string())
}

/// "A" or "An" before a name.
fn article(name: &str) -> &'static str {
    if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    }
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
    use crate::creatures::Body;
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

    /// A game with these kinds, each the preset its name names.
    fn zoo(names: &[&str]) -> Tuning {
        let mut t = Tuning::default();
        let kind = |n: &&str| Kind::named(n, creatures::base_of(n).unwrap_or_default());
        t.set_kinds(names.iter().map(kind).collect());
        t
    }

    /// The one patch the rules read a line to, the whole line understood.
    fn patch_of(line: &str, t: &Tuning) -> Value {
        let reading = read(line, t);
        assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
        match reading.commands.as_slice() {
            [Command::Patch(doc)] => doc.clone(),
            other => panic!("\"{line}\" reads to {other:?}"),
        }
    }

    /// The fields the rules read a line to for the one kind it changes.
    fn fields_of(line: &str, t: &Tuning) -> Value {
        let doc = patch_of(line, t);
        match doc["creatures"].as_array().map(Vec::as_slice) {
            Some([one]) => one.clone(),
            _ => panic!("\"{line}\" reads to {doc}"),
        }
    }

    /// Carries the commands out on a game the way the watch does (what happens now is left out).
    fn carry(cmds: &[Command], d: &mut Design) {
        for cmd in cmds {
            match cmd {
                Command::Patch(doc) => {
                    game::apply(doc, &mut d.parts());
                }
                Command::Tune(k, c) => d.tuning.set(*k, changed(*k, d.tuning.get(*k), *c)),
                Command::Species(s) => d.tuning.set_species(*s),
                Command::CreatureColor(c) => d.tuning.paint_creatures(c.map(|c| c.1)),
                Command::EyeColor(c) => d.tuning.paint_eyes(c.map(|c| c.1)),
                _ => {}
            }
        }
    }

    /// With one kind the full reading of a line is what the old rules read: old commands keep their meaning.
    #[test]
    fn old_wordings_read_as_before() {
        let t = Tuning::default();
        for line in [
            "more dogs",
            "no dogs please",
            "make the dogs slower",
            "make dogs harmless",
            "make the hounds less dangerous",
            "set dogs back to normal",
            "turn the dogs into spiders",
            "make them spiders",
            "make them dogs again",
            "make the dogs pink",
            "purple dogs please, make them purple",
            "make their eyes blue",
            "make the dogs giant",
            "make the creatures giant",
            "make the dogs tiny",
            "make all dogs friendly",
            "give me a pet",
            "I want 3 pets",
            "no more pets",
            "make the dogs faster",
            "make the dogs stop barking",
            "make the dogs tougher",
            "make the dogs smarter",
            "make the packs bigger",
            "set dogs chase speed to 12",
            "remove all bridges",
            "no wings",
            "more wings",
            "no strangers",
            "make the players friends",
            "make the trees red",
            "make it night",
            "double my jump",
            "turn on god mode",
            "heal me",
            "give me 5 artifacts",
            "reset everything",
            "save game as giant pink spiders",
            "new game",
        ] {
            let old = parse(line).unwrap_or_else(|| panic!("\"{line}\" is no old command"));
            assert_eq!(read(line, &t).commands, vec![old], "{line}");
        }
        // Questions stay questions, whatever they name.
        for line in [
            "how many legs do spiders have?",
            "do the spiders have ten legs?",
            "the spiders have ten legs?",
            "why are the dogs so fast?",
            "what are giant spiders",
        ] {
            assert_eq!(read(line, &t), Reading::default(), "{line}");
        }
        // A wish about the player is none about creatures.
        assert_eq!(read("make me giant", &t), Reading::default());
    }

    /// Kinds next to the others, gone, and everything turned into one kind.
    #[test]
    fn kinds_come_and_go_by_voice() {
        let t = Tuning::default();
        assert_eq!(fields_of("add spiders", &t), json!({"name": "spider"}));
        assert_eq!(
            fields_of("add some giant spiders", &t),
            json!({"name": "spider", "size": 2})
        );
        assert_eq!(fields_of("I also want bears", &t), json!({"name": "bear"}));
        assert_eq!(fields_of("bring in dragons", &t), json!({"name": "dragon"}));
        assert_eq!(
            fields_of("add purple spiders", &t),
            json!({"name": "spider", "color": "purple"})
        );
        assert_eq!(
            fields_of("purple spiders with black legs", &t),
            json!({"name": "spider", "color": "purple", "second_color": "black"})
        );
        // A near word names the kind; its preset is the base.
        let mut d = Design::default();
        carry(&read("add tigers", &d.tuning).commands, &mut d);
        carry(&read("Add zombies, please.", &d.tuning).commands, &mut d);
        let kinds: Vec<(&str, Species)> = d
            .tuning
            .kinds()
            .iter()
            .map(|k| (k.name.as_str(), k.body.base))
            .collect();
        assert_eq!(
            kinds,
            [
                ("dog", Species::Dog),
                ("tiger", Species::Cat),
                ("zombie", Species::Humanoid)
            ]
        );
        assert_eq!(d.tuning.kinds_text(), "dogs, tigers and zombies");
        // Kinds go.
        let t = zoo(&["dog", "spider", "bear"]);
        let gone = json!({"creatures": [{"name": "spider", "remove": true}]});
        assert_eq!(patch_of("remove the spiders", &t), gone);
        assert_eq!(patch_of("no more spiders", &t), gone);
        assert_eq!(patch_of("no spiders please", &t), gone);
        assert_eq!(
            patch_of("get rid of the bears", &t),
            json!({"creatures": [{"name": "bear", "remove": true}]})
        );
        // The only kind: no creatures at all, as before.
        assert_eq!(
            read("get rid of the dogs", &Tuning::default()).commands,
            vec![Command::Tune(Knob::Dogs, Change::Off)]
        );
        // Everything becomes one kind: the plain wish stays the old command, more of it is one patch.
        assert_eq!(
            read("turn the dogs into spiders", &t).commands,
            vec![Command::Species(Species::Spider)]
        );
        assert_eq!(
            patch_of("make the dogs giant pink spiders", &Tuning::default()),
            json!({"creatures": {"replace": true, "kinds": [
                {"name": "spider", "size": 2, "color": "pink"}
            ]}})
        );
        // A kind that only came when called comes by itself when it is added.
        let mut t = zoo(&["dog", "rat"]);
        let mut kinds = t.kinds().to_vec();
        kinds[1].share = 0.0;
        t.set_kinds(kinds);
        assert_eq!(
            fields_of("add rats", &t),
            json!({"name": "rat", "share": 1})
        );
    }

    /// The size of a kind in words and numbers; of all creatures the setting, as before.
    #[test]
    fn sizes_by_voice() {
        let t = zoo(&["dog", "spider"]);
        for (line, size) in [
            ("make the spiders nano", json!(0.1)),
            ("make the spiders tiny", json!(0.3)),
            ("make the spiders small", json!(0.6)),
            ("make the spiders big", json!(1.5)),
            ("make the spiders giant", json!(2)),
            ("huge spiders", json!(3)),
            ("make the spiders enormous", json!(4)),
            ("make the spiders colossal", json!(8)),
            ("titanic spiders", json!(8)),
            ("godzilla sized spiders", json!(15)),
            ("make the spiders twice as big", json!(2)),
            ("spiders half the size", json!(0.5)),
            ("make the spiders size 5", json!(5)),
            ("make the spiders ten times bigger", json!(10)),
            ("make the spiders bigger", json!(1.5)),
            ("make the spiders smaller", json!(0.667)),
        ] {
            assert_eq!(
                fields_of(line, &t),
                json!({"name": "spider", "size": size}),
                "{line}"
            );
        }
        // No kind named among several: the setting of all creatures.
        assert_eq!(
            read("make the creatures giant", &t).commands,
            vec![Command::Tune(Knob::Size, Change::Mul(2.0))]
        );
        // A size the setting does not reach is put on the kinds, and is that size.
        let mut t = Tuning::default();
        assert_eq!(
            patch_of("make the dogs colossal", &t),
            json!({"creatures": [{"name": "dog", "size": 8}]})
        );
        t.set(Knob::Size, 2.0);
        assert_eq!(
            patch_of("make the creatures nano", &t),
            json!({"settings": {"creature_size": 1}, "creatures": [{"name": "dog", "size": 0.1}]})
        );
    }

    /// The parts of a body by voice: counts, lengths, how it stands, what it is made of.
    #[test]
    fn bodies_by_voice() {
        use BodyField as F;
        let t = Tuning::default();
        let dog = Body::preset(Species::Dog);
        let dec = |v: f32| super::dec(v);
        let (leg, long, tail) = (
            dog.get(F::LegLength),
            dog.get(F::BodyLength),
            dog.get(F::TailLength),
        );
        for (line, field, value) in [
            ("give the dogs ten legs", "legs", json!(10)),
            ("dogs with two heads", "heads", json!(2)),
            ("three heads", "heads", json!(3)),
            ("two headed dogs", "heads", json!(2)),
            ("long necks", "neck_length", dec(0.6 * long)),
            ("longer legs", "leg_length", dec(leg * 1.4)),
            ("make the legs longer", "leg_length", dec(leg * 1.4)),
            ("short legs", "leg_length", dec(leg * 0.55)),
            (
                "make their legs twice as long",
                "leg_length",
                dec(leg * 2.0),
            ),
            ("no legs", "legs", json!(0)),
            ("add wings", "wings", dec(2.3 * long + 0.6)),
            ("give them wings", "wings", dec(2.3 * long + 0.6)),
            ("no tails", "tail_length", json!(0)),
            ("remove the dogs' tails", "tail_length", json!(0)),
            ("long tails", "tail_length", dec(tail * 1.6)),
            ("horns", "horns", json!(2)),
            ("two horns", "horns", json!(2)),
            ("give them four horns", "horns", json!(4)),
            ("spikes", "spikes", json!(6)),
            ("three eyes", "eye_pairs", json!(2)),
            ("more eyes", "eye_pairs", json!(2)),
            ("three pairs of eyes", "eye_pairs", json!(3)),
            ("big heads", "head_size", dec(1.6)),
            ("fat", "body_width", dec(dog.get(F::BodyWidth) * 1.5)),
            ("thin", "body_width", dec(dog.get(F::BodyWidth) / 1.5)),
            ("longer bodies", "body_length", dec(long * 1.4)),
            ("make them stand upright", "upright", json!(1)),
            ("make the dogs walk on two legs", "upright", json!(1)),
            ("make the dogs metal", "metal", json!(1)),
            ("robotic", "metal", json!(1)),
            ("glowing", "glow", json!(0.8)),
            ("make the dogs fly", "hover", json!(2)),
            ("flying dogs", "hover", json!(2)),
            ("walk on the ground again", "hover", json!(0)),
            ("dogs with arms", "arms", json!(1)),
            ("make the dogs' eyes bigger", "eye_size", dec(1.4)),
        ] {
            let mut want = Map::new();
            want.insert("name".into(), "dog".into());
            want.insert(field.into(), value);
            assert_eq!(fields_of(line, &t), Value::Object(want), "{line}");
        }
        // A kind named among several changes alone; no kind named: all of them.
        let t = zoo(&["dog", "spider"]);
        assert_eq!(
            fields_of("give the spiders ten legs", &t),
            json!({"name": "spider", "legs": 10})
        );
        assert_eq!(
            patch_of("three heads", &t),
            json!({"creatures": [{"name": "dog", "heads": 3}, {"name": "spider", "heads": 3}]})
        );
        assert_eq!(
            fields_of("make the spiders metal and glowing with black legs", &t),
            json!({"name": "spider", "metal": 1, "glow": 0.8, "second_color": "black"})
        );
        assert_eq!(
            fields_of("give the giant spiders ten legs and no eyes", &t),
            json!({"name": "spider", "size": 2, "legs": 10, "eye_pairs": 0})
        );
        // Colours of a kind: body, second, eyes, natural again.
        assert_eq!(
            fields_of("make the spiders white", &t),
            json!({"name": "spider", "color": "white"})
        );
        assert_eq!(
            fields_of("blue eyes for the spiders", &t),
            json!({"name": "spider", "eye_color": "blue"})
        );
        assert_eq!(
            fields_of("give the spiders their natural colour again", &t),
            json!({"name": "spider", "color": "natural"})
        );
        // The buildings keep their wings: no creature is named.
        assert_eq!(
            read("no wings", &t).commands,
            vec![Command::Tune(Knob::Wings, Change::Off)]
        );
        assert_eq!(
            fields_of("spiders without wings", &t),
            json!({"name": "spider", "wings": 0})
        );
    }

    /// The strength of a kind and the mix of the packs.
    #[test]
    fn strength_and_mix_by_voice() {
        let t = zoo(&["dog", "spider", "bear"]);
        for (line, field, value) in [
            ("make the spiders faster", "speed", json!(1.5)),
            ("make the spiders slower", "speed", json!(0.667)),
            ("make the spiders stronger", "bite", json!(1.5)),
            ("make the spiders weaker", "bite", json!(0.667)),
            ("make the spiders tougher", "health", json!(1.5)),
            ("spiders bite harder", "bite", json!(1.5)),
            ("make the spiders twice as fast", "speed", json!(2)),
            ("make the spiders very fast", "speed", json!(2)),
            ("make the spiders harmless", "bite", json!(0)),
            ("give the spiders more health", "health", json!(1.5)),
            ("bigger packs of spiders", "pack_size", json!(1.5)),
            ("more spiders", "share", json!(1.5)),
            ("fewer spiders", "share", json!(0.667)),
            ("more spiders than dogs", "share", json!(2)),
            ("mostly spiders", "share", json!(4)),
        ] {
            let mut want = Map::new();
            want.insert("name".into(), "spider".into());
            want.insert(field.into(), value);
            assert_eq!(fields_of(line, &t), Value::Object(want), "{line}");
        }
        assert_eq!(
            fields_of("only a few bears", &t),
            json!({"name": "bear", "share": 0.25})
        );
        assert_eq!(
            patch_of("half spiders half dogs", &t),
            json!({"creatures": [
                {"name": "spider", "share": 1},
                {"name": "dog", "share": 1},
                {"name": "bear", "share": 0}
            ]})
        );
        // One kind only: the settings of all creatures, as before; a wording they do not read is the kind's.
        let t = Tuning::default();
        assert_eq!(
            read("make the dogs faster", &t).commands,
            vec![Command::Tune(Knob::DogSpeed, Change::Mul(1.5))]
        );
        assert_eq!(
            fields_of("dogs bite harder", &t),
            json!({"name": "dog", "bite": 1.5})
        );
    }

    /// Pets of a kind, creatures spawned now and cleared.
    #[test]
    fn pets_and_spawns_by_voice() {
        let t = Tuning::default();
        let spawn = |kind: &str, count: u32| {
            Command::Act(Action::Spawn {
                kind: kind.into(),
                count,
            })
        };
        assert_eq!(
            read("give me a pet dragon", &t).commands,
            vec![
                Command::Patch(json!({
                    "creatures": [{"name": "dragon", "share": 0}], "pet_kind": "dragon"
                })),
                Command::Tune(Knob::Pets, Change::Add(1.0)),
            ]
        );
        assert_eq!(
            read("two pet spiders", &t).commands,
            vec![
                Command::Patch(json!({
                    "creatures": [{"name": "spider", "share": 0}], "pet_kind": "spider"
                })),
                Command::Tune(Knob::Pets, Change::Set(2.0)),
            ]
        );
        assert!(read("I want a friendly bear as my pet", &t).whole);
        let zoo = zoo(&["dog", "cat", "spider"]);
        assert_eq!(
            read("my pets are cats", &zoo).commands,
            vec![
                Command::Patch(json!({"pet_kind": "cat"})),
                Command::Tune(Knob::Pets, Change::Set(1.0)),
            ]
        );
        // The first kind is the pets' kind anyway.
        assert_eq!(
            read("give me a pet dog", &zoo).commands,
            vec![Command::Tune(Knob::Pets, Change::Add(1.0))]
        );
        // Spawned now: a kind that is not there is made, to come only when called.
        assert_eq!(
            read("spawn five spiders", &t).commands,
            vec![
                Command::Patch(json!({"creatures": [{"name": "spider", "share": 0}]})),
                spawn("spider", 5),
            ]
        );
        assert_eq!(
            read("spawn five giant spiders", &zoo).commands,
            vec![
                Command::Patch(json!({"creatures": [{"name": "spider", "size": 2}]})),
                spawn("spider", 5),
            ]
        );
        assert_eq!(
            read("spawn five spiders", &zoo).commands,
            vec![spawn("spider", 5)]
        );
        assert_eq!(
            read("spawn a giant dragon here", &t).commands,
            vec![
                Command::Patch(json!({"creatures": [{"name": "dragon", "size": 2, "share": 0}]})),
                spawn("dragon", 1),
            ]
        );
        assert_eq!(
            read("put ten rats in front of me", &t).commands[1],
            spawn("rat", 10)
        );
        assert_eq!(read("spawn dogs", &t).commands, vec![spawn("dog", 3)]);
        assert_eq!(read("spawn 99 dogs", &t).commands, vec![spawn("dog", 30)]);
        assert_eq!(
            read("spawn a pack of creatures", &t).commands,
            vec![spawn("dog", 4)]
        );
        assert_eq!(
            read("spawn three spiders with ten legs", &t).commands,
            vec![
                Command::Patch(json!({"creatures": [{"name": "spider", "legs": 10, "share": 0}]})),
                spawn("spider", 3),
            ]
        );
        for line in [
            "spawn five spiders",
            "kill all creatures",
            "put ten rats in front of me",
        ] {
            assert!(read(line, &t).whole, "{line}");
        }
        // Cleared now.
        let clear = |kind: Option<&str>| {
            vec![Command::Act(Action::ClearCreatures(
                kind.map(str::to_string),
            ))]
        };
        assert_eq!(read("kill all creatures", &t).commands, clear(None));
        assert_eq!(read("remove all creatures now", &t).commands, clear(None));
        assert_eq!(read("kill them all", &t).commands, clear(None));
        assert_eq!(
            read("kill the spiders", &zoo).commands,
            clear(Some("spider"))
        );
        // Without "now" it is the setting, as before.
        assert_eq!(
            read("remove all creatures", &t).commands,
            vec![Command::Tune(Knob::Dogs, Change::Off)]
        );
        // Confirmed in words.
        assert_eq!(
            confirm(&spawn("spider", 5), 0.0),
            "Done. Five spiders are in front of you."
        );
        assert_eq!(
            confirm(&spawn("elephant", 1), 0.0),
            "Done. An elephant is in front of you."
        );
        assert_eq!(
            confirm(&spawn("wolf", 25), 0.0),
            "Done. 25 wolves are in front of you."
        );
    }

    /// A wish with many parts is read whole when the rules know all of it; else the rules do what they
    /// understand and name the rest.
    #[test]
    fn long_wishes_by_voice() {
        let mut d = Design::default();
        let line = "create a creature called shredder: a giant purple spider with wings and two \
                    heads, very fast";
        let reading = read(line, &d.tuning);
        assert!(reading.whole, "not read: {:?}", reading.rest);
        carry(&reading.commands, &mut d);
        let kind = &d.tuning.kinds()[1];
        assert_eq!(
            (kind.name.as_str(), kind.body.base),
            ("shredder", Species::Spider)
        );
        assert_eq!((kind.size, kind.speed, kind.share), (2.0, 2.0, 1.0));
        assert_eq!(kind.body.get(BodyField::Heads), 2.0);
        assert!(kind.body.get(BodyField::Wings) > 0.0 && kind.body.color.is_some());
        // The kind is named by its name from then on.
        carry(
            &read("give the shredders ten legs", &d.tuning).commands,
            &mut d,
        );
        assert_eq!(d.tuning.kinds()[1].body.get(BodyField::Legs), 10.0);
        assert_eq!(d.tuning.kinds()[0], Kind::preset(Species::Dog));
        // Not all of it understood: the rest is named, the line is the agent's when it is there.
        let reading = read("add giant spiders that shoot lasers", &d.tuning);
        assert!(!reading.whole);
        assert_eq!(reading.rest, ["shoot", "lasers"]);
        assert_eq!(reading.commands.len(), 1);
        // Many changes in a row leave a game that still holds: sizes at both ends, every part.
        for line in [
            "add colossal dragons",
            "make the dragons nano",
            "give the dragons sixteen legs and five heads",
            "dragons with no legs, no wings and no tails",
            "make the dragons godzilla sized",
            "remove the dragons",
        ] {
            let reading = read(line, &d.tuning);
            assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
            carry(&reading.commands, &mut d);
        }
        assert!(d.tuning.find_kind("dragon").is_none());
    }

    /// The game after a line is read and carried out, the whole line understood.
    fn after(line: &str, t: &Tuning) -> Design {
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        let reading = read(line, t);
        assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
        assert!(!reading.commands.is_empty(), "\"{line}\": nothing read");
        carry(&reading.commands, &mut d);
        d
    }

    /// The names of a game's kinds.
    fn names(t: &Tuning) -> Vec<&str> {
        t.kinds().iter().map(|k| k.name.as_str()).collect()
    }

    /// A question is never carried out, whatever command words it has; "a kind of creature" is no word
    /// for tame.
    #[test]
    fn questions_are_never_carried_out() {
        for t in [Tuning::default(), zoo(&["dog", "spider", "bear"])] {
            for line in [
                "How do I add spiders?",
                "how do I give the dogs more legs",
                "what does add giant spiders do",
                "how do I add a kind of creature",
                "is there a way to remove the bears",
                "how do I spawn a dragon",
                "what happens if I add spiders",
                "how big can I make the spiders?",
                "did you remove the spiders",
                "tell me how to remove the spiders",
                "please, why are there no more spiders",
                "do not add spiders",
                "don't remove the dogs",
                "how do I make the dogs faster",
                "should I turn on god mode?",
                "can dogs have wings?",
            ] {
                assert_eq!(read(line, &t), Reading::default(), "{line}");
                assert!(!is_command_like(line), "{line}");
            }
        }
        // A wish said as a question stays a wish.
        let t = Tuning::default();
        assert_eq!(
            fields_of("Can we have some snakes too?", &t),
            json!({"name": "snake"})
        );
        assert_eq!(
            read("can you make the dogs faster?", &t).commands,
            vec![Command::Tune(Knob::DogSpeed, Change::Mul(1.5))]
        );
        // "Kind" is friendly only of the creatures themselves.
        assert_eq!(
            read("make the dogs kind", &t).commands,
            vec![Command::Tune(Knob::Tame, Change::On)]
        );
        assert_eq!(
            fields_of("add a new kind of creature called shredder", &t),
            json!({"name": "shredder"})
        );
    }

    /// A line without a command word that says how things are is no wish; one that is nothing but what
    /// it asks for still is.
    #[test]
    fn remarks_are_no_wishes() {
        for t in [Tuning::default(), zoo(&["dog", "spider"])] {
            for line in [
                "there are spiders here",
                "I like cats",
                "the dogs are too fast",
                "the dogs are fast",
                "I need help with the dogs",
                "spiders",
                "cats and bears",
                "five spiders are chasing me",
                "spiders everywhere",
                "nice horns",
            ] {
                assert_eq!(read(line, &t), Reading::default(), "{line}");
            }
            assert!(!is_command_like("I need help with the dogs"));
        }
        let t = zoo(&["dog", "spider"]);
        for line in [
            "spiders bite harder",
            "purple spiders",
            "three heads",
            "dogs with two heads",
            "spiders should have fourteen legs",
            "purple bears",
            "I need some giant bears",
            "I would like a dragon",
        ] {
            let reading = read(line, &t);
            assert!(reading.whole && !reading.commands.is_empty(), "{line}");
        }
        assert_eq!(
            fields_of("spiders should have fourteen legs", &t),
            json!({"name": "spider", "legs": 14})
        );
    }

    /// With several kinds a kind named is changed alone: it is turned into another, set, reset or sent
    /// away by itself, and a line the rules do not read never falls to a setting of all creatures.
    #[test]
    fn a_kind_named_among_several_changes_alone() {
        let t = zoo(&["dog", "spider", "bear"]);
        let gone = json!({"creatures": [{"name": "spider", "remove": true}]});
        assert_eq!(patch_of("make the spiders go away", &t), gone);
        assert_eq!(patch_of("take the spiders away", &t), gone);
        assert_eq!(patch_of("drop the spiders", &t), gone);
        for line in [
            "stop the spiders",
            "let the bears sleep",
            "the bears can go",
            "set the spiders to 3",
        ] {
            assert!(read(line, &t).commands.is_empty(), "{line}");
        }
        // One kind becomes another; "the dogs" and "them" are all creatures, as before.
        for line in [
            "turn the spiders into wolves",
            "change the spiders to wolves",
            "replace the spiders with wolves",
        ] {
            assert_eq!(
                names(&after(line, &t).tuning),
                ["dog", "bear", "wolf"],
                "{line}"
            );
        }
        assert_eq!(
            names(&after("turn the spiders into giant bears", &t).tuning),
            ["dog", "bear"]
        );
        assert_eq!(names(&after("make them wolves", &t).tuning), ["wolf"]);
        assert_eq!(
            read("turn the dogs into wolves", &t).commands,
            vec![Command::Species(Species::Wolf)]
        );
        assert_eq!(
            names(&after("let there be elephants", &t).tuning),
            ["dog", "spider", "bear", "elephant"]
        );
        // A kind with a body of its own stays what it is when all creatures become it.
        let mut d = after("give the spiders ten legs", &t);
        carry(&read("make them spiders", &d.tuning).commands, &mut d);
        assert_eq!(names(&d.tuning), ["spider"]);
        assert_eq!(d.tuning.kinds()[0].body.get(BodyField::Legs), 10.0);

        // Its size and strength by the wordings of the settings.
        let t = zoo(&["dog", "spider"]);
        for (line, name, field, value) in [
            ("set the spiders' size to 3", "spider", "size", json!(3)),
            (
                "set the size of the spiders to 3",
                "spider",
                "size",
                json!(3),
            ),
            ("increase the size of the dogs", "dog", "size", json!(1.5)),
            (
                "increase the speed of the spiders",
                "spider",
                "speed",
                json!(1.5),
            ),
            (
                "set the speed of the spiders to 3",
                "spider",
                "speed",
                json!(3),
            ),
            (
                "set the health of the spiders to 2",
                "spider",
                "health",
                json!(2),
            ),
            (
                "decrease the health of the spiders",
                "spider",
                "health",
                json!(0.667),
            ),
            (
                "increase the bite of the spiders",
                "spider",
                "bite",
                json!(1.5),
            ),
            ("spider speed 2", "spider", "speed", json!(2)),
            ("shrink the spiders", "spider", "size", json!(0.667)),
            ("enlarge the spiders", "spider", "size", json!(1.5)),
            ("halve the size of the dogs", "dog", "size", json!(0.5)),
        ] {
            let mut want = Map::new();
            want.insert("name".into(), name.into());
            want.insert(field.into(), value);
            assert_eq!(fields_of(line, &t), Value::Object(want), "{line}");
        }
        // A setting no kind has a number for is not changed for one kind.
        let reading = read("make the spiders friendly", &t);
        assert!(matches!(reading.commands.as_slice(), [Command::Say(_)]) && !reading.whole);
        assert!(
            read("make the spiders stop barking", &t)
                .commands
                .is_empty()
        );
        // With one kind these are the settings of all creatures, as before.
        assert_eq!(
            read("set the health of the dogs to 2", &Tuning::default()).commands,
            vec![Command::Tune(Knob::DogHealth, Change::Set(2.0))]
        );
        // From harmless, deadly is more than normal; a kind is made as designed again.
        let mut d = after("make the spiders harmless", &t);
        carry(&read("make the spiders deadly", &d.tuning).commands, &mut d);
        assert_eq!(d.tuning.kinds()[1].bite, 1.5);
        carry(
            &read("give the spiders ten legs", &d.tuning).commands,
            &mut d,
        );
        for line in ["reset the spiders", "make the spiders normal again"] {
            let d = after(line, &d.tuning);
            assert_eq!(d.tuning.kinds()[1], Kind::preset(Species::Spider), "{line}");
        }
        let mut d = after("give the dogs ten legs", &Tuning::default());
        let reading = read("reset the dogs", &d.tuning);
        assert_eq!(
            reading.commands[0],
            Command::Tune(Knob::Dogs, Change::Normal)
        );
        carry(&reading.commands, &mut d);
        assert!(d.tuning.designed_kinds());
    }

    /// A number of creatures asked for in any way spawns them; it is never the number of packs. Numbers
    /// are read up to a hundred.
    #[test]
    fn creatures_asked_for_by_number() {
        let t = zoo(&["dog", "spider", "rat", "wolf", "ant"]);
        let spawn = |kind: &str, count: u32| {
            vec![Command::Act(Action::Spawn {
                kind: kind.into(),
                count,
            })]
        };
        for (line, kind, count) in [
            ("give me five spiders", "spider", 5),
            ("make five spiders appear", "spider", 5),
            ("bring ten rats here", "rat", 10),
            ("send in ten wolves", "wolf", 10),
            ("I want five spiders here", "spider", 5),
            ("make ten spiders", "spider", 10),
            ("five spiders please", "spider", 5),
            ("ten spiders in front of me", "spider", 10),
            ("3 giant spiders", "spider", 3),
            ("spawn fourteen ants", "ant", 14),
            ("spawn seventeen ants", "ant", 17),
            ("spawn twenty five rats", "rat", 25),
            ("spawn two dozen ants", "ant", 24),
            ("spawn fifty rats", "rat", 30),
            ("spawn a hundred rats", "rat", 30),
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
            assert_eq!(reading.commands.last(), spawn(kind, count).last(), "{line}");
        }
        // Several kinds at once, each with its number or the same.
        assert_eq!(
            read("spawn two dogs and three spiders", &t).commands,
            [spawn("dog", 2), spawn("spider", 3)].concat()
        );
        assert_eq!(
            read("spawn dogs and spiders", &t).commands,
            [spawn("dog", 3), spawn("spider", 3)].concat()
        );
        assert_eq!(
            read("kill the dogs and spawn five spiders", &t).commands,
            [
                vec![Command::Act(Action::ClearCreatures(Some("dog".into())))],
                spawn("spider", 5)
            ]
            .concat()
        );
        // A number that is no count of creatures stays what it was.
        let t = Tuning::default();
        assert_eq!(
            read("set dogs to 2", &t).commands,
            vec![Command::Tune(Knob::Dogs, Change::Set(2.0))]
        );
        assert_eq!(
            read("I want 3 pets", &t).commands,
            vec![Command::Tune(Knob::Pets, Change::Set(3.0))]
        );
        assert_eq!(
            fields_of("give the dogs sixteen legs", &t),
            json!({"name": "dog", "legs": 16})
        );
        // "nan" and "inf" are no numbers.
        for line in [
            "set gravity to nan",
            "set gravity to inf",
            "set dogs to NaN",
        ] {
            assert!(
                !matches!(change_in(line), Some(Change::Set(_) | Change::Mul(_))),
                "{line}"
            );
        }
    }

    /// A line that says one thing of one kind and another of a second: each kind gets its own.
    #[test]
    fn two_wishes_in_one_line() {
        use BodyField as F;
        let t = zoo(&["dog", "spider"]);
        let d = after("make the dogs purple and the spiders green", &t);
        let color = |k: &Kind| (color_text(k.body.color), color_text(k.body.second));
        assert_eq!(
            color(&d.tuning.kinds()[0]),
            ("purple".into(), "natural".into())
        );
        assert_eq!(
            color(&d.tuning.kinds()[1]),
            ("green".into(), "natural".into())
        );
        let d = after("give the dogs wings and the spiders horns", &t);
        let (dog, spider) = (&d.tuning.kinds()[0].body, &d.tuning.kinds()[1].body);
        assert!(dog.get(F::Wings) > 0.0 && dog.get(F::Horns) == 0.0);
        assert!(spider.get(F::Wings) == 0.0 && spider.get(F::Horns) == 2.0);
        let d = after("give the spiders ten legs and the dogs two heads", &t);
        let (dog, spider) = (&d.tuning.kinds()[0].body, &d.tuning.kinds()[1].body);
        assert_eq!((dog.get(F::Legs), dog.get(F::Heads)), (4.0, 2.0));
        assert_eq!((spider.get(F::Legs), spider.get(F::Heads)), (10.0, 1.0));
        // The same thing of both.
        let d = after("make the dogs and the spiders purple", &t);
        assert!(
            d.tuning
                .kinds()
                .iter()
                .all(|k| color_text(k.body.color) == "purple")
        );
        // A kind changed and a pet of another kind.
        let d = after(
            "make the spiders giant and fast and give me a pet dragon",
            &t,
        );
        let kinds = d.tuning.kinds();
        assert_eq!(names(&d.tuning), ["dog", "spider", "dragon"]);
        assert_eq!((kinds[1].size, kinds[1].speed), (2.0, 1.5));
        assert_eq!(
            (kinds[2].size, kinds[2].speed, kinds[2].share),
            (1.0, 1.0, 0.0)
        );
        assert_eq!(d.tuning.pet_kind().name, "dragon");
        assert_eq!(d.tuning.get(Knob::Pets), 1.0);
        // A kind added and another changed: the new one is not changed with it.
        let d = after(
            "add giant spiders and make the dogs tiny",
            &Tuning::default(),
        );
        let kinds = d.tuning.kinds();
        assert_eq!(names(&d.tuning), ["dog", "spider"]);
        assert_eq!((kinds[0].size, kinds[1].size), (0.3, 2.0));
        assert_eq!(d.tuning.get(Knob::Size), 1.0);
        // Several kinds added at once.
        let t = Tuning::default();
        assert_eq!(
            names(&after("add wolves and rats", &t).tuning),
            ["dog", "wolf", "rat"]
        );
        assert_eq!(
            names(&after("add wolves, rats and bears", &t).tuning),
            ["dog", "wolf", "rat", "bear"]
        );
        let d = after("add giant wolves and tiny rats", &t);
        assert_eq!(
            (d.tuning.kinds()[1].size, d.tuning.kinds()[2].size),
            (2.0, 0.3)
        );
        // One kind against another: only the first changes.
        let t = zoo(&["dog", "spider"]);
        let d = after("twice as many spiders as dogs", &t);
        assert_eq!(
            (d.tuning.kinds()[0].share, d.tuning.kinds()[1].share),
            (1.0, 2.0)
        );
        let d = after("make the spiders bigger than the dogs", &t);
        assert_eq!(
            (d.tuning.kinds()[0].size, d.tuning.kinds()[1].size),
            (1.0, 1.5)
        );
        let d = after("make the dogs colossal", &t);
        let d = after("make the spiders bigger than the dogs", &d.tuning);
        assert_eq!(
            (d.tuning.kinds()[0].size, d.tuning.kinds()[1].size),
            (8.0, 12.0)
        );
        // A part the rules do not read is named, and the line is not read whole.
        let reading = read("add spiders and teach the dogs chess", &Tuning::default());
        assert!(!reading.whole && reading.rest.contains(&"chess".to_string()));
    }

    /// Wings are the creatures' when a kind has some; the buildings' need their word then.
    #[test]
    fn wings_of_creatures_and_buildings() {
        let winged = after("give the dogs wings", &Tuning::default());
        for line in ["no wings", "no more wings", "remove the wings"] {
            let d = after(line, &winged.tuning);
            assert_eq!(
                d.tuning.kinds()[0].body.get(BodyField::Wings),
                0.0,
                "{line}"
            );
            assert_eq!(d.tuning.get(Knob::Wings), 1.0, "{line}");
        }
        for line in ["no building wings", "remove the wings of the buildings"] {
            assert_eq!(
                read(line, &winged.tuning).commands,
                vec![Command::Tune(Knob::Wings, Change::Off)],
                "{line}"
            );
        }
        // Wings taken off: never given.
        let t = Tuning::default();
        assert_eq!(
            fields_of("take the wings off the dogs", &t),
            json!({"name": "dog", "wings": 0})
        );
        assert_eq!(
            fields_of("take the wings off the dogs", &winged.tuning),
            json!({"name": "dog", "wings": 0})
        );
    }

    /// A kind that is not there is neither removed as "all creatures" nor made, and its wish is not put on
    /// the other kinds; "only spiders" leaves the spiders.
    #[test]
    fn kinds_that_are_not_there() {
        let say = |text: &str| vec![Command::Say(text.to_string())];
        let t = zoo(&["dog", "spider", "bear"]);
        let reading = read("remove the wolves", &t);
        assert_eq!(reading.commands, say("There are no wolves."));
        assert!(reading.whole);
        assert_eq!(
            read("lose the ants", &t).commands,
            say("There are no ants.")
        );
        assert_eq!(
            read("drop the snakes", &t).commands,
            say("There are no snakes.")
        );
        assert_eq!(
            read("kill the wolves", &t).commands,
            say("There are no wolves.")
        );
        assert_eq!(
            read("remove the spiders and the wolves", &t).commands,
            vec![
                Command::Patch(json!({"creatures": [{"name": "spider", "remove": true}]})),
                Command::Say("There are no wolves.".into()),
            ]
        );
        // Only these stay.
        for line in [
            "only spiders",
            "I want only spiders",
            "no dogs, only spiders",
            "remove everything except the spiders",
            "nothing but spiders",
        ] {
            assert_eq!(names(&after(line, &t).tuning), ["spider"], "{line}");
        }
        assert_eq!(
            names(&after("only spiders and bears", &t).tuning),
            ["spider", "bear"]
        );
        assert_eq!(names(&after("only wolves", &t).tuning), ["wolf"]);
        // Still a share, and a wish for one kind.
        assert_eq!(
            fields_of("only a few bears", &t),
            json!({"name": "bear", "share": 0.25})
        );
        assert_eq!(
            fields_of("make only the spiders giant", &t),
            json!({"name": "spider", "size": 2})
        );
        // Spoken of as if it were there: nothing changes, the line is the agent's when it is there.
        let t = Tuning::default();
        for line in [
            "give the spiders ten legs",
            "make the birds fly",
            "make the spiders faster",
            "fewer spiders",
        ] {
            let reading = read(line, &t);
            assert!(
                matches!(reading.commands.as_slice(), [Command::Say(text)] if text.starts_with("There are no")),
                "{line}: {:?}",
                reading.commands
            );
            assert!(!reading.whole, "{line}");
        }
        // Named plainly, a kind comes with what the line says of it; with an unknown verb it does not.
        assert_eq!(
            fields_of("give spiders ten legs", &t),
            json!({"name": "spider", "legs": 10})
        );
        let reading = read("let spiders sleep", &t);
        assert!(reading.commands.is_empty() && reading.rest == ["sleep"]);
        let reading = read("zap the dogs bigger", &t);
        assert!(reading.commands.is_empty());
        // "The dogs" stay the old word for all creatures when no kind is one of dogs (the old commands
        // after "turn the dogs into spiders"); a line that brings dogs in or sends them off means dogs.
        for t in [zoo(&["spider"]), zoo(&["spider", "bear"])] {
            assert!(matches!(
                read("make the dogs pink", &t).commands.as_slice(),
                [Command::CreatureColor(Some(("pink", _)))]
            ));
            assert!(matches!(
                read("make the dogs giant", &t).commands.as_slice(),
                [Command::Tune(Knob::Size, _)]
            ));
            let d = after("give the dogs ten legs", &t);
            assert!(
                d.tuning
                    .kinds()
                    .iter()
                    .all(|k| k.body.get(BodyField::Legs) == 10.0)
            );
            assert_eq!(names(&d.tuning), names(&t));
            assert_eq!(names(&after("add dogs", &t).tuning).last(), Some(&"dog"));
            assert_eq!(
                read("remove the dogs", &t).commands,
                vec![Command::Say("There are no dogs.".into())]
            );
        }
    }

    /// Pets leave by a removal word before them, whatever their kind; a pet of an unknown creature is
    /// no pet of another kind.
    #[test]
    fn pets_leave_and_unknown_pets() {
        let off = vec![Command::Tune(Knob::Pets, Change::Off)];
        assert_eq!(read("remove my pet dog", &Tuning::default()).commands, off);
        let t = zoo(&["dog", "spider"]);
        for line in [
            "remove the pet spiders",
            "get rid of my pet spider",
            "delete my pet spider",
            "get rid of my pets",
            "kill my pets",
            "no more pet spiders",
        ] {
            let reading = read(line, &t);
            assert_eq!(reading.commands, off, "{line}");
            assert!(reading.whole, "{line}: {:?}", reading.rest);
        }
        // Not the pets: a pet without a part of its body.
        let d = after("give me a pet dragon with no wings", &t);
        assert_eq!(d.tuning.pet_kind().name, "dragon");
        assert_eq!(d.tuning.pet_kind().body.get(BodyField::Wings), 0.0);
        let reading = read("give me a pet unicorn", &t);
        assert_eq!(
            reading.commands,
            vec![Command::Say("I know no creature called unicorn.".into())]
        );
        assert!(!reading.whole);
    }

    /// More verbs and wordings the rules read as the commands they mean.
    #[test]
    fn more_wordings_by_voice() {
        let t = zoo(&["dog", "spider", "wolf"]);
        assert_eq!(
            patch_of("take the wolves away", &t),
            json!({"creatures": [{"name": "wolf", "remove": true}]})
        );
        assert_eq!(
            fields_of("put some scorpions into the world", &t),
            json!({"name": "scorpion"})
        );
        let clear = vec![Command::Act(Action::ClearCreatures(None))];
        assert_eq!(read("destroy all creatures", &t).commands, clear);
        let off = vec![Command::Tune(Knob::Dogs, Change::Off)];
        assert_eq!(read("get rid of all the creatures", &t).commands, off);
        assert!(matches!(
            read("blue eyes", &t).commands.as_slice(),
            [Command::EyeColor(Some(("blue", _)))]
        ));
        assert_eq!(
            read("natural colours", &t).commands,
            vec![Command::CreatureColor(None)]
        );
        assert_eq!(
            confirm(&Command::Say("There are no wolves.".into()), 0.0),
            "There are no wolves."
        );
        assert_eq!(count_word(14), "fourteen");
        assert_eq!(
            words("Don't add twenty-five spiders"),
            ["do", "not", "add", "25", "spiders"]
        );
        // A number of kinds is no number of creatures; a number of creatures with an add word is.
        let d = after("add two kinds: crabs and ants", &t);
        assert_eq!(names(&d.tuning), ["dog", "spider", "wolf", "crab", "ant"]);
        let five = Action::Spawn {
            kind: "wolf".into(),
            count: 5,
        };
        for line in ["create five wolves right now", "add five wolves"] {
            assert_eq!(read(line, &t).commands, vec![Command::Act(five.clone())]);
            assert!(read(line, &t).whole, "{line}");
        }
        // The verb of a colour, a need, a part taken away, "there should be".
        for line in ["paint the dogs red", "color the dogs red"] {
            let d = after(line, &t);
            assert!(d.tuning.kinds()[0].body.color.is_some(), "{line}");
            assert!(d.tuning.kinds()[1].body.color.is_none(), "{line}");
        }
        let d = after("dogs need a longer neck", &t);
        let neck = |t: &Tuning| t.kinds()[0].body.get(BodyField::NeckLength);
        assert!(neck(&d.tuning) > neck(&t));
        let d = after("take away the dogs' tails", &t);
        assert_eq!(d.tuning.kinds()[0].body.get(BodyField::TailLength), 0.0);
        assert!(
            t.kinds()[1].body.get(BodyField::TailLength)
                == d.tuning.kinds()[1].body.get(BodyField::TailLength)
        );
        let d = after("there should be ghosts as well", &t);
        assert_eq!(names(&d.tuning), ["dog", "spider", "wolf", "ghost"]);
        // The packs are no part of a body to take off.
        assert_eq!(
            read("turn off the packs", &Tuning::default()).commands,
            vec![Command::Tune(Knob::Dogs, Change::Off)]
        );
        // "Replace the dogs" among several kinds is the dogs alone; the old wording stays all creatures.
        let d = after("replace the dogs with bears", &t);
        assert_eq!(names(&d.tuning), ["spider", "wolf", "bear"]);
        let d = after("turn the dogs into bears", &t);
        assert_eq!(names(&d.tuning), ["bear"]);
        let d = after("turn the dogs into bears", &zoo(&["spider", "wolf"]));
        assert_eq!(names(&d.tuning), ["bear"]);
        let d = after("turn the dogs into bears", &Tuning::default());
        assert_eq!(names(&d.tuning), ["bear"]);
    }

    /// Realistic answers of the AI agent about creatures, also sloppy ones, end in the right game.
    #[test]
    fn agent_answers_about_creatures() {
        let mut d = Design::default();
        let mut acts = Vec::new();
        let mut answer = |d: &mut Design, text: &str| {
            let (cmds, _) = agent_reply(text);
            carry(&cmds, d);
            acts = cmds
                .into_iter()
                .filter_map(|c| match c {
                    Command::Act(a) => Some(a),
                    _ => None,
                })
                .collect::<Vec<_>>();
            acts.clone()
        };
        // A kind with a body, and creatures of it now: the spawn comes after the change.
        let acts = answer(
            &mut d,
            r#"{"do": [{"spawn": {"kind": "shredder", "count": 5}}], "creatures": [{"name":
            "Shredder", "base": "spider", "size": 2, "color": "purple", "heads": 2, "wings": 3,
            "speed": 2, "share": 0}], "say": "Five shredders, coming up."}"#,
        );
        assert_eq!(
            acts,
            [Action::Spawn {
                kind: "shredder".into(),
                count: 5
            }]
        );
        let kind = &d.tuning.kinds()[1];
        assert_eq!(
            (kind.name.as_str(), kind.body.base),
            ("shredder", Species::Spider)
        );
        assert_eq!((kind.size, kind.speed, kind.share), (2.0, 2.0, 0.0));
        assert_eq!(kind.body.get(BodyField::Heads), 2.0);
        assert_eq!(kind.body.get(BodyField::Wings), 3.0);
        // Sloppy: numbers as text, unknown fields, a kind without a base, fields under "body", values out
        // of range, one kind instead of a list.
        answer(
            &mut d,
            r##"```json
            {"creatures": {"name": "blob", "legs": "12", "tentacles": 8, "size": "0.01", "body":
            {"heads": 9, "glow": "on"}, "colour": "#00ff00"}, "pet_kind": "shredders",
            "say": "A blob."}
            ```"##,
        );
        let blob = &d.tuning.kinds()[2];
        assert_eq!((blob.name.as_str(), blob.body.base), ("blob", Species::Dog));
        assert_eq!(blob.size, creatures::SIZE.0);
        assert_eq!(blob.body.get(BodyField::Legs), 12.0);
        assert_eq!(blob.body.get(BodyField::Heads), 5.0);
        assert_eq!(blob.body.get(BodyField::Glow), 1.0);
        assert!(blob.body.color.is_some());
        assert_eq!(d.tuning.pet_kind().name, "shredder");
        // A field changed, a kind removed, all of it in one answer; actions in other shapes.
        let acts = answer(
            &mut d,
            r#"{"creatures": [{"name": "dog", "tail_length": 0, "legs": 6}, {"name": "blob",
            "remove": true}], "do": ["clear_creatures", {"spawn": "dogs"}, {"action": "spawn",
            "kind": "shredder", "count": "400"}, {"explode": 3}, "dance"], "say": "ok"}"#,
        );
        assert_eq!(
            acts,
            [
                Action::ClearCreatures(None),
                Action::Spawn {
                    kind: "dogs".into(),
                    count: 1
                },
                Action::Spawn {
                    kind: "shredder".into(),
                    count: SPAWN_MOST
                },
            ]
        );
        assert_eq!(d.tuning.kinds().len(), 2);
        let dog = &d.tuning.kinds()[0];
        assert_eq!(dog.body.get(BodyField::TailLength), 0.0);
        assert_eq!(dog.body.get(BodyField::Legs), 6.0);
        // "do" as one action; a clear of one kind; nothing cleared on false.
        assert_eq!(
            answer(&mut d, r#"{"do": {"clear_creatures": "shredder"}}"#),
            [Action::ClearCreatures(Some("shredder".into()))]
        );
        assert_eq!(
            answer(
                &mut d,
                r#"{"set": {"clear_creatures": true}, "spawn": {"kind": "dog", "count": 2}}"#
            ),
            [
                Action::ClearCreatures(None),
                Action::Spawn {
                    kind: "dog".into(),
                    count: 2
                }
            ]
        );
        assert!(answer(&mut d, r#"{"clear_creatures": false, "do": [7, null]}"#).is_empty());
        // A rule and the agent end in the same game for the same wish.
        let mut by_rule = Design::default();
        carry(
            &read("add giant purple spiders with ten legs", &by_rule.tuning).commands,
            &mut by_rule,
        );
        let mut by_agent = Design::default();
        answer(
            &mut by_agent,
            r#"{"creatures": [{"name": "spider", "base": "spider", "size": 2, "color": "purple",
            "legs": 10}], "say": "Giant purple spiders."}"#,
        );
        assert_eq!(by_rule.tuning, by_agent.tuning);
    }

    /// The agent's prompt tells how to change the kinds: every field of a kind, the presets, the kinds as
    /// they are, the pets' kind, what happens now, examples; and stays short.
    #[test]
    fn agent_prompt_about_creatures() {
        let mut d = Design::default();
        let line = "add giant purple spiders with ten legs and spawn five of them";
        let prompt = agent_prompt(&d.parts(), &no_games(), line);
        for field in BodyField::ALL {
            let id = field.def().id;
            assert!(
                prompt.contains(&format!("\n{id}: ")),
                "{id} is not in the prompt"
            );
        }
        for field in creatures::KindField::ALL {
            let id = field.def().id;
            assert!(
                prompt.contains(&format!("\n{id}: ")),
                "{id} is not in the prompt"
            );
        }
        for preset in Species::ALL {
            assert!(prompt.contains(preset.name()), "{}", preset.name());
        }
        for part in [
            "Creature kinds now: [{\"base\":\"dog\",\"name\":\"dog\"}]",
            "pet_kind = \"dog\"",
            "\"remove\": true",
            "\"replace\": true",
            "{\"spawn\": {\"kind\": \"<name of a kind>\", \"count\": 1 to 30}}",
            "\"clear_creatures\"",
            "second_color",
        ] {
            assert!(
                prompt.contains(part),
                "{part} is not in the prompt:\n{prompt}"
            );
        }
        assert!(AGENT_SYSTEM.contains("\"do\""));
        println!("agent prompt for \"{line}\": {} characters", prompt.len());
        assert!(
            prompt.len() < 9000,
            "the prompt has {} characters",
            prompt.len()
        );
        // A wish about something else leaves the kinds' fields out.
        let other = agent_prompt(&d.parts(), &no_games(), "make it night");
        assert!(!other.contains("neck_length") && other.len() < prompt.len());
        // The examples of the prompt are answers the game reads.
        let (cmds, _) = agent_reply(
            r#"{"creatures": [{"name": "shredder", "base": "spider", "size": 2, "color": "purple",
            "heads": 2, "wings": 3, "speed": 2}]}"#,
        );
        carry(&cmds, &mut d);
        let (cmds, _) = agent_reply(
            r#"{"creatures": [{"name": "dragon", "share": 0}], "pet_kind": "dragon", "set":
            {"pets": 1}}"#,
        );
        carry(&cmds, &mut d);
        assert_eq!(d.tuning.kinds().len(), 3);
        assert_eq!(d.tuning.pet_kind().name, "dragon");
        assert_eq!(d.tuning.get(Knob::Pets), 1.0);
    }
}
