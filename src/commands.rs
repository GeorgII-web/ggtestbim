//! Voice and text commands that change the game. A line counts as a command only with a trigger word
//! (`TRIGGERS`: make, set, more, no, give, turn, want, ...), so "how do dogs find me at night?" stays a question
//! while "make it night" acts. A question is never carried out, whatever words it has (`asks`: it starts with
//! a question word, asks how or why, asks what the creatures can do ("can spiders have no legs?"), or ends
//! with "?" without a command word: "how do I add spiders?"), nor is a line that says how things are
//! (`states`: "there are no spiders here", "I see no spiders", "the dogs are more dangerous than the
//! spiders", "the dogs want to kill me", "the dogs kill me every time", "no spiders here"; a short wish after
//! such a remark is one: "the dogs are too slow, more speed please").
//! The city's look (`city_wish`, read before the creatures): colours, textures, glow, shine of the surface
//! groups, the sky and its light, palettes ("make all buildings red", "neon city", "brighter nights"), one
//! `Command::Patch` of the `city` section.
//! The city's form (`form_wish`, read before the look): building styles ("make the buildings pyramids",
//! "ruined city", "half ruins half pyramids", "mix all building styles"), roofs ("pointed roofs", "gable
//! roofs"), windows ("no windows", "huge windows"), doors, footprint ("smaller buildings"), the most floors
//! ("sixty floors", "skyscrapers"), trees ("giant trees", "a forest"), parks, plazas, benches and "normal city
//! again"; one `Command::Patch` of `city.form` (with `settings` for the towers and `city.palette` for the whole
//! city). Look words with it are read by `city_wish` ("red pyramids", "neon skyscrapers").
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
//! game as the parts before leave it. Who is excepted stays: every kind named after "except", "all but",
//! "other than" or "only" ("remove everything except the spiders and the bears"; "kill everything except
//! the spiders" ends the others), and a part that says who stays takes nothing away ("remove the dogs, keep
//! the spiders and the bears", "kill the spiders but spare the bears", "..., my pets stay"). A `Reading`
//! says whether the rules understood the whole line; what they did not read goes to the AI agent when it is
//! there; an unknown verb at the start, an unread "not", or an unread word for staying in a wish that takes
//! creatures away makes the rules do nothing (the wish might be the opposite).
//! The AI agent takes every other command and any compound wish (`is_compound`: "make the dogs giant pink
//! spiders"): it gets every setting with its meaning, range and current value (`agent_prompt`) and answers
//! with JSON naming the new values and a sentence for the player (`agent_reply` turns it into commands): names
//! in `set`, game operations (`save_game`, `load_game`, `delete_game`, `new_game`, `list_games`), any
//! section of the game document (`game`) under its own key (all of them one `Command::Patch`), and what
//! happens now under `do` (`Action`: spawn creatures, clear them).

use bevy::prelude::*;

use serde_json::{Map, Value, json};

use crate::creatures::{self, BodyField, Kind, Species};
use crate::form::{Choice, CityForm, Roof, Style};
use crate::game::{self, Games, Parts};
use crate::level::TreeLook;
use crate::look::{Group, Light, SkyColor};
use crate::targets::{Side, Sides};
use crate::textures::Tex;
use crate::tuning::{Knob, Tuning, Unit};

mod weapon_rules;
mod world_rules;

pub(crate) use world_rules::asks_goal;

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
    /// one pack (of this side whatever their kind's sides; None: as the kind's sides roll).
    Spawn {
        kind: String,
        count: u32,
        side: Option<Side>,
    },
    /// The living creatures drop dead: all of them, or those of the kind of this name. Pets stay; new
    /// packs keep coming by the settings.
    ClearCreatures(Option<String>),
    /// The living creatures of this side drop dead ("kill the enemies", "kill all hostile creatures");
    /// pets stay.
    ClearSide(Side),
    /// The player calls the friends: every friend creature pack and friendly player within
    /// `targets::RALLY_RANGE` comes and stays near for a while (`targets::Rally`).
    Rally,
    /// A blast of this radius (m, before the blast size setting) at the point the player looks at (in
    /// front when nothing is in view): "blow this up", "a big explosion".
    Blast(f32),
    /// A blast of this radius (m, before the setting) on the nearest group in view of the creatures of the
    /// kind of this name (None: of any kind): "blow up the spiders", "kill them with a bomb".
    BombKind { kind: Option<String>, radius: f32 },
    /// The building the player looks at comes down: "destroy that building".
    DestroyBuilding,
    /// An earthquake of a strength (0 weak, 1 normal, 2 strong): "earthquake", "a strong earthquake".
    Earthquake(u8),
    /// This many meteors fall on the point the player looks at (an air strike: closer together, faster).
    Meteors { count: u32, strike: bool },
    /// Every building of the loaded city comes down: "level the city", "destroy everything".
    LevelCity,
    /// The loaded city is generated again as its settings have it, the damage gone: "rebuild the city".
    RebuildCity,
    /// The player is put somewhere (`teleport::Place`): the point in view, a roof, the highest place, the
    /// street, a pit, an artifact, a distance in a direction, home.
    Teleport(crate::teleport::Place),
    /// This many (1 to `calls::CALL_MOST`) other players, strangers, cars, artifacts or light sticks come in
    /// front of the player (players and strangers of this side; None: as the settings roll).
    Call {
        thing: crate::calls::Thing,
        count: u32,
        side: Option<Side>,
    },
    /// Every living car, stranger or other player goes (until the game brings new ones).
    Clear(crate::calls::Thing),
    /// The round of the game starts again, in a new world (`rules::Round::restart`).
    RestartRound,
    /// The flashlight goes on (true) or off, as the F key switches it: "turn on the flashlight".
    Flashlight(bool),
}

impl Action {
    /// Whether it damages the city: an undo cannot bring that back.
    pub(crate) fn damages(&self) -> bool {
        matches!(
            self,
            Action::Blast(_)
                | Action::BombKind { .. }
                | Action::DestroyBuilding
                | Action::Earthquake(_)
                | Action::Meteors { .. }
                | Action::LevelCity
        )
    }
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
    /// The game as it was before the last line that changed it (`game::Games::record`).
    Undo,
    /// What the last undo took back, again.
    Redo,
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

/// Whether a line names more colours than one old colour rule takes: two colours, or one said again next to
/// the eyes ("make the dogs blue with green eyes", "red dogs with red eyes").
fn mixed_colors(w: &[String]) -> bool {
    let colors: Vec<&String> = w
        .iter()
        .filter(|x| COLORS.iter().any(|c| c.0 == x.as_str()))
        .collect();
    colors.iter().any(|c| *c != colors[0])
        || (colors.len() > 1 && w.iter().any(|x| x == "eye" || x == "eyes"))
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
const VERBS: [&str; 33] = [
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
    "shut",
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
pub(crate) const COLORS: [(&str, &str, (f32, f32, f32)); 28] = [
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
    ("golden", "gold", (0.9, 0.7, 0.15)),
    ("silver", "silver", (0.75, 0.76, 0.78)),
    ("beige", "beige", (0.87, 0.8, 0.65)),
    ("turquoise", "turquoise", (0.2, 0.8, 0.72)),
    ("lime", "lime", (0.62, 0.9, 0.15)),
    ("navy", "navy", (0.08, 0.12, 0.42)),
    ("maroon", "maroon", (0.45, 0.07, 0.1)),
    ("magenta", "magenta", (0.9, 0.12, 0.75)),
    ("teal", "teal", (0.08, 0.5, 0.5)),
    ("olive", "olive", (0.45, 0.45, 0.14)),
    ("indigo", "indigo", (0.29, 0.12, 0.6)),
    ("lavender", "lavender", (0.76, 0.66, 0.92)),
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
/// Direction words that say how many or how much of anything, not how it is ("more", "fewer"; not
/// "faster", "bigger").
const AMOUNT: [&str; 14] = [
    "more", "less", "fewer", "increase", "decrease", "up", "down", "extra", "another", "high",
    "low", "higher", "lower", "little",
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
const NUMBERS: [(&str, f32); 30] = [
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
    ("thousand", 1000.0),
];

/// The words of a line, lower case; "don't" reads "do not", a number said in two words or more is one word
/// in digits ("twenty five" is "25", "two dozen" is "24", "one hundred and ten" is "110", "a thousand" is
/// "1000").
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
    // A number below a hundred at `i` in one or two words ("ten", "twenty five"), with its word count.
    let small = |i: usize| -> Option<(f32, usize)> {
        let n = w.get(i).and_then(|x| word(x)).filter(|n| *n < 100.0)?;
        let unit = w.get(i + 1).and_then(|x| word(x)).filter(|u| *u < 10.0);
        match unit {
            Some(u) if n >= 20.0 && n % 10.0 == 0.0 => Some((n + u, 2)),
            _ => Some((n, 1)),
        }
    };
    let mut out: Vec<String> = Vec::with_capacity(w.len());
    let mut i = 0;
    while i < w.len() {
        let next = w.get(i + 1).map(String::as_str);
        // "twenty five"; "two dozen", "three hundred", "a thousand".
        let tens = word(&w[i]).filter(|t| (20.0..100.0).contains(t) && t % 10.0 == 0.0);
        let unit = next.and_then(word).filter(|u| *u < 10.0);
        let times = match next {
            Some("dozen") => Some(12.0),
            Some("hundred") => Some(100.0),
            Some("thousand") => Some(1000.0),
            _ => None,
        };
        let count = if w[i] == "a" {
            Some(1.0)
        } else {
            one_number(&w[i])
        };
        let both = tens
            .zip(unit)
            .map(|(t, u)| t + u)
            .or_else(|| count.zip(times).map(|(n, m)| n * m));
        match both {
            // "one hundred and ten": the rest after "and" too.
            Some(n)
                if times.is_some_and(|m| m >= 100.0)
                    && w.get(i + 2).is_some_and(|x| x == "and") =>
            {
                match small(i + 3) {
                    Some((m, k)) => {
                        out.push(format!("{}", n + m));
                        i += 3 + k;
                    }
                    None => {
                        out.push(format!("{n}"));
                        i += 2;
                    }
                }
            }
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

/// A word for creatures of the game by itself: a dog, creature or pet word, or one of a preset.
fn creature_word(x: &str) -> bool {
    DOG.contains(&x) || CREATURE.contains(&x) || PET.contains(&x) || Species::from_word(x).is_some()
}

/// Words that may stand before the first word that counts ("please", "ok", "well").
const OPENERS: [&str; 10] = [
    "please", "hey", "ok", "okay", "watch", "so", "and", "but", "well", "then",
];
/// Little words that may stand before the creatures a line starts with.
const ARTICLES: [&str; 10] = [
    "the", "a", "an", "these", "those", "all", "some", "my", "our", "your",
];

/// Whether a line asks something instead of wishing it: it starts with a question word ("how do I add
/// spiders?", "did you remove the spiders"), asks how or why anywhere ("tell me how to remove the
/// spiders"), asks what the creatures can do ("can spiders have no legs?": "can" without "I", "we" or
/// "you"), or ends with a question mark and has no command word. Such a line is never carried out.
fn asks(line: &str) -> bool {
    let w = words(line);
    let first = w.iter().position(|x| !OPENERS.contains(&x.as_str()));
    let verb = polite(&w)
        || w.iter().any(|x| {
            let x = x.as_str();
            TRIGGERS.contains(&x) || VERBS.contains(&x) || GAME_TRIGGERS.contains(&x)
        });
    let able = first.is_some_and(|i| {
        ["can", "could", "may", "might", "will", "would"].contains(&w[i].as_str())
            && w[i + 1..]
                .iter()
                .find(|x| !ARTICLES.contains(&x.as_str()))
                .is_some_and(|x| creature_word(x))
    });
    // "Don't let the spiders attack me" tells, it does not ask.
    let forbids = first.is_some_and(|i| {
        w[i] == "do"
            && w.get(i + 1).is_some_and(|x| x == "not")
            && w.get(i + 2).is_some_and(|x| x == "let")
    });
    (first.is_some_and(|i| ASKS.contains(&w[i].as_str())) && !forbids)
        || w.iter().any(|x| x == "how" || x == "why")
        || able
        || (line.trim_end().ends_with('?') && !verb)
}

/// Command words that also stand in plain statements.
const WEAK: [&str; 9] = [
    "no", "more", "less", "fewer", "half", "double", "triple", "low", "high",
];

/// Whether the words after a remark's comma are a short wish by themselves: they start with a weak command
/// word and have nothing but what a wish is made of ("fewer please", "more speed please", "half the size
/// please", "more dogs"; a "no" needs what there shall be none of and a "please": "no dogs please"). "No
/// doubt", "no?", "no dogs", "more or less" and "more than the spiders" ask nothing.
fn short_wish(tail: &str) -> bool {
    /// What a wish may be about besides creatures and their body parts.
    const ABOUT: [&str; 8] = [
        "size",
        "health",
        "sight",
        "smartness",
        "packs",
        "pack",
        "many",
        "few",
    ];
    /// Little words that may stand before the command word ("a bit less speed").
    const BEFORE: [&str; 8] = ["just", "a", "bit", "little", "much", "far", "way", "some"];
    let w = words(tail);
    let is = |x: &str, list: &[&str]| list.contains(&x);
    let thing = |x: &str| creature_word(x) || limb(x).is_some();
    let lists: [&[&str]; 9] = [
        &WEAK, &OPENERS, &BEFORE, &ABOUT, GLUE, &SPEED, &BITE, &BIG, &SMALL,
    ];
    let plain = |x: &String| {
        let x = x.as_str();
        thing(x)
            || one_number(x).is_some()
            || QUALITIES.iter().any(|q| q.0.contains(&x))
            || lists.iter().any(|list| is(x, list))
    };
    let lead = w
        .iter()
        .position(|x| !is(x, &OPENERS) && !is(x, &BEFORE))
        .filter(|i| is(&w[*i], &WEAK));
    let has = |x: &str| w.iter().any(|y| y == x);
    lead.is_some_and(|i| w[i] != "no" || (w.iter().any(|x| thing(x)) && has("please")))
        && w.iter().all(plain)
        && !(has("or") || has("than") || has("as"))
}

/// Whether a line says how things are instead of wishing something: "there are no spiders here", "I see no
/// spiders", "the dogs are more dangerous than the spiders", "the dogs want to kill me", "the dogs are
/// trying to kill me", and what the creatures do or got, told with them first ("the dogs kill me every
/// time", "my pets kill the spiders", "the spiders have no legs", "the dogs got more dangerous"), or what
/// the player sees, said short ("no spiders here", "no spiders yet"). The words it shares with wishes
/// ("no", "more", "want", "kill") make it none; with a command word of the player's own it is a wish ("I
/// have no pets, give me two", "the dogs are too strong, make them weaker"), and so it is with a short wish
/// after a comma (`short_wish`: "the dogs are too slow, more speed please"). Such a line is never carried
/// out.
fn states(line: &str) -> bool {
    const BE: [&str; 10] = [
        "are", "is", "am", "was", "were", "re", "seem", "seems", "look", "looks",
    ];
    /// What creatures named first in a line do in a statement about them.
    const DO: [&str; 20] = [
        "are", "is", "was", "were", "re", "want", "wants", "will", "would", "can", "could", "keep",
        "keeps", "try", "tries", "tried", "seem", "seems", "look", "looks",
    ];
    /// What creatures named first in a line do themselves, in plain words: the player asks nothing.
    const ACT: [&str; 28] = [
        "glow",
        "glows",
        "kill",
        "kills",
        "killed",
        "slay",
        "slays",
        "destroy",
        "destroys",
        "destroyed",
        "exterminate",
        "annihilate",
        "wipe",
        "take",
        "takes",
        "took",
        "eat",
        "eats",
        "ate",
        "attack",
        "attacks",
        "attacked",
        "hunt",
        "hunts",
        "chase",
        "chases",
        "got",
        "had",
    ];
    /// Where and when the player sees none ("no spiders here", "no dogs around yet").
    const HERE: [&str; 12] = [
        "here", "there", "anywhere", "around", "nearby", "yet", "left", "so", "far", "in", "sight",
        "near",
    ];
    /// What "I" or "we" do in a statement.
    const SEE: [&str; 30] = [
        "see", "saw", "hear", "heard", "think", "thought", "have", "had", "got", "like", "love",
        "hate", "found", "find", "notice", "noticed", "know", "knew", "feel", "felt", "am", "m",
        "was", "were", "re", "ve", "guess", "believe", "met", "fear",
    ];
    /// Words of a wish that is said like a statement ("the dogs should have more legs than the spiders").
    const SHOULD: [&str; 6] = ["should", "must", "shall", "need", "needs", "wish"];
    let w = words(line);
    if polite(&w) {
        return false;
    }
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let command =
        |x: &str| TRIGGERS.contains(&x) || VERBS.contains(&x) || GAME_TRIGGERS.contains(&x);
    // What the creatures want is no wish of the player: "the dogs want to kill me".
    let theirs = |i: usize| w[i] == "want" && i > 0 && creature_word(&w[i - 1]);
    let first = (0..w.len()).find(|i| command(&w[*i]));
    if first.is_some_and(theirs) {
        return true;
    }
    let strong = |x: &String| command(x) && !WEAK.contains(&x.as_str());
    let start = (0..w.len()).find(|i| !is(*i, &OPENERS)).unwrap_or(0);
    // The creatures do something themselves ("the dogs are trying to kill me", "the spiders will kill my
    // pets"), and no wish of the player follows in a part of its own.
    let named = (start..w.len())
        .find(|i| !is(*i, &ARTICLES))
        .unwrap_or(w.len());
    let verb = (named..w.len())
        .find(|i| !creature_word(&w[*i]))
        .filter(|i| *i > named);
    let does = verb.filter(|i| is(*i, &DO));
    let tail = line.split_once([',', ';', '!']).map_or("", |cut| cut.1);
    let joint = w
        .iter()
        .position(|x| ["and", "then", "but", "so", "please"].contains(&x.as_str()));
    // A wish of the player's own after the remark: a command word, or a short wish after the comma.
    let later = words(tail).iter().any(strong)
        || joint.is_some_and(|at| w[at + 1..].iter().any(strong))
        || short_wish(tail);
    if does.is_some_and(|at| w[at + 1..].iter().any(|x| command(x))) && !later {
        return true;
    }
    // What they do or got, in plain words: "the dogs kill me every time", "the spiders have no legs",
    // "the dogs got more dangerous" ("the spiders got to go" is a wish).
    // After a possessive the word is a noun ("their glow too").
    let possessive = is(named, &["their", "its", "his", "her"]);
    let acts = !possessive
        && verb.is_some_and(|i| {
            (is(i, &ACT)
                && !(is(i, &["got", "had"]) && is(i + 1, &["to"]))
                && !(is(i, &["glow", "glows"]) && is(i + 1, &["off", "out", "less", "more"])))
                || (is(i, &["have", "has"]) && is(i + 1, &["no"]))
        });
    if acts && !later {
        return true;
    }
    if later || w.iter().any(strong) || has(&SHOULD) {
        return false;
    }
    if says_how(&w) {
        return true;
    }
    if weather_said(&w[start..]) {
        return true;
    }
    // "No spiders here", "no dogs or spiders around yet": nothing but the creatures and where there are
    // none ("no spiders" and "no spiders here please" are wishes).
    let seen = &w[(start + 1).min(w.len())..];
    let word = |x: &String, list: &[&str]| list.contains(&x.as_str());
    let none_here = is(start, &["no"])
        && seen.first().is_some_and(|x| creature_word(x))
        && seen.iter().any(|x| word(x, &HERE))
        && seen.iter().all(|x| {
            creature_word(x) || word(x, &HERE) || word(x, &["and", "or", "the", "at", "all"])
        });
    none_here
        || (is(start, &["there"]) && (is(start + 1, &BE) || is(start + 1, &["s"])))
        || (is(start, &["i", "we"]) && is(start + 1, &SEE))
        || (has(&WEAK) && (has(&BE) || (has(&["have", "has"]) && has(&["than"]))))
}

/// Whether words (after the openers) say what the weather is like, a remark: "it's raining", "its snowing",
/// "it rains too much", "it is sunny", "the weather is nice".
pub(crate) fn weather_said(w: &[String]) -> bool {
    const WEATHER_NOW: [&str; 18] = [
        "raining",
        "snowing",
        "rains",
        "snows",
        "pouring",
        "pours",
        "storming",
        "storms",
        "thundering",
        "drizzling",
        "hailing",
        "sunny",
        "stormy",
        "windy",
        "cloudy",
        "foggy",
        "rainy",
        "snowy",
    ];
    const BE: [&str; 6] = ["is", "was", "s", "seems", "looks", "feels"];
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let it = is(0, &["it", "its"])
        && (is(1, &WEATHER_NOW) || (is(1, &["s", "is", "was"]) && is(2, &WEATHER_NOW)));
    let weather = (0..w.len()).any(|i| w[i] == "weather" && is(i + 1, &BE));
    (it || weather) && !w.iter().any(|x| strong(x))
}

/// Whether a part of a line says what the weather is like (`weather_said`, past "well", "oh"...).
pub(crate) fn weather_remark(part: &str) -> bool {
    let w = words(part);
    let start = w
        .iter()
        .position(|x| !OPENERS.contains(&x.as_str()))
        .unwrap_or(w.len());
    weather_said(&w[start..])
}

/// Whether words say how things are as a complaint ("the buildings are too red", "too many dogs", "the
/// dogs glow too much") or a comparison ("the dogs glow more than the spiders", "the buildings are taller
/// than the trees", "the spiders have more legs than the dogs"), for any attribute. The one remark test of
/// every reader: what it complains of or compares is no value to set.
fn says_how(w: &[String]) -> bool {
    /// The verbs a comparison says how its things are with.
    const BY: [&str; 18] = [
        "are", "is", "am", "was", "were", "re", "seem", "seems", "look", "looks", "glow", "glows",
        "have", "has", "run", "runs", "move", "moves",
    ];
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    // "too red", "too many", "too much" ("the bears too" asks for more).
    let complains = (0..w.len()).any(|i| {
        w[i] == "too"
            && w.get(i + 1).is_some_and(|x| {
                !FILL.contains(&x.as_str()) || ["much", "many", "often"].contains(&x.as_str())
            })
    });
    complains || (has(&["than"]) && has(&BY))
}

/// Whether a part of a line is a remark: it says how things are (`says_how`) with no command word of the
/// player's own and no "should" ("the grass is too green", "they are too red", "the dogs glow less than
/// the spiders"; not "make them less red than the sky", "the dogs should be bigger than the spiders").
fn remark(part: &str) -> bool {
    let w = words(part);
    let command = |x: &str| {
        (TRIGGERS.contains(&x) || VERBS.contains(&x) || GAME_TRIGGERS.contains(&x))
            && !WEAK.contains(&x)
    };
    !polite(&w)
        && !w.iter().any(|x| {
            command(x) || ["should", "must", "shall", "need", "needs", "wish"].contains(&x.as_str())
        })
        && says_how(&w)
}

/// A line with a remark after a wish: the line without it, so the remark changes nothing and the wish
/// is done alone ("paint the grass red, the grass is too green": "paint the grass red"; "make the buildings
/// blue, they are too red"). A part after the remark that points back at it gets the remark's thing ("make
/// the sky green, the buildings are too red, make them blue": "... make the buildings blue"). A remark that
/// leads the line is `after_remark`'s; None when no later part is a remark.
fn without_remarks(line: &str) -> Option<String> {
    let parts = cuts(line);
    let dropped: Vec<bool> = (0..parts.len())
        .map(|i| i > 0 && remark(&line[parts[i].0..parts[i].1]))
        .collect();
    if !dropped.contains(&true) {
        return None;
    }
    let mut out = String::new();
    for (i, (from, to)) in parts.iter().enumerate() {
        if dropped[i] {
            continue;
        }
        let mut text = line[*from..*to].to_string();
        if i > 0 && dropped[i - 1] {
            let (a, b) = parts[i - 1];
            if let Some(subject) = remark_subject(&line[a..b]) {
                text = as_said(&text, &subject);
            }
        }
        if !out.is_empty() {
            out.push_str(&line[parts[i - 1].1..*from]);
        }
        out.push_str(&text);
    }
    Some(out)
}

/// The words of a line as typed (case kept), split like `words`.
fn raw_words(line: &str) -> Vec<&str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '.')
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty())
        .collect()
}

/// The words the rules did not read as the player typed them, in the order of the line: case, apostrophes
/// and number words kept ("Don't", "twenty five"), each once; a word the line does not have as typed stays
/// as read.
pub(crate) fn as_typed(line: &str, rest: &[String]) -> Vec<String> {
    let tokens: Vec<&str> = line
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|t| !t.is_empty())
        .collect();
    let mut left: Vec<String> = rest.to_vec();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        // Two tokens read as one word ("twenty five": "25").
        if i + 1 < tokens.len()
            && let [one] = words(&format!("{} {}", tokens[i], tokens[i + 1])).as_slice()
            && words(tokens[i]).first() != Some(one)
            && let Some(at) = left.iter().position(|x| x == one)
        {
            left.remove(at);
            out.push(format!("{} {}", tokens[i], tokens[i + 1]));
            i += 2;
            continue;
        }
        let read = words(tokens[i]);
        let hits: Vec<usize> = read
            .iter()
            .filter_map(|x| left.iter().position(|y| y == x))
            .collect();
        if !hits.is_empty() {
            for x in &read {
                if let Some(at) = left.iter().position(|y| y == x) {
                    left.remove(at);
                }
            }
            out.push(tokens[i].to_string());
        }
        i += 1;
    }
    out.extend(left);
    out
}

/// Whether the line is meant as a command: it has a trigger word or is a game operation. A question
/// (`asks`: "how do I add spiders?", "how do I save a game?", "how do I start a new game?") is none, nor is
/// a line that says how things are (`states`: "there are no spiders here").
pub(crate) fn is_command_like(line: &str) -> bool {
    if game_op(line).is_some() {
        return true;
    }
    if asks(line) || states(line) {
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
    // A destruction wish the rules did not read is a wish too ("destroy that tower over the bridge").
    let havoc = |x: &String| {
        let x = x.as_str();
        (VERBS.contains(&x) && !WEAK.contains(&x))
            || BOOM.contains(&x)
            || DEMOLISH.contains(&x)
            || REBUILD.contains(&x)
            || QUAKE.contains(&x)
            || METEOR.contains(&x)
    };
    has(&TRIGGERS)
        || has(&GAME_TRIGGERS)
        || (!havoc_remark(line) && w.iter().any(havoc))
        || imperative(&w)
}

/// Verbs of a plain imperative that no rule needs as a trigger word ("widen the field of view", "raise the
/// buildings", "show me the time").
const IMPERATIVES: [&str; 40] = [
    "widen",
    "narrow",
    "raise",
    "lower",
    "show",
    "hide",
    "open",
    "close",
    "speed",
    "slow",
    "grow",
    "extend",
    "shorten",
    "lengthen",
    "brighten",
    "darken",
    "lighten",
    "boost",
    "reduce",
    "activate",
    "deactivate",
    "toggle",
    "mute",
    "unmute",
    "maximize",
    "minimize",
    "fly",
    "zoom",
    "equip",
    "use",
    "build",
    "fill",
    "flatten",
    "restore",
    "strengthen",
    "weaken",
    "expand",
    "teleport",
    "warp",
    "collect",
];
/// Comparatives a wish may start with ("faster day", "lower gravity", "louder sounds").
const COMPARATIVES: [&str; 24] = [
    "faster", "slower", "quicker", "bigger", "smaller", "larger", "taller", "shorter", "longer",
    "louder", "quieter", "brighter", "darker", "stronger", "weaker", "higher", "lower", "wider",
    "narrower", "heavier", "lighter", "tougher", "smarter", "deeper",
];

/// Whether words are a plain imperative: after the openers and polite words ("please", "can you") a verb
/// of `IMPERATIVES`; a comparative first in a line that compares nothing and is no remark ("faster day"; not
/// "faster than the dogs", "bigger is better"); or a setting called by its own name and nothing else ("god
/// mode"). Such a line is a wish, never a question: the rules read it or the agent gets it.
fn imperative(w: &[String]) -> bool {
    const POLITE: [&str; 7] = ["can", "could", "would", "will", "you", "just", "now"];
    let Some(i) = w
        .iter()
        .position(|x| !OPENERS.contains(&x.as_str()) && !POLITE.contains(&x.as_str()))
    else {
        return false;
    };
    let rest: Vec<&str> = w[i..].iter().map(String::as_str).collect();
    let compares = rest.contains(&"than") || rest.iter().any(|x| REMARKS.contains(x));
    let by_name = Knob::ALL.iter().any(|k| k.label() == rest.join(" "));
    IMPERATIVES.contains(&rest[0]) || (COMPARATIVES.contains(&rest[0]) && !compares) || by_name
}

/// Whether a line is a wish for the AI agent when the rules do not read it whole: a command (`is_command_like`),
/// or a line with a verb of a wish no rule needs as a trigger ("teleport me 30 meters forward", "collect two
/// artifacts") or a setting with a change of it ("pistol damage times two"). No question or remark is one.
pub(crate) fn wish_like(line: &str) -> bool {
    if is_command_like(line) {
        return true;
    }
    if asks(line) || states(line) {
        return false;
    }
    let w = words(line);
    let has = |x: &str| w.iter().any(|y| y == x);
    w.iter()
        .any(|x| ["teleport", "tp", "warp", "collect"].contains(&x.as_str()))
        || (knob_in(&w).is_some() && change_in(line).is_some())
        // "I need two bodyguards", not "I need to find the artifacts".
        || w.windows(3).any(|p| p[0] == "i" && p[1] == "need" && p[2] != "to")
        // "keep this world as lava town": a save in other words.
        || (has("keep") && has("as") && ["this", "world", "game", "city"].into_iter().any(has))
        // A slip of speech recognition or the keys in the first word: "maek the dogz purpel".
        || w.first().is_some_and(|x| slip_of_trigger(x))
}

/// Whether a word is a slip of a command word: one letter changed, added or dropped, or two letters
/// swapped ("maek", "chnage"); words under 4 letters and words that are one never are.
fn slip_of_trigger(word: &str) -> bool {
    let swapped = |t: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (word.chars().collect(), t.chars().collect());
        let diff: Vec<usize> = (0..a.len().min(b.len()))
            .filter(|&i| a[i] != b[i])
            .collect();
        a.len() == b.len()
            && diff.len() == 2
            && diff[1] == diff[0] + 1
            && a[diff[0]] == b[diff[1]]
            && a[diff[1]] == b[diff[0]]
    };
    word.chars().count() >= 4
        && !TRIGGERS.contains(&word)
        && TRIGGERS
            .iter()
            .filter(|t| t.len() >= 4)
            .any(|t| crate::game::distance(word, t) == 1 || swapped(t))
}

/// The game operation a line asks for: "save game as lava world", "save this as lava world", "save the game"
/// (under its name), "load game lava world", "open lava world", "list games", "which games do I have", "delete
/// game lava world", "new game". The verb must lead the line (after polite words), so questions stay
/// questions and older commands keep their meaning; a name is taken as typed.
fn game_op(line: &str) -> Option<GameOp> {
    if let Some(op) = undo_op(line) {
        return Some(op);
    }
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

/// Undo or redo, when the line is nothing but that: "undo", "undo that", "take that back", "revert that",
/// "that was wrong, undo", "go back one step", "cancel that", "undo the last thing", "redo".
fn undo_op(line: &str) -> Option<GameOp> {
    const SKIP: [&str; 16] = [
        "please", "oops", "sorry", "hey", "ok", "okay", "watch", "now", "just", "can", "could",
        "you", "i", "want", "to", "and",
    ];
    /// What may stand before it: "that was wrong", "no", "wrong".
    const BEFORE: [&str; 6] = ["that", "was", "wrong", "no", "s", "is"];
    const UNDO: [&[&str]; 22] = [
        &["undo"],
        &["undo", "that"],
        &["undo", "it"],
        &["undo", "this"],
        &["undo", "the", "last", "change"],
        &["undo", "the", "last", "step"],
        &["undo", "the", "last", "thing"],
        &["undo", "the", "last", "one"],
        &["undo", "last", "change"],
        &["undo", "last"],
        &["cancel", "that"],
        &["cancel", "it"],
        &["cancel", "the", "last", "change"],
        &["take", "that", "back"],
        &["take", "it", "back"],
        &["revert"],
        &["revert", "that"],
        &["revert", "it"],
        &["go", "back", "one", "step"],
        &["go", "back", "a", "step"],
        &["one", "step", "back"],
        &["step", "back"],
    ];
    const REDO: [&[&str]; 4] = [
        &["redo"],
        &["redo", "that"],
        &["redo", "it"],
        &["redo", "the", "last", "change"],
    ];
    let w: Vec<String> = words(line)
        .into_iter()
        .filter(|x| !SKIP.contains(&x.as_str()))
        .collect();
    // "That was wrong, undo": the words before count only when the undo follows them.
    let from = w
        .iter()
        .position(|x| !BEFORE.contains(&x.as_str()))
        .unwrap_or(w.len());
    let rest = &w[from..];
    let said = |list: &[&[&str]]| {
        list.iter()
            .any(|c| c.len() == rest.len() && c.iter().zip(rest).all(|(a, b)| a == b))
    };
    if said(&UNDO) {
        Some(GameOp::Undo)
    } else if said(&REDO) {
        Some(GameOp::Redo)
    } else {
        None
    }
}

/// A number in the line (digits or a word; never infinite or "nan").
fn number(w: &[String]) -> Option<f32> {
    w.iter().find_map(|x| one_number(x))
}

/// Words of a wish for creatures nobody designed (`wild_wish`) besides "random" and a number.
const WILD_WORDS: [&str; 30] = [
    "a",
    "an",
    "one",
    "some",
    "new",
    "add",
    "make",
    "create",
    "invent",
    "generate",
    "random",
    "creature",
    "creatures",
    "monster",
    "monsters",
    "beast",
    "beasts",
    "animal",
    "animals",
    "kind",
    "kinds",
    "species",
    "please",
    "me",
    "of",
    "totally",
    "completely",
    "spawn",
    "the",
    "more",
];
/// Verbs that put the creatures asked for in front of the player.
const WILD_SPAWN: [&str; 6] = ["spawn", "give", "call", "bring", "summon", "show"];

/// A seed for a made-up creature: the clock (none in a scripted run) mixed with a counter, so two wishes
/// differ.
fn wild_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let clock = if crate::script::on() || cfg!(test) {
        0
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    };
    clock ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// A wish for creatures nobody designed (`creatures::random_kind`): "add a random creature", "surprise me",
/// "two new random monsters" add made-up kinds that come by themselves; "spawn five random creatures" adds
/// one made-up kind and calls that many of it in front of the player. Other words in the line are left unread.
fn wild_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    let w = words(line);
    let surprise = w.len() == 2 && w[0] == "surprise" && w[1] == "me";
    let random = w.iter().any(|x| x == "random" || x == "randomly");
    let creature = w.iter().any(|x| {
        [
            "creature",
            "creatures",
            "monster",
            "monsters",
            "beast",
            "beasts",
            "animal",
            "animals",
            "kind",
            "kinds",
            "species",
        ]
        .contains(&x.as_str())
    });
    if !surprise && !(random && creature) {
        return None;
    }
    let count = number(&w).map(|n| n.round().max(1.0) as u32);
    let spawn = w.iter().any(|x| WILD_SPAWN.contains(&x.as_str()));
    let room = creatures::MAX_KINDS.saturating_sub(tuning.kinds().len());
    let made = if spawn {
        1
    } else {
        count.unwrap_or(1).min(4) as usize
    }
    .min(room);
    if made == 0 {
        return Some(Reading {
            commands: vec![Command::Say(format!(
                "There are {} kinds of creatures already: remove one first.",
                creatures::MAX_KINDS
            ))],
            whole: true,
            rest: Vec::new(),
        });
    }
    let mut rng = crate::level::Rng(wild_seed());
    let mut kinds = tuning.kinds().to_vec();
    let mut new = Vec::new();
    for _ in 0..made {
        let kind = creatures::random_kind(&mut rng, &kinds);
        new.push(crate::game::kind_json(&kind, true));
        kinds.push(kind);
    }
    let mut commands = vec![Command::Patch(json!({ "creatures": new }))];
    if spawn {
        commands.push(Command::Act(Action::Spawn {
            kind: kinds.last().map_or(String::new(), |k| k.name.clone()),
            count: count.unwrap_or(3).clamp(1, SPAWN_MOST),
            side: None,
        }));
    }
    let rest: Vec<String> = w
        .iter()
        .filter(|x| {
            !WILD_WORDS.contains(&x.as_str())
                && !WILD_SPAWN.contains(&x.as_str())
                && !["randomly", "surprise"].contains(&x.as_str())
                && one_number(x).is_none()
        })
        .cloned()
        .collect();
    Some(Reading {
        commands,
        whole: rest.is_empty(),
        rest,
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

/// Whether a word of a line fits a change of the setting by a direction word alone: a word that is no
/// direction, one that says how many or how much (`AMOUNT`), or one that says a quality the setting has. A
/// setting `knob_in` picks by the quality said takes any ("faster dogs" is their speed); one a thing has for
/// want of another is a number of things and has no speed, size or strength ("faster strangers", "bigger
/// players" and "taller pits" are not read), the hills have a size, gravity a strength, a jump a size and a
/// strength, the fog a distance and a density, a light stick a time, the flashlight a reach and a strength.
fn direction_fits(k: Knob, x: &str) -> bool {
    /// Direction words of a size, a length or a distance.
    const SIZE: [&str; 12] = [
        "bigger",
        "smaller",
        "taller",
        "tall",
        "shorter",
        "longer",
        "deeper",
        "shallower",
        "flatter",
        "closer",
        "farther",
        "further",
    ];
    /// Direction words of a strength.
    const FORCE: [&str; 5] = ["stronger", "weaker", "deadly", "tougher", "softer"];
    /// Direction words of a reach or a time.
    const REACH: [&str; 5] = ["longer", "shorter", "closer", "farther", "further"];
    /// Direction words of a density.
    const DENSE: [&str; 2] = ["denser", "sparser"];
    let qualities: &[&[&str]] = match k {
        Knob::Strangers
        | Knob::Rivals
        | Knob::Dogs
        | Knob::Pets
        | Knob::Pits
        | Knob::Passages
        | Knob::Towers
        | Knob::Wings
        | Knob::Ammo => &[],
        Knob::BuildingDensity => &[&DENSE],
        Knob::Hills => &[&SIZE],
        Knob::Sticks => &[&REACH],
        Knob::Gravity => &[&FORCE],
        Knob::Jump => &[&SIZE, &FORCE],
        Knob::Fog => &[&REACH, &DENSE],
        Knob::Flashlight => &[&REACH, &FORCE],
        _ => return true,
    };
    !(UP.contains(&x) || DOWN.contains(&x))
        || AMOUNT.contains(&x)
        || qualities.iter().any(|q| q.contains(&x))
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
    // A setting's own name of two words or more said as is ("set pistol damage to 2") is that setting.
    let named = Knob::ALL.iter().any(|k| {
        let label: Vec<&str> = k.label().split(' ').collect();
        label.len() >= 2
            && w.windows(label.len())
                .any(|x| x.iter().zip(&label).all(|(a, b)| a == b))
    });
    let param = crate::params::find(line);
    if let Some((i, score)) = param
        && score >= 2.5
        && !named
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
        let c = if pets_go(&w) {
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
            return Some(Command::Patch(json!({"sides": {"players": "friend"}})));
        }
        if has(&HOSTILE) || has(&["enemies", "enemy"]) {
            return Some(Command::Patch(json!({"sides": {"players": "enemy"}})));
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
        // Friends fight for the player, hostile ones hunt it: every kind, whatever the tame share made them.
        let side = |side: Side| {
            Command::Patch(
                json!({"sides": {"creatures": side.word()}, "settings": {"tame_share": 0}}),
            )
        };
        if friendly(&w) {
            return Some(side(Side::Friend));
        }
        if has(&HOSTILE) {
            return Some(side(Side::Enemy));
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
    // A direction word alone changes a setting only by a quality it has (`direction_fits`).
    let directed = !(has(&NORMAL)
        || has(&["double", "twice", "triple", "half"])
        || number(&w).is_some()
        || has(&OFF)
        || has(&ON));
    if let Some(k) = knob_in(&w) {
        if directed && !w.iter().all(|x| direction_fits(k, x)) {
            return None;
        }
        // What there is too much of is no wish for it ("the dogs are too big, make them smaller").
        let wished = |list: &[&str]| {
            (0..w.len()).any(|i| list.contains(&w[i].as_str()) && !(i > 0 && w[i - 1] == "too"))
        };
        // Stopping time or barking, or a flat city, is 0; a switch named alone ("god mode", "infinite ammo") turns on.
        let change = if (matches!(k, Knob::TimeSpeed | Knob::Barking)
            && has(&["stop", "pause", "freeze"]))
            || (k == Knob::Hills && has(&["flat"]))
        {
            Some(Change::Off)
        } else if k == Knob::Size && wished(&BIG) {
            Some(Change::Mul(1.5))
        } else if k == Knob::Size && wished(&SMALL) {
            Some(Change::Mul(1.0 / 1.5))
        } else {
            change_in(line).or(k.is_switch().then_some(Change::On))
        };
        // The flashlight switched on or off is the lamp, as F switches it, not how far it shines.
        if k == Knob::Flashlight
            && let Some(c @ (Change::On | Change::Off)) = change
            && number(&w).is_none()
        {
            return Some(Command::Act(Action::Flashlight(c == Change::On)));
        }
        return change.map(|c| Command::Tune(k, c));
    }
    if loose
        && let Some((i, _)) = param
        && let Some(c) = change_in(line)
    {
        return Some(Command::Param(i, c));
    }
    // A time of day with more or less of something is no jump to it ("faster day", "longer nights").
    if matches!(change_in(line), Some(Change::Mul(_))) {
        return None;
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
/// Verbs that say what the pets there are shall be like ("make my pets glow"), not that one shall come.
const PET_LIKE: [&str; 7] = ["make", "turn", "let", "change", "paint", "color", "colour"];
/// Whether the "no" at `i` only says how things are ("I have no pets", "there are no spiders"): no wish
/// for none.
fn told(w: &[String], i: usize) -> bool {
    const STATED: [&str; 12] = [
        "have", "has", "had", "got", "are", "is", "s", "re", "was", "were", "see", "saw",
    ];
    w[i] == "no" && i > 0 && STATED.contains(&w[i - 1].as_str())
}

/// Whether a line sends the pets away: a removal word that governs them, with nothing but little words and
/// what they are like between ("no pets", "remove my pet dog", "get rid of all my pets"; not the "no" of
/// "no, give me a pet" or "I have no pets", nor the "drop" of "drop a pet dragon here"), the "off" of "turn
/// off the pets" and "switch off my pets", or an off word right after them ("pets off", "send my pets
/// away").
fn pets_go(w: &[String]) -> bool {
    const LITTLE: [&str; 18] = [
        "my", "the", "all", "of", "more", "any", "your", "our", "these", "those", "both", "every",
        "each", "that", "this", "a", "an", "one",
    ];
    let Some(pet) = w.iter().position(|x| PET.contains(&x.as_str())) else {
        return false;
    };
    let like = |x: &str| {
        LITTLE.contains(&x)
            || Species::from_word(x).is_some()
            || COLORS.iter().any(|c| c.0 == x)
            || SIZES.iter().any(|s| s.0.contains(&x))
    };
    // "Drop a pet dragon", "put a pet here" bring one.
    let brought = w.iter().any(|x| PLACE.contains(&x.as_str()))
        || w[..pet]
            .iter()
            .any(|x| ["a", "an", "another"].contains(&x.as_str()));
    let governs = (0..pet).rev().find(|i| !like(&w[*i])).is_some_and(|i| {
        let x = w[i].as_str();
        let turned = x == "off"
            && i > 0
            && ["turn", "switch", "shut", "turning", "switching"].contains(&w[i - 1].as_str());
        (NO_PETS.contains(&x) || ["disable", "zero", "none"].contains(&x) || turned)
            && !told(w, i)
            && !(PUT.contains(&x) && brought)
    });
    // "Right away" is at once.
    let off = |i: usize| match w[i].as_str() {
        "off" | "none" | "zero" | "gone" => true,
        "away" => !["right", "straight"].contains(&w[i - 1].as_str()),
        _ => false,
    };
    governs || (pet + 1..w.len().min(pet + 4)).any(off)
}

/// Words that say creatures stay ("keep the spiders", "spare the bears", "my pets stay", "the dogs are
/// fine"): a part of a line with one of them takes nothing away, and one left unread in a wish that takes
/// creatures away makes the rules do nothing.
const KEEP: [&str; 17] = [
    "keep",
    "keeps",
    "spare",
    "spares",
    "stay",
    "stays",
    "remain",
    "remains",
    "fine",
    "alone",
    "untouched",
    "unharmed",
    "survive",
    "survives",
    "live",
    "lives",
    "protect",
];

/// Where a line says that creatures stay: a `KEEP` word, or a "leave" that leads it ("leave the bears").
fn keep_at(w: &[String]) -> Option<usize> {
    let lead = w
        .iter()
        .position(|x| !LEAD.contains(&x.as_str()))
        .filter(|i| w[*i] == "leave");
    lead.or_else(|| w.iter().position(|x| KEEP.contains(&x.as_str())))
}

/// Whether the `KEEP` word at `i` is said of creatures ("spare the bears", "the spiders stay"), not of
/// the player ("leave me alone", "I want to live", "keep me alive") or of keeping away ("stay away from
/// me").
fn keeps_creatures(w: &[String], i: usize) -> bool {
    const ME: [&str; 6] = ["i", "me", "we", "us", "myself", "ourselves"];
    /// Words between the one who stays and the staying ("I just want to live", "so I can stay alive").
    const HELP: [&str; 22] = [
        "to", "can", "could", "will", "would", "should", "shall", "must", "may", "want", "wants",
        "wanna", "need", "needs", "just", "still", "all", "be", "am", "m", "ll", "d",
    ];
    let word = |j: usize| w.get(j).map_or("", String::as_str);
    if ["away", "back", "out", "off", "clear"].contains(&word(i + 1)) {
        return false;
    }
    let who = match word(i) {
        // Whom it keeps.
        "keep" | "keeps" | "spare" | "spares" | "protect" => {
            (i + 1..w.len()).find(|j| !ARTICLES.contains(&word(*j)))
        }
        // Who stays.
        _ => (0..i).rev().find(|j| !HELP.contains(&word(*j))),
    };
    who.is_none_or(|j| !ME.contains(&word(j)))
}

/// Where a line excepts the creatures named after it from what it asks: "except", "excluding", "other
/// than", "apart from", and "but" after a word for all ("all but the spiders", "every creature but the
/// bears").
fn excepts(w: &[String]) -> Option<usize> {
    const ALL: [&str; 14] = [
        "nothing",
        "everything",
        "all",
        "anything",
        "everyone",
        "everybody",
        "creatures",
        "creature",
        "monsters",
        "animals",
        "beasts",
        "enemies",
        "them",
        "kinds",
    ];
    (0..w.len()).find(|i| {
        let before = |list: &[&str]| *i > 0 && list.contains(&w[i - 1].as_str());
        match w[*i].as_str() {
            "except" | "excluding" | "besides" => true,
            "than" => before(&["other"]),
            "from" => before(&["apart", "aside"]),
            "but" => before(&ALL),
            _ => false,
        }
    })
}

/// Whether a command takes creatures away: it kills them, removes a kind, leaves only some kinds, or
/// switches the packs or the pets off.
fn takes_away(cmd: &Command) -> bool {
    match cmd {
        Command::Act(Action::ClearCreatures(_) | Action::ClearSide(_))
        | Command::Tune(Knob::Dogs | Knob::Pets, Change::Off)
        | Command::Species(_) => true,
        Command::Patch(doc) => {
            let kinds = &doc["creatures"];
            kinds["replace"] == json!(true)
                || kinds
                    .as_array()
                    .is_some_and(|items| items.iter().any(|item| item["remove"] == json!(true)))
        }
        _ => false,
    }
}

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
    // What there is too much of is a complaint, no wish for it ("the spiders are too big, half the size
    // please"): its word is passed over, and counts as read when the line asks something of the kind.
    let too = |i: usize| i > 0 && is(i - 1, &["too"]);
    // The words of the part of the line the word at `i` stands in: a modifier belongs to its own part
    // ("make the dogs fly and the buildings higher" flies the dogs as high as they fly now).
    let joint = |j: &usize| ["and", "then", "plus", "but"].contains(&w[*j].as_str());
    let scope = |i: usize| {
        let from = (0..i).rev().find(joint).map_or(0, |j| j + 1);
        from..(i + 1..w.len()).find(joint).unwrap_or(w.len())
    };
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
        let word = |list: &[&str]| scope(i).find(|j| !used[*j] && list.contains(&w[*j].as_str()));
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
                let high = scope(i).any(|j| is(j, &["higher", "high"]));
                let low = scope(i).any(|j| is(j, &["lower", "low"]));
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
            // Too much glow is a complaint, no wish for it ("the dogs glow too much").
            "glow" | "glows" | "glowing" | "shine" | "shining" | "luminous"
                if glow_too(w, i).is_some() =>
            {
                for j in glow_too(w, i).unwrap_or_default() {
                    used[j] = true;
                }
                0
            }
            "glow" | "glows" | "glowing" | "shine" | "shining" | "luminous" => {
                // Off: a "no" or "stop" before it, an "off" or "out" in its own part of the line ("turn off
                // the glow of the dogs", "switch off the dogs' glow", "the dogs' glow off"; not the "off" of
                // "... and turn the flashlight off"); its words are read too.
                let off: Vec<usize> = scope(i)
                    .filter(|j| {
                        !used[*j]
                            && (is(*j, &["off", "out"])
                                || (is(*j, &["switch", "shut"]) && is(j + 1, &["off", "out"])))
                    })
                    .collect();
                // Less or more of the glow there is ("make them glow less").
                let now = b.get(F::Glow);
                let less = is(i + 1, &["less", "weaker", "dimmer", "fainter", "softer"]);
                let more = is(i + 1, &["more", "stronger", "brighter"]);
                put(
                    &mut t,
                    F::Glow,
                    if not(i) || !off.is_empty() {
                        0.0
                    } else if less {
                        now / 2.0
                    } else if more && now > 0.0 {
                        (now * 1.5).min(1.0)
                    } else {
                        0.8
                    },
                );
                for j in off {
                    used[j] = true;
                }
                if less || more {
                    used[i + 1] = true;
                }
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
            // The packs of a kind: "bigger packs", "the pack size of the spiders to 3", "the packs of the
            // spiders twice as big"; the word alone is a word for the creatures.
            if !own {
                continue;
            }
            const SIZED: [&str; 6] = ["big", "bigger", "large", "larger", "small", "smaller"];
            let sized = |j: &usize| !used[*j] && SIZED.contains(&w[*j].as_str());
            // "pack size", or "the size of the spider packs".
            let after = Some(at + 1).filter(|j| is(*j, &["size", "sizes"]) && !used[*j]);
            let before = (0..at)
                .rev()
                .find(|j| !(past[*j] || is(*j, &["of", "the"])))
                .filter(|j| is(*j, &["size", "sizes"]) && !used[*j]);
            let noun = after.or(before);
            let times = by[at].or(noun.and_then(|j| by[j]));
            // A size word with a factor anywhere after the packs ("... twice as big"), else one before the
            // creatures' name ("bigger spider packs").
            let far = (at + 1..w.len())
                .find(|j| sized(j) && by[*j].is_some())
                .or_else(|| (at.saturating_sub(3)..at).rev().find(sized));
            // A size word next to the packs; after them it may be the creatures' ("a pack of big spiders").
            let theirs = |j: &usize| *j > at && past.get(j + 1) == Some(&true);
            let grow = m.grow.filter(|_| !m.read.iter().any(theirs));
            let mut read = vec![at];
            let value = if let Some(times) = times {
                Some(kind.pack * times)
            } else if let Some((value, _, j)) =
                noun.and_then(|j| amount(j.max(at), kind.pack, used))
            {
                read.push(j);
                Some(value)
            } else if let Some(g) = grow.filter(|_| far.is_none_or(|j| by[j].is_none())) {
                read.extend(m.read.iter().copied());
                Some(kind.pack * if g >= 1.0 { 1.5 } else { 1.0 / 1.5 })
            } else if let Some(j) = far {
                read.push(j);
                let times = by[j].unwrap_or(1.5);
                Some(if w[j].starts_with("small") {
                    kind.pack / times.max(0.01)
                } else {
                    kind.pack * times
                })
            } else {
                None
            };
            if let Some(value) = value {
                t.fields.insert("pack_size".into(), dec(value));
                read.extend(noun);
                read.iter().for_each(|j| used[*j] = true);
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
        if used[i] || too(i) {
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
        if used[i] || too(i) {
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
        if used[i] || !own || too(i) {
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
    if !t.fields.is_empty() {
        for i in 1..w.len() {
            let x = w[i].as_str();
            let passed = BIG.contains(&x)
                || SMALL.contains(&x)
                || SIZES.iter().any(|s| s.0.contains(&x))
                || QUALITIES.iter().any(|q| q.0.contains(&x))
                || [
                    "fat", "thin", "long", "short", "tall", "wide", "skinny", "slim",
                ]
                .contains(&x);
            used[i] |= too(i) && passed;
        }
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
    // A number wins over a word for some ("a pack of five wolves").
    let free = |i: &usize| !used[*i];
    let some = |i: usize| Some((i, SOME.iter().find(|s| s.0 == w[i])?.1));
    let said = (0..w.len())
        .filter(free)
        .find_map(|i| Some((i, one_number(&w[i])?)))
        .or_else(|| (0..w.len()).filter(free).find_map(some));
    let n = match said {
        Some((i, n)) => {
            used[i] = true;
            // A word for some next to the number says nothing more.
            for (read, x) in used.iter_mut().zip(w) {
                *read |= SOME.iter().any(|s| s.0 == x);
            }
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
                || SIDE_WORDS.iter().any(|s| s.0 == x)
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
    // The creatures' rules read a part about creatures, or one that names nothing: with no creature
    // named, a wish about the player or another thing of the game (`subject_of`) is that thing's, its body
    // and size words too ("make the fog thinner"). Metal and stone without an article are what a body is
    // made of ("make them metal"), no thing (`thing_at`).
    if !subject && subject_of(&w, kinds).is_some() {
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
        // So does a word for staying that is said of creatures in a wish that takes creatures away ("kill
        // the spiders spare the bears"; not "kill the dogs, I want to live").
        let harsh = commands.iter().any(takes_away);
        let turned = |i: usize| {
            let x = w[i].as_str();
            NEGATIONS.contains(&x) || (harsh && KEEP.contains(&x) && keeps_creatures(&w, i))
        };
        if lead.is_some_and(unread) || (0..w.len()).any(|i| unread(i) && turned(i)) {
            commands.clear();
        }
        // A kind that lives, named with nothing read of it and words left unread ("make the dogs too
        // strong"), changes nothing: only the words not understood are told (all read, it is so already:
        // "give my pets wings" when they have some).
        let idle = |item: &Value| {
            item.as_object().is_some_and(|m| m.len() == 1)
                && item["name"]
                    .as_str()
                    .is_some_and(|n| creatures::named(kinds, n).is_some())
        };
        commands.retain(|c| match c {
            Command::Patch(doc) if !rest.is_empty() => doc.as_object().is_none_or(|m| {
                m.len() != 1
                    || !m
                        .get("creatures")
                        .and_then(Value::as_array)
                        .is_some_and(|a| a.iter().all(idle))
            }),
            _ => true,
        });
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
    if !has(&["except", "but"]) && pets_go(&w) {
        mark(&mut used, &NO_PETS);
        mark(
            &mut used,
            &[
                "more", "any", "anymore", "away", "off", "none", "zero", "gone", "disable", "send",
                "switch", "shut",
            ],
        );
        return finish(vec![Command::Tune(Knob::Pets, Change::Off)], used);
    }

    // What the line excepts from what it asks: the creatures named after "except", "all but", "other than".
    let except = excepts(&w);
    // The living ones drop dead: "kill all creatures", "kill the spiders", "remove all creatures now"; with
    // an exception the others ("kill everything except the spiders").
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
            ],
        );
        let clear = |kind: Option<String>| Command::Act(Action::ClearCreatures(kind));
        let mut commands = Vec::new();
        if let Some(except) = except {
            used[except.saturating_sub(1)..=except].fill(true);
            // "kill all creatures, spare the bears" reads "... except spare the bears".
            mark(&mut used, &KEEP);
            let kind = |n: &(usize, usize, Named)| match n.2 {
                Named::Kind(k) => Some(k),
                Named::New(..) => None,
            };
            let spared: Vec<usize> = named
                .iter()
                .filter(|n| n.0 > except)
                .filter_map(kind)
                .collect();
            let mut dying: Vec<usize> = named
                .iter()
                .filter(|n| n.0 < except)
                .filter_map(kind)
                .collect();
            // An exception that names no creatures ("except one", "except the big ones") is not read: the
            // rules do nothing. The pets and the player never die with the others ("except my pets",
            // "except me").
            let ours = |i: usize| is(i, &PET) || is(i, &["me", "myself", "us"]);
            let pets = (except + 1..w.len()).any(ours)
                && (except + 1..w.len()).all(|i| ours(i) || is(i, FILL));
            if !pets && !named.iter().any(|n| n.0 > except) {
                return Some(Reading {
                    commands: Vec::new(),
                    whole: false,
                    rest: vec![w[except].clone()],
                });
            }
            // Only the kinds named before the exception die ("kill the dogs except my pets"), all without
            // one named.
            let all = dying.is_empty() || all_dogs || (0..except).any(|i| is(i, &CREATURE));
            if all {
                dying = (0..kinds.len()).collect();
            }
            dying.retain(|k| !spared.contains(k));
            dying.dedup();
            if all && spared.is_empty() {
                commands.push(clear(None));
            } else if dying.is_empty() {
                commands.push(Command::Say("No other creatures live here.".into()));
            } else {
                commands.extend(dying.iter().map(|k| clear(Some(kinds[*k].name.clone()))));
            }
        } else if everyone || named.is_empty() {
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
    let to = has(&["turn", "change", "transform", "convert", "set"]) && has(&["to"]);
    let swap = has(&["replace", "swap"]) && has(&["with", "by", "for"]);
    let into = has(&["into", "become", "becomes"]) || to || swap;

    // The line speaks of the packs, not of that many creatures: "3 dog packs", "packs of five dogs", "two
    // dogs in each pack" ("a pack of five wolves" is that many).
    let of_packs = has(&["packs"])
        || (1..w.len()).any(|i| {
            w[i] == "pack"
                && (past[i - 1]
                    || (i.saturating_sub(2)..i).any(|j| is(j, &["per", "each", "every", "in"])))
        });
    // Creatures in front of the player now: "spawn five giant spiders", "put ten rats in front of me", and a
    // number of them asked for in any way: "give me five spiders", "five spiders please".
    let counted = !of_packs
        && (0..w.len()).any(|i| {
            const NOT_BETWEEN: [&str; 30] = [
                "as", "than", "of", "size", "sized", "to", "times", "and", "or", "with", "for",
                "in", "kind", "kinds", "sorts", "types", "without", "no", "not", "per", "minute",
                "minutes", "second", "seconds", "hour", "hours", "meters", "metres", "m",
                "percent",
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
                && kind.is_some_and(|j| {
                    (i + 1..j).all(|m| limb(&w[m]).is_none() && !is(m, &NOT_BETWEEN))
                })
        });
    // A pet of a kind asked for is no creature of the packs ("drop a pet dragon here", "a dragon as a pet").
    let pet_of_kind = (0..w.len()).any(|i| {
        is(i, &PET)
            && (named.iter().any(|n| n.0 == i + 1 || n.0 + n.1 == i)
                || (i > 0 && is(i - 1, &["as"]))
                || (i > 1 && is(i - 2, &["as"])))
    });
    // One creature of a side asked for: "give me a friendly dragon".
    let one_sided = !pet_of_kind && one_with_side(&w, kinds);
    let summon = (has(&SPAWN) && !has(&GONE) && !pet_of_kind)
        || (has(&PUT) && has(&PLACE) && !pet_of_kind)
        || one_sided
        || (counted
            && !has(&PET)
            && !into
            && !has(&["remove", "delete", "ban", "banish", "rid", "lose"]));
    if summon {
        mark(&mut used, &SPAWN);
        mark(&mut used, &PUT);
        mark(&mut used, &PLACE);
        // "create five wolves", "add ten rats": that many, now.
        if counted || one_sided {
            mark(&mut used, &ADD);
            mark(&mut used, &["get", "send"]);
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
        // A side for this pack only: "spawn five friendly bears", "two allied dragons", "four bears on my
        // side", "three bears to fight for me" (the first said).
        let side = take_side(&w, &mut used);
        commands.extend(
            who.into_iter()
                .map(|kind| Command::Act(Action::Spawn { kind, count, side })),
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
        // "drop a pet dragon here", "spawn a pet dragon".
        if pet_of_kind {
            mark(&mut used, &SPAWN);
            mark(&mut used, &PUT);
            mark(&mut used, &PLACE);
        }
        if commands.is_empty() {
            return None;
        }
        return finish(commands, used);
    }
    // A pet of a creature nobody knows ("give me a pet unicorn", "a unicorn as a pet"): no pet of another
    // kind instead. An ordinary word of a wish is no creature ("give me a pet quickly").
    if verbal && let Some(pet) = place(&PET) {
        const KNOWN: [&[&str]; 13] = [
            &TRIGGERS, &VERBS, &OFF, &ON, &NORMAL, &UP, &DOWN, &PET, &FRIENDLY, &HOSTILE, &PLACE,
            &GONE, &KEEP,
        ];
        const OTHER: [&str; 35] = [
            "few",
            "several",
            "many",
            "swarm",
            "horde",
            "army",
            "count",
            "number",
            "mode",
            "limit",
            "amount",
            "fast",
            "quick",
            "soon",
            "today",
            "tonight",
            "asap",
            "already",
            "anyway",
            "though",
            "somewhere",
            "nearby",
            "close",
            "next",
            "behind",
            "by",
            "if",
            "when",
            "because",
            "while",
            "until",
            "first",
            "anymore",
            "later",
            "tomorrow",
        ];
        let known = |x: &str| {
            FILL.contains(&x)
                || KNOWN.iter().any(|list| list.contains(&x))
                || OTHER.contains(&x)
                || one_number(x).is_some()
                || (x.ends_with("ly") && !x.ends_with("fly"))
                || limb(x).is_some()
                || QUALITIES.iter().any(|q| q.0.contains(&x))
        };
        // What a creature is like may stand before its name ("a pet purple unicorn").
        const LOOKS: [&str; 14] = [
            "metal", "metallic", "robotic", "steel", "chrome", "iron", "glowing", "luminous",
            "shining", "flying", "floating", "hovering", "upright", "furry",
        ];
        let like = |x: &String| {
            let x = x.as_str();
            COLORS.iter().any(|c| c.0 == x)
                || SIZES.iter().any(|s| s.0.contains(&x))
                || BIG.contains(&x)
                || SMALL.contains(&x)
                || VERY.contains(&x)
                || LOOKS.contains(&x)
        };
        // The creature the pet shall be: the word after "pet", or the one before "as a pet". No name is
        // expected after the pets there are, when the line says what they shall be like or do ("make my
        // pets glow", "make my pet metal").
        let theirs = ["pets", "companions", "buddies"].contains(&w[pet].as_str())
            || (pet > 0
                && is(pet - 1, &["my", "the", "our", "your", "these", "those"])
                && has(&PET_LIKE));
        let after = w[pet + 1..]
            .iter()
            .find(|x| !like(x))
            .map(String::as_str)
            .filter(|_| !theirs);
        let before = (1..pet)
            .rev()
            .take(2)
            .find(|i| w[*i] == "as")
            .map(|i| w[i - 1].as_str());
        let unknown = [after, before].into_iter().flatten().find(|x| !known(x));
        if let Some(x) = unknown {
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
    // "I want the dogs to be rats", "the spiders should be rats": the turn is at "be" ("I want there to be
    // rats" turns nothing).
    let to_be = w
        .windows(2)
        .position(|p| ["to", "should", "shall", "must"].contains(&p[0].as_str()) && p[1] == "be")
        .map(|i| i + 1)
        .filter(|i| past[..*i].iter().any(|p| *p));
    let pivot = place(&["into", "become", "becomes"])
        .or(to_be)
        .or_else(|| place(&["to"]).filter(|_| to))
        .or_else(|| place(&["with", "by", "for"]).filter(|_| swap));
    const NOT_BETWEEN: [&str; 14] = [
        "than", "as", "and", "or", "of", "for", "with", "from", "at", "near", "plus", "to", "in",
        "by",
    ];
    // A "to" may also lead to a number or a measure ("set the size of the dogs to that of the bears",
    // "the dogs to be as big as the bears"): then nothing becomes another.
    let loose = pivot.is_some_and(|p| is(p, &["to", "be"]));
    let measure = |j: usize| {
        is(j, &NOT_BETWEEN)
            || is(j, &["size", "speed", "health", "bite", "damage", "sight"])
            || is(j, &["that", "same", "like"])
            || limb(&w[j]).is_some()
    };
    // What the creatures become follows the turn directly: nothing stands between but an article and
    // what it is like ("to be giant purple bears"; "to be eating the bears" and "make the dogs chase the
    // spiders" turn nothing into another).
    // The words that say what the creature named is like.
    let like = |n: &(usize, usize, Named)| -> Vec<bool> {
        let model = match &n.2 {
            Named::Kind(k) => kinds[*k].clone(),
            Named::New(base, name) => Kind::named(name, *base),
        };
        let mut read = used.clone();
        traits_in(&w, &past, &by, &mut read, &model, true);
        read
    };
    let direct = |from: usize, n: &(usize, usize, Named)| {
        const LINK: [&str; 6] = ["look", "looks", "like", "just", "simply", "now"];
        let read = like(n);
        (from..n.0).all(|j| read[j] || is(j, &ARTICLES) || is(j, &VERY) || is(j, &LINK))
    };
    // Nor is it another's thing ("the dogs should be the bears' friends").
    let last = |n: &(usize, usize, Named)| {
        let end = n.0 + n.1;
        end >= w.len() || is(end, FILL) || like(n)[end]
    };
    // What the creatures shall do to another kind, or be to it, the rules do not know ("I want the dogs
    // to be eating the bears"): nothing is done, no kind added either.
    let after = pivot.and_then(|p| named.iter().find(|n| n.0 > p).map(|n| (p, n)));
    let measured = after.is_some_and(|(p, n)| loose && (p + 1..n.0).any(measure));
    let near = after.is_some_and(|(p, n)| !loose || (direct(p + 1, n) && last(n)));
    if let Some((p, n)) = after
        && !measured
        && !near
        && called.is_none()
    {
        let rest = (p + 1..n.0).filter(|j| !is(*j, FILL) && !is(*j, &ARTICLES));
        return Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: rest.map(|j| w[j].clone()).collect(),
        });
    }
    let target = match pivot {
        Some(_) => after.filter(|_| near && !measured).map(|(_, n)| n),
        None if has(&["make", "turn", "change"]) => named.last().filter(|n| {
            (0..n.0).rev().find(|j| past[*j]).is_some_and(|b| {
                (b + 1..n.0).all(|j| !is(j, &NOT_BETWEEN) && limb(&w[j]).is_none())
                    && direct(b + 1, n)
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
    let only = place(&["only", "solely", "exclusively"]).or(except);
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
        // "Only the spiders and the bears go": the ones named leave, which the rules do not read.
        const GO: [&str; 6] = ["go", "goes", "die", "dies", "leave", "disappear"];
        let listed = named.iter().filter(|n| n.0 > only).map(|n| n.0 + n.1).max();
        let going = listed
            .filter(|_| except.is_none())
            .and_then(|end| (end..w.len()).find(|i| is(*i, &GO) || !is(*i, FILL)))
            .filter(|i| is(*i, &GO));
        if let Some(i) = going.filter(|_| plain) {
            return Some(Reading {
                commands: Vec::new(),
                whole: false,
                rest: vec![w[i].clone()],
            });
        }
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
                    "excluding",
                    "besides",
                    "may",
                    "can",
                    "will",
                    "shall",
                ],
            );
            mark(&mut used, &KEEP);
            if let Some(except) = except {
                used[except.saturating_sub(1)..=except].fill(true);
            }
            let items: Vec<Value> = stay.iter().map(|name| json!({"name": name})).collect();
            let doc = json!({"creatures": {"replace": true, "kinds": items}});
            return finish(vec![Command::Patch(doc)], used);
        }
    }

    // A kind goes: "remove the spiders", "no more bears", "get rid of the dogs", "make the spiders go away",
    // "drop the snakes". All of them, or the only kind: no creatures at all, as the old rule has it. One that
    // is not there: said so.
    let removes = (0..w.len()).any(|i| is(i, &REMOVE) && !told(&w, i));
    let leaves = removes || has(&GONE) || (has(&["drop"]) && !has(&PLACE));
    if leaves && !parts && called.is_none() && (!named.is_empty() || everyone) {
        // With an exception the rules did not read above, they do not know who stays: nothing is done.
        if let Some(except) = except {
            return Some(Reading {
                commands: Vec::new(),
                whole: false,
                rest: vec![w[except].clone()],
            });
        }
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
    let mut made = fresh_items(&mut used, None, fresh.len());
    // A kind brought in with its side: "add friendly cats", "I want friendly wolves".
    if !made.is_empty()
        && let Some(side) = take_side(&w, &mut used)
    {
        for item in &mut made {
            if let Some(map) = item.as_object_mut() {
                map.insert("side".into(), Sides::pure(side).to_json());
            }
        }
    }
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
    // The pets there are, alone, are spoken of ("make my pets glow", "give my pets wings"): their kind is
    // meant ("give me a giant pet" asks for one).
    let nouns = (0..w.len()).any(|i| is(i, &CREATURE) && !is(i, &["they", "their", "them"]));
    let pets_alone = named.is_empty()
        && !nouns
        && (1..w.len())
            .any(|i| is(i, &PET) && is(i - 1, &["my", "the", "our", "your", "these", "those"]));
    let pets = (pets_alone && items.is_empty())
        .then(|| tuning.pet_kind())
        .and_then(|pet| kinds.iter().position(|k| k.name == pet.name));
    let targets: Vec<usize> = if compared {
        vec![old[0]]
    } else if !old.is_empty() {
        old.clone()
    } else if let Some(k) = pets {
        vec![k]
    } else if items.is_empty() {
        (0..kinds.len()).collect()
    } else {
        Vec::new()
    };
    // What the line says of the kinds: by all its wordings for kinds named among several; for all kinds
    // first only by what the settings cannot do.
    let before = used.clone();
    let mut said = said_of(&mut used, &targets, specific || (several && pets.is_some()));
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
        // "Too many" is a complaint, no wish for many ("there are too many dogs, fewer please").
        let too_many = |i: usize| i > 0 && is(i, &["many", "lots"]) && is(i - 1, &["too"]);
        let lots = (0..w.len()).any(|i| is(i, &["many", "lots"]) && !too_many(i));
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
        } else if unread("more") || lots {
            shares.extend(old.iter().map(|k| (*k, share(*k).max(0.5) * 1.5)));
            mark(&mut used, &["more", "many", "lots"]);
        } else if unread("fewer") || unread("less") {
            shares.extend(old.iter().map(|k| (*k, share(*k) / 1.5)));
            mark(&mut used, &["fewer", "less"]);
            for (i, read) in used.iter_mut().enumerate() {
                *read |= too_many(i);
            }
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
        // What the pets there are shall be like, in words the rules do not read ("make my pet
        // invisible"): no wish for one more pet, which the old rule would make of it.
        let theirs =
            pets_alone && has(&PET_LIKE) && !has(&NORMAL) && !has(&ON) && number(&w).is_none();
        return finish(Vec::new(), used).filter(|reading| theirs && !reading.rest.is_empty());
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
    // Nothing to change in the kinds named ("add spiders" when there are spiders, "give my pets wings"
    // when they have some): they are named still.
    if items.is_empty() {
        let same = old.iter().chain(pets.iter().filter(|_| old.is_empty()));
        items.extend(same.map(|k| item(&kinds[*k].name, Map::new())));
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
    // Creatures nobody designed ("add a random creature", "surprise me").
    if let Some(reading) = wild_wish(line, tuning) {
        return reading;
    }
    // A kill of one side first ("kill all hostile creatures" is no wish to make them hostile).
    if let Some(reading) = side_kill(line, tuning) {
        return reading;
    }
    // Sides: a side said like a statement is a wish ("the rats are peaceful").
    if let Some(reading) = side_wish(line, tuning) {
        return reading;
    }
    // A part that says how things are asks nothing.
    if states(line) {
        return Reading::default();
    }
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
            // The old colour rules take one colour: a line with more ("make the dogs blue with green
            // eyes") is left to the creature rules, which give each colour its part, or stays unread.
            Command::CreatureColor(_) | Command::EyeColor(_) if mixed_colors(&w) => return None,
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
        // A wish for the trees says nothing of the creatures the line names too: with one colour for both
        // ("make the trees and the dogs red") the creatures get theirs from the line without the trees;
        // else the line is not read whole ("make the dogs blue the trees red").
        let trees = matches!(commands[0], Command::TreeColor(_) | Command::TreesStill(_));
        let creatures = !named.is_empty()
            || w.iter().any(|x| {
                let x = x.as_str();
                PET.contains(&x)
                    || (CREATURE.contains(&x) && !["they", "their", "them"].contains(&x))
            });
        if trees && creatures {
            let colors = w
                .iter()
                .filter(|x| COLORS.iter().any(|c| c.0 == x.as_str()))
                .count();
            let rest: Vec<&str> = w
                .iter()
                .map(String::as_str)
                .filter(|x| !TREES.contains(x))
                .collect();
            let theirs = (colors == 1)
                .then(|| read_one(&rest.join(" "), tuning))
                .filter(|reading| reading.whole && !reading.commands.is_empty());
            let whole = theirs.is_some();
            let mut commands = commands;
            commands.extend(theirs.map(|reading| reading.commands).unwrap_or_default());
            return Some(Reading {
                commands,
                whole,
                rest: Vec::new(),
            });
        }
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
/// wolves, rats and bears") and to the one before when it comes last ("make the dogs purple and the spiders
/// too"); else a part without a command word gets the verb the part before starts with ("give the dogs
/// wings and the spiders horns"). The trees are a subject of their own ("make the dogs blue and the trees
/// red"). The creatures named after an exception stay with it ("... except the spiders and the bears"); a
/// part that says who stays ("keep the spiders", "my pets stay", also after "but") is one of its own and
/// gets no verb, and after a part that takes all creatures away it is its exception ("kill all creatures,
/// spare the bears" reads "kill all creatures except spare the bears"). The list after an "only" or an
/// exception goes on over "and": with a staying word ("only the spiders and the bears should stay"), and
/// with any words when the list is all the part before says ("except for the spiders and the bears
/// remove everything"); the kinds named right before those that stay, stay with them ("remove the dogs,
/// the spiders and the bears stay"). A remark stays apart from a wish with creatures of its own ("I'm
/// bored, more dogs").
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
    // Where the parts are cut: also at a "but" before a verb ("kill the spiders but spare the bears").
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    let bare = |token: &str| {
        token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for (i, token) in tokens.iter().enumerate() {
        let at = token.as_ptr() as usize - line.as_ptr() as usize;
        let word = bare(token);
        let next = tokens.get(i + 1).map(|t| bare(t)).unwrap_or_default();
        let but = word == "but"
            && (KEEP.contains(&next.as_str()) || CARRY.contains(&next.as_str()) || next == "leave");
        if number_and(&tokens, i) {
            continue;
        }
        if ["and", "then", "plus"].contains(&word.as_str()) || but {
            cuts.push((start, at));
            start = at + token.len();
        } else if token.ends_with([',', ';']) {
            cuts.push((start, at + token.len()));
            start = at + token.len();
        }
    }
    cuts.push((start, line.len()));
    cuts.retain(|(from, to)| line[*from..*to].chars().any(char::is_alphanumeric));
    // A part: whether it names creatures of its own (not only "them") or the trees, has a command word, and
    // has nothing but those; the verb it starts with; whether it ends with nothing but the creatures that
    // stay ("... except the spiders", "keep the spiders"), and whether staying is all it says, with no
    // command word ("spare the bears", "my pets stay").
    // `named`: it names kinds; `all`: it takes all creatures away and names none ("kill all creatures").
    // `lists`: it ends with the creatures an "only" or an exception names ("only the spiders", "remove
    // everything except the spiders"), `open`: and says nothing else, no verb and no staying word ("except
    // for the spiders", "everything but the spiders"); `heads`: it starts with a kind ("the bears remove
    // everything"); `kinds`: it is nothing but kinds ("the spiders").
    struct Part {
        subject: bool,
        verbal: bool,
        bare: bool,
        verb: Option<String>,
        keeps: bool,
        stays: bool,
        named: bool,
        all: bool,
        lists: bool,
        open: bool,
        heads: bool,
        kinds: bool,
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
        let verbal = w.iter().any(|x| verb(x));
        let kept = keep_at(&w);
        let only = w
            .iter()
            .position(|x| ["only", "solely", "exclusively"].contains(&x.as_str()))
            .or_else(|| excepts(&w));
        let named = names.iter().any(|n| *n);
        let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
        // Staying is said of creatures, or is all the part says ("leave me alone"; not "keep it night").
        let idle = w.iter().all(|x| {
            let x = x.as_str();
            KEEP.contains(&x) || x == "leave" || (FILL.contains(&x) && !verb(x))
        });
        let stays = kept.is_some() && !verbal && (named || has(&CREATURE) || has(&PET) || idle);
        // Nothing but the creatures that stay after the word at `k`.
        let ends = |k: usize| {
            (k + 1..w.len()).all(|i| {
                let x = w[i].as_str();
                names[i] || noun(x) || FILL.contains(&x) || KEEP.contains(&x)
            })
        };
        let article = |i: usize| ARTICLES.contains(&w[i].as_str());
        Part {
            lists: only.is_some_and(ends),
            open: only.is_some_and(ends) && !verbal && kept.is_none(),
            heads: (0..w.len())
                .find(|i| !article(*i))
                .is_some_and(|i| names[i]),
            kinds: named && (0..w.len()).all(|i| names[i] || article(i)),
            named,
            all: !named
                && (has(&REMOVE) || has(&KILL))
                && (has(&CREATURE) || has(&["everything", "everyone", "everybody"])),
            subject: named || w.iter().any(|x| noun(x) || TREES.contains(&x.as_str())),
            verbal,
            bare: (0..w.len()).all(|i| {
                let x = w[i].as_str();
                names[i] || noun(x) || verb(x) || FILL.contains(&x) || TREES.contains(&x)
            }),
            verb: lead,
            keeps: kept.or(only).is_some_and(ends),
            stays,
        }
    };
    let mut parts: Vec<(usize, usize)> = Vec::new();
    // The cut before this one, and where the part it was joined to ended before.
    let mut prev: Option<(usize, usize)> = None;
    let mut undo: Option<usize> = None;
    for (from, to) in cuts {
        let this = part(&line[from..to]);
        let and = |end: usize| words(&line[end..from]).iter().any(|x| x == "and");
        // The kinds named right before those that stay, stay with them: "remove the dogs, the spiders and
        // the bears stay" takes the dogs alone (after an "only" they are its list anyway, below).
        if this.stays
            && this.heads
            && let Some((start, end)) = prev
            && and(end)
            && part(&line[start..end]).kinds
            && let Some(last) = parts.last_mut()
            && !part(&line[last.0..last.1]).lists
        {
            match undo.filter(|_| last.1 == end && last.0 < start) {
                Some(before) => {
                    last.1 = before;
                    parts.push((start, to));
                }
                None => last.1 = to,
            }
            prev = Some((from, to));
            undo = None;
            continue;
        }
        // A part that says who stays is one of its own; the creatures named after one belong to it, and so
        // does a part that only names creatures ("make the dogs purple and the spiders too"). The list
        // after an "only" or an exception goes on with the kinds a part names: with a staying word
        // ("only the spiders and the bears should stay"), and after "and" when the list is all the part
        // before says ("except for the spiders and the bears remove everything").
        let joined = parts.last().is_some_and(|last| {
            let before = part(&line[last.0..last.1]);
            let listed = this.named
                && ((this.stays && before.lists) || (and(last.1) && this.heads && before.open));
            // A remark stays apart from a wish with creatures of its own ("I'm bored, more dogs").
            let remark = this.subject && this.verbal && states(&line[last.0..last.1]);
            listed
                || (!this.stays
                    && !remark
                    && (!this.subject
                        || !before.subject
                        || (!this.verbal && (before.bare || before.keeps || this.bare))))
        });
        match parts.last_mut().filter(|_| joined) {
            Some(last) => {
                undo = Some(last.1);
                last.1 = to;
            }
            None => {
                undo = None;
                parts.push((from, to));
            }
        }
        prev = Some((from, to));
    }
    if parts.len() < 2 {
        return vec![line.to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    let mut verb: Option<String> = None;
    // The part before takes all creatures away.
    let mut all = false;
    for (from, to) in parts {
        let text = line[from..to].trim().trim_end_matches([',', ';']);
        let this = part(text);
        // "kill all creatures, spare the bears": the kinds that stay are excepted from all.
        if this.stays
            && this.named
            && all
            && let Some(last) = out.last_mut()
        {
            *last = format!("{last} except {text}");
            continue;
        }
        out.push(match (&verb, this.verbal || this.stays) {
            (Some(verb), false) => format!("{verb} {text}"),
            _ => text.to_string(),
        });
        all = this.all;
        if this.verbal {
            verb = this.verb.or(verb);
        }
    }
    out
}

/// Whether a part of a line only says that creatures stay ("keep the spiders and the bears", "my pets
/// stay", "the dogs are fine"): nothing is to do for it.
fn spares(text: &str, kinds: &[Kind]) -> bool {
    let w = words(text);
    let mut names = vec![false; w.len()];
    for (at, len, _) in mentions(&w, kinds) {
        names[at..at + len].fill(true);
    }
    keep_at(&w).is_some()
        && (0..w.len()).all(|i| {
            let x = w[i].as_str();
            names[i]
                || x == "leave"
                || KEEP.contains(&x)
                || PET.contains(&x)
                || CREATURE.contains(&x)
                || (FILL.contains(&x) && !TRIGGERS.contains(&x) && !VERBS.contains(&x))
        })
}

/// One word each for a side (`side_terms`): what makes a group the player's friends, neutral or enemies
/// ("harmless" is neutral: the old rules' bite 0 is left to "no bite").
const SIDE_WORDS: [(&str, Side); 21] = [
    ("befriend", Side::Friend),
    ("friend", Side::Friend),
    ("friends", Side::Friend),
    ("friendly", Side::Friend),
    ("ally", Side::Friend),
    ("allies", Side::Friend),
    ("allied", Side::Friend),
    ("neutral", Side::Neutral),
    ("neutrals", Side::Neutral),
    ("peaceful", Side::Neutral),
    ("calm", Side::Neutral),
    ("tame", Side::Neutral),
    ("passive", Side::Neutral),
    ("harmless", Side::Neutral),
    ("hostile", Side::Enemy),
    ("enemy", Side::Enemy),
    ("enemies", Side::Enemy),
    ("foe", Side::Enemy),
    ("foes", Side::Enemy),
    ("wild", Side::Enemy),
    ("aggressive", Side::Enemy),
];

/// Phrases for a side; `true`: what a group does itself, a wish only with a command word ("make them
/// attack me") or with everyone as its subject ("everybody hates me"): "the dogs attack me" is a remark.
const SIDE_PHRASES: [(&[&str], Side, bool); 23] = [
    (&["on", "my", "side"], Side::Friend, false),
    (&["on", "our", "side"], Side::Friend, false),
    (&["help", "me"], Side::Friend, false),
    (&["helps", "me"], Side::Friend, false),
    (&["protect", "me"], Side::Friend, false),
    (&["protects", "me"], Side::Friend, false),
    (&["fight", "for", "me"], Side::Friend, false),
    (&["fights", "for", "me"], Side::Friend, false),
    (&["leave", "me", "alone"], Side::Neutral, false),
    (&["leaves", "me", "alone"], Side::Neutral, false),
    (&["ignore", "me"], Side::Neutral, false),
    (&["ignores", "me"], Side::Neutral, false),
    (&["stay", "away", "from", "me"], Side::Neutral, false),
    (&["stays", "away", "from", "me"], Side::Neutral, false),
    (&["peace"], Side::Neutral, false),
    (&["attack", "me"], Side::Enemy, true),
    (&["attacks", "me"], Side::Enemy, true),
    (&["hunt", "me"], Side::Enemy, true),
    (&["hunts", "me"], Side::Enemy, true),
    (&["hate", "me"], Side::Enemy, true),
    (&["hates", "me"], Side::Enemy, true),
    (&["against", "me"], Side::Enemy, false),
    (&["war"], Side::Enemy, false),
];

/// Words for everyone at once: every kind of creature, the strangers and the other players.
const EVERYONE: [&str; 10] = [
    "everyone",
    "everybody",
    "everything",
    "anyone",
    "anybody",
    "nobody",
    "noone",
    "world",
    "all",
    "together",
];

/// The side words and phrases of a line: (first word, number of words, side, whether it is something a group
/// does itself). A word of a phrase is never read again as a word of its own.
fn side_terms(w: &[String]) -> Vec<(usize, usize, Side, bool)> {
    let mut out = Vec::new();
    let mut i = 0;
    'words: while i < w.len() {
        for (phrase, side, act) in SIDE_PHRASES {
            if w.len() - i >= phrase.len() && (0..phrase.len()).all(|j| w[i + j] == phrase[j]) {
                out.push((i, phrase.len(), side, act));
                i += phrase.len();
                continue 'words;
            }
        }
        // "Friendly fire" is a switch, not a side.
        let fire = w.get(i + 1).is_some_and(|x| x == "fire");
        if let Some((_, side)) = SIDE_WORDS.iter().find(|s| s.0 == w[i]).filter(|_| !fire) {
            out.push((i, 1, *side, false));
        }
        i += 1;
    }
    out
}

/// The side a line gives the creatures it asks for, from its first side word or phrase not read yet ("spawn
/// five friendly bears", "spawn four bears on my side", "bring three bears to fight for me"); its words are
/// marked read.
fn take_side(w: &[String], used: &mut [bool]) -> Option<Side> {
    let (at, len, side, _) = side_terms(w)
        .into_iter()
        .find(|t| (t.0..t.0 + t.1).all(|i| !used[i]))?;
    used[at..at + len].fill(true);
    Some(side)
}

/// Whether a line asks for one creature of a side: "give me a friendly dragon", "I want an allied bear"
/// (an article, the side, the kind, and a verb for getting it).
fn one_with_side(w: &[String], kinds: &[Kind]) -> bool {
    let named = mentions(w, kinds);
    let get = w
        .iter()
        .any(|x| ["give", "get", "bring", "want", "need", "send"].contains(&x.as_str()));
    get && side_terms(w).iter().any(|t| {
        t.0 > 0
            && ["a", "an"].contains(&w[t.0 - 1].as_str())
            && named.iter().any(|n| n.0 == t.0 + t.1)
    })
}

/// The share a fraction said right before a side gives it, and the words it takes: "half", "a third", "two
/// thirds", "a quarter", "30 percent", "most", "a few".
fn fraction_at(w: &[String], from: usize, to: usize) -> Option<(f32, Vec<usize>)> {
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    for i in (from..to).rev() {
        let n = |j: usize| (j > from).then(|| one_number(&w[j - 1])).flatten();
        let share = match w[i].as_str() {
            "half" => Some((0.5, vec![i])),
            "third" | "thirds" => {
                Some(n(i).map_or((1.0 / 3.0, vec![i]), |n| (n / 3.0, vec![i - 1, i])))
            }
            "quarter" | "quarters" => {
                Some(n(i).map_or((0.25, vec![i]), |n| (n / 4.0, vec![i - 1, i])))
            }
            "most" | "mostly" => Some((0.75, vec![i])),
            "few" => Some((0.25, vec![i])),
            "percent" | "per" => n(i).map(|n| {
                let cent = if is(i + 1, &["cent"]) {
                    vec![i - 1, i, i + 1]
                } else {
                    vec![i - 1, i]
                };
                (n / 100.0, cent)
            }),
            // "Every one of", "each one of" are all of them, no share.
            "one" if i > 0 && is(i - 1, &["every", "each", "no"]) => None,
            x => one_number(x)
                .filter(|n| *n > 0.0 && *n <= 100.0 && is(i + 1, &["of"]))
                .map(|n| (n / 100.0, vec![i])),
        };
        if let Some((v, at)) = share {
            return Some((v.clamp(0.0, 1.0), at));
        }
    }
    None
}

/// A group put on one side for a share of it, the rest as it was (or enemies; neutral when the share is of
/// the enemies themselves).
fn part_of(now: Sides, side: Side, share: f32) -> Sides {
    let rest = Sides::new(
        if side == Side::Enemy { 0.0 } else { now.enemy },
        if side == Side::Neutral {
            0.0
        } else {
            now.neutral
        },
        if side == Side::Friend {
            0.0
        } else {
            now.friend
        },
    )
    .unwrap_or(if side == Side::Enemy {
        Sides::pure(Side::Neutral)
    } else {
        Sides::ENEMY
    });
    let mut w = [rest.enemy, rest.neutral, rest.friend].map(|v| v * (1.0 - share));
    w[side as usize] += share;
    Sides::new(w[0], w[1], w[2]).unwrap_or(Sides::pure(side))
}

/// The sides a group is put on: one side alone; weights when several are said with their shares ("half
/// friendly half hostile"); a share of one side, the rest as the group is now (`part_of`).
fn sides_for(said: &[(Side, Option<f32>)], now: Sides) -> Sides {
    match said {
        [(side, None)] => Sides::pure(*side),
        [(side, Some(share))] => part_of(now, *side, *share),
        _ => {
            let given: f32 = said.iter().filter_map(|s| s.1).sum();
            let open = said.iter().filter(|s| s.1.is_none()).count() as f32;
            let each = if open > 0.0 && given < 1.0 {
                (1.0 - given) / open
            } else {
                1.0
            };
            let mut w = [0.0f32; 3];
            for (side, share) in said {
                w[*side as usize] += share.unwrap_or(each);
            }
            Sides::new(w[0], w[1], w[2]).unwrap_or(Sides::pure(said[0].0))
        }
    }
}

/// A switch of the sides said in a line: friendly fire ("friendly fire on", "no friendly fire", "let me
/// shoot my friends") or whether neutrals fight back ("neutrals never fight back", "neutrals fight back
/// again", "provoke off"); the key in `sides`, its value, and the words read.
fn side_switch(w: &[String]) -> Option<(&'static str, bool, Vec<usize>)> {
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let find = |list: &[&str]| {
        (0..w.len())
            .filter(|i| is(*i, list))
            .collect::<Vec<usize>>()
    };
    let off = find(&[
        "off",
        "no",
        "disable",
        "stop",
        "without",
        "not",
        "never",
        "cannot",
        "dont",
        "deactivate",
    ]);
    let on = find(&["on", "enable", "activate", "again", "allow"]);
    let fire = (0..w.len()).find(|i| is(*i, &["friendly"]) && is(i + 1, &["fire"]));
    let shoot = (0..w.len()).find(|i| {
        is(*i, &["shoot", "hit", "hurt"])
            && (is(i + 1, &["friends", "allies"])
                || (is(i + 1, &["my", "the"]) && is(i + 2, &["friends", "allies"])))
    });
    let neutral = find(&["neutral", "neutrals"]);
    let back = (0..w.len())
        .find(|i| is(*i, &["fight", "fights", "strike", "shoot"]) && is(i + 1, &["back"]));
    let provoke = find(&["provoke", "provoking", "provoked", "provocation"]);
    let (key, mut read) = if let Some(i) = fire {
        ("friendly_fire", vec![i, i + 1])
    } else if let Some(i) = shoot {
        let end = (i + 3).min(w.len());
        (
            "friendly_fire",
            (i..end).filter(|j| !is(*j, &["the"])).collect(),
        )
    } else if !provoke.is_empty() || (!neutral.is_empty() && back.is_some()) {
        let mut read = provoke;
        read.extend(neutral);
        read.extend(back.map(|b| [b, b + 1]).into_iter().flatten());
        ("provoke", read)
    } else {
        return None;
    };
    let value = off.is_empty();
    read.extend(off);
    read.extend(on);
    Some((key, value, read))
}

/// The groups a line names for the sides: kinds of creatures (that live, and those that do not, by name),
/// all creatures, the strangers, the other players, everyone; and the words that name them.
#[derive(Default)]
struct SideGroups {
    kinds: Vec<usize>,
    absent: Vec<String>,
    creatures: bool,
    strangers: bool,
    players: bool,
    everyone: bool,
    /// "Nobody", "no one": the side said is turned around ("nobody attacks me" is peace).
    nobody: bool,
    pets: bool,
    read: Vec<usize>,
}

/// Who a line puts on a side (`side_terms` give the words that are sides, never groups).
fn side_groups(w: &[String], kinds: &[Kind], terms: &[usize]) -> SideGroups {
    let mut g = SideGroups::default();
    let free = |i: usize| !terms.contains(&i);
    let all_dogs = dogs_mean_all(w, kinds);
    for (at, len, named) in mentions(w, kinds) {
        if !free(at) {
            continue;
        }
        g.read.extend(at..at + len);
        match named {
            Named::Kind(k) if !g.kinds.contains(&k) => g.kinds.push(k),
            Named::New(Species::Dog, _) if all_dogs => g.creatures = true,
            Named::New(_, name) if !g.absent.contains(&name) => g.absent.push(name),
            _ => {}
        }
    }
    for (i, x) in w.iter().enumerate() {
        let x = x.as_str();
        if !free(i) || g.read.contains(&i) {
            continue;
        }
        let mut hit = true;
        if RIVAL.contains(&x) || (x == "player" && i > 0 && w[i - 1] == "other") {
            g.players = true;
        } else if STRANGER.contains(&x) {
            g.strangers = true;
        } else if CREATURE.contains(&x) {
            g.creatures = true;
        } else if PET.contains(&x) {
            g.pets = true;
        } else if x == "nobody"
            || x == "noone"
            || (x == "no" && w.get(i + 1).is_some_and(|n| n == "one"))
        {
            g.everyone = true;
            g.nobody = true;
            if x == "no" {
                g.read.push(i + 1);
            }
        } else if x == "every"
            && w.get(i + 1).is_some_and(|n| n == "one")
            && w.get(i + 2).is_some_and(|n| n == "of")
        {
            // "Every one of the wolves" is the wolves (the group named after it), "every one of them" all
            // creatures: no share, nobody else.
            g.read.extend([i + 1, i + 2]);
        } else if (EVERYONE.contains(&x) && x != "all" && x != "together" && x != "world")
            || (x == "every" && w.get(i + 1).is_some_and(|n| n == "one"))
        {
            // "Every one" is how speech recognition often writes "everyone".
            g.everyone = true;
            if x == "every" {
                g.read.push(i + 1);
            }
        } else {
            hit = false;
        }
        if hit {
            g.read.push(i);
        }
    }
    let named =
        !g.kinds.is_empty() || !g.absent.is_empty() || g.creatures || g.strangers || g.players;
    // "All are my friends", "world peace": everyone, when no group is named.
    if !named && !g.pets {
        for (i, x) in w.iter().enumerate() {
            if free(i) && ["all", "world"].contains(&x.as_str()) {
                g.everyone = true;
                g.read.push(i);
            }
        }
    }
    g
}

/// Whether a line is nothing but a call for the friends: "friends, to me", "call my friends", "help me",
/// "come to me", "come here", "friends, come here", "everyone to me", "get my friends over here", "everybody
/// help me", "rally" (everyone called is a friend: it calls them, it puts nobody on a side).
pub(crate) fn rallies(line: &str) -> bool {
    const SKIP: [&str; 15] = [
        "please", "now", "hey", "ok", "okay", "watch", "my", "the", "all", "quickly", "quick",
        "guys", "fast", "here", "over",
    ];
    /// Words for the friends called: everyone called is a friend ("everyone to me", "everybody help me").
    const FRIENDS: [&str; 5] = ["allies", "everyone", "everybody", "team", "squad"];
    const CALLS: [&[&str]; 23] = [
        &["come"],
        &["friends", "come"],
        &["come", "friends"],
        &["friends", "come", "to", "me"],
        &["get", "friends"],
        &["bring", "friends"],
        &["call", "friends", "to", "me"],
        &["gather"],
        &["friends", "gather"],
        &["gather", "friends"],
        &["friends", "help", "me"],
        &["help", "me", "friends"],
        &["friends", "to", "me"],
        &["to", "me", "friends"],
        &["call", "friends"],
        &["call", "for", "help"],
        &["help", "me"],
        &["i", "need", "help"],
        &["come", "to", "me"],
        &["rally"],
        &["rally", "friends"],
        &["help"],
        &["to", "me"],
    ];
    let w: Vec<String> = words(line)
        .into_iter()
        .filter(|x| !SKIP.contains(&x.as_str()))
        .map(|x| {
            if FRIENDS.contains(&x.as_str()) {
                "friends".to_string()
            } else {
                x
            }
        })
        .collect();
    /// A call for help in other words ("protect me", "come and help me", "help me out", "i need backup",
    /// "friends follow me"): only words of `CALL_WORDS` and `CALL_LITTLE`, one of the first among them.
    const CALL_WORDS: [&str; 10] = [
        "come", "help", "protect", "defend", "follow", "rally", "gather", "backup", "assist",
        "guard",
    ];
    const CALL_LITTLE: [&str; 8] = ["me", "us", "to", "and", "i", "need", "out", "friends"];
    let called = w.iter().any(|x| CALL_WORDS.contains(&x.as_str()))
        && w.iter()
            .all(|x| CALL_WORDS.contains(&x.as_str()) || CALL_LITTLE.contains(&x.as_str()));
    // "Get over here" ("over" and "here" are skipped).
    let get_here = w == ["get"] && words(line).iter().any(|x| x == "here");
    called
        || get_here
        || CALLS
            .iter()
            .any(|c| c.len() == w.len() && c.iter().zip(&w).all(|(a, b)| a == b))
}

/// Whether a line asks who is on which side: "who is on my side?", "who are my friends?", "who are my
/// enemies?", "who is neutral?" (`watch` answers it from the sides of all groups, without the AI).
pub(crate) fn asks_sides(line: &str) -> bool {
    let w = words(line);
    let first = w.iter().position(|x| !OPENERS.contains(&x.as_str()));
    first.is_some_and(|i| {
        w[i] == "who" || (w[i] == "which" && w.get(i + 1).is_some_and(|x| x == "side"))
    }) && !side_terms(&w).is_empty()
}

/// What the line asks of the sides: a kind of creature, all creatures, the strangers, the other players or
/// everyone as friends, neutral or enemies, or a share of them ("make the spiders friendly", "the bears are
/// on my side", "half of the players are neutral", "everyone is my friend", "world peace", "war"), and the
/// switches (`side_switch`). It ends in one `Command::Patch` (of a kind's "side", of `sides`, and the tame
/// share back to 0 when all creatures are meant: "hostile" is hostile whatever was set before). None when
/// the line says nothing of the sides, puts creatures in front of the player (a spawn reads its own side),
/// or is a remark ("the dogs attack me"). A kind that is not there is said so; a negation the rules do not
/// read makes them do nothing.
fn side_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    side_wish_besides(line, tuning, None)
}

/// A kill or removal of the creatures of one side: "kill the enemies", "kill my enemies", "kill all hostile
/// creatures", "remove my enemies", "kill the neutral ones" (`Action::ClearSide`: only that side dies, the
/// player's friends stay). A side said of a kind, of the strangers or the other players, or several sides,
/// is not read: nothing is done ("kill the hostile spiders"), the agent reads it better. None when the line
/// kills nobody or names no side in one word.
fn side_kill(line: &str, tuning: &Tuning) -> Option<Reading> {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let verb = has(&KILL) || has(&["remove", "delete", "eliminate", "rid"]);
    // A side in one word ("hostile", "enemies", "my friends"); "peace" and "war" are none here.
    let terms: Vec<(usize, Side)> = side_terms(&w)
        .into_iter()
        .filter(|t| t.1 == 1 && !t.3 && !["peace", "war"].contains(&w[t.0].as_str()))
        .map(|t| (t.0, t.2))
        .collect();
    if !verb || terms.is_empty() || excepts(&w).is_some() {
        return None;
    }
    let side = terms[0].1;
    let others = !mentions(&w, tuning.kinds()).is_empty() || has(&RIVAL) || has(&STRANGER);
    if others || terms.iter().any(|t| t.1 != side) {
        return Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: terms.iter().map(|t| w[t.0].clone()).collect(),
        });
    }
    const READ: [&str; 18] = [
        "kill",
        "remove",
        "delete",
        "eliminate",
        "rid",
        "get",
        "of",
        "all",
        "every",
        "everything",
        "everyone",
        "ones",
        "living",
        "alive",
        "now",
        "who",
        "that",
        "are",
    ];
    let rest: Vec<String> = w
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            let x = x.as_str();
            !terms.iter().any(|t| t.0 == *i)
                && !KILL.contains(&x)
                && !READ.contains(&x)
                && !CREATURE.contains(&x)
                && !FILL.contains(&x)
                && !GLUE.contains(&x)
        })
        .map(|(_, x)| x.clone())
        .collect();
    let turned = rest
        .iter()
        .any(|x| NEGATIONS.contains(&x.as_str()) || x == "no");
    Some(Reading {
        commands: if turned {
            Vec::new()
        } else {
            vec![Command::Act(Action::ClearSide(side))]
        },
        whole: rest.is_empty(),
        rest,
    })
}

/// `side_wish` for a piece of a line (`sides_apart`) after pieces that named the groups `besides`: "everyone
/// else" is everyone but them.
fn side_wish_besides(line: &str, tuning: &Tuning, besides: Option<&SideGroups>) -> Option<Reading> {
    let w = words(line);
    let has = |list: &[&str]| list.iter().any(|t| w.iter().any(|x| x == t));
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let done = |commands: Vec<Command>, read: &[usize], extra: &[&str]| {
        const LITTLE: [&str; 14] = [
            "are", "is", "be", "become", "side", "sides", "on", "from", "away", "alone", "of",
            "percent", "other", "our",
        ];
        let rest: Vec<String> = (0..w.len())
            .filter(|i| !read.contains(i))
            .map(|i| w[i].clone())
            .filter(|x| {
                let x = x.as_str();
                !FILL.contains(&x)
                    && !GLUE.contains(&x)
                    && !LITTLE.contains(&x)
                    && !extra.contains(&x)
            })
            .collect();
        // An unread "not" may turn the wish around, an unread "less" asks for a step toward another side
        // ("make the dogs less friendly"): nothing is done then.
        let turned = rest.iter().any(|x| {
            NEGATIONS.contains(&x.as_str())
                || ["no", "less", "fewer", "lower"].contains(&x.as_str())
        });
        Some(Reading {
            commands: if turned { Vec::new() } else { commands },
            whole: rest.is_empty(),
            rest,
        })
    };
    if let Some((key, on, read)) = side_switch(&w) {
        let doc = json!({ "sides": { key: on } });
        return done(vec![Command::Patch(doc)], &read, &["let", "shoot", "me"]);
    }
    let mut terms = side_terms(&w);
    if terms.is_empty() {
        return None;
    }
    // "Don't let the spiders attack me": what a group shall not do to the player makes it neutral.
    let mut denied: Vec<usize> = Vec::new();
    for t in &mut terms {
        let Some(let_at) = (0..t.0).rev().find(|i| w[*i] == "let") else {
            continue;
        };
        if t.2 == Side::Enemy && t.3 && let_at > 0 && is(let_at - 1, &["not", "never"]) {
            *t = (t.0, t.1, Side::Neutral, false);
            denied.extend([let_at - 1, let_at]);
            if let_at > 1 && is(let_at - 2, &["do"]) {
                denied.push(let_at - 2);
            }
        }
    }
    // "Every one", "no one" are everyone and nobody, no number.
    let one = |i: usize| w[i] == "one" && i > 0 && is(i - 1, &["every", "no"]);
    // Creatures put in front of the player read their own side ("spawn five friendly bears").
    let counted = (0..w.len()).any(|i| {
        one_number(&w[i]).is_some()
            && !one(i)
            && !is(i + 1, &["percent", "per", "of", "thirds", "quarters"])
    });
    // A spawn, a comparison, or one creature turned into another is no wish about sides alone; nor is one
    // creature of a side asked for ("give me a friendly dragon").
    let into = has(&["into", "replace", "swap", "transform", "convert", "becomes"]);
    if has(&SPAWN)
        || has(&PUT)
        || counted
        || has(&["than"])
        || into
        || one_with_side(&w, tuning.kinds())
    {
        return None;
    }
    let mut term_words: Vec<usize> = terms.iter().flat_map(|t| t.0..t.0 + t.1).collect();
    term_words.extend(&denied);
    // What the creatures' rules read (a colour, a size, a body part, a strength) is theirs: the side is
    // then a word they leave for the agent ("make the spiders friendly and purple").
    let theirs = (0..w.len()).any(|i| {
        let x = w[i].as_str();
        !term_words.contains(&i)
            && (COLORS.iter().any(|c| c.0 == x)
                || BIG.contains(&x)
                || SMALL.contains(&x)
                || SIZES.iter().any(|s| s.0.contains(&x))
                || limb(x).is_some_and(|l| l != Limb::Pack)
                || QUALITIES.iter().any(|q| q.0.contains(&x)))
    });
    if theirs {
        return None;
    }
    let g = side_groups(&w, tuning.kinds(), &term_words);
    // A kind brought in with its side is the creatures' rules' ("add friendly cats", "I want friendly
    // wolves", "give me friendly horses"); one spoken of as if it were there is not ("make the wolves
    // friendly").
    let spoken = mentions(&w, tuning.kinds()).iter().any(|n| {
        matches!(n.2, Named::New(..))
            && n.0 > 0
            && is(n.0 - 1, &["the", "my", "these", "those", "our", "all"])
    });
    if !g.absent.is_empty()
        && !spoken
        && (has(&ADD) || has(&["want", "need", "wanna", "give", "get"]))
    {
        return None;
    }
    let named =
        !g.kinds.is_empty() || !g.absent.is_empty() || g.creatures || g.strangers || g.players;
    // "Peace", "war", "make peace": everyone.
    let everyone = g.everyone
        || (!named
            && !g.pets
            && terms
                .iter()
                .all(|t| t.1 == 1 && ["peace", "war"].contains(&w[t.0].as_str())));
    // Pets of a kind asked for ("I want a friendly bear as my pet") are the creatures' rules'.
    if !named && !everyone && !g.pets || (g.pets && named) {
        return None;
    }
    // "Everyone else", "all the others": everyone but those the line names elsewhere, which the rules do not
    // know here; done for all it would undo the rest of the wish ("the wolves fight for me and everyone else
    // leaves me alone"): nothing is done, the words are named.
    let others: Vec<String> = w
        .iter()
        .filter(|x| ["else", "others", "rest"].contains(&x.as_str()))
        .cloned()
        .collect();
    // (A line that says several sides is read piece by piece below, each piece with this rule.)
    if everyone && !others.is_empty() && (besides.is_some() || terms.len() == 1) {
        let Some(b) = besides.filter(|b| !b.kinds.is_empty() || b.strangers || b.players) else {
            return Some(Reading {
                commands: Vec::new(),
                whole: false,
                rest: others,
            });
        };
        // Everyone but the groups named before: each other kind, the strangers, the other players.
        let [(side, _)] = said_sides(&terms, &w, g.nobody, &mut Vec::new())[..] else {
            return None;
        };
        let t = tuning;
        let mut doc = Map::new();
        let items: Vec<Value> = t
            .kinds()
            .iter()
            .enumerate()
            .filter(|(k, _)| !b.creatures && !b.kinds.contains(k))
            .map(|(_, kind)| json!({"name": kind.name, "side": Sides::pure(side).to_json()}))
            .collect();
        if !items.is_empty() {
            doc.insert("creatures".into(), Value::Array(items));
        }
        let mut sides = Map::new();
        if !b.strangers {
            sides.insert("strangers".into(), Sides::pure(side).to_json());
        }
        if !b.players {
            sides.insert("players".into(), Sides::pure(side).to_json());
        }
        if !sides.is_empty() {
            doc.insert("sides".into(), Value::Object(sides));
        }
        let mut read = g.read.clone();
        read.extend(&term_words);
        read.extend((0..w.len()).filter(|i| others.contains(&w[*i])));
        return done(vec![Command::Patch(Value::Object(doc))], &read, &EVERYONE);
    }
    // A wish: a command word, the player's own words ("my friends", "on my side", "leave me alone"), or what
    // a group is ("the rats are peaceful"); what a group does itself only with a command word or of everyone.
    let verbal = has(&TRIGGERS) || has(&VERBS) || polite(&w);
    if terms.iter().all(|t| t.3) && !verbal && !everyone {
        return None;
    }
    if g.pets && !named && !everyone {
        return done(
            vec![Command::Say("Your pets are always your friends.".into())],
            &[g.read.clone(), term_words].concat(),
            &[],
        );
    }
    // The sides said, each with the share said right before it.
    let mut read = g.read.clone();
    read.extend(&term_words);
    let said = said_sides(&terms, &w, g.nobody, &mut read);
    // Several sides without shares: each group with the side that follows it ("make the dogs my friends and
    // the spiders my enemies"), else nothing clear ("friendly, not hostile"): the agent's.
    if said.len() > 1 && said.iter().all(|s| s.1.is_none()) {
        if let Some(reading) = sides_apart(&w, &terms, tuning) {
            return Some(reading);
        }
        return Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: terms.iter().map(|t| w[t.0..t.0 + t.1].join(" ")).collect(),
        });
    }
    let t = tuning;
    let kinds = t.kinds();
    let mut doc = Map::new();
    let mut sides = Map::new();
    let mut commands = Vec::new();
    let all_kinds =
        g.creatures || everyone || (g.kinds.len() == kinds.len() && g.absent.is_empty());
    if everyone {
        let main = t.main_kind().sides;
        sides.insert("creatures".into(), sides_for(&said, main).to_json());
        sides.insert(
            "strangers".into(),
            sides_for(&said, t.strangers()).to_json(),
        );
        sides.insert("players".into(), sides_for(&said, t.players()).to_json());
    } else {
        if g.creatures {
            sides.insert(
                "creatures".into(),
                sides_for(&said, t.main_kind().sides).to_json(),
            );
        } else if !g.kinds.is_empty() {
            let items: Vec<Value> = g
                .kinds
                .iter()
                .map(|k| json!({"name": kinds[*k].name, "side": sides_for(&said, kinds[*k].sides).to_json()}))
                .collect();
            doc.insert("creatures".into(), Value::Array(items));
        }
        if g.strangers {
            sides.insert(
                "strangers".into(),
                sides_for(&said, t.strangers()).to_json(),
            );
        }
        if g.players {
            sides.insert("players".into(), sides_for(&said, t.players()).to_json());
        }
    }
    // Whatever made the creatures what they are, all of them are on the side said now.
    if all_kinds && t.get(Knob::Tame) > 0.0 {
        doc.insert("settings".into(), json!({"tame_share": 0}));
    }
    if !sides.is_empty() {
        doc.insert("sides".into(), Value::Object(sides));
    }
    if !doc.is_empty() {
        commands.push(Command::Patch(Value::Object(doc)));
    }
    let missing = !g.absent.is_empty();
    commands.extend(g.absent.iter().map(|name| Command::Say(none_of(name))));
    let mut reading = done(commands, &read, &EVERYONE)?;
    reading.whole &= !missing;
    Some(reading)
}

/// The sides a line says, each once, with the share said right before it ("half friendly half hostile"; the
/// words of the shares go into `read`); after "nobody" they are turned around ("nobody attacks me" is
/// peace).
fn said_sides(
    terms: &[(usize, usize, Side, bool)],
    w: &[String],
    nobody: bool,
    read: &mut Vec<usize>,
) -> Vec<(Side, Option<f32>)> {
    let mut said: Vec<(Side, Option<f32>)> = Vec::new();
    let mut from = 0;
    for (at, len, side, _) in terms {
        let share = fraction_at(w, from, *at).map(|(v, at)| {
            read.extend(at);
            v
        });
        from = at + len;
        let side = if nobody {
            match side {
                Side::Enemy => Side::Neutral,
                _ => Side::Enemy,
            }
        } else {
            *side
        };
        match said.iter_mut().find(|s| s.0 == side) {
            Some(s) => s.1 = s.1.or(share),
            None => said.push((side, share)),
        }
    }
    said
}

/// Groups put on different sides in one part, read piece by piece: each piece ends with its side word or
/// phrase, the words after the last side go with the last piece, and a piece without a command word takes
/// the verb the line starts with ("make the dogs my friends and the spiders my enemies" reads "make the dogs
/// my friends" and "make the spiders my enemies"). None when a piece puts nobody on a side.
fn sides_apart(
    w: &[String],
    terms: &[(usize, usize, Side, bool)],
    tuning: &Tuning,
) -> Option<Reading> {
    let verb = w[..terms.first()?.0]
        .iter()
        .find(|x| ["make", "set", "turn", "change", "let"].contains(&x.as_str()));
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    // The groups the pieces before named ("everyone else" is everyone but them).
    let mut seen = SideGroups::default();
    let mut start = 0;
    for (k, t) in terms.iter().enumerate() {
        let end = if k + 1 == terms.len() {
            w.len()
        } else {
            t.0 + t.1
        };
        let mut piece: Vec<&str> = w[start..end].iter().map(String::as_str).collect();
        start = end;
        while piece
            .first()
            .is_some_and(|x| ["and", "then", "plus", "but", "while", "whereas"].contains(x))
        {
            piece.remove(0);
        }
        let verbal = piece
            .iter()
            .any(|x| TRIGGERS.contains(x) || VERBS.contains(x));
        if let (Some(verb), false) = (verb, verbal) {
            piece.insert(0, verb);
        }
        let text = piece.join(" ");
        let mut reading = side_wish_besides(&text, tuning, Some(&seen))?;
        if reading.commands.is_empty() {
            return None;
        }
        let pw = words(&text);
        let pt: Vec<usize> = side_terms(&pw)
            .iter()
            .flat_map(|t| t.0..t.0 + t.1)
            .collect();
        let pg = side_groups(&pw, tuning.kinds(), &pt);
        seen.kinds.extend(pg.kinds);
        seen.creatures |= pg.creatures;
        seen.strangers |= pg.strangers;
        seen.players |= pg.players;
        all.whole &= reading.whole;
        all.commands.append(&mut reading.commands);
        all.rest.append(&mut reading.rest);
    }
    Some(all)
}

/// The line without a "no" it starts with as an answer ("no, give me a pet dragon"): that is no wish for
/// none.
fn after_no(line: &str) -> &str {
    let text = line.trim_start();
    let Some((first, rest)) = text.split_once(char::is_whitespace) else {
        return line;
    };
    let answer = ["no,", "no.", "no!", "no;", "nope,", "nope", "nah,", "nah"]
        .contains(&first.to_lowercase().as_str());
    if answer && rest.chars().any(char::is_alphanumeric) {
        rest.trim_start()
    } else {
        line
    }
}

/// Words for the groups of the city's materials (`look::Group`) in a wish about the city's look.
const LOOK_NOUNS: [(Group, &[&str]); 11] = [
    (
        Group::Walls,
        &[
            "building",
            "buildings",
            "house",
            "houses",
            "wall",
            "walls",
            "facade",
            "facades",
            "tower",
            "towers",
            "skyscraper",
            "skyscrapers",
            "exterior",
        ],
    ),
    (
        Group::Floors,
        &["floor", "floors", "roof", "roofs", "rooftop", "rooftops"],
    ),
    (
        Group::Streets,
        &["street", "streets", "road", "roads", "asphalt", "lanes"],
    ),
    (
        Group::Paving,
        &[
            "paving",
            "pavement",
            "pavements",
            "sidewalk",
            "sidewalks",
            "plaza",
            "plazas",
        ],
    ),
    (
        Group::Grass,
        &["grass", "lawn", "lawns", "meadow", "meadows"],
    ),
    (
        Group::Stairs,
        &[
            "stair",
            "stairs",
            "staircase",
            "staircases",
            "steps",
            "stairway",
            "stairways",
        ],
    ),
    (
        Group::Water,
        &[
            "water",
            "pool",
            "pools",
            "fountain",
            "fountains",
            "lake",
            "lakes",
        ],
    ),
    (
        Group::Stone,
        &[
            "stone", "stones", "rock", "rocks", "terrace", "terraces", "bench", "benches",
        ],
    ),
    (
        Group::Interior,
        &["interior", "interiors", "room", "rooms", "indoors"],
    ),
    (
        Group::Metal,
        &[
            "metal", "railing", "railings", "rail", "rails", "fence", "fences",
        ],
    ),
    (Group::Trunks, &["trunk", "trunks", "bark"]),
];
/// The city as a whole: the buildings when it gets a colour, the whole look with a palette or "normal".
const CITY_WORDS: [&str; 4] = ["city", "town", "cities", "towns"];
/// Words of the sky, its lights and the times of day that make a line one about the city's look ("make the
/// sky green", "brighter nights", "make the dusk purple").
const SKY_WORDS: [&str; 19] = [
    "sky",
    "skies",
    "fog",
    "mist",
    "haze",
    "sun",
    "moon",
    "cloud",
    "clouds",
    "nights",
    "days",
    "night",
    "nighttime",
    "day",
    "daytime",
    "dusk",
    "dawn",
    "sunset",
    "sunrise",
];
/// What a palette may be said of ("lava world", "make it a desert").
const LOOK_PLACE: [&str; 9] = [
    "city",
    "town",
    "world",
    "place",
    "everything",
    "look",
    "palette",
    "theme",
    "planet",
];
/// Words that say the look is meant, for "normal" ("back to the normal colours", "normal city look").
const LOOKS: [&str; 12] = [
    "colour", "colours", "color", "colors", "coloured", "colored", "look", "looks", "texture",
    "textures", "palette", "paint",
];
/// Words a wish about the city's look may start with besides the little words.
const LOOK_VERBS: [&str; 22] = [
    "make", "paint", "repaint", "colour", "color", "recolour", "recolor", "dye", "set", "turn",
    "change", "give", "want", "let", "have", "get", "use", "apply", "put", "bring", "switch", "go",
];
/// Words for glowing, shining, brightness and the design in a wish about the city's look.
const GLOW: [&str; 7] = [
    "glow",
    "glows",
    "glowing",
    "glowy",
    "luminous",
    "luminescent",
    "radiant",
];
const SHINY: [&str; 9] = [
    "shiny",
    "shine",
    "shining",
    "polished",
    "glossy",
    "gleaming",
    "reflective",
    "mirror",
    "sparkling",
];
const MATTE: [&str; 3] = ["matte", "dull", "unpolished"];
const BRIGHTER: [&str; 6] = ["brighter", "lighter", "bright", "brightest", "lit", "light"];
const DARKER: [&str; 7] = [
    "darker", "dimmer", "dark", "darkest", "dim", "gloomy", "gloomier",
];
const NATURAL: [&str; 7] = [
    "normal", "natural", "original", "usual", "default", "designed", "standard",
];
const RANDOM: [&str; 7] = [
    "random",
    "randomly",
    "different",
    "colourful",
    "colorful",
    "multicoloured",
    "multicolored",
];

/// What a line wishes in a row (with the words each took), from the token at the first index to the one at
/// the second.
type LookRun = (usize, usize, Vec<(LookAttr, Vec<usize>)>);

/// A thing of the city's look a line names.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Group(Group),
    /// "the city", "the town": the buildings, or the whole look with a palette or "normal".
    City,
    /// The sky by day, at night or at dusk.
    Sky(SkyColor),
    /// The fog's colour (only with a colour word in the line: else "fog" is the fog distance).
    Fog,
    Sun,
    Moon,
    Clouds,
    Nights,
    Days,
}

/// What a line wants of the city's look.
#[derive(Clone, Debug, PartialEq)]
enum LookAttr {
    /// Colours by name, in order ("red", "dark blue").
    Colors(Vec<String>),
    Random,
    Texture(Tex),
    /// The glow at a strength; `GlowBy`: the glow now times a factor.
    Glow(f32),
    GlowBy(f32),
    Shine(f32),
    /// Brightness: times the value now (`Mul`, a factor for the nights, the days' is softer) or to a factor
    /// of the design (`Set`).
    Bright(Change),
    Natural,
}

/// One word or phrase of a line about the city's look.
#[derive(Clone, Debug, PartialEq)]
enum LookToken {
    Noun(Target),
    Attr(LookAttr),
    /// "and", "or", a comma.
    Sep,
    /// A word that may stand between a colour and the thing it colours ("the", "all").
    Article,
    /// A little word, a verb of the look or a word of the look's context.
    Fill,
    /// A word for creatures, trees, eyes or people: the look's words do not reach past it.
    Foreign,
    /// A time of day the wish is said of ("at night", "by day", "tonight"): the hour of `TIMES` it names
    /// and the sky it colours.
    When(&'static str, f32, SkyColor),
    /// A word the look does not read.
    Other(String),
}

/// The word of a group's noun.
fn look_noun(x: &str) -> Option<Group> {
    LOOK_NOUNS
        .iter()
        .find(|(_, words)| words.contains(&x))
        .map(|n| n.0)
}

/// A word for creatures, trees, eyes or people (they have colours of their own).
fn foreign_word(x: &str, kinds: &[Kind]) -> bool {
    creature_word(x)
        || TREES.contains(&x)
        || RIVAL.contains(&x)
        || STRANGER.contains(&x)
        || ["eye", "eyes", "fur"].contains(&x)
        || kinds.iter().any(|k| k.name == x || k.plural() == x)
}

/// Whether the word at `i` is a foreign one (`foreign_word`); "tree" before "trunks" or "bark" is the trunks'.
fn foreign_at(w: &[String], i: usize, kinds: &[Kind]) -> bool {
    let trunk = TREES.contains(&w[i].as_str())
        && w.get(i + 1)
            .is_some_and(|n| ["trunk", "trunks", "bark"].contains(&n.as_str()));
    !trunk && foreign_word(&w[i], kinds)
}

/// The words that point back at things named before: the creatures', unless a thing of the city is named
/// ("the buildings glow too much, make them glow less").
const THEM: [&str; 4] = ["them", "they", "their", "theirs"];

/// Whether a line names a thing of the city's look ("buildings", "streets", "city").
fn city_named(w: &[String]) -> bool {
    w.iter()
        .any(|x| look_noun(x).is_some() || CITY_WORDS.contains(&x.as_str()))
}

/// Slips of speech recognition and typing for "city".
const CITY_SLIPS: [&str; 7] = ["citty", "cityy", "ctiy", "cty", "citi", "sity", "sitty"];

/// The words of a line, with "," for a comma or semicolon; a slip for "city" is "city" ("neon citty").
fn look_words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, chunk) in line.split([',', ';']).enumerate() {
        if i > 0 {
            out.push(",".to_string());
        }
        out.extend(words(chunk).into_iter().map(|x| {
            if CITY_SLIPS.contains(&x.as_str()) {
                "city".to_string()
            } else {
                x
            }
        }));
    }
    out
}

/// What the words around the glow word at `at` wish of the glow, with the indices of the words it took: off
/// ("turn off the glow", "no glow", "stop glowing"), a strength ("glow 4", "set the glow of the streets to
/// four", "glowing brightly", "glow a little"), or a factor of the glow now ("glow less", "glow twice as
/// strong", "more glow"); 2 when nothing is said. The words reach from three before it to five after it,
/// never past a comma, "and", "or" or "but".
fn glow_at(w: &[String], at: usize) -> (LookAttr, Vec<usize>) {
    let stop = |j: usize| [",", "and", "or", "but"].contains(&w[j].as_str());
    let mut near: Vec<usize> = Vec::new();
    let mut j = at;
    while j > 0 && at - j < 3 && !stop(j - 1) {
        j -= 1;
        near.push(j);
    }
    near.extend((at + 1..(at + 6).min(w.len())).take_while(|j| !stop(*j)));
    near.sort_unstable();
    let is = |j: usize, list: &[&str]| w.get(j).is_some_and(|x| list.contains(&x.as_str()));
    let zero = ["off", "out", "no", "stop", "without", "not", "none", "zero"];
    let less = [
        "less", "weaker", "dimmer", "fainter", "softer", "lower", "down", "reduce", "lessen",
    ];
    let more = ["more", "stronger", "brighter", "harder", "up", "increase"];
    let strong = [
        "brightly",
        "strongly",
        "intensely",
        "strong",
        "intense",
        "brilliantly",
    ];
    let faint = [
        "faintly", "softly", "slightly", "dimly", "gently", "faint", "soft", "little", "bit",
    ];
    // After the glow word the words reach only to the thing a number may be said of; a thing of the form
    // ends them ("glowing pyramids with no windows", "glowing buildings with more trees").
    if let Some(end) = near
        .iter()
        .position(|j| *j > at && thing(&w[*j]).is_some_and(|t| t != Thing::Buildings))
    {
        near.truncate(end);
    }
    // Words of more, less, faint and strong stand next to it ("glow less", "glow a little", "more glow").
    let close: Vec<usize> = near
        .iter()
        .copied()
        .filter(|j| *j < at || *j <= at + 2)
        .collect();
    let mut took = vec![at];
    let mut pick = |j: usize| took.push(j);
    // Off, before anything else ("no more glow", "turn the glow off"); a "no" or "not" only before it.
    if let Some(j) = near
        .iter()
        .find(|j| is(**j, &["off", "out"]) || (**j < at && is(**j, &zero)))
    {
        pick(*j);
        return (LookAttr::Glow(0.0), took);
    }
    // A factor ("twice as strong", "three times brighter", "half as bright").
    for &j in &close {
        let (f, len) = match w[j].as_str() {
            "twice" | "double" => (2.0, 1),
            "triple" | "thrice" => (3.0, 1),
            "half" => (0.5, 1),
            x => match one_number(x) {
                Some(n) if is(j + 1, &["times"]) && n > 0.0 => (n, 2),
                _ => continue,
            },
        };
        let words: Vec<usize> = (j..j + len)
            .chain((j + len..(j + len + 2).min(w.len())).filter(|k| {
                is(*k, &["as", "so"])
                    || is(*k, &more)
                    || is(*k, &less)
                    || is(*k, &["bright", "strong", "much"])
            }))
            .collect();
        let down = words.iter().any(|k| is(*k, &less));
        for k in words {
            pick(k);
        }
        return (LookAttr::GlowBy(if down { 1.0 / f } else { f }), took);
    }
    // A strength by number ("glow 4", "to four", "at strength three"); not a number of floors.
    if let Some(j) = near.iter().find(|j| {
        one_number(&w[**j]).is_some() && !is(**j + 1, &FLOOR_WORDS) && !is(**j + 1, &["times"])
    }) {
        pick(*j);
        for k in near
            .iter()
            .filter(|k| is(**k, &["strength", "level", "to", "at"]))
        {
            pick(*k);
        }
        return (LookAttr::Glow(one_number(&w[*j]).unwrap_or(2.0)), took);
    }
    if let Some(j) = close.iter().find(|j| is(**j, &less)) {
        pick(*j);
        return (LookAttr::GlowBy(0.5), took);
    }
    if let Some(j) = close.iter().find(|j| is(**j, &more)) {
        pick(*j);
        return (LookAttr::GlowBy(2.0), took);
    }
    if let Some(j) = close.iter().find(|j| is(**j, &strong)) {
        pick(*j);
        return (LookAttr::Glow(4.0), took);
    }
    if let Some(j) = close.iter().find(|j| is(**j, &faint)) {
        pick(*j);
        // "a little", "a bit": the "a" too.
        if *j > 0 && is(j - 1, &["a"]) {
            pick(j - 1);
        }
        return (LookAttr::Glow(1.0), took);
    }
    (LookAttr::Glow(2.0), took)
}

/// The time of day said at `i` ("at night", "by day", "in the evening", "tonight"): the name and hour of
/// `TIMES` and the sky of that time.
fn when_at(w: &[String], i: usize) -> Option<(&'static str, f32, SkyColor)> {
    let word = match w[i].as_str() {
        "tonight" => "night",
        "at" | "by" | "in" | "during" => {
            let j = if w.get(i + 1).is_some_and(|x| x == "the") {
                i + 2
            } else {
                i + 1
            };
            w.get(j)?.as_str()
        }
        _ => return None,
    };
    let (_, name, hour) = TIMES.iter().find(|t| t.0 == word)?;
    let sky = match *name {
        "night" | "midnight" => SkyColor::Night,
        "dawn" | "dusk" | "evening" => SkyColor::Dusk,
        _ => SkyColor::Day,
    };
    Some((name, *hour, sky))
}

/// Whether the glow word at `i` is one of the light sticks' ("glow sticks").
fn glow_stick(w: &[String], i: usize) -> bool {
    w.get(i + 1)
        .is_some_and(|x| ["stick", "sticks", "lightstick", "lightsticks"].contains(&x.as_str()))
}

/// The words of a complaint of too much glow after the glow word at `i` ("glow too much", "glows way too
/// bright"): what there is too much of is no wish for it. None when the glow word is not followed by "too".
fn glow_too(w: &[String], i: usize) -> Option<Vec<usize>> {
    let is = |j: usize, list: &[&str]| w.get(j).is_some_and(|x| list.contains(&x.as_str()));
    let too = if is(i + 1, &["too"]) {
        i + 1
    } else if is(i + 1, &["way", "much", "far", "a", "bit"]) && is(i + 2, &["too"]) {
        i + 2
    } else {
        return None;
    };
    let mut took: Vec<usize> = (i..=too).collect();
    if is(
        too + 1,
        &[
            "much",
            "strong",
            "strongly",
            "bright",
            "brightly",
            "hard",
            "intense",
            "intensely",
        ],
    ) {
        took.push(too + 1);
    }
    Some(took)
}

/// A factor said before a brightness word ("3 times brighter", "twice as bright", "half as bright").
fn bright_factor(w: &[String], at: usize) -> Option<f32> {
    let before = &w[at.saturating_sub(3)..at];
    for (i, x) in before.iter().enumerate() {
        match x.as_str() {
            "twice" | "double" => return Some(2.0),
            "triple" | "thrice" => return Some(3.0),
            "half" => return Some(0.5),
            _ => {}
        }
        if let Some(n) = one_number(x)
            && before.get(i + 1).is_some_and(|t| t == "times")
        {
            return Some(n);
        }
    }
    None
}

/// The words of a line about the city's look as tokens; the indices of the words each token took.
fn look_tokens(w: &[String], kinds: &[Kind]) -> Vec<(LookToken, Vec<usize>)> {
    let colors = w.iter().any(|x| COLORS.iter().any(|c| c.0 == x.as_str()))
        || w.iter().any(|x| LOOKS[..6].contains(&x.as_str()));
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let mut out: Vec<(LookToken, Vec<usize>)> = Vec::new();
    // The words a token took (a glow takes words after it with others between: "the glow of the streets to
    // four").
    let mut taken = vec![false; w.len()];
    let mut i = 0;
    while i < w.len() {
        if taken[i] {
            i += 1;
            continue;
        }
        let x = w[i].as_str();
        let one = |t: LookToken| (t, vec![i]);
        let next_noun = w.get(i + 1).is_some_and(|n| look_noun(n).is_some());
        let (token, took) = if x == "," || x == "and" || x == "or" || x == "plus" {
            one(LookToken::Sep)
        } else if (x == "pitch" || x == "jet") && is(i + 1, &["black", "dark"]) {
            (
                LookToken::Attr(LookAttr::Bright(Change::Set(0.0))),
                vec![i, i + 1],
            )
        } else if SHADES.contains(&x) && is(i + 1, &COLORS.map(|c| c.0)) {
            let name = look_color(&format!("{x} {}", w[i + 1])).map(|c| c.0);
            (
                LookToken::Attr(LookAttr::Colors(name.into_iter().collect())),
                vec![i, i + 1],
            )
        } else if let Some(c) = COLORS.iter().find(|c| c.0 == x) {
            one(LookToken::Attr(LookAttr::Colors(vec![c.1.to_string()])))
        } else if x == "rainbow" {
            let names = ["red", "orange", "yellow", "green", "blue", "purple"];
            one(LookToken::Attr(LookAttr::Colors(
                names.map(String::from).to_vec(),
            )))
        } else if let Some(took) = glow_too(w, i).filter(|_| GLOW.contains(&x)) {
            // A complaint of too much glow is no wish ("the buildings glow too much, make them glow less").
            (LookToken::Fill, took)
        } else if GLOW.contains(&x) && !glow_stick(w, i) {
            let (attr, took) = glow_at(w, i);
            // Words before it it takes ("turn off the glow") are no tokens of their own.
            out.retain(|(_, t)| !t.iter().any(|j| took.contains(j)));
            (LookToken::Attr(attr), took)
        } else if ["lava", "magma", "molten"].contains(&x) {
            // Lava is orange and glows ("lava water").
            out.push((
                LookToken::Attr(LookAttr::Colors(vec!["orange".into()])),
                vec![i],
            ));
            one(LookToken::Attr(LookAttr::Glow(3.0)))
        } else if let Some((name, hour, sky)) = when_at(w, i) {
            let mut took = vec![i, i + 1];
            if is(i + 1, &["the"]) {
                took.push(i + 2);
            }
            if x == "tonight" {
                took = vec![i];
            }
            (LookToken::When(name, hour, sky), took)
        } else if SHINY.contains(&x) {
            let half =
                i > 0 && ["slightly", "bit", "little", "somewhat"].contains(&w[i - 1].as_str());
            one(LookToken::Attr(LookAttr::Shine(if half {
                0.5
            } else {
                1.0
            })))
        } else if MATTE.contains(&x) {
            one(LookToken::Attr(LookAttr::Shine(0.0)))
        } else if ["inner", "interior", "inside", "indoor"].contains(&x)
            && is(i + 1, &["wall", "walls"])
        {
            (
                LookToken::Noun(Target::Group(Group::Interior)),
                vec![i, i + 1],
            )
        } else if TREES.contains(&x) && is(i + 1, &["trunk", "trunks", "bark"]) {
            (
                LookToken::Noun(Target::Group(Group::Trunks)),
                vec![i, i + 1],
            )
        } else if ["stone", "stones", "metal", "marble"].contains(&x) && next_noun {
            one(LookToken::Attr(LookAttr::Texture(
                Tex::from_word(x).unwrap_or(Tex::Stone),
            )))
        } else if let Some(g) = look_noun(x) {
            one(LookToken::Noun(Target::Group(g)))
        } else if CITY_WORDS.contains(&x) {
            one(LookToken::Noun(Target::City))
        } else if ["sky", "skies"].contains(&x) {
            // "the night sky", "the sky at night", "sunset sky".
            let near = |list: &[&str]| {
                is(i.wrapping_sub(1), list) || (is(i + 1, &["at", "by", "in"]) && is(i + 2, list))
            };
            let night = ["night", "nights", "nighttime"];
            let dusk = ["dusk", "dawn", "sunset", "sunrise", "evening", "twilight"];
            let (which, mut took) = if near(&night) {
                (SkyColor::Night, vec![i])
            } else if near(&dusk) {
                (SkyColor::Dusk, vec![i])
            } else {
                (SkyColor::Day, vec![i])
            };
            if is(i.wrapping_sub(1), &night) || is(i.wrapping_sub(1), &dusk) {
                took.push(i - 1);
                out.pop();
            } else if which != SkyColor::Day {
                took.extend([i + 1, i + 2]);
            }
            (LookToken::Noun(Target::Sky(which)), took)
        } else if ["fog", "mist", "haze", "smog"].contains(&x) && colors {
            one(LookToken::Noun(Target::Fog))
        } else if ["sun", "sunlight", "sunshine"].contains(&x) {
            one(LookToken::Noun(Target::Sun))
        } else if ["moon", "moonlight"].contains(&x) {
            one(LookToken::Noun(Target::Moon))
        } else if ["cloud", "clouds"].contains(&x) {
            one(LookToken::Noun(Target::Clouds))
        } else if ["night", "nights", "nighttime"].contains(&x) {
            one(LookToken::Noun(Target::Nights))
        } else if ["day", "days", "daytime", "daylight"].contains(&x) {
            one(LookToken::Noun(Target::Days))
        } else if ["dusk", "dawn", "sunset", "sunsets", "sunrise", "sunrises"].contains(&x)
            && colors
        {
            one(LookToken::Noun(Target::Sky(SkyColor::Dusk)))
        } else if BRIGHTER.contains(&x) || DARKER.contains(&x) {
            // "less dark": the other way.
            let flip = i > 0 && is(i - 1, &["less"]);
            let mut took = vec![i];
            if flip {
                took.push(i - 1);
                out.retain(|(_, t)| !t.iter().any(|j| took.contains(j)));
            }
            let up = BRIGHTER.contains(&x) != flip;
            let change = match bright_factor(w, i) {
                Some(f) if up => Change::Set(f),
                Some(f) if f > 0.0 => Change::Set(1.0 / f),
                _ if up => Change::Mul(2.0),
                _ => Change::Mul(0.5),
            };
            (LookToken::Attr(LookAttr::Bright(change)), took)
        } else if NATURAL.contains(&x) {
            one(LookToken::Attr(LookAttr::Natural))
        } else if RANDOM.contains(&x) {
            one(LookToken::Attr(LookAttr::Random))
        } else if let Some(t) = Tex::from_word(x).filter(|t| !t.natural_only()) {
            one(LookToken::Attr(LookAttr::Texture(t)))
        } else if foreign_word(x, kinds) && !(THEM.contains(&x) && city_named(w)) {
            one(LookToken::Foreign)
        } else if ARTICLES.contains(&x) || ["every", "each", "of"].contains(&x) {
            one(LookToken::Article)
        } else if FILL.contains(&x)
            || GLUE.contains(&x)
            || LEAD.contains(&x)
            || OPENERS.contains(&x)
            || LOOK_VERBS.contains(&x)
            || LOOKS.contains(&x)
            || LOOK_PLACE.contains(&x)
            || one_number(x).is_some()
            || [
                "times", "twice", "double", "triple", "half", "brightly", "strongly", "faintly",
                "softly", "slightly", "strength", "again", "back", "pitch", "coloured", "colored",
                "shade", "shades", "tone", "tones", "at", "by", "up",
            ]
            .contains(&x)
        {
            one(LookToken::Fill)
        } else {
            one(LookToken::Other(x.to_string()))
        };
        for j in &took {
            taken[*j] = true;
        }
        i += 1;
        out.push((token, took));
    }
    out
}

/// The palette a line asks for, with the indices of its words: a palette's word ("neon city", "lava world",
/// "make it a desert"; "gold" and "sunset" only next to "city" or "world"), "blood moon", or "black and
/// white" said of the city or the world. None when the line names a group of its own or a colour (but
/// "black and white").
fn palette_in(w: &[String]) -> Option<(&'static str, Vec<usize>)> {
    // "autumn colours" too.
    let place = w
        .iter()
        .any(|x| LOOK_PLACE.contains(&x.as_str()) || LOOKS[..6].contains(&x.as_str()));
    let own = w.iter().any(|x| look_noun(x).is_some());
    if own {
        return None;
    }
    for i in 0..w.len() {
        if w[i] == "blood" && w.get(i + 1).is_some_and(|x| x == "moon" || x == "moons") {
            return Some(("blood_moon", vec![i, i + 1]));
        }
        if w[i] == "black"
            && w.get(i + 1).is_some_and(|x| x == "and")
            && w.get(i + 2).is_some_and(|x| x == "white")
            && place
        {
            return Some(("noir", vec![i, i + 1, i + 2]));
        }
    }
    if w.iter().any(|x| COLORS.iter().any(|c| c.0 == x.as_str())) {
        // "gold city" is the golden palette; any other colour is a colour of the buildings.
        let gold = w.iter().any(|x| x == "gold" || x == "golden")
            && w.iter()
                .filter(|x| COLORS.iter().any(|c| c.0 == x.as_str()))
                .count()
                == 1;
        if !(gold && place) {
            return None;
        }
    }
    w.iter().enumerate().find_map(|(i, x)| {
        let p = crate::look::palette_named(x)
            .filter(|p| p.words.contains(&x.as_str()) || p.name == x)?;
        (p.alone || place).then(|| (p.name, vec![i]))
    })
}

/// A wish about the city's look, read by the rules: the colours, textures, glow and shine of the materials
/// ("make all buildings red", "paint the walls blue and yellow", "red, white and blue buildings", "random
/// building colours", "black streets", "brick buildings", "wooden floors", "glowing buildings", "make the
/// streets glow", "shiny buildings"), the sky ("make the sky green", "red fog", "purple sun", "pink clouds",
/// "brighter nights", "pitch black nights", "brighter days"), a palette ("neon city", "snow world", "make it a
/// desert", "black and white world", "blood moon"), the design again ("back to the normal colours", "normal
/// sky again", "normal city look"). A colour or another word of the look belongs to the thing it stands
/// right before ("red walls and black streets"), else to the thing named before it ("make the walls red and
/// the streets black"); things named together share it ("make the buildings and the streets red"). A part
/// about creatures, trees or people is read by the other rules ("make the buildings blue and the trees red").
/// None: the line is no wish about the city's look (no word of it, or only things without a look word: "more
/// buildings", "more fog"). All of it is one `Command::Patch` of `city`; words left over (a setting of the
/// city: "make the buildings taller and red") are read by the other rules, else named in `rest`. A negation
/// or a verb the look does not know makes it do nothing.
fn city_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    let kinds = tuning.kinds();
    let w = look_words(line);
    // The whole look back to the design, said without a thing ("back to the normal colours"; "natural
    // colours" alone stays the creatures' fur).
    // "default colours" too; "natural colours" alone stays the creatures' fur.
    let whole_look = w.iter().any(|y| NATURAL.contains(&y.as_str()))
        && (w
            .iter()
            .any(|y| y == "back" || LOOK_PLACE.contains(&y.as_str()))
            || (w.iter().any(|y| LOOKS[..4].contains(&y.as_str()))
                && !w.iter().any(|y| y == "natural")));
    // A glow said of nothing else is the city's ("turn off the glow"); the creatures' with their name, "them",
    // or alone ("glowing", like "spikes" or "fat").
    // "them" is the creatures unless a thing of the city is named ("the buildings glow too much, make them
    // glow less").
    let city_named = city_named(&w);
    // With no thing of the city glowing and some creatures glowing, a glow said of nothing is theirs ("stop
    // glowing", "turn off the glow").
    let creatures_glow = Group::ALL.iter().all(|g| tuning.city.group(*g).glow <= 0.0)
        && kinds.iter().any(|k| k.body.get(BodyField::Glow) > 0.0);
    let glow_line = (0..w.len()).any(|i| GLOW.contains(&w[i].as_str()) && !glow_stick(&w, i))
        && (city_named || (!creatures_glow && !w.iter().any(|x| THEM.contains(&x.as_str()))))
        && w.iter().any(|x| {
            !GLOW.contains(&x.as_str())
                && !FILL.contains(&x.as_str())
                && !ARTICLES.contains(&x.as_str())
                && !OPENERS.contains(&x.as_str())
        });
    let lookish = |x: &String| {
        look_noun(x).is_some()
            || CITY_WORDS.contains(&x.as_str())
            || SKY_WORDS.contains(&x.as_str())
            || crate::look::palette_named(x).is_some()
            || (x == "black" && w.iter().any(|y| y == "white"))
            || (LOOKS.contains(&x.as_str()) && whole_look)
    };
    if !w.iter().any(lookish) && !glow_line {
        return None;
    }
    // How long the nights or the days last ("make the night longer", "shorter days") is no light, colour or
    // clock of the look, nor a body of the creatures: not read, so the agent gets it.
    let times = [
        "night",
        "nights",
        "nighttime",
        "day",
        "days",
        "daytime",
        "dusk",
        "dawn",
        "evening",
        "evenings",
        "morning",
        "mornings",
    ];
    let lasts = [
        "longer", "shorter", "long", "short", "last", "lasts", "length", "duration",
    ];
    if (0..w.len()).any(|i| {
        times.contains(&w[i].as_str())
            && (w[i + 1..(i + 4).min(w.len())]
                .iter()
                .any(|x| lasts.contains(&x.as_str()))
                || (i > 0 && lasts.contains(&w[i - 1].as_str())))
    }) {
        return Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: w
                .iter()
                .filter(|x| *x != "," && !FILL.contains(&x.as_str()))
                .cloned()
                .collect(),
        });
    }
    if (0..w.len()).any(|i| {
        w[i] != "," && !(city_named && THEM.contains(&w[i].as_str())) && foreign_at(&w, i, kinds)
    }) {
        return mixed_wish(line, tuning);
    }
    let verbal = polite(&w)
        || w.iter().any(|x| {
            TRIGGERS.contains(&x.as_str())
                || VERBS.contains(&x.as_str())
                || LOOK_VERBS.contains(&x.as_str())
        });
    let tokens = look_tokens(&w, kinds);
    let palette = palette_in(&w);
    let attrs = tokens.iter().any(|t| matches!(t.0, LookToken::Attr(_)));
    // A glow of the city said as how it is, no wish, and no glow of the creatures either: a complaint ("the
    // streets glow too much"), or a thing named before "glow" with no command word ("the buildings glow").
    let says_glow = tokens.windows(2).any(|p| {
        matches!(p[0].0, LookToken::Noun(_))
            && matches!(
                p[1].0,
                LookToken::Attr(LookAttr::Glow(_) | LookAttr::GlowBy(_))
            )
            && ["glow", "glows", "glowed"].contains(&w[p[1].1[0]].as_str())
    });
    if glow_line && ((palette.is_none() && !attrs) || (!verbal && says_glow)) {
        return Some(Reading::default());
    }
    if palette.is_none() && !attrs {
        return None;
    }
    // A line without a command word is a wish only when it is nothing but one ("red buildings", "neon city").
    let named = |i: &usize| palette.as_ref().is_some_and(|p| p.1.contains(i));
    let bare = tokens.iter().all(|(t, took)| {
        (!matches!(t, LookToken::Other(_)) || took.iter().all(named))
            && !took
                .iter()
                .any(|i| ["is", "are", "was", "were", "looks", "seems"].contains(&w[*i].as_str()))
    });
    if !verbal && !bare {
        return glow_line.then(Reading::default);
    }
    let nothing = |rest: Vec<String>| Reading {
        commands: Vec::new(),
        whole: false,
        rest,
    };
    let all: Vec<String> = w
        .iter()
        .filter(|x| *x != "," && !FILL.contains(&x.as_str()))
        .cloned()
        .collect();
    // A verb the look does not know first, or a "not" it does not read: nothing of it is done.
    let first = w.iter().find(|x| {
        let x = x.as_str();
        !(OPENERS.contains(&x) || LEAD.contains(&x) || ARTICLES.contains(&x) || x == ",")
    });
    if first.is_some_and(|x| {
        (TRIGGERS.contains(&x.as_str()) || VERBS.contains(&x.as_str()))
            && !LOOK_VERBS.contains(&x.as_str())
            && !["more", "less", "no", "stop"].contains(&x.as_str())
    }) {
        return Some(nothing(all));
    }
    let negated = tokens.iter().any(|(t, took)| {
        !matches!(t, LookToken::Attr(LookAttr::Glow(_) | LookAttr::GlowBy(_)))
            && took
                .iter()
                .any(|i| NEGATIONS.contains(&w[*i].as_str()) || w[*i] == "no")
    });
    if negated {
        return Some(nothing(all));
    }
    let mut out = LookPatch::default();
    let mut used = vec![false; w.len()];
    let mut rest: Vec<String> = Vec::new();
    if let Some((name, took)) = &palette {
        out.palette = Some(name.to_string());
        for i in took {
            used[*i] = true;
        }
    }
    // The things named, in groups of those named together, and the runs of what is wished.
    let mut nouns: Vec<(usize, usize, Vec<Target>)> = Vec::new();
    let mut when: Option<(&'static str, f32, SkyColor)> = None;
    // The whole look's colours back, said of nothing ("default colours").
    let mut colours_back = false;
    let mut runs: Vec<LookRun> = Vec::new();
    for (k, (t, took)) in tokens.iter().enumerate() {
        if took.iter().all(|i| used[*i]) && palette.is_some() {
            continue;
        }
        match t {
            LookToken::Noun(target) => {
                let joined = nouns.last().is_some_and(|(_, end, _)| {
                    tokens[end + 1..k]
                        .iter()
                        .all(|x| matches!(x.0, LookToken::Sep | LookToken::Article))
                });
                match nouns.last_mut() {
                    Some(last) if joined => {
                        last.1 = k;
                        last.2.push(*target);
                    }
                    _ => nouns.push((k, k, vec![*target])),
                }
            }
            LookToken::Attr(a) => {
                let joined = runs.last().is_some_and(|(_, end, _)| {
                    tokens[end + 1..k].iter().all(|x| {
                        matches!(x.0, LookToken::Sep | LookToken::Article | LookToken::Fill)
                    }) && !tokens[end + 1..k]
                        .iter()
                        .any(|x| matches!(x.0, LookToken::Noun(_)))
                });
                match runs.last_mut() {
                    Some(last) if joined => {
                        last.1 = k;
                        // Colours in a row are one list ("red, white and blue").
                        match (last.2.last_mut(), a) {
                            (Some((LookAttr::Colors(names), words)), LookAttr::Colors(more)) => {
                                names.extend(more.iter().cloned());
                                words.extend(took.iter().copied());
                            }
                            _ => last.2.push((a.clone(), took.clone())),
                        }
                    }
                    _ => runs.push((k, k, vec![(a.clone(), took.clone())])),
                }
            }
            LookToken::Other(x) => rest.push(x.clone()),
            LookToken::When(name, hour, sky) => {
                when = Some((*name, *hour, *sky));
                // Read here: never left over for the other rules.
                for i in took {
                    used[*i] = true;
                }
            }
            _ => {}
        }
    }
    // "at night": the sky named is the night sky ("make the sky purple at night"); nothing named, the
    // nights' light and sky ("brighter at night"); else the clock jumps there ("neon pyramids at night").
    let mut jump = when;
    if let Some((_, _, sky)) = when {
        for n in &mut nouns {
            for t in &mut n.2 {
                if *t == Target::Sky(SkyColor::Day) {
                    *t = Target::Sky(sky);
                    jump = None;
                }
            }
        }
    }
    let at_when: Vec<Target> = match when {
        Some((_, _, SkyColor::Night)) => vec![Target::Nights],
        Some((_, _, SkyColor::Dusk)) => vec![Target::Sky(SkyColor::Dusk)],
        Some(_) => vec![Target::Days],
        None => Vec::new(),
    };
    // Each run goes to the things right after it (only little words between), else to those before it.
    let between =
        |a: usize, b: usize, ok: &dyn Fn(&LookToken) -> bool| tokens[a..b].iter().all(|t| ok(&t.0));
    for (start, end, attrs) in &runs {
        let after = nouns
            .iter()
            .find(|n| n.0 > *end && between(end + 1, n.0, &|t| matches!(t, LookToken::Article)));
        let before = nouns.iter().rev().find(|n| {
            n.1 < *start && between(n.1 + 1, *start, &|t| !matches!(t, LookToken::Foreign))
        });
        let mut targets: Option<&Vec<Target>> = after.or(before).map(|n| &n.2);
        if targets.is_none() && !at_when.is_empty() {
            targets = Some(&at_when);
            jump = None;
        }
        // A glow said of nothing ("turn off the glow", "glow less"): the groups that glow, else the buildings.
        let glowing: Vec<Target> = Group::ALL
            .iter()
            .filter(|g| tuning.city.group(**g).glow > 0.0)
            .map(|g| Target::Group(*g))
            .collect();
        let glowing = if glowing.is_empty() {
            vec![Target::Group(Group::Walls)]
        } else {
            glowing
        };
        let others = tokens.iter().any(|t| matches!(t.0, LookToken::Other(_)));
        if targets.is_none()
            && !others
            && attrs
                .iter()
                .all(|a| matches!(a.0, LookAttr::Glow(_) | LookAttr::GlowBy(_)))
        {
            targets = Some(&glowing);
        }
        match targets {
            Some(targets) => {
                for (a, took) in attrs {
                    if out.wish(targets, a, &w, tuning) {
                        for i in took {
                            used[*i] = true;
                        }
                    } else {
                        rest.extend(took.iter().map(|i| w[*i].clone()));
                    }
                }
            }
            // Nothing named: "back to the normal colours" is the whole look, anything else is not read.
            None => {
                for (a, took) in attrs {
                    if *a == LookAttr::Natural
                        && whole_look
                        && w.iter().any(|x| LOOKS.contains(&x.as_str()))
                    {
                        out.palette = Some("natural".into());
                        colours_back = true;
                        for i in took {
                            used[*i] = true;
                        }
                    } else {
                        rest.extend(took.iter().map(|i| w[*i].clone()));
                    }
                }
            }
        }
    }
    // A glow the rules do not place ("make the windows glow") is no wish of the creatures either.
    let Some(patch) = out.json() else {
        return glow_line.then(|| nothing(all));
    };
    let mut commands = vec![Command::Patch(json!({ "city": patch }))];
    // The colours back without the city named ("default colours"): the creatures' painted colours too.
    if colours_back && !w.iter().any(|x| CITY_WORDS.contains(&x.as_str())) {
        if kinds.iter().any(|k| k.body.color.is_some()) {
            commands.push(Command::CreatureColor(None));
        }
        if kinds.iter().any(|k| k.body.eyes.is_some()) {
            commands.push(Command::EyeColor(None));
        }
    }
    if let Some((name, hour, _)) = jump {
        commands.push(Command::Time(name, hour));
    }
    // What is left may be a setting of the city ("make the buildings taller and red").
    if !rest.is_empty() {
        let left: Vec<&str> = w
            .iter()
            .enumerate()
            .filter(|(i, x)| !used[*i] && *x != ",")
            .map(|(_, x)| x.as_str())
            .collect();
        let other = read_rules(&left.join(" "), tuning);
        if other.whole && !other.commands.is_empty() {
            // A palette there is the base the other look words go on ("neon city and make the sky green").
            let palette = other.commands.iter().any(
                |c| matches!(c, Command::Patch(doc) if doc.pointer("/city/palette").is_some()),
            );
            if palette {
                commands.splice(0..0, other.commands);
            } else {
                commands.extend(other.commands);
            }
            rest.clear();
        }
    }
    Some(Reading {
        commands,
        whole: rest.is_empty(),
        rest,
    })
}

/// A line about the city's look and about creatures, trees or people ("make the buildings blue and the trees
/// red"): its parts (cut at commas, "and", "then", "plus") about the look are read by `city_wish`, the others
/// by `read`, in the order said; a part without a verb gets the verb the line starts with. A part the look
/// does not read goes to `read` ("make it night"), and the words of one nobody reads are named. None when no
/// part is about the look alone.
fn mixed_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    let kinds = tuning.kinds();
    let mut parts: Vec<String> = vec![String::new()];
    for token in line.split_whitespace() {
        let bare = token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if ["and", "then", "plus"].contains(&bare.as_str()) {
            parts.push(String::new());
            continue;
        }
        let last = parts.last_mut().expect("one part at least");
        last.push(' ');
        last.push_str(token.trim_end_matches([',', ';']));
        if token.ends_with([',', ';']) {
            parts.push(String::new());
        }
    }
    parts.retain(|p| p.chars().any(char::is_alphanumeric));
    let foreign = |p: &str| {
        let w = words(p);
        (0..w.len()).any(|i| foreign_at(&w, i, kinds))
    };
    let lookish = |p: &str| {
        let w = words(p);
        w.iter().any(|x| {
            look_noun(x).is_some()
                || CITY_WORDS.contains(&x.as_str())
                || SKY_WORDS.contains(&x.as_str())
        })
    };
    let verb = words(line)
        .into_iter()
        .find(|x| !LEAD.contains(&x.as_str()) && !OPENERS.contains(&x.as_str()))
        .filter(|x| {
            [
                "make", "paint", "turn", "set", "colour", "color", "change", "give",
            ]
            .contains(&x.as_str())
        });
    let with_verb = |p: &str| -> String {
        let w = words(p);
        let has = w.iter().any(|x| {
            TRIGGERS.contains(&x.as_str())
                || VERBS.contains(&x.as_str())
                || LOOK_VERBS.contains(&x.as_str())
        });
        match (&verb, has) {
            (Some(v), false) => format!("{v} {}", p.trim()),
            _ => p.trim().to_string(),
        }
    };
    // The parts in order, each marked when it is about the look.
    let mut ordered: Vec<(bool, String)> = Vec::new();
    for p in &parts {
        // A part about neither ("... blue and yellow") goes with the part before it.
        match ordered.last_mut() {
            Some(last) if !(lookish(p) && !foreign(p)) && !foreign(p) => {
                last.1.push_str(&format!(" and {}", p.trim()));
            }
            _ => ordered.push((lookish(p) && !foreign(p), with_verb(p))),
        }
    }
    if !ordered.iter().any(|(city, _)| *city) {
        return None;
    }
    let mut reading = Reading {
        whole: true,
        ..Reading::default()
    };
    for (city, part) in &ordered {
        // A part the look does not read goes to the other rules ("make it night", "turn the fog off"); one
        // nobody reads is named by its words, never lost.
        let mut one = city
            .then(|| city_wish(part, tuning))
            .flatten()
            .filter(|r| !r.commands.is_empty() || !r.rest.is_empty())
            .unwrap_or_else(|| read_rules(part, tuning));
        if one.commands.is_empty() && one.rest.is_empty() {
            one.rest = content(part);
        }
        reading.whole &= one.whole && !one.commands.is_empty();
        reading.commands.extend(one.commands);
        reading.rest.extend(one.rest);
    }
    Some(reading)
}

/// What the rules make of a wish about the city's look, by key of the `city` section.
#[derive(Default)]
struct LookPatch {
    colors: Map<String, Value>,
    textures: Map<String, Value>,
    glow: Map<String, Value>,
    shine: Map<String, Value>,
    sky: Map<String, Value>,
    palette: Option<String>,
}

impl LookPatch {
    /// Puts what a run wishes on the things it belongs to; false when none of them takes it.
    fn wish(&mut self, targets: &[Target], a: &LookAttr, w: &[String], tuning: &Tuning) -> bool {
        let look = &tuning.city;
        let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
        // "the city streets": the streets; "the city" alone: the buildings, or the whole look.
        let groups: Vec<Group> = targets
            .iter()
            .filter_map(|t| match t {
                Target::Group(g) => Some(*g),
                _ => None,
            })
            .collect();
        let city = targets.contains(&Target::City) && groups.is_empty();
        let mut took = false;
        let colour = |a: &LookAttr| -> Option<Value> {
            match a {
                LookAttr::Colors(names) if names.len() == 1 => Some(Value::from(names[0].clone())),
                LookAttr::Colors(names) => Some(Value::from(names.clone())),
                LookAttr::Random => Some("random".into()),
                LookAttr::Natural => Some("natural".into()),
                _ => None,
            }
        };
        if city && *a == LookAttr::Natural {
            self.palette = Some("natural".into());
            return true;
        }
        let groups = if city { vec![Group::Walls] } else { groups };
        for g in &groups {
            let id = g.id().to_string();
            match a {
                LookAttr::Natural => {
                    // "normal colours" the colours, "normal textures" the textures, else all of it.
                    let only_colors = has(&LOOKS[..6]);
                    let only_tex = has(&["texture", "textures"]);
                    let only_glow = has(&GLOW);
                    let all = !(only_colors || only_tex || only_glow);
                    if all || only_colors {
                        self.colors.insert(id.clone(), "natural".into());
                    }
                    if all || only_tex {
                        self.textures.insert(id.clone(), "natural".into());
                    }
                    if all || only_glow {
                        self.glow.insert(id.clone(), 0.into());
                    }
                    if all {
                        self.shine.insert(id.clone(), 0.into());
                    }
                    took = true;
                }
                LookAttr::Texture(t) if g.takes(*t) => {
                    self.textures.insert(id, t.id().into());
                    took = true;
                }
                LookAttr::Glow(v) => {
                    self.glow.insert(id, dec(*v));
                    took = true;
                }
                LookAttr::GlowBy(f) => {
                    // More glow where there is none is the usual glow.
                    let now = look.group(*g).glow;
                    let v = if now == 0.0 && *f > 1.0 { 2.0 } else { now * f };
                    self.glow.insert(id, dec((v * 100.0).round() / 100.0));
                    took = true;
                }
                LookAttr::Shine(v) => {
                    self.shine.insert(id, dec(*v));
                    took = true;
                }
                other => {
                    if let Some(v) = colour(other) {
                        self.colors.insert(id, v);
                        took = true;
                    }
                }
            }
        }
        for t in targets {
            let (color, lights): (SkyColor, &[Light]) = match t {
                // The brightness of the night sky is the nights' ("make the night sky darker").
                Target::Sky(SkyColor::Night) if matches!(a, LookAttr::Bright(_)) => {
                    (SkyColor::Night, &[Light::Night, Light::Moon])
                }
                Target::Sky(SkyColor::Day) if matches!(a, LookAttr::Bright(_)) => {
                    (SkyColor::Day, &[Light::Day, Light::Sun])
                }
                Target::Sky(c) => (*c, &[]),
                Target::Fog => (SkyColor::Fog, &[]),
                Target::Sun => (SkyColor::Sun, &[Light::Sun]),
                Target::Moon => (SkyColor::Moon, &[Light::Moon]),
                Target::Clouds => (SkyColor::Clouds, &[]),
                Target::Nights => (SkyColor::Night, &[Light::Night, Light::Moon]),
                Target::Days => (SkyColor::Day, &[Light::Day, Light::Sun]),
                _ => continue,
            };
            match a {
                LookAttr::Natural => {
                    // "normal sky again": all of the sky; else the thing named and its light.
                    if matches!(t, Target::Sky(SkyColor::Day)) && !has(&["day", "days", "daytime"])
                    {
                        for c in SkyColor::ALL {
                            self.sky.insert(c.id().into(), "natural".into());
                        }
                        for l in Light::ALL {
                            self.sky.insert(l.id().into(), 1.into());
                        }
                    } else {
                        self.sky.insert(color.id().into(), "natural".into());
                        for l in lights {
                            self.sky.insert(l.id().into(), 1.into());
                        }
                    }
                    took = true;
                }
                LookAttr::Bright(change) if !lights.is_empty() => {
                    // The nights darken and brighten by halves, the days and the sun by a third.
                    let soft = lights.contains(&Light::Sun);
                    for l in lights {
                        let now = look.light(*l);
                        let v = match *change {
                            Change::Set(v) => v,
                            Change::Mul(f) if soft => now * if f > 1.0 { 1.5 } else { 1.0 / 1.5 },
                            Change::Mul(f) => now.max(0.1) * f,
                            _ => now,
                        };
                        let v = (v * 100.0).round() / 100.0;
                        self.sky.insert(l.id().into(), dec(v));
                    }
                    // Both of a pair alike: the nights, the days.
                    if lights.len() == 2 {
                        let v = self.sky[lights[0].id()].clone();
                        self.sky.insert(lights[1].id().into(), v);
                    }
                    took = true;
                }
                LookAttr::Colors(names) => {
                    self.sky.insert(color.id().into(), names[0].clone().into());
                    took = true;
                }
                _ => {}
            }
        }
        took
    }

    /// The `city` patch, or None when nothing was wished.
    fn json(self) -> Option<Value> {
        let mut map = Map::new();
        if let Some(p) = self.palette {
            map.insert("palette".into(), p.into());
        }
        for (key, part) in [
            ("colors", self.colors),
            ("textures", self.textures),
            ("glow", self.glow),
            ("shine", self.shine),
            ("sky", self.sky),
        ] {
            if !part.is_empty() {
                map.insert(key.into(), Value::Object(part));
            }
        }
        (!map.is_empty()).then_some(Value::Object(map))
    }
}

/// Words for the buildings in a wish about the city's form.
const BUILDINGS: [&str; 12] = [
    "building",
    "buildings",
    "house",
    "houses",
    "tower",
    "towers",
    "skyscraper",
    "skyscrapers",
    "city",
    "town",
    "architecture",
    "skyline",
];
/// Words for the roofs.
const ROOF_NOUNS: [&str; 4] = ["roof", "roofs", "rooftop", "rooftops"];
/// Words of the building styles: those that name one alone, and those that name it only right next to a
/// word for the buildings ("thin towers", "broken buildings").
const STYLE_WORDS: [(Style, &[&str], &[&str]); 7] = [
    (
        Style::Blocks,
        &["blocks", "boxes", "cubes", "boxy", "blocky"],
        &["plain", "simple", "box", "block", "cube"],
    ),
    (
        Style::Stepped,
        &["stepped", "terraced", "setback", "setbacks"],
        &[],
    ),
    (
        Style::Pyramid,
        &["pyramid", "pyramids", "ziggurat", "ziggurats", "pyramidal"],
        &[],
    ),
    (
        Style::Slender,
        &["slender"],
        &[
            "thin", "slim", "skinny", "narrow", "needle", "pencil", "thinner", "slimmer",
            "skinnier", "narrower",
        ],
    ),
    (
        Style::Stilts,
        &["stilts", "stilt", "pilotis", "piloti", "pillars"],
        &["raised"],
    ),
    (
        Style::Bunker,
        &[
            "bunker",
            "bunkers",
            "fortress",
            "fortresses",
            "blockhouse",
            "blockhouses",
        ],
        &["fortified", "fort", "forts"],
    ),
    (
        Style::Ruin,
        &[
            "ruin",
            "ruins",
            "ruined",
            "derelict",
            "wrecked",
            "crumbling",
            "rubble",
        ],
        &["broken", "destroyed", "abandoned", "damaged", "collapsed"],
    ),
];
/// Words of the roof forms: those that name one alone ("spires"), and those that do only next to a word for
/// the roofs ("pointed roofs", "make the roofs flat").
const ROOF_WORDS: [(Roof, &[&str], &[&str]); 5] = [
    (Roof::Flat, &[], &["flat", "plain", "level"]),
    (
        Roof::Tiers,
        &[],
        &["tiered", "tier", "tiers", "stacked", "stepped", "layered"],
    ),
    (
        Roof::Spire,
        &["spire", "spires", "steeple", "steeples"],
        &["pointed", "pointy", "spiky", "needle"],
    ),
    (
        Roof::Gable,
        &["gable", "gables", "gabled"],
        &[
            "pitched",
            "sloped",
            "slanted",
            "sloping",
            "peaked",
            "triangular",
        ],
    ),
    (Roof::Open, &[], &["open", "bare"]),
];
/// Words that mix every building style or roof ("mix all building styles", "mixed roofs").
const MIX: [&str; 6] = ["mix", "mixed", "varied", "variety", "assorted", "diverse"];
/// Words for the kinds of a thing ("all building styles", "every kind of roof").
const SORTS: [&str; 10] = [
    "style", "styles", "kinds", "types", "sorts", "forms", "form", "shapes", "shape", "kind",
];
/// Words for the floors of a building, with a number: the most floors.
const FLOOR_WORDS: [&str; 7] = [
    "floor", "floors", "storey", "storeys", "story", "stories", "levels",
];
/// Verbs a wish about the city's form may lead with besides those of the look.
const FORM_VERBS: [&str; 16] = [
    "build", "rebuild", "plant", "grow", "add", "remove", "mix", "raise", "shrink", "enlarge",
    "widen", "put", "place", "create", "fill", "cover",
];
/// Little words of a wish about the city's form ("buildings on stilts", "turn the city into ruins").
const FORM_GLUE: [&str; 15] = [
    "everywhere",
    "into",
    "onto",
    "with",
    "without",
    "on",
    "again",
    "in",
    "of",
    "whole",
    "entire",
    "instead",
    "rest",
    "same",
    "size",
];
/// Words that say a line is a remark about the city, not a wish for it ("the buildings are pyramids", "I
/// like the pyramids"; "I'd like pyramids" is a wish).
const REMARKS: [&str; 15] = [
    "is", "are", "was", "were", "looks", "seems", "am", "like", "love", "hate", "see", "saw",
    "think", "prefer", "enjoy",
];

/// A word of the city's look (a colour, shade, glow, shine, texture, palette, a thing of the look or the sky).
fn look_word(x: &str) -> bool {
    COLORS.iter().any(|c| c.0 == x)
        || SHADES.contains(&x)
        || GLOW.contains(&x)
        || SHINY.contains(&x)
        || MATTE.contains(&x)
        || RANDOM.contains(&x)
        || BRIGHTER.contains(&x)
        || DARKER.contains(&x)
        || x == "rainbow"
        || crate::look::palette_named(x).is_some()
        || Tex::from_word(x).is_some()
        || look_noun(x).is_some()
        || [
            "sky", "skies", "fog", "sun", "moon", "clouds", "night", "nights", "day", "days",
            "dusk", "dawn",
        ]
        .contains(&x)
}

/// How a style or roof named in a line is meant.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Share {
    /// One of those named ("pyramids", "only bunkers", "half ruins half pyramids"), with its weight.
    Only(f32),
    /// Most of them, the others kept ("mostly pyramids"); with others named it is `Only(3)`.
    Mostly,
    /// Next to the others ("add some ruins", "more pyramids").
    Add,
    /// Fewer of them ("fewer ruins").
    Fewer,
    /// None of them ("no spires").
    Remove,
}

/// How the style or roof at `i` is meant, by the words before it; the indices of those words.
fn share_at(w: &[String], i: usize) -> (Share, Vec<usize>) {
    let mut took = Vec::new();
    let mut j = i;
    // Little words between: "remove the ruins", "a few ruins".
    while j > 0 && ["the", "a", "an", "of"].contains(&w[j - 1].as_str()) {
        j -= 1;
    }
    let Some(before) = j.checked_sub(1) else {
        return (Share::Only(1.0), took);
    };
    let x = w[before].as_str();
    let share = match x {
        "only" | "just" | "all" | "half" => Share::Only(1.0),
        "mostly" | "mainly" | "largely" => Share::Mostly,
        "no" | "without" | "remove" | "zero" | "none" => Share::Remove,
        "fewer" | "less" => Share::Fewer,
        "some" | "few" | "more" | "add" | "also" | "extra" | "plus" => Share::Add,
        "percent" => match w.get(before.wrapping_sub(1)).and_then(|n| one_number(n)) {
            Some(n) => {
                took.push(before - 1);
                Share::Only((n / 10.0).clamp(0.0, 10.0))
            }
            None => return (Share::Only(1.0), took),
        },
        _ => return (Share::Only(1.0), took),
    };
    took.extend(before..i);
    (share, took)
}

/// The weights a line gives a table (`now`: the weights it has): those named alone or by weight are the
/// only ones; then those added, made fewer or taken away. A table left with none gets the design back.
fn weights_for<C: Choice>(now: &[f32], said: &[(C, Share)]) -> Value {
    // "mostly pyramids" alone keeps the others: the pyramids get three times their weight together.
    let alone = said.len() == 1;
    let said: Vec<(C, Share)> = said
        .iter()
        .map(|(c, s)| match s {
            Share::Mostly if !alone => (*c, Share::Only(3.0)),
            _ => (*c, *s),
        })
        .collect();
    let said = said.as_slice();
    let only = said.iter().any(|(_, s)| matches!(s, Share::Only(_)));
    let mut w: Vec<f32> = if only {
        vec![0.0; now.len()]
    } else {
        now.to_vec()
    };
    let at = |c: C| C::ALL.iter().position(|o| *o == c).unwrap_or(0);
    for (c, s) in said {
        if let Share::Only(v) = s {
            w[at(*c)] = *v;
        }
    }
    for (c, s) in said {
        let i = at(*c);
        match s {
            Share::Add if w[i] == 0.0 => w[i] = (w.iter().sum::<f32>() / 2.0).max(0.5),
            Share::Add => w[i] = (w[i] * 2.0).min(10.0),
            Share::Fewer => w[i] /= 2.0,
            Share::Remove => w[i] = 0.0,
            Share::Mostly => {
                let others: f32 = w
                    .iter()
                    .enumerate()
                    .filter(|(k, _)| *k != i)
                    .map(|(_, v)| v)
                    .sum();
                w[i] = (others * 3.0).clamp(1.0, 10.0);
            }
            Share::Only(_) => {}
        }
    }
    if w.iter().all(|v| *v <= 0.0) {
        w[0] = 1.0;
    }
    Value::Object(
        C::ALL
            .iter()
            .zip(&w)
            .map(|(c, v)| (c.id().to_string(), dec((v * 1000.0).round() / 1000.0)))
            .collect(),
    )
}

/// A thing of the city's form a number is said of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Thing {
    Windows,
    Doors,
    Trees,
    Parks,
    Plazas,
    Benches,
    /// The buildings' footprint ("smaller buildings").
    Buildings,
}

/// The thing a word names.
fn thing(x: &str) -> Option<Thing> {
    Some(match x {
        "window" | "windows" => Thing::Windows,
        "door" | "doors" | "doorway" | "doorways" | "entrances" => Thing::Doors,
        "tree" | "trees" => Thing::Trees,
        "park" | "parks" | "garden" | "gardens" => Thing::Parks,
        "plaza" | "plazas" | "square" | "squares" => Thing::Plazas,
        "bench" | "benches" => Thing::Benches,
        "building" | "buildings" | "house" | "houses" => Thing::Buildings,
        _ => return None,
    })
}

/// What a word does to a number of the form: set it, times what it is, one more (0 becomes 1, else
/// double), or the design of an object.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Amount {
    Set(&'static str, f32),
    Times(&'static str, f32),
    More(&'static str),
    Design(&'static str),
}

/// What a word said of a thing does to the form's numbers (`sized`: the line speaks of size, for "normal").
fn amounts(t: Thing, x: &str, sized: bool) -> Vec<Amount> {
    use Amount::*;
    let none = ["no", "without", "zero", "none", "remove"].contains(&x);
    let count = |key: &'static str| -> Vec<Amount> {
        match x {
            _ if none => vec![Set(key, 0.0)],
            "fewer" | "less" => vec![Times(key, 0.5)],
            "few" => vec![Set(key, 0.3)],
            "more" | "extra" | "bigger" | "larger" => vec![More(key)],
            "smaller" => vec![Times(key, 0.5)],
            "many" | "lots" | "plenty" | "dense" | "thick" | "full" => vec![Set(key, 3.0)],
            "normal" | "natural" | "usual" | "default" => vec![Set(key, 1.0)],
            _ => Vec::new(),
        }
    };
    match t {
        Thing::Windows => {
            let (wd, ht) = ("windows.width", "windows.height");
            match x {
                _ if none => vec![Set("windows.share", 0.0)],
                "fewer" | "less" => vec![Times("windows.share", 0.5)],
                "few" => vec![Set("windows.share", 0.3)],
                "some" | "half" => vec![Set("windows.share", 0.5)],
                "more" | "many" | "lots" | "every" | "plenty" | "everywhere" => {
                    vec![Set("windows.share", 1.0)]
                }
                "huge" | "giant" | "gigantic" | "enormous" | "massive" | "colossal" => {
                    vec![Set(wd, 2.0), Set(ht, 2.0)]
                }
                "big" | "large" => vec![Set(wd, 1.5), Set(ht, 1.5)],
                "bigger" | "larger" => vec![Times(wd, 1.5), Times(ht, 1.5)],
                "small" | "little" => vec![Set(wd, 0.6), Set(ht, 0.6)],
                "smaller" => vec![Times(wd, 0.67), Times(ht, 0.67)],
                "tiny" | "mini" => vec![Set(wd, 0.35), Set(ht, 0.35)],
                "tall" | "high" => vec![Set(ht, 1.8)],
                "taller" | "higher" => vec![Times(ht, 1.5)],
                "wide" | "broad" => vec![Set(wd, 1.6)],
                "wider" | "broader" => vec![Times(wd, 1.5)],
                "narrow" | "thin" | "slim" => vec![Set(wd, 0.5)],
                "narrower" | "thinner" => vec![Times(wd, 0.67)],
                "short" | "low" => vec![Set(ht, 0.5)],
                "shorter" | "lower" => vec![Times(ht, 0.67)],
                "normal" | "natural" | "usual" | "default" | "original" => {
                    vec![Design("windows")]
                }
                _ => Vec::new(),
            }
        }
        Thing::Doors => match x {
            "wide" | "broad" | "big" | "large" => vec![Set("doors.width", 1.5)],
            "huge" | "giant" | "enormous" | "massive" => vec![Set("doors.width", 1.6)],
            "wider" | "bigger" | "larger" | "broader" => vec![Times("doors.width", 1.25)],
            "narrow" | "small" | "thin" | "little" | "tiny" => vec![Set("doors.width", 0.8)],
            "narrower" | "smaller" => vec![Times("doors.width", 0.85)],
            "normal" | "natural" | "usual" | "default" | "original" => vec![Design("doors")],
            _ => Vec::new(),
        },
        Thing::Trees => {
            let size = |v: f32| vec![Set("trees.size", v)];
            match x {
                "tiny" | "mini" => size(0.4),
                "small" | "little" | "short" => size(0.6),
                "big" | "large" | "tall" => size(2.0),
                "huge" => size(3.0),
                "giant" | "gigantic" => size(5.0),
                "enormous" | "colossal" | "titanic" | "massive" | "godzilla" => size(6.0),
                "bigger" | "larger" | "taller" => vec![Times("trees.size", 1.5)],
                "smaller" | "shorter" => vec![Times("trees.size", 0.67)],
                "normal" | "natural" | "usual" | "default" if sized => size(1.0),
                "normal" | "natural" | "usual" | "default" => vec![Design("trees")],
                _ => count("trees.count"),
            }
        }
        Thing::Parks => count("parks"),
        Thing::Plazas => count("plazas"),
        Thing::Benches => count("benches"),
        Thing::Buildings => match x {
            "small" | "little" => vec![Set("footprint", 0.6)],
            "smaller" => vec![Times("footprint", 0.75)],
            "tiny" | "mini" => vec![Set("footprint", 0.4)],
            "big" | "large" | "huge" | "giant" | "wide" => vec![Set("footprint", 1.0)],
            "bigger" | "larger" | "wider" => vec![Times("footprint", 1.3)],
            "normal" | "natural" | "usual" | "default" if sized => vec![Set("footprint", 1.0)],
            _ => Vec::new(),
        },
    }
}

/// A number of the form as it is now, by its place in the document ("windows.share", "footprint").
fn form_now(f: &CityForm, key: &str) -> f32 {
    match key {
        "windows.width" => f.window_width(),
        "windows.height" => f.window_height(),
        "windows.share" => f.window_share(),
        "doors.width" => f.door_width(),
        "trees.count" => f.tree_count(),
        "trees.size" => f.tree_size(),
        "footprint" => f.footprint(),
        "max_floors" => f.max_floors() as f32,
        "benches" => f.benches(),
        "parks" => f.parks(),
        "plazas" => f.plazas(),
        _ => 1.0,
    }
}

/// What the rules make of a wish about the city's form.
#[derive(Default)]
struct FormPatch {
    /// The `city.form` object.
    form: Map<String, Value>,
    /// Building settings (`towers`).
    settings: Map<String, Value>,
    /// The whole look as well ("normal city again": "natural").
    palette: Option<&'static str>,
}

impl FormPatch {
    /// Puts a number under its place ("windows.share" under `windows`).
    fn put(&mut self, key: &str, v: f32) {
        let v = dec((v * 1000.0).round() / 1000.0);
        match key.split_once('.') {
            Some((object, id)) => {
                let entry = self
                    .form
                    .entry(object.to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if !entry.is_object() {
                    *entry = Value::Object(Map::new());
                }
                if let Value::Object(map) = entry {
                    map.insert(id.into(), v);
                }
            }
            None => {
                self.form.insert(key.into(), v);
            }
        }
    }

    /// Carries out an amount on the form as it is.
    fn amount(&mut self, a: Amount, f: &CityForm) {
        match a {
            Amount::Set(key, v) => self.put(key, v),
            Amount::Times(key, by) => self.put(key, form_now(f, key) * by),
            Amount::More(key) => {
                let now = form_now(f, key);
                self.put(key, if now == 0.0 { 1.0 } else { now * 2.0 });
            }
            Amount::Design(object) => {
                self.form.insert(object.into(), "natural".into());
            }
        }
    }

    /// The patch, or None when nothing was wished.
    fn json(self) -> Option<Value> {
        let mut doc = Map::new();
        let mut city = Map::new();
        if let Some(p) = self.palette {
            city.insert("palette".into(), p.into());
        }
        if !self.form.is_empty() {
            city.insert("form".into(), Value::Object(self.form));
        }
        if !city.is_empty() {
            doc.insert("city".into(), Value::Object(city));
        }
        if !self.settings.is_empty() {
            doc.insert("settings".into(), Value::Object(self.settings));
        }
        (!doc.is_empty()).then_some(Value::Object(doc))
    }
}

/// The building settings that "normal city again" sets back with the form.
const CITY_KNOBS: [Knob; 8] = [
    Knob::BuildingHeight,
    Knob::BuildingDensity,
    Knob::Towers,
    Knob::Pits,
    Knob::PitDepth,
    Knob::Passages,
    Knob::Wings,
    Knob::Hills,
];

/// A wish about the city's form, read by the rules (see the module doc): building styles and roofs by
/// name, alone, by weight or mixed; windows, doors, the footprint, trees, parks, plazas and benches by an
/// amount; the most floors by a number; skyscrapers (more towers, 40 floors at least); "normal city again"
/// (form, building settings and look as designed). A line about creatures or people too is read part by part.
/// None: no word of the form (the other rules read it), or a remark ("the buildings are pyramids").
fn form_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    let kinds = tuning.kinds();
    let foreign = |p: &str| {
        words(p).iter().any(|x| {
            creature_word(x)
                || RIVAL.contains(&x.as_str())
                || STRANGER.contains(&x.as_str())
                || ["eye", "eyes", "fur"].contains(&x.as_str())
                || kinds.iter().any(|k| k.name == *x || k.plural() == *x)
        })
    };
    if !foreign(line) {
        return form_one(line, tuning);
    }
    // Parts about the form read here, the others by the other rules ("add giant spiders and giant trees").
    let mut parts: Vec<String> = vec![String::new()];
    for token in line.split_whitespace() {
        let bare = token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if ["and", "then", "plus"].contains(&bare.as_str()) {
            parts.push(String::new());
            continue;
        }
        let last = parts.last_mut().expect("one part at least");
        last.push(' ');
        last.push_str(token.trim_end_matches([',', ';']));
        if token.ends_with([',', ';']) {
            parts.push(String::new());
        }
    }
    parts.retain(|p| p.chars().any(char::is_alphanumeric));
    let mine: Vec<Option<Reading>> = parts
        .iter()
        .map(|p| (!foreign(p)).then(|| form_one(p, tuning)).flatten())
        .collect();
    // No part about the form alone: the other rules read the line (and a part of it never comes back here).
    if mine.iter().all(Option::is_none) {
        return None;
    }
    let mut reading = Reading {
        whole: true,
        ..Reading::default()
    };
    for (part, one) in parts.iter().zip(mine) {
        let one = one.unwrap_or_else(|| read_rules(part, tuning));
        reading.whole &= one.whole && !one.commands.is_empty();
        reading.commands.extend(one.commands);
        reading.rest.extend(one.rest);
    }
    Some(reading)
}

/// `form_wish` of a line without creatures or people.
fn form_one(line: &str, tuning: &Tuning) -> Option<Reading> {
    let form = &tuning.form;
    let w = look_words(line);
    let n = w.len();
    let is = |i: usize, list: &[&str]| w.get(i).is_some_and(|x| list.contains(&x.as_str()));
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let mut used = vec![false; n];
    let mut out = FormPatch::default();
    let mut styles: Vec<(Style, Share)> = Vec::new();
    let mut roofs: Vec<(Roof, Share)> = Vec::new();
    // Where a style was named as the thing itself ("red pyramids": the look's words are said of it).
    let mut subject: Option<usize> = None;
    let colored = w.iter().any(|x| look_word(x) && look_noun(x).is_none());

    // "normal city again": the form, the building settings and the look as designed; "normal city form"
    // without the look. "normal city look" is the look's alone (`city_wish`).
    if (has(&NATURAL) || has(&["reset", "restore"]))
        && has(&CITY_WORDS)
        && !has(&LOOKS)
        && !w
            .iter()
            .any(|x| look_word(x) && !CITY_WORDS.contains(&x.as_str()))
    {
        let only_form = has(&["form", "forms", "shape", "shapes", "buildings", "layout"]);
        let Value::Object(design) = CityForm::default().json(true) else {
            return None;
        };
        out.form = design;
        for k in CITY_KNOBS {
            out.settings.insert(k.id().into(), dec(k.default_value()));
        }
        if !only_form {
            out.palette = Some("natural");
        }
        return Some(Reading {
            commands: vec![Command::Patch(out.json()?)],
            whole: true,
            rest: Vec::new(),
        });
    }

    let building_near = |i: usize| {
        is(i + 1, &BUILDINGS) || (i > 0 && is(i - 1, &BUILDINGS)) || is(i + 1, &["skyscrapers"])
    };
    let roof_near = |i: usize| {
        (i + 1..(i + 3).min(n)).any(|j| is(j, &ROOF_NOUNS))
            || (i.saturating_sub(2)..i).any(|j| is(j, &ROOF_NOUNS))
    };
    for i in 0..n {
        let x = w[i].as_str();
        // "no parapets": open roofs.
        if ["parapet", "parapets"].contains(&x) {
            let (share, took) = share_at(&w, i);
            let roof = if share == Share::Remove {
                Roof::Open
            } else {
                Roof::Flat
            };
            roofs.push((roof, Share::Only(1.0)));
            for j in took.into_iter().chain([i]) {
                used[j] = true;
            }
            continue;
        }
        let roof = ROOF_WORDS
            .iter()
            .find(|(_, strong, weak)| strong.contains(&x) || (weak.contains(&x) && roof_near(i)));
        let style = STYLE_WORDS.iter().find(|(_, strong, weak)| {
            strong.contains(&x) || (weak.contains(&x) && building_near(i))
        });
        if let Some((r, _, _)) = roof {
            let (share, took) = share_at(&w, i);
            roofs.push((*r, share));
            for j in took.into_iter().chain([i]) {
                used[j] = true;
            }
            // The roofs it is said of ("pointed roofs", "spires on the roofs") are its, so a colour of the
            // line goes to the buildings ("red pyramids with pointed roofs"); "flat red roofs" keeps them.
            let little = ["on", "the", "with", "of", "their", "its", "a", "all", "top"];
            let ahead = (i + 1..(i + 4).min(n))
                .take_while(|j| is(*j, &ROOF_NOUNS) || is(*j, &little))
                .find(|j| is(*j, &ROOF_NOUNS));
            let behind = (i.saturating_sub(3)..i)
                .rev()
                .take_while(|j| is(*j, &ROOF_NOUNS) || is(*j, &little))
                .find(|j| is(*j, &ROOF_NOUNS));
            for j in ahead.into_iter().chain(behind) {
                used[j] = true;
            }
        } else if let Some((s, strong, _)) = style {
            // "make the pyramids red": the pyramids are the buildings the colour is said of.
            if i > 0 && is(i - 1, &["the"]) && colored && !has(&MIX) {
                continue;
            }
            let (share, took) = share_at(&w, i);
            styles.push((*s, share));
            for j in took.into_iter().chain([i]) {
                used[j] = true;
            }
            // "tall skinny buildings": a slender building is tall.
            if *s == Style::Slender && i > 0 && is(i - 1, &["tall", "taller", "high", "higher"]) {
                used[i - 1] = true;
            }
            if strong.contains(&x) && !matches!(x, "ruined" | "derelict" | "wrecked") {
                subject.get_or_insert(i);
            }
        }
    }

    // Every style or roof mixed: "mix all building styles", "mixed roofs", "every kind of roof".
    let sorts_after = |i: usize| {
        is(i + 1, &SORTS)
            || ((is(i + 1, &["building", "roof"]) || is(i + 1, &["of"])) && is(i + 2, &SORTS))
    };
    // "a variety of colours" is the look's.
    let mixed = (has(&MIX)
        || (0..n).any(|i| is(i, &["all", "every", "each", "different"]) && sorts_after(i)))
        && !has(&LOOKS)
        && (!colored || has(&SORTS));
    if mixed {
        let about_roofs = has(&ROOF_NOUNS);
        let about_styles = has(&BUILDINGS) || has(&["building", "style", "styles"]) || !about_roofs;
        if about_styles || about_roofs {
            for (i, x) in w.iter().enumerate() {
                if MIX.contains(&x.as_str())
                    || SORTS.contains(&x.as_str())
                    || (["all", "every", "each", "different"].contains(&x.as_str())
                        && sorts_after(i))
                {
                    used[i] = true;
                }
            }
            if about_styles {
                styles.clear();
                out.form.insert("styles".into(), "mixed".into());
            }
            if about_roofs {
                roofs.clear();
                out.form.insert("roofs".into(), "mixed".into());
            }
        }
    }

    // "normal buildings again": the styles and the roofs; "normal roofs": the roofs. The look reads the same
    // words ("normal buildings" also gives the walls their colours back).
    if has(&NATURAL) && !mixed {
        let sorted = has(&["style", "styles"]);
        if has(&["building", "buildings", "house", "houses", "architecture"]) && styles.is_empty() {
            out.form.insert("styles".into(), "natural".into());
            if !sorted {
                out.form.insert("roofs".into(), "natural".into());
            }
        }
        if has(&ROOF_NOUNS) && roofs.is_empty() {
            out.form.insert("roofs".into(), "natural".into());
        }
    }

    // The most floors: "sixty floors", "60 floor skyscrapers", "max floors 30", "floors up to 40".
    let mut floors: Option<f32> = None;
    for i in 0..n {
        if !is(i, &FLOOR_WORDS) {
            continue;
        }
        let before = (i > 0 && !is(i.wrapping_sub(2), &["times"]))
            .then(|| one_number(&w[i - 1]))
            .flatten();
        let after = (i + 1..(i + 4).min(n))
            .find_map(|j| one_number(&w[j]).map(|v| (j, v)))
            .filter(|_| has(&["max", "most", "maximum", "highest", "top", "up"]));
        let found = before.map(|v| (i - 1, v)).or(after);
        if let Some((at, v)) = found {
            floors = Some(v);
            used[i] = true;
            used[at] = true;
            for (j, x) in w.iter().enumerate() {
                if ["max", "most", "maximum", "highest", "top", "up", "to"].contains(&x.as_str()) {
                    used[j] = true;
                }
            }
        }
    }

    // Skyscrapers: more towers and taller ones; "more skyscrapers" and the like stay the towers' setting.
    let amounts_said = has(&UP[..2])
        || has(&DOWN[..3])
        || has(&["double", "half", "triple", "times", "no", "normal", "zero"]);
    for i in 0..n {
        if !is(i, &["skyscraper", "skyscrapers", "highrise", "highrises"]) {
            continue;
        }
        if (i > 0 && is(i - 1, &["the"]) && colored) || amounts_said {
            continue;
        }
        let everywhere = has(&["everywhere", "only", "all"]) || is(i.wrapping_sub(1), &["of"]);
        // 60-floor towers on most blocks cost frame rate: three times the towers at most.
        let towers = if everywhere { 3.0 } else { 2.0 };
        out.settings.insert(
            Knob::Towers.id().into(),
            dec(tuning.get(Knob::Towers).max(towers)),
        );
        floors = Some(floors.unwrap_or((form.max_floors() as f32).max(40.0)));
        used[i] = true;
        subject.get_or_insert(i);
        for (j, x) in w.iter().enumerate() {
            if ["everywhere", "only", "all"].contains(&x.as_str()) {
                used[j] = true;
            }
        }
    }
    if let Some(v) = floors {
        out.put("max_floors", v);
    }

    // A forest: many trees in more parks ("a forest", "turn the city into a forest").
    if !colored || has(&["giant", "tiny"]) {
        for (x, used) in w.iter().zip(used.iter_mut()) {
            if ["forest", "forests", "woods", "woodland", "woodlands"].contains(&x.as_str()) {
                out.put("trees.count", 4.0);
                out.put("parks", form.parks().max(3.0));
                *used = true;
            }
        }
    }

    // Windows, doors, trees, parks, plazas, benches and the buildings' footprint by the words around them;
    // the words of a glow are the look's ("make the buildings glow a little", "glow less").
    let mut glows = vec![false; n];
    for i in 0..n {
        if GLOW.contains(&w[i].as_str()) && !glow_stick(&w, i) {
            for j in glow_at(&w, i).1 {
                glows[j] = true;
            }
        }
    }
    // A factor before an amount ("three times more trees", "twice as big", "half as many"): the word it
    // stands before, the factor and its words.
    let factor_at = |j: usize| -> Option<(f32, Vec<usize>)> {
        let as_ = j > 0 && is(j - 1, &["as", "so"]);
        let k = if as_ { j - 1 } else { j };
        let f = |at: usize| match w.get(at).map(String::as_str) {
            Some("twice" | "double") => Some(2.0),
            Some("triple" | "thrice") => Some(3.0),
            Some("half") => Some(0.5),
            _ => None,
        };
        if k > 0
            && let Some(v) = f(k - 1)
        {
            return Some((v, (k - 1..j).collect()));
        }
        if k > 1
            && is(k - 1, &["times"])
            && let Some(v) = one_number(&w[k - 2]).filter(|v| *v > 0.0)
        {
            return Some((v, (k - 2..j).collect()));
        }
        None
    };
    let sized = has(&["size", "sized"]);
    let stop = |j: usize| {
        is(j, &[",", "and", "or", "but"])
            || thing(&w[j]).is_some()
            || is(j, &ROOF_NOUNS)
            || STYLE_WORDS.iter().any(|s| s.1.contains(&w[j].as_str()))
    };
    for i in 0..n {
        let (Some(t), false) = (thing(&w[i]), used[i]) else {
            continue;
        };
        let mut said = Vec::new();
        // Before: "no windows", "lots of trees", "very big windows"; after: "make the windows huge".
        let mut j = i;
        while j > 0 && i - j < 4 {
            j -= 1;
            if stop(j) {
                break;
            }
            said.push(j);
        }
        for j in i + 1..(i + 4).min(n) {
            if stop(j) {
                break;
            }
            said.push(j);
        }
        let mut found = false;
        for j in said {
            if used[j] || glows[j] {
                continue;
            }
            let a = amounts(t, &w[j], sized);
            if a.is_empty() {
                continue;
            }
            // "three times more trees": the factor instead of the word's own step.
            let by = factor_at(j);
            for a in a {
                let a = match (a, &by) {
                    (Amount::More(key), Some((f, _))) => Amount::Times(key, *f),
                    (Amount::Times(key, s), Some((f, _))) => {
                        Amount::Times(key, if s >= 1.0 { *f } else { 1.0 / f })
                    }
                    (Amount::Set(key, v), Some((f, _))) if v > 0.0 && key != "windows.share" => {
                        Amount::Times(key, if v >= 1.0 { *f } else { 1.0 / f })
                    }
                    (a, _) => a,
                };
                out.amount(a, form);
            }
            used[j] = true;
            for k in by.map(|b| b.1).unwrap_or_default() {
                used[k] = true;
            }
            found = true;
        }
        if found {
            used[i] = true;
            for (j, x) in w.iter().enumerate() {
                if (VERY.contains(&x.as_str()) || x == "lots" || x == "size" || x == "sized")
                    && !used[j]
                {
                    used[j] = true;
                }
            }
        }
    }
    if has(&["windowless"]) {
        out.put("windows.share", 0.0);
        for (j, x) in w.iter().enumerate() {
            if x == "windowless" {
                used[j] = true;
            }
        }
    }

    if !styles.is_empty() {
        out.form
            .insert("styles".into(), weights_for(&form.styles, &styles));
    }
    if !roofs.is_empty() {
        out.form
            .insert("roofs".into(), weights_for(&form.roofs, &roofs));
    }
    if out.form.is_empty() && out.settings.is_empty() {
        return None;
    }

    // A wish needs a command word, or is nothing but what it asks for ("pyramid city", "giant trees").
    let verbal = polite(&w)
        || w.iter().any(|x| {
            TRIGGERS.contains(&x.as_str())
                || VERBS.contains(&x.as_str())
                || LOOK_VERBS.contains(&x.as_str())
                || FORM_VERBS.contains(&x.as_str())
        });
    let neutral = |x: &str| {
        x == ","
            || FILL.contains(&x)
            || GLUE.contains(&x)
            || LEAD.contains(&x)
            || OPENERS.contains(&x)
            || ARTICLES.contains(&x)
            || LOOK_VERBS.contains(&x)
            || FORM_VERBS.contains(&x)
            || BUILDINGS.contains(&x)
            || CITY_WORDS.contains(&x)
            || ROOF_NOUNS.contains(&x)
            || FORM_GLUE.contains(&x)
            || SORTS.contains(&x)
            || NATURAL.contains(&x)
    };
    let remark = (0..n).any(|i| is(i, &REMARKS) && !(i > 0 && is(i - 1, &["would", "d"])));
    let bare = !remark && (0..n).all(|i| used[i] || neutral(&w[i]) || look_word(&w[i]));
    if !verbal && !bare {
        return None;
    }
    let nothing = || {
        Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: w
                .iter()
                .filter(|x| *x != "," && !FILL.contains(&x.as_str()))
                .cloned()
                .collect(),
        })
    };
    // A verb the form does not know first ("destroy the pyramids"), or a "not": nothing of it is done.
    let first = w.iter().find(|x| {
        let x = x.as_str();
        !(OPENERS.contains(&x) || LEAD.contains(&x) || ARTICLES.contains(&x) || x == ",")
    });
    if first.is_some_and(|x| {
        (TRIGGERS.contains(&x.as_str()) || VERBS.contains(&x.as_str()))
            && !LOOK_VERBS.contains(&x.as_str())
            && !FORM_VERBS.contains(&x.as_str())
            && !["more", "less", "fewer", "no", "half", "double"].contains(&x.as_str())
    }) || has(&NEGATIONS)
    {
        return nothing();
    }

    let mut reading = Reading {
        commands: vec![Command::Patch(out.json()?)],
        whole: true,
        rest: Vec::new(),
    };
    // What is left: the look ("red pyramids" reads "red city"), else a setting of the city ("taller
    // pyramids"), else not understood.
    let left: Vec<usize> = (0..n).filter(|i| !used[*i]).collect();
    let looks = left
        .iter()
        .any(|i| look_word(&w[*i]) && look_noun(&w[*i]).is_none())
        || (has(&NATURAL)
            && left
                .iter()
                .any(|i| look_noun(&w[*i]).is_some() || CITY_WORDS.contains(&w[*i].as_str())));
    let others: Vec<String> = left
        .iter()
        .filter(|i| !neutral(&w[**i]) && !look_word(&w[**i]))
        .map(|i| w[*i].clone())
        .collect();
    if looks {
        let named = left
            .iter()
            .any(|i| look_noun(&w[*i]).is_some() || CITY_WORDS.contains(&w[*i].as_str()));
        let mut text: Vec<&str> = Vec::new();
        for i in 0..n {
            if Some(i) == subject && !named {
                text.push("city");
            } else if !used[i] && !FORM_GLUE.contains(&w[i].as_str()) {
                text.push(&w[i]);
            }
        }
        match city_wish(&text.join(" ").replace(" , ", ", "), tuning) {
            Some(look) => {
                reading.whole &= look.whole;
                reading.commands.extend(look.commands);
                reading.rest.extend(look.rest);
            }
            None => {
                reading.whole = false;
                reading.rest.extend(
                    left.iter()
                        .filter(|i| look_word(&w[**i]) && look_noun(&w[**i]).is_none())
                        .map(|i| w[*i].clone()),
                );
                reading.rest.extend(others);
            }
        }
    } else if !others.is_empty() {
        let other = read_rules(&others.join(" "), tuning);
        if other.whole && !other.commands.is_empty() {
            reading.commands.extend(other.commands);
        } else {
            reading.whole = false;
            reading.rest.extend(others);
        }
    }
    Some(reading)
}

/// What the rules make of a line in the game as it is: a saved game; nothing for a question (`asks`) or a
/// line that says how things are (`states`); else its wishes (`read_one`), each part of a line with several
/// (`clauses`) read in the game as the parts before leave it, so "add giant spiders and make the dogs tiny"
/// changes the dogs alone; a part that only says who stays (`spares`) asks nothing, nor does a remark that
/// leads the line ("I'm bored, more dogs").
///
/// Every part of a line is carried out only for the thing it is about (`subject_of`): a part that leans on
/// the part before it ("and the stairs too", "make them glow", "taller") is spelled out and read as a line
/// of its own (`leaning`), never as said and never by another thing's rules. No part is lost
/// (`nothing_lost`), a part the reading left out does its wish or is named (`every_part_does`), and a
/// remark is no wish wherever it stands: one that leads the line (`after_remark`) or comes after a wish
/// (`without_remarks`). Things of different realms listed before one wish share it (`shared_subject`: "make
/// me and the dogs faster"). A wish read to nothing at all is not read whole, so the agent gets it.
pub(crate) fn read(line: &str, tuning: &Tuning) -> Reading {
    let mut reading = read_said(line, tuning);
    if reading.whole && reading.commands.is_empty() && wish_like(line) {
        reading.whole = false;
    }
    reading
}

/// A list of things that one wish is said of, before it ("make me and the dogs faster", "give the
/// strangers and me more health", "make me, the strangers and the dogs faster"): the line with the wish said
/// of each thing as a part of its own ("make me faster and make the dogs faster"), so the rules of each
/// thing read its part and none is lost. The first part is a verb and a thing, the parts between only a
/// thing, the last a thing and the wish with no verb of its own; the first part alone asks nothing ("make
/// me"). None for any other line, and when every
/// thing is creatures (the creatures' rules read their lists: "make the dogs and the spiders purple").
fn shared_subject(line: &str, tuning: &Tuning) -> Option<String> {
    let kinds = tuning.kinds();
    let spans = cuts(line);
    let (last, heads) = spans.split_last()?;
    if heads.is_empty() {
        return None;
    }
    let tail = words(&line[last.0..last.1]);
    let end = subject_of(&tail, kinds).filter(|s| s.at.0 == 0 && s.at.1 < tail.len())?;
    if elliptic(&tail, kinds) || tail.iter().any(|x| strong(x)) {
        return None;
    }
    let wish = &tail[end.at.1..];
    let mut verb: Vec<String> = Vec::new();
    let mut things: Vec<Vec<String>> = Vec::new();
    let mut realms = vec![end.realms.clone()];
    for (i, &(from, to)) in heads.iter().enumerate() {
        let w = words(&line[from..to]);
        let s = subject_of(&w, kinds).filter(|s| s.at.1 == w.len())?;
        let before = &w[..s.at.0];
        if i == 0 {
            let lead = |x: &String| {
                strong(x) || OPENERS.contains(&x.as_str()) || LEAD.contains(&x.as_str())
            };
            if !before.iter().all(lead) || !before.iter().any(|x| strong(x)) {
                return None;
            }
            verb = before.to_vec();
        } else if !before.is_empty() {
            return None;
        }
        realms.push(s.realms.clone());
        things.push(w[s.at.0..].to_vec());
    }
    things.push(tail[..end.at.1].to_vec());
    if realms.iter().all(|r| r.as_slice() == [Realm::Creatures]) {
        return None;
    }
    // The first part is no wish of its own ("make me"; "heal me and hunter mode" is two wishes).
    if !read_line(&line[heads[0].0..heads[0].1], tuning)
        .commands
        .is_empty()
    {
        return None;
    }
    let parts: Vec<String> = things
        .iter()
        .map(|thing| [&verb[..], &thing[..], wish].concat().join(" "))
        .collect();
    Some(parts.join(" and "))
}

/// `read` before its last check: what the rules make of a line.
fn read_said(line: &str, tuning: &Tuning) -> Reading {
    let line = after_no(line);
    // A weapon made by name is one part, whatever it lists ("... with explosive bullets and three barrels").
    if !asks(line)
        && let Some(reading) = weapon_rules::created(line, tuning)
    {
        return reading;
    }
    if !asks(line)
        && let Some(each) = shared_subject(line, tuning)
    {
        return read(&each, tuning);
    }
    let spans = cuts(line);
    let kinds = tuning.kinds();
    let too: Vec<bool> = spans
        .iter()
        .map(|&(from, to)| elliptic(&words(&line[from..to]), kinds))
        .collect();
    // A line with a "too" part keeps its remarks: the part may lean on one (`leaning`).
    if !asks(line)
        && !too.contains(&true)
        && let Some(wish) = after_remark(line, tuning).or_else(|| without_remarks(line))
    {
        return read(&wish, tuning);
    }
    if let Some(reading) = leaning(line, tuning, true) {
        return reading;
    }
    // A "too" part `leaning` did not spell out never reaches the other rules as said: it is named.
    if asks(line) || spans.len() < 2 || !too.contains(&true) {
        return whole_line(line, tuning);
    }
    let mut rest = Vec::new();
    let mut kept = Vec::new();
    for (&(from, to), &too) in spans.iter().zip(&too) {
        if too {
            rest.extend(unread(&line[from..to]));
        } else {
            kept.push(&line[from..to]);
        }
    }
    let mut reading = whole_line(&kept.join(" and "), tuning);
    // After a remark it is part of the remark ("the buildings are too red and the stairs too").
    if states(line) && reading.commands.is_empty() {
        return reading;
    }
    reading.whole = false;
    for x in rest {
        if !reading.rest.contains(&x) {
            reading.rest.push(x);
        }
    }
    reading
}

/// What the rules make of a piece of a line, no part lost (`nothing_lost`): `read` without the check of the
/// parts that leave something out, for the pieces the look's and the form's rules hand on (their words
/// taken there are no part of their own).
fn read_rules(line: &str, tuning: &Tuning) -> Reading {
    let line = after_no(line);
    if !asks(line)
        && let Some(wish) = after_remark(line, tuning).or_else(|| without_remarks(line))
    {
        return read_rules(&wish, tuning);
    }
    let reading = read_line(line, tuning);
    nothing_lost(line, tuning, reading)
}

/// The content words of a part of a line (no little words): what the watch names when nobody reads it.
fn content(part: &str) -> Vec<String> {
    words(part)
        .into_iter()
        .filter(|x| !FILL.contains(&x.as_str()))
        .collect()
}

/// Words of what a part asks about that are little words elsewhere ("their colour too", "their bite too").
const ASKED: [&str; 4] = ["colour", "color", "bite", "bites"];

/// The words the watch names for a part it did not carry out: its content words with the words of what it
/// asks about that are little words elsewhere ("their colour too": "their colour"), or with none the thing
/// it names ("and me too": "me").
fn unread(part: &str) -> Vec<String> {
    let named: Vec<String> = words(part)
        .into_iter()
        .filter(|x| !FILL.contains(&x.as_str()) || ASKED.contains(&x.as_str()))
        .collect();
    if !named.is_empty() {
        return named;
    }
    words(part)
        .into_iter()
        .filter(|x| {
            ![
                "and", "then", "plus", "too", "also", "likewise", "as", "well",
            ]
            .contains(&x.as_str())
                && !ARTICLES.contains(&x.as_str())
        })
        .collect()
}

/// Where the parts of a line stand, as said: cut at "and", "then", "plus" and after a comma or semicolon,
/// without the joining words; the "and" of a number ("one hundred and ten") is no cut.
fn cuts(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for (i, token) in tokens.iter().enumerate() {
        let at = token.as_ptr() as usize - line.as_ptr() as usize;
        let bare = token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if number_and(&tokens, i) {
            continue;
        }
        if ["and", "then", "plus"].contains(&bare.as_str()) {
            out.push((start, at));
            start = at + token.len();
        } else if token.ends_with([',', ';']) {
            out.push((start, at + token.len() - 1));
            start = at + token.len();
        }
    }
    out.push((start, line.len()));
    out.retain(|(from, to)| line[*from..*to].chars().any(char::is_alphanumeric));
    out
}

/// Whether the token at `i` is the "and" inside a number ("one hundred and ten"), no cut between parts.
fn number_and(tokens: &[&str], i: usize) -> bool {
    let bare = |i: usize| {
        tokens.get(i).map_or(String::new(), |t| {
            t.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
    };
    bare(i) == "and"
        && i > 0
        && ["hundred", "thousand"].contains(&bare(i - 1).as_str())
        && !tokens[i - 1].ends_with([',', ';'])
        && one_number(&bare(i + 1)).is_some_and(|n| n < 100.0)
}

/// Whether a word is a command word of the player's own (not one that also stands in statements).
fn strong(x: &str) -> bool {
    (TRIGGERS.contains(&x) || VERBS.contains(&x) || LOOK_VERBS.contains(&x)) && !WEAK.contains(&x)
}

/// Whether a part of a line points back at something another part names: "them", "they", "their",
/// "those", or "it" that is no clock or palette ("make them purple", "make it blue"; not "make it night",
/// "make it a desert").
fn points_back(part: &str) -> bool {
    let w = words(part);
    (0..w.len()).any(|i| match w[i].as_str() {
        "them" | "they" | "their" | "theirs" | "those" | "these" => true,
        "it" | "its" => !w.get(i + 1).is_some_and(|x| {
            ["a", "an"].contains(&x.as_str())
                || when_at(&w, i + 1).is_some()
                || SKY_WORDS.contains(&x.as_str())
                // The weather ("make it rain", "let it snow").
                || [
                    "rain", "snow", "storm", "pour", "thunder", "hail", "drizzle", "sunny", "cloudy",
                    "windy", "rainy", "snowy", "stormy",
                ]
                .contains(&x.as_str())
        }),
        _ => false,
    })
}

/// The parts of a line (`cuts`), each a wish to read by itself: a part with no verb of its own gets the
/// verb the part before starts with, and its "me" ("make it night and the dogs faster": "make the dogs
/// faster"; "give me two pets and five artifacts": "give me five artifacts"; "keep the spiders and the
/// bears": "keep the bears").
fn segments(line: &str) -> Vec<String> {
    let verbal = |x: &str| strong(x) || KEEP.contains(&x) || x == "leave";
    let mut out: Vec<String> = Vec::new();
    for (from, to) in cuts(line) {
        let text = line[from..to].trim();
        let w = words(text);
        let own = w
            .iter()
            .any(|x| verbal(x) || WEAK.contains(&x.as_str()) || x == "stay");
        // The verb the part before starts with.
        let verb = out.last().and_then(|last| {
            let v = words(last);
            let at = v
                .iter()
                .position(|x| !(OPENERS.contains(&x.as_str()) || LEAD.contains(&x.as_str())))
                .filter(|at| verbal(&v[*at]))?;
            let me = v.get(at + 1).filter(|x| *x == "me");
            Some(me.map_or(v[at].clone(), |me| format!("{} {me}", v[at])))
        });
        out.push(match verb {
            Some(verb) if !own => format!("{verb} {text}"),
            _ => text.to_string(),
        });
    }
    out
}

/// A line that starts with a remark about a thing and goes on with a wish of the player's own (a command
/// word): the wish alone, its "them" / "it" said as the thing ("the buildings are too red, make them blue":
/// "make the buildings blue"; "the dogs are too big, make them small"). A remark says how things are, so
/// nothing of it is read: what it complains of is no value. A remark that names no thing leaves the wish as
/// said when that points at nothing and is read whole alone ("I love the snow, make it snow"). None for any other line ("I have no
/// pets, give me two" keeps its pets).
fn after_remark(line: &str, tuning: &Tuning) -> Option<String> {
    let parts = cuts(line);
    let [first, second, ..] = parts.as_slice() else {
        return None;
    };
    let head = &line[first.0..first.1];
    if !states(head) || side_wish(head, tuning).is_some() {
        return None;
    }
    let tail = &line[second.0..];
    if !words(tail).iter().any(|x| strong(x)) {
        return None;
    }
    // A remark of the player's about itself ("I love the snow", "I'm bored") leaves the wish as it is, when
    // the wish points at nothing and is read whole without it ("give me two" after "I have no pets" is not).
    let Some(subject) = remark_subject(head) else {
        let w = words(head);
        let own = w
            .iter()
            .find(|x| !OPENERS.contains(&x.as_str()))
            .is_some_and(|x| ["i", "we"].contains(&x.as_str()));
        if !own || points_back(tail) {
            return None;
        }
        let alone = read(tail, tuning);
        return (alone.whole && !alone.commands.is_empty()).then(|| tail.to_string());
    };
    Some(as_said(tail, &subject))
}

/// The thing a remark says how it is ("the buildings are too red": "the buildings"); None when it names
/// no thing of the game ("I am bored", "they are too red", "it is too dark").
fn remark_subject(head: &str) -> Option<String> {
    /// The verbs a remark says how its thing is with.
    const SAYS: [&str; 24] = [
        "is", "are", "was", "were", "seem", "seems", "look", "looks", "glow", "glows", "have",
        "has", "got", "get", "gets", "run", "runs", "move", "moves", "bite", "bites", "feel",
        "feels", "s",
    ];
    /// Subjects that name no thing of the game.
    const NO_THING: [&str; 13] = [
        "i",
        "we",
        "you",
        "it",
        "this",
        "that",
        "there",
        "here",
        "everything",
        "they",
        "he",
        "she",
        "m",
    ];
    let w = words(head);
    let start = w.iter().position(|x| !OPENERS.contains(&x.as_str()))?;
    let verb = (start..w.len()).find(|i| SAYS.contains(&w[*i].as_str()))?;
    let subject = &w[start..verb];
    // A possessive alone names no thing ("their glow too": what the part before names).
    let possessive = |x: &String| {
        ARTICLES.contains(&x.as_str()) || ["their", "its", "his", "her"].contains(&x.as_str())
    };
    if subject.is_empty()
        || subject.iter().any(|x| NO_THING.contains(&x.as_str()))
        || subject.iter().all(possessive)
    {
        return None;
    }
    Some(subject.join(" "))
}

/// A part of a line with its "them" / "they" / "it" said as the thing a remark before it names ("make them
/// blue" after "the buildings are too red": "make the buildings blue").
fn as_said(tail: &str, subject: &str) -> String {
    let tokens: Vec<&str> = tail.split_whitespace().collect();
    let bare = |t: &str| {
        t.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let out: Vec<String> = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let b = bare(t);
            let back = ["them", "they"].contains(&b.as_str())
                || (b == "it" && points_back(&tokens[i..(i + 2).min(tokens.len())].join(" ")));
            if back {
                t.to_lowercase().replace(&b, subject)
            } else {
                t.to_string()
            }
        })
        .collect();
    out.join(" ")
}

/// What a reading does to a game: its changes of the document are carried out, and what it does besides
/// (a clock jump, a spawn, a heal...; not what the watch only says) is told by kind ("Time", "Act Spawn").
fn carry_on(cmds: &[Command], p: &mut Parts) -> Vec<String> {
    let mut acts = Vec::new();
    for cmd in cmds {
        match cmd {
            Command::Patch(doc) => {
                game::apply(doc, p);
            }
            Command::Tune(k, c) => p.tuning.set(*k, changed(*k, p.tuning.get(*k), *c)),
            Command::Species(s) => p.tuning.set_species(*s),
            Command::CreatureColor(c) => p.tuning.paint_creatures(c.map(|c| c.1)),
            Command::EyeColor(c) => p.tuning.paint_eyes(c.map(|c| c.1)),
            Command::Say(_) => {}
            Command::Act(a) => acts.push(format!("Act {}", kind_of(&format!("{a:?}")))),
            other => acts.push(kind_of(&format!("{other:?}"))),
        }
    }
    acts
}

/// The name a command's debug text starts with ("Time(\"night\", 0.0)": "Time").
fn kind_of(text: &str) -> String {
    text.chars().take_while(|c| c.is_alphanumeric()).collect()
}

/// The places of a document (JSON pointers) where two of its states differ.
fn differ(a: &Value, b: &Value, at: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                let null = Value::Null;
                let (p, q) = (x.get(key).unwrap_or(&null), y.get(key).unwrap_or(&null));
                differ(p, q, &format!("{at}/{key}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            let null = Value::Null;
            for i in 0..x.len().max(y.len()) {
                differ(
                    x.get(i).unwrap_or(&null),
                    y.get(i).unwrap_or(&null),
                    &format!("{at}/{i}"),
                    out,
                );
            }
        }
        _ if a != b => out.push(at.to_string()),
        _ => {}
    }
}

/// The reading of a line with no part lost. A part (`segments`) that the rules read whole by itself and
/// that points back at nothing is a wish of its own; when the reading of the whole line does none of what
/// such a part does (no place of the game it changes, nothing of the kind it does now), the line is read
/// part by part instead, each in the game the parts before leave: all of it when every part is read whole
/// by itself ("make it night and the dogs faster"), else the parts read whole are done and the words of the
/// others named (`rest`), so the line goes to the agent or the watch names them.
fn nothing_lost(line: &str, tuning: &Tuning, reading: Reading) -> Reading {
    // A question or a remark asks nothing, whatever its parts say; a game operation or a reset is all a line
    // does.
    if asks(line)
        || (states(line) && side_wish(line, tuning).is_none())
        || reading
            .commands
            .iter()
            .any(|c| matches!(c, Command::Game(_) | Command::ResetAll))
    {
        return reading;
    }
    let parts = segments(line);
    if parts.len() < 2 {
        return reading;
    }
    // The game as a document; the fine parameters are statics no reading changes here.
    let state = |game: &mut Tuning| {
        let mut look = TreeLook::default();
        let mut doc = game::document(
            &Parts {
                tuning: game,
                look: &mut look,
            },
            true,
        );
        if let Some(doc) = doc.as_object_mut() {
            doc.remove("params");
        }
        doc
    };
    let mut game = tuning.clone();
    let start = state(&mut game);
    // What the line's reading does.
    let mut whole_game = tuning.clone();
    let mut look = TreeLook::default();
    let acts = carry_on(
        &reading.commands,
        &mut Parts {
            tuning: &mut whole_game,
            look: &mut look,
        },
    );
    let end = state(&mut whole_game);
    // Each part by itself, in the game the parts read whole before it leave.
    let mut lost = false;
    let mut each: Vec<(Reading, bool, String)> = Vec::new();
    let listed = listed(&parts);
    let spans = cuts(line);
    let aligned = spans.len() == parts.len();
    for (i, (part, listed)) in parts.into_iter().zip(listed).enumerate() {
        // A remark about destruction next to the wish does nothing (`havoc_remark`).
        if aligned && havoc_remark(&line[spans[i].0..spans[i].1]) {
            each.push((Reading::default(), true, part));
            continue;
        }
        let one = read_line(&part, &game);
        let own = one.whole && !one.commands.is_empty() && !points_back(&part) && !listed;
        if own {
            let before = state(&mut game);
            let mut look = TreeLook::default();
            let did = carry_on(
                &one.commands,
                &mut Parts {
                    tuning: &mut game,
                    look: &mut look,
                },
            );
            let mut places = Vec::new();
            differ(&before, &state(&mut game), "", &mut places);
            let done = places.iter().any(|at| start.pointer(at) != end.pointer(at))
                || did.iter().any(|d| acts.contains(d));
            lost |= !done && (!places.is_empty() || !did.is_empty());
        }
        each.push((one, own, part));
    }
    // Every part a wish of its own read whole and the line not: read part by part.
    if !lost && !(!reading.whole && each.iter().all(|e| e.1)) {
        return reading;
    }
    let mut out = Reading {
        whole: each.iter().all(|e| e.1),
        ..Reading::default()
    };
    for (one, own, part) in each {
        if own {
            out.commands.extend(one.commands);
        } else {
            out.rest.extend(content(&part));
        }
    }
    out
}

/// Whether a part of a line (`segments`) says who stays ("keep the bears", "the bears stay").
fn stays(part: &str) -> bool {
    words(part)
        .iter()
        .any(|x| KEEP.contains(&x.as_str()) || ["stay", "stays", "leave"].contains(&x.as_str()))
}

/// Which parts of a line (`segments`) are a list of those that stay or are excepted, not wishes of their own:
/// the list after an "only" or an exception goes on over the parts ("only the dogs and the spiders and the
/// bears stay") until a part with a verb of its own, and a part that takes away before one that says who
/// stays has its exception there ("remove all creatures, keep the spiders and the bears").
fn listed(parts: &[String]) -> Vec<bool> {
    let mut listing = false;
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let w = words(part);
            let excepted = parts[i + 1..].iter().any(|p| stays(p))
                && w.iter()
                    .any(|x| REMOVE.contains(&x.as_str()) || KILL.contains(&x.as_str()));
            let lists = w
                .iter()
                .any(|x| ["only", "solely", "exclusively"].contains(&x.as_str()))
                || excepts(&w).is_some();
            if lists {
                listing = true;
            } else if w.iter().any(|x| strong(x)) {
                listing = false;
            }
            listing || excepted
        })
        .collect()
}

/// The reading of a line in which every part does what it asks or is named. A part (`cuts`) with words of
/// its own that is no wish read whole by itself (it leaves something out or points back) did nothing when
/// leaving it out reads the line to no more commands that ask for something, or to the same game. Such a
/// part is read as a wish of its own (`as_own`: "huge windows and five pets", "heal me and desert city"),
/// and its commands follow unless the reading does that already; when it cannot be read so, the line is not
/// read whole and the part's words are named (`rest`). Nothing is taken from the part before: a part that
/// leans on it is read by `leaning` before the line comes here. The rest names no verb that a part carried
/// out lent another ("heal me and ...": not "heal").
fn every_part_does(line: &str, tuning: &Tuning, mut reading: Reading) -> Reading {
    // A call for help is the whole line ("Friends, to me").
    if reading.commands.is_empty()
        || reading.commands == [Command::Act(Action::Rally)]
        || asks(line)
        || (states(line) && side_wish(line, tuning).is_none())
        || reading
            .commands
            .iter()
            .any(|c| matches!(c, Command::Game(_) | Command::ResetAll))
    {
        return reading;
    }
    let spans = cuts(line);
    let parts = segments(line);
    if spans.len() < 2 || parts.len() != spans.len() {
        return reading;
    }
    let listed = listed(&parts);
    // The game the reading leaves, where a part is read.
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    carry_on(
        &reading.commands,
        &mut Parts {
            tuning: &mut game,
            look: &mut look,
        },
    );
    let mut named_before = !reading.rest.is_empty();
    // Per part: carried out (`Some(true)`), not read (`Some(false)`), or no wish to check (`None`).
    let mut done: Vec<Option<bool>> = vec![None; spans.len()];
    // The exception's verb belongs to its list ("except for the spiders, remove everything").
    let exception = listed.iter().any(|l| *l);
    for (i, &(from, to)) in spans.iter().enumerate() {
        let text = line[from..to].trim();
        // Its content words, or what it asks about ("their bite too").
        let mine: Vec<String> = words(text)
            .into_iter()
            .filter(|x| !FILL.contains(&x.as_str()) || ASKED.contains(&x.as_str()))
            .collect();
        let w = words(&parts[i]);
        let remark = states(text)
            || (remark_subject(text).is_some() && !words(text).iter().any(|x| strong(x)))
            || havoc_remark(text);
        let takes = w
            .iter()
            .any(|x| REMOVE.contains(&x.as_str()) || KILL.contains(&x.as_str()));
        if mine.is_empty() || listed[i] || stays(&parts[i]) || remark || (exception && takes) {
            continue;
        }
        // A wish of its own that asks for something is `nothing_lost`'s ("make the dogs too" asks for
        // nothing), unless it asks only what the part that lent it its verb asks ("heal me and the stairs
        // too": "heal the stairs too" heals).
        let one = read_line(&parts[i], tuning);
        let lent = words(text).len() < w.len()
            && i > 0
            && read_line(&parts[i - 1], tuning).commands == one.commands;
        if one.whole && asks_for(&one.commands, tuning) && !points_back(&parts[i]) && !lent {
            done[i] = Some(true);
            continue;
        }
        // The line without this part and the joining word before it (after it, for the first part). The
        // part did something when the reading has commands besides those of the line without it that ask for
        // something (a value so already counts) and the two readings do not do the same.
        let without = if i == 0 {
            line[spans[1].0..].to_string()
        } else {
            format!("{}{}", &line[..spans[i - 1].1], &line[to..])
        };
        let other = nothing_lost(&without, tuning, read_line(&without, tuning)).commands;
        let mut left = other.clone();
        let besides: Vec<Command> = reading
            .commands
            .iter()
            .filter(|c| match left.iter().position(|o| o == *c) {
                Some(at) => {
                    left.remove(at);
                    false
                }
                None => true,
            })
            .cloned()
            .collect();
        if asks_for(&besides, tuning)
            && effect_of(&other, tuning) != effect_of(&reading.commands, tuning)
        {
            done[i] = Some(true);
            continue;
        }
        if let Some(more) = as_own(text, &game) {
            // What the reading does already is not asked for twice ("purple dogs please, make them
            // purple").
            if effect_of(&more.commands, &game) != effect_of(&[], &game) {
                carry_on(
                    &more.commands,
                    &mut Parts {
                        tuning: &mut game,
                        look: &mut look,
                    },
                );
                reading.commands.extend(more.commands);
            }
            named_before = true;
            reading
                .rest
                .retain(|x| !words(x).iter().all(|y| mine.contains(y)));
            done[i] = Some(true);
            continue;
        }
        done[i] = Some(false);
        reading.whole = false;
        for x in mine {
            if !reading.rest.contains(&x) {
                reading.rest.push(x);
            }
        }
    }
    // A verb `segments` lent a part from a part carried out is no unread word ("heal me and ...": not
    // "heal").
    let span_words = |i: usize| words(&line[spans[i].0..spans[i].1]);
    let carried: Vec<String> = (0..spans.len())
        .filter(|i| done[*i] == Some(true))
        .flat_map(span_words)
        .collect();
    let lent: Vec<String> = (0..spans.len())
        .filter(|i| done[*i].is_some())
        .flat_map(|i| {
            let own = span_words(i);
            words(&parts[i])
                .into_iter()
                .filter(move |x| !own.contains(x))
        })
        .collect();
    reading.rest.retain(|x| {
        !words(x)
            .iter()
            .all(|y| lent.contains(y) && carried.contains(y))
    });
    if named_before && reading.rest.is_empty() && !done.contains(&Some(false)) {
        reading.whole = true;
    }
    reading
}

/// Whether commands ask for anything in a game: a patch with a value (a kind that is there named alone, as
/// "make the dogs too" reads, asks for nothing; a new one is added), or any other command.
fn asks_for(cmds: &[Command], tuning: &Tuning) -> bool {
    let there = |name: &str| tuning.kinds().iter().any(|k| k.name == name);
    /// Whether a part of a patch holds a value besides the names of kinds that are there.
    fn values(v: &Value, there: &dyn Fn(&str) -> bool) -> bool {
        match v {
            Value::Object(map) => map.iter().any(|(k, v)| match v.as_str() {
                Some(name) if k == "name" => !there(name),
                _ => values(v, there),
            }),
            Value::Array(items) => items.iter().any(|v| values(v, there)),
            _ => true,
        }
    }
    cmds.iter().any(|c| match c {
        Command::Patch(doc) => values(doc, &there),
        _ => true,
    })
}

/// What commands do to a game: its document (no fine parameters, statics no reading changes) and what is
/// done besides (`carry_on`).
fn effect_of(cmds: &[Command], tuning: &Tuning) -> (Value, Vec<String>) {
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    let mut p = Parts {
        tuning: &mut game,
        look: &mut look,
    };
    let acts = carry_on(cmds, &mut p);
    let mut doc = game::document(&p, true);
    if let Some(doc) = doc.as_object_mut() {
        doc.remove("params");
    }
    (doc, acts)
}

/// A part of a line that the reading of the line left out, read as a wish of its own: as said, without the
/// verb `segments` lent it ("heal me and desert city": "desert city"), when it asks for something; a count
/// as one asked for ("huge windows and five pets": "give me five pets"). Nothing is taken from the part
/// before, and a part that leans on it is never read as said ("the pets too" is no pet more): `leaning`
/// reads those.
fn as_own(text: &str, game: &Tuning) -> Option<Reading> {
    let w = words(text);
    if elliptic(&w, game.kinds()) || points_back(text) {
        return None;
    }
    let said = read(text, game);
    if said.whole && asks_for(&said.commands, game) {
        return Some(said);
    }
    if !w.iter().any(|x| one_number(x).is_some()) {
        return None;
    }
    let counted = read(&format!("give me {text}"), game);
    (counted.whole && !counted.commands.is_empty()).then_some(counted)
}

/// The parts of the game a wish can be about. Every place a command changes belongs to one (`realm_of`),
/// and every thing a part of a line names to those a wish about it may change (`Subject::realms`).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Realm {
    /// The kinds of creatures and the settings of all of them.
    Creatures,
    /// The pets: how many, and their kind.
    Pets,
    /// The strangers: how many, and their side.
    Strangers,
    /// The other players.
    Players,
    /// The player: speed, jump, health, artifacts.
    Me,
    /// The weapons carried, the one in hand.
    Weapons,
    /// The colours, textures, glow and shine of the city's surfaces.
    Look,
    /// The city's form and the building settings.
    Form,
    /// The sky's colours and lights.
    Sky,
    /// The trees.
    Trees,
    /// The destruction settings and what is destroyed now.
    Havoc,
    /// The cars: how many, their speed, size, colours, how they drive.
    Cars,
    /// The clouds, the wind and the weather.
    Weather,
    /// The flashlight, the light sticks and the artifacts: their light, colour and number.
    Lights,
    /// The sound's volume and the watch's voice.
    Sound,
    /// The parts of the screen and the field of view.
    Screen,
    /// The rules of a game and its round.
    Rules,
    /// Anything else: the clock, gravity, the fog's distance, the game.
    World,
}

/// What a part of a line is about: the thing it names, with what a wish about it may change.
#[derive(Clone, Debug, PartialEq)]
struct Subject {
    /// The parts of the game a wish about it may change.
    realms: Vec<Realm>,
    /// The kinds of creatures it names; none: all of them.
    kinds: Vec<String>,
    /// The one surface group it is, when it is one ("the stairs").
    group: Option<Group>,
    /// Places it has besides (`touches`): the setting of a thing of the world, the clock of a time of day.
    places: Vec<&'static str>,
    /// Where its words stand in the part, the article before them too.
    at: (usize, usize),
}

impl Subject {
    /// A thing a wish about which may change these parts of the game.
    fn of(realms: &[Realm]) -> Subject {
        Subject {
            realms: realms.to_vec(),
            kinds: Vec::new(),
            group: None,
            places: Vec::new(),
            at: (0, 0),
        }
    }

    /// The same with places of its own.
    fn with(mut self, places: &[&'static str]) -> Subject {
        self.places = places.to_vec();
        self
    }
}

/// Things of the city's form the building settings count ("more pits", "no bridges", "flatter hills").
const FORM_THINGS: [&str; 16] = [
    "pit",
    "pits",
    "hole",
    "holes",
    "crater",
    "craters",
    "bridge",
    "bridges",
    "passage",
    "passages",
    "corridor",
    "corridors",
    "hill",
    "hills",
    "terrain",
    "terraces",
];
/// Things the destruction settings are about, besides the blasts (`EXPLOSIONS`) and a collapse (`COLLAPSE`).
const HAVOC_THINGS: [&str; 9] = [
    "debris",
    "rubble",
    "explosion",
    "blast",
    "destruction",
    "earthquake",
    "quake",
    "meteor",
    "meteors",
];

/// The thing of the game the word at `i` names, creatures by kind and the pets aside (`subject_of`): the
/// other players, the strangers, all creatures, the trees, the buildings or a surface of the city, the sky
/// and its lights, a thing of the city's form, of the destruction settings or of the world. Its place in the
/// part is the caller's to set.
fn thing_at(w: &[String], i: usize) -> Option<Subject> {
    use Realm::{Creatures, Form, Havoc, Look, Players, Sky, Strangers, Trees};
    let x = w[i].as_str();
    let next = |list: &[&str]| w.get(i + 1).is_some_and(|n| list.contains(&n.as_str()));
    // Metal and stone are a surface of the city with an article ("the metal"), else what a thing is made
    // of ("make them metal", "and stone").
    if ["metal", "stone"].contains(&x) && !(i > 0 && ARTICLES.contains(&w[i - 1].as_str())) {
        return None;
    }
    if RIVAL.contains(&x) {
        return Some(Subject::of(&[Players]));
    }
    if STRANGER.contains(&x) {
        return Some(Subject::of(&[Strangers]));
    }
    if (CREATURE.contains(&x) && !THEM.contains(&x)) || ["pack", "packs"].contains(&x) {
        return Some(Subject::of(&[Creatures]));
    }
    if TREES.contains(&x) && !next(&["trunk", "trunks", "bark"]) {
        return Some(Subject::of(&[Trees]));
    }
    // A weapon: a preset's name, "gun", "weapons" ("the rocket launcher", "my gun").
    if weapon_rules::weapon_len(w, i) > 0 {
        return Some(
            Subject::of(&[Realm::Weapons])
                .with(&["/settings/pistol_damage", "/settings/infinite_ammo"]),
        );
    }
    let form = thing(x).is_some()
        || ROOF_NOUNS.contains(&x)
        || FLOOR_WORDS.contains(&x)
        || FORM_THINGS.contains(&x);
    if let Some(group) = look_noun(x) {
        // The buildings have a look, a form and a strength.
        if BUILDINGS.contains(&x) {
            return Some(Subject::of(&[Look, Form, Havoc]));
        }
        let mut subject = Subject::of(if form { &[Look, Form] } else { &[Look] });
        subject.group = Some(group);
        return Some(subject);
    }
    if CITY_WORDS.contains(&x) || BUILDINGS.contains(&x) {
        return Some(Subject::of(&[Look, Form, Sky, Havoc]));
    }
    if SKY_WORDS.contains(&x) {
        let sky = Subject::of(&[Sky]);
        return Some(match x {
            // Their colour is the sky's look, their number, size and height the weather's.
            "cloud" | "clouds" => Subject::of(&[Sky, Realm::Weather]),
            "fog" | "mist" | "haze" => sky.with(&["/settings/fog_distance"]),
            "sky" | "skies" | "sun" | "moon" => sky,
            // A time of day is the sky's then, and the clock's.
            _ => sky.with(&["/time"]),
        });
    }
    if form || STYLE_WORDS.iter().any(|s| s.1.contains(&x)) {
        return Some(Subject::of(&[Form]));
    }
    if EXPLOSIONS.contains(&x) || HAVOC_THINGS.contains(&x) || COLLAPSE.contains(&x) {
        return Some(Subject::of(&[Havoc]));
    }
    use Realm::{Lights, Rules, Screen, Sound, Weather};
    let (realms, places): (&[Realm], &[&'static str]) = match x {
        "gravity" => (&[], &["/settings/gravity"]),
        "flashlight" | "torch" | "lamp" => (&[Lights], &["/settings/flashlight_range"]),
        "stick" | "sticks" | "lightstick" | "lightsticks" | "glowstick" | "glowsticks" => {
            (&[Lights], &["/settings/light_stick_time"])
        }
        "clock" | "time" => (&[], &["/settings/time_speed", "/time"]),
        "smog" | "visibility" => (&[], &["/settings/fog_distance"]),
        "bullets" | "ammo" | "ammunition" => {
            (&[], &["/settings/infinite_ammo", "/settings/bullet_blast"])
        }
        "artifact" | "artifacts" => (&[Lights], &["/me/artifacts", "/settings/artifact_blast"]),
        "car" | "cars" | "traffic" | "truck" | "trucks" | "vehicle" | "vehicles" => {
            (&[Realm::Cars], &["/settings/chain_reaction"])
        }
        "rain" | "snow" | "storm" | "thunderstorm" | "weather" | "wind" | "lightning"
        | "blizzard" => (&[Weather], &[]),
        "sound" | "volume" | "audio" | "voice" => (&[Sound], &[]),
        "radar" | "compass" | "crosshair" | "hud" | "fov" | "view" => (&[Screen], &[]),
        "goal" | "lives" | "round" => (&[Rules], &[]),
        // The packs' style ("hunter mode", "lull"), the creatures' director.
        "hunter" | "hunters" | "stalker" | "stalkers" | "lull" | "director" => (&[Creatures], &[]),
        _ => return None,
    };
    Some(Subject::of(realms).with(places))
}

/// What a part of a line is about: the thing it names. The pets first ("a pet dragon" is a pet), then
/// creatures by kind or preset, then the first word that names a thing (`thing_at`), then a verb of
/// destruction ("blow that up"), then the player ("heal me"). None when it names nothing ("taller", "make
/// them bigger", "their eyes"): such a part is about what the nearest part before it is about.
fn subject_of(w: &[String], kinds: &[Kind]) -> Option<Subject> {
    let at = |i: usize, n: usize| {
        let article = i > 0 && ARTICLES.contains(&w[i - 1].as_str());
        (i - usize::from(article), i + n)
    };
    if let Some(i) = w.iter().position(|x| PET.contains(&x.as_str())) {
        return Some(Subject {
            at: at(i, 1),
            ..Subject::of(&[Realm::Pets])
        });
    }
    let named = mentions(w, kinds);
    // A creature's word inside a weapon's name is the weapon's ("machine gun").
    let in_weapon = |i: usize| {
        (0..=i).any(|s| {
            let n = weapon_rules::weapon_len(w, s);
            n > 1 && s + n > i
        })
    };
    if let Some(&(i, n, _)) = named.first().filter(|m| !in_weapon(m.0)) {
        let names = named
            .iter()
            .map(|m| match &m.2 {
                Named::Kind(k) => kinds[*k].name.clone(),
                Named::New(_, word) => word.clone(),
            })
            .collect();
        return Some(Subject {
            kinds: names,
            at: at(i, n),
            ..Subject::of(&[Realm::Creatures])
        });
    }
    if let Some((i, subject)) = (0..w.len()).find_map(|i| thing_at(w, i).map(|s| (i, s))) {
        // A weapon's name may have several words ("the rocket launcher").
        let n = if subject.realms == [Realm::Weapons] {
            weapon_rules::weapon_len(w, i).max(1)
        } else {
            1
        };
        return Some(Subject {
            at: at(i, n),
            ..subject
        });
    }
    let destroys = |x: &String| {
        let x = x.as_str();
        BOOM.contains(&x)
            || DEMOLISH.contains(&x)
            || QUAKE.contains(&x)
            || METEOR.contains(&x)
            || REBUILD.contains(&x)
    };
    if let Some(i) = w.iter().position(destroys) {
        return Some(Subject {
            at: (i, i + 1),
            ..Subject::of(&[Realm::Havoc])
        });
    }
    let i = w
        .iter()
        .position(|x| ["me", "i", "my", "myself", "player"].contains(&x.as_str()))?;
    Some(Subject {
        at: (i, i + 1),
        ..Subject::of(&[Realm::Me])
    })
}

/// Whether a word names a part of a thing, not a thing of its own ("their eyes", "the fur").
fn attribute(x: &str) -> bool {
    limb(x).is_some() || ["fur", "skin", "coat"].contains(&x)
}

/// Words for the player as the thing a part of a line names ("and me too").
const ME: [&str; 3] = ["me", "myself", "player"];

/// Whether a part of a line only names things and says "too" ("and the stairs too", "the pets too please",
/// "their eyes too", "make the dogs too", "and me too"): it leaves out what shall be done, which a part
/// before it says.
fn elliptic(w: &[String], kinds: &[Kind]) -> bool {
    /// Little words such a part may have besides.
    const LITTLE: [&str; 14] = [
        "too", "also", "as", "well", "likewise", "for", "of", "on", "to", "with", "their", "its",
        "make", "paint",
    ];
    let too = (0..w.len()).any(|i| match w[i].as_str() {
        "well" => i > 0 && w[i - 1] == "as",
        x => ["too", "also", "likewise"].contains(&x),
    });
    let named = mentions(w, kinds);
    let names = |i: usize| {
        PET.contains(&w[i].as_str())
            || ME.contains(&w[i].as_str())
            || named.iter().any(|m| (m.0..m.0 + m.1).contains(&i))
            || thing_at(w, i).is_some()
            || attribute(&w[i])
    };
    let little = |x: &str| LITTLE.contains(&x) || ARTICLES.contains(&x) || OPENERS.contains(&x);
    too && (0..w.len()).any(names) && (0..w.len()).all(|i| names(i) || little(&w[i]))
}

/// The places commands change, as pointers into the game document: a kind of creatures by its name
/// ("/creatures/spider", every kind "/creatures/*"), and what is done besides by what it is about ("/time",
/// "/trees", "/me/heal", "/act/havoc"). What the watch only says touches nothing.
fn touches(cmds: &[Command]) -> Vec<String> {
    /// The values a part of a patch gives, each with its place.
    fn leaves(v: &Value, at: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(map) if !map.is_empty() => {
                for (key, v) in map {
                    leaves(v, &format!("{at}/{key}"), out);
                }
            }
            _ => out.push(at.to_string()),
        }
    }
    let mut out = Vec::new();
    for cmd in cmds {
        match cmd {
            Command::Patch(doc) => {
                for (key, v) in doc.as_object().into_iter().flatten() {
                    if key != "creatures" {
                        leaves(v, &format!("/{key}"), &mut out);
                        continue;
                    }
                    let items: Vec<&Value> = match v {
                        Value::Array(items) => items.iter().collect(),
                        Value::Object(map) => match map.get("kinds") {
                            Some(Value::Array(items)) => items.iter().collect(),
                            Some(one) => vec![one],
                            None => vec![v],
                        },
                        _ => Vec::new(),
                    };
                    if v.get("replace").is_some() {
                        out.push("/creatures/*".into());
                    }
                    for item in items {
                        let name = item.get("name").and_then(Value::as_str).unwrap_or("*");
                        out.push(format!("/creatures/{name}"));
                    }
                }
            }
            Command::Tune(k, _) => out.push(format!("/settings/{}", k.id())),
            Command::Param(i, _) => out.push(format!("/params/{}", crate::params::DEFS[*i].id)),
            Command::Species(_) | Command::CreatureColor(_) | Command::EyeColor(_) => {
                out.push("/creatures/*".into());
            }
            Command::TreeColor(_) | Command::TreesStill(_) => out.push("/trees".into()),
            Command::Time(..) => out.push("/time".into()),
            Command::Heal => out.push("/me/heal".into()),
            Command::GiveArtifacts(_) => out.push("/me/artifacts".into()),
            Command::ResetAll | Command::Game(_) => out.push("/game".into()),
            Command::Act(act) => out.push(match act {
                Action::Spawn { kind, .. } | Action::ClearCreatures(Some(kind)) => {
                    format!("/creatures/{kind}")
                }
                Action::ClearCreatures(None) | Action::ClearSide(_) | Action::Rally => {
                    "/creatures/*".into()
                }
                Action::Teleport(_) => "/me/place".into(),
                Action::Call { thing, .. } | Action::Clear(thing) => {
                    use crate::calls::Thing;
                    match thing {
                        Thing::Players => "/act/players",
                        Thing::Strangers => "/act/strangers",
                        Thing::Cars => "/act/cars",
                        Thing::Artifacts => "/act/artifacts",
                        Thing::Sticks => "/act/sticks",
                    }
                    .into()
                }
                Action::RestartRound => "/rules/round".into(),
                Action::Flashlight(_) => "/act/flashlight".into(),
                _ => "/act/havoc".into(),
            }),
            Command::Say(_) => {}
        }
    }
    out
}

/// The part of the game a place commands change (`touches`) belongs to.
fn realm_of(place: &str) -> Realm {
    use Realm::{
        Creatures, Form, Havoc, Lights, Look, Me, Pets, Players, Rules, Screen, Sky, Sound,
        Strangers, Trees, Weapons, Weather, World,
    };
    if let Some(id) = place.strip_prefix("/settings/") {
        return match Knob::ALL.iter().find(|k| k.id() == id) {
            Some(k) if k.destruction() => Havoc,
            Some(k) if k.player() => Me,
            Some(Knob::Cars | Knob::CarSpeed | Knob::CarSize | Knob::Reckless | Knob::Parked) => {
                Realm::Cars
            }
            Some(Knob::Clouds | Knob::CloudSize | Knob::CloudHeight | Knob::Wind) => Weather,
            Some(
                Knob::Flashlight
                | Knob::FlashBright
                | Knob::Sticks
                | Knob::StickBright
                | Knob::StickCount
                | Knob::ArtifactCount,
            ) => Lights,
            Some(Knob::Volume | Knob::Voice | Knob::VoiceRate) => Sound,
            Some(
                Knob::Radar
                | Knob::Compass
                | Knob::Crosshair
                | Knob::Corner
                | Knob::HealthBar
                | Knob::RadarRange
                | Knob::Fov,
            ) => Screen,
            Some(k) if CITY_KNOBS.contains(k) => Form,
            Some(Knob::Pets) => Pets,
            Some(
                Knob::Strangers | Knob::StrangerSize | Knob::StrangerSpeed | Knob::StrangerHealth,
            ) => Strangers,
            Some(
                Knob::RunSpeed
                | Knob::Jump
                | Knob::God
                | Knob::Regen
                | Knob::Ammo
                | Knob::PistolDamage,
            ) => Me,
            _ if id.starts_with("rival") => Players,
            _ if id.starts_with("creature_")
                || ["pack_size", "barking", "tame_share"].contains(&id) =>
            {
                Creatures
            }
            _ => World,
        };
    }
    if let Some(id) = place.strip_prefix("/params/") {
        return match id.split('_').next() {
            Some("dogs") => Creatures,
            Some("rivals") => Players,
            Some("watchers") => Strangers,
            Some("player" | "health") => Me,
            Some("weapon") => Weapons,
            _ => World,
        };
    }
    let under = |at: &str| place == at || place.starts_with(&format!("{at}/"));
    if under("/world/car_colors") || under("/act/cars") {
        return Realm::Cars;
    }
    if under("/world/stranger_color") || under("/world/stranger_eyes") || under("/act/strangers") {
        return Strangers;
    }
    if under("/world/director") {
        return Creatures;
    }
    if under("/world")
        || under("/act/artifacts")
        || under("/act/sticks")
        || under("/act/flashlight")
    {
        return Lights;
    }
    if under("/act/players") {
        return Players;
    }
    if under("/weather") {
        return Weather;
    }
    if under("/rules") {
        return Rules;
    }
    if under("/creatures") || under("/sides/creatures") {
        Creatures
    } else if under("/pet_kind") {
        Pets
    } else if under("/sides/strangers") {
        Strangers
    } else if under("/sides/players") {
        Players
    } else if under("/city/form/trees") || under("/trees") {
        Trees
    } else if under("/city/form") {
        Form
    } else if under("/city/sky") {
        Sky
    } else if under("/city") {
        Look
    } else if under("/me") {
        Me
    } else if under("/weapons") || under("/equipped") {
        Weapons
    } else if under("/rival_weapon") {
        Players
    } else if under("/act/havoc") {
        Havoc
    } else {
        World
    }
}

/// Whether a place commands change (`touches`) is the subject's own in a game: one of its places, or in
/// one of its realms. Of the creatures a named kind has only itself ("giant spider" is the spiders'), and
/// what all creatures share only when it is every kind there is. The pets have their number, their kind,
/// and a kind that is theirs alone: one made new for them, or the kind they are when it comes only when
/// called. A surface group has only its own colour, texture, glow and shine.
fn owns(subject: &Subject, place: &str, game: &Tuning) -> bool {
    if subject.places.contains(&place) {
        return true;
    }
    let kinds = game.kinds();
    let kind = place.strip_prefix("/creatures/");
    let mine = |name: &str| {
        subject
            .kinds
            .iter()
            .any(|k| name == k || name.ends_with(&format!(" {k}")))
    };
    if subject.realms.contains(&Realm::Pets)
        && let Some(name) = kind
    {
        let pets = game.pet_kind();
        return name != "*"
            && (creatures::named(kinds, name).is_none()
                || (pets.name == name && pets.share == 0.0));
    }
    let realm = realm_of(place);
    if !subject.realms.contains(&realm) {
        return false;
    }
    match realm {
        Realm::Creatures => {
            subject.kinds.is_empty()
                || match kind {
                    Some(name) if name != "*" => mine(name),
                    _ => kinds.iter().all(|k| mine(&k.name)),
                }
        }
        Realm::Look => subject
            .group
            .is_none_or(|g| place.ends_with(&format!("/{}", g.id()))),
        _ => true,
    }
}

/// How many changes the watch tells for commands in a game: the words of each patch's report, and one for
/// any other command that is not only said.
fn tells(cmds: &[Command], tuning: &Tuning) -> usize {
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    let mut p = Parts {
        tuning: &mut game,
        look: &mut look,
    };
    cmds.iter()
        .map(|cmd| match cmd {
            Command::Patch(doc) => game::apply(doc, &mut p).changed.len(),
            Command::Say(_) => 0,
            other => {
                carry_on(std::slice::from_ref(other), &mut p);
                1
            }
        })
        .sum()
}

/// A part of a line that leans on a part before it (`leaning`).
struct Lean {
    /// The wish it is, spelled out; None for a "too" part with no wish before it to spell it out with: after
    /// a remark it is part of the remark, else its words are named.
    wish: Option<String>,
    /// It is about creatures a part before it names.
    creature: bool,
    /// It points back with a verb of its own ("make them blue").
    points: bool,
    /// It names its own thing ("the stairs too"): its words are no values to check.
    names: bool,
}

/// A part's wish spelled out, with where its thing stands in it.
type Spelled = Option<(Vec<String>, (usize, usize))>;

/// Where the thing of a part stands in its words as read.
fn about_at(mine: &Option<(Subject, Vec<String>)>) -> Option<(usize, usize)> {
    mine.as_ref().map(|s| s.0.at)
}

/// The reading of a line with parts that lean on a part before them; None when it has none. A part leans
/// when it leaves out what it is about or what shall be done:
/// - it only names things and says "too" (`elliptic`: "and the stairs too", "the pets too", "their eyes
///   too"): it is the wish of the nearest part before it that has a thing and a wish of its own, said of the
///   part's thing ("paint the walls red and the stairs too": "paint the stairs red"; "make the dogs blue and
///   their eyes too": "make the dogs eyes blue");
/// - it names nothing and points back or has no verb ("make them glow", "make it shorter", "taller", "and
///   red"): it is said of what the nearest part before it is about, also when that part is a remark ("make
///   the buildings stronger and taller": "make the buildings taller"; "the debris stays too long, make it
///   shorter": "make the debris shorter"). After creatures such a part leans too (`pointing`), but when the
///   rules do not read its wish spelled out, the creatures' rules read the line as it stands, the part with
///   the part before, as ever ("add giant spiders with ten legs, very fast").
///
/// The line without these parts is read first, then each wish spelled out, as a line of its own in the game
/// the parts before leave. It is carried out when it is read whole with every word of the part counting
/// ("more legs" of the buildings is not their number), changes nothing but its subject (`owns`) and no
/// place a part before changed ("make the buildings stronger and weaker" takes nothing back); else its
/// words are named and the line is not read whole. A colour after a colour is no part of its own ("paint
/// the walls blue and yellow" is a list of colours). A part is never read as said: "the
/// pets too" is no pet more, and "the spiders too" with no spiders is answered as "make the spiders ..."
/// is alone. When the line's reading by the other rules does the same, it stays, unless a part that points
/// back at creatures is told apart only so ("add spiders and make them blue": "Spiders join the dogs. The
/// spiders are blue.").
fn leaning(line: &str, tuning: &Tuning, pointing: bool) -> Option<Reading> {
    if asks(line)
        || game_op(line).is_some()
        || rallies(line)
        || (states(line) && side_wish(line, tuning).is_none())
    {
        return None;
    }
    let spans = cuts(line);
    let segs = segments(line);
    if spans.len() < 2 || segs.len() != spans.len() {
        return None;
    }
    let kinds = tuning.kinds();
    // Per part: its words as read (with the verb `segments` lends it), what it is about with the words that
    // say so, whether it has a thing and a wish of its own, whether it is a remark, and the wish it is when
    // it leans.
    let mut said: Vec<Vec<String>> = Vec::new();
    let mut about: Vec<Option<(Subject, Vec<String>)>> = Vec::new();
    let mut own: Vec<bool> = Vec::new();
    let mut remark: Vec<bool> = Vec::new();
    let mut leans: Vec<Option<Lean>> = Vec::new();
    // Per part: the wish it is spelled out (as said, or as it leans) with where its thing stands in it; an
    // elliptic part leans on the nearest one ("make the dogs red, the bears too, and their eyes too": the
    // eyes of the bears).
    let mut spelled: Vec<Spelled> = Vec::new();
    for (i, &(from, to)) in spans.iter().enumerate() {
        let text = line[from..to].trim();
        let w = words(text);
        let read_as = words(&segs[i]);
        let lent = read_as.len().saturating_sub(w.len());
        let back = points_back(text);
        // A part that points back before the thing it names is about what it points at: the thing named is
        // what that shall become or get ("make them dragons", "turn them into spiders").
        let pointer = w
            .iter()
            .position(|x| ["them", "they", "it", "those", "these"].contains(&x.as_str()));
        let subject =
            subject_of(&w, kinds).filter(|s| !(back && pointer.is_some_and(|at| at < s.at.0)));
        let mut is_remark = (states(text)
            || havoc_remark(text)
            || (remark_subject(text).is_some() && !w.iter().any(|x| strong(x))))
            && read(text, tuning).commands.is_empty();
        let verb = w
            .iter()
            .any(|x| strong(x) || KEEP.contains(&x.as_str()) || x == "leave" || x == "stay");
        let mut mine = subject.clone().map(|mut s| {
            let phrase = w[s.at.0..s.at.1].to_vec();
            s.at = (s.at.0 + lent, s.at.1 + lent);
            (s, phrase)
        });
        let mut lean = None;
        let mut spell: Spelled = None;
        if elliptic(&w, kinds) {
            // The nearest part before with a thing and a wish of its own; after a remark it is part of the
            // remark ("the dogs are slow and the pets too"), with none it is named.
            let none = Lean {
                wish: None,
                creature: false,
                points: false,
                names: true,
            };
            match (0..i).rev().find(|j| spelled[*j].is_some()) {
                Some(j) if remark[j] => {
                    // Part of the remark when nothing between asks anything, else named.
                    is_remark = (j + 1..i).all(|k| remark[k]);
                    lean = Some(none);
                }
                None => lean = Some(none),
                Some(j) => {
                    let (target, (a, b)) = spelled[j].clone().unwrap_or_default();
                    let target = &target;
                    let mut at = (a, b);
                    let wish = match &subject {
                        Some(s) => {
                            let mut phrase = w[s.at.0..s.at.1].to_vec();
                            let article = |x: &String| ARTICLES.contains(&x.as_str());
                            let me = s.realms.contains(&Realm::Me);
                            if !me && !article(&phrase[0]) && b - a > 1 && article(&target[a]) {
                                phrase.insert(0, target[a].clone());
                            }
                            // "give me two pets": no article after the count.
                            if a > 0 && one_number(&target[a - 1]).is_some() && article(&phrase[0])
                            {
                                phrase.remove(0);
                            }
                            at = (a, a + phrase.len());
                            [&target[..a], &phrase[..], &target[b..]].concat()
                        }
                        None => {
                            // Parts of the thing before ("their eyes too").
                            let parts: Vec<String> =
                                w.iter().filter(|x| attribute(x)).cloned().collect();
                            mine = about[j].clone();
                            [&target[..b], &parts[..], &target[b..]].concat()
                        }
                    };
                    if subject.is_some() {
                        spell = Some((wish.clone(), at));
                    }
                    lean = Some(Lean {
                        wish: Some(wish.join(" ")),
                        creature: false,
                        points: false,
                        names: subject.is_some(),
                    });
                }
            }
        } else if subject.is_none()
            && let Some((source, phrase)) = (0..i).rev().find_map(|j| about[j].clone())
        {
            let creature = source.realms == [Realm::Creatures];
            // A colour after a colour goes on with the list ("paint the walls blue and yellow").
            let colour = |x: &String| {
                COLORS.iter().any(|c| c.0 == x.as_str()) || SHADES.contains(&x.as_str())
            };
            let listed =
                !w.is_empty() && w.iter().all(colour) && said[i - 1].last().is_some_and(colour);
            let leaning = !listed && (back || !verb) && (pointing || !creature);
            if leaning && !is_remark && !content(text).is_empty() {
                let mut thing = phrase.clone();
                if !ARTICLES.contains(&thing[0].as_str()) && !source.realms.contains(&Realm::Me) {
                    thing.insert(0, "the".into());
                }
                let pointer_word = |x: &str| {
                    [
                        "them", "they", "it", "those", "these", "their", "theirs", "its",
                    ]
                    .contains(&x)
                };
                let wish: Vec<String> = if back {
                    w.iter()
                        .flat_map(|x| match x.as_str() {
                            x if pointer_word(x) => thing.clone(),
                            _ => vec![x.clone()],
                        })
                        .collect()
                } else {
                    // A bare value is a wish to make the thing so.
                    let verbs = if lent == 0 {
                        vec!["make".to_string()]
                    } else {
                        read_as[..lent].to_vec()
                    };
                    [verbs, thing.clone(), w.clone()].concat()
                };
                // Where the thing stands in the wish, for a part that leans on this one.
                let a = if back {
                    w.iter().position(|x| pointer_word(x)).unwrap_or(0)
                } else if lent == 0 {
                    1
                } else {
                    lent
                };
                spell = Some((wish.clone(), (a, a + thing.len())));
                lean = Some(Lean {
                    wish: Some(wish.join(" ")),
                    creature,
                    points: back && verb,
                    names: false,
                });
            }
            mine = Some((source, phrase));
        }
        own.push(subject.is_some() && lean.is_none() && !elliptic(&w, kinds));
        if own[i] {
            spell = about_at(&mine).map(|at| (read_as.clone(), at));
        }
        spelled.push(spell);
        said.push(read_as);
        about.push(mine);
        remark.push(is_remark);
        leans.push(lean);
    }
    if leans.iter().all(Option::is_none) {
        return None;
    }
    // The line without the parts that lean, joined as said; a remark next to a wish of its own says nothing
    // ("the dogs are slow, make the spiders faster and the bears too": nothing of the dogs is named).
    let wishes = (0..spans.len()).any(|i| leans[i].is_none() && !remark[i]);
    let kept: Vec<usize> = (0..spans.len())
        .filter(|i| leans[*i].is_none() && !(wishes && remark[*i]))
        .collect();
    let mut base = String::new();
    for (n, &i) in kept.iter().enumerate() {
        if n > 0 {
            let before = kept[n - 1];
            base.push_str(if before + 1 == i {
                &line[spans[before].1..spans[i].0]
            } else {
                " and "
            });
        }
        base.push_str(&line[spans[i].0..spans[i].1]);
    }
    let mut out = read(&base, tuning);
    // One part left that is a wish only next to others ("three pets and make them spiders").
    if out.commands.is_empty()
        && kept.len() == 1
        && let Some(own) = as_own(base.trim(), tuning)
    {
        out = own;
    }
    // Remarks alone ask nothing, and nothing of them is unread; a wish read to nothing is named ("make the
    // walls metal and the dogs too": "walls metal").
    if out.commands.is_empty() && out.rest.is_empty() {
        out.whole = kept.iter().all(|i| remark[*i]);
        for &i in kept.iter().filter(|i| !remark[**i]) {
            for x in content(&line[spans[i].0..spans[i].1]) {
                if !out.rest.contains(&x) {
                    out.rest.push(x);
                }
            }
        }
    }
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    carry_on(
        &out.commands,
        &mut Parts {
            tuning: &mut game,
            look: &mut look,
        },
    );
    // The places of the document the parts carried out changed.
    let mut changed = Vec::new();
    differ(
        &effect_of(&[], tuning).0,
        &effect_of(&[], &game).0,
        "",
        &mut changed,
    );
    for (i, lean) in leans.iter().enumerate() {
        let Some(Lean {
            wish,
            creature,
            names,
            ..
        }) = lean
        else {
            continue;
        };
        let text = line[spans[i].0..spans[i].1].trim();
        let (Some(wish), Some((subject, _))) = (wish, &about[i]) else {
            // Nothing to spell it out with: a part of a remark says nothing, any other part is named.
            if !remark[i] {
                out.whole = false;
                for x in unread(text) {
                    if !out.rest.contains(&x) {
                        out.rest.push(x);
                    }
                }
            }
            continue;
        };
        let reading = if cuts(wish).len() == 1 {
            read(wish, &game)
        } else {
            Reading::default()
        };
        let says = !reading.commands.is_empty()
            && reading
                .commands
                .iter()
                .all(|c| matches!(c, Command::Say(_)));
        // Every word of a part that names no thing of its own counts: a wish the rules read the same
        // without one of them was not read ("make the buildings red and more legs": the buildings have no
        // legs).
        // The weapons' rules name every word they leave unread themselves.
        let counts = says
            || *names
            || subject.realms.contains(&Realm::Weapons)
            || content(text)
                .iter()
                .filter(|x| wish.split(' ').any(|y| y == x.as_str()))
                .all(|x| {
                    let without: Vec<&str> = wish.split(' ').filter(|y| y != x).collect();
                    read(&without.join(" "), &game).commands != reading.commands
                });
        let own = counts
            && touches(&reading.commands)
                .iter()
                .all(|place| owns(subject, place, &game));
        // What the wish does to the game the parts before leave.
        let (before, after) = (effect_of(&[], &game), effect_of(&reading.commands, &game));
        let mut places = Vec::new();
        differ(&before.0, &after.0, "", &mut places);
        // A place a part before changed is not changed again: the line would take back what it asks
        // ("make the buildings stronger and weaker").
        let again = places.iter().any(|at| changed.contains(at));
        if says {
            // What is not there is answered as when asked alone ("There are no spiders."), once.
            out.whole &= reading.whole;
            for c in reading.commands {
                if !(matches!(c, Command::Say(_)) && out.commands.contains(&c)) {
                    out.commands.push(c);
                }
            }
        } else if reading.whole && asks_for(&reading.commands, &game) && own && before == after {
            // What is so already is not asked for twice ("purple dogs please, make them purple"); a wish
            // that asks for nothing ("their bite too": "make the dogs bite too") is no part done.
        } else if reading.whole && asks_for(&reading.commands, &game) && own && !again {
            carry_on(
                &reading.commands,
                &mut Parts {
                    tuning: &mut game,
                    look: &mut look,
                },
            );
            out.commands.extend(reading.commands);
            changed.extend(places);
        } else if *creature && !(reading.whole && own && again) {
            // The creatures' rules read the part with the part before.
            return leaning(line, tuning, false);
        } else {
            out.whole = false;
            for x in unread(text) {
                if !out.rest.contains(&x) {
                    out.rest.push(x);
                }
            }
        }
    }
    // The reading by the other rules stays when it does the same and tells as much.
    let old = whole_line(line, tuning);
    let does = |r: &Reading| {
        let (doc, mut acts) = effect_of(&r.commands, tuning);
        acts.sort();
        let says: Vec<Command> = r
            .commands
            .iter()
            .filter(|c| matches!(c, Command::Say(_)))
            .cloned()
            .collect();
        (doc, acts, says)
    };
    // What a part that points back at creatures does is told apart ("add spiders and make them blue").
    let apart = leans.iter().flatten().any(|l| l.creature && l.points);
    // A line that does nothing stays so: the other rules' commands that change nothing would be a plain
    // "Done" ("the dogs are slow, the buildings too, and the dogs too").
    if out.whole
        && !out.commands.is_empty()
        && does(&old) == does(&out)
        && (!apart || tells(&old.commands, tuning) >= tells(&out.commands, tuning))
    {
        // Every part is done: the words the other rules left over name nothing unread.
        return Some(Reading {
            commands: old.commands,
            whole: true,
            rest: Vec::new(),
        });
    }
    Some(out)
}

/// The reading of a line by the rules that read it as it stands: no part lost (`nothing_lost`), every part
/// done or named (`every_part_does`).
fn whole_line(line: &str, tuning: &Tuning) -> Reading {
    let reading = read_line(line, tuning);
    every_part_does(line, tuning, nothing_lost(line, tuning, reading))
}

/// The radius of a blast said without a size, m (before the blast size setting).
pub(crate) const NORMAL_BLAST: f32 = 3.0;
/// Radii of blasts by the words for their size, m (before the blast size setting).
const BLAST_SIZES: [(&[&str], f32); 5] = [
    (&["small", "little", "tiny", "mini"], 1.5),
    (&["normal", "regular", "medium", "ordinary"], NORMAL_BLAST),
    (&["big", "large"], 6.0),
    (&["huge", "massive", "giant", "enormous", "great"], 12.0),
    (
        &[
            "gigantic",
            "nuclear",
            "atomic",
            "colossal",
            "mega",
            "apocalyptic",
        ],
        30.0,
    ),
];
/// Words of a blast: a verb that blows up or a noun of one.
const BOOM: [&str; 20] = [
    "blow",
    "bomb",
    "nuke",
    "explode",
    "detonate",
    "blast",
    "dynamite",
    "boom",
    "kaboom",
    "explosion",
    "bombs",
    "grenade",
    "missile",
    "rocket",
    "tnt",
    "explosive",
    "c4",
    "detonation",
    "airstrike",
    "kamikaze",
];
/// Things of the city a blast may be aimed at ("bomb that wall").
const TARGETS: [&str; 26] = [
    "wall", "walls", "floor", "ground", "roof", "street", "road", "door", "window", "stairs",
    "stair", "car", "bridge", "corner", "ceiling", "terrace", "plaza", "spot", "place", "thing",
    "stuff", "things", "pit", "crater", "pavement", "sidewalk",
];
/// A single building ("destroy that building").
const ONE_BUILDING: [&str; 9] = [
    "building",
    "house",
    "tower",
    "skyscraper",
    "pyramid",
    "bunker",
    "ruin",
    "block",
    "home",
];
/// The city as a whole, or all its buildings.
const WHOLE_CITY: [&str; 6] = ["city", "town", "everything", "buildings", "houses", "world"];
/// Verbs that bring a building down.
const DEMOLISH: [&str; 11] = [
    "destroy",
    "demolish",
    "topple",
    "wreck",
    "raze",
    "collapse",
    "smash",
    "flatten",
    "level",
    "obliterate",
    "annihilate",
];
/// Verbs that bring a building down with "down" ("tear that tower down").
const DOWN_VERBS: [&str; 6] = ["tear", "bring", "knock", "take", "pull", "blow"];
/// Words of an earthquake, and its strength.
const QUAKE: [&str; 7] = [
    "earthquake",
    "earthquakes",
    "quake",
    "quakes",
    "tremor",
    "tremors",
    "seismic",
];
const WEAK_QUAKE: [&str; 9] = [
    "weak", "small", "little", "light", "mild", "tiny", "gentle", "minor", "slight",
];
const STRONG_QUAKE: [&str; 14] = [
    "strong",
    "big",
    "huge",
    "massive",
    "great",
    "heavy",
    "giant",
    "mega",
    "powerful",
    "major",
    "violent",
    "enormous",
    "devastating",
    "terrible",
];
/// Words of meteors, and of many of them.
const METEOR: [&str; 8] = [
    "meteor",
    "meteors",
    "meteorite",
    "meteorites",
    "asteroid",
    "asteroids",
    "comet",
    "comets",
];
const SHOWER_WORDS: [&str; 7] = [
    "shower", "showers", "rain", "storm", "barrage", "hail", "many",
];
/// Verbs that repair the city.
const REBUILD: [&str; 6] = [
    "rebuild",
    "repair",
    "restore",
    "fix",
    "regenerate",
    "rebuilt",
];
/// Words for blasts in the plural or their size, for the settings ("bigger explosions").
const EXPLOSIONS: [&str; 7] = [
    "explosions",
    "blasts",
    "bombs",
    "explosives",
    "booms",
    "detonations",
    "grenades",
];
/// Words of falling buildings, for the collapse setting.
const COLLAPSE: [&str; 11] = [
    "collapse",
    "collapses",
    "collapsing",
    "fall",
    "falls",
    "falling",
    "crumble",
    "crumbles",
    "topple",
    "topples",
    "cave",
];
/// The words a destruction wish may have besides what it asks for: verbs of making, places, little words.
const HAVOC_GLUE: [&str; 48] = [
    "up", "off", "drop", "throw", "fire", "launch", "cause", "create", "start", "trigger", "do",
    "put", "place", "send", "call", "order", "over", "there", "here", "right", "front", "on",
    "onto", "at", "into", "where", "looking", "look", "now", "quick", "quickly", "please",
    "another", "some", "whole", "entire", "of", "down", "from", "sky", "an", "a", "again", "let",
    "i", "m", "am", "time",
];

/// A wish about destroying the city: what happens now (a blast, a bomb on a kind of creature, a building
/// brought down, an earthquake, meteors, the city levelled or rebuilt) and the destruction settings
/// (`havoc_part`). A line of several parts (`segments`) is read part by part when one of them is such a
/// wish: the others by the other rules in the game the parts before leave, a part without a verb after a
/// blast as a blast too ("bomb the spiders and the dogs"). None when no part is about destruction.
fn destruction_wish(line: &str, tuning: &Tuning) -> Option<Reading> {
    let parts = segments(line);
    let spans = cuts(line);
    // A part that says how a blast or the city is, as said (`havoc_remark`), is a remark next to the wish.
    let remark: Vec<bool> = (0..parts.len())
        .map(|i| {
            havoc_remark(
                spans
                    .get(i)
                    .map_or(parts[i].as_str(), |&(from, to)| &line[from..to]),
            )
        })
        .collect();
    let mut readings: Vec<Option<Reading>> = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if remark[i] {
            readings.push(None);
            continue;
        }
        let mut reading = havoc_part(part, tuning);
        // A part as said, when the verb `segments` lent it is no destruction verb ("heal me and meteor
        // shower": "meteor shower").
        if !reading.as_ref().is_some_and(|r| r.whole)
            && let Some(&(from, to)) = spans.get(i)
            && let Some(said) = havoc_part(line[from..to].trim(), tuning).filter(|r| r.whole)
        {
            reading = Some(said);
        }
        let verbless = !words(part)
            .iter()
            .any(|x| strong(x) || BOOM.contains(&x.as_str()));
        if reading.is_none()
            && i > 0
            && verbless
            && let Some(Some(before)) = readings.last()
            && let Some(verb) = lent_havoc_verb(before)
        {
            reading = havoc_part(&format!("{verb} {part}"), tuning).filter(|r| r.whole);
        }
        readings.push(reading);
    }
    if readings.iter().all(Option::is_none) {
        return None;
    }
    if let [Some(one)] = readings.as_slice() {
        return Some(one.clone());
    }
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    for (i, (part, reading)) in parts.iter().zip(readings).enumerate() {
        if remark[i] {
            continue;
        }
        let mut reading = reading.unwrap_or_else(|| read_rules(part, &game));
        let said = spans
            .get(i)
            .map_or(part.as_str(), |&(from, to)| &line[from..to]);
        // A part that only says something is not there ("There are no spiders.") did nothing: its words
        // are named.
        let says = reading
            .commands
            .iter()
            .all(|c| matches!(c, Command::Say(_)));
        if says && !reading.commands.is_empty() {
            reading.whole = false;
        }
        if says && reading.rest.is_empty() {
            reading.rest = content(said);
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
        all.rest.extend(reading.rest);
    }
    Some(all)
}

/// Whether every creature a wish about destruction names is only a blast's target ("blow up the spiders",
/// "drop a bomb on the dogs", "kill them with a bomb"): a blast word or "on", "at", "kill" stands at most
/// four words before each. The agent then needs no fields of the kinds, so the prompt stays short.
pub(crate) fn only_bomb_targets(line: &str, is_creature: impl Fn(&str) -> bool) -> bool {
    const BEFORE: [&str; 6] = ["kill", "slay", "on", "onto", "at", "up"];
    let w = words(line);
    let mut any = false;
    for i in 0..w.len() {
        if !is_creature(&w[i]) {
            continue;
        }
        any = true;
        let near = &w[i.saturating_sub(4)..i];
        if !near
            .iter()
            .any(|x| BOOM.contains(&x.as_str()) || BEFORE.contains(&x.as_str()))
        {
            return false;
        }
    }
    any && crate::tuning::about_destruction(line)
}

/// The verb a part without one takes from a destruction part before it: a blast's or a building's.
fn lent_havoc_verb(before: &Reading) -> Option<&'static str> {
    match before.commands.first()? {
        Command::Act(Action::Blast(_) | Action::BombKind { .. }) => Some("bomb"),
        Command::Act(Action::DestroyBuilding) => Some("destroy"),
        _ => None,
    }
}

/// One part of a line about destruction (`destruction_wish`): a setting (`havoc_setting`), else something
/// that happens now (`havoc_action`). A remark or comparison is none ("the explosions are too big"); what
/// the player can do is asked, not wished ("can I destroy buildings?": nothing is done, the line stays a
/// question). None when the part is about something else.
fn havoc_part(part: &str, tuning: &Tuning) -> Option<Reading> {
    let w = words(part);
    if w.is_empty() || says_how(&w) || tells_how(&w) {
        return None;
    }
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let about = has(&BOOM)
        || has(&DEMOLISH)
        || has(&QUAKE)
        || has(&METEOR)
        || has(&REBUILD)
        || has(&EXPLOSIONS)
        || has(&[
            "debris",
            "indestructible",
            "destructible",
            "airstrike",
            "strike",
        ])
        || has(&["shake"])
        || (has(&["undo"]) && has(&["damage", "destruction"]))
        || (has(&DOWN_VERBS) && has(&["down"]))
        || (has(&COLLAPSE) && has(&ONE_BUILDING))
        || (has(&["wipe"]) && has(&WHOLE_CITY));
    let start = w.iter().position(|x| !OPENERS.contains(&x.as_str()));
    let can_i = start.is_some_and(|i| {
        ["can", "could", "may"].contains(&w[i].as_str())
            && w.get(i + 1).is_some_and(|x| x == "i" || x == "we")
    }) && !polite(&w);
    if about && can_i {
        return Some(Reading::default());
    }
    if let Some(reading) = havoc_setting(&w, tuning) {
        return Some(reading);
    }
    if !about {
        return None;
    }
    havoc_action(&w, tuning)
}

/// Whether a part about destruction says how something is instead of wishing it, for actions and settings
/// alike: a form of "to be" ("that is a big explosion", "the explosion is huge", "that's a huge explosion";
/// not the "s" of "let's") and no command word of the player's own (`strong`) nor a destruction verb said as
/// one ("this bomb is small" names a bomb; "blow up the building that is red" is a wish).
fn tells_how(w: &[String]) -> bool {
    const BE: [&str; 9] = [
        "is", "are", "was", "were", "re", "am", "seem", "seems", "looks",
    ];
    const ACTS: [&str; 13] = [
        "blow", "bomb", "nuke", "explode", "detonate", "blast", "dynamite", "shake", "throw",
        "fire", "launch", "drop", "level",
    ];
    /// A verb right after one of these is a noun ("the blast", "this bomb").
    const DETERMINERS: [&str; 11] = [
        "the", "a", "an", "this", "that", "these", "those", "my", "your", "its", "our",
    ];
    // "It is time for an earthquake" wishes one.
    let timely = |i: usize| {
        w.get(i + 1).is_some_and(|x| x == "time")
            && w.get(i + 2).is_some_and(|x| x == "for" || x == "to")
    };
    let be = (0..w.len()).any(|i| {
        (BE.contains(&w[i].as_str()) || (w[i] == "s" && i > 0 && w[i - 1] != "let")) && !timely(i)
    });
    let verb = (0..w.len()).any(|i| {
        let x = w[i].as_str();
        let act = ACTS.contains(&x)
            || DEMOLISH.contains(&x)
            || DOWN_VERBS.contains(&x)
            || REBUILD.contains(&x);
        strong(x) || (act && !(i > 0 && DETERMINERS.contains(&w[i - 1].as_str())))
    });
    be && !verb
}

/// Whether a part of a line, as said, is a remark about destruction (`tells_how`, or a complaint or a
/// comparison, `says_how`, with no command word) next to a wish: it names a
/// blast, an earthquake, meteors, debris, a collapse or a demolition, or says how "it" or "that" is ("that is
/// a big explosion", "it is huge"). It does nothing and takes nothing from the line's reading (`nothing_lost`
/// and `every_part_does` leave it out too). A declarative of the player's own ("the spiders are my
/// friends") is none.
fn havoc_remark(said: &str) -> bool {
    const OWN: [&str; 6] = ["my", "i", "me", "we", "our", "us"];
    const BACK: [&str; 6] = ["it", "they", "this", "that", "these", "those"];
    let w = words(said);
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let first = w.iter().find(|x| !OPENERS.contains(&x.as_str()));
    let about = has(&BOOM)
        || has(&EXPLOSIONS)
        || has(&QUAKE)
        || has(&METEOR)
        || has(&DEMOLISH)
        || has(&COLLAPSE)
        || has(&["debris", "explosion", "blast", "destruction", "rubble"])
        || first.is_some_and(|x| BACK.contains(&x.as_str()));
    let complains = says_how(&w) && !w.iter().any(|x| strong(x));
    about && (tells_how(&w) || complains) && !has(&OWN)
}

/// The words of `w` that none of the lists, the little words of a wish (`FILL`, `OPENERS`, `LEAD`) or a
/// number take.
fn unread_of(w: &[String], lists: &[&[&str]]) -> Vec<String> {
    w.iter()
        .filter(|x| {
            let x = x.as_str();
            !(FILL.contains(&x)
                || OPENERS.contains(&x)
                || LEAD.contains(&x)
                || one_number(x).is_some()
                || lists.iter().any(|l| l.contains(&x)))
        })
        .cloned()
        .collect()
}

/// A reading of setting changes, whole.
fn tuned(changes: Vec<(Knob, Change)>) -> Reading {
    Reading {
        commands: changes
            .into_iter()
            .map(|(k, c)| Command::Tune(k, c))
            .collect(),
        whole: true,
        rest: Vec::new(),
    }
}

/// A destruction setting said in its own words, every word read (else None: the other rules or the agent
/// take the line): destructible ("make buildings indestructible" / "destructible again"), the blasts' size
/// and damage ("bigger explosions", "explosions twice as big", "stronger explosions", "normal explosions"),
/// debris ("more debris", "no debris", "debris stays longer"), collapse ("nothing collapses", "buildings
/// never fall": 0; "weak buildings", "everything collapses easily": 2; "normal collapse": 1), bullets
/// ("explosive bullets", "my bullets explode", "normal bullets"), the player's own blasts ("explosions do
/// not hurt me", "hurt me again"), cars ("cars explode", "cars do not explode"), big creatures ("big
/// creatures smash buildings", "creatures cannot break buildings", "creatures from size 3 break walls"), and
/// the gravity of the moon or Mars. A statement that is no wish of the player's own ("the buildings are
/// weak") is none.
fn havoc_setting(w: &[String], tuning: &Tuning) -> Option<Reading> {
    const BE: [&str; 8] = ["is", "are", "was", "were", "seem", "seems", "look", "looks"];
    // "Can't" and "won't" are read "ca not", "wo not"; said without the apostrophe they are one word.
    const NEG: [&str; 14] = [
        "not", "never", "cannot", "no", "without", "nothing", "ca", "wo", "dont", "doesnt", "cant",
        "wont", "nobody", "neither",
    ];
    // Words that switch a setting off or on ("stop exploding bullets", "turn off destruction", "enable
    // destruction"); an off word is a negation.
    const OFF_WORDS: [&str; 4] = ["stop", "disable", "deactivate", "off"];
    const SWITCH: [&str; 10] = [
        "stop",
        "disable",
        "deactivate",
        "off",
        "turn",
        "switch",
        "on",
        "enable",
        "activate",
        "anymore",
    ];
    const BULLETS: [&str; 5] = ["bullet", "bullets", "shots", "rounds", "ammo"];
    const EXPLODE: [&str; 9] = [
        "explode",
        "explodes",
        "exploding",
        "explosive",
        "blast",
        "explosion",
        "explosions",
        "boom",
        "blow",
    ];
    const HURT: [&str; 7] = [
        "hurt", "hurts", "harm", "harms", "damage", "injure", "injures",
    ];
    const CARS: [&str; 4] = ["car", "cars", "vehicles", "vehicle"];
    const SMASH: [&str; 13] = [
        "smash", "smashes", "break", "breaks", "crush", "crushes", "wreck", "wrecks", "destroy",
        "destroys", "demolish", "tear", "through",
    ];
    const GENERIC: [&str; 6] = [
        "creatures",
        "creature",
        "monsters",
        "animals",
        "beasts",
        "giants",
    ];
    const STRUCTURES: [&str; 8] = [
        "buildings",
        "building",
        "walls",
        "wall",
        "houses",
        "city",
        "everything",
        "towers",
    ];
    const BUILDINGS: [&str; 6] = [
        "buildings",
        "houses",
        "towers",
        "city",
        "everything",
        "walls",
    ];
    const SOFT: [&str; 5] = ["weak", "weaker", "fragile", "flimsy", "brittle"];
    // Sturdy buildings collapse less: a comparative by one step, a plain word not at all.
    const STURDY: [&str; 10] = [
        "stronger", "sturdier", "tougher", "solider", "firmer", "sturdy", "solid", "robust",
        "strong", "tough",
    ];
    const MORE_STURDY: [&str; 5] = ["stronger", "sturdier", "tougher", "solider", "firmer"];
    const EASY: [&str; 3] = ["easily", "easy", "easier"];
    const MOON: [(&str, f32); 5] = [
        ("moon", 0.17),
        ("lunar", 0.17),
        ("mars", 0.38),
        ("martian", 0.38),
        ("jupiter", 2.5),
    ];
    const DAMAGE: [&str; 9] = [
        "stronger", "deadlier", "powerful", "harder", "weaker", "softer", "damage", "power",
        "deadly",
    ];
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    // A statement says how things are ("the buildings are weak"); the creatures, players or strangers are
    // other rules'.
    if (has(&BE) && !w.iter().any(|x| strong(x)))
        || w.iter().any(|x| {
            creature_word(x) && !GENERIC.contains(&x.as_str())
                || RIVAL.contains(&x.as_str())
                || STRANGER.contains(&x.as_str())
        })
    {
        return None;
    }
    let neg = has(&NEG) || has(&OFF_WORDS);
    let line = w.join(" ");
    let whole = |lists: &[&[&str]]| unread_of(w, lists).is_empty();
    // A setting is named, but not every word read: nothing is done, the words are named (never handed to the
    // old rules, which read "stop exploding bullets" as infinite ammo).
    let unread = || {
        Some(Reading {
            commands: Vec::new(),
            whole: false,
            rest: content(&line),
        })
    };
    // The gravity of another world.
    if has(&["gravity"])
        && let Some((_, g)) = MOON.iter().find(|m| has(&[m.0]))
    {
        let names: Vec<&str> = MOON.iter().map(|m| m.0).collect();
        return whole(&[&names, &["gravity", "like", "as"]])
            .then(|| tuned(vec![(Knob::Gravity, Change::Set(*g))]));
    }
    // Destructible or not.
    if has(&["indestructible", "unbreakable", "undestroyable"]) && !neg {
        return whole(&[
            &BUILDINGS,
            &[
                "indestructible",
                "unbreakable",
                "undestroyable",
                "building",
                "house",
            ],
        ])
        .then(|| tuned(vec![(Knob::Destructible, Change::Off)]))
        .or_else(unread);
    }
    // Destruction switched off or on as a whole ("turn off destruction", "no destruction", "enable
    // destruction"); "undo the destruction" is a rebuild.
    let switched = neg || has(&["on", "enable", "activate"]);
    if has(&["destructible", "breakable", "destroyable"]) || (has(&["destruction"]) && switched) {
        let c = if neg { Change::Off } else { Change::On };
        return whole(&[
            &BUILDINGS,
            &NEG,
            &SWITCH,
            &[
                "destructible",
                "breakable",
                "destroyable",
                "destruction",
                "building",
                "house",
                "again",
            ],
        ])
        .then(|| tuned(vec![(Knob::Destructible, c)]))
        .or_else(unread);
    }
    // Earthquakes by themselves switched off or on ("no earthquakes", "turn off random earthquakes",
    // "random earthquakes", "earthquakes from time to time"); "an earthquake" alone is one now.
    const QUAKES: [&str; 6] = [
        "earthquakes",
        "quakes",
        "tremors",
        "earthquake",
        "quake",
        "tremor",
    ];
    const BY_ITSELF: [&str; 8] = [
        "random",
        "randomly",
        "sometimes",
        "itself",
        "themselves",
        "occasional",
        "natural",
        "more",
    ];
    // ("it's time for an earthquake" is one now.)
    let now_and_then = line.contains("time to time");
    if has(&QUAKES) && (neg || now_and_then || has(&BY_ITSELF) || has(&["enable", "activate"])) {
        let c = if neg { Change::Off } else { Change::On };
        return whole(&[
            &QUAKES,
            &NEG,
            &SWITCH,
            &BY_ITSELF,
            &[
                "by", "from", "to", "time", "come", "happen", "again", "allow", "the", "any",
            ],
        ])
        .then(|| tuned(vec![(Knob::Quakes, c)]))
        .or_else(unread);
    }
    // Bullets that blast.
    if has(&BULLETS) && (has(&EXPLODE) || has(&NORMAL)) {
        let c = if neg || (has(&NORMAL) && !has(&EXPLODE)) {
            Change::Normal
        } else {
            Change::Set(tuning.get(Knob::BulletBlast).max(1.0))
        };
        return whole(&[
            &BULLETS,
            &EXPLODE,
            &NEG,
            &SWITCH,
            &NORMAL,
            &["again", "ordinary", "pistol", "gun"],
        ])
        .then(|| tuned(vec![(Knob::BulletBlast, c)]))
        .or_else(unread);
    }
    // The player's own blasts.
    if has(&HURT) && has(&["me", "myself"]) && (has(&EXPLOSIONS) || has(&["again"])) {
        let c = if neg { Change::Off } else { Change::On };
        return whole(&[
            &HURT,
            &EXPLOSIONS,
            &NEG,
            &SWITCH,
            &["own", "explosion", "blast", "bombs", "again", "myself"],
        ])
        .then(|| tuned(vec![(Knob::SelfDamage, c)]))
        .or_else(unread);
    }
    // Cars that explode, said with the cars first ("cars explode", "make cars explode", "no exploding
    // cars"); "blow up that car" is a blast.
    let first = w
        .iter()
        .position(|x| !(FILL.contains(&x.as_str()) || OPENERS.contains(&x.as_str())))
        .map(|i| w[i].as_str());
    if has(&CARS)
        && has(&EXPLODE)
        && first.is_some_and(|x| {
            CARS.contains(&x) || NEG.contains(&x) || ["exploding", "explosive"].contains(&x)
        })
    {
        let c = if neg { Change::Off } else { Change::On };
        return whole(&[
            &CARS,
            &EXPLODE,
            &NEG,
            &SWITCH,
            &["chain", "reaction", "reactions", "again", "up"],
        ])
        .then(|| tuned(vec![(Knob::ChainReaction, c)]))
        .or_else(unread);
    }
    // Chain reactions said by their name ("no chain reactions", "turn on chain reactions").
    if has(&["chain"]) && has(&["reaction", "reactions"]) {
        let c = if neg { Change::Off } else { Change::On };
        return whole(&[
            &CARS,
            &NEG,
            &SWITCH,
            &[
                "chain",
                "reaction",
                "reactions",
                "again",
                "of",
                "explosions",
            ],
        ])
        .then(|| tuned(vec![(Knob::ChainReaction, c)]))
        .or_else(unread);
    }
    // Big creatures smash buildings.
    if has(&GENERIC) && has(&SMASH) && has(&STRUCTURES) {
        let c = if neg {
            Change::Off
        } else if let Some(n) = has(&["size", "sized"]).then(|| number(w)).flatten() {
            Change::Set(n)
        } else {
            Change::Normal
        };
        return whole(&[
            &GENERIC,
            &SMASH,
            &STRUCTURES,
            &NEG,
            &[
                "big", "bigger", "large", "giant", "huge", "from", "size", "sized", "above", "over",
            ],
            &SWITCH,
            &["only", "walk", "walking", "when"],
        ])
        .then(|| tuned(vec![(Knob::SmashSize, c)]))
        .or_else(unread);
    }
    // The size from which creatures smash buildings, said by the setting's name ("set the smash size to 8").
    if has(&["smash", "smashing"])
        && has(&["size"])
        && let Some(n) = number(w)
    {
        return whole(&[&["smash", "smashing", "size", "set", "to"]])
            .then(|| tuned(vec![(Knob::SmashSize, Change::Set(n))]))
            .or_else(unread);
    }
    // Collapse.
    // A word of strength said of the buildings, next to them ("sturdy buildings", "make the buildings
    // stronger", "make the buildings more solid"); not of what they do ("make the buildings glow twice as
    // strong").
    const STRUCTURE: [&str; 5] = ["buildings", "houses", "towers", "city", "building"];
    let of_buildings = |list: &[&str]| {
        (0..w.len()).any(|i| {
            let is = |j: usize, l: &[&str]| w.get(j).is_some_and(|x| l.contains(&x.as_str()));
            list.contains(&w[i].as_str())
                && (is(i + 1, &STRUCTURE)
                    || (i >= 1 && is(i - 1, &STRUCTURE))
                    || (i >= 2
                        && is(i - 2, &STRUCTURE)
                        && is(
                            i - 1,
                            &["more", "much", "very", "even", "really", "so", "less"],
                        )))
        })
    };
    let soft = of_buildings(&SOFT);
    let sturdy = of_buildings(&STURDY);
    // "Set collapse to one", "set collapse to zero".
    let set = has(&["set", "to"])
        .then(|| number(w).or(has(&["zero"]).then_some(0.0)))
        .flatten()
        .filter(|_| has(&COLLAPSE));
    if has(&COLLAPSE) || soft || sturdy {
        if (soft && sturdy) || (neg && (soft || sturdy || has(&EASY))) {
            return unread();
        }
        let c = if let Some(n) = set {
            Change::Set(n)
        } else if soft || has(&EASY) {
            Change::Set(2.0)
        } else if sturdy && has(&MORE_STURDY) {
            Change::Mul(1.0 / 1.5)
        } else if sturdy || neg {
            Change::Set(0.0)
        } else if has(&NORMAL) || has(&["again", "normally"]) {
            Change::Normal
        } else {
            return None;
        };
        return whole(&[
            &COLLAPSE,
            &BUILDINGS,
            &NEG,
            &SWITCH,
            &SOFT,
            &STURDY,
            &EASY,
            &NORMAL,
            &[
                "building", "house", "down", "apart", "normally", "ever", "parts", "set", "to",
                "zero",
            ],
            &["floors", "more", "in"],
        ])
        .then(|| tuned(vec![(Knob::Collapse, c)]))
        .or_else(unread);
    }
    // Debris: how long it stays, how much.
    if has(&["debris"]) {
        let life = if has(&["longer", "forever"]) {
            Some(if has(&["forever"]) {
                Change::Set(5.0)
            } else {
                Change::Mul(1.5)
            })
        } else if has(&["shorter", "sooner", "faster", "quicker"]) {
            Some(Change::Mul(1.0 / 1.5))
        } else {
            None
        };
        const LIFE: [&str; 20] = [
            "stays",
            "stay",
            "lasts",
            "last",
            "lies",
            "lie",
            "remains",
            "remain",
            "disappears",
            "disappear",
            "vanishes",
            "vanish",
            "goes",
            "fades",
            "fade",
            "longer",
            "forever",
            "shorter",
            "sooner",
            "faster",
        ];
        if let Some(c) = life {
            return whole(&[&LIFE, &["debris", "quicker", "away", "around"]])
                .then(|| tuned(vec![(Knob::DebrisLife, c)]))
                .or_else(unread);
        }
        let c = change_in(&line)?;
        let changes = if c == Change::Normal {
            vec![
                (Knob::DebrisAmount, Change::Normal),
                (Knob::DebrisLife, Change::Normal),
            ]
        } else {
            vec![(Knob::DebrisAmount, c)]
        };
        return whole(&[
            // How much debris, not how it is ("smaller debris" is not read).
            &["debris", "amount", "twice", "double", "half", "triple"],
            &AMOUNT,
            &OFF,
            &NORMAL,
        ])
        .then(|| tuned(changes))
        .or_else(unread);
    }
    // The blasts' size and damage ("bigger explosions", "explosion size 2"); "a bigger explosion" is one
    // blast, not a setting.
    let single = has(&["explosion", "blast"]) && has(&["size", "radius", "damage", "power"]);
    if (has(&EXPLOSIONS) || single) && !has(&["a", "an"]) {
        let c = change_in(&line)?;
        let damage = has(&DAMAGE);
        let mut changes = vec![(
            if damage {
                Knob::BlastDamage
            } else {
                Knob::BlastSize
            },
            c,
        )];
        if c == Change::Normal && !damage {
            changes.push((Knob::BlastDamage, Change::Normal));
        }
        return whole(&[
            &EXPLOSIONS,
            &DAMAGE,
            &UP,
            &DOWN,
            &NORMAL,
            &[
                "explosion",
                "blast",
                "size",
                "radius",
                "twice",
                "double",
                "triple",
                "half",
                "big",
                "larger",
                "greater",
                "wider",
                "tinier",
                "x",
            ],
        ])
        .then(|| tuned(changes))
        .or_else(unread);
    }
    None
}

/// The size of a blast a part says: a size word (`BLAST_SIZES`), a number of metres ("ten meter
/// explosion"), "nuke" the biggest; None: not said.
fn blast_size(w: &[String]) -> Option<f32> {
    const METRES: [&str; 7] = ["m", "meter", "meters", "metre", "metres", "radius", "wide"];
    if let Some(i) = w.iter().position(|x| METRES.contains(&x.as_str()))
        && let Some(n) = number(&w[..i]).or_else(|| number(&w[i..]))
    {
        return Some(n.clamp(0.5, crate::destruction::MOST_RADIUS));
    }
    if w.iter().any(|x| x == "nuke") {
        return Some(30.0);
    }
    BLAST_SIZES
        .iter()
        .find(|(names, _)| w.iter().any(|x| names.contains(&x.as_str())))
        .map(|s| s.1)
}

/// A blast's size in words for the watch ("a big", "a 10 m").
fn blast_words(r: f32) -> String {
    match BLAST_SIZES.iter().find(|s| s.1 == r) {
        Some((names, _)) if names[0] == "huge" => "a huge".into(),
        Some((names, _)) => format!("a {}", names[0]),
        None => format!("a {} m", game::plain(r)),
    }
}

/// What happens now in a part about destruction, every word read: the city rebuilt ("rebuild the city",
/// "undo the damage"), levelled ("level the city", "destroy everything"), an earthquake ("a strong
/// earthquake", "shake the city"), meteors ("meteor shower", "drop a meteor on that building", "air strike
/// on that"), the building in view brought down ("destroy that building", "tear that tower down"), a bomb
/// on a kind of creature ("blow up the spiders", "kill them with a bomb"; a kind that is not there is said
/// so), a blast at the point looked at ("blow this up", "a huge explosion over there", "ten meter
/// explosion"). A part with a word none of them reads (a negation too) does nothing, its words named; None
/// when it is no such wish (the creatures' "destroy the spiders").
fn havoc_action(w: &[String], tuning: &Tuning) -> Option<Reading> {
    const DEICTIC: [&str; 6] = ["this", "that", "it", "there", "here", "one"];
    const KILL_WITH: [&str; 8] = [
        "kill",
        "slay",
        "exterminate",
        "wipe",
        "with",
        "out",
        "using",
        "use",
    ];
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    let act = |action: Action| Reading {
        commands: vec![Command::Act(action)],
        whole: true,
        rest: Vec::new(),
    };
    // Nothing done, the words named.
    let nothing = || Reading {
        commands: Vec::new(),
        whole: false,
        rest: content(&w.join(" ")),
    };
    // Read, or nothing done.
    let done = |unread: Vec<String>, action: Action| {
        if unread.is_empty() {
            act(action)
        } else {
            nothing()
        }
    };
    let kinds = tuning.kinds();
    let named = mentions(w, kinds);
    let creatures = !named.is_empty()
        || w.iter()
            .any(|x| CREATURE.contains(&x.as_str()) || DOG.contains(&x.as_str()));
    // The city rebuilt.
    let undoes_damage = has(&["undo"]) && has(&["damage", "destruction"]);
    if has(&REBUILD) || undoes_damage {
        const WHAT: [&str; 9] = [
            "city",
            "everything",
            "buildings",
            "building",
            "houses",
            "damage",
            "world",
            "town",
            "destruction",
        ];
        let object = has(&WHAT);
        if !object && !has(&["rebuild", "repair"]) {
            return None;
        }
        return Some(done(
            unread_of(w, &[&REBUILD, &WHAT, &["undo", "all", "whole", "entire"]]),
            Action::RebuildCity,
        ));
    }
    if creatures && !has(&BOOM) {
        return None;
    }
    // The whole city levelled ("level the city", "destroy everything", "nuke the city", "wipe out the
    // city"), also every building ("destroy every building", "blow up each house"); every building of one
    // kind ("every tower", "all pyramids") is no wish the rules read.
    const GENERIC: [&str; 3] = ["building", "house", "home"];
    let every = has(&["every", "each", "all"]);
    let one = has(&ONE_BUILDING);
    let of_a_kind = w
        .iter()
        .any(|x| ONE_BUILDING.contains(&x.as_str()) && !GENERIC.contains(&x.as_str()));
    let city = has(&WHOLE_CITY) || (every && one);
    let levels = has(&["level", "flatten", "raze"])
        || has(&DEMOLISH)
        || has(&BOOM)
        || (has(&["wipe"]) && has(&["out"]));
    if city && levels && !creatures && excepts(w).is_none() {
        if every && of_a_kind {
            return Some(nothing());
        }
        return Some(done(
            unread_of(
                w,
                &[
                    &WHOLE_CITY,
                    &DEMOLISH,
                    &BOOM,
                    &HAVOC_GLUE,
                    &GENERIC,
                    &["raze", "all", "every", "each", "wipe", "out", "single"],
                ],
            ),
            Action::LevelCity,
        ));
    }
    // An earthquake.
    let shakes = has(&["shake"]) && has(&["city", "ground", "earth", "world", "buildings", "town"]);
    if has(&QUAKE) || shakes {
        let strength = if has(&WEAK_QUAKE) {
            0
        } else if has(&STRONG_QUAKE) {
            2
        } else {
            1
        };
        return Some(done(
            unread_of(
                w,
                &[
                    &QUAKE,
                    &WEAK_QUAKE,
                    &STRONG_QUAKE,
                    &HAVOC_GLUE,
                    &[
                        "shake",
                        "city",
                        "ground",
                        "earth",
                        "world",
                        "buildings",
                        "town",
                    ],
                ],
            ),
            Action::Earthquake(strength),
        ));
    }
    // Meteors, or an air strike.
    let strike =
        has(&["airstrike", "airstrikes"]) || (has(&["air"]) && has(&["strike", "strikes"]));
    if has(&METEOR) || strike {
        let count = match number(w) {
            Some(n) => n
                .round()
                .clamp(1.0, crate::destruction::MOST_METEORS as f32) as u32,
            None if strike => crate::destruction::STRIKE,
            None if has(&SHOWER_WORDS)
                || has(&["meteors", "meteorites", "asteroids", "comets"]) =>
            {
                crate::destruction::SHOWER
            }
            None => 1,
        };
        return Some(done(
            unread_of(
                w,
                &[
                    &METEOR,
                    &SHOWER_WORDS,
                    &HAVOC_GLUE,
                    &DEICTIC,
                    &ONE_BUILDING,
                    &TARGETS,
                    &[
                        "air",
                        "strike",
                        "strikes",
                        "airstrike",
                        "airstrikes",
                        "fall",
                        "falls",
                    ],
                ],
            ),
            Action::Meteors { count, strike },
        ));
    }
    // The building in view brought down ("destroy that building", "make the tower fall", "destroy the
    // building I'm looking at").
    let down = has(&DOWN_VERBS) && has(&["down"]);
    let falls = has(&COLLAPSE);
    if !creatures
        && ((one && (has(&DEMOLISH) || has(&BOOM) || down || falls)) || (down && has(&DEICTIC)))
    {
        return Some(done(
            unread_of(
                w,
                &[
                    &ONE_BUILDING,
                    &DEMOLISH,
                    &BOOM,
                    &DOWN_VERBS,
                    &DEICTIC,
                    &HAVOC_GLUE,
                    &COLLAPSE,
                    &["make", "let"],
                ],
            ),
            Action::DestroyBuilding,
        ));
    }
    // A demolition verb at what is looked at, no building named, is a blast there ("destroy that wall",
    // "destroy this", "destroy it").
    let aimed = has(&DEMOLISH) && (has(&DEICTIC) || has(&TARGETS));
    if !has(&BOOM) && !aimed {
        return None;
    }
    let radius = blast_size(w);
    let sizes: Vec<&str> = BLAST_SIZES
        .iter()
        .flat_map(|s| s.0.iter().copied())
        .collect();
    const METRES: [&str; 7] = ["m", "meter", "meters", "metre", "metres", "radius", "wide"];
    // A bomb on creatures: of a kind named, of any kind ("them", "the creatures").
    if creatures {
        let mut kind = None;
        let mut covered = vec![false; w.len()];
        for (at, n, name) in &named {
            covered[*at..at + n].iter_mut().for_each(|c| *c = true);
            let this = match name {
                Named::Kind(k) => Some(kinds[*k].name.clone()),
                // "The dogs" with no kind of dogs are all the creatures (`dogs_mean_all`).
                Named::New(Species::Dog, _) => None,
                Named::New(_, word) => {
                    return Some(Reading {
                        commands: vec![Command::Say(format!(
                            "There are no {}.",
                            creatures::plural(word)
                        ))],
                        whole: false,
                        rest: Vec::new(),
                    });
                }
            };
            // One bomb, one kind.
            if kind.is_some() && kind != this {
                return Some(nothing());
            }
            kind = this;
        }
        let rest: Vec<String> = w
            .iter()
            .zip(&covered)
            .filter(|(_, c)| !**c)
            .map(|(x, _)| x.clone())
            .collect();
        return Some(done(
            unread_of(
                &rest,
                &[
                    &BOOM,
                    &KILL_WITH,
                    &CREATURE,
                    &DOG,
                    &HAVOC_GLUE,
                    &sizes,
                    &METRES,
                    &["nearest", "group", "pack"],
                ],
            ),
            Action::BombKind {
                kind,
                radius: radius.unwrap_or(NORMAL_BLAST),
            },
        ));
    }
    // A blast where the player looks.
    Some(done(
        unread_of(
            w,
            &[
                &BOOM,
                &HAVOC_GLUE,
                &DEICTIC,
                &TARGETS,
                &sizes,
                &METRES,
                &DEMOLISH,
                &["make", "big"],
            ],
        ),
        Action::Blast(radius.unwrap_or(NORMAL_BLAST)),
    ))
}

/// What the rules make of a line (`read`), before the check that no part is lost.
fn read_line(line: &str, tuning: &Tuning) -> Reading {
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
    if rallies(line) {
        return Reading {
            commands: vec![Command::Act(Action::Rally)],
            whole: true,
            rest: Vec::new(),
        };
    }
    // The weapons: a part whose subject is a weapon ("give me a rocket launcher", "make the pistol
    // automatic", "my gun shoots grenades"), before the destruction's words ("explosive bullets for the
    // rifle", "bigger explosions for the rocket launcher").
    if let Some(reading) = weapon_rules::weapon_wish(line, tuning) {
        return reading;
    }
    // The rest of the world, the player's body, teleports, things on call and the rules of a game (a part
    // with the destruction's words is the destruction's: "rain meteors"; before the city's "snow city").
    if let Some(reading) = world_rules::world_wish(line, tuning) {
        return reading;
    }
    // Destruction: blasts, demolitions, earthquakes, meteors, a rebuild, and its settings (some of them said
    // like statements: "nothing collapses", "my bullets explode").
    if let Some(reading) = destruction_wish(line, tuning) {
        return reading;
    }
    // A side said like a statement is a wish ("the spiders are my friends", "half of the players are
    // neutral").
    if states(line) && side_wish(line, tuning).is_none() {
        return Reading::default();
    }
    // The city's form: building styles, roofs, windows, doors, sizes, trees (with the look's words).
    if let Some(reading) = form_wish(line, tuning) {
        return reading;
    }
    // The city's look: colours, textures, glow, the sky, palettes.
    if let Some(reading) = city_wish(line, tuning) {
        return reading;
    }
    let mut reading = read_parts(line, tuning);
    // A time of day the other rules do not read ("make the dogs faster at night") is named as unread, so the
    // agent gets the line; the rule of the players hiding at night and a clock jump read it.
    let w = words(line);
    let read_it = reading.commands.iter().any(|c| {
        matches!(
            c,
            Command::Tune(Knob::RivalHide, _) | Command::Time(..) | Command::Param(..)
        )
    });
    if !reading.commands.is_empty() && !read_it {
        for i in 0..w.len() {
            if let Some((name, _, _)) = when_at(&w, i)
                && !reading.rest.iter().any(|x| x == name || *x == w[i])
            {
                reading.whole = false;
                reading.rest.push(if w[i] == "tonight" {
                    "tonight".into()
                } else {
                    format!("{} {name}", w[i])
                });
            }
        }
    }
    reading
}

/// The reading of a line about no look or form of the city: one part by `read_one`, several part by part.
fn read_parts(line: &str, tuning: &Tuning) -> Reading {
    let parts = clauses(line, tuning.kinds());
    if let [one] = parts.as_slice() {
        return read_one(one, tuning);
    }
    let mut game = tuning.clone();
    let mut look = TreeLook::default();
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    for (i, part) in parts.iter().enumerate() {
        // "... and keep the bears": nothing is to do for those that stay, nor for a remark that leads the
        // line ("I'm bored, more dogs").
        if spares(part, game.kinds()) || (i == 0 && states(part)) {
            continue;
        }
        let mut reading = read_one(part, &game);
        // A part the rules do not read at all is named by its words.
        if reading.commands.is_empty() && reading.rest.is_empty() {
            reading.rest = words(part)
                .into_iter()
                .filter(|x| !FILL.contains(&x.as_str()))
                .collect();
        }
        all.whole &= reading.whole && !reading.commands.is_empty();
        carry_on(
            &reading.commands,
            &mut Parts {
                tuning: &mut game,
                look: &mut look,
            },
        );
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
        // Less of nothing stays nothing; more of nothing starts from a little.
        Change::Mul(f) if f < 1.0 => now * f,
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
        Command::Tune(Knob::Collapse, _) => match value.round() as i32 {
            0 => "Done. Nothing collapses now: what loses its hold stays up.".into(),
            1 => "Done. Buildings collapse as designed: what loses its hold falls.".into(),
            _ => "Done. Buildings collapse easily now: a weak hold breaks too.".into(),
        },
        Command::Tune(Knob::SmashSize, _) if value == 0.0 => {
            "Done. Creatures cannot break buildings now.".into()
        }
        Command::Tune(Knob::SmashSize, _) => format!(
            "Done. Creatures from size {} smash buildings now (normal {}).",
            game::plain(value),
            game::plain(Knob::SmashSize.default_value())
        ),
        Command::Tune(Knob::BulletBlast, _) if value == 0.0 => {
            "Done. Your bullets are normal again: they do not explode.".into()
        }
        // A plain number in metres, never "times normal".
        Command::Tune(k, _) if k.unit() == Unit::Number => format!(
            "Done. {} is {} m now (normal {} m).",
            capital(k.label()),
            game::plain(value),
            game::plain(k.default_value())
        ),
        Command::Tune(k, _) if k.unit() == Unit::Share => format!(
            "Done. {} is {:.0} percent now.",
            capital(k.label()),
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
            "Done. {} is at {} times normal.",
            capital(k.label()),
            game::plain(value)
        ),
        Command::Heal => "Done. You are fully healed.".into(),
        Command::GiveArtifacts(n) => format!("Done. {n} artifacts added."),
        Command::ResetAll => "Done. Everything is back to normal.".into(),
        Command::Species(s) => format!("Done. The creatures are {} now.", s.plural()),
        Command::CreatureColor(Some((name, _))) => format!("Done. The creatures are {name} now."),
        Command::CreatureColor(None) => "Done. The creatures have their natural colours.".into(),
        Command::EyeColor(Some((name, _))) => format!("Done. Their eyes glow {name}."),
        Command::EyeColor(None) => "Done. Their eyes glow red again.".into(),
        Command::Act(Action::Spawn {
            kind,
            count: 1,
            side,
        }) => {
            let (kind, of) = sided_kind(kind, *side, false);
            format!("Done. {} {kind} is in front of you{of}.", article(&kind))
        }
        Command::Act(Action::Spawn { kind, count, side }) => {
            let (kind, of) = sided_kind(&creatures::plural(kind), *side, true);
            format!(
                "Done. {} {kind} are in front of you{of}.",
                capital(&count_word(*count))
            )
        }
        Command::Act(Action::Rally) if value == 0.0 => "You have no friends near you.".into(),
        Command::Act(Action::Rally) if value == 1.0 => "Done. A friend is coming.".into(),
        Command::Act(Action::Rally) => format!(
            "Done. {} friends are coming.",
            capital(&count_word(value as u32))
        ),
        Command::Act(Action::ClearCreatures(None)) => {
            "Done. Every creature around you drops dead.".into()
        }
        Command::Act(Action::ClearCreatures(Some(kind))) => format!(
            "Done. The {} around you drop dead.",
            creatures::plural(kind)
        ),
        Command::Act(Action::ClearSide(side)) => format!(
            "Done. Every {} creature around you drops dead.",
            match side {
                Side::Enemy => "hostile",
                Side::Neutral => "neutral",
                Side::Friend => "friendly",
            }
        ),
        Command::Act(Action::Blast(r)) if *r == NORMAL_BLAST => "Boom.".into(),
        Command::Act(Action::Blast(r)) if *r >= crate::destruction::MOST_RADIUS => format!(
            "Done. {} explosion in front of you (the biggest there is).",
            capital(&blast_words(*r))
        ),
        Command::Act(Action::Blast(r)) => format!(
            "Done. {} explosion in front of you.",
            capital(&blast_words(*r))
        ),
        Command::Act(Action::BombKind { kind, .. }) => {
            let them = kind
                .as_deref()
                .map_or("creatures".into(), creatures::plural);
            if value > 0.0 {
                format!("Done. A bomb falls on the {them}.")
            } else {
                format!("There are no {them} in view.")
            }
        }
        Command::Act(Action::DestroyBuilding) if value > 0.0 => {
            "Done. That building is coming down.".into()
        }
        Command::Act(Action::DestroyBuilding) => "There is no building in view.".into(),
        Command::Act(Action::Earthquake(_)) => "Done. The earth shakes.".into(),
        Command::Act(Action::Meteors { strike: true, .. }) => {
            "Done. An air strike is coming.".into()
        }
        Command::Act(Action::Meteors { count: 1, .. }) => "Done. A meteor is coming.".into(),
        Command::Act(Action::Meteors { count, .. })
            if *count >= crate::destruction::MOST_METEORS =>
        {
            format!("Done. {count} meteors are coming (the most at once).")
        }
        Command::Act(Action::Meteors { .. }) => "Done. Meteors are coming.".into(),
        Command::Act(Action::LevelCity) if value == 0.0 => {
            "There is no building left to destroy.".into()
        }
        Command::Act(Action::LevelCity) if value == 1.0 => {
            "Done. 1 building is being destroyed.".into()
        }
        Command::Act(Action::LevelCity) => {
            format!("Done. {value:.0} buildings are being destroyed.")
        }
        Command::Act(Action::RebuildCity) => "Done. The city is rebuilt.".into(),
        // The watch words a teleport from where it put the player.
        Command::Act(Action::Teleport(_)) => "Done.".into(),
        Command::Act(Action::Call { thing, side, .. }) => call_words(*thing, value as u32, *side),
        Command::Act(Action::Clear(thing)) if value == 0.0 => {
            format!("There are no {} to take away.", thing.names().1)
        }
        Command::Act(Action::Clear(thing)) => {
            format!("Done. The {} are gone.", thing.names().1)
        }
        Command::Act(Action::RestartRound) => "Done. A new round starts.".into(),
        // The value is 1 when the flashlight was so already.
        Command::Act(Action::Flashlight(on)) => match (*on, value > 0.0) {
            (true, false) => "Done. The flashlight is on.".into(),
            (false, false) => "Done. The flashlight is off.".into(),
            (true, true) => "The flashlight is on already.".into(),
            (false, true) => "The flashlight is off already.".into(),
        },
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
once, now (creatures that come or die, blasts, demolitions, earthquakes, meteors, a rebuild). Change only what the player asks for, but everything they ask for; for more or less pick a new \
value relative to the current one. If nothing fits, reply {\"set\": {}, \"say\": \"<why>\"}.";

/// The colour names the agent may use.
pub(crate) fn color_names() -> String {
    // The first colours only: the creatures' part of the prompt is long (the city's look takes the others).
    let mut names: Vec<&str> = COLORS[..16].iter().map(|c| c.1).collect();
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
    // The destruction actions only for a wish about destruction: the other prompts stay short.
    let havoc = if crate::tuning::about_destruction(line) {
        " Destruction in \"do\", at what the player looks at: {\"blast\": {\"size\": 6}} (radius m: small 1.5, \
         normal 3, big 6, huge 12, nuclear 30); {\"blast\": {\"kind\": \"spider\"}} on the nearest of a kind \
         in view; \"destroy_building\" (the one in view); {\"earthquake\": \"weak|normal|strong\"}; \
         {\"meteors\": 12} (1 to 30); \"level_city\" (every building near); \"rebuild_city\" (repairs all \
         damage; undo does not)."
    } else {
        ""
    };
    // The player's actions (teleports, things on call, a new round) only for a wish about them.
    let player = if about_actions(line) {
        " Player's \"do\": {\"teleport\": \"there|roof|highest|street|pit|pit floor|artifact|home\"} or \
         {\"teleport\": {\"north\": 100, \"up\": 5}} (m); {\"spawn\": {\"what\": \"players|strangers|cars|\
         artifacts|light sticks\", \"count\": 3, \"side\": \"enemy\"}}; {\"clear\": \"cars|strangers|\
         players\"}; \"restart_round\" (not new_game)."
    } else {
        ""
    };
    // The flashlight switched only for a wish about it.
    let lamp = if words(line)
        .iter()
        .any(|x| ["flashlight", "torch", "lamp"].contains(&x.as_str()))
    {
        " {\"flashlight\": true} switches the flashlight on, false off."
    } else {
        ""
    };
    format!(
        "{}Actions, only when asked: heal = true (full health); give_artifacts = 1 to 50; hour = 0 to 24 (time \
         of day); reset_all = true (all settings normal).\n\
         Games, only when asked: save_game = \"<name>\" (true: its name); load_game = \
         \"<name>\"; delete_game = \"<name>\"; list_games = true; new_game = true (as designed); undo = true \
         (takes the last change back), redo = true. {} Saved games: {saved}.\n\
         In \"do\", only when asked: {{\"spawn\": {{\"kind\": \"<name of a kind>\", \"count\": 1 to \
         {SPAWN_MOST}, \"side\": \"friend\" (optional, this pack)}}}} puts creatures in front of the \
         player (a new kind: also under \"creatures\" with \"share\": 0); \"clear_creatures\" kills the \
         living creatures ({{\"clear_creatures\": {{\"side\": \"enemy\"}}}}: of one side); \"rally\" calls \
         the friends near.{havoc}{player}{lamp}\n\
         The player says: \"{line}\"",
        game::schema(parts, line),
        games.describe(),
    )
}

/// Whether every part of a line is about weapons (`weapon_rules::weapons_only`).
pub(crate) fn weapons_only(line: &str, t: &Tuning) -> bool {
    weapon_rules::weapons_only(line, t)
}

/// Whether a line names the player, other players, strangers, cars, artifacts or light sticks: the words it
/// shares with the creatures' wishes ("giant", "fly", "spawn", "eyes") are theirs then.
pub(crate) fn names_other_thing(line: &str) -> bool {
    let w = words(line);
    w.iter().any(|x| {
        let x = x.as_str();
        RIVAL.contains(&x)
            || STRANGER.contains(&x)
            || [
                "me",
                "i",
                "my",
                "myself",
                "car",
                "cars",
                "truck",
                "trucks",
                "artifact",
                "artifacts",
            ]
            .contains(&x)
            || ["stick", "sticks", "lightsticks", "glowsticks"].contains(&x)
    })
}

/// Whether a line is about the player's actions: a teleport, other players, strangers, cars, artifacts or
/// light sticks on call or cleared, a new round, or anything about the player, the world or the rules.
fn about_actions(line: &str) -> bool {
    let w = words(line);
    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
    crate::tuning::about_player(line)
        || crate::rules::about_rules(line)
        || has(&[
            "teleport",
            "tp",
            "warp",
            "restart",
            "over",
            "stranger",
            "strangers",
            "artifact",
        ])
        || has(&RIVAL)
        || (has(&["me"]) && has(&["take", "put", "move", "lift", "bring", "send", "drop"]))
        || has(&["sticks", "stick", "cars", "car", "artifacts"])
}

/// Words before a colour that make it darker or lighter ("dark red", "pale blue").
const SHADES: [&str; 6] = ["dark", "deep", "light", "pale", "bright", "neon"];

/// A colour in words for the city's look: a colour of `COLORS`, with a shade word before it ("dark red",
/// "light blue", "bright green") or "#rrggbb", and its name for the watch ("that colour" for a code). A shaded
/// colour is whole sRGB bytes, so it reads back the same from the document.
pub(crate) fn look_color(text: &str) -> Option<(String, Color)> {
    let s = text.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16)
            .ok()
            .filter(|_| hex.len() == 6)?;
        let [_, r, g, b] = n.to_be_bytes();
        return Some(("that colour".into(), Color::srgb_u8(r, g, b)));
    }
    let w: Vec<String> = words(&s)
        .into_iter()
        .filter(|x| {
            !["the", "a", "colour", "color", "coloured", "colored", "ish"].contains(&x.as_str())
        })
        .collect();
    let (shade, word) = match w.as_slice() {
        [one] => (None, one),
        [shade, one] if SHADES.contains(&shade.as_str()) => (Some(shade.as_str()), one),
        _ => return None,
    };
    let (_, name, (r, g, b)) = COLORS.iter().find(|c| c.0 == word.as_str())?;
    let c = Color::srgb(*r, *g, *b);
    let Some(shade) = shade else {
        return Some(((*name).to_string(), c));
    };
    let mut h = Hsla::from(c);
    match shade {
        "dark" => h.lightness *= 0.5,
        "deep" => {
            h.lightness *= 0.7;
            h.saturation = (h.saturation * 1.15).min(1.0);
        }
        "light" => h.lightness += (1.0 - h.lightness) * 0.45,
        "pale" => {
            h.lightness += (1.0 - h.lightness) * 0.55;
            h.saturation *= 0.6;
        }
        _ => {
            h.saturation = h.saturation.max(0.9);
            h.lightness = h.lightness.clamp(0.5, 0.62);
        }
    }
    let shade = if shade == "neon" { "bright" } else { shade };
    Some((
        format!("{shade} {name}"),
        crate::look::quantize(Color::from(h)),
    ))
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
/// An agent's action about the player and the things on call: "restart_round"; `{"teleport": "roof"}`,
/// `{"teleport": {"north": 100}}` (north, south, east, west, up, down in metres), `{"flashlight": true}`, `{"action": "teleport",
/// "to": "pit"}`; `{"spawn": {"what": "players", "count": 3, "side": "enemy"}}` (players, strangers, cars,
/// artifacts, light sticks; `kind` may name them too); `{"clear": "cars"}` (cars, strangers, players). None
/// for any other action (a creature's spawn or clear).
fn player_action(v: &Value) -> Option<Action> {
    use crate::calls::Thing;
    use crate::teleport::Place;
    let restarts =
        |name: &str| ["restart_round", "restart", "new_round", "start_over"].contains(&name.trim());
    let map = match v {
        Value::String(name) if restarts(name) => return Some(Action::RestartRound),
        Value::Object(map) => map,
        _ => return None,
    };
    let what = map
        .get("action")
        .or_else(|| map.get("do"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if restarts(what)
        || map
            .get("restart_round")
            .is_some_and(|v| v != &Value::Bool(false))
    {
        return Some(Action::RestartRound);
    }
    // The flashlight on or off: {"flashlight": true}, {"flashlight": "off"}.
    if let Some(on) = map.get("flashlight") {
        return match on {
            Value::Bool(on) => Some(Action::Flashlight(*on)),
            Value::String(x) if ON.contains(&x.as_str()) => Some(Action::Flashlight(true)),
            Value::String(x) if OFF.contains(&x.as_str()) => Some(Action::Flashlight(false)),
            _ => None,
        };
    }
    // A teleport: a place's word, or metres in compass directions and up / down.
    let to = map.get("teleport").or_else(|| {
        (what == "teleport").then(|| map.get("to").or_else(|| map.get("place")).unwrap_or(v))
    });
    if let Some(to) = to {
        if let Some(place) = to.as_str().and_then(Place::from_word) {
            return Some(Action::Teleport(place));
        }
        let dirs = [
            ("north", Vec3::NEG_Z),
            ("south", Vec3::Z),
            ("east", Vec3::X),
            ("west", Vec3::NEG_X),
            ("up", Vec3::Y),
            ("down", Vec3::NEG_Y),
        ];
        let off: Vec3 = dirs
            .iter()
            .filter_map(|(k, d)| to.get(*k).and_then(agent_number).map(|n| *d * n))
            .sum();
        return (off != Vec3::ZERO && off.is_finite())
            .then_some(Action::Teleport(Place::Move(off)));
    }
    // Things on call: by `what`, else by a `kind` that names one.
    let spawn = map
        .get("spawn")
        .or((what == "spawn" || what == "call").then_some(v));
    if let Some(spawn) = spawn {
        let thing = ["what", "kind", "name", "thing"]
            .iter()
            .find_map(|k| spawn.get(*k).and_then(Value::as_str))
            .or_else(|| spawn.as_str())
            .and_then(Thing::from_word)?;
        let n = spawn.get("count").or_else(|| map.get("count"));
        let count = n
            .and_then(agent_number)
            .unwrap_or(1.0)
            .round()
            .clamp(1.0, crate::calls::CALL_MOST as f32) as u32;
        let side = ["side", "sides"]
            .iter()
            .find_map(|k| spawn.get(*k).or_else(|| map.get(*k)))
            .and_then(Sides::from_json)
            .and_then(Sides::only);
        return Some(Action::Call { thing, count, side });
    }
    // All cars, strangers or other players taken away.
    let clear = map
        .get("clear")
        .or_else(|| map.get("remove"))
        .or_else(|| (what == "clear" || what == "remove").then(|| map.get("what").unwrap_or(v)))?;
    let thing = clear
        .as_str()
        .or_else(|| clear.get("what").and_then(Value::as_str))
        .and_then(Thing::from_word)?;
    matches!(thing, Thing::Cars | Thing::Strangers | Thing::Players).then_some(Action::Clear(thing))
}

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
    let rallies = |name: &str| ["rally", "call_friends", "friends_to_me"].contains(&name.trim());
    let named = |v: &Value| v.as_str().and_then(creatures::clean_name);
    // The kind to clear; a word for all of them is no kind.
    let of_kind = |v: &Value| {
        named(v).filter(|k| !["all", "every", "everything", "creatures"].contains(&k.as_str()))
    };
    let mut out = Vec::new();
    for action in list {
        if let Some(a) = player_action(action) {
            out.push(a);
            continue;
        }
        match action {
            Value::String(name) if clears(name) => out.push(Action::ClearCreatures(None)),
            Value::String(name) if name.trim() == "kill_enemies" => {
                out.push(Action::ClearSide(Side::Enemy))
            }
            Value::String(name) if rallies(name) => out.push(Action::Rally),
            Value::Object(map) => {
                let what = map.get("action").or_else(|| map.get("do"));
                let what = what.and_then(Value::as_str).unwrap_or_default();
                if let Some(spawn) = map.get("spawn").or((what == "spawn").then_some(action)) {
                    let kind = spawn.get("kind").or_else(|| spawn.get("name"));
                    let kind = kind.and_then(named).or_else(|| named(spawn));
                    let n = spawn.get("count").or_else(|| map.get("count"));
                    // A side for this pack only: a word ("friendly", "ally", "hostile").
                    let side = ["side", "sides"]
                        .iter()
                        .find_map(|k| spawn.get(*k).or_else(|| map.get(*k)))
                        .and_then(Sides::from_json)
                        .and_then(Sides::only);
                    out.extend(kind.map(|kind| Action::Spawn {
                        kind,
                        count: count(n),
                        side,
                    }));
                } else if rallies(what)
                    || map
                        .iter()
                        .any(|(k, v)| rallies(k) && agent_number(v).is_none_or(|n| n > 0.5))
                {
                    out.push(Action::Rally);
                } else if let Some(v) = map.iter().find(|(k, _)| clears(k)).map(|(_, v)| v) {
                    // All of them (true), those of a side ({"side": "enemy"}), or those of a kind by
                    // its name.
                    let side = v
                        .get("side")
                        .and_then(Sides::from_json)
                        .and_then(Sides::only);
                    match agent_number(v) {
                        _ if side.is_some() => out.extend(side.map(Action::ClearSide)),
                        Some(n) if n > 0.5 => out.push(Action::ClearCreatures(None)),
                        Some(_) => {}
                        None => {
                            out.push(Action::ClearCreatures(of_kind(v.get("kind").unwrap_or(v))))
                        }
                    }
                } else if clears(what) {
                    // Those of a side ({"action": "clear_creatures", "side": "enemy"}), else of a kind or all.
                    let side = map
                        .get("side")
                        .and_then(Sides::from_json)
                        .and_then(Sides::only);
                    out.push(match side {
                        Some(side) => Action::ClearSide(side),
                        None => Action::ClearCreatures(map.get("kind").and_then(of_kind)),
                    });
                } else if let Some(action) = havoc_named(what, action) {
                    out.push(action);
                } else {
                    out.extend(map.iter().find_map(|(k, v)| havoc_named(k, v)));
                }
            }
            Value::String(name) => out.extend(havoc_named(name, &Value::Bool(true))),
            _ => {}
        }
    }
    out
}

/// A destruction action of the agent by its name and value: "blast" (a radius, a size word, or {"size":
/// 6, "radius": 6, "at": "look", "kind": "spider"}; "explosion", "explode", "bomb", "boom" too),
/// "destroy_building", "earthquake" ("weak", "normal", "strong", 0 to 2, true), "meteors" (a count, true:
/// a shower; "meteor" one), "air_strike", "level_city", "rebuild_city". None for any other name, or a
/// value that turns it off.
fn havoc_named(name: &str, v: &Value) -> Option<Action> {
    let name = name.trim().to_lowercase().replace([' ', '-'], "_");
    let off = matches!(v, Value::Bool(false)) || agent_number(v).is_some_and(|n| n <= 0.0);
    // A size: metres, or a word of `BLAST_SIZES`.
    let size = |v: &Value| {
        let metres = agent_number(v)
            .filter(|n| *n > 0.0)
            .map(|n| n.clamp(0.5, crate::destruction::MOST_RADIUS));
        match v {
            Value::String(s) => blast_size(&words(s)).or(metres),
            _ => metres,
        }
    };
    match name.as_str() {
        "blast" | "explosion" | "explode" | "bomb" | "boom" | "blow_up" | "nuke" => {
            if matches!(v, Value::Bool(false)) {
                return None;
            }
            let radius = ["size", "radius"]
                .iter()
                .find_map(|k| v.get(*k).and_then(size))
                .or_else(|| {
                    (!v.is_object() && !v.is_boolean())
                        .then(|| size(v))
                        .flatten()
                })
                .or((name == "nuke").then_some(30.0))
                .unwrap_or(NORMAL_BLAST);
            let kind = v.get("kind").or_else(|| v.get("creatures"));
            match kind {
                Some(k) => {
                    let kind = k.as_str().and_then(creatures::clean_name).filter(|k| {
                        !["all", "any", "creatures", "creature", "them"].contains(&k.as_str())
                    });
                    Some(Action::BombKind { kind, radius })
                }
                None => Some(Action::Blast(radius)),
            }
        }
        "destroy_building" | "demolish" | "demolish_building" if !off => {
            Some(Action::DestroyBuilding)
        }
        "earthquake" | "quake" if !off => {
            let strength = match v {
                Value::String(s) => {
                    let w = words(s);
                    let has = |list: &[&str]| w.iter().any(|x| list.contains(&x.as_str()));
                    if has(&WEAK_QUAKE) {
                        0
                    } else if has(&STRONG_QUAKE) {
                        2
                    } else {
                        1
                    }
                }
                Value::Number(_) => agent_number(v).map_or(1, |n| n.round().clamp(0.0, 2.0) as u8),
                v => v
                    .get("strength")
                    .and_then(|s| havoc_named("earthquake", s))
                    .map_or(1, |a| match a {
                        Action::Earthquake(s) => s,
                        _ => 1,
                    }),
            };
            Some(Action::Earthquake(strength))
        }
        "meteors" | "meteor" | "meteor_shower" | "air_strike" | "airstrike" if !off => {
            let strike = name.contains("strike");
            let n = v.get("count").map_or(v, |c| c);
            let count = match n {
                Value::Number(_) | Value::String(_) => agent_number(n),
                _ => None,
            };
            let count = count.map_or(
                match name.as_str() {
                    "meteor" => 1,
                    _ if strike => crate::destruction::STRIKE,
                    _ => crate::destruction::SHOWER,
                },
                |n| {
                    n.round()
                        .clamp(1.0, crate::destruction::MOST_METEORS as f32)
                        as u32
                },
            );
            Some(Action::Meteors { count, strike })
        }
        "level_city" | "level_the_city" | "destroy_everything" | "flatten_city" if !off => {
            Some(Action::LevelCity)
        }
        "rebuild_city" | "rebuild" | "repair_city" | "repair" if !off => Some(Action::RebuildCity),
        _ => None,
    }
}

/// The names of the agent's answer that are read alone even inside "do" ({"do": [{"hour": 22}]}).
const FLAT_ACTIONS: [&str; 10] = [
    "hour",
    "heal",
    "give_artifacts",
    "reset_all",
    "save_game",
    "load_game",
    "new_game",
    "undo",
    "redo",
    "list_games",
];

/// Sections the agent may give inside another one ({"weapons": {"equipped": "shotgun"}}).
const HOISTED: [&str; 2] = ["equipped", "rival_weapon"];

/// The agent's answer as commands and its sentence for the player (unknown names and bad values are
/// skipped; the JSON may be wrapped in other text or a code fence). Names are read from `set` and from next to
/// it; the sections of the game document become one `Command::Patch`, applied together; `do` (also `spawn` and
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
                // A name the prompt lists apart ("hour", "heal", "save_game") put into "do" is read as
                // that name: {"do": [{"hour": 22}]} sets the time.
                let list = match v {
                    Value::Array(list) => list.clone(),
                    one => vec![one.clone()],
                };
                let (flat, acts): (Vec<Value>, Vec<Value>) =
                    list.into_iter().partition(|a| match a {
                        Value::String(s) => FLAT_ACTIONS.contains(&s.trim()),
                        Value::Object(m) => {
                            !m.is_empty() && m.keys().all(|k| FLAT_ACTIONS.contains(&k.as_str()))
                        }
                        _ => false,
                    });
                commands.extend(
                    agent_actions(&Value::Array(acts))
                        .into_iter()
                        .map(Command::Act),
                );
                for a in flat {
                    let a = match a {
                        Value::String(s) => serde_json::json!({ s.trim(): true }),
                        object => object,
                    };
                    commands.extend(agent_reply(&a.to_string()).0);
                }
                None
            }
            "spawn" | "clear_creatures" | "rally" | "blast" | "explosion" | "bomb"
            | "destroy_building" | "earthquake" | "meteors" | "meteor" | "meteor_shower"
            | "air_strike" | "level_city" | "rebuild_city" => {
                let mut action = Map::new();
                action.insert(name.clone(), v.clone());
                let action = Value::Object(action);
                commands.extend(agent_actions(&action).into_iter().map(Command::Act));
                None
            }
            // The sections of the document go into one patch, so they are applied together (a kind's own
            // side wins over the side of all creatures, `game::apply`).
            key if game::is_section(key) => {
                // The weapon in hand or the other players' weapon given inside the arsenal ({"weapons":
                // {"equipped": "shotgun"}}) is its own section; what is left of the arsenal only when
                // something is. (Not every section: "sides" has a field "creatures".)
                let mut parts = vec![(name.clone(), v.clone())];
                if let Value::Object(inner) = v
                    && inner
                        .keys()
                        .any(|k| k != name && HOISTED.contains(&k.as_str()))
                {
                    let (own, other): (Map<String, Value>, Map<String, Value>) = inner
                        .clone()
                        .into_iter()
                        .partition(|(k, _)| k == name || !HOISTED.contains(&k.as_str()));
                    parts = other.into_iter().collect();
                    if !own.is_empty() {
                        parts.push((name.clone(), Value::Object(own)));
                    }
                }
                let merged = commands.iter_mut().find_map(|c| match c {
                    Command::Patch(Value::Object(patch)) => Some(patch),
                    _ => None,
                });
                match merged {
                    Some(patch) => {
                        patch.extend(parts);
                        None
                    }
                    None => Some(Command::Patch(Value::Object(parts.into_iter().collect()))),
                }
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
            "undo" => truthy.then_some(Command::Game(GameOp::Undo)),
            "redo" => truthy.then_some(Command::Game(GameOp::Redo)),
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
        Command::ResetAll
        | Command::Game(GameOp::New | GameOp::Load(_) | GameOp::Undo | GameOp::Redo) => 0,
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
        .find(|(word, value)| {
            *value == n as f32 && !["dozen", "hundred", "thousand"].contains(word)
        })
        .map_or_else(|| n.to_string(), |(word, _)| (*word).to_string())
}

/// The answer to a call: "Done. Three enemy players are in front of you.", "Done. A car is in front of
/// you.", "No room for more strangers." (none came).
fn call_words(thing: crate::calls::Thing, n: u32, side: Option<Side>) -> String {
    use crate::calls::Thing;
    let (one, many) = thing.names();
    let adjective = match side {
        Some(Side::Enemy) => "enemy ",
        Some(Side::Friend) => "friendly ",
        Some(Side::Neutral) => "neutral ",
        None => "",
    };
    // "enemy players" rather than "enemy other players".
    let (one, many) = match (thing, side) {
        (Thing::Players, Some(_)) => ("player", "players"),
        _ => (one, many),
    };
    match n {
        0 => format!("No room for more {many}."),
        1 => format!(
            "Done. {} {adjective}{one} is in front of you.",
            if adjective.starts_with('e') || (adjective.is_empty() && one.starts_with('a')) {
                "An"
            } else {
                "A"
            }
        ),
        _ => format!(
            "Done. {} {adjective}{many} are in front of you.",
            capital(&count_word(n))
        ),
    }
}

/// A kind's name for a spawn of a side, and what that side does for the player: ("friendly bears", ": they
/// fight for you"), ("neutral horses", ""), ("hostile rats", "").
fn sided_kind(name: &str, side: Option<Side>, many: bool) -> (String, &'static str) {
    match side {
        None => (name.to_string(), ""),
        Some(Side::Friend) if many => (format!("friendly {name}"), ": they fight for you"),
        Some(Side::Friend) => (format!("friendly {name}"), ": it fights for you"),
        Some(Side::Neutral) => (format!("neutral {name}"), ""),
        Some(Side::Enemy) => (format!("hostile {name}"), ""),
    }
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

    /// The `city` patch the rules read in a line (the line read whole, one patch first).
    fn city_of(line: &str, t: &Tuning) -> Value {
        let reading = read(line, t);
        assert!(reading.whole, "{line}: not whole: {reading:?}");
        match reading.commands.first() {
            Some(Command::Patch(doc)) => doc["city"].clone(),
            other => panic!("{line}: {other:?}"),
        }
    }

    /// Wishes about the city's look: colours, textures, glow, shine, the sky, palettes, the design again.
    #[test]
    fn city_look_by_rules() {
        let t = Tuning::default();
        for (line, want) in [
            (
                "make all buildings red",
                json!({"colors": {"walls": "red"}}),
            ),
            (
                "paint the walls blue and yellow",
                json!({"colors": {"walls": ["blue", "yellow"]}}),
            ),
            (
                "red, white and blue buildings",
                json!({"colors": {"walls": ["red", "white", "blue"]}}),
            ),
            (
                "random building colours",
                json!({"colors": {"walls": "random"}}),
            ),
            ("black streets", json!({"colors": {"streets": "black"}})),
            ("pink grass", json!({"colors": {"grass": "pink"}})),
            (
                "make the water green",
                json!({"colors": {"water": "green"}}),
            ),
            ("white floors", json!({"colors": {"floors": "white"}})),
            ("golden stairs", json!({"colors": {"stairs": "gold"}})),
            ("dark red roofs", json!({"colors": {"floors": "dark red"}})),
            (
                "make the tree trunks white",
                json!({"colors": {"trunks": "white"}}),
            ),
            (
                "paint the inner walls orange",
                json!({"colors": {"interior": "orange"}}),
            ),
            ("silver railings", json!({"colors": {"metal": "silver"}})),
            ("brick buildings", json!({"textures": {"walls": "brick"}})),
            ("wooden floors", json!({"textures": {"floors": "wood"}})),
            ("stone buildings", json!({"textures": {"walls": "stone"}})),
            ("glowing buildings", json!({"glow": {"walls": 2}})),
            ("make the streets glow", json!({"glow": {"streets": 2}})),
            ("make the buildings glow 4", json!({"glow": {"walls": 4}})),
            (
                "make the buildings stop glowing",
                json!({"glow": {"walls": 0}}),
            ),
            ("shiny buildings", json!({"shine": {"walls": 1}})),
            ("neon city", json!({"palette": "neon"})),
            ("snow world", json!({"palette": "snow"})),
            ("make it a desert", json!({"palette": "desert"})),
            ("lava world", json!({"palette": "lava"})),
            ("black and white world", json!({"palette": "noir"})),
            (
                "turn the city into a golden city",
                json!({"palette": "gold"}),
            ),
            ("blood moon", json!({"palette": "blood_moon"})),
            ("make the sky green", json!({"sky": {"day": "green"}})),
            (
                "make the night sky purple",
                json!({"sky": {"night": "purple"}}),
            ),
            ("red fog", json!({"sky": {"fog": "red"}})),
            ("purple sun", json!({"sky": {"sun": "purple"}})),
            ("pink clouds", json!({"sky": {"clouds": "pink"}})),
            (
                "brighter nights",
                json!({"sky": {"night_ambient": 2, "moon_brightness": 2}}),
            ),
            (
                "darker nights",
                json!({"sky": {"night_ambient": 0.5, "moon_brightness": 0.5}}),
            ),
            (
                "pitch black nights",
                json!({"sky": {"night_ambient": 0, "moon_brightness": 0}}),
            ),
            (
                "make the nights three times brighter",
                json!({"sky": {"night_ambient": 3, "moon_brightness": 3}}),
            ),
            (
                "brighter days",
                json!({"sky": {"day_ambient": 1.5, "sun_brightness": 1.5}}),
            ),
            ("back to the normal colours", json!({"palette": "natural"})),
            ("normal city look", json!({"palette": "natural"})),
            (
                "red walls and black streets",
                json!({"colors": {"walls": "red", "streets": "black"}}),
            ),
            (
                "make the walls red and the streets black",
                json!({"colors": {"walls": "red", "streets": "black"}}),
            ),
            (
                "make the walls red, the streets black",
                json!({"colors": {"walls": "red", "streets": "black"}}),
            ),
            (
                "make the buildings and the streets red",
                json!({"colors": {"walls": "red", "streets": "red"}}),
            ),
            (
                "glowing buildings and black streets",
                json!({"colors": {"streets": "black"}, "glow": {"walls": 2}}),
            ),
            (
                "I want light blue houses please",
                json!({"colors": {"walls": "light blue"}}),
            ),
        ] {
            assert_eq!(city_of(line, &t), want, "{line}");
        }
        // The normal sky: every colour and light of the sky.
        let sky = city_of("normal sky again", &t);
        assert_eq!(sky["sky"]["day"], "natural");
        assert_eq!(sky["sky"]["fog"], "natural");
        assert_eq!(sky["sky"]["night_ambient"], 1);
        // Brighter again from where it is: the nights twice as bright as now.
        let mut d = Design::default();
        carry(&read("brighter nights", &d.tuning).commands, &mut d);
        let again = city_of("brighter nights", &d.tuning);
        assert_eq!(again["sky"]["night_ambient"], 4);
        // Every rule's patch applies without a skip, and the palettes and colours really change the look.
        let mut d = Design::default();
        for line in [
            "neon city",
            "make all buildings red",
            "brighter nights",
            "brick buildings",
        ] {
            let reading = read(line, &d.tuning);
            let Command::Patch(doc) = &reading.commands[0] else {
                panic!("{line}")
            };
            let report = game::apply(doc, &mut d.parts());
            assert!(
                report.skipped.is_empty() && !report.changed.is_empty(),
                "{line}: {report:?}"
            );
        }
        assert!(!d.tuning.city.designed());
        // A setting of the city with a colour; a part about the trees read by their rule.
        let reading = read("make the buildings taller and red", &t);
        assert!(reading.whole, "{reading:?}");
        assert_eq!(
            reading.commands[0],
            Command::Patch(json!({"city": {"colors": {"walls": "red"}}}))
        );
        assert!(matches!(
            reading.commands[1],
            Command::Tune(Knob::BuildingHeight, _)
        ));
        let reading = read("make the buildings blue and the trees red", &t);
        assert!(reading.whole, "{reading:?}");
        assert_eq!(
            reading.commands[0],
            Command::Patch(json!({"city": {"colors": {"walls": "blue"}}}))
        );
        assert!(matches!(
            reading.commands[1],
            Command::TreeColor(Some(("red", _)))
        ));
        // Questions, remarks and negations do nothing; old wordings keep their meaning.
        for line in [
            "why is the sky blue?",
            "the buildings are red",
            "are the streets black?",
            "what colour is the sky",
            "the sky is green",
        ] {
            assert!(read(line, &t).commands.is_empty(), "{line}");
        }
        for line in [
            "don't make the buildings red",
            "make all buildings red except the towers",
        ] {
            let reading = read(line, &t);
            assert!(
                reading.commands.is_empty() && !reading.whole,
                "{line}: {reading:?}"
            );
        }
        for line in [
            "purple dogs",
            "blue eyes",
            "make the dogs glow",
            "make the spiders metal",
        ] {
            let cmds = read(line, &t).commands;
            let city = cmds
                .iter()
                .any(|c| matches!(c, Command::Patch(doc) if doc.get("city").is_some()));
            assert!(!cmds.is_empty() && !city, "{line}: {cmds:?}");
        }
        // "red trees" reads as it did before the city's look (no wish without a command word).
        assert!(
            read("red trees", &t)
                .commands
                .iter()
                .all(|c| !matches!(c, Command::Patch(_)))
        );
        assert!(matches!(
            read("make the trees red", &t).commands[..],
            [Command::TreeColor(Some(("red", _)))]
        ));
        assert!(matches!(
            read("more fog", &t).commands[..],
            [Command::Tune(Knob::Fog, _)]
        ));
        assert!(matches!(
            read("make the buildings taller", &t).commands[..],
            [Command::Tune(Knob::BuildingHeight, _)]
        ));
        assert!(matches!(
            read("more towers", &t).commands[..],
            [Command::Tune(Knob::Towers, _)]
        ));
        assert!(matches!(
            read("make it night", &t).commands[..],
            [Command::Time(..)]
        ));
        // No word of the look is a creature's.
        for (_, nouns) in LOOK_NOUNS {
            for n in nouns {
                assert!(!foreign_word(n, t.kinds()), "{n}");
            }
        }
    }

    /// The agent's answers about the city's look apply, sloppy ones too; the prompt explains the city only
    /// for a wish about it and stays short.
    #[test]
    fn agent_city_answers() {
        let mut d = Design::default();
        for (answer, check) in [
            (
                r#"{"city": {"colours": {"buildings": "red", "streets": ["black"]}}, "say": "Red."}"#,
                "/city/colors/walls",
            ),
            (
                r#"{"city": {"palette": "neon", "sky": {"nights": 3}}}"#,
                "/city/sky/moon_brightness",
            ),
            (
                r#"{"city": {"colors": {"walls": "blue, yellow"}, "glow": {"walls": 3}}}"#,
                "/city/glow/walls",
            ),
            (
                r#"{"city": {"walls": ["green"], "sky": {"day": ["pink", "red"]}}}"#,
                "/city/sky/day",
            ),
        ] {
            let (cmds, _) = agent_reply(answer);
            let Some(Command::Patch(doc)) = cmds.first() else {
                panic!("{answer}: {cmds:?}")
            };
            let report = game::apply(doc, &mut d.parts());
            assert!(report.skipped.is_empty(), "{answer}: {report:?}");
            let full = game::document(&d.parts(), true);
            assert!(
                full.pointer(check).is_some_and(|v| *v != json!("natural")),
                "{answer}: {full}"
            );
        }
        let full = game::document(&d.parts(), true);
        assert_eq!(full["city"]["colors"]["walls"], "green");
        assert_eq!(full["city"]["sky"]["day"], "pink");
        // Unknown groups and textures are skipped and named.
        let (cmds, _) = agent_reply(
            r#"{"city": {"colors": {"towers": "red", "clouds2": "red"}, "textures": {"walls": "lava"}}}"#,
        );
        let Some(Command::Patch(doc)) = cmds.first() else {
            panic!()
        };
        let report = game::apply(doc, &mut d.parts());
        assert_eq!(report.skipped.len(), 2, "{report:?}");
        let mut d = Design::default();
        let wish = "make the buildings red and the sky green";
        let prompt = agent_prompt(&d.parts(), &no_games(), wish);
        println!("agent prompt for \"{wish}\": {} characters", prompt.len());
        assert!(
            prompt.contains("City look") && prompt.contains("blood_moon"),
            "{prompt}"
        );
        assert!(
            prompt.len() < 9500,
            "the prompt has {} characters",
            prompt.len()
        );
        let other = agent_prompt(&d.parts(), &no_games(), "make the dogs faster");
        assert!(!other.contains("City look"));
    }

    /// The agent's answers about the city's form apply (under `form` and next to it); the prompt explains the
    /// form only for a wish about it and stays short.
    #[test]
    fn agent_city_form_answers() {
        let mut d = Design::default();
        for (answer, check, want) in [
            (
                r#"{"city": {"form": {"styles": ["pyramid", "ruin"], "roofs": "spire"}}, "say": "Ok."}"#,
                "/city/form/styles/pyramid",
                json!(1),
            ),
            (
                r#"{"city": {"form": {"windows": {"share": 0}, "trees": {"size": 5}}}}"#,
                "/city/form/trees/size",
                json!(5),
            ),
            (
                r#"{"city": {"styles": {"stilts": 2}, "max_floors": 60, "colors": {"walls": "red"}}}"#,
                "/city/form/max_floors",
                json!(60),
            ),
            (
                r#"{"city": {"form": {"footprint": 0.5, "parks": 3, "doors": 1.5}}}"#,
                "/city/form/doors/width",
                json!(1.5),
            ),
        ] {
            let (cmds, _) = agent_reply(answer);
            let Some(Command::Patch(doc)) = cmds.first() else {
                panic!("{answer}: {cmds:?}")
            };
            let report = game::apply(doc, &mut d.parts());
            assert!(report.skipped.is_empty(), "{answer}: {report:?}");
            let full = game::document(&d.parts(), true);
            assert_eq!(full.pointer(check), Some(&want), "{answer}: {full}");
        }
        let saved = game::document(&d.parts(), false);
        assert_eq!(saved["city"]["form"]["styles"]["stilts"], 2);
        assert_eq!(saved["city"]["colors"]["walls"], "red");
        let wish = "turn the buildings into pyramids with spires and no windows";
        let prompt = agent_prompt(&d.parts(), &no_games(), wish);
        println!("agent prompt for \"{wish}\": {} characters", prompt.len());
        assert!(prompt.contains("City form") && prompt.contains("max_floors"));
        assert!(
            prompt.len() < 9500,
            "the prompt has {} characters",
            prompt.len()
        );
        // Roof forms, parks and plazas next to "styles" are the form's, not colours of the roofs; a roof colour
        // stays a colour.
        let mut c = Design::default();
        for answer in [
            r#"{"city": {"styles": "pyramid", "roofs": "spire", "plazas": 0.5}}"#,
            r#"{"city": {"roof": ["gable", "tiers"], "parks": 2}}"#,
        ] {
            let (cmds, _) = agent_reply(answer);
            let Some(Command::Patch(doc)) = cmds.first() else {
                panic!("{answer}: {cmds:?}")
            };
            let report = game::apply(doc, &mut c.parts());
            assert!(report.skipped.is_empty(), "{answer}: {report:?}");
        }
        let saved = game::document(&c.parts(), false);
        assert_eq!(saved["city"]["form"]["roofs"]["gable"], 1, "{saved}");
        assert_eq!(saved["city"]["form"]["styles"]["pyramid"], 1, "{saved}");
        assert_eq!(saved["city"]["form"]["parks"], 2, "{saved}");
        assert_eq!(saved["city"]["form"]["plazas"], 0.5, "{saved}");
        assert_eq!(saved["city"].get("colors"), None, "{saved}");
        let mut c = Design::default();
        let (cmds, _) = agent_reply(r#"{"city": {"roofs": "red"}}"#);
        let Some(Command::Patch(doc)) = cmds.first() else {
            panic!("{cmds:?}")
        };
        game::apply(doc, &mut c.parts());
        assert_eq!(
            game::document(&c.parts(), false)["city"]["colors"]["floors"],
            "red"
        );
        // A wish for the city as a whole gets the form's part too, and stays short.
        for wish in [
            "give the city a medieval look",
            "make the city like tokyo at night",
        ] {
            let prompt = agent_prompt(&d.parts(), &no_games(), wish);
            println!("agent prompt for \"{wish}\": {} characters", prompt.len());
            assert!(prompt.contains("City form") && prompt.contains("City look"));
            assert!(prompt.len() < 9500, "{wish}: {} characters", prompt.len());
        }
        let mut d = Design::default();
        let look = agent_prompt(&d.parts(), &no_games(), "make the buildings red");
        assert!(!look.contains("City form"));
        // Realistic and sloppy answers: a style as a word, a list, weights; unknown names skipped and named.
        let mut d = Design::default();
        for (answer, check, want) in [
            (
                r#"{"city": {"form": {"styles": "pyramids", "windows": {"share": 0}}, "glow": {"walls": 2}}, "say": "Glowing pyramids."}"#,
                "/city/form/styles/pyramid",
                json!(1),
            ),
            (
                r#"{"city": {"form": {"style": ["Ruins", "bunker"]}}}"#,
                "/city/form/styles/bunker",
                json!(1),
            ),
            (
                r#"{"city": {"form": {"styles": {"stilts": "3", "blocks": 1}, "roof": "pointed"}}}"#,
                "/city/form/roofs/spire",
                json!(1),
            ),
            (
                r#"{"city": {"building_styles": "mixed", "max_floors": "45", "trees": 3}}"#,
                "/city/form/trees/count",
                json!(3),
            ),
        ] {
            let (cmds, _) = agent_reply(answer);
            let Some(Command::Patch(doc)) = cmds.first() else {
                panic!("{answer}: {cmds:?}")
            };
            let report = game::apply(doc, &mut d.parts());
            assert!(report.skipped.is_empty(), "{answer}: {report:?}");
            assert!(
                report.changed.iter().any(|c| c == game::REBUILT),
                "{report:?}"
            );
            let full = game::document(&d.parts(), true);
            assert_eq!(full.pointer(check), Some(&want), "{answer}: {full}");
        }
        assert_eq!(d.tuning.form.max_floors(), 45);
        assert_eq!(d.tuning.city.group(Group::Walls).glow, 2.0);
        let (cmds, _) = agent_reply(
            r#"{"city": {"form": {"styles": {"castle": 1, "pyramid": 2}, "roofs": "dome", "chimneys": 2}}}"#,
        );
        let Some(Command::Patch(doc)) = cmds.first() else {
            panic!("{cmds:?}")
        };
        let report = game::apply(doc, &mut d.parts());
        assert_eq!(report.skipped.len(), 3, "{report:?}");
        for name in ["castle", "dome", "chimneys"] {
            assert!(
                report.skipped.iter().any(|s| s.contains(name)),
                "{report:?}"
            );
        }
        assert_eq!(d.tuning.form.styles[Style::Pyramid as usize], 2.0);
        // A wish about the look and the form gets both parts of the prompt, and it stays short.
        let mut d = Design::default();
        let wish = "a city of glowing pyramids with no windows";
        let prompt = agent_prompt(&d.parts(), &no_games(), wish);
        println!("agent prompt for \"{wish}\": {} characters", prompt.len());
        assert!(prompt.contains("City form") && prompt.contains("City look"));
        assert!(prompt.contains("glowing pyramids with no windows\": {\"city\""));
        assert!(
            prompt.len() < 9500,
            "the prompt has {} characters",
            prompt.len()
        );
    }

    /// The city's form as the rules read it: each wording gives the document these values (from the design).
    #[test]
    fn city_form_by_rules() {
        let style = |s: &str| format!("/city/form/styles/{s}");
        let roof = |r: &str| format!("/city/form/roofs/{r}");
        let one = |p: String, v: Value| vec![(p, v)];
        let cases: Vec<(&str, Vec<(String, Value)>)> = vec![
            (
                "make the buildings pyramids",
                vec![(style("pyramid"), json!(1)), (style("blocks"), json!(0))],
            ),
            ("pyramid city", one(style("pyramid"), json!(1))),
            ("stepped buildings", one(style("stepped"), json!(1))),
            ("buildings on stilts", one(style("stilts"), json!(1))),
            ("put the houses on stilts", one(style("stilts"), json!(1))),
            ("turn the city into ruins", one(style("ruin"), json!(1))),
            ("ruined city", one(style("ruin"), json!(1))),
            ("bunkers", one(style("bunker"), json!(1))),
            ("only bunkers", one(style("bunker"), json!(1))),
            ("thin towers", one(style("slender"), json!(1))),
            ("slender towers everywhere", one(style("slender"), json!(1))),
            (
                "half ruins half pyramids",
                vec![
                    (style("ruin"), json!(1)),
                    (style("pyramid"), json!(1)),
                    (style("blocks"), json!(0)),
                ],
            ),
            (
                "mostly pyramids and some ruins",
                vec![(style("pyramid"), json!(3)), (style("ruin"), json!(1.5))],
            ),
            (
                "70 percent pyramids and 30 percent ruins",
                vec![(style("pyramid"), json!(7)), (style("ruin"), json!(3))],
            ),
            (
                "add some ruins",
                vec![(style("blocks"), json!(1)), (style("ruin"), json!(0.5))],
            ),
            (
                "mix all building styles",
                vec![(style("blocks"), json!(1)), (style("stilts"), json!(1))],
            ),
            (
                "mix all building styles and roofs",
                vec![(style("ruin"), json!(1)), (roof("gable"), json!(1))],
            ),
            (
                "pointed roofs",
                vec![(roof("spire"), json!(1)), (roof("flat"), json!(0))],
            ),
            ("spires on the roofs", one(roof("spire"), json!(1))),
            ("gable roofs", one(roof("gable"), json!(1))),
            ("tiered roofs", one(roof("tiers"), json!(1))),
            ("roofs without a parapet", one(roof("open"), json!(1))),
            (
                "no windows",
                one("/city/form/windows/share".into(), json!(0)),
            ),
            (
                "huge windows",
                vec![
                    ("/city/form/windows/width".into(), json!(2)),
                    ("/city/form/windows/height".into(), json!(2)),
                ],
            ),
            (
                "small windows",
                one("/city/form/windows/width".into(), json!(0.6)),
            ),
            (
                "tall windows",
                one("/city/form/windows/height".into(), json!(1.8)),
            ),
            (
                "make the windows bigger",
                one("/city/form/windows/width".into(), json!(1.5)),
            ),
            (
                "wide doors",
                one("/city/form/doors/width".into(), json!(1.5)),
            ),
            (
                "smaller buildings",
                one("/city/form/footprint".into(), json!(0.75)),
            ),
            (
                "tiny houses",
                one("/city/form/footprint".into(), json!(0.4)),
            ),
            (
                "skyscrapers",
                vec![
                    ("/settings/towers".into(), json!(2)),
                    ("/city/form/max_floors".into(), json!(40)),
                ],
            ),
            (
                "skyscrapers everywhere",
                vec![
                    ("/settings/towers".into(), json!(3)),
                    ("/city/form/max_floors".into(), json!(40)),
                ],
            ),
            (
                "sixty floors",
                one("/city/form/max_floors".into(), json!(60)),
            ),
            (
                "buildings with up to 30 floors",
                one("/city/form/max_floors".into(), json!(30)),
            ),
            (
                "60 floor skyscrapers",
                one("/city/form/max_floors".into(), json!(60)),
            ),
            ("no trees", one("/city/form/trees/count".into(), json!(0))),
            ("more trees", one("/city/form/trees/count".into(), json!(2))),
            (
                "lots of trees",
                one("/city/form/trees/count".into(), json!(3)),
            ),
            (
                "a forest",
                vec![
                    ("/city/form/trees/count".into(), json!(4)),
                    ("/city/form/parks".into(), json!(3)),
                ],
            ),
            ("giant trees", one("/city/form/trees/size".into(), json!(5))),
            (
                "make the trees giant",
                one("/city/form/trees/size".into(), json!(5)),
            ),
            (
                "tiny trees",
                one("/city/form/trees/size".into(), json!(0.4)),
            ),
            ("more parks", one("/city/form/parks".into(), json!(2))),
            ("no parks", one("/city/form/parks".into(), json!(0))),
            ("more plazas", one("/city/form/plazas".into(), json!(2))),
            ("no benches", one("/city/form/benches".into(), json!(0))),
            (
                "red pyramids",
                vec![
                    (style("pyramid"), json!(1)),
                    ("/city/colors/walls".into(), json!("red")),
                ],
            ),
            (
                "glowing pyramids with no windows",
                vec![
                    (style("pyramid"), json!(1)),
                    ("/city/form/windows/share".into(), json!(0)),
                    ("/city/glow/walls".into(), json!(2)),
                ],
            ),
            (
                "red pyramids with pointed roofs",
                vec![
                    (style("pyramid"), json!(1)),
                    (roof("spire"), json!(1)),
                    ("/city/colors/walls".into(), json!("red")),
                ],
            ),
            (
                "flat red roofs",
                vec![("/city/colors/floors".into(), json!("red"))],
            ),
            (
                "make the buildings red pyramids",
                vec![
                    (style("pyramid"), json!(1)),
                    ("/city/colors/walls".into(), json!("red")),
                ],
            ),
        ];
        for (line, want) in cases {
            let mut d = Design::default();
            let reading = read(line, &d.tuning);
            assert!(
                reading.whole && !reading.commands.is_empty(),
                "{line}: {reading:?}"
            );
            carry(&reading.commands, &mut d);
            let doc = game::document(&d.parts(), false);
            for (at, v) in want {
                assert_eq!(doc.pointer(&at), Some(&v), "{line}: {at} in {doc}");
            }
        }
        // Look words with the form: both changes in one line.
        for line in [
            "a ruined city in the snow",
            "neon skyscrapers",
            "neon pyramids at night",
        ] {
            let mut d = Design::default();
            let reading = read(line, &d.tuning);
            assert!(reading.whole, "{line}: {reading:?}");
            carry(&reading.commands, &mut d);
            assert!(!d.tuning.city.designed(), "{line}");
            assert!(!d.tuning.form.designed(), "{line}");
        }
        // The design again: the styles and roofs, the whole city, the city's form alone.
        let mut d = Design::default();
        for line in [
            "pyramid city",
            "spires on the roofs",
            "no windows",
            "giant trees",
            "make the buildings taller",
            "neon city",
        ] {
            carry(&read(line, &d.tuning).commands, &mut d);
        }
        carry(&read("normal buildings again", &d.tuning).commands, &mut d);
        assert_eq!(d.tuning.form.styles[0], 1.0);
        assert_eq!(d.tuning.form.roofs, [1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(d.tuning.form.window_share(), 0.0);
        carry(&read("normal city form", &d.tuning).commands, &mut d);
        assert!(d.tuning.form.designed());
        assert_eq!(d.tuning.get(Knob::BuildingHeight), 1.0);
        assert!(!d.tuning.city.designed());
        carry(&read("pyramid city", &d.tuning).commands, &mut d);
        carry(&read("normal city again", &d.tuning).commands, &mut d);
        assert!(d.tuning.form.designed() && d.tuning.city.designed());
        // From the roofs as they are: "flat roofs" brings the design back.
        let mut d = Design::default();
        carry(&read("gable roofs", &d.tuning).commands, &mut d);
        carry(&read("flat roofs", &d.tuning).commands, &mut d);
        assert_eq!(d.tuning.form.roofs, [1.0, 0.0, 0.0, 0.0, 0.0]);
        // Lines about creatures and the form: each part by its rules.
        let d = Design::default();
        let reading = read("add giant spiders and giant trees", &d.tuning);
        assert!(reading.whole, "{reading:?}");
        let parts: Vec<&str> = reading
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Patch(doc) => doc.as_object()?.keys().next().map(String::as_str),
                _ => None,
            })
            .collect();
        assert_eq!(parts, ["creatures", "city"]);
    }

    /// What the rules must not read as the city's form, and how its changes are confirmed.
    #[test]
    fn city_form_questions_old_wordings_confirmations() {
        let t = Tuning::default();
        // Questions and remarks change nothing.
        for line in [
            "are the buildings pyramids?",
            "why are there no trees?",
            "how do I get pyramids?",
            "the buildings are pyramids",
            "I like the pyramids",
            "what are skyscrapers",
        ] {
            assert!(read(line, &t).commands.is_empty(), "{line}");
        }
        // A negation or a verb the rules do not know: nothing of it is done.
        for line in [
            "don't make the buildings pyramids",
            "destroy the pyramids",
            "never build skyscrapers",
        ] {
            let reading = read(line, &t);
            assert!(
                reading.commands.is_empty() && !reading.whole,
                "{line}: {reading:?}"
            );
        }
        // A line read in part: the part read is there, the rest named.
        let reading = read("make the buildings pyramids and sing a song", &t);
        assert!(
            !reading.whole && !reading.commands.is_empty(),
            "{reading:?}"
        );
        assert!(reading.rest.contains(&"song".to_string()), "{reading:?}");
        // The old city and tree wordings keep their meaning.
        for (line, knob) in [
            ("make the buildings taller", Knob::BuildingHeight),
            ("more towers", Knob::Towers),
            ("more skyscrapers", Knob::Towers),
            ("make the city flat", Knob::Hills),
            ("fewer buildings", Knob::BuildingDensity),
            ("more buildings", Knob::BuildingDensity),
            ("more bridges", Knob::Passages),
            ("make the pits deeper", Knob::PitDepth),
        ] {
            let cmds = read(line, &t).commands;
            assert!(
                matches!(cmds[..], [Command::Tune(k, _)] if k == knob),
                "{line}: {cmds:?}"
            );
        }
        assert!(matches!(
            read("make the trees red", &t).commands[..],
            [Command::TreeColor(Some(("red", _)))]
        ));
        assert!(matches!(
            read("stop the trees changing", &t).commands[..],
            [Command::TreesStill(true)]
        ));
        assert_eq!(
            city_of("make the buildings red", &t),
            json!({"colors": {"walls": "red"}})
        );
        assert_eq!(
            city_of("red roofs", &t),
            json!({"colors": {"floors": "red"}})
        );
        // Confirmations: what changed, then the rebuild.
        for (line, said) in [
            (
                "make the buildings pyramids",
                "Done. The buildings are pyramids now. The city is being rebuilt.",
            ),
            (
                "half ruins half pyramids",
                "Done. Half of the buildings are pyramids, half are ruins. The city is being rebuilt.",
            ),
            (
                "spires on the roofs",
                "Done. The roofs have spires. The city is being rebuilt.",
            ),
            (
                "no windows",
                "Done. No building has windows now. The city is being rebuilt.",
            ),
            (
                "skyscrapers",
                "Done. The number of towers is 2 times normal, the most floors of a building is 40. The \
                 city is being rebuilt.",
            ),
            ("more windows", "Nothing to change: it is already so."),
            (
                "bigger buildings",
                "I could not change that: the building footprint is already at its limit of 1.",
            ),
        ] {
            let mut d = Design::default();
            let Command::Patch(doc) = &read(line, &d.tuning).commands[0] else {
                panic!("{line}")
            };
            assert_eq!(game::apply(doc, &mut d.parts()).confirm(), said, "{line}");
        }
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
        // Friendly creatures are friends now (no tame share): every kind, whatever made them what they were.
        assert_eq!(
            parse("make all dogs friendly"),
            Some(Command::Patch(
                json!({"sides": {"creatures": "friend"}, "settings": {"tame_share": 0}})
            ))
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
        // Every setting is offered with its current value (those of destruction for a wish about it, those of
        // the rest of the world for a wish about it).
        let line = |k: &Knob| format!("\n{} = ", k.id());
        let prompt = agent_prompt(&Design::default().parts(), &no_games(), "make them spiders");
        assert!(Knob::ALL.iter().all(|k| (k.destruction()
            || k.world()
            || k.player()
            || *k == Knob::Wilds)
            != prompt.contains(&line(k))));
        // The kinds nobody designed only for a wish about them.
        let wild = agent_prompt(
            &Design::default().parts(),
            &no_games(),
            "more random creatures",
        );
        assert!(wild.contains(&line(&Knob::Wilds)));
        let ruin = agent_prompt(
            &Design::default().parts(),
            &no_games(),
            "let buildings collapse",
        );
        assert!(
            Knob::ALL
                .iter()
                .all(|k| (k.world() || k.player() || *k == Knob::Wilds) != ruin.contains(&line(k)))
        );
        let world = agent_prompt(
            &Design::default().parts(),
            &no_games(),
            "red trucks and heavy rain",
        );
        assert!(
            Knob::ALL
                .iter()
                .all(|k| (k.destruction() || k.player() || *k == Knob::Wilds)
                    != world.contains(&line(k)))
        );
        let me = agent_prompt(&Design::default().parts(), &no_games(), "let me fly");
        assert!(
            Knob::ALL
                .iter()
                .all(|k| (k.destruction() || k.world() || *k == Knob::Wilds)
                    != me.contains(&line(k)))
        );
        assert!(world.contains("\"weather\"") && world.contains("car_colors"));
        assert!(!prompt.contains("car_colors") && !prompt.contains("Weather now"));
        assert!(prompt.contains("species = dog") && prompt.contains("make them spiders"));
    }

    /// The agent's actions about the player and things on call: teleports by a place's word or by metres
    /// in directions, calls of other players, strangers, cars, artifacts and light sticks with a side and a
    /// count (clamped), clears of cars, strangers and players, a restart; creature spawns and clears keep
    /// their meaning; the rules and the player's settings come as sections and knobs.
    #[test]
    fn agent_player_actions() {
        use crate::calls::{CALL_MOST, Thing};
        use crate::teleport::Place;
        let acts = |do_: Value| agent_actions(&do_);
        assert_eq!(
            acts(
                json!([{"teleport": "roof"}, {"teleport": {"north": 100, "up": 5}}, "restart_round"])
            ),
            vec![
                Action::Teleport(Place::Roof),
                Action::Teleport(Place::Move(Vec3::new(0.0, 5.0, -100.0))),
                Action::RestartRound
            ]
        );
        assert_eq!(
            acts(json!({"action": "teleport", "to": "pit floor"})),
            vec![Action::Teleport(Place::Pit(true))]
        );
        assert_eq!(
            acts(json!([
                {"spawn": {"what": "players", "count": 3, "side": "enemy"}},
                {"spawn": {"kind": "soldiers", "count": 2, "side": "friendly"}},
                {"spawn": {"what": "cars", "count": 500}},
                {"action": "spawn", "what": "light sticks"},
                {"spawn": {"kind": "spider", "count": 5}}
            ])),
            vec![
                Action::Call {
                    thing: Thing::Players,
                    count: 3,
                    side: Some(Side::Enemy)
                },
                Action::Call {
                    thing: Thing::Players,
                    count: 2,
                    side: Some(Side::Friend)
                },
                Action::Call {
                    thing: Thing::Cars,
                    count: CALL_MOST,
                    side: None
                },
                Action::Call {
                    thing: Thing::Sticks,
                    count: 1,
                    side: None
                },
                Action::Spawn {
                    kind: "spider".into(),
                    count: 5,
                    side: None
                }
            ]
        );
        assert_eq!(
            acts(
                json!([{"clear": "cars"}, {"clear": "strangers"}, {"remove": "players"},
                {"clear": "artifacts"}, {"clear_creatures": true}])
            ),
            vec![
                Action::Clear(Thing::Cars),
                Action::Clear(Thing::Strangers),
                Action::Clear(Thing::Players),
                // Artifacts are not cleared: the old reading, a kind of that name (there is none).
                Action::ClearCreatures(Some("artifacts".into())),
                Action::ClearCreatures(None)
            ]
        );
        assert!(acts(json!({"teleport": {"north": "far"}})).is_empty());
        let (cmds, _) = agent_reply(
            r#"{"set": {"fly": true, "player_size": 3}, "rules": {"goal": "artifacts", "count": 2},
                "do": [{"teleport": "highest"}], "say": "Up you go."}"#,
        );
        assert!(cmds.contains(&Command::Act(Action::Teleport(Place::Highest))));
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::Patch(v) if v.get("rules").is_some()))
        );
        assert_eq!(
            call_words(Thing::Players, 3, Some(Side::Enemy)),
            "Done. Three enemy players are in front of you."
        );
        assert_eq!(
            call_words(Thing::Strangers, 1, None),
            "Done. A stranger is in front of you."
        );
        assert_eq!(call_words(Thing::Cars, 0, None), "No room for more cars.");
        assert_eq!(
            call_words(Thing::Artifacts, 1, None),
            "Done. An artifact is in front of you."
        );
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

    /// Prints what the rules make of the lines of the file `GGTESTBIM_LINES` names, to try wordings out:
    /// one game per file line, its lines in turn divided by " ;; ", "zoo dog,bear | " first for a game with
    /// these kinds. For each line: whether it is read whole, the unread words, the commands and the places
    /// of the document they change.
    #[test]
    #[ignore = "a tool to try lines out"]
    fn probe_lines() {
        let Ok(file) = std::env::var("GGTESTBIM_LINES") else {
            return;
        };
        for row in std::fs::read_to_string(file).unwrap_or_default().lines() {
            let (kinds, lines) = match row.split_once(" | ") {
                Some((zoo, lines)) => (zoo.trim_start_matches("zoo ").to_string(), lines),
                None => ("dog".to_string(), row),
            };
            let names: Vec<&str> = kinds.split(',').map(str::trim).collect();
            let mut d = Design {
                tuning: zoo(&names),
                ..Design::default()
            };
            for line in lines.split(" ;; ").filter(|l| !l.trim().is_empty()) {
                let before = tree_doc(&mut d, &[]).0;
                let r = read(line, &d.tuning);
                let acts = outcome(&r.commands, &mut d);
                let after = tree_doc(&mut d, &[]).0;
                let mut places = Vec::new();
                differ(&before, &after, "", &mut places);
                let changes: Vec<String> = places
                    .iter()
                    .map(|at| format!("{at}={}", after.pointer(at).unwrap_or(&Value::Null)))
                    .collect();
                let says: Vec<&String> = r
                    .commands
                    .iter()
                    .filter_map(|c| match c {
                        Command::Say(text) => Some(text),
                        _ => None,
                    })
                    .collect();
                println!(
                    "> {line}\n    like {} whole {} rest {:?} acts {acts:?} says {says:?}\n    {changes:?}\n    {:?}",
                    wish_like(line),
                    r.whole,
                    r.rest,
                    r.commands
                );
            }
        }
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
        // "Harmless" makes neutral creatures now (the sides' meaning change); the old rules kept the bite.
        assert_eq!(
            read("make dogs harmless", &t).commands,
            vec![Command::Patch(
                json!({"creatures": [{"name": "dog", "side": "neutral"}]})
            )]
        );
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
        // A wish about the player is none about creatures: the player's size (step 6).
        assert_eq!(
            read("make me giant", &t).commands,
            vec![Command::Patch(json!({"settings": {"player_size": 3}}))]
        );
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
            // "Harmless" is a side now (neutral), the bite goes by its own words.
            ("make the spiders harmless", "side", json!("neutral")),
            ("set the bite of the spiders to 0", "bite", json!(0)),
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
                side: None,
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
        // "Kind" is friendly only of the creatures themselves: friends now.
        assert_eq!(
            read("make the dogs kind", &t).commands,
            vec![Command::Patch(
                json!({"sides": {"creatures": "friend"}, "settings": {"tame_share": 0}})
            )]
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
        // A kind's own side: friends are no tame share of all creatures.
        let reading = read("make the spiders friendly", &t);
        assert_eq!(
            reading.commands,
            vec![Command::Patch(
                json!({"creatures": [{"name": "spider", "side": "friend"}]})
            )]
        );
        assert!(reading.whole);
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
        // From no bite, deadly is more than normal; a kind is made as designed again.
        let mut d = after("set the bite of the spiders to 0", &t);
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
                side: None,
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
        // Also when the unknown creature stands before the pet.
        for line in [
            "give me a unicorn as a pet",
            "I want a unicorn as my pet",
            "give me a pet purple unicorn",
        ] {
            let reading = read(line, &t);
            assert_eq!(
                reading.commands,
                vec![Command::Say("I know no creature called unicorn.".into())],
                "{line}"
            );
            assert!(!reading.whole, "{line}");
        }
        // An ordinary word after "pet" is no creature: one more pet, as before.
        let more = vec![Command::Tune(Knob::Pets, Change::Add(1.0))];
        for line in [
            "give me a pet quickly",
            "give me a pet immediately",
            "give me a pet right now",
            "give me a pet right away",
            "no, give me a pet",
        ] {
            let reading = read(line, &t);
            assert_eq!(reading.commands, more, "{line}");
            assert!(reading.whole, "{line}: {:?}", reading.rest);
        }
        // A "no" or "drop" that does not govern the pets sends none away.
        for line in ["no, give me a pet dragon", "drop a pet dragon here"] {
            let d = after(line, &t);
            assert_eq!(d.tuning.pet_kind().name, "dragon", "{line}");
            assert_eq!(d.tuning.get(Knob::Pets), 1.0, "{line}");
            let spawned = |c: &Command| matches!(c, Command::Act(_));
            assert!(!read(line, &t).commands.iter().any(spawned), "{line}");
        }
        assert_eq!(
            read("I have no pets, give me two", &t).commands,
            vec![Command::Tune(Knob::Pets, Change::Set(2.0))]
        );
        // The ones that do still send them away.
        for line in [
            "no pets",
            "I want no pets",
            "pets off",
            "turn the pets off",
            "send my pets away",
            "remove my giant pet spiders",
        ] {
            assert_eq!(read(line, &t).commands, off, "{line}");
        }
        // "Off" before the pets turns them off too, as the old rule has it; never one more pet.
        for line in [
            "turn off the pets",
            "turn off pets",
            "switch off the pets",
            "switch off my pets",
            "turn off all my pets",
            "turn off my pet dog",
        ] {
            for game in [&t, &Tuning::default()] {
                let reading = read(line, game);
                assert_eq!(reading.commands, off, "{line}");
                assert!(reading.whole, "{line}: {:?}", reading.rest);
            }
            assert_eq!(parse(line), Some(off[0].clone()), "{line}");
        }
        // An "off" for something else sends no pet away.
        assert_eq!(
            read("turn off god mode and give me a pet", &t).commands,
            more
        );
    }

    /// The creatures named after "except", "all but" or "only" stay, every one of them; a kill with an
    /// exception ends the others; an exception the rules do not read makes them do nothing.
    #[test]
    fn exceptions_keep_every_kind_named() {
        let t = zoo(&["dog", "spider", "bear"]);
        for line in [
            "remove all creatures except the spiders and the bears",
            "remove everything except spiders and bears",
            "remove everything except the spiders and the bears",
            "delete everything except the spiders and the bears",
            "keep only the spiders and bears",
            "get rid of everything but the spiders and the bears",
            "remove everything other than the spiders and the bears",
            "only spiders and bears",
            "remove all but the spiders and bears",
            "remove all creatures, keep the spiders and the bears",
            "remove everything but keep the spiders and the bears",
        ] {
            assert_eq!(names(&after(line, &t).tuning), ["spider", "bear"], "{line}");
        }
        let clear = |kinds: &[&str]| -> Vec<Command> {
            kinds
                .iter()
                .map(|k| Command::Act(Action::ClearCreatures(Some((*k).into()))))
                .collect()
        };
        for (line, dying) in [
            ("kill everything except the spiders", vec!["dog", "bear"]),
            ("kill all but the spiders", vec!["dog", "bear"]),
            ("kill all creatures except the spiders", vec!["dog", "bear"]),
            ("kill everything but the bears", vec!["dog", "spider"]),
            (
                "kill everything except the spiders and the bears",
                vec!["dog"],
            ),
            (
                "kill all creatures other than the dogs",
                vec!["spider", "bear"],
            ),
            ("kill all creatures, spare the bears", vec!["dog", "spider"]),
            ("kill everything but spare the spiders", vec!["dog", "bear"]),
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
            assert_eq!(reading.commands, clear(&dying), "{line}");
        }
        assert_eq!(
            read("kill everything except my pets", &t).commands,
            vec![Command::Act(Action::ClearCreatures(None))]
        );
        // Only the kinds named before the exception die: the pets never die with the others, and a kind
        // that is not there spares none.
        for line in [
            "kill the dogs except my pets",
            "kill the dogs except the wolves",
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "\"{line}\": not read {:?}", reading.rest);
            assert_eq!(reading.commands, clear(&["dog"]), "{line}");
        }
        // An exception that names no creatures is not read: nothing dies, also no kind the line does not
        // name.
        for line in [
            "kill all spiders except one",
            "kill the spiders except the big ones",
            "kill everything except the big ones",
            "remove everything except the big spiders",
            "remove everything but the big spiders",
            "remove the dogs but not the spiders",
        ] {
            let reading = read(line, &t);
            assert!(reading.commands.is_empty() && !reading.whole, "{line}");
        }
    }

    /// A part of a line that says who stays takes nothing away: the rest of the line is carried out
    /// without it, and with such a word left unread in one part the rules do nothing.
    #[test]
    fn creatures_that_stay() {
        let t = zoo(&["dog", "spider", "bear"]);
        for (line, left) in [
            (
                "remove the dogs, keep the spiders and the bears",
                ["spider", "bear"],
            ),
            ("remove the spiders, the dogs are fine", ["dog", "bear"]),
            ("remove the dogs and keep my pets", ["spider", "bear"]),
            (
                "remove the bears but leave the dogs alone",
                ["dog", "spider"],
            ),
        ] {
            let d = after(line, &t);
            assert_eq!(names(&d.tuning), left, "{line}");
            assert_eq!(d.tuning.get(Knob::Dogs), 1.0, "{line}");
            assert_eq!(d.tuning.get(Knob::Pets), 0.0, "{line}");
        }
        let dead = vec![Command::Act(Action::ClearCreatures(Some("spider".into())))];
        for line in [
            "kill the spiders and spare the bears",
            "kill the spiders but spare the bears",
            "kill the spiders, my pets stay",
            "kill the spiders, the bears stay",
        ] {
            let reading = read(line, &t);
            assert_eq!(reading.commands, dead, "{line}");
            assert!(reading.whole, "{line}: {:?}", reading.rest);
        }
        for line in [
            "kill the spiders spare the bears",
            "remove the dogs keep the spiders",
            "remove the dogs but the spiders stay",
        ] {
            let reading = read(line, &t);
            assert!(reading.commands.is_empty() && !reading.whole, "{line}");
        }
        // Staying is said of creatures: a part about something else stays with the wish before it.
        assert_eq!(
            read("make it night and keep it night", &t).commands,
            vec![Command::Time("night", 22.0)]
        );
        // A staying word about the player, or for keeping away, spares no creature: the wish is carried
        // out and the word is named as not understood.
        let gone =
            |kind: &str| Command::Patch(json!({"creatures": [{"name": kind, "remove": true}]}));
        for (line, command, rest) in [
            (
                "kill the dogs, I want to live",
                Command::Act(Action::ClearCreatures(Some("dog".into()))),
                vec!["live"],
            ),
            (
                "remove the spiders so I can stay alive",
                gone("spider"),
                vec!["stay", "alive"],
            ),
            (
                "remove the spiders and keep me alive",
                gone("spider"),
                vec!["keep", "alive"],
            ),
        ] {
            let reading = read(line, &t);
            assert_eq!(reading.commands, vec![command], "{line}");
            assert_eq!(reading.rest, rest, "{line}");
            assert!(!reading.whole, "{line}");
        }
        // Since the sides: a kind that leaves the player alone, or stays away, is neutral.
        for line in [
            "make the dogs leave me alone",
            "make the dogs stay away from me",
        ] {
            let reading = read(line, &t);
            let calm = json!({"creatures": [{"name": "dog", "side": "neutral"}]});
            assert_eq!(reading.commands, vec![Command::Patch(calm)], "{line}");
            assert!(reading.whole, "{line}");
        }
    }

    /// A line that says how things are is no wish, whatever words it shares with wishes; a question about
    /// what the creatures can do is none either.
    #[test]
    fn statements_are_no_wishes() {
        for t in [Tuning::default(), zoo(&["dog", "spider"])] {
            for line in [
                "there are no spiders here",
                "I see no spiders",
                "the dogs are more dangerous than the spiders",
                "the spiders have more legs than the dogs",
                "there are no more spiders",
                "the dogs want to kill me",
                "the dogs are getting more dangerous",
                "I have no pets",
                "there's no dog here",
                "we have fewer spiders than dogs",
                "Can spiders have no legs?",
                "Can dogs have more legs?",
                "could the dogs get more heads",
                "will the spiders go away?",
                "the dogs are trying to kill me",
                "the spiders will kill my pets",
                "the dogs look more dangerous",
                "spiders can have more legs?",
            ] {
                assert_eq!(read(line, &t), Reading::default(), "{line}");
                assert!(!is_command_like(line), "{line}");
                assert_eq!(parse(line), None, "{line}");
            }
        }
        // The same words in a wish.
        let t = zoo(&["dog", "spider"]);
        let gone = json!({"creatures": [{"name": "spider", "remove": true}]});
        assert_eq!(patch_of("no more spiders", &t), gone);
        assert_eq!(patch_of("I want no more spiders", &t), gone);
        for line in [
            "more spiders than dogs",
            "the spiders should have more legs than the dogs",
            "I want more spiders",
            "there should be no spiders",
            "can you give the spiders more legs?",
            "the dogs are too strong, make them weaker",
            "the spiders are no fun, remove them",
            "my pets are cats",
        ] {
            let reading = read(line, &t);
            assert!(!reading.commands.is_empty(), "{line}");
        }
    }

    /// A number next to the packs is no number of creatures to bring: the old wordings for the number of
    /// packs keep their meaning.
    #[test]
    fn packs_are_no_creatures_to_spawn() {
        let t = Tuning::default();
        assert_eq!(
            read("set 3 dog packs", &t).commands,
            vec![Command::Tune(Knob::Dogs, Change::Set(3.0))]
        );
        let spawned = |c: &Command| matches!(c, Command::Act(_));
        for line in [
            "set 3 dog packs",
            "make packs of five dogs",
            "I want two dogs in each pack",
            "two more dog packs",
        ] {
            let reading = read(line, &t);
            assert_eq!(Some(&reading.commands[0]), parse(line).as_ref(), "{line}");
            assert!(!reading.commands.iter().any(spawned), "{line}");
        }
        for (line, t) in [
            ("give me 5 minutes without dogs", Tuning::default()),
            ("I want 2 spider packs", zoo(&["dog", "spider", "bear"])),
        ] {
            assert!(!read(line, &t).commands.iter().any(spawned), "{line}");
        }
        // A pack of that many is still that many.
        let wolves = read("give me a pack of five wolves", &zoo(&["dog", "wolf"]));
        let five = Command::Act(Action::Spawn {
            kind: "wolf".into(),
            count: 5,
            side: None,
        });
        assert_eq!(wolves.commands, vec![five]);
        assert!(wolves.whole, "{:?}", wolves.rest);
    }

    /// The pack size of one kind among several is that kind's, by number, factor or word; never its body's
    /// size.
    #[test]
    fn pack_size_of_a_kind() {
        let t = zoo(&["dog", "spider", "bear"]);
        for (line, size) in [
            ("set the pack size of the spiders to 3", json!(3)),
            ("set spider pack size to 2", json!(2)),
            ("make the packs of the spiders twice as big", json!(2)),
            ("double the pack size of the spiders", json!(2)),
            ("make the spider packs bigger", json!(1.5)),
            ("increase the pack size of the spiders", json!(1.5)),
            ("bigger spider packs", json!(1.5)),
            ("set the size of the spider packs to 3", json!(3)),
        ] {
            assert_eq!(
                fields_of(line, &t),
                json!({"name": "spider", "pack_size": size}),
                "{line}"
            );
        }
        // Kept in its range, and the body stays as it was.
        let d = after("set the pack size of the spiders to 6", &t);
        let spider = &d.tuning.kinds()[1];
        assert_eq!((spider.pack, spider.size), (4.0, 1.0));
        // With one kind it is the setting of all creatures, as before.
        assert_eq!(
            read("set the pack size of the dogs to 2", &Tuning::default()).commands,
            vec![Command::Tune(Knob::PackSize, Change::Set(2.0))]
        );
    }

    /// What a line says of two kinds, or of creatures and trees, is done for both or not read whole.
    #[test]
    fn both_of_two_get_their_wish() {
        let t = zoo(&["dog", "spider", "bear"]);
        let d = after("make the dogs purple and the spiders too", &t);
        let colors: Vec<String> = d
            .tuning
            .kinds()
            .iter()
            .map(|k| color_text(k.body.color))
            .collect();
        assert_eq!(colors, ["purple", "purple", "natural"]);
        // One kind becomes another by "to be"; "the dogs" and "the creatures" are all of them, as in "turn
        // the dogs into rats".
        for line in [
            "I want the spiders to be rats",
            "the spiders should be rats",
        ] {
            assert_eq!(
                names(&after(line, &t).tuning),
                ["dog", "bear", "rat"],
                "{line}"
            );
        }
        assert_eq!(
            read("I want the dogs to be rats", &t).commands,
            vec![Command::Species(Species::Rat)]
        );
        assert_eq!(
            read("set the creatures to snakes", &t).commands,
            vec![Command::Species(Species::Snake)]
        );
        // No kind becomes another here.
        assert_eq!(
            names(&after("I want there to be rats", &t).tuning),
            ["dog", "spider", "bear", "rat"]
        );
        let d = after("I want the dogs to be as big as the bears", &t);
        assert_eq!(names(&d.tuning), ["dog", "spider", "bear"]);
        // Trees and creatures in one line.
        let t = Tuning::default();
        for line in [
            "make the dogs blue and the trees red",
            "make the trees red and the dogs blue",
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            let trees = |c: &Command| matches!(c, Command::TreeColor(Some(("red", _))));
            let dogs = |c: &Command| matches!(c, Command::CreatureColor(Some(("blue", _))));
            assert!(reading.commands.iter().any(trees), "{line}");
            assert!(reading.commands.iter().any(dogs), "{line}");
        }
        assert!(!read("make the dogs blue the trees red", &t).whole);
        // One colour for both.
        for line in [
            "make the trees and the dogs red",
            "paint the dogs red and the trees too",
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            let trees = |c: &Command| matches!(c, Command::TreeColor(Some(("red", _))));
            let dogs = |c: &Command| matches!(c, Command::CreatureColor(Some(("red", _))));
            assert!(reading.commands.iter().any(trees), "{line}");
            assert!(reading.commands.iter().any(dogs), "{line}");
        }
        assert!(!read("stop the trees and the dogs", &t).whole);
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
            side: None,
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
                count: 5,
                side: None,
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
                    count: 1,
                    side: None,
                },
                Action::Spawn {
                    kind: "shredder".into(),
                    count: SPAWN_MOST,
                    side: None,
                },
                // A blast of 3 m since the destructible city ("dance" is still unknown).
                Action::Blast(3.0),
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
                    count: 2,
                    side: None,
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
            "{\"spawn\": {\"kind\": \"<name of a kind>\", \"count\": 1 to 30, \"side\": \"friend\"",
            "\"rally\"",
            "undo = true",
            "\"everyone\": \"friend\"",
            "\"clear_creatures\"",
            "second_color",
            "Sides now: creatures dog enemies; strangers enemies; players 60 % enemies, 40 % friends.",
            "\"side\" in its creatures item",
        ] {
            assert!(
                prompt.contains(part),
                "{part} is not in the prompt:\n{prompt}"
            );
        }
        assert!(AGENT_SYSTEM.contains("\"do\""));
        println!("agent prompt for \"{line}\": {} characters", prompt.len());
        assert!(
            prompt.len() < 9500,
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

    /// The list after "only" or an exception goes on over "and", whatever follows its last kind: every
    /// kind named stays.
    #[test]
    fn lists_of_those_that_stay_go_on() {
        let t = zoo(&["dog", "spider", "bear"]);
        for line in [
            "only the spiders and the bears should stay",
            "only spiders and bears should remain",
            "only the spiders and the bears stay",
            "let only the spiders and the bears live",
            "I want only the spiders and the bears to stay",
            "remove everything, only the spiders and the bears stay",
            "nothing but the spiders and the bears should remain",
            "remove all creatures except the spiders and the bears stay",
            "except for the spiders and the bears remove everything",
            "except for the spiders and the bears, remove everything",
        ] {
            assert_eq!(names(&after(line, &t).tuning), ["spider", "bear"], "{line}");
        }
        let reading = read("kill all creatures except the spiders, the bears stay", &t);
        assert_eq!(
            reading.commands,
            vec![Command::Act(Action::ClearCreatures(Some("dog".into())))]
        );
        // One kind stays alone as before, and the pets are no kind of the list.
        for line in [
            "only the spiders should stay",
            "only the spiders, my pets stay",
            "only the spiders may stay",
        ] {
            assert_eq!(names(&after(line, &t).tuning), ["spider"], "{line}");
        }
        for (line, left) in [
            (
                "everything but the spiders and the bears should go",
                vec!["spider", "bear"],
            ),
            (
                "only the dogs and the spiders and the bears stay",
                vec!["dog", "spider", "bear"],
            ),
            // The kinds named right before those that stay, stay with them.
            (
                "remove the dogs, the spiders and the bears stay",
                vec!["spider", "bear"],
            ),
        ] {
            assert_eq!(names(&after(line, &t).tuning), left, "{line}");
        }
        let reading = read("kill the dogs, the spiders and the bears stay", &t);
        assert_eq!(
            reading.commands,
            vec![Command::Act(Action::ClearCreatures(Some("dog".into())))]
        );
        // "Only the spiders go" sends the ones named away: the rules do not read that, and keep no list.
        for line in [
            "only the spiders and the bears go",
            "only the spiders should leave",
        ] {
            let reading = read(line, &t);
            assert!(reading.commands.is_empty() && !reading.whole, "{line}");
        }
    }

    /// What the creatures do or got, told with them first, and what the player sees, said short, is no
    /// wish; the wish with the same words is one.
    #[test]
    fn what_creatures_do_is_no_wish() {
        for t in [Tuning::default(), zoo(&["dog", "spider", "bear"])] {
            for line in [
                "the spiders have no legs",
                "the spiders got more legs",
                "my pets kill the spiders",
                "no spiders here",
                "no spiders anywhere",
                "no spiders yet",
                "no dogs or spiders around",
                "the dogs got more dangerous",
                "the dogs destroy everything",
                "the dogs take half my health with one bite",
                "the dogs kill me every time",
                "they kill me every time",
            ] {
                assert_eq!(read(line, &t), Reading::default(), "{line}");
                assert!(!is_command_like(line), "{line}");
                assert_eq!(parse(line), None, "{line}");
            }
        }
        let t = zoo(&["dog", "spider"]);
        let gone = json!({"creatures": [{"name": "spider", "remove": true}]});
        for line in [
            "no spiders",
            "no spiders please",
            "no spiders here please",
            "no more spiders here",
        ] {
            assert_eq!(patch_of(line, &t), gone, "{line}");
        }
        for line in ["the spiders have ten legs", "spiders get more legs"] {
            assert_eq!(
                fields_of(line, &t),
                json!({"name": "spider", "legs": 10}),
                "{line}"
            );
        }
        let dead = vec![Command::Act(Action::ClearCreatures(Some("spider".into())))];
        for line in [
            "kill the spiders",
            "let my pets kill the spiders",
            "the spiders kill me every time, kill the spiders",
        ] {
            assert_eq!(read(line, &t).commands, dead, "{line}");
        }
        // After a wish it is not passed over in silence: the rules name its words as not understood.
        let reading = read("make the dogs purple and the spiders have no legs", &t);
        assert_eq!(
            reading.commands,
            vec![Command::Patch(
                json!({"creatures": [{"name": "dog", "color": "purple"}]})
            )]
        );
        assert!(!reading.whole && !reading.rest.is_empty());
    }

    /// A short wish after a remark's comma is carried out, of the creatures the remark names; what there
    /// is too much of is no wish for it. A tail that asks nothing leaves the line a remark.
    #[test]
    fn a_short_wish_after_a_remark() {
        let t = zoo(&["dog", "spider", "bear"]);
        for (line, fields) in [
            (
                "there are too many dogs, fewer please",
                json!({"name": "dog", "share": 0.667}),
            ),
            (
                "the dogs are too slow, more speed please",
                json!({"name": "dog", "speed": 1.5}),
            ),
            (
                "the dogs are too fast, less speed please",
                json!({"name": "dog", "speed": 0.667}),
            ),
            ("I'm bored, more dogs", json!({"name": "dog", "share": 1.5})),
            (
                "the spiders are too big, half the size please",
                json!({"name": "spider", "size": 0.5}),
            ),
            (
                "the spiders are too big, make them smaller",
                json!({"name": "spider", "size": 0.667}),
            ),
            (
                "there are too many spiders, no spiders please",
                json!({"name": "spider", "remove": true}),
            ),
        ] {
            assert_eq!(fields_of(line, &t), fields, "{line}");
        }
        // With one kind they are the settings of all creatures, as the old rules read them.
        let one = Tuning::default();
        for (line, knob, up) in [
            ("there are too many dogs, fewer please", Knob::Dogs, false),
            (
                "the dogs are too slow, more speed please",
                Knob::DogSpeed,
                true,
            ),
            ("I'm bored, more dogs", Knob::Dogs, true),
            ("the dogs are too big, make them smaller", Knob::Size, false),
            (
                "the dogs are too strong, make them weaker",
                Knob::DogBite,
                false,
            ),
        ] {
            let reading = read(line, &one);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            match reading.commands.as_slice() {
                [Command::Tune(k, Change::Mul(f))] => {
                    assert_eq!((*k, *f > 1.0), (knob, up), "{line}");
                }
                other => panic!("\"{line}\" reads to {other:?}"),
            }
        }
        for line in [
            "the dogs are too fast, no doubt",
            "the dogs are too fast, no?",
            "there are spiders, no dogs",
            "there are spiders, and no dogs",
            "the dogs are fast, more than the spiders",
            "the dogs are fast, more or less",
        ] {
            assert_eq!(read(line, &t), Reading::default(), "{line}");
        }
    }

    /// A wish about what the pets are like changes their kind; a word after "my pets" is no creature's
    /// name, and what the rules do not read of it brings no pet more.
    #[test]
    fn what_the_pets_shall_be_like() {
        let mut t = zoo(&["dog", "dragon"]);
        t.set_pet_kind(Some("dragon".into()));
        for (line, fields) in [
            ("make my pets glow", json!({"name": "dragon", "glow": 0.8})),
            ("make my pet metal", json!({"name": "dragon", "metal": 1})),
            ("make my pets fly", json!({"name": "dragon", "hover": 2})),
            (
                "make my pets faster",
                json!({"name": "dragon", "speed": 1.5}),
            ),
            ("make my pets giant", json!({"name": "dragon", "size": 2})),
            // They have wings: nothing changes, and no other kind gets some.
            ("give my pets wings", json!({"name": "dragon"})),
        ] {
            assert_eq!(fields_of(line, &t), fields, "{line}");
        }
        let one = Tuning::default();
        assert_eq!(
            fields_of("make my pets glow", &one),
            json!({"name": "dog", "glow": 0.8})
        );
        for game in [&t, &one] {
            let reading = read("make my pet invisible", game);
            assert!(reading.commands.is_empty() && !reading.whole);
            assert_eq!(reading.rest, ["invisible"]);
            // A word for many is no creature; an unknown creature still is one.
            assert_eq!(
                read("give me a pet army", game).commands,
                vec![Command::Tune(Knob::Pets, Change::Add(1.0))]
            );
            for line in ["give me a pet unicorn", "give me a pet metal unicorn"] {
                assert_eq!(
                    read(line, game).commands,
                    vec![Command::Say("I know no creature called unicorn.".into())],
                    "{line}"
                );
            }
            // The old wordings for the number of pets keep their meaning.
            for (line, change) in [
                ("make my pets normal", Change::Normal),
                ("turn the pets on", Change::Add(1.0)),
                ("I want my pet back", Change::Add(1.0)),
                ("more pets", Change::Add(1.0)),
                // Asking for a pet says nothing of the pets there are.
                ("give me a giant pet", Change::Add(1.0)),
                ("give me two big pets", Change::Set(2.0)),
            ] {
                assert_eq!(
                    read(line, game).commands,
                    vec![Command::Tune(Knob::Pets, change)],
                    "{line}"
                );
            }
        }
    }

    /// Creatures become another kind only when it follows the turn of the line directly, with nothing
    /// but what it is like between: what the creatures shall do to another kind turns nothing.
    #[test]
    fn what_creatures_become_follows_the_turn() {
        let t = zoo(&["dog", "spider", "bear"]);
        for line in [
            "I want the dogs to be eating the bears",
            "I want the dogs to be hunting bears",
            "I want the dogs to be afraid of the bears",
            "the spiders should be chasing the bears",
            "make the dogs eat the bears",
            "make the dogs chase the spiders",
        ] {
            let reading = read(line, &t);
            assert!(!reading.whole, "{line}");
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            carry(&reading.commands, &mut d);
            assert_eq!(names(&d.tuning), ["dog", "spider", "bear"], "{line}");
        }
        // No kind is added for it either.
        let reading = read("I want the dogs to be eating spiders", &Tuning::default());
        assert!(reading.commands.is_empty() && !reading.whole);
        assert_eq!(reading.rest, ["eating"]);
        for (line, left) in [
            ("I want the spiders to be rats", ["dog", "bear", "rat"]),
            (
                "the spiders should be small red rats",
                ["dog", "bear", "rat"],
            ),
            (
                "I want the spiders to be very big rats",
                ["dog", "bear", "rat"],
            ),
        ] {
            assert_eq!(names(&after(line, &t).tuning), left, "{line}");
        }
        assert_eq!(
            names(&after("make the spiders giant bears", &t).tuning),
            ["dog", "bear"]
        );
        let d = after("I want the dogs to be giant purple bears", &t);
        assert_eq!(names(&d.tuning), ["bear"]);
        assert_eq!(d.tuning.kinds()[0].size, 2.0);
    }
    /// Sides by voice: a kind, all creatures, the strangers, the other players, everyone (friends, peace,
    /// war), shares, the switches, spawns with a side, the call for friends, undo and redo; questions stay
    /// questions; a hostile line makes enemies whatever was set before.
    #[test]
    fn sides_by_voice() {
        let t = zoo(&["dog", "spider", "bear"]);
        let kind = |name: &str, side: Value| json!({"creatures": [{"name": name, "side": side}]});
        for (line, want) in [
            ("make the spiders friendly", kind("spider", json!("friend"))),
            ("spiders are my friends", kind("spider", json!("friend"))),
            ("the bears are on my side", kind("bear", json!("friend"))),
            ("make the dogs my allies", kind("dog", json!("friend"))),
            ("friendly spiders please", kind("spider", json!("friend"))),
            ("make the spiders neutral", kind("spider", json!("neutral"))),
            ("the spiders are peaceful", kind("spider", json!("neutral"))),
            ("dogs leave me alone", kind("dog", json!("neutral"))),
            ("make the dogs tame", kind("dog", json!("neutral"))),
            ("make the bears hostile", kind("bear", json!("enemy"))),
            ("the spiders are my enemies", kind("spider", json!("enemy"))),
            (
                "half of the spiders are friendly",
                kind("spider", json!({"enemy": 0.5, "friend": 0.5})),
            ),
            (
                "make the spiders half friendly half hostile",
                kind("spider", json!({"enemy": 0.5, "friend": 0.5})),
            ),
            (
                "make them attack me again",
                json!({"sides": {"creatures": "enemy"}}),
            ),
            (
                "make all creatures friends",
                json!({"sides": {"creatures": "friend"}}),
            ),
            (
                "make the strangers friendly",
                json!({"sides": {"strangers": "friend"}}),
            ),
            (
                "make the strangers neutral",
                json!({"sides": {"strangers": "neutral"}}),
            ),
            (
                "make the strangers hostile",
                json!({"sides": {"strangers": "enemy"}}),
            ),
            (
                "the watchers are on my side",
                json!({"sides": {"strangers": "friend"}}),
            ),
            (
                "strangers leave me alone",
                json!({"sides": {"strangers": "neutral"}}),
            ),
            (
                "make the players neutral",
                json!({"sides": {"players": "neutral"}}),
            ),
            (
                "players are my friends",
                json!({"sides": {"players": "friend"}}),
            ),
            (
                "players are my enemies",
                json!({"sides": {"players": "enemy"}}),
            ),
            (
                "half of the players are neutral",
                json!({"sides": {"players": {"enemy": 0.3, "neutral": 0.5, "friend": 0.2}}}),
            ),
            (
                "30 percent of the soldiers are friendly",
                json!({"sides": {"players": {"enemy": 0.7, "friend": 0.3}}}),
            ),
            (
                "friendly fire on",
                json!({"sides": {"friendly_fire": true}}),
            ),
            (
                "turn off friendly fire",
                json!({"sides": {"friendly_fire": false}}),
            ),
            (
                "let me shoot my friends",
                json!({"sides": {"friendly_fire": true}}),
            ),
            (
                "neutrals never fight back",
                json!({"sides": {"provoke": false}}),
            ),
            (
                "neutrals fight back again",
                json!({"sides": {"provoke": true}}),
            ),
        ] {
            assert_eq!(patch_of(line, &t), want, "{line}");
        }
        let all =
            |side: &str| json!({"sides": {"creatures": side, "strangers": side, "players": side}});
        for (line, side) in [
            ("everyone is my friend", "friend"),
            ("make everybody friendly", "friend"),
            ("all are my friends", "friend"),
            ("peace", "neutral"),
            ("world peace", "neutral"),
            ("make peace", "neutral"),
            ("nobody attacks me", "neutral"),
            ("everyone leaves me alone", "neutral"),
            ("war", "enemy"),
            ("everyone is my enemy", "enemy"),
            ("everybody hates me", "enemy"),
            ("make everything hostile", "enemy"),
        ] {
            assert_eq!(patch_of(line, &t), all(side), "{line}");
        }
        // Two kinds in one line, each its own side.
        let both = read("make the spiders friendly and the dogs neutral", &t);
        assert!(both.whole);
        assert_eq!(
            both.commands,
            vec![
                Command::Patch(kind("spider", json!("friend"))),
                Command::Patch(kind("dog", json!("neutral")))
            ]
        );
        // A kind that is not there is said so; the others stay as they are.
        let wolves = read("make the wolves friendly", &t);
        assert_eq!(
            wolves.commands,
            vec![Command::Say("There are no wolves.".into())]
        );
        assert!(!wolves.whole);
        // A negation nobody reads does nothing; the pets are friends anyway.
        assert!(read("make the spiders not hostile", &t).commands.is_empty());
        assert_eq!(
            read("make my pets hostile", &t).commands,
            vec![Command::Say("Your pets are always your friends.".into())]
        );
        // Questions and remarks stay so.
        for line in [
            "are the spiders friendly?",
            "how do I make friends?",
            "why is the sky red?",
            "the dogs attack me",
            "the spiders hate me",
            "who is on my side?",
        ] {
            assert_eq!(read(line, &t), Reading::default(), "{line}");
        }
        for line in [
            "who is on my side?",
            "who are my friends?",
            "who are my enemies?",
        ] {
            assert!(asks_sides(line), "{line}");
        }
        assert!(!asks_sides("who are you?"));
        // A pack spawned with a side of its own.
        let spawn = |line: &str| {
            read(line, &t)
                .commands
                .into_iter()
                .find_map(|c| match c {
                    Command::Act(Action::Spawn { kind, count, side }) => Some((kind, count, side)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{line}"))
        };
        assert_eq!(
            spawn("spawn five friendly bears"),
            ("bear".into(), 5, Some(Side::Friend))
        );
        assert_eq!(
            spawn("spawn ten hostile rats"),
            ("rat".into(), 10, Some(Side::Enemy))
        );
        assert_eq!(
            spawn("spawn three neutral horses"),
            ("horse".into(), 3, Some(Side::Neutral))
        );
        assert_eq!(
            spawn("put two allied dragons in front of me"),
            ("dragon".into(), 2, Some(Side::Friend))
        );
        assert_eq!(spawn("spawn five spiders"), ("spider".into(), 5, None));
        // The call for friends, undo and redo.
        for line in [
            "friends, to me",
            "call my friends",
            "help me",
            "come to me",
            "rally",
        ] {
            assert_eq!(
                read(line, &t).commands,
                vec![Command::Act(Action::Rally)],
                "{line}"
            );
        }
        for line in [
            "undo",
            "undo that",
            "take that back",
            "revert that",
            "that was wrong, undo",
            "go back one step",
        ] {
            assert_eq!(
                read(line, &t).commands,
                vec![Command::Game(GameOp::Undo)],
                "{line}"
            );
        }
        assert_eq!(read("redo", &t).commands, vec![Command::Game(GameOp::Redo)]);
        // Leftovers of the step before: nothing read of the dogs is no change of them; "shut off".
        let strong = read("make the dogs too strong", &t);
        assert!(strong.commands.is_empty());
        assert_eq!(strong.rest, vec!["strong".to_string()]);
        assert_eq!(
            read("shut off the pets", &t).commands,
            vec![Command::Tune(Knob::Pets, Change::Off)]
        );
        // Whatever made them what they are: tame creatures turn hostile, every kind and the tame share.
        let mut d = Design::default();
        d.tuning.set(Knob::Tame, 1.0);
        d.tuning.set_creature_sides(Sides::pure(Side::Friend));
        carry(
            &read("make the dogs hostile", &d.tuning.clone()).commands,
            &mut d,
        );
        assert_eq!(d.tuning.get(Knob::Tame), 0.0);
        assert_eq!(d.tuning.kinds()[0].sides, Sides::ENEMY);
        carry(
            &read("make them friendly", &d.tuning.clone()).commands,
            &mut d,
        );
        assert_eq!(d.tuning.kinds()[0].sides, Sides::pure(Side::Friend));
        carry(
            &read("everyone is my friend", &d.tuning.clone()).commands,
            &mut d,
        );
        assert_eq!(d.tuning.strangers(), Sides::pure(Side::Friend));
        assert_eq!(d.tuning.players(), Sides::pure(Side::Friend));
        carry(&read("war", &d.tuning.clone()).commands, &mut d);
        assert_eq!(d.tuning.players(), Sides::ENEMY);
        assert_eq!(d.tuning.kinds()[0].sides, Sides::ENEMY);
    }

    /// The agent's answers about sides, also sloppy ones, end in the game the player asked for.
    #[test]
    fn agent_answers_about_sides() {
        let answer = |d: &mut Design, text: &str| {
            let (cmds, _) = agent_reply(text);
            carry(&cmds, d);
            cmds
        };
        let mut d = Design::default();
        answer(
            &mut d,
            r#"{"creatures": [{"name": "spider", "side": "ally"}, {"name": "dog", "side": "peaceful"}],
            "say": "Spiders fight for you, dogs stay away."}"#,
        );
        let side = |d: &Design, name: &str| {
            let at = d.tuning.find_kind(name).unwrap();
            d.tuning.kinds()[at].sides
        };
        assert_eq!(side(&d, "spider"), Sides::pure(Side::Friend));
        assert_eq!(side(&d, "dog"), Sides::pure(Side::Neutral));
        answer(
            &mut d,
            r#"{"sides": {"everyone": "friendly"}, "say": "Peace and love."}"#,
        );
        assert_eq!(d.tuning.strangers(), Sides::pure(Side::Friend));
        assert_eq!(d.tuning.players(), Sides::pure(Side::Friend));
        assert!(
            d.tuning
                .kinds()
                .iter()
                .all(|k| k.sides == Sides::pure(Side::Friend))
        );
        answer(
            &mut d,
            r#"{"sides": {"watchers": "hostile", "rivals": {"enemy": "1", "neutral": "1"},
            "friendly_fire": "on"}}"#,
        );
        assert_eq!(d.tuning.strangers(), Sides::ENEMY);
        assert_eq!(d.tuning.players(), Sides::new(1.0, 1.0, 0.0).unwrap());
        assert!(d.tuning.on(Knob::FriendlyFire));
        // A side on a kind that is not there brings the kind in with that side.
        answer(
            &mut d,
            r#"{"creatures": [{"name": "wolf", "side": "friend"}]}"#,
        );
        assert_eq!(side(&d, "wolf"), Sides::pure(Side::Friend));
        // A side that is no side is skipped, the rest of the answer applies.
        let mut parts = d.parts();
        let report = game::apply(
            &json!({"creatures": [{"name": "wolf", "side": "purple"}]}),
            &mut parts,
        );
        assert_eq!(report.skipped.len(), 1);
        // What happens now: a pack with a side, the call for friends, undo and redo.
        let cmds = answer(
            &mut d,
            r#"{"do": [{"spawn": {"kind": "bear", "count": 3, "side": "friend"}}, "rally"]}"#,
        );
        assert_eq!(
            cmds,
            vec![
                Command::Act(Action::Spawn {
                    kind: "bear".into(),
                    count: 3,
                    side: Some(Side::Friend),
                }),
                Command::Act(Action::Rally),
            ]
        );
        let cmds = answer(
            &mut d,
            r#"{"do": {"action": "spawn", "kind": "rats", "count": "5", "side": "hostile"}, "rally": true}"#,
        );
        assert_eq!(
            cmds,
            vec![
                // The kind as named; the watch finds it by its plural too.
                Command::Act(Action::Spawn {
                    kind: "rats".into(),
                    count: 5,
                    side: Some(Side::Enemy),
                }),
                Command::Act(Action::Rally),
            ]
        );
        assert_eq!(
            answer(&mut d, r#"{"undo": true}"#),
            vec![Command::Game(GameOp::Undo)]
        );
        assert_eq!(
            answer(&mut d, r#"{"redo": "yes"}"#),
            vec![Command::Game(GameOp::Redo)]
        );
        assert!(answer(&mut d, r#"{"undo": false, "rally": false}"#).is_empty());
    }

    /// What a review of the sides found read wrongly: a spawn's side in a phrase, one creature of a side,
    /// a kind brought in with its side, "every one", "harmless", parts with sides of their own, undo and rally
    /// wordings, "befriend", "don't let them attack me", and a "less" that must not do the opposite.
    #[test]
    fn sides_read_after_review() {
        let t = zoo(&["dog", "spider", "bear"]);
        let spawn = |line: &str| {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            reading
                .commands
                .into_iter()
                .find_map(|c| match c {
                    Command::Act(Action::Spawn { kind, count, side }) => Some((kind, count, side)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{line}"))
        };
        for (line, kind, count) in [
            ("spawn four bears on my side", "bear", 4),
            ("bring three bears to fight for me", "bear", 3),
            ("give me a friendly dragon", "dragon", 1),
            ("add five friendly wolves", "wolf", 5),
        ] {
            assert_eq!(
                spawn(line),
                (kind.into(), count, Some(Side::Friend)),
                "{line}"
            );
        }
        // A kind brought in with its side gets it; one spoken of as if it were there is said to be missing.
        for (line, name) in [
            ("add friendly cats", "cat"),
            ("i want friendly wolves", "wolf"),
        ] {
            assert_eq!(
                fields_of(line, &t),
                json!({"name": name, "side": "friend"}),
                "{line}"
            );
        }
        assert_eq!(
            read("make the wolves friendly", &t).commands,
            vec![Command::Say("There are no wolves.".into())]
        );
        let all =
            |side: &str| json!({"sides": {"creatures": side, "strangers": side, "players": side}});
        assert_eq!(patch_of("make every one my enemy", &t), all("enemy"));
        assert_eq!(patch_of("every one is my friend", &t), all("friend"));
        assert_eq!(patch_of("no one attacks me", &t), all("neutral"));
        let kind = |name: &str, side: &str| {
            Command::Patch(json!({"creatures": [{"name": name, "side": side}]}))
        };
        for (line, want) in [
            ("make the dogs harmless", vec![kind("dog", "neutral")]),
            ("befriend the spiders", vec![kind("spider", "friend")]),
            (
                "don't let the spiders attack me",
                vec![kind("spider", "neutral")],
            ),
            (
                "please make the spiders our allies",
                vec![kind("spider", "friend")],
            ),
            (
                "make the other players friendly",
                vec![Command::Patch(json!({"sides": {"players": "friend"}}))],
            ),
            (
                "make the dogs my friends and the spiders my enemies",
                vec![kind("dog", "friend"), kind("spider", "enemy")],
            ),
            (
                "make the spiders friendly, the dogs neutral and the strangers hostile",
                vec![
                    kind("spider", "friend"),
                    kind("dog", "neutral"),
                    Command::Patch(json!({"sides": {"strangers": "enemy"}})),
                ],
            ),
            ("cancel that", vec![Command::Game(GameOp::Undo)]),
            ("undo the last thing", vec![Command::Game(GameOp::Undo)]),
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            assert_eq!(reading.commands, want, "{line}");
        }
        for line in [
            "everybody help me",
            "friends come here",
            "come here",
            "everyone to me",
            "get my friends over here",
        ] {
            assert_eq!(
                read(line, &t).commands,
                vec![Command::Act(Action::Rally)],
                "{line}"
            );
        }
        // A step toward another side is no wish for this one: nothing is done, the word is named.
        for line in [
            "make the dogs less friendly",
            "make the creatures less hostile",
        ] {
            let reading = read(line, &t);
            assert!(reading.commands.is_empty(), "{line}");
            assert_eq!(reading.rest, vec!["less".to_string()], "{line}");
        }
        // "Do not add spiders" still asks nothing.
        assert_eq!(read("do not add spiders", &t), Reading::default());
        // "Everyone else" is everyone but the groups named before; alone it is not done for all (that
        // could undo the rest of a wish).
        let reading = read(
            "make the bears fight for me and everyone else leave me alone",
            &t,
        );
        assert!(reading.whole, "{:?}", reading.rest);
        assert_eq!(
            reading.commands,
            vec![
                kind("bear", "friend"),
                Command::Patch(json!({
                    "creatures": [{"name": "dog", "side": "neutral"}, {"name": "spider", "side": "neutral"}],
                    "sides": {"strangers": "neutral", "players": "neutral"}
                }))
            ]
        );
        let rest = read("everyone else leave me alone", &t);
        assert!(rest.commands.is_empty());
        assert_eq!(rest.rest, vec!["else".to_string()]);
        // The agent's sections go into one patch: a kind's own side wins over all creatures' side.
        let (cmds, _) = agent_reply(
            r#"{"creatures": [{"name": "Wolves", "side": "Ally"}], "sides": {"creatures": "peaceful"}}"#,
        );
        assert_eq!(
            cmds,
            vec![Command::Patch(json!({
                "creatures": [{"name": "Wolves", "side": "Ally"}],
                "sides": {"creatures": "peaceful"}
            }))]
        );
        let mut d = Design::default();
        carry(&cmds, &mut d);
        let wolf = d.tuning.find_kind("wolf").unwrap();
        assert_eq!(d.tuning.kinds()[wolf].sides, Sides::pure(Side::Friend));
        assert_eq!(d.tuning.kinds()[0].sides, Sides::pure(Side::Neutral));
    }

    /// What the review of the sides found read wrongly: "every one of the X" is X alone, a kill of a side
    /// takes only that side, calls for help in other words, a kind brought in with its side by "give me".
    #[test]
    fn sides_review_fixes() {
        let t = zoo(&["dog", "wolf", "rat"]);
        let kind = |name: &str, side: &str| {
            Command::Patch(json!({"creatures": [{"name": name, "side": side}]}))
        };
        for (line, want) in [
            (
                "make every one of the wolves friendly",
                kind("wolf", "friend"),
            ),
            ("every one of the rats is my enemy", kind("rat", "enemy")),
            ("every one of the dogs is my friend", kind("dog", "friend")),
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            assert_eq!(reading.commands, vec![want], "{line}");
        }
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        let them = read("make every one of them neutral", &t);
        assert!(them.whole, "{:?}", them.rest);
        carry(&them.commands, &mut d);
        assert!(
            d.tuning
                .kinds()
                .iter()
                .all(|k| k.sides == Sides::pure(Side::Neutral))
        );
        assert_eq!(d.tuning.strangers(), t.strangers());
        assert_eq!(d.tuning.players(), t.players());
        // A kill of a side takes only that side; with a kind or several sides nothing is done.
        let clear = |side| vec![Command::Act(Action::ClearSide(side))];
        for (line, side) in [
            ("kill all hostile creatures", Side::Enemy),
            ("kill the enemies", Side::Enemy),
            ("kill my enemies", Side::Enemy),
            ("remove my enemies", Side::Enemy),
            ("get rid of the hostile ones", Side::Enemy),
            ("kill the neutral creatures", Side::Neutral),
        ] {
            let reading = read(line, &t);
            assert!(reading.whole, "{line}: {:?}", reading.rest);
            assert_eq!(reading.commands, clear(side), "{line}");
        }
        for line in ["kill the hostile wolves", "kill the hostile players"] {
            let reading = read(line, &t);
            assert!(reading.commands.is_empty() && !reading.whole, "{line}");
        }
        assert!(read("do not kill the enemies", &t).commands.is_empty());
        assert_eq!(
            confirm(&clear(Side::Enemy)[0], 0.0),
            "Done. Every hostile creature around you drops dead."
        );
        assert_eq!(
            agent_actions(&json!([{"clear_creatures": {"side": "hostile"}}, "kill_enemies"])),
            vec![
                Action::ClearSide(Side::Enemy),
                Action::ClearSide(Side::Enemy)
            ]
        );
        // Calls for help in other words.
        for line in [
            "protect me",
            "defend me",
            "come help me",
            "come and help me",
            "get over here",
            "help me out",
            "i need backup",
            "friends follow me",
            "follow me",
        ] {
            assert_eq!(
                read(line, &t).commands,
                vec![Command::Act(Action::Rally)],
                "{line}"
            );
        }
        // "Give me friendly horses" brings the horses in as friends.
        let doc = patch_of("give me friendly horses", &t);
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        let said = game::apply(&doc, &mut d.parts()).confirm();
        assert!(said.ends_with("the horses are your friends now."), "{said}");
        let horse = d.tuning.find_kind("horse").expect("{doc}");
        assert_eq!(d.tuning.kinds()[horse].sides, Sides::pure(Side::Friend));
    }

    /// Wordings a review found read wrongly: a glow said of nothing else is the city's (never the creatures',
    /// and "off" turns it off), size words next to a glow are the glow's, the night's light and the dusk's
    /// colour are no clock, "at night" is the night sky, numbers of glow and trees, short wishes, "reset the
    /// city", "mostly".
    #[test]
    fn city_wordings_of_the_review() {
        let doc = |lines: &[&str]| {
            let mut d = Design::default();
            for line in lines {
                let r = read(line, &d.tuning);
                assert!(r.whole && !r.commands.is_empty(), "{line}: {r:?}");
                carry(&r.commands, &mut d);
            }
            game::document(&d.parts(), false)
        };
        let at = |lines: &[&str], pointer: &str, want: Value| {
            let doc = doc(lines);
            assert_eq!(doc.pointer(pointer), Some(&want), "{lines:?}: {doc}");
            doc
        };
        // Glow: the city's alone; off, less, a little, a number.
        for off in ["turn off the glow", "stop the glow", "no glow"] {
            let d = doc(&["glowing buildings", off]);
            assert_eq!(d.pointer("/city"), None, "{off}: {d}");
            assert_eq!(d.pointer("/creatures"), None, "{off}: {d}");
        }
        at(
            &["glowing buildings", "make the buildings glow less"],
            "/city/glow/walls",
            json!(1),
        );
        let d = at(
            &["make the buildings glow a little"],
            "/city/glow/walls",
            json!(1),
        );
        assert_eq!(d.pointer("/city/form"), None, "{d}");
        assert_eq!(d.pointer("/settings"), None, "{d}");
        at(
            &["set the glow of the streets to four"],
            "/city/glow/streets",
            json!(4),
        );
        at(
            &[
                "glowing buildings",
                "make the buildings glow twice as strong",
            ],
            "/city/glow/walls",
            json!(4),
        );
        // A glow the rules cannot place changes nothing, the creatures neither.
        let t = Tuning::default();
        for line in ["make the windows glow", "make the windows glow yellow"] {
            let r = read(line, &t);
            assert!(r.commands.is_empty() && !r.whole, "{line}: {r:?}");
        }
        // The creatures' glow and the light sticks keep their wordings.
        assert!(matches!(
            read("give me more glow sticks", &t).commands.as_slice(),
            [Command::Tune(Knob::Sticks, _)]
        ));
        assert!(doc(&["make the dogs glow"]).pointer("/creatures").is_some());
        // The night and the dusk: light and colour, the clock stays.
        for line in [
            "make the night brighter",
            "make the night less dark",
            "brighter night",
        ] {
            at(&[line], "/city/sky/night_ambient", json!(2));
            assert!(
                !read(line, &t)
                    .commands
                    .iter()
                    .any(|c| matches!(c, Command::Time(..))),
                "{line}"
            );
        }
        at(
            &["make the night sky darker"],
            "/city/sky/night_ambient",
            json!(0.5),
        );
        at(&["make the dusk purple"], "/city/sky/dusk", json!("purple"));
        let d = at(
            &["make the sky purple at night"],
            "/city/sky/night",
            json!("purple"),
        );
        assert_eq!(d.pointer("/city/sky/day"), None, "{d}");
        // "at night" with no sky jumps the clock there, and is named nowhere as unread.
        let r = read("pink skyscrapers at night", &t);
        assert!(r.whole, "{r:?}");
        assert!(r.commands.contains(&Command::Time("night", 22.0)), "{r:?}");
        // Numbers of the trees.
        at(
            &["three times more trees"],
            "/city/form/trees/count",
            json!(3),
        );
        at(
            &["make trees twice as big"],
            "/city/form/trees/size",
            json!(2),
        );
        at(
            &["half as many trees"],
            "/city/form/trees/count",
            json!(0.5),
        );
        // Wishes that are nothing but what they ask for.
        for (line, pointer) in [
            ("autumn colours", "/city/colors"),
            ("blood moon tonight", "/city/sky"),
            ("lava water", "/city/glow/water"),
            ("thinner buildings", "/city/form/styles/slender"),
            ("tall skinny buildings", "/city/form/styles/slender"),
            ("bigger parks", "/city/form/parks"),
            ("neon citty", "/city/glow"),
        ] {
            let d = doc(&[line]);
            assert!(d.pointer(pointer).is_some(), "{line}: {d}");
        }
        assert_eq!(doc(&["more trees", "normal trees"]).pointer("/city"), None);
        assert_eq!(doc(&["red walls", "default colors"]).pointer("/city"), None);
        // "natural colours" stays the creatures' fur.
        assert_eq!(
            read("natural colours", &t).commands,
            vec![Command::CreatureColor(None)]
        );
        // "reset the city": the form and the look; "mostly" keeps the others.
        assert_eq!(
            doc(&["pyramid city", "red walls", "reset the city"]).pointer("/city"),
            None
        );
        let d = at(&["mostly pyramids"], "/city/form/styles/pyramid", json!(3));
        assert_eq!(
            d.pointer("/city/form/styles/blocks"),
            Some(&json!(1)),
            "{d}"
        );
        // No parks and no plazas: the blocks get buildings, and the watch says so.
        let mut d = Design::default();
        let r = read("no parks and no plazas", &d.tuning);
        let Some(Command::Patch(p)) = r.commands.first() else {
            panic!("{r:?}")
        };
        let said = game::apply(p, &mut d.parts()).confirm();
        assert!(said.contains("every block has a building"), "{said}");
        // Questions stay questions.
        for line in [
            "why is the glow off?",
            "is the night bright?",
            "why are there no parks?",
        ] {
            assert!(read(line, &t).commands.is_empty(), "{line}");
        }
    }

    /// Wordings a second review found read wrongly: an off wish of the creatures' glow never makes them glow,
    /// a glow remark is no wish, how long the nights or days last is not read (no clock, no body), a night
    /// wish next to a creature wish is done, "at night" of creatures is named as unread, "default colours"
    /// brings the creatures' colours back too.
    #[test]
    fn city_wordings_of_the_second_review() {
        // The lines one after another on the design: the document after them and the last reading.
        let run = |lines: &[&str]| {
            let mut d = Design::default();
            let mut last = Reading::default();
            for line in lines {
                last = read(line, &d.tuning);
                carry(&last.commands, &mut d);
            }
            (game::document(&d.parts(), false), last)
        };
        let design = json!({ "version": 1 });
        // Off wishes of the creatures' glow, from the design and with the dogs glowing.
        for off in [
            "turn off the glow of the dogs",
            "switch off the dogs' glow",
            "the dogs' glow off",
            "make the dogs stop glowing",
        ] {
            assert_eq!(run(&[off]).0, design, "{off}");
            let (doc, r) = run(&["make the dogs glow", off]);
            assert_eq!(doc, design, "{off}: {r:?}");
            assert!(r.whole, "{off}: {r:?}");
        }
        // Said of nothing while only the creatures glow: theirs.
        for off in ["stop glowing", "turn off the glow"] {
            assert_eq!(run(&["make the dogs glow", off]).0, design, "{off}");
        }
        let (doc, _) = run(&["make the dogs glow", "make the dogs glow less"]);
        assert_eq!(doc.pointer("/creatures/kinds/0/glow"), Some(&json!(0.4)));
        // Remarks of the glow change nothing.
        for line in [
            "the streets glow too much",
            "the city glows too much",
            "the buildings glow",
            "the dogs glow too much",
            "the dogs glow",
        ] {
            let (doc, r) = run(&[line]);
            assert_eq!(doc, design, "{line}");
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
        // The short wish after a remark lowers the buildings' glow, no creature starts glowing.
        let (doc, r) = run(&[
            "glowing buildings",
            "the buildings glow too much, make them glow less",
        ]);
        assert_eq!(doc.pointer("/city/glow/walls"), Some(&json!(1)), "{r:?}");
        assert_eq!(doc.pointer("/creatures"), None);
        // How long the nights or days last: not read, nothing changes.
        for line in [
            "make the night longer",
            "make the night shorter",
            "make the day last longer",
            "make the dusk last longer",
            "make the days shorter",
            "make the nights shorter",
            "longer nights",
        ] {
            let (doc, r) = run(&[line]);
            assert_eq!(doc, design, "{line}");
            assert!(
                r.commands.is_empty() && !r.whole && !r.rest.is_empty(),
                "{line}: {r:?}"
            );
        }
        // A night wish next to a creature wish: both done.
        let (doc, r) = run(&["make the night brighter and the dogs faster"]);
        assert!(r.whole, "{r:?}");
        assert_eq!(doc.pointer("/city/sky/night_ambient"), Some(&json!(2)));
        assert_eq!(doc.pointer("/settings/creature_speed"), Some(&json!(1.5)));
        // "at night" of creatures is named as unread; the players hiding at night read it.
        for line in [
            "make the dogs faster at night",
            "make the dogs purple at night",
        ] {
            let (_, r) = run(&[line]);
            assert!(
                !r.whole && r.rest.contains(&"at night".to_string()),
                "{line}: {r:?}"
            );
        }
        assert!(run(&["more players hiding at night"]).1.whole);
        // "default colours": the creatures' colours too; the city named, the city alone.
        assert_eq!(
            run(&["purple dogs", "make their eyes blue", "default colors"]).0,
            design
        );
        let (doc, _) = run(&["purple dogs", "red walls", "normal city colours"]);
        assert_eq!(doc.pointer("/city"), None);
        assert!(doc.pointer("/creatures").is_some());
    }

    /// The one-part wishes of `compound_lines_lose_nothing`: each read whole alone, each with a subject of
    /// its own.
    const ONE_PART: [&str; 62] = [
        "make it rain",
        "more cars",
        "red cars",
        "hide the radar",
        "let me fly",
        "giant strangers",
        "three lives",
        "sound off",
        "make it night",
        "turn the fog off",
        "turn the flashlight off",
        "heal me",
        "give me two pets",
        "give me five artifacts",
        "spawn five spiders",
        "make the dogs purple",
        "make the dogs giant",
        "make the dogs glow",
        "make the dogs faster",
        "give the dogs six legs",
        "make the dogs friendly",
        "make the strangers friendly",
        "make the players friendly",
        "make me jump higher",
        "make me faster",
        "make the trees red",
        "make the buildings red",
        "make the streets black",
        "make the grass pink",
        "make the sky green",
        "neon city",
        "make the streets glow",
        "make the buildings pyramids",
        "pointed roofs",
        "no windows",
        "more trees",
        "make the buildings taller",
        "make the pits deeper",
        "make the water green",
        "brighter nights",
        "red fog",
        "make the clouds pink",
        "blow that up",
        "destroy that building",
        "start an earthquake",
        "meteor shower",
        "make buildings indestructible",
        "more debris",
        "bigger explosions",
        "nothing collapses",
        "make the buildings stronger",
        "explosive bullets",
        "turn off destruction",
        "destroy every building",
        "give me a shotgun",
        "make the pistol automatic",
        "switch to the artifact gun",
        "give the other players rifles",
        "make the barrel longer",
        "let me jump twice",
        "give the other players more health",
        "hunter mode",
    ];

    /// What a reading does to a game: the full document after its changes, and what it does besides
    /// (no change of the document, no `Say`).
    fn outcome(cmds: &[Command], d: &mut Design) -> Vec<String> {
        carry(cmds, d);
        cmds.iter()
            .filter(|c| {
                !matches!(
                    c,
                    Command::Patch(_)
                        | Command::Tune(..)
                        | Command::Species(_)
                        | Command::CreatureColor(_)
                        | Command::EyeColor(_)
                        | Command::Say(_)
                )
            })
            .map(|c| format!("{c:?}"))
            .collect()
    }

    /// The outcome to compare: the full document (no fine parameters) and what is done besides, sorted.
    fn tree_doc(d: &mut Design, acts: &[String]) -> (Value, Vec<String>) {
        let mut acts = acts.to_vec();
        acts.sort();
        // The fine parameters are statics other tests change meanwhile; no wish here changes them.
        let mut doc = game::document(&d.parts(), true);
        doc.as_object_mut().map(|doc| doc.remove("params"));
        (doc, acts)
    }

    /// No part of a line of two is lost or changed by the other: "A and B" / "A, B" does what A then B
    /// does, or is not read whole, names words of the part not done, and does A alone, B alone or nothing.
    #[test]
    fn compound_lines_lose_nothing() {
        let t = Tuning::default();
        // What A then B do, each read in the game the one before leaves.
        let seq = |lines: &[&str]| {
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let mut acts = Vec::new();
            for line in lines {
                let r = read(line, &d.tuning);
                acts.extend(outcome(&r.commands, &mut d));
            }
            tree_doc(&mut d, &acts)
        };
        let alone: Vec<String> = ONE_PART
            .iter()
            .map(|one| (one, read(one, &t)))
            .filter(|(_, r)| !r.whole || r.commands.is_empty())
            .map(|(one, r)| format!("{one}: {r:?}"))
            .collect();
        assert!(alone.is_empty(), "{alone:#?}");
        let mut bad = Vec::new();
        for a in ONE_PART {
            for b in ONE_PART {
                if a == b {
                    continue;
                }
                for line in [format!("{a} and {b}"), format!("{a}, {b}")] {
                    let r = read(&line, &t);
                    let mut d = Design {
                        tuning: t.clone(),
                        ..Design::default()
                    };
                    let acts = outcome(&r.commands, &mut d);
                    let got = tree_doc(&mut d, &acts);
                    let both = seq(&[a, b]);
                    // A palette is the base the other look wishes of a line go on (the `city`
                    // section's contract), whichever is said first.
                    let palette = [a, b].contains(&"neon city")
                        && [a, b].iter().any(|x| {
                            let w = words(x);
                            w.iter()
                                .any(|x| look_noun(x).is_some() || SKY_WORDS.contains(&x.as_str()))
                        });
                    let ok = if r.whole {
                        got == both
                            || (palette
                                && got == seq(&["neon city", if a == "neon city" { b } else { a }]))
                    } else {
                        let of = |x: &str| words(x);
                        let named = |x: &str| r.rest.iter().any(|w| of(x).contains(w));
                        (got == seq(&[a]) && named(b))
                            || (got == seq(&[b]) && named(a))
                            || (got == seq(&[]) && !r.rest.is_empty())
                    };
                    if !ok {
                        let mut places = Vec::new();
                        differ(&got.0, &both.0, "", &mut places);
                        bad.push(format!(
                            "{line}: whole {} rest {:?} cmds {:?}; differs at {places:?}, does {:?}, A then B does {:?}",
                            r.whole, r.rest, r.commands, got.1, both.1
                        ));
                    }
                }
            }
        }
        // Things of different realms listed before one wish share it: each gets it, none is lost.
        for (line, each) in [
            (
                "make me and the dogs faster",
                &["make me faster", "make the dogs faster"][..],
            ),
            (
                "make the dogs and me faster",
                &["make the dogs faster", "make me faster"],
            ),
            (
                "make me and the strangers faster",
                &["make me faster", "make the strangers faster"],
            ),
            (
                "make me, the strangers and the dogs faster",
                &[
                    "make me faster",
                    "make the strangers faster",
                    "make the dogs faster",
                ],
            ),
            (
                "give me and the strangers more health",
                &["give me more health", "give the strangers more health"],
            ),
            // A weapon asked for that is carried already is all its part asks.
            (
                "give me a pistol and make me fly",
                &["give me a pistol", "make me fly"],
            ),
            // A barrel named next to its length is read.
            (
                "make the barrel of my gun longer and make me fly",
                &["make the barrel longer", "make me fly"],
            ),
        ] {
            let r = read(line, &t);
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let acts = outcome(&r.commands, &mut d);
            if !r.whole || tree_doc(&mut d, &acts) != seq(each) {
                bad.push(format!("{line}: {r:?}"));
            }
        }
        for b in &bad {
            println!("LOST: {b}");
        }
        assert!(bad.is_empty(), "{} lines lose or change a part", bad.len());
    }

    /// Wishes of a verb, a thing and a value, each read whole alone: what the parts that lean on them
    /// (`compound_lines_lean`) take from them.
    const WISHES: [(&str, &str, &str); 21] = [
        ("make", "the dogs", "purple"),
        ("make", "the dogs", "faster"),
        ("make", "the dogs", "friendly"),
        ("make", "the dogs", "glow"),
        ("make", "the dogs", "giant"),
        ("make", "the strangers", "friendly"),
        ("make", "the players", "friendly"),
        ("make", "the trees", "red"),
        ("make", "the buildings", "red"),
        ("make", "the buildings", "taller"),
        ("make", "the buildings", "stronger"),
        ("paint", "the streets", "black"),
        ("make", "the grass", "pink"),
        ("make", "the sky", "green"),
        ("make", "the streets", "glow"),
        ("make", "the water", "green"),
        ("make", "the clouds", "pink"),
        ("make", "the pits", "deeper"),
        ("turn", "the fog", "off"),
        ("turn", "the flashlight", "off"),
        ("make", "me", "faster"),
    ];

    /// Checks a line of a wish and parts that lean on it against the wishes spelled out: the line does
    /// exactly what the wish and some of the spelled-out wishes do in turn (each read whole as a line of
    /// its own), it is read whole when those are all of them, and for every other part it names words of
    /// that part or answers it ("There are no spiders."). The trouble in words, or None.
    fn leans_right(
        line: &str,
        wish: &str,
        parts: &[(String, String)],
        t: &Tuning,
    ) -> Option<String> {
        let r = read(line, t);
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        let acts = outcome(&r.commands, &mut d);
        let got = tree_doc(&mut d, &acts);
        let says = r.commands.iter().any(|c| matches!(c, Command::Say(_)));
        // The wish the parts lean on, alone; a wish the rules leave unread makes the line not whole.
        let first = read(wish, t);
        // Every choice of the parts carried out.
        let fits = (0..1usize << parts.len()).any(|mask| {
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let mut acts = outcome(&first.commands, &mut d);
            for (k, (_, spelled)) in parts.iter().enumerate() {
                if mask & (1 << k) == 0 {
                    continue;
                }
                let one = read(spelled, &d.tuning);
                if !one.whole || one.commands.is_empty() {
                    return false;
                }
                acts.extend(outcome(&one.commands, &mut d));
            }
            let named = (0..parts.len()).all(|k| {
                mask & (1 << k) != 0
                    || says
                    || unread(&parts[k].0).iter().any(|x| r.rest.contains(x))
            });
            let all = mask + 1 == 1 << parts.len() && first.whole && !first.commands.is_empty();
            tree_doc(&mut d, &acts) == got && named && r.whole == all
        });
        (!fits).then(|| {
            format!(
                "{line}: whole {} rest {:?} cmds {:?} (spelled out: {:?})",
                r.whole,
                r.rest,
                r.commands,
                parts.iter().map(|p| &p.1).collect::<Vec<_>>()
            )
        })
    }

    /// A wish followed by parts that lean on it gives exactly what the spelled-out wishes give, or is not
    /// read whole, names the words of the parts not done and does the rest as when said alone. A part that
    /// only names a thing and says "too" is the wish said of that thing, "their <part> too" the wish said
    /// of that part of the thing, "make them <value>" and a bare value are said of the thing of the part
    /// before; in lines of two parts and of three, joined by "and", by commas and by both.
    #[test]
    fn compound_lines_lean() {
        let t = zoo(&["dog", "bear"]);
        const THINGS: [&str; 14] = [
            "the stairs",
            "the paving",
            "the dogs",
            "the bears",
            "spiders",
            "the clouds",
            "the pets",
            "the strangers",
            "the players",
            "the trees",
            "the water",
            "the buildings",
            "the railings",
            "me",
        ];
        const VALUES: [&str; 6] = ["smaller", "blue", "glow", "faster", "taller", "friendly"];
        const BARE: [&str; 6] = [
            "bigger",
            "taller",
            "faster",
            "red",
            "stronger",
            "twice as big",
        ];
        let alone: Vec<String> = WISHES
            .iter()
            .map(|(v, thing, x)| format!("{v} {thing} {x}"))
            .filter(|wish| {
                let r = read(wish, &t);
                !r.whole || r.commands.is_empty()
            })
            .collect();
        assert!(alone.is_empty(), "{alone:#?}");
        let mut bad = Vec::new();
        let mut count = 0;
        let mut check = |line: String, wish: &str, parts: &[(String, String)]| {
            count += 1;
            bad.extend(leans_right(&line, wish, parts, &t));
        };
        for (v, thing, x) in WISHES {
            let wish = format!("{v} {thing} {x}");
            for other in THINGS.iter().filter(|o| *o != &thing) {
                let spelled = format!("{v} {other} {x}");
                for part in [format!("{other} too"), format!("{other} too please")] {
                    for join in [" and ", ", "] {
                        check(
                            format!("{wish}{join}{part}"),
                            &wish,
                            &[(part.clone(), spelled.clone())],
                        );
                    }
                }
            }
            for limb in ["eyes", "legs"] {
                let part = format!("their {limb} too");
                let spelled = format!("{v} {thing} {limb} {x}");
                check(
                    format!("{wish}, {part}"),
                    &wish,
                    &[(part.clone(), spelled.clone())],
                );
                check(format!("{wish} and {part}"), &wish, &[(part, spelled)]);
            }
            for value in VALUES {
                let part = format!("make them {value}");
                let spelled = format!("make {thing} {value}");
                check(
                    format!("{wish} and {part}"),
                    &wish,
                    &[(part.clone(), spelled.clone())],
                );
                check(format!("{wish}, {part}"), &wish, &[(part, spelled)]);
            }
            for value in BARE {
                // A colour after a colour is a list of colours, no part of its own.
                let colour = |x: &str| COLORS.iter().any(|c| c.0 == x);
                if colour(x) && colour(value) {
                    continue;
                }
                let spelled = format!("{v} {thing} {value}");
                check(
                    format!("{wish} and {value}"),
                    &wish,
                    &[(value.to_string(), spelled)],
                );
            }
            // Three parts: two things that say "too", and a thing that says "too" with a wish about it
            // ("them" is the thing of the part before).
            for (one, two) in [
                ("the stairs", "the water"),
                ("the bears", "the trees"),
                ("the clouds", "the pets"),
                ("spiders", "the paving"),
            ] {
                if one == thing || two == thing {
                    continue;
                }
                let first = (format!("{one} too"), format!("{v} {one} {x}"));
                let second = (format!("{two} too"), format!("{v} {two} {x}"));
                let glow = ("make them glow".to_string(), format!("make {one} glow"));
                for (j1, j2) in [
                    (" and ", " and "),
                    (", ", ", "),
                    (", ", ", and "),
                    (", ", " and "),
                    (" and ", ", "),
                ] {
                    check(
                        format!("{wish}{j1}{}{j2}{}", first.0, second.0),
                        &wish,
                        &[first.clone(), second.clone()],
                    );
                    check(
                        format!("{wish}{j1}{}{j2}{}", first.0, glow.0),
                        &wish,
                        &[first.clone(), glow.clone()],
                    );
                }
            }
        }
        // A wish the rules leave unread before a part that says "too": its words are named, and the part
        // does its spelled-out wish or is named too.
        const UNREAD: [(&str, &str, &str); 4] = [
            ("make", "the walls", "metal"),
            ("make", "the stairs", "metal"),
            ("make", "the dogs", "shiny"),
            ("make", "the railings", "bigger"),
        ];
        let mut unnamed = Vec::new();
        for (v, thing, x) in UNREAD {
            let wish = format!("{v} {thing} {x}");
            assert!(read(&wish, &t).commands.is_empty(), "{wish} is read");
            for other in THINGS.iter().filter(|o| **o != thing) {
                let part = format!("{other} too");
                for join in [" and ", ", "] {
                    let line = format!("{wish}{join}{part}");
                    let r = read(&line, &t);
                    if r.whole || !content(&wish).iter().all(|w| r.rest.contains(w)) {
                        unnamed.push(format!("{line}: the unread wish is not named: {r:?}"));
                    }
                    check(line, &wish, &[(part.clone(), format!("{v} {other} {x}"))]);
                }
            }
        }
        bad.extend(unnamed);
        // A remark before parts that say "too" asks nothing: the line changes nothing, in two parts and in
        // three.
        const REMARKS: [&str; 4] = [
            "the dogs are slow",
            "the dogs are boring",
            "the dogs are cute",
            "the bears are fast",
        ];
        for remark in REMARKS {
            assert!(read(remark, &t).commands.is_empty(), "{remark} is read");
            let mut lines = Vec::new();
            for (n, other) in THINGS.iter().enumerate() {
                let next = THINGS[(n + 5) % THINGS.len()];
                lines.push(format!("{remark} and {other} too"));
                lines.push(format!("{remark}, {other} too"));
                lines.push(format!("{remark}, {other} too, and {next} too"));
                lines.push(format!("{remark} and {other} too and {next} too"));
            }
            for line in lines {
                count += 1;
                let r = read(&line, &t);
                if !r.commands.is_empty() {
                    bad.push(format!("{line}: a remark does {:?}", r.commands));
                }
            }
        }
        assert!(count >= 1500, "{count} lines with parts that lean");
        for b in &bad {
            println!("LEANS WRONG: {b}");
        }
        assert!(
            bad.is_empty(),
            "{} of {count} lines read a part wrongly",
            bad.len()
        );
    }

    /// A wish about one thing followed by a bare value, a direction word or "make it / them <value>" never
    /// changes another thing's part of the document, for every pair of creatures, pets, strangers, other
    /// players, the city's look, its form, the sky, the trees, the destruction settings, the player's own
    /// settings, the railings (the look's metal group) and a remark about the dogs: the part is about the
    /// thing of the part before, and only that thing's rules read it.
    #[test]
    fn subjects_keep_their_rules() {
        // A wish about each thing, and where its part of the document is.
        const SUBJECTS: [(&str, &str, &[&str]); 16] = [
            (
                "cars",
                "make the cars red",
                &[
                    "/world/car_colors",
                    "/settings/car",
                    "/settings/reckless_cars",
                    "/settings/parked_cars",
                ],
            ),
            (
                "weather",
                "make it rain",
                &["/weather", "/settings/cloud", "/settings/wind"],
            ),
            (
                "screen",
                "hide the radar",
                &[
                    "/settings/radar",
                    "/settings/compass",
                    "/settings/crosshair",
                    "/settings/fps_clock",
                    "/settings/health_bar",
                    "/settings/field_of_view",
                ],
            ),
            (
                "creatures",
                "make the dogs purple",
                &[
                    "/creatures",
                    "/sides/creatures",
                    "/settings/creature_",
                    "/settings/pack_size",
                    "/settings/barking",
                    "/settings/tame_share",
                ],
            ),
            ("pets", "give me two pets", &["/settings/pets", "/pet_kind"]),
            (
                "strangers",
                "make the strangers friendly",
                &[
                    "/sides/strangers",
                    "/settings/strangers",
                    "/settings/stranger_",
                    "/world/stranger_",
                ],
            ),
            (
                "players",
                "make the players friendly",
                &["/sides/players", "/settings/rival"],
            ),
            (
                "look",
                "make the streets black",
                &[
                    "/city/colors",
                    "/city/textures",
                    "/city/glow",
                    "/city/shine",
                    "/city/palette",
                ],
            ),
            (
                "form",
                "no windows",
                &[
                    "/city/form/windows",
                    "/city/form/doors",
                    "/city/form/styles",
                    "/city/form/roofs",
                    "/settings/building_",
                    "/settings/towers",
                    "/settings/pit",
                    "/settings/passages",
                    "/settings/hills",
                ],
            ),
            ("sky", "make the sky green", &["/city/sky"]),
            (
                "railings",
                "make the railings red",
                &[
                    "/city/colors",
                    "/city/textures",
                    "/city/glow",
                    "/city/shine",
                    "/city/palette",
                ],
            ),
            (
                "a remark about the dogs",
                "the dogs are slow",
                &[
                    "/creatures",
                    "/sides/creatures",
                    "/settings/creature_",
                    "/settings/pack_size",
                    "/settings/barking",
                    "/settings/tame_share",
                ],
            ),
            (
                "trees",
                "make the trees red",
                &["/trees", "/city/form/trees"],
            ),
            (
                "destruction",
                "more debris",
                &[
                    "/settings/collapse",
                    "/settings/destructible",
                    "/settings/blast_",
                    "/settings/debris_",
                    "/settings/self_damage",
                    "/settings/chain_reaction",
                    "/settings/smash_size",
                    "/settings/bullet_blast",
                    "/settings/artifact_blast",
                ],
            ),
            (
                "weapons",
                "make the pistol automatic",
                &["/weapons", "/equipped", "/rival_weapon"],
            ),
            (
                "me",
                "make me faster",
                &[
                    "/settings/run_speed",
                    "/settings/jump_height",
                    "/settings/god_mode",
                    "/settings/health_regen",
                    "/settings/infinite_ammo",
                    "/settings/pistol_damage",
                    "/settings/player_size",
                    "/settings/max_health",
                    "/settings/jumps",
                    "/settings/fall_damage",
                    "/settings/fly",
                    "/settings/ghost",
                    "/settings/walk_speed",
                ],
            ),
        ];
        const TAILS: [&str; 30] = [
            " and more legs",
            " and ten heads",
            " and no tail",
            " and blue eyes",
            " and bigger",
            " and smaller",
            " and faster",
            " and slower",
            " and taller",
            " and shorter",
            " and stronger",
            " and weaker",
            " and red",
            " and twice as big",
            " and glowing",
            " and friendly",
            ", bigger please",
            ", make it bigger",
            ", make it shorter",
            ", make it glow",
            " and make them faster",
            " and make them red",
            " and make them taller",
            " and make them friendly",
            " and make them stronger",
            " and give them wings",
            " and metal",
            " and stone",
            ", make them metal",
            ", make it stone",
        ];
        let t = zoo(&["dog", "bear"]);
        let mut bad = Vec::new();
        for (a, wish, own) in SUBJECTS {
            for tail in TAILS {
                let line = format!("{wish}{tail}");
                let mut d = Design {
                    tuning: t.clone(),
                    ..Design::default()
                };
                let start = tree_doc(&mut d, &[]).0;
                let r = read(&line, &d.tuning);
                outcome(&r.commands, &mut d);
                let mut places = Vec::new();
                differ(&start, &tree_doc(&mut d, &[]).0, "", &mut places);
                for (b, _, theirs) in SUBJECTS {
                    let of = |list: &[&str], at: &str| list.iter().any(|x| at.starts_with(x));
                    let wrong: Vec<&String> = places
                        .iter()
                        .filter(|at| a != b && of(theirs, at) && !of(own, at))
                        .collect();
                    if !wrong.is_empty() {
                        bad.push(format!("{line}: a wish about {a} changes {b} at {wrong:?}"));
                    }
                }
                // A change of the trees' colour is no change of the document here: it is the trees' alone.
                let trees = r
                    .commands
                    .iter()
                    .any(|c| matches!(c, Command::TreeColor(_) | Command::TreesStill(_)));
                if trees && a != "trees" {
                    bad.push(format!("{line}: a wish about {a} changes the trees"));
                }
            }
        }
        // A wish said of things of different realms changes each of them by its own rules, nothing else:
        // the player's running speed and the creatures' speed, never one for both.
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        let start = tree_doc(&mut d, &[]).0;
        let r = read("make me and the dogs faster", &d.tuning);
        outcome(&r.commands, &mut d);
        let mut places = Vec::new();
        differ(&start, &tree_doc(&mut d, &[]).0, "", &mut places);
        let speeds = places.len() == 2
            && places.contains(&"/settings/run_speed".to_string())
            && places
                .iter()
                .any(|at| at.starts_with("/creatures/kinds/") && at.ends_with("/speed"));
        if !speeds {
            bad.push(format!("make me and the dogs faster: {places:?} {r:?}"));
        }
        // The rain's strength is no wish to change the snow into rain; the barrels' length is no count.
        let mut snow = t.clone();
        snow.weather.kind = crate::weather::Kind::Snow;
        let r = read("make the rain weaker", &snow);
        if r.commands != [Command::Say("It is not raining.".into())] {
            bad.push(format!("make the rain weaker while it snows: {r:?}"));
        }
        for (line, length) in [
            ("make the barrels shorter", 1.0 / 1.5),
            ("make the barrels longer", 1.5),
            ("give my pistol longer barrels", 1.5),
        ] {
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let start = tree_doc(&mut d, &[]).0;
            let r = read(line, &d.tuning);
            outcome(&r.commands, &mut d);
            let end = tree_doc(&mut d, &[]).0;
            let at =
                |doc: &Value, f: &str| doc.pointer(&format!("/weapons/weapons/0/{f}")).cloned();
            let had = at(&start, "length").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let has = at(&end, "length").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if !r.whole
                || at(&start, "barrels") != at(&end, "barrels")
                || (has - had * length).abs() > 0.01
            {
                bad.push(format!("{line}: length {had} -> {has}, {r:?}"));
            }
        }
        for b in &bad {
            println!("WRONG THING: {b}");
        }
        assert!(bad.is_empty(), "{} lines change another thing", bad.len());
    }

    /// What the review of the sweep found, each line with its exact outcome: three parts are all done, a
    /// part that says "too" is the wish before said of its own thing and never read as said (no pet more,
    /// no kind added, no kind gone), "their eyes too" is the eyes, a "make them ..." after an add or a spawn
    /// is a change of its own (so the watch tells it), a part about the pets is the pets', a part that names
    /// nothing is about the thing of the part before (the buildings, the debris of a remark), the strangers
    /// have no speed, and the destruction wordings "set collapse to zero", "set the smash size to 8" and "it
    /// is time for an earthquake". Of the second round: "the X too" after a remark is part of the remark,
    /// "me too" is the player's, an unread first part is named, and the railings are no creatures'.
    #[test]
    fn sweep_review_lines() {
        // A line in a game with these kinds after the lines before it: the document, the places it
        // changed, what it does besides, and its reading.
        let after = |kinds: &[&str], before: &[&str], line: &str| {
            let mut d = Design {
                tuning: zoo(kinds),
                ..Design::default()
            };
            for b in before {
                let r = read(b, &d.tuning);
                outcome(&r.commands, &mut d);
            }
            let start = tree_doc(&mut d, &[]).0;
            let r = read(line, &d.tuning);
            let acts = outcome(&r.commands, &mut d);
            let doc = tree_doc(&mut d, &[]).0;
            let mut places = Vec::new();
            differ(&start, &doc, "", &mut places);
            places.sort();
            (doc, places, acts, r)
        };
        let says = |r: &Reading| -> Vec<String> {
            r.commands
                .iter()
                .filter_map(|c| match c {
                    Command::Say(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        // Three parts, joined by commas, "and" or both: every part is done.
        for line in [
            "paint the grass blue, the water too, and the stairs too",
            "paint the grass blue and the water too and the stairs too",
            "paint the grass blue, the water too and the stairs too",
            "paint the grass blue, the water too, the stairs too",
        ] {
            let (doc, places, _, r) = after(&["dog"], &[], line);
            assert!(r.whole && r.rest.is_empty(), "{line}: {r:?}");
            assert_eq!(
                places,
                [
                    "/city/colors/grass",
                    "/city/colors/stairs",
                    "/city/colors/water"
                ],
                "{line}"
            );
            for at in &places {
                assert_eq!(doc.pointer(at), Some(&json!("blue")), "{line}");
            }
        }
        let (doc, places, _, r) = after(
            &["dog"],
            &[],
            "make the sky red, the fog too, and the clouds too",
        );
        assert!(r.whole, "{r:?}");
        assert_eq!(
            places,
            ["/city/sky/clouds", "/city/sky/day", "/city/sky/fog"]
        );
        assert_eq!(doc.pointer("/city/sky/clouds"), Some(&json!("red")));
        let (doc, places, _, r) = after(
            &["dog"],
            &[],
            "make the dogs red, the grass too, and the stairs too",
        );
        assert!(r.whole, "{r:?}");
        assert_eq!(
            places,
            [
                "/city/colors/grass",
                "/city/colors/stairs",
                "/creatures/kinds/0/color"
            ]
        );
        assert_eq!(doc.pointer("/city/colors/stairs"), Some(&json!("red")));
        // "The pets too" is no pet more: the pets have no speed or size, and are friends already.
        for (line, place) in [
            (
                "make the dogs faster and the pets too",
                "/settings/creature_speed",
            ),
            (
                "make the dogs bigger and the pets too",
                "/settings/creature_size",
            ),
        ] {
            for before in [&[][..], &["give me two pets"]] {
                let (_, places, _, r) = after(&["dog"], before, line);
                assert_eq!(places, [place], "{line}: {r:?}");
                assert!(!r.whole && r.rest == ["pets"], "{line}: {r:?}");
            }
        }
        let (doc, places, _, r) = after(
            &["dog"],
            &["give me three pets"],
            "make the dogs friendly and the pets too",
        );
        assert_eq!(places, ["/creatures/kinds/0/side"], "{r:?}");
        assert_eq!(doc.pointer("/settings/pets"), Some(&json!(3)));
        assert_eq!(says(&r), ["Your pets are always your friends."]);
        // Three parts with creatures and the trees: nobody is gone.
        for line in [
            "make the dogs purple, the bears too, and the trees too",
            "make the dogs purple, the bears too and the trees too",
        ] {
            let (doc, places, acts, r) = after(&["dog", "bear"], &[], line);
            assert!(r.whole && r.rest.is_empty(), "{line}: {r:?}");
            assert_eq!(
                places,
                ["/creatures/kinds/0/color", "/creatures/kinds/1/color"],
                "{line}"
            );
            assert_eq!(doc.pointer("/creatures/kinds/0/name"), Some(&json!("dog")));
            assert_eq!(
                doc.pointer("/creatures/kinds/1/color"),
                Some(&json!("purple"))
            );
            assert!(
                acts.iter()
                    .any(|a| a.starts_with("TreeColor(Some((\"purple\"")),
                "{acts:?}"
            );
        }
        // A kind that is not there is answered as when asked alone, never added.
        for (line, place) in [
            (
                "make the dogs friendly and the spiders too",
                "/creatures/kinds/0/side",
            ),
            (
                "make the dogs purple and the spiders too",
                "/creatures/kinds/0/color",
            ),
            (
                "make the dogs glow and the spiders too",
                "/creatures/kinds/0/glow",
            ),
        ] {
            let (doc, places, _, r) = after(&["dog"], &[], line);
            assert_eq!(places, [place], "{line}: {r:?}");
            assert_eq!(doc.pointer("/creatures/kinds/1"), None, "{line}");
            assert!(!r.whole, "{line}: {r:?}");
            assert!(
                says(&r)[0].starts_with("There are no spiders."),
                "{line}: {r:?}"
            );
        }
        // With spiders there, they get the wish.
        let (doc, _, _, r) = after(
            &["dog", "spider"],
            &[],
            "make the dogs friendly and the spiders too",
        );
        assert!(r.whole, "{r:?}");
        assert_eq!(
            doc.pointer("/creatures/kinds/1/side"),
            Some(&json!("friend"))
        );
        // "Their eyes too" is the eyes; "their roofs too" the roofs.
        let (doc, places, _, r) = after(&["dog"], &[], "make the dogs blue and their eyes too");
        assert!(r.whole, "{r:?}");
        assert_eq!(
            places,
            ["/creatures/kinds/0/color", "/creatures/kinds/0/eye_color"]
        );
        assert_eq!(
            doc.pointer("/creatures/kinds/0/eye_color"),
            Some(&json!("blue"))
        );
        let (_, places, _, r) = after(&["dog"], &[], "make the buildings red and their roofs too");
        assert!(r.whole, "{r:?}");
        assert_eq!(places, ["/city/colors/floors", "/city/colors/walls"]);
        // After an add or a spawn a "make them ..." is told: a new kind tells what it is made of, so one
        // patch does ("Spiders join the dogs, the spiders are blue").
        let (doc, _, _, r) = after(&["dog"], &[], "add spiders and make them blue");
        assert!(r.whole, "{r:?}");
        assert!(
            tells(&r.commands, &zoo(&["dog"])) >= 2,
            "the colour is told: {r:?}"
        );
        assert_eq!(
            doc.pointer("/creatures/kinds/1/color"),
            Some(&json!("blue"))
        );
        let (doc, _, _, r) = after(&["dog"], &[], "add wolves and make them huge and purple");
        assert!(r.whole && tells(&r.commands, &zoo(&["dog"])) >= 3, "{r:?}");
        assert_eq!(
            doc.pointer("/creatures/kinds/1/color"),
            Some(&json!("purple"))
        );
        assert_eq!(doc.pointer("/creatures/kinds/1/size"), Some(&json!(3)));
        let (doc, _, acts, r) = after(
            &["dog"],
            &[],
            "spawn two bears, make them purple and give them wings",
        );
        assert!(r.whole && tells(&r.commands, &zoo(&["dog"])) >= 4, "{r:?}");
        assert!(acts.iter().any(|a| a.starts_with("Act(Spawn")), "{acts:?}");
        assert_eq!(
            doc.pointer("/creatures/kinds/1/color"),
            Some(&json!("purple"))
        );
        assert!(
            doc.pointer("/creatures/kinds/1/wings")
                .and_then(Value::as_f64)
                > Some(0.0)
        );
        // The strangers' speed and size are theirs (step 6), never their number.
        for (line, at) in [
            ("make the strangers faster", "/settings/stranger_speed"),
            ("make the strangers slower", "/settings/stranger_speed"),
            ("make the strangers bigger", "/settings/stranger_size"),
        ] {
            let (_, places, acts, r) = after(&["dog"], &[], line);
            assert!(
                places == [at.to_string()] && acts.is_empty() && r.whole,
                "{line}: {places:?} {r:?}"
            );
        }
        let (_, places, _, r) = after(&["dog"], &[], "make the dogs slower and the strangers too");
        assert_eq!(
            places,
            ["/settings/creature_speed", "/settings/stranger_speed"],
            "{r:?}"
        );
        assert!(r.whole, "{r:?}");
        let (doc, _, _, r) = after(&["dog"], &[], "more strangers");
        assert!(r.whole, "{r:?}");
        assert_eq!(doc.pointer("/settings/strangers"), Some(&json!(1.5)));
        // "Them" after the pets is the pets: pet dragons, the dogs stay dogs.
        for (line, kind, pets) in [
            ("give me two pets and make them dragons", "dragon", 2),
            ("three pets and make them spiders", "spider", 3),
        ] {
            let (doc, _, _, r) = after(&["dog"], &[], line);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(doc.pointer("/pet_kind"), Some(&json!(kind)), "{line}");
            assert_eq!(doc.pointer("/settings/pets"), Some(&json!(pets)), "{line}");
            assert_eq!(
                doc.pointer("/creatures/kinds/0/base"),
                Some(&json!("dog")),
                "{line}"
            );
            assert_eq!(
                doc.pointer("/creatures/kinds/1/share"),
                Some(&json!(0)),
                "{line}"
            );
        }
        // A part that names nothing is about the thing of the part before, also of a remark.
        let (doc, places, _, r) = after(&["dog"], &[], "make the buildings stronger and taller");
        assert!(r.whole, "{r:?}");
        assert_eq!(places, ["/settings/building_height", "/settings/collapse"]);
        assert_eq!(doc.pointer("/settings/building_height"), Some(&json!(1.5)));
        let (doc, places, _, r) =
            after(&["dog"], &[], "the debris stays too long, make it shorter");
        assert!(r.whole && r.rest.is_empty(), "{r:?}");
        assert_eq!(places, ["/settings/debris_life"]);
        assert!(doc.pointer("/settings/debris_life").and_then(Value::as_f64) < Some(1.0));
        // A part that takes back what the part before asks is not done.
        let (_, places, _, r) = after(&["dog"], &[], "bigger explosions and make them smaller");
        assert_eq!(places, ["/settings/blast_size"], "{r:?}");
        assert!(!r.whole && r.rest == ["smaller"], "{r:?}");
        // The destruction settings by their names, and a wish said as "it is time for".
        let (doc, _, _, r) = after(&["dog"], &[], "set collapse to zero");
        assert!(r.whole, "{r:?}");
        assert_eq!(doc.pointer("/settings/collapse"), Some(&json!(0)));
        let (doc, _, _, r) = after(&["dog"], &[], "set the smash size to 8");
        assert!(r.whole, "{r:?}");
        assert_eq!(doc.pointer("/settings/smash_size"), Some(&json!(8)));
        for line in [
            "it is time for an earthquake",
            "it's time for an earthquake",
        ] {
            let (_, _, acts, r) = after(&["dog"], &[], line);
            assert!(r.whole, "{line}: {r:?}");
            assert_eq!(acts, ["Act(Earthquake(1))"], "{line}");
        }
        let (_, places, acts, r) = after(&["dog"], &[], "that was a big earthquake");
        assert!(places.is_empty() && acts.is_empty(), "{r:?}");
        // After a remark, "the X too" is part of the remark: nothing is added, nothing changes.
        for line in [
            "the dogs are boring and the bears too",
            "the dogs are slow and the wolves too",
            "the dogs are cute, the spiders too",
            "the dogs are slow, the bears too, and the wolves too",
            "the dogs are slow and the pets too",
            "the dogs are fast and the pets too",
            "the dogs are slow and me too",
        ] {
            let (_, places, acts, r) = after(&["dog"], &[], line);
            assert!(
                places.is_empty() && acts.is_empty(),
                "{line}: {places:?} {r:?}"
            );
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
        // "Me too" is the wish said of the player, or named; never a kind added.
        let (_, places, _, r) = after(&["dog"], &[], "make the dogs faster and me too");
        assert!(r.whole, "{r:?}");
        assert_eq!(places, ["/settings/creature_speed", "/settings/run_speed"]);
        // The player has a size since step 6.
        let (_, places, _, r) = after(&["dog"], &[], "make the dogs bigger and me too");
        assert_eq!(
            places,
            ["/settings/creature_size", "/settings/player_size"],
            "{r:?}"
        );
        assert!(r.whole, "{r:?}");
        let (doc, places, _, r) = after(&["dog"], &[], "make the bears faster and me too");
        assert_eq!(places, ["/settings/run_speed"], "{r:?}");
        assert_eq!(doc.pointer("/creatures/kinds/1"), None);
        assert!(says(&r)[0].starts_with("There are no bears."), "{r:?}");
        // A first part the rules leave unread is named when a "too" part after it is done.
        for line in [
            "make the walls metal and the dogs too",
            "make the stairs metal and the dogs too",
        ] {
            let (_, places, _, r) = after(&["dog"], &[], line);
            assert_eq!(places, ["/creatures/kinds/0/metal"], "{line}: {r:?}");
            assert!(
                !r.whole && r.rest.contains(&"metal".to_string()),
                "{line}: {r:?}"
            );
        }
        let (_, places, _, r) = after(&["dog"], &[], "make the dogs shiny and the streets too");
        assert_eq!(places, ["/city/shine/streets"], "{r:?}");
        assert!(!r.whole && r.rest == ["dogs", "shiny"], "{r:?}");
        let (_, places, _, r) = after(&["dog"], &[], "make the dogs shiny and the bears too");
        assert!(places.is_empty(), "{r:?}");
        assert!(!r.whole && r.rest.contains(&"shiny".to_string()), "{r:?}");
        assert!(says(&r)[0].starts_with("There are no bears."), "{r:?}");
        // The railings are the city's metal: the creatures' rules never read them.
        let (_, places, _, r) = after(&["dog"], &[], "make the railings metal");
        assert!(places.is_empty() && !r.whole, "{r:?}");
        let (_, places, _, r) = after(
            &["dog", "bear"],
            &[],
            "make the railings metal and the bears too",
        );
        assert_eq!(places, ["/creatures/kinds/1/metal"], "{r:?}");
        assert!(
            !r.whole && r.rest.contains(&"railings".to_string()),
            "{r:?}"
        );
        let (_, places, _, r) = after(&["dog"], &[], "make the rocks metal");
        assert!(places.is_empty() && !r.whole, "{r:?}");
        // Metal said of no surface is still what a body is made of.
        let (_, places, _, r) = after(&["dog"], &[], "make them metal");
        assert!(r.whole, "{r:?}");
        assert_eq!(places, ["/creatures/kinds/0/metal"]);
        // What a second review found. "Their glow too" is done or named, never dropped.
        for line in [
            "make the streets red and their glow too",
            "make the dogs red and their glow too",
            "make the dogs faster and their bite too",
        ] {
            let (_, places, _, r) = after(&["dog"], &[], line);
            assert!(
                places.len() > 1 || !r.rest.is_empty(),
                "{line}: {places:?} {r:?}"
            );
        }
        // "Their eyes" are those of the kind named last.
        for (line, want) in [
            (
                "make the dogs red, the bears too, and their eyes too",
                "red",
            ),
            (
                "make the dogs red and the bears too and their eyes green",
                "green",
            ),
        ] {
            let (doc, _, _, r) = after(&["dog", "bear", "spider"], &[], line);
            assert_eq!(
                doc.pointer("/creatures/kinds/1/eye_color"),
                Some(&json!(want)),
                "{line}: {r:?}"
            );
            let (plain, _, _, _) = after(&["dog", "bear", "spider"], &[], "");
            assert_eq!(
                doc.pointer("/creatures/kinds/0/eye_color"),
                plain.pointer("/creatures/kinds/0/eye_color"),
                "{line}"
            );
        }
        // One kind that is not there is said once.
        let (_, _, _, r) = after(&["dog"], &[], "make the bears bigger and faster");
        assert_eq!(says(&r).len(), 1, "{r:?}");
        // A remark before a wish is not named as unread.
        let (_, places, _, r) = after(
            &["dog", "bear", "spider"],
            &[],
            "the dogs are slow, make the spiders faster and the bears too",
        );
        assert_eq!(places.len(), 2, "{r:?}");
        assert!(r.rest.iter().all(|w| w != "dogs" && w != "slow"), "{r:?}");
        // An unread "their colour too" names the colour.
        let (_, _, _, r) = after(
            &["dog"],
            &[],
            "make the buildings glow and the streets too and their colour too",
        );
        assert!(r.rest.iter().any(|w| w == "colour"), "{r:?}");
    }

    /// What the fourth review of the city found: a part that leaves out its verb ("and the stairs too"),
    /// points back ("and make them bigger") or is a bare count ("and five pets") is done as said with what the
    /// part before gives it, the unread words name no verb of a part carried out, and every palette is read
    /// with "city" or "world".
    #[test]
    fn fourth_city_review_lines() {
        let t = Tuning::default();
        let seq = |lines: &[&str]| {
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let mut acts = Vec::new();
            for line in lines {
                let r = read(line, &d.tuning);
                assert!(r.whole, "{line}: {r:?}");
                acts.extend(outcome(&r.commands, &mut d));
            }
            tree_doc(&mut d, &acts)
        };
        for (line, same) in [
            (
                "paint the walls red and the stairs too",
                &["paint the walls red", "paint the stairs red"][..],
            ),
            (
                "paint the walls red, the stairs too",
                &["paint the walls red", "paint the stairs red"],
            ),
            (
                "paint the walls red, the stairs too please",
                &["paint the walls red", "paint the stairs red"],
            ),
            (
                "make the streets black and the paving too",
                &["make the streets black", "make the paving black"],
            ),
            (
                "make the buildings red and the dogs too",
                &["make the buildings red", "make the dogs red"],
            ),
            (
                "make the streets glow and the dogs too",
                &["make the streets glow", "make the dogs glow"],
            ),
            (
                "make the dogs purple and make them bigger",
                &["make the dogs purple", "make the dogs bigger"],
            ),
            (
                "huge windows and five pets",
                &["huge windows", "give me five pets"],
            ),
            (
                "huge windows, five pets",
                &["huge windows", "give me five pets"],
            ),
            (
                "no windows and three pets",
                &["no windows", "give me three pets"],
            ),
            ("heal me and desert city", &["heal me", "desert city"]),
        ] {
            let r = read(line, &t);
            assert!(r.whole && r.rest.is_empty(), "{line}: {r:?}");
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let acts = outcome(&r.commands, &mut d);
            assert_eq!(tree_doc(&mut d, &acts), seq(same), "{line}: {r:?}");
        }
        // The stairs are red, the dogs bigger.
        let doc = seq(&["paint the walls red and the stairs too"]).0;
        assert_eq!(doc.pointer("/city/colors/stairs"), Some(&json!("red")));
        assert_eq!(doc.pointer("/city/colors/walls"), Some(&json!("red")));
        // A part not read names its own words, not the verb of the part done.
        let r = read("heal me and paint the moon checkered", &t);
        assert!(!r.rest.contains(&"heal".to_string()), "{r:?}");
        // Every palette with "city" or "world".
        for p in crate::look::PALETTES.iter() {
            for place in ["city", "world"] {
                let line = format!("{} {place}", p.name.replace('_', " "));
                let r = read(&line, &t);
                let palette = r.commands.iter().any(|c| {
                    matches!(c, Command::Patch(doc)
                        if doc.pointer("/city/palette") == Some(&json!(p.name)))
                });
                assert!(r.whole && palette, "{line}: {r:?}");
            }
        }
    }

    /// A remark says how things are, for every attribute: a complaint ("too red") or a comparison ("more
    /// legs than") alone changes nothing, and the wish after it is done alone, its "them" / "it" the thing
    /// the remark names.
    #[test]
    fn remarks_are_never_carried_out() {
        let mut d = Design {
            tuning: zoo(&["dog", "spider"]),
            ..Design::default()
        };
        game::apply(
            &json!({"creatures": [{"name": "dog", "glow": 0.8}], "city": {"glow": {"streets": 2}}}),
            &mut d.parts(),
        );
        let t = d.tuning.clone();
        let does = |line: &str| {
            let r = read(line, &t);
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let acts = outcome(&r.commands, &mut d);
            (tree_doc(&mut d, &acts), r)
        };
        let nothing = does("").0;
        // The remark, the wish after it, the same wish said plainly.
        let table = [
            (
                "the buildings are too red",
                "make them blue",
                "make the buildings blue",
            ),
            ("the sky is too purple", "make it blue", "make the sky blue"),
            (
                "the dogs are too purple",
                "make them green",
                "make the dogs green",
            ),
            (
                "the dogs glow too much",
                "make them glow less",
                "make the dogs glow less",
            ),
            (
                "the streets glow too much",
                "make them glow less",
                "make the streets glow less",
            ),
            (
                "the dogs are too big",
                "make them small",
                "make the dogs small",
            ),
            (
                "the dogs are too fast",
                "make them slower",
                "make the dogs slower",
            ),
            (
                "the packs are too big",
                "make them smaller",
                "make the packs smaller",
            ),
            (
                "the cars are too fast",
                "make them slower",
                "make the cars slower",
            ),
            (
                "the strangers are too big",
                "make them smaller",
                "make the strangers smaller",
            ),
            (
                "the cars are too red",
                "make them blue",
                "make the cars blue",
            ),
            (
                "the buildings are too tall",
                "make them lower",
                "make the buildings lower",
            ),
            (
                "the dogs have too many legs",
                "give them two legs",
                "give the dogs two legs",
            ),
            (
                "the windows are too big",
                "make them small",
                "make the windows small",
            ),
            (
                "the trees are too big",
                "make them tiny",
                "make the trees tiny",
            ),
            (
                "the nights are too dark",
                "make them brighter",
                "make the nights brighter",
            ),
            ("the fog is too red", "make it white", "make the fog white"),
            (
                "the dogs are bigger than the spiders",
                "make them smaller",
                "make the dogs smaller",
            ),
            (
                "the buildings are taller than the trees",
                "make them red",
                "make the buildings red",
            ),
            (
                "the dogs glow more than the spiders",
                "make them glow less",
                "make the dogs glow less",
            ),
            (
                "the spiders glow less than the dogs",
                "make them glow",
                "make the spiders glow",
            ),
            (
                "the spiders have more legs than the dogs",
                "give them two legs",
                "give the spiders two legs",
            ),
            (
                "the dogs run faster than me",
                "make them slower",
                "make the dogs slower",
            ),
            (
                "the nights are darker than the days",
                "make them brighter",
                "make the nights brighter",
            ),
            (
                "the sky is bluer than the sea",
                "make it green",
                "make the sky green",
            ),
            (
                "the pistol is too weak",
                "make it stronger",
                "make the pistol stronger",
            ),
            (
                "the pistol is too loud",
                "make it quieter",
                "make the pistol quieter",
            ),
            (
                "the explosions are too big",
                "make them smaller",
                "make the explosions smaller",
            ),
            (
                "the explosions are bigger than the buildings",
                "make them smaller",
                "make the explosions smaller",
            ),
            (
                "the explosion is huge",
                "make the explosions smaller",
                "make the explosions smaller",
            ),
            (
                "that is a big explosion",
                "make the explosions smaller",
                "make the explosions smaller",
            ),
            (
                "the buildings are too weak",
                "make them stronger",
                "make the buildings stronger",
            ),
            (
                "the debris stays too long",
                "make the debris fade faster",
                "make the debris fade faster",
            ),
            ("it rains too much", "make it snow", "make it snow"),
            ("its snowing", "make it rain", "make it rain"),
            ("the weather is nice", "make it rain", "make it rain"),
        ];
        let mut bad = Vec::new();
        for (remark, wish, plain) in table {
            let (alone, r) = does(remark);
            if alone != nothing || !r.commands.is_empty() {
                bad.push(format!("{remark}: does {:?}", r.commands));
            }
            let (want, p) = does(plain);
            if !p.whole || want == nothing {
                bad.push(format!("{plain}: not read whole {:?}", p.rest));
            }
            // The remark before the wish and after it, also with "they" / "it".
            let after = format!("{plain}, {remark}");
            let thing = remark_subject(remark).unwrap_or_default();
            let back = remark.replacen(
                &thing,
                if remark.contains(" is ") {
                    "it"
                } else {
                    "they"
                },
                1,
            );
            let pointed = format!("{plain}, {back}");
            // A remark about no thing ("its snowing") has nothing to point back at.
            let lines = [format!("{remark}, {wish}"), after, pointed];
            let lines = &lines[..if thing.is_empty() { 2 } else { 3 }];
            for line in lines {
                let (got, r) = does(line);
                if got != want || !r.whole {
                    let mut places = Vec::new();
                    differ(&got.0, &want.0, "", &mut places);
                    bad.push(format!("{line}: {:?} differs at {places:?}", r));
                }
            }
        }
        // What the fourth review found: a remark after the wish is no value of it.
        for (line, plain) in [
            (
                "paint the grass red, the grass is too green",
                "paint the grass red",
            ),
            (
                "make the buildings blue, they are too red",
                "make the buildings blue",
            ),
            (
                "make the buildings red, the sky is too blue",
                "make the buildings red",
            ),
            (
                "make the dogs small and the spiders green, the dogs are too big",
                "make the dogs small and the spiders green",
            ),
            (
                "make the sky green, the buildings are too red, make them blue",
                "make the sky green and the buildings blue",
            ),
            // A remark that names no thing leaves the wish as it is.
            ("i love the snow, make it snow", "make it snow"),
            ("i'm bored, make me fly", "make me fly"),
        ] {
            let (got, r) = does(line);
            let (want, p) = does(plain);
            if got != want || !r.whole || !p.whole {
                bad.push(format!("{line}: {r:?}, {plain}: {p:?}"));
            }
        }
        // A wish the rules read to nothing is no remark: it is not read whole, so the agent gets it.
        for line in [
            "i'm tired of the rain, make it stop",
            "it's raining, make it stop",
            "collect two artifacts",
            "teleport me 30 meters forward",
            "pistol damage times two",
        ] {
            let r = read(line, &t);
            if r.whole || !r.commands.is_empty() || !wish_like(line) {
                bad.push(format!("{line}: {r:?}, wish-like {}", wish_like(line)));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// A body word said of another thing of the game changes no creature: "make the fog thinner" is not
    /// read (the fog has no such setting), alone or after a remark; a setting's factor is said as it is set.
    #[test]
    fn other_things_have_no_bodies() {
        let t = Tuning::default();
        for line in [
            "make the fog thinner",
            "the fog is too thick, make it thinner",
            "make the sky fatter",
            "make the clouds thinner",
        ] {
            let r = read(line, &t);
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            carry(&r.commands, &mut d);
            let doc = game::document(&d.parts(), false);
            assert!(doc.pointer("/creatures").is_none(), "{line}: {r:?} {doc}");
            assert!(!r.whole, "{line}: {r:?}");
        }
        // The flashlight switched is the lamp, as F switches it, not how far it shines; a number stays the
        // range.
        for (line, on) in [
            ("turn off the flashlight", false),
            ("turn on the flashlight", true),
            ("it's dark, turn on the flashlight", true),
            ("switch the flashlight on", true),
        ] {
            let r = read(line, &t);
            assert_eq!(
                r.commands,
                vec![Command::Act(Action::Flashlight(on))],
                "{line}: {r:?}"
            );
            assert!(r.whole, "{line}: {r:?}");
        }
        let off = Command::Act(Action::Flashlight(false));
        assert_eq!(confirm(&off, 0.0), "Done. The flashlight is off.");
        assert_eq!(confirm(&off, 1.0), "The flashlight is off already.");
        assert_eq!(
            read("set the flashlight range to 2", &t).commands,
            vec![Command::Tune(Knob::Flashlight, Change::Set(2.0))]
        );
        assert_eq!(
            agent_actions(&json!({"flashlight": true})),
            vec![Action::Flashlight(true)]
        );
    }

    /// What the third review of the city's look found: a clock or fog part next to a creature wish is done,
    /// an "off" of another part is no glow's, a colour complained of is no wish, a comparison of glows is
    /// no wish, and a lower glow is said as one.
    #[test]
    fn third_city_review_lines() {
        let t = Tuning::default();
        for (line, hour) in [
            ("make it night and the dogs faster", "night"),
            ("make it night and spawn five spiders", "night"),
            ("make it day and the dogs slower", "day"),
            ("set the time to night and make the dogs faster", "night"),
            ("make it dusk and the dogs bigger", "dusk"),
        ] {
            let r = read(line, &t);
            assert!(r.whole, "{line}: {r:?}");
            assert!(
                r.commands
                    .iter()
                    .any(|c| matches!(c, Command::Time(h, _) if *h == hour)),
                "{line}: {r:?}"
            );
            assert!(r.commands.len() >= 2, "{line}: {r:?}");
        }
        // The fog part next to a creature glow, and the flashlight's "off" is not the glow's.
        let after = |lines: &[&str], t: &Tuning| {
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            for line in lines {
                let r = read(line, &d.tuning);
                assert!(r.whole, "{line}: {r:?}");
                carry(&r.commands, &mut d);
            }
            game::document(&d.parts(), false)
        };
        let doc = after(&["make the dogs glow and turn the fog off"], &t);
        assert_eq!(doc.pointer("/creatures/kinds/0/glow"), Some(&json!(0.8)));
        assert!(doc.pointer("/settings/fog_distance").is_some(), "{doc}");
        assert!(
            read("make the dogs glow and turn the flashlight off", &t)
                .commands
                .contains(&Command::Act(Action::Flashlight(false)))
        );
        let doc = after(&["make the dogs glow and turn the flashlight off"], &t);
        assert_eq!(doc.pointer("/creatures/kinds/0/glow"), Some(&json!(0.8)));
        // The flashlight off is the lamp, not how far it shines.
        assert_eq!(doc.pointer("/settings/flashlight_range"), None);
        let doc = after(
            &[
                "make the dogs glow",
                "make the dogs glow brighter and turn the flashlight off",
            ],
            &t,
        );
        assert_eq!(doc.pointer("/creatures/kinds/0/glow"), Some(&json!(1)));
        // The flashlight off is the lamp, not how far it shines.
        assert_eq!(doc.pointer("/settings/flashlight_range"), None);
        // A colour complained of is no value; the wish after it is done.
        let doc = after(&["the buildings are too red, make them blue"], &t);
        assert_eq!(doc.pointer("/city/colors/walls"), Some(&json!("blue")));
        let doc = after(&["the sky is too purple, make it blue"], &t);
        assert_eq!(doc.pointer("/city/sky/day"), Some(&json!("blue")));
        // A comparison of glows changes nothing.
        let zoo = zoo(&["dog", "spider"]);
        for line in [
            "the dogs glow more than the spiders",
            "the spiders glow less than the dogs",
        ] {
            assert_eq!(read(line, &zoo), Reading::default(), "{line}");
        }
        // A lower glow is said as one.
        let mut d = Design::default();
        game::apply(
            &json!({"creatures": [{"name": "dog", "glow": 0.8}]}),
            &mut d.parts(),
        );
        let r = read("the dogs glow too much, make them glow less", &d.tuning);
        let [Command::Patch(doc)] = r.commands.as_slice() else {
            panic!("{r:?}");
        };
        let said = game::apply(doc, &mut d.parts()).confirm();
        assert!(said.contains("The dogs glow less now"), "{said}");
        let said = game::apply(
            &json!({"creatures": [{"name": "dog", "glow": 0.6}]}),
            &mut d.parts(),
        )
        .confirm();
        assert!(said.contains("The dogs glow more now"), "{said}");
    }

    /// Destruction by rule: every wording of the actions and the settings is read whole; questions,
    /// remarks, negations and unknown targets do nothing; a kind that is not there is said so; old
    /// wordings keep their meaning; several parts are read part by part.
    #[test]
    fn destruction_by_voice() {
        let t = zoo(&["dog", "spider"]);
        let whole = |line: &str| {
            let r = read(line, &t);
            assert!(r.whole && r.rest.is_empty(), "{line}: {r:?}");
            r.commands
        };
        let act = |line: &str, want: Action| {
            assert_eq!(whole(line), vec![Command::Act(want)], "{line}");
        };
        for line in [
            "blow this up",
            "blow that up",
            "explode that",
            "boom",
            "Boom!",
            "bomb that wall",
            "drop a bomb there",
            "make an explosion here",
            "blow up that wall",
            "please blow up the street",
        ] {
            act(line, Action::Blast(3.0));
        }
        for (line, r) in [
            ("a small explosion", 1.5),
            ("a big explosion", 6.0),
            ("a huge explosion over there", 12.0),
            ("a gigantic explosion", 30.0),
            ("nuclear explosion", 30.0),
            ("nuke that", 30.0),
            ("ten meter explosion", 10.0),
            ("make a 5 m explosion here", 5.0),
            ("a hundred metre explosion", 30.0),
        ] {
            act(line, Action::Blast(r));
        }
        for line in [
            "destroy that building",
            "demolish this building",
            "tear that tower down",
            "bring that building down",
            "knock that house down",
            "blow up that building",
            "collapse that tower",
        ] {
            act(line, Action::DestroyBuilding);
        }
        for (line, s) in [
            ("earthquake", 1),
            ("start an earthquake", 1),
            ("a strong earthquake", 2),
            ("a weak earthquake", 0),
            ("shake the city", 1),
            ("make a huge earthquake", 2),
        ] {
            act(line, Action::Earthquake(s));
        }
        for (line, count, strike) in [
            ("meteor", 1, false),
            ("meteor shower", 12, false),
            ("drop a meteor on that building", 1, false),
            ("rain meteors", 12, false),
            ("five meteors", 5, false),
            ("air strike on that", 6, true),
        ] {
            act(line, Action::Meteors { count, strike });
        }
        for line in [
            "destroy everything",
            "level the city",
            "flatten the city",
            "destroy all buildings",
            "nuke the city",
        ] {
            act(line, Action::LevelCity);
        }
        for line in [
            "rebuild the city",
            "repair everything",
            "fix the buildings",
            "undo the damage",
            "rebuild",
        ] {
            act(line, Action::RebuildCity);
        }
        let bomb = |kind: Option<&str>, radius: f32| Action::BombKind {
            kind: kind.map(str::to_string),
            radius,
        };
        act("kill them with a bomb", bomb(None, 3.0));
        act("blow up the creatures", bomb(None, 3.0));
        act("blow up the spiders", bomb(Some("spider"), 3.0));
        act("bomb the dogs", bomb(Some("dog"), 3.0));
        act("drop a big bomb on the spiders", bomb(Some("spider"), 6.0));
        // A kind that is not there is said so; nothing blows up.
        let r = read("blow up the wolves", &t);
        assert_eq!(
            r.commands,
            vec![Command::Say("There are no wolves.".into())],
            "{r:?}"
        );
        // Two kinds, each its bomb.
        assert_eq!(
            whole("bomb the spiders and the dogs"),
            vec![
                Command::Act(bomb(Some("spider"), 3.0)),
                Command::Act(bomb(Some("dog"), 3.0))
            ]
        );
        // The settings.
        let tune = |line: &str, k: Knob, c: Change| {
            assert_eq!(whole(line), vec![Command::Tune(k, c)], "{line}");
        };
        tune(
            "make buildings indestructible",
            Knob::Destructible,
            Change::Off,
        );
        tune(
            "make the buildings destructible again",
            Knob::Destructible,
            Change::On,
        );
        tune("bigger explosions", Knob::BlastSize, Change::Mul(1.5));
        tune("explosions twice as big", Knob::BlastSize, Change::Mul(2.0));
        tune(
            "make explosions three times bigger",
            Knob::BlastSize,
            Change::Mul(3.0),
        );
        tune(
            "smaller explosions",
            Knob::BlastSize,
            Change::Mul(1.0 / 1.5),
        );
        tune("stronger explosions", Knob::BlastDamage, Change::Mul(1.5));
        tune("more debris", Knob::DebrisAmount, Change::Mul(1.5));
        tune("less debris", Knob::DebrisAmount, Change::Mul(1.0 / 1.5));
        tune("no debris", Knob::DebrisAmount, Change::Off);
        tune("debris stays longer", Knob::DebrisLife, Change::Mul(1.5));
        for line in [
            "nothing collapses",
            "buildings never fall",
            "buildings do not collapse",
            "no collapse",
        ] {
            tune(line, Knob::Collapse, Change::Set(0.0));
        }
        for line in ["weak buildings", "everything collapses easily"] {
            tune(line, Knob::Collapse, Change::Set(2.0));
        }
        tune("normal collapse", Knob::Collapse, Change::Normal);
        for line in ["explosive bullets", "my bullets explode"] {
            tune(line, Knob::BulletBlast, Change::Set(1.0));
        }
        tune("normal bullets", Knob::BulletBlast, Change::Normal);
        tune("explosions do not hurt me", Knob::SelfDamage, Change::Off);
        tune("explosions don't hurt me", Knob::SelfDamage, Change::Off);
        tune("hurt me again", Knob::SelfDamage, Change::On);
        tune("cars explode", Knob::ChainReaction, Change::On);
        tune("cars do not explode", Knob::ChainReaction, Change::Off);
        tune(
            "big creatures smash buildings",
            Knob::SmashSize,
            Change::Normal,
        );
        tune(
            "creatures cannot break buildings",
            Knob::SmashSize,
            Change::Off,
        );
        tune(
            "creatures can't smash buildings",
            Knob::SmashSize,
            Change::Off,
        );
        tune(
            "creatures from size 3 break walls",
            Knob::SmashSize,
            Change::Set(3.0),
        );
        tune("moon gravity", Knob::Gravity, Change::Set(0.17));
        tune("low gravity", Knob::Gravity, Change::Mul(1.0 / 1.5));
        // Two settings in one line.
        assert_eq!(
            whole("make buildings indestructible and more debris"),
            vec![
                Command::Tune(Knob::Destructible, Change::Off),
                Command::Tune(Knob::DebrisAmount, Change::Mul(1.5))
            ]
        );
        // A blast and another wish.
        let both = whole("blow that up and make it night");
        assert_eq!(both.len(), 2, "{both:?}");
        assert_eq!(both[0], Command::Act(Action::Blast(3.0)));
        // Questions, remarks, negations and unknown targets do nothing.
        for line in [
            "can I destroy buildings?",
            "can I blow things up",
            "how do I blow things up?",
            "that building is ugly",
            "the explosions are too big",
            "the explosions are bigger than the buildings",
            "is there an earthquake?",
            "why do buildings collapse?",
            "the buildings are weak",
        ] {
            let r = read(line, &t);
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
        for line in [
            "don't blow that up",
            "do not destroy that building",
            "blow up the moon",
            "never start an earthquake",
            "please never blow that up",
        ] {
            let r = read(line, &t);
            assert!(r.commands.is_empty() && !r.whole, "{line}: {r:?}");
        }
        for line in ["blow up the moon", "never start an earthquake"] {
            assert!(!read(line, &t).rest.is_empty(), "{line}");
        }
        // Old wordings keep their meaning.
        assert_eq!(
            read("destroy the spiders", &t).commands,
            vec![Command::Act(Action::ClearCreatures(Some("spider".into())))]
        );
        assert_eq!(
            read("infinite bullets", &t).commands,
            vec![Command::Tune(Knob::Ammo, Change::On)]
        );
        // The confirmations.
        let say = |a: Action, v: f32| confirm(&Command::Act(a), v);
        assert_eq!(say(Action::Blast(3.0), 0.0), "Boom.");
        assert_eq!(
            say(Action::Blast(6.0), 0.0),
            "Done. A big explosion in front of you."
        );
        assert_eq!(
            say(Action::Blast(10.0), 0.0),
            "Done. A 10 m explosion in front of you."
        );
        assert_eq!(
            say(Action::DestroyBuilding, 1.0),
            "Done. That building is coming down."
        );
        assert_eq!(
            say(Action::DestroyBuilding, 0.0),
            "There is no building in view."
        );
        assert_eq!(say(Action::Earthquake(2), 0.0), "Done. The earth shakes.");
        assert_eq!(
            say(
                Action::Meteors {
                    count: 12,
                    strike: false
                },
                0.0
            ),
            "Done. Meteors are coming."
        );
        assert_eq!(
            say(Action::LevelCity, 23.0),
            "Done. 23 buildings are being destroyed."
        );
        assert_eq!(say(Action::RebuildCity, 0.0), "Done. The city is rebuilt.");
        assert_eq!(
            say(bomb(Some("spider"), 3.0), 1.0),
            "Done. A bomb falls on the spiders."
        );
        assert_eq!(
            say(bomb(Some("spider"), 3.0), 0.0),
            "There are no spiders in view."
        );
        // A setting said twice goes on from where it is; ranges hold.
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        for _ in 0..2 {
            carry(&whole("explosions twice as big"), &mut d);
        }
        assert_eq!(d.tuning.get(Knob::BlastSize), 4.0);
        for _ in 0..3 {
            carry(&whole("explosions twice as big"), &mut d);
        }
        assert_eq!(d.tuning.get(Knob::BlastSize), 5.0);
        // Only what damages the city stays after an undo.
        assert!(Action::Blast(3.0).damages() && Action::LevelCity.damages());
        assert!(!Action::RebuildCity.damages() && !Action::Rally.damages());
    }

    /// What the review of the destruction found: a line that says how a blast is sets none off; a switch
    /// said with an off word ("stop", "turn off", "dont") is read as off, and a setting not read whole is
    /// never handed to the old rules (infinite ammo, more buildings); "every building" is the city; a
    /// demolition verb at what is looked at blasts it; true confirmations; less of nothing stays nothing.
    #[test]
    fn destruction_review_lines() {
        let t = zoo(&["dog", "spider"]);
        let one = |line: &str| {
            let r = read(line, &t);
            assert!(r.whole && r.rest.is_empty(), "{line}: {r:?}");
            assert_eq!(r.commands.len(), 1, "{line}: {r:?}");
            r.commands[0].clone()
        };
        // Remarks about blasts and buildings: nothing happens.
        for line in [
            "that is a big explosion",
            "the explosion is huge",
            "this bomb is small",
            "that's a huge explosion",
            "the blast was massive",
            "that was a nice earthquake",
            "the meteors are pretty",
            "the buildings are stronger now",
            "this building is destroyed",
            "the city is levelled",
        ] {
            let r = read(line, &t);
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
        // A wish next to a remark is done alone.
        assert_eq!(
            read("blow that up, that is a big explosion", &t).commands,
            vec![Command::Act(Action::Blast(3.0))]
        );
        assert_eq!(one("let's blow that up"), Command::Act(Action::Blast(3.0)));
        // Switches said off.
        for line in [
            "stop exploding bullets",
            "turn off explosive bullets",
            "disable explosive bullets",
            "no more explosive bullets",
        ] {
            assert_eq!(
                one(line),
                Command::Tune(Knob::BulletBlast, Change::Normal),
                "{line}"
            );
        }
        for line in [
            "turn off destruction",
            "disable destruction",
            "no destruction",
        ] {
            assert_eq!(
                one(line),
                Command::Tune(Knob::Destructible, Change::Off),
                "{line}"
            );
        }
        assert_eq!(
            one("enable destruction"),
            Command::Tune(Knob::Destructible, Change::On)
        );
        for (line, c) in [
            ("no earthquakes", Change::Off),
            ("turn off random earthquakes", Change::Off),
            ("stop the earthquakes", Change::Off),
            ("random earthquakes", Change::On),
            ("earthquakes from time to time", Change::On),
            ("enable earthquakes", Change::On),
        ] {
            assert_eq!(one(line), Command::Tune(Knob::Quakes, c), "{line}");
        }
        assert_eq!(
            one("a weak earthquake"),
            Command::Act(Action::Earthquake(0))
        );
        for line in [
            "no chain reactions",
            "turn off chain reactions",
            "cars dont explode",
        ] {
            assert_eq!(
                one(line),
                Command::Tune(Knob::ChainReaction, Change::Off),
                "{line}"
            );
        }
        assert_eq!(
            one("explosions dont hurt me"),
            Command::Tune(Knob::SelfDamage, Change::Off)
        );
        for line in ["buildings dont fall down", "stop the collapse"] {
            assert_eq!(
                one(line),
                Command::Tune(Knob::Collapse, Change::Set(0.0)),
                "{line}"
            );
        }
        assert_eq!(
            one("set collapse to one"),
            Command::Tune(Knob::Collapse, Change::Set(1.0))
        );
        // Sturdy buildings collapse less; never more buildings.
        assert_eq!(
            one("make the buildings stronger"),
            Command::Tune(Knob::Collapse, Change::Mul(1.0 / 1.5))
        );
        for line in ["sturdy buildings", "make the buildings solid"] {
            assert_eq!(
                one(line),
                Command::Tune(Knob::Collapse, Change::Set(0.0)),
                "{line}"
            );
        }
        // A setting named but not read whole does nothing and names its words.
        for line in [
            "make the bullets explode in purple",
            "make the buildings stronger and weaker",
        ] {
            let r = read(line, &t);
            assert!(
                !r.commands
                    .iter()
                    .any(|c| matches!(c, Command::Tune(Knob::Ammo | Knob::BuildingDensity, _))),
                "{line}: {r:?}"
            );
            assert!(!r.whole, "{line}: {r:?}");
        }
        // Every building is the city; every building of one kind is not read.
        for line in [
            "destroy every building",
            "blow up every house",
            "destroy all buildings",
            "wipe out the city",
            "destroy each building",
        ] {
            assert_eq!(one(line), Command::Act(Action::LevelCity), "{line}");
        }
        for line in ["destroy every tower", "blow up all pyramids"] {
            let r = read(line, &t);
            assert!(
                !r.whole && !r.commands.contains(&Command::Act(Action::DestroyBuilding)),
                "{line}: {r:?}"
            );
        }
        // A demolition verb at what is looked at blasts it; a building named falls.
        for line in [
            "destroy that wall",
            "destroy this",
            "destroy it",
            "smash that",
        ] {
            assert_eq!(one(line), Command::Act(Action::Blast(3.0)), "{line}");
        }
        for line in [
            "make the tower fall",
            "make that building fall down",
            "destroy the building i'm looking at",
        ] {
            assert_eq!(one(line), Command::Act(Action::DestroyBuilding), "{line}");
        }
        // The creatures' old wordings keep their meaning.
        assert_eq!(
            one("destroy the spiders"),
            Command::Act(Action::ClearCreatures(Some("spider".into())))
        );
        // True confirmations of numbers that are no factors, and of what was held at its end.
        let tune = |k: Knob, v: f32| confirm(&Command::Tune(k, Change::Normal), v);
        assert_eq!(
            tune(Knob::Collapse, 2.0),
            "Done. Buildings collapse easily now: a weak hold breaks too."
        );
        assert_eq!(
            tune(Knob::Collapse, 0.0),
            "Done. Nothing collapses now: what loses its hold stays up."
        );
        assert_eq!(
            tune(Knob::SmashSize, 10.0),
            "Done. Creatures from size 10 smash buildings now (normal 5)."
        );
        assert_eq!(
            tune(Knob::BulletBlast, 1.0),
            "Done. The blast of pistol bullets is 1 m now (normal 0 m)."
        );
        assert_eq!(
            tune(Knob::BulletBlast, 0.0),
            "Done. Your bullets are normal again: they do not explode."
        );
        assert!(!tune(Knob::RivalTeam, 0.5).contains("times normal"));
        let meteors = |count: u32| {
            confirm(
                &Command::Act(Action::Meteors {
                    count,
                    strike: false,
                }),
                0.0,
            )
        };
        assert_eq!(
            meteors(30),
            "Done. 30 meteors are coming (the most at once)."
        );
        assert_eq!(
            one("a hundred meteors"),
            Command::Act(Action::Meteors {
                count: 30,
                strike: false
            })
        );
        assert!(confirm(&Command::Act(Action::Blast(30.0)), 0.0).contains("the biggest there is"));
        // Less of nothing stays nothing, for every factor; more of nothing starts small.
        assert_eq!(
            changed(Knob::DebrisAmount, 0.0, Change::Mul(1.0 / 1.5)),
            0.0
        );
        assert_eq!(changed(Knob::Fog, 0.0, Change::Mul(0.5)), 0.0);
        assert!(changed(Knob::DebrisAmount, 0.0, Change::Mul(1.5)) > 0.0);
        let mut d = Design {
            tuning: t.clone(),
            ..Design::default()
        };
        carry(&read("no debris", &t).commands, &mut d);
        carry(
            &read("less debris and smaller explosions", &t).commands,
            &mut d,
        );
        assert_eq!(d.tuning.get(Knob::DebrisAmount), 0.0);
    }

    /// The agent's destruction actions, realistic and sloppy, and the side of an action form of a kill
    /// (a leftover of the sides' review: it killed every creature, friends too).
    #[test]
    fn agent_destruction_answers() {
        use Action::*;
        let acts = |text: &str| -> Vec<Command> { agent_reply(text).0 };
        for (text, want) in [
            (
                r#"{"do": [{"blast": {"size": 6}}], "say": "Boom"}"#,
                Blast(6.0),
            ),
            (
                r#"{"do": [{"blast": {"at": "look", "radius": 6}}]}"#,
                Blast(6.0),
            ),
            (r#"{"do": ["blast"]}"#, Blast(3.0)),
            (
                r#"{"do": {"action": "blast", "size": "huge"}}"#,
                Blast(12.0),
            ),
            (r#"{"do": [{"blast": "nuclear"}]}"#, Blast(30.0)),
            (r#"{"do": [{"explosion": 500}]}"#, Blast(30.0)),
            (r#"{"do": [{"blast": {"size": "nan"}}]}"#, Blast(3.0)),
            (r#"{"do": [{"blast": {"size": "8"}}]}"#, Blast(8.0)),
            (r#"{"do": ["destroy_building"]}"#, DestroyBuilding),
            (
                r#"{"do": [{"action": "destroy building"}]}"#,
                DestroyBuilding,
            ),
            (r#"{"do": [{"earthquake": "strong"}]}"#, Earthquake(2)),
            (r#"{"do": [{"earthquake": "a weak one"}]}"#, Earthquake(0)),
            (r#"{"earthquake": true, "say": "Shake!"}"#, Earthquake(1)),
            (r#"{"do": [{"earthquake": 5}]}"#, Earthquake(2)),
            (
                r#"{"do": [{"meteors": 12}]}"#,
                Meteors {
                    count: 12,
                    strike: false,
                },
            ),
            (
                r#"{"do": "meteor"}"#,
                Meteors {
                    count: 1,
                    strike: false,
                },
            ),
            (
                r#"{"do": [{"meteors": {"count": "40"}}]}"#,
                Meteors {
                    count: 30,
                    strike: false,
                },
            ),
            (
                r#"{"do": [{"action": "air strike"}]}"#,
                Meteors {
                    count: 6,
                    strike: true,
                },
            ),
            (r#"{"do": ["level_city"]}"#, LevelCity),
            (r#"{"level_city": true}"#, LevelCity),
            (r#"{"do": ["rebuild_city"]}"#, RebuildCity),
            (
                r#"{"do": [{"blast": {"kind": "spider"}}]}"#,
                BombKind {
                    kind: Some("spider".into()),
                    radius: 3.0,
                },
            ),
            (
                r#"{"do": [{"blast": {"kind": "Spiders", "size": "big"}}]}"#,
                BombKind {
                    kind: Some("spiders".into()),
                    radius: 6.0,
                },
            ),
            (
                r#"{"do": [{"blast": {"kind": "all"}}]}"#,
                BombKind {
                    kind: None,
                    radius: 3.0,
                },
            ),
            (
                r#"{"do": [{"action": "clear_creatures", "side": "enemy"}]}"#,
                ClearSide(Side::Enemy),
            ),
            (
                r#"{"do": {"action": "clear_creatures", "side": "hostile"}}"#,
                ClearSide(Side::Enemy),
            ),
        ] {
            assert_eq!(acts(text), vec![Command::Act(want)], "{text}");
        }
        // Off, or unknown: nothing.
        for text in [
            r#"{"do": [{"earthquake": false}]}"#,
            r#"{"do": ["volcano"]}"#,
            r#"{"level_city": false}"#,
        ] {
            assert!(acts(text).is_empty(), "{text}: {:?}", acts(text));
        }
        // Settings with an action: the settings first.
        assert_eq!(
            acts(
                r#"{"set": {"collapse": 0, "debris_amount": 2}, "do": ["destroy_building"], "say": "ok"}"#
            ),
            vec![
                Command::Tune(Knob::Collapse, Change::Set(0.0)),
                Command::Tune(Knob::DebrisAmount, Change::Set(2.0)),
                Command::Act(DestroyBuilding)
            ]
        );
        // The old action form keeps killing a kind, or all.
        assert_eq!(
            acts(r#"{"do": [{"action": "clear_creatures", "kind": "spider"}]}"#),
            vec![Command::Act(ClearCreatures(Some("spider".into())))]
        );
    }

    /// The prompt of a wish about destruction names the actions and the destruction settings and stays
    /// under 9800 characters, also with creatures in the wish; other wishes do not carry them.
    #[test]
    fn agent_prompt_about_destruction() {
        let mut d = Design::default();
        for line in [
            "blow up that tower with a huge bomb and make the debris stay longer",
            "blow up the spiders and make buildings collapse easily",
            "start a strong earthquake, then rain meteors and level the city",
        ] {
            let prompt = agent_prompt(&d.parts(), &no_games(), line);
            for part in [
                "{\"blast\": {\"size\": 6}}",
                "\"destroy_building\"",
                "{\"earthquake\": \"weak|normal|strong\"}",
                "{\"meteors\": 12}",
                "\"level_city\"",
                "\"rebuild_city\"",
                "{\"blast\": {\"kind\": \"spider\"}}",
                "collapse",
                "debris_amount",
                "blast_size",
            ] {
                assert!(
                    prompt.contains(part),
                    "{part} is not in the prompt of {line}"
                );
            }
            println!("agent prompt for \"{line}\": {} characters", prompt.len());
            assert!(prompt.len() < 9800, "{line}: {} characters", prompt.len());
        }
        let prompt = agent_prompt(&d.parts(), &no_games(), "make the dogs purple");
        assert!(!prompt.contains("level_city"));
        assert!(AGENT_SYSTEM.contains("blasts"));
    }

    /// What the evaluation with a small model found: names of "set" put into "do", the weapon in hand inside
    /// the arsenal, wishes in other words or with slips go to the agent, destruction words that bring the
    /// destruction actions into the prompt.
    #[test]
    fn agent_answers_of_the_evaluation() {
        let (c, _) = agent_reply(r#"{"weather": {"kind": "storm"}, "do": [{"hour": 22}, "heal"]}"#);
        assert!(
            c.iter()
                .any(|c| matches!(c, Command::Time(_, h) if (*h - 22.0).abs() < 0.01))
        );
        assert!(c.iter().any(|c| matches!(c, Command::Heal)));
        let (c, _) = agent_reply(r#"{"weapons": {"equipped": "shotgun"}}"#);
        let Some(Command::Patch(patch)) = c.first() else {
            panic!("{c:?}");
        };
        assert_eq!(patch, &serde_json::json!({"equipped": "shotgun"}));
        let (c, _) = agent_reply(r#"{"sides": {"creatures": "friend"}}"#);
        let Some(Command::Patch(patch)) = c.first() else {
            panic!("{c:?}");
        };
        assert_eq!(
            patch,
            &serde_json::json!({"sides": {"creatures": "friend"}})
        );
        for line in [
            "maek the dogz purpel and fastr pls",
            "I need a couple of bodyguards who follow me everywhere",
            "keep this world as my lava town",
        ] {
            assert!(wish_like(line), "{line}");
        }
        for line in [
            "I need to find the artifacts",
            "what is my goal?",
            "make",
            "the dogs are fast",
        ] {
            assert!(!wish_like(line) || line == "make", "{line}");
        }
        for line in ["wreck everything around me", "let fire rain from the sky"] {
            assert!(crate::tuning::about_destruction(line), "{line}");
        }
    }

    /// What the final review found read wrongly: two colours of a creature each get their part ("make the
    /// dogs blue with green eyes"); plain imperatives and a setting by its own name are wishes, never
    /// questions ("god mode", "widen the field of view", "faster day"), while remarks and questions stay
    /// none; a new kind tells what it is made of ("godzilla sized spiders").
    #[test]
    fn final_review_lines() {
        let t = Tuning::default();
        let doc_of = |line: &str| {
            let r = read(line, &t);
            let mut d = Design {
                tuning: t.clone(),
                ..Design::default()
            };
            let mut said = Vec::new();
            for c in &r.commands {
                if let Command::Patch(doc) = c {
                    said.push(game::apply(doc, &mut d.parts()).confirm());
                } else {
                    said.extend(outcome(std::slice::from_ref(c), &mut d));
                }
            }
            (game::document(&d.parts(), false), r, said.join(" "))
        };
        for (line, body, eyes) in [
            ("make the dogs blue with green eyes", "blue", "green"),
            ("make the dogs red with blue eyes", "red", "blue"),
            ("blue dogs with green eyes", "blue", "green"),
            ("make the dogs red with red eyes", "red", "red"),
        ] {
            let (doc, r, said) = doc_of(line);
            let kind = doc
                .pointer("/creatures/kinds/0")
                .cloned()
                .unwrap_or_default();
            assert_eq!(kind["color"], json!(body), "{line}: {r:?} {said}");
            assert_eq!(kind["eye_color"], json!(eyes), "{line}: {r:?} {said}");
            assert!(r.whole, "{line}: {r:?}");
        }
        // One colour of the eyes: the old command, as before.
        let (doc, _, said) = doc_of("make the dogs eyes green");
        assert_eq!(
            doc.pointer("/creatures/kinds/0/eye_color"),
            Some(&json!("green")),
            "{said}"
        );

        // A setting by its own name is read; imperatives the rules do not know are the agent's.
        let (doc, r, _) = doc_of("god mode");
        assert_eq!(
            doc.pointer("/settings/god_mode"),
            Some(&json!(true)),
            "{r:?}"
        );
        for line in [
            "god mode",
            "widen the field of view",
            "raise the buildings",
            "show me the time",
            "faster day",
            "please lower the gravity",
        ] {
            assert!(wish_like(line), "{line}");
        }
        // "faster day" is no jump to the day: unread, the agent's.
        let r = read("faster day", &t);
        assert!(r.commands.is_empty() && !r.whole, "{r:?}");
        assert_eq!(
            read("make it day", &t).commands,
            vec![Command::Time("day", 10.0)]
        );
        for line in ["what is god mode?", "is god mode on?", "I like god mode"] {
            assert!(!wish_like(line), "{line}");
        }

        // A new kind tells its size, also when it is spawned.
        for line in ["godzilla sized spiders", "add giant spiders"] {
            let (_, r, said) = doc_of(line);
            assert!(
                said.contains("times their normal size"),
                "{line}: {r:?} {said}"
            );
        }
    }

    /// Creatures nobody designed: a made-up kind added ("add a random creature", "surprise me"), several
    /// ("two random monsters"), one spawned in front of the player ("spawn five random creatures"); a
    /// question about them does nothing.
    #[test]
    fn random_creatures_said() {
        let t = Tuning::default();
        let added = |line: &str| -> Vec<Value> {
            let r = read(line, &t);
            assert!(r.whole, "{line}: {:?}", r.rest);
            match &r.commands[0] {
                Command::Patch(doc) => doc["creatures"].as_array().unwrap().clone(),
                other => panic!("{line}: {other:?}"),
            }
        };
        for line in [
            "add a random creature",
            "surprise me",
            "a new random monster",
        ] {
            let new = added(line);
            assert_eq!(new.len(), 1, "{line}");
            assert!(t.find_kind(new[0]["name"].as_str().unwrap()).is_none());
        }
        assert_eq!(added("add two random monsters").len(), 2);
        let r = read("spawn five random creatures", &t);
        assert_eq!(r.commands.len(), 2);
        let name = match &r.commands[0] {
            Command::Patch(doc) => doc["creatures"][0]["name"].as_str().unwrap().to_string(),
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            &r.commands[1],
            Command::Act(Action::Spawn { kind, count: 5, side: None }) if *kind == name
        ));
        let r = read("how do I get random creatures?", &t);
        assert!(r.commands.is_empty(), "{:?}", r.commands);
    }
}
