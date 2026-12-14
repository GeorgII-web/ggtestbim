//! The rest of the world, the player and the rules of a game by rule (`world_wish`, read in `read_line` after
//! the destruction's rules and before the city's): what a part of a line asks of the cars, the clouds and the
//! weather, the strangers' and the other players' size and look, the flashlight, the light sticks and the
//! artifacts, the sound and the watch's voice, the parts of the screen and the field of view, the dogs'
//! director; the player's body (size, max health, jumps, fall damage), flying and ghost mode; teleports;
//! other players, strangers, cars, artifacts and light sticks on call and cleared; the rules of a game (goal,
//! time limit, lives, the start, a new round). Each ends in one `Command::Patch` (of `settings`, `world`,
//! `weather`, `rules`), the same the AI agent writes, or an `Action` (`Teleport`, `Call`, `Clear`,
//! `RestartRound`).
//! A part is read here only when it is about one of these things: it names it ("the cars", "the radar",
//! "the rain", "me"), or it is nothing but a wording only it has ("louder", "let me fly", "double jump",
//! "three lives"). A part about creatures, the city, the trees or a weapon, a remark ("the cars are too
//! fast") and a part with meteors, quakes or blasts ("rain meteors", "a meteor storm") are the other rules'.
//! The words of a part are taken by what reads them (`Words`); what is left over is named (`rest`), and
//! with a negation or an unread first verb left over nothing of the part is done.

use bevy::math::Vec3;
use serde_json::{Map, Value, json};

use super::{
    ARTICLES, Action, BOOM, CITY_WORDS, COLLAPSE, COLORS, Command, EXPLOSIONS, FILL, GLUE,
    HAVOC_THINGS, METEOR, NEGATIONS, OPENERS, PET, QUAKE, RIVAL, Reading, SHADES, STRANGER, TIMES,
    TREES, carry_on, color_text, content, creature_word, cuts, look_color, mentions, one_number,
    read_rules, says_how, segments, states, take_side, words,
};
use crate::calls::Thing;
use crate::game::{Parts, num};
use crate::level::TreeLook;
use crate::teleport::Place;
use crate::tuning::{Knob, Tuning};

/// Little words a part about these things may have besides `FILL` and `GLUE`.
const LITTLE: [&str; 22] = [
    "by",
    "from",
    "when",
    "while",
    "if",
    "around",
    "about",
    "near",
    "nearest",
    "closest",
    "same",
    "way",
    "lot",
    "little",
    "there",
    "it",
    "mode",
    "please",
    "everywhere",
    "outside",
    "today",
    "anymore",
];
/// Words that say none of a thing, or a thing off.
const NONE: [&str; 8] = [
    "no", "none", "zero", "off", "without", "disable", "disabled", "nothing",
];
/// Words that say a thing is on, or back.
const ONS: [&str; 6] = ["on", "enable", "enabled", "back", "again", "resume"];
/// Words for the design again.
const NORMAL: [&str; 6] = [
    "normal", "default", "usual", "reset", "original", "standard",
];
/// Words for more of a thing.
const MORE: [&str; 5] = ["more", "lots", "many", "plenty", "extra"];
/// Words for less of a thing.
const FEWER: [&str; 3] = ["fewer", "less", "few"];
/// Words for a bigger size, with the factor a bare one gives.
const BIG: [(&str, f32); 9] = [
    ("big", 1.5),
    ("large", 1.5),
    ("bigger", 0.0),
    ("larger", 0.0),
    ("giant", 2.0),
    ("gigantic", 2.5),
    ("huge", 2.5),
    ("enormous", 3.0),
    ("massive", 3.0),
];
/// Words for a smaller size, with the factor a bare one gives.
const SMALL: [(&str, f32); 6] = [
    ("small", 0.7),
    ("smaller", 0.0),
    ("little", 0.7),
    ("tiny", 0.5),
    ("mini", 0.5),
    ("miniature", 0.5),
];
/// Words for faster.
const FAST: [&str; 6] = ["fast", "faster", "quick", "quicker", "speedy", "speed"];
/// Words for slower.
const SLOW: [&str; 3] = ["slow", "slower", "sluggish"];
/// Words for brighter and dimmer.
const BRIGHT: [&str; 4] = ["brighter", "bright", "stronger", "brightness"];
const DIM: [&str; 4] = ["dimmer", "dim", "weaker", "darker"];
/// Words for showing and hiding a part of the screen.
const SHOW: [&str; 5] = ["show", "display", "visible", "unhide", "reveal"];
const HIDE: [&str; 6] = ["hide", "remove", "hidden", "invisible", "clean", "clear"];
/// Words of the cars.
const CARS: [&str; 10] = [
    "car", "cars", "traffic", "truck", "trucks", "vehicle", "vehicles", "driver", "drivers",
    "taxis",
];
/// Words of the player.
const ME: [&str; 5] = ["me", "i", "my", "myself", "mine"];
/// Words of the sound.
const SOUND: [&str; 6] = ["sound", "sounds", "volume", "audio", "noise", "music"];
/// Words of the watch's voice.
const VOICE: [&str; 9] = [
    "voice",
    "talk",
    "talking",
    "speak",
    "speaking",
    "speech",
    "talks",
    "speaks",
    "narration",
];
/// The parts of the screen by their words.
const SCREEN: [(&[&str], Knob); 5] = [
    (&["radar", "minimap", "map"], Knob::Radar),
    (&["compass"], Knob::Compass),
    (
        &["crosshair", "crosshairs", "reticle", "cross"],
        Knob::Crosshair,
    ),
    (&["fps", "clock", "corner", "framerate"], Knob::Corner),
    (&["healthbar", "bar"], Knob::HealthBar),
];
/// Words for every part of the screen at once.
const HUD: [&str; 5] = ["hud", "screen", "interface", "ui", "overlay"];
/// Verbs of a teleport that need no "me".
const PORT: [&str; 6] = ["teleport", "tp", "warp", "beam", "port", "transport"];
/// Verbs that put the player somewhere with "me".
const CARRY: [&str; 13] = [
    "take", "put", "move", "bring", "send", "lift", "drop", "carry", "get", "raise", "lower",
    "push", "place",
];
/// Verbs that call things.
const CALL: [&str; 14] = [
    "spawn", "summon", "bring", "call", "send", "drop", "put", "place", "create", "add", "give",
    "release", "conjure", "get",
];
/// Verbs that take things away.
const CLEAR: [&str; 13] = [
    "remove",
    "kill",
    "clear",
    "delete",
    "despawn",
    "destroy",
    "eliminate",
    "rid",
    "wipe",
    "banish",
    "dismiss",
    "exterminate",
    "erase",
];

/// The words of a part and which of them a reader took.
struct Words<'a> {
    w: Vec<String>,
    used: Vec<bool>,
    t: &'a Tuning,
}

impl<'a> Words<'a> {
    /// The words of a part, none taken.
    fn new(part: &str, t: &'a Tuning) -> Words<'a> {
        let w = words(part);
        let used = vec![false; w.len()];
        Words { w, used, t }
    }

    /// The first word not taken of a list.
    fn at(&self, list: &[&str]) -> Option<usize> {
        (0..self.w.len()).find(|i| !self.used[*i] && list.contains(&self.w[*i].as_str()))
    }

    /// Whether a word of a list stands in the part.
    fn has(&self, list: &[&str]) -> bool {
        self.w.iter().any(|x| list.contains(&x.as_str()))
    }

    /// Takes the first word not taken of a list.
    fn take(&mut self, list: &[&str]) -> Option<usize> {
        let i = self.at(list)?;
        self.used[i] = true;
        Some(i)
    }

    /// Takes every word of a list; whether there was one.
    fn take_all(&mut self, list: &[&str]) -> bool {
        let mut any = false;
        while self.take(list).is_some() {
            any = true;
        }
        any
    }

    /// Takes words that stand together ("time limit", "at once"); where they start.
    fn phrase(&mut self, phrase: &[&str]) -> Option<usize> {
        let n = phrase.len();
        let i = (0..=self.w.len().saturating_sub(n)).find(|i| {
            (0..n).all(|k| self.w.get(i + k).is_some_and(|x| x == phrase[k]) && !self.used[i + k])
        })?;
        self.used[i..i + n].fill(true);
        Some(i)
    }

    /// Whether words stand together, taken or not.
    fn says(&self, phrase: &[&str]) -> bool {
        let n = phrase.len();
        (0..=self.w.len().saturating_sub(n))
            .any(|i| (0..n).all(|k| self.w.get(i + k).is_some_and(|x| x == phrase[k])))
    }

    /// Takes the first number not taken.
    fn number(&mut self) -> Option<f32> {
        let i = (0..self.w.len()).find(|i| !self.used[*i] && one_number(&self.w[*i]).is_some())?;
        self.used[i] = true;
        one_number(&self.w[i])
    }

    /// Takes the colours in order, a shade with its colour ("dark red"), as the document writes them.
    fn colors(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..self.w.len() {
            if self.used[i] || !COLORS.iter().any(|c| c.0 == self.w[i]) {
                continue;
            }
            let shade = i > 0 && SHADES.contains(&self.w[i - 1].as_str()) && !self.used[i - 1];
            let text = if shade {
                format!("{} {}", self.w[i - 1], self.w[i])
            } else {
                self.w[i].clone()
            };
            if let Some((_, c)) = look_color(&text) {
                self.used[i] = true;
                if shade {
                    self.used[i - 1] = true;
                }
                out.push(color_text(Some(c)));
            }
        }
        out
    }

    /// A factor said with a size or an amount: twice / double, triple, half, "N times"; the words taken.
    fn factor(&mut self) -> Option<f32> {
        if self.take(&["twice", "double", "doubled"]).is_some() {
            return Some(2.0);
        }
        if self.take(&["triple", "thrice", "tripled"]).is_some() {
            return Some(3.0);
        }
        if self.take(&["half", "halve", "halved"]).is_some() {
            return Some(0.5);
        }
        let i = (1..self.w.len()).find(|i| {
            self.w[*i] == "times" && !self.used[*i] && one_number(&self.w[i - 1]).is_some()
        })?;
        self.used[i - 1] = true;
        self.used[i] = true;
        one_number(&self.w[i - 1])
    }

    /// The words left over that carry a wish: not taken, no little word.
    fn rest(&self) -> Vec<String> {
        (0..self.w.len())
            .filter(|i| !self.used[*i])
            .map(|i| self.w[i].clone())
            .filter(|x| {
                !(FILL.contains(&x.as_str())
                    || GLUE.contains(&x.as_str())
                    || LITTLE.contains(&x.as_str()))
            })
            .collect()
    }

    /// The reading of the part: the commands unless a negation or an unread first verb is left over; the
    /// words left over named.
    fn reading(&self, commands: Vec<Command>) -> Reading {
        let rest = self.rest();
        let negated = rest.iter().any(|x| NEGATIONS.contains(&x.as_str()));
        let first = (0..self.w.len()).find(|i| {
            let x = self.w[*i].as_str();
            !(OPENERS.contains(&x)
                || ARTICLES.contains(&x)
                || ["please", "now", "just"].contains(&x))
        });
        let unread_verb = first.is_some_and(|i| !self.used[i] && rest.contains(&self.w[i]));
        let commands = if negated || unread_verb {
            Vec::new()
        } else {
            commands
        };
        Reading {
            whole: rest.is_empty() && !commands.is_empty(),
            commands,
            rest,
        }
    }
}

/// A patch being built: values by section and id.
#[derive(Default)]
struct Patch(Map<String, Value>);

impl Patch {
    /// A value in a section.
    fn put(&mut self, section: &str, id: &str, v: Value) {
        let entry = self
            .0
            .entry(section.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(map) = entry {
            map.insert(id.to_string(), v);
        }
    }

    /// A knob's value.
    fn knob(&mut self, k: Knob, v: f32) {
        self.put("settings", k.id(), num(v));
    }

    /// The patch as commands (none when empty).
    fn commands(self) -> Vec<Command> {
        if self.0.is_empty() {
            Vec::new()
        } else {
            vec![Command::Patch(Value::Object(self.0))]
        }
    }
}

/// A size a part asks for of a knob that is a factor of a size: a size word ("giant": `giant`, "tiny":
/// `tiny`, "bigger": ×1.5), a factor ("twice as big", "three times bigger", "half the size"), "size N",
/// normal; None when the part says no size. Kept in the knob's range.
fn size_of(p: &mut Words, k: Knob, giant: f32, tiny: f32) -> Option<f32> {
    let now = p.t.get(k);
    let sized = p.has(&[
        "size", "sized", "big", "bigger", "large", "larger", "small", "smaller",
    ]) || BIG.iter().any(|b| p.has(&[b.0]))
        || SMALL.iter().any(|s| p.has(&[s.0]));
    if !sized {
        return None;
    }
    let v = if p.take(&NORMAL).is_some() {
        p.take_all(&["size", "sized"]);
        1.0
    } else if let Some(f) = p.factor() {
        p.take_all(&[
            "as", "big", "bigger", "large", "larger", "size", "sized", "the", "my", "its",
        ]);
        now * f
    } else if let Some(i) = p.at(&BIG.map(|b| b.0)) {
        p.used[i] = true;
        match p.w[i].as_str() {
            "bigger" | "larger" => now * 1.5,
            "big" | "large" => 1.5,
            "giant" => giant,
            "huge" | "gigantic" => giant * 1.25,
            _ => giant * 1.5,
        }
    } else if let Some(i) = p.at(&SMALL.map(|s| s.0)) {
        p.used[i] = true;
        match p.w[i].as_str() {
            "smaller" => now / 1.5,
            "small" | "little" => 0.7,
            _ => tiny,
        }
    } else if p.take(&["size", "sized"]).is_some() {
        p.number()?
    } else {
        return None;
    };
    Some(v)
}

/// An amount a part asks for of a knob: none, normal, a factor, a number, more / fewer (×1.5 / ÷1.5); None
/// when it says none of these.
fn amount_of(p: &mut Words, k: Knob) -> Option<f32> {
    let v = amount(p, k)?;
    Some(if k.unit() == crate::tuning::Unit::Count {
        v.round()
    } else {
        v
    })
}

/// `amount_of` before a count is rounded.
fn amount(p: &mut Words, k: Knob) -> Option<f32> {
    let now = p.t.get(k);
    if p.take(&NONE).is_some() {
        p.take(&["more"]);
        return Some(k.range().0);
    }
    if p.take(&NORMAL).is_some() {
        return Some(k.default_value());
    }
    if let Some(f) = p.factor() {
        p.take_all(&["as", "many", "much", "more"]);
        return Some(now * f);
    }
    if let Some(n) = p.number() {
        return Some(n);
    }
    if p.take(&MORE).is_some() {
        p.take(&["of"]);
        return Some(if now <= 0.0 {
            k.default_value().max(1.0)
        } else {
            now * 1.5
        });
    }
    if p.take(&FEWER).is_some() {
        return Some(now / 1.5);
    }
    None
}

/// The reading of a line with parts about the world, the player or the rules: each part (`parts`) by
/// `world_part` in the game the parts before leave, the other parts by the other rules. None when no part
/// is about these things.
pub(super) fn world_wish(line: &str, t: &Tuning) -> Option<Reading> {
    let (parts, said) = parts(line);
    let mut game = t.clone();
    let mut look = TreeLook::default();
    let mut readings: Vec<Option<Reading>> = Vec::new();
    for (part, said) in parts.iter().zip(&said) {
        // What the weather is like is a remark next to a wish ("its snowing, make it rain").
        if parts.len() > 1 && super::weather_remark(said) {
            readings.push(None);
            continue;
        }
        // A part as said first ("giant strangers" after "give me two pets"), with the verb `segments` lends
        // it only when that is not read whole.
        let alone = (said != part)
            .then(|| world_part(said, &game))
            .flatten()
            .filter(|r| r.whole);
        let got = alone.or_else(|| world_part(part, &game));
        if let Some(r) = &got {
            carry_on(
                &r.commands,
                &mut Parts {
                    tuning: &mut game,
                    look: &mut look,
                },
            );
        }
        readings.push(got);
    }
    if readings.iter().all(Option::is_none) {
        return None;
    }
    if let [Some(one)] = readings.as_slice() {
        return Some(one.clone());
    }
    let mut game = t.clone();
    let mut look = TreeLook::default();
    let mut all = Reading {
        whole: true,
        ..Reading::default()
    };
    for ((part, said), reading) in parts.iter().zip(&said).zip(readings) {
        if super::weather_remark(said) {
            continue;
        }
        let mut reading = reading.unwrap_or_else(|| read_rules(part, &game));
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

/// The parts of a line (`segments`), a list of colours kept with its thing: "red and yellow cars" is one
/// part, so is "paint the cars red and yellow"; each with the verb `segments` lent it and as said.
fn parts(line: &str) -> (Vec<String>, Vec<String>) {
    let segs = segments(line);
    let spans = cuts(line);
    if segs.len() != spans.len() {
        return (segs.clone(), segs);
    }
    let mut said: Vec<String> = Vec::new();
    let colour = |x: &String| COLORS.iter().any(|c| c.0 == x) || SHADES.contains(&x.as_str());
    let bare: Vec<Vec<String>> = spans.iter().map(|s| words(&line[s.0..s.1])).collect();
    let mut out: Vec<String> = Vec::new();
    let mut carry: Option<String> = None;
    for i in 0..spans.len() {
        let only = !bare[i].is_empty() && bare[i].iter().all(colour);
        let raw = line[spans[i].0..spans[i].1].trim().to_string();
        if only
            && i > 0
            && bare[i - 1].last().is_some_and(colour)
            && carry.is_none()
            && let Some(last) = out.last_mut()
        {
            last.push_str(&format!(" and {raw}"));
            if let Some(as_said) = said.last_mut() {
                as_said.push_str(&format!(" and {raw}"));
            }
            continue;
        }
        if only && i + 1 < spans.len() && bare[i + 1].first().is_some_and(colour) {
            carry = Some(match carry.take() {
                Some(c) => format!("{c} and {raw}"),
                None => raw,
            });
            continue;
        }
        let (text, as_said) = match carry.take() {
            Some(c) => (format!("{c} and {raw}"), format!("{c} and {raw}")),
            None => (segs[i].clone(), raw),
        };
        out.push(text);
        said.push(as_said);
    }
    (out, said)
}

/// A reader of a part: its commands when the part is about its things, with the words it read taken.
type Reader = fn(&mut Words) -> Option<Vec<Command>>;

/// The reading of one part of a line, when it is about the world, the player or the rules (module doc).
fn world_part(part: &str, t: &Tuning) -> Option<Reading> {
    let w = words(part);
    if w.is_empty() || says_how(&w) || states(part) {
        return None;
    }
    // The destruction's words ("rain meteors", "a meteor storm", "make the cars explode", "no chain
    // reactions", "buildings fall"); a fall that hurts is the player's.
    let havoc = |i: usize| {
        let x = w[i].as_str();
        METEOR.contains(&x)
            || QUAKE.contains(&x)
            || BOOM.contains(&x)
            || EXPLOSIONS.contains(&x)
            || HAVOC_THINGS.contains(&x)
            || ["destructible", "indestructible", "chain", "chains", "self"].contains(&x)
            || (COLLAPSE.contains(&x)
                && !w
                    .get(i + 1)
                    .is_some_and(|n| ["damage", "hurt", "hurts"].contains(&n.as_str())))
    };
    if (0..w.len()).any(havoc)
        || w.iter()
            .any(|x| TREES.contains(&x.as_str()) || PET.contains(&x.as_str()))
    {
        return None;
    }
    let readers: [Reader; 3] = [rules_part, director_part, me_part];
    for read in readers {
        let mut p = Words::new(part, t);
        if let Some(cmds) = read(&mut p) {
            return Some(p.reading(cmds));
        }
    }
    // Creatures named (a ghost in "ghost mode" is the player's) are the creatures' rules'.
    if !mentions(&w, t.kinds()).is_empty() {
        return None;
    }
    let readers: [Reader; 14] = [
        teleport_part,
        call_part,
        clear_part,
        cars_part,
        clouds_part,
        weather_part,
        strangers_part,
        players_part,
        flashlight_part,
        sticks_part,
        artifacts_part,
        voice_part,
        sound_part,
        screen_part,
    ];
    for read in readers {
        let mut p = Words::new(part, t);
        if let Some(cmds) = read(&mut p) {
            return Some(p.reading(cmds));
        }
    }
    None
}

/// Minutes in a number said with its unit ("three minutes", "90 seconds", "an hour"), the words taken.
fn minutes(p: &mut Words) -> Option<f32> {
    let unit = (0..p.w.len()).find(|i| {
        !p.used[*i]
            && [
                "minute", "minutes", "min", "mins", "second", "seconds", "sec", "secs", "hour",
                "hours",
            ]
            .contains(&p.w[*i].as_str())
    })?;
    let scale = match p.w[unit].as_str() {
        x if x.starts_with("sec") => 1.0 / 60.0,
        x if x.starts_with("hour") => 60.0,
        _ => 1.0,
    };
    p.used[unit] = true;
    let n = if unit > 0 && one_number(&p.w[unit - 1]).is_some() {
        p.used[unit - 1] = true;
        one_number(&p.w[unit - 1])
    } else if unit > 0 && ["a", "an"].contains(&p.w[unit - 1].as_str()) {
        Some(1.0)
    } else {
        p.number()
    }?;
    Some(n * scale)
}

/// The rules of a game: the goal ("the goal is to collect ten artifacts", "win by killing twenty spiders",
/// "survive for five minutes", "I win when I reach 200 meters", "no goal"), the time limit ("a time limit of
/// three minutes", "no time limit"), lives ("three lives", "one life", "permadeath", "endless lives"), the
/// start ("the game starts at midnight", "start with 50 health", "start with two artifacts"), a new round
/// ("restart the round", "start over").
fn rules_part(p: &mut Words) -> Option<Vec<Command>> {
    let mut rules = Map::new();
    let mut acts = Vec::new();
    // A new round.
    let restart = p.phrase(&["start", "over"]).is_some()
        || p.phrase(&["new", "round"]).is_some()
        || p.phrase(&["next", "round"]).is_some()
        || p.phrase(&["play", "again"]).is_some()
        || (p.has(&["restart", "restarts"]) && !p.has(&["after", "end"]) && {
            p.take(&["restart", "restarts"]);
            p.take_all(&["round", "game", "level", "match"]);
            true
        });
    if restart {
        p.take_all(&["the", "round", "a"]);
        acts.push(Command::Act(Action::RestartRound));
    }
    // The goal.
    let goal_word = p.take_all(&["goal", "goals", "objective", "mission", "aim"]);
    let win = p.take_all(&["win", "wins", "winning", "won"]);
    if goal_word && p.at(&NONE).is_some() && !p.has(&["limit"]) {
        p.take(&NONE);
        rules.insert("goal".into(), "none".into());
    }
    let survive = p
        .take(&["survive", "surviving", "survival", "last"])
        .is_some();
    if survive && let Some(m) = minutes(p) {
        rules.insert("goal".into(), "survive".into());
        rules.insert("count".into(), num(m.max(1.0).round()));
    }
    if (goal_word || win) && !rules.contains_key("goal") {
        if let Some(i) = p.at(&["artifact", "artifacts"]) {
            p.used[i] = true;
            p.take_all(&[
                "collect",
                "collecting",
                "find",
                "finding",
                "gather",
                "gathering",
                "get",
                "getting",
                "grab",
                "take",
            ]);
            let n = p.number().unwrap_or(1.0);
            rules.insert("goal".into(), "artifacts".into());
            rules.insert("count".into(), num(n));
        } else if p
            .take(&[
                "kill",
                "killing",
                "kills",
                "slay",
                "slaying",
                "hunt",
                "hunting",
                "defeat",
                "defeating",
            ])
            .is_some()
        {
            let n = p.number().unwrap_or(1.0);
            let named = mentions(&p.w, p.t.kinds());
            if let Some(i) = p.at(&RIVAL) {
                p.used[i] = true;
                p.take(&["other"]);
                rules.insert("goal".into(), "players".into());
            } else {
                rules.insert("goal".into(), "kills".into());
                match named.first() {
                    Some(&(i, len, _)) => {
                        let name = crate::creatures::singular(&p.w[i..i + len].join(" "));
                        p.used[i..i + len].fill(true);
                        rules.insert("kind".into(), name.into());
                    }
                    None => {
                        p.take(&[
                            "creature",
                            "creatures",
                            "monster",
                            "monsters",
                            "enemies",
                            "enemy",
                            "things",
                        ]);
                        rules.insert("kind".into(), "".into());
                    }
                }
            }
            rules.insert("count".into(), num(n));
        } else if p
            .take(&["reach", "reaching", "climb", "climbing", "height", "high"])
            .is_some()
        {
            let n = p.number()?;
            p.take_all(&[
                "meters", "metres", "meter", "metre", "m", "high", "up", "height", "of", "a",
            ]);
            rules.insert("goal".into(), "height".into());
            rules.insert("count".into(), num(n));
        }
    }
    // The time limit.
    if p.has(&["limit"]) {
        p.take(&["limit"]);
        p.take(&["time"]);
        if p.take(&NONE).is_some() {
            rules.insert("time_limit".into(), json!(0));
        } else {
            rules.insert("time_limit".into(), num(minutes(p)?));
        }
    }
    // Lives.
    if p.take(&["permadeath", "hardcore"]).is_some() {
        rules.insert("lives".into(), json!(1));
    } else if let Some(i) = p.at(&["lives", "life"]) {
        p.used[i] = true;
        let n = if i > 0 && one_number(&p.w[i - 1]).is_some() && !p.used[i - 1] {
            p.used[i - 1] = true;
            one_number(&p.w[i - 1])
        } else if p
            .take(&["endless", "infinite", "unlimited", "eternal", "limitless"])
            .is_some()
        {
            Some(0.0)
        } else if p.take(&["single", "only"]).is_some() {
            Some(1.0)
        } else {
            p.number()
        };
        rules.insert("lives".into(), num(n?));
    }
    // The start.
    if let Some(i) = p.at(&["start", "starts", "begin", "begins", "starting"]) {
        let at =
            p.w.get(i + 1)
                .is_some_and(|x| ["at", "in"].contains(&x.as_str()));
        let with = p.w.get(i + 1).is_some_and(|x| x == "with");
        if at {
            let hour = p.w.get(i + 2).and_then(|x| {
                let x = if x == "the" { p.w.get(i + 3)? } else { x };
                TIMES
                    .iter()
                    .find(|t| t.0 == x)
                    .map(|t| t.2)
                    .or_else(|| one_number(x).filter(|h| (0.0..24.0).contains(h)))
            });
            let hour = hour?;
            p.used[i] = true;
            p.used[i + 1] = true;
            p.take(&TIMES.map(|t| t.0));
            if p.number().is_some() {
                p.take_all(&["o", "clock", "oclock", "h"]);
            }
            p.take_all(&["the", "game", "round", "rounds", "each"]);
            rules.insert("start_hour".into(), num(hour));
        } else if with {
            p.used[i] = true;
            p.used[i + 1] = true;
            p.take_all(&["the", "game", "round", "rounds", "each"]);
            if p.take(&["health", "hp"]).is_some() {
                let share = if p.take(&["full"]).is_some() {
                    1.0
                } else if p.take(&["half"]).is_some() {
                    0.5
                } else {
                    let n = p.number()?;
                    p.take(&["percent"]);
                    if n > 1.0 { n / 100.0 } else { n }
                };
                rules.insert("start_health".into(), num(share));
            } else if p.take(&["artifact", "artifacts"]).is_some() {
                let n = p.number().unwrap_or(1.0);
                rules.insert("start_artifacts".into(), num(n));
            } else {
                return None;
            }
        }
    }
    if rules.is_empty() && acts.is_empty() {
        return None;
    }
    p.take_all(&[
        "the", "is", "to", "be", "for", "by", "of", "when", "a", "an", "with",
    ]);
    let mut out = Vec::new();
    if !rules.is_empty() {
        out.push(Command::Patch(json!({"rules": rules})));
    }
    out.extend(acts);
    Some(out)
}

/// The dogs' director: "make the packs hunters", "stalker dogs", "give me a break" / "let the dogs rest"
/// (a lull), "let the dogs decide again" (automatic), "balanced dogs".
fn director_part(p: &mut Words) -> Option<Vec<Command>> {
    const STYLES: [(&[&str], &str); 5] = [
        (&["hunters", "hunter"], "hunters"),
        (
            &["stalkers", "stalker", "stalking", "sneaky", "stalk"],
            "stalkers",
        ),
        (&["lull", "rest", "resting"], "lull"),
        (&["balanced", "balance"], "balanced"),
        (
            &["decide", "automatic", "auto", "director", "adaptive"],
            "auto",
        ),
    ];
    let dogs = [
        "dog",
        "dogs",
        "pack",
        "packs",
        "creatures",
        "creature",
        "hounds",
        "style",
        "director",
    ];
    let pause = p.says(&["give", "me", "a", "break"]) || p.says(&["take", "a", "break"]);
    let style = if pause {
        p.take_all(&["give", "me", "a", "break", "take"]);
        &STYLES[2]
    } else {
        STYLES.iter().find(|s| p.has(s.0))?
    };
    // "rest" only as "let the dogs rest".
    if style.1 == "lull" && !pause && !p.has(&["lull"]) && !p.has(&["let"]) {
        return None;
    }
    // A style said alone is the dogs' ("lull", "hunter mode").
    let alone = p.w.iter().all(|x| {
        style.0.contains(&x.as_str())
            || ["mode", "please", "now", "the", "style"].contains(&x.as_str())
    });
    let named = p.has(&dogs) || pause || alone;
    // "let the dogs rest" and "a break" are a lull; any other style word wants the dogs named.
    if !named {
        return None;
    }
    p.take_all(style.0);
    p.take_all(&dogs);
    p.take_all(&[
        "again",
        "themselves",
        "for",
        "on",
        "their",
        "own",
        "mode",
        "take",
    ]);
    Some(vec![Command::Patch(
        json!({"world": {"director": style.1}}),
    )])
}

/// The player's body, flying and ghost mode: "make me a giant", "make me tiny", "make me twice as big",
/// "normal size"; "give me 500 health", "more health", "double my health"; "double jump", "triple jump",
/// "single jump"; "no fall damage", "fall damage on"; "let me fly", "fly mode", "stop flying", "land", "fly
/// faster"; "ghost mode", "let me walk through walls", "noclip", "ghost mode off".
fn me_part(p: &mut Words) -> Option<Vec<Command>> {
    // Creatures named are theirs ("make the dogs fly", "I need some giant bears"); a ghost is the player's
    // in "ghost mode" or "make me a ghost".
    let me = p.has(&ME);
    let ghostly = p.says(&["ghost", "mode"]) || me;
    if mentions(&p.w, p.t.kinds())
        .iter()
        .any(|m| !(ghostly && m.1 == 1 && ["ghost", "ghosts"].contains(&p.w[m.0].as_str())))
    {
        return None;
    }
    // Another thing named makes the part that thing's ("give the other players more health", "make the
    // strangers fly", "make the cars fly", "give the creatures more health", "give me giant strangers").
    if p.w.iter().any(|x| {
        thing_word(x).is_some() || (creature_word(x) && !["ghost", "ghosts"].contains(&x.as_str()))
    }) {
        return None;
    }
    let t = p.t;
    let mut patch = Patch::default();
    let off = |p: &mut Words| {
        p.take(&NONE).is_some()
            || p.take(&["stop", "quit", "end", "disable", "cancel", "deactivate"])
                .is_some()
    };
    // Ghost mode.
    let ghost = p.phrase(&["ghost", "mode"]).is_some()
        || p.take(&["noclip", "noclipping"]).is_some()
        || p.phrase(&["no", "clip"]).is_some()
        || p.phrase(&["through", "walls"]).is_some()
        || p.phrase(&["through", "the", "walls"]).is_some()
        || (me && p.take(&["ghost"]).is_some());
    if ghost {
        p.take_all(&["walk", "pass", "go", "move", "phase"]);
        let on = !off(p);
        patch.knob(Knob::Ghost, f32::from(u8::from(on)));
        p.take_all(&ONS);
        return Some(patch.commands());
    }
    // Flying.
    let fly_words = ["fly", "flying", "flight", "levitate", "levitating", "flies"];
    if p.has(&fly_words) || p.says(&["land"]) {
        if p.at(&fly_words).is_none() {
            p.take(&["land"]);
            patch.knob(Knob::Fly, 0.0);
            if t.on(Knob::Ghost) {
                patch.knob(Knob::Ghost, 0.0);
            }
            return Some(patch.commands());
        }
        p.take_all(&fly_words);
        if p.has(&FAST) || p.has(&SLOW) || p.has(&["speed"]) {
            let now = t.get(Knob::FlySpeed);
            let v = if let Some(f) = p.factor() {
                p.take_all(&FAST);
                now * f
            } else if p.take(&SLOW).is_some() {
                now / 1.5
            } else {
                p.take_all(&FAST);
                p.number().unwrap_or(now * 1.5)
            };
            p.take_all(&["as", "speed"]);
            patch.knob(Knob::FlySpeed, v);
            return Some(patch.commands());
        }
        let on = !off(p);
        p.take_all(&["mode", "again", "on", "can"]);
        patch.knob(Knob::Fly, f32::from(u8::from(on)));
        if !on && t.on(Knob::Ghost) {
            patch.knob(Knob::Ghost, 0.0);
        }
        return Some(patch.commands());
    }
    // Jumps in the air ("double jump"); a jump's height is the old rules'.
    const JUMPS: [(&str, f32); 6] = [
        ("single", 1.0),
        ("double", 2.0),
        ("triple", 3.0),
        ("quadruple", 4.0),
        ("quintuple", 5.0),
        ("normal", 1.0),
    ];
    if let Some(j) = p.at(&["jump", "jumps", "jumping"])
        && !p.has(&["high", "higher", "height", "lower", "far", "farther"])
    {
        let before = (j > 0).then(|| p.w[j - 1].clone());
        let after = p.w.get(j + 1).cloned();
        // "jump twice", "jump three times": jumps in the air.
        let times = match after.as_deref() {
            Some("twice") => Some((2.0, 1)),
            Some("thrice") => Some((3.0, 1)),
            Some(x) if p.w.get(j + 2).is_some_and(|y| y == "times") => {
                one_number(x).map(|n| (n, 2))
            }
            _ => None,
        };
        if let Some((n, k)) = times {
            p.used[j..=j + k].fill(true);
            p.take_all(&["air", "mid", "in", "the"]);
            patch.knob(Knob::Jumps, n);
            return Some(patch.commands());
        }
        let n = match before.as_deref() {
            Some(x) if JUMPS.iter().any(|q| q.0 == x) => {
                p.used[j - 1] = true;
                JUMPS.iter().find(|q| q.0 == x).map(|q| q.1)
            }
            Some(x) if one_number(x).is_some() && p.w[j] == "jumps" => {
                p.used[j - 1] = true;
                one_number(x)
            }
            _ => None,
        }?;
        p.used[j] = true;
        p.take_all(&["air", "mid"]);
        patch.knob(Knob::Jumps, n);
        return Some(patch.commands());
    }
    // Fall damage.
    if p.has(&["fall", "falls", "falling"]) && p.has(&["damage", "hurt", "hurts"]) {
        p.take_all(&["fall", "falls", "falling", "damage", "hurt", "hurts"]);
        let on = !off(p);
        p.take_all(&ONS);
        patch.knob(Knob::FallDamage, f32::from(u8::from(on)));
        return Some(patch.commands());
    }
    // Max health ("full health" and "heal me" are a heal).
    if p.has(&["health", "hp"])
        && !p.has(&["full", "heal", "restore", "bar", "regen", "regeneration"])
    {
        let now = t.get(Knob::MaxHealth);
        p.take_all(&["health", "hp", "max", "maximum"]);
        let v = if p.take(&NORMAL).is_some() {
            1.0
        } else if let Some(f) = p.factor() {
            now * f
        } else if let Some(n) = p.number() {
            if n > 10.0 { n / 100.0 } else { n }
        } else if p.take(&MORE).is_some() {
            now * 1.5
        } else if p.take(&FEWER).is_some() {
            now / 1.5
        } else {
            return None;
        };
        patch.knob(Knob::MaxHealth, v);
        return Some(patch.commands());
    }
    // The player's size: with "me", or "normal size" said alone.
    let lone_size = p.w.iter().all(|x| {
        NORMAL.contains(&x.as_str())
            || ["size", "again", "back", "to", "my", "please"].contains(&x.as_str())
            || ARTICLES.contains(&x.as_str())
    }) && p.has(&["size"])
        && p.has(&NORMAL);
    // "shrink me", "grow me".
    if me && let Some(i) = p.take(&["shrink", "grow", "enlarge"]) {
        p.take_all(&["me", "a", "bit", "little"]);
        let now = t.get(Knob::PlayerSize);
        let v = if p.w[i] == "shrink" {
            now / 1.5
        } else {
            now * 1.5
        };
        patch.knob(Knob::PlayerSize, v);
        return Some(patch.commands());
    }
    if me || lone_size {
        let mut q = Words::new(&p.w.join(" "), t);
        if let Some(v) = size_of(&mut q, Knob::PlayerSize, 3.0, 0.3) {
            *p = q;
            p.take_all(&["as", "big", "bigger", "my", "a", "an", "of"]);
            patch.knob(Knob::PlayerSize, v);
            return Some(patch.commands());
        }
    }
    // Walking speed ("walk faster"; running is the old rules').
    if p.has(&["walk", "walking"]) && (p.has(&FAST) || p.has(&SLOW)) {
        p.take_all(&["walk", "walking"]);
        let now = t.get(Knob::WalkSpeed);
        let v = if let Some(f) = p.factor() {
            p.take_all(&FAST);
            now * f
        } else if p.take(&SLOW).is_some() {
            now / 1.5
        } else {
            p.take_all(&FAST);
            now * 1.5
        };
        p.take_all(&["as"]);
        patch.knob(Knob::WalkSpeed, v);
        return Some(patch.commands());
    }
    None
}

/// Teleports: "teleport me there", "take me to the roof", "put me on top of that building", "take me to the
/// highest tower", "take me down to the street", "take me to a pit" (the rim; "the bottom of a pit" the
/// floor), "take me to the nearest artifact", "move me 100 meters north", "lift me 50 meters", "take me
/// home" / "back to the start".
fn teleport_part(p: &mut Words) -> Option<Vec<Command>> {
    let port = p.at(&PORT);
    let carry = p
        .at(&CARRY)
        .filter(|i| p.w.get(i + 1).is_some_and(|x| x == "me"));
    let back = p.has(&["back", "go"])
        && p.has(&["home", "start", "spawn", "beginning"])
        && !p.has(&["round", "game", "over"]);
    // "go 20 meters west", "move 50 m north": a distance in a compass direction.
    let walk = p.at(&["go", "move"]).filter(|_| {
        p.has(&["meters", "metres", "meter", "metre", "m"])
            && p.has(&["north", "south", "east", "west", "up", "down"])
    });
    if port.is_none() && carry.is_none() && !back && walk.is_none() {
        return None;
    }
    if let Some(i) = walk {
        p.used[i] = true;
    }
    let lift = carry.map(|i| p.w[i].clone());
    if let Some(i) = port.or(carry) {
        p.used[i] = true;
    }
    p.take_all(&[
        "me",
        "to",
        "the",
        "on",
        "of",
        "a",
        "an",
        "back",
        "go",
        "over",
        "onto",
        "into",
        "at",
        "nearest",
        "closest",
        "next",
        "that",
        "this",
        "please",
        "somewhere",
    ]);
    // A distance in a direction ("100 meters north", "50 meters up"; "lift me 50 meters": up).
    const DIRS: [(&str, Vec3); 10] = [
        ("north", Vec3::NEG_Z),
        ("south", Vec3::Z),
        ("east", Vec3::X),
        ("west", Vec3::NEG_X),
        ("up", Vec3::Y),
        ("upward", Vec3::Y),
        ("upwards", Vec3::Y),
        ("higher", Vec3::Y),
        ("down", Vec3::NEG_Y),
        ("downward", Vec3::NEG_Y),
    ];
    if let Some(n) = p.number() {
        p.take_all(&["meters", "metres", "meter", "metre", "m"]);
        let dir = match p.take(&DIRS.map(|d| d.0)) {
            Some(i) => DIRS.iter().find(|d| d.0 == p.w[i]).map(|d| d.1)?,
            None => match lift.as_deref() {
                Some("lift" | "raise") => Vec3::Y,
                Some("drop" | "lower") => Vec3::NEG_Y,
                _ => return None,
            },
        };
        return Some(vec![Command::Act(Action::Teleport(Place::Move(dir * n)))]);
    }
    // "somewhere high" is the highest place near too.
    let place = if p
        .take(&["highest", "tallest", "summit", "peak", "high"])
        .is_some()
    {
        p.take_all(&[
            "tower",
            "building",
            "place",
            "point",
            "roof",
            "skyscraper",
            "top",
        ]);
        Place::Highest
    } else if p.take(&["roof", "rooftop", "roofs", "top"]).is_some() {
        p.take_all(&["building", "tower", "house", "roof", "skyscraper"]);
        Place::Roof
    } else if p.take(&["street", "ground", "road", "streets"]).is_some() {
        p.take(&["down"]);
        Place::Street
    } else if p.take(&["pit", "pits", "hole", "crater"]).is_some() {
        let floor = p
            .take(&["bottom", "floor", "down", "inside", "deep"])
            .is_some();
        p.take(&["rim", "edge"]);
        Place::Pit(floor)
    } else if p.take(&["artifact", "artifacts"]).is_some() {
        Place::Artifact
    } else if p
        .take(&["home", "start", "spawn", "beginning", "starting"])
        .is_some()
    {
        p.take_all(&["point", "place"]);
        Place::Home
    } else if p.take(&["down"]).is_some() {
        Place::Street
    } else if port.is_some() || p.has(&["there"]) {
        p.take_all(&[
            "there", "where", "i", "look", "looking", "point", "spot", "place", "view", "am",
        ]);
        Place::There
    } else {
        return None;
    };
    Some(vec![Command::Act(Action::Teleport(place))])
}

/// The thing a word names among those on call, with whether it is one ("car") or several ("cars").
fn thing_word(x: &str) -> Option<(Thing, bool)> {
    Some(match x {
        x if RIVAL.contains(&x) => (Thing::Players, !x.ends_with('s')),
        x if STRANGER.contains(&x) => (Thing::Strangers, !x.ends_with('s')),
        "car" | "truck" | "vehicle" | "taxi" => (Thing::Cars, true),
        "cars" | "trucks" | "vehicles" | "taxis" => (Thing::Cars, false),
        "artifact" => (Thing::Artifacts, true),
        "artifacts" => (Thing::Artifacts, false),
        "stick" | "lightstick" | "glowstick" => (Thing::Sticks, true),
        "sticks" | "lightsticks" | "glowsticks" => (Thing::Sticks, false),
        _ => return None,
    })
}

/// Things on call: "spawn three enemy players", "bring two friendly soldiers", "spawn a stranger", "spawn ten
/// cars", "drop five artifacts here" ("give me five artifacts" stays the old rules' gift, "give me more
/// glow sticks" their time).
fn call_part(p: &mut Words) -> Option<Vec<Command>> {
    let verb = p.at(&CALL)?;
    let (at, (thing, one)) = (0..p.w.len()).find_map(|i| thing_word(&p.w[i]).map(|t| (i, t)))?;
    let v = p.w[verb].clone();
    let gift = ["give", "get", "add"].contains(&v.as_str());
    if thing == Thing::Artifacts && gift {
        return None;
    }
    if p.has(&MORE) || p.has(&FEWER) || p.has(&NONE) {
        return None;
    }
    p.used[verb] = true;
    p.used[at] = true;
    if thing == Thing::Sticks {
        p.take_all(&["light", "glow"]);
    }
    let count = if let Some(n) = p.number() {
        n
    } else if p.take(&["a", "an", "another", "one", "single"]).is_some() || one {
        1.0
    } else if p.take(&["few", "some", "couple"]).is_some() {
        3.0
    } else if gift {
        return None;
    } else {
        3.0
    };
    if !count.is_finite() || count < 1.0 {
        return None;
    }
    let side = if thing.sided() {
        take_side(&p.w, &mut p.used)
    } else {
        None
    };
    p.take_all(&[
        "me", "here", "front", "of", "around", "near", "in", "to", "the", "other", "of", "a",
        "few", "couple", "more",
    ]);
    Some(vec![Command::Act(Action::Call {
        thing,
        count: count.round().min(1000.0) as u32,
        side,
    })])
}

/// Things taken away: "remove all cars", "remove the strangers", "kill all players", "get rid of the cars".
/// A side named ("kill the enemy players") is the sides' rules'.
fn clear_part(p: &mut Words) -> Option<Vec<Command>> {
    let verb = p.at(&CLEAR)?;
    let (at, (thing, _)) = (0..p.w.len()).find_map(|i| thing_word(&p.w[i]).map(|t| (i, t)))?;
    if !matches!(thing, Thing::Cars | Thing::Strangers | Thing::Players) {
        return None;
    }
    let mut probe = p.used.clone();
    if take_side(&p.w, &mut probe).is_some() || p.number().is_some() {
        return None;
    }
    p.used[verb] = true;
    p.used[at] = true;
    p.take_all(&[
        "all", "every", "the", "of", "other", "get", "living", "those", "these",
    ]);
    Some(vec![Command::Act(Action::Clear(thing))])
}

/// The cars: "more cars", "no cars", "twice as many cars", "faster cars", "slow traffic", "big cars" /
/// "trucks", "tiny cars", "red cars", "red and yellow cars", "normal cars", "cars do not stop for me" /
/// "reckless drivers", "parked cars" / "stop the traffic", "cars drive again".
fn cars_part(p: &mut Words) -> Option<Vec<Command>> {
    p.at(&CARS)?;
    let t = p.t;
    let mut patch = Patch::default();
    let trucks = p.has(&["truck", "trucks"]);
    p.take_all(&CARS);
    if p.take(&NORMAL).is_some() {
        for k in [
            Knob::Cars,
            Knob::CarSpeed,
            Knob::CarSize,
            Knob::Reckless,
            Knob::Parked,
        ] {
            patch.knob(k, k.default_value());
        }
        patch.put("world", "car_colors", json!([]));
        p.take_all(&["again", "colors", "colours", "back"]);
        return Some(patch.commands());
    }
    // Colours, or their random paints again.
    let colors = p.colors();
    if !colors.is_empty() {
        patch.put("world", "car_colors", json!(colors));
        p.take_all(&[
            "color", "colour", "colors", "colours", "painted", "paint", "in", "turn",
        ]);
    } else if p.has(&["random", "natural"]) && p.has(&["color", "colour", "colors", "colours"]) {
        p.take_all(&["random", "natural", "color", "colour", "colors", "colours"]);
        patch.put("world", "car_colors", json!([]));
    }
    // Reckless: they do not stop for the player.
    let reckless = p
        .take(&["reckless", "crazy", "careless", "aggressive"])
        .is_some()
        || p.phrase(&["do", "not", "stop"]).is_some()
        || p.phrase(&["not", "stop"]).is_some()
        || p.phrase(&["dont", "stop"]).is_some()
        || p.phrase(&["never", "stop"]).is_some()
        || p.phrase(&["never", "brake"]).is_some()
        || p.phrase(&["run", "me", "over"]).is_some();
    if reckless {
        p.take_all(&["for", "me", "drive", "drivers"]);
        patch.knob(Knob::Reckless, 1.0);
    } else if p.take(&["careful", "careless"]).is_some()
        || p.phrase(&["stop", "for", "me"]).is_some()
        || p.phrase(&["brake", "for", "me"]).is_some()
    {
        patch.knob(Knob::Reckless, 0.0);
    }
    // Parked, or driving again.
    if p.take(&["parked", "park", "standing"]).is_some()
        || (p.has(&["stop"])
            && p.at(&["stop"]).is_some_and(|i| {
                i == 0
                    || p.w[..i].iter().all(|x| {
                        ARTICLES.contains(&x.as_str()) || ["please", "just"].contains(&x.as_str())
                    })
            })
            && {
                p.take(&["stop"]);
                true
            })
        || (p.has(&["still"]) && p.take(&["stand", "still"]).is_some())
    {
        p.take_all(&["still", "stand"]);
        patch.knob(Knob::Parked, 1.0);
    } else if p
        .take(&["drive", "driving", "move", "moving", "unpark", "go"])
        .is_some()
    {
        p.take_all(&["again", "around", "let", "start"]);
        patch.knob(Knob::Parked, 0.0);
    }
    // Size: trucks, big, tiny.
    let size = if trucks && !p.has(&SMALL.map(|s| s.0)) {
        Some(3.0)
    } else {
        size_of(p, Knob::CarSize, 2.0, 0.5)
    };
    if let Some(v) = size {
        p.take_all(&["as", "big"]);
        patch.knob(Knob::CarSize, v);
    }
    // Speed.
    if p.has(&FAST) || p.has(&SLOW) {
        let now = t.get(Knob::CarSpeed);
        let v = if let Some(f) = p.factor() {
            p.take_all(&FAST);
            now * f
        } else if p.take(&SLOW).is_some() {
            now / 1.5
        } else {
            p.take_all(&FAST);
            now * 1.5
        };
        p.take_all(&["as", "drive", "driving"]);
        patch.knob(Knob::CarSpeed, v);
    }
    // How many.
    if let Some(v) = amount_of(p, Knob::Cars) {
        patch.knob(Knob::Cars, v);
    }
    // Nothing read of a wish about the cars: its words are named ("make the cars dance").
    if patch.0.is_empty() && !p.w.iter().any(|x| super::strong(x)) {
        return None;
    }
    Some(patch.commands())
}

/// The weather: "make it rain", "rain", "heavy rain", "stop the rain", "let it snow", "a snow storm", "a
/// thunderstorm", "a storm", "light snow", "make it foggy", "misty weather" ("fog" alone is the fog's colour and distance), "clear weather" / "nice weather" / "sunny" (sunny halves the
/// clouds too); the wind: "more wind", "no wind", "strong wind". A snow city is the city's look ("snow
/// city", "a ruined city in the snow").
fn weather_part(p: &mut Words) -> Option<Vec<Command>> {
    const KINDS: [(&[&str], &str, &str); 5] = [
        (
            &[
                "rain", "raining", "rainy", "drizzle", "showers", "shower", "rains",
            ],
            "rain",
            "raining",
        ),
        (
            &["snow", "snowing", "snowy", "snowfall", "blizzard", "snows"],
            "snow",
            "snowing",
        ),
        (
            &[
                "storm",
                "thunderstorm",
                "thunder",
                "lightning",
                "stormy",
                "storms",
            ],
            "storm",
            "stormy",
        ),
        (&["sunny", "sunshine", "clear"], "clear", ""),
        (&["foggy", "mist", "misty", "hazy"], "fog", "foggy"),
    ];
    let t = p.t;
    let mut patch = Patch::default();
    // The weather changing by itself: "random weather", "changing weather", "turn off weather changes",
    // "keep the weather", "fixed weather".
    if p.has(&["weather"]) && p.has(&["random", "changing", "changes", "variable", "keep", "fixed"])
    {
        let off = p
            .take(&[
                "stop", "no", "off", "without", "keep", "fixed", "never", "disable",
            ])
            .is_some();
        p.take_all(&[
            "weather", "random", "changing", "changes", "change", "variable", "the", "by",
            "itself", "on", "more", "let", "make", "turn", "a", "it", "enable",
        ]);
        patch.knob(Knob::Weathers, if off { 0.0 } else { 1.0 });
        return Some(patch.commands());
    }
    // The wind.
    if p.at(&["wind", "windy", "winds", "breeze", "gusts"])
        .is_some()
        && !p.has(&KINDS[1].0[..1])
    {
        p.take_all(&["wind", "windy", "winds", "breeze", "gusts"]);
        let now = t.get(Knob::Wind);
        let v = if p.take(&["strong", "stronger", "heavy", "hard"]).is_some() && !p.has(&MORE) {
            if p.w.iter().any(|x| x == "stronger") {
                now * 1.5
            } else {
                3.0
            }
        } else if p.take(&["calm", "still"]).is_some() {
            0.0
        } else if p.take(&["weaker", "light", "gentle"]).is_some() {
            now / 1.5
        } else {
            match amount_of(p, Knob::Wind) {
                Some(v) => v,
                None if p.w.iter().any(|x| x == "windy") => 2.5,
                None => return None,
            }
        };
        p.take_all(&["more", "less"]);
        patch.knob(Knob::Wind, v);
        return Some(patch.commands());
    }
    let city = |x: &String| {
        CITY_WORDS.contains(&x.as_str())
            || ["world", "buildings", "streets", "houses", "winter"].contains(&x.as_str())
    };
    if p.w.iter().any(city) {
        return None;
    }
    let found = KINDS.iter().find(|k| p.has(k.0));
    let weather = p.has(&["weather"]);
    let (words_of, kind, ing) = match found {
        Some(k) if k.1 != "clear" || weather || p.has(&["sunny", "sunshine"]) => (k.0, k.1, k.2),
        _ if weather && p.has(&["nice", "good", "fine", "normal", "calm", "dry"]) => {
            (&[][..], "clear", "")
        }
        _ => return None,
    };
    // Something else falling ("make it rain marbles", "rain frogs") is no weather: left to the rest.
    const AFTER_FALL: [&str; 41] = [
        "heavier",
        "lighter",
        "stronger",
        "weaker",
        "softer",
        "thicker",
        "thinner",
        "normal",
        "please",
        "now",
        "here",
        "again",
        "hard",
        "harder",
        "heavily",
        "lightly",
        "softly",
        "gently",
        "slowly",
        "a",
        "little",
        "bit",
        "lot",
        "more",
        "less",
        "and",
        "everywhere",
        "today",
        "outside",
        "too",
        "for",
        "then",
        "storm",
        "storms",
        "very",
        "so",
        "much",
        "all",
        "stop",
        "stops",
        "off",
    ];
    if ["rain", "snow"].contains(&kind) {
        let at = p.w.iter().position(|x| words_of.contains(&x.as_str()));
        let next = at.and_then(|i| p.w.get(i + 1));
        if next.is_some_and(|x| !AFTER_FALL.contains(&x.as_str()) && !FILL.contains(&x.as_str())) {
            return None;
        }
    }
    let snowstorm = kind == "snow" && p.has(&["storm", "storms"]) || p.has(&["blizzard"]);
    p.take_all(words_of);
    if snowstorm {
        p.take_all(&["storm", "storms"]);
    }
    p.take_all(&["weather"]);
    p.take_all(&[
        "it", "let", "make", "nice", "good", "fine", "calm", "dry", "a", "an",
    ]);
    let now = t.weather;
    // Stopped: clear, unless another kind is falling.
    let stop = p
        .take(&["stop", "end", "no", "off", "without", "cease"])
        .is_some();
    if stop && kind != "clear" {
        p.take_all(&["more", "the"]);
        if now.kind.name() != kind && now.kind.name() != "clear" {
            return Some(vec![Command::Say(format!("It is not {ing}."))]);
        }
        patch.put("weather", "kind", json!("clear"));
        return Some(patch.commands());
    }
    // A strength said against the weather there is ("heavier", "weaker", "twice as strong").
    let mut relative = false;
    let strength = if kind == "clear" {
        None
    } else if snowstorm
        || p.take(&[
            "heavy", "hard", "strong", "big", "huge", "violent", "massive", "wild",
        ])
        .is_some()
    {
        Some(2.5)
    } else if p
        .take(&[
            "light", "little", "gentle", "soft", "slight", "weak", "small",
        ])
        .is_some()
    {
        p.take(&["bit"]);
        Some(0.5)
    } else if let Some(f) = p.factor() {
        relative = true;
        Some(now.strength * f)
    } else if p.take(&["heavier", "harder", "stronger", "more"]).is_some() {
        relative = true;
        Some(if now.kind.name() == kind {
            now.strength * 1.5
        } else {
            1.5
        })
    } else if p.take(&["lighter", "weaker", "less", "softer"]).is_some() {
        relative = true;
        Some(now.strength / 1.5)
    } else if p.take(&["strength", "intensity"]).is_some() {
        Some(p.number()?)
    } else {
        p.take(&["normal"]);
        Some(1.0)
    };
    // The strength of another kind of weather than falls now is no wish to change the kind ("make the rain
    // weaker" while it snows).
    if relative && now.kind.name() != kind && now.kind.name() != "clear" {
        return Some(vec![Command::Say(format!("It is not {ing}."))]);
    }
    patch.put("weather", "kind", json!(kind));
    if let Some(s) = strength {
        patch.put("weather", "strength", num(s));
    }
    // Sunny: the clouds thin out too.
    if p.has(&["sunny", "sunshine"])
        || found.is_some_and(|k| k.1 == "clear" && p.w.iter().any(|x| x == "sunny"))
    {
        patch.knob(Knob::Clouds, (t.get(Knob::Clouds) / 2.0).floor());
    }
    Some(patch.commands())
}

/// The clouds: "more clouds", "no clouds", "a clear sky" (no clouds, clear weather), "bigger clouds", "low
/// clouds", "cloudy". Their colour is the sky's look (the city's rules).
fn clouds_part(p: &mut Words) -> Option<Vec<Command>> {
    let t = p.t;
    let mut patch = Patch::default();
    if p.has(&["clear", "cloudless"])
        && p.has(&["sky", "skies", "cloudless"])
        && !p.has(&COLORS.map(|c| c.0))
    {
        p.take_all(&["clear", "sky", "skies", "cloudless"]);
        patch.knob(Knob::Clouds, 0.0);
        patch.put("weather", "kind", json!("clear"));
        return Some(patch.commands());
    }
    if p.take(&["cloudy", "overcast"]).is_some() {
        p.take_all(&["it", "sky", "the"]);
        patch.knob(Knob::Clouds, (t.get(Knob::Clouds) * 2.0).max(90.0));
        return Some(patch.commands());
    }
    p.at(&["cloud", "clouds"])?;
    if p.has(&COLORS.map(|c| c.0)) {
        return None;
    }
    p.take_all(&["cloud", "clouds"]);
    // "remove the clouds", "get rid of the clouds".
    if p.take(&["remove", "delete", "hide", "banish", "rid", "erase"])
        .is_some()
    {
        p.take_all(&["get", "of", "all"]);
        patch.knob(Knob::Clouds, 0.0);
        return Some(patch.commands());
    }
    if let Some(v) = size_of(p, Knob::CloudSize, 2.0, 0.4) {
        patch.knob(Knob::CloudSize, v);
    }
    if let Some(i) = p.at(&["low", "lower", "high", "higher", "height"]) {
        p.used[i] = true;
        let now = t.get(Knob::CloudHeight);
        let v = match p.w[i].as_str() {
            "low" => 0.5,
            "lower" => now / 1.5,
            "high" => 2.0,
            "higher" => now * 1.5,
            _ => p.number().unwrap_or(1.0),
        };
        patch.knob(Knob::CloudHeight, v);
    }
    if let Some(v) = amount_of(p, Knob::Clouds) {
        let v = if p.t.get(Knob::Clouds) > 0.0 || v > 1.0 {
            v
        } else {
            Knob::Clouds.default_value()
        };
        patch.knob(Knob::Clouds, v);
    }
    if patch.0.is_empty() {
        return None;
    }
    Some(patch.commands())
}

/// The strangers' look and body: "giant strangers", "tiny strangers", "red strangers", "strangers with blue
/// eyes", "faster strangers" (their speed, never their number), "tougher strangers", "normal strangers".
/// Their number and side are the old rules'.
fn strangers_part(p: &mut Words) -> Option<Vec<Command>> {
    p.at(&STRANGER)?;
    let t = p.t;
    let mut q = Words::new(&p.w.join(" "), t);
    if take_side(&q.w, &mut q.used).is_some() {
        return None;
    }
    let mut patch = Patch::default();
    p.take_all(&STRANGER);
    if p.take(&NORMAL).is_some() {
        for k in [
            Knob::StrangerSize,
            Knob::StrangerSpeed,
            Knob::StrangerHealth,
        ] {
            patch.knob(k, 1.0);
        }
        patch.put("world", "stranger_color", json!("natural"));
        patch.put("world", "stranger_eyes", json!("natural"));
        p.take_all(&["again", "back", "look"]);
        return Some(patch.commands());
    }
    if let Some(e) = p.at(&["eyes", "eye", "eyed"]) {
        p.used[e] = true;
        let c = color_near(p, e)?;
        patch.put("world", "stranger_eyes", json!(c));
        p.take_all(&["with", "eyes", "eye", "eyed", "glowing"]);
    }
    let body = p.colors();
    if let Some(c) = body.first() {
        patch.put("world", "stranger_color", json!(c));
        p.take_all(&["skin", "body", "bodies", "dressed", "coats"]);
    }
    if let Some(v) = size_of(p, Knob::StrangerSize, 2.0, 0.5) {
        patch.knob(Knob::StrangerSize, v);
    }
    if p.has(&FAST) || p.has(&SLOW) {
        let now = t.get(Knob::StrangerSpeed);
        let v = if let Some(f) = p.factor() {
            p.take_all(&FAST);
            now * f
        } else if p.take(&SLOW).is_some() {
            now / 1.5
        } else {
            p.take_all(&FAST);
            now * 1.5
        };
        p.take_all(&["as"]);
        patch.knob(Knob::StrangerSpeed, v);
    }
    if let Some(i) = p.at(&[
        "tougher", "tough", "stronger", "sturdier", "weaker", "fragile", "health", "hp",
    ]) {
        p.used[i] = true;
        let now = t.get(Knob::StrangerHealth);
        let v = match p.w[i].as_str() {
            "weaker" | "fragile" => now / 1.5,
            "health" | "hp" => match p.factor() {
                Some(f) => now * f,
                None => p.number().unwrap_or(now * 1.5),
            },
            _ => p.factor().map_or(now * 1.5, |f| now * f),
        };
        patch.knob(Knob::StrangerHealth, v);
    }
    if patch.0.is_empty() {
        return None;
    }
    Some(patch.commands())
}

/// The colour right before a word ("blue eyes", "dark red eyes"), else right after it ("eyes of red"); the
/// words taken.
fn color_near(p: &mut Words, at: usize) -> Option<String> {
    let colour = |p: &Words, j: usize| !p.used[j] && COLORS.iter().any(|c| c.0 == p.w[j]);
    let j = if at > 0 && colour(p, at - 1) {
        at - 1
    } else {
        (at + 1..p.w.len().min(at + 4)).find(|j| colour(p, *j))?
    };
    let shade = j > 0 && !p.used[j - 1] && SHADES.contains(&p.w[j - 1].as_str());
    let text = if shade {
        format!("{} {}", p.w[j - 1], p.w[j])
    } else {
        p.w[j].clone()
    };
    let (_, c) = look_color(&text)?;
    p.used[j] = true;
    if shade {
        p.used[j - 1] = true;
    }
    Some(color_text(Some(c)))
}

/// The other players' size: "giant soldiers", "small players", "make the players twice as big". Everything
/// else about them is the old rules'.
fn players_part(p: &mut Words) -> Option<Vec<Command>> {
    p.at(&RIVAL)?;
    let mut q = Words::new(&p.w.join(" "), p.t);
    q.take_all(&RIVAL);
    let v = size_of(&mut q, Knob::RivalSize, 2.0, 0.5)?;
    q.take_all(&["other", "as"]);
    *p = q;
    let mut patch = Patch::default();
    patch.knob(Knob::RivalSize, v);
    Some(patch.commands())
}

/// A brightness change of a light knob: brighter ×1.5, dimmer ÷1.5, a factor, a number, normal.
fn brightness(p: &mut Words, k: Knob) -> Option<f32> {
    let now = p.t.get(k);
    let i = p.at(&[&BRIGHT[..], &DIM[..], &["light", "brightness"]].concat())?;
    let dim = DIM.contains(&p.w[i].as_str());
    p.used[i] = true;
    p.take_all(&BRIGHT);
    p.take_all(&DIM);
    Some(if let Some(f) = p.factor() {
        now * f
    } else if let Some(n) = p.number() {
        n
    } else if p.take(&NORMAL).is_some() {
        1.0
    } else if dim {
        now / 1.5
    } else {
        now * 1.5
    })
}

/// The flashlight: "a red flashlight", "a brighter flashlight", "normal flashlight". Its reach and "off" are
/// the old rules'.
fn flashlight_part(p: &mut Words) -> Option<Vec<Command>> {
    p.at(&["flashlight", "torch", "lamp"])?;
    p.take_all(&["flashlight", "torch", "lamp"]);
    let mut patch = Patch::default();
    if p.has(&NORMAL) && !p.has(&["brightness", "brighter", "dimmer"]) {
        p.take(&NORMAL);
        patch.put("world", "flashlight_color", json!("natural"));
        patch.knob(Knob::FlashBright, 1.0);
        patch.knob(Knob::Flashlight, 1.0);
        p.take_all(&["again", "back"]);
        return Some(patch.commands());
    }
    if let Some(c) = p.colors().first() {
        patch.put("world", "flashlight_color", json!(c));
        p.take_all(&["light", "beam", "shine", "shines", "color", "colour"]);
    }
    if let Some(v) = brightness(p, Knob::FlashBright) {
        patch.knob(Knob::FlashBright, v);
    }
    if patch.0.is_empty() {
        return None;
    }
    Some(patch.commands())
}

/// The light sticks: "blue light sticks", "brighter light sticks", "more light sticks at once" (how many may
/// lie), "normal light sticks". Their time and "more light sticks" alone are the old rules'.
fn sticks_part(p: &mut Words) -> Option<Vec<Command>> {
    let i = p.at(&[
        "stick",
        "sticks",
        "lightstick",
        "lightsticks",
        "glowstick",
        "glowsticks",
    ])?;
    p.used[i] = true;
    p.take_all(&["light", "glow"]);
    let mut patch = Patch::default();
    if p.take(&NORMAL).is_some() {
        patch.put("world", "light_stick_color", json!("natural"));
        for k in [Knob::StickBright, Knob::StickCount, Knob::Sticks] {
            patch.knob(k, k.default_value());
        }
        p.take_all(&["again", "back"]);
        return Some(patch.commands());
    }
    if let Some(c) = p.colors().first() {
        patch.put("world", "light_stick_color", json!(c));
        p.take_all(&["glow", "glowing", "color", "colour"]);
    }
    if let Some(v) = brightness(p, Knob::StickBright) {
        patch.knob(Knob::StickBright, v);
    }
    let at_once = p.phrase(&["at", "once"]).is_some()
        || p.phrase(&["at", "a", "time"]).is_some()
        || p.take(&["lie", "limit", "maximum", "max", "allowed"])
            .is_some();
    if at_once {
        p.take_all(&["may", "can", "on", "ground", "the", "of", "to"]);
        let v = amount_of(p, Knob::StickCount)?;
        patch.knob(Knob::StickCount, v);
    }
    if patch.0.is_empty() {
        return None;
    }
    Some(patch.commands())
}

/// The artifacts: "green artifacts", "more artifacts in the pits", "no artifacts" (none in the pits), "normal
/// artifacts". Giving them is the old rules'.
fn artifacts_part(p: &mut Words) -> Option<Vec<Command>> {
    let i = p.at(&["artifact", "artifacts"])?;
    let mut patch = Patch::default();
    let pits = p.has(&["pit", "pits", "each", "per"]);
    let none = p.w.iter().any(|x| NONE.contains(&x.as_str()));
    let colors = {
        let mut q = Words::new(&p.w.join(" "), p.t);
        q.colors()
    };
    if !pits && !none && colors.is_empty() && !p.has(&NORMAL) {
        return None;
    }
    p.used[i] = true;
    if p.take(&NORMAL).is_some() {
        patch.put("world", "artifact_color", json!("natural"));
        patch.knob(Knob::ArtifactCount, 1.0);
        p.take_all(&["again", "back"]);
        return Some(patch.commands());
    }
    if let Some(c) = p.colors().first() {
        patch.put("world", "artifact_color", json!(c));
        p.take_all(&["glow", "glowing", "color", "colour"]);
    }
    if pits || none {
        p.take_all(&["in", "the", "pit", "pits", "each", "per", "lie", "a"]);
        let v = amount_of(p, Knob::ArtifactCount)?;
        patch.knob(Knob::ArtifactCount, v);
    }
    Some(patch.commands())
}

/// The sound: "louder", "quieter", "half volume", "mute the game" / "sound off", "sound on", "volume 50
/// percent".
fn sound_part(p: &mut Words) -> Option<Vec<Command>> {
    let t = p.t;
    let now = t.get(Knob::Volume);
    let named = p.has(&SOUND);
    let lone = |p: &Words, also: &[&str]| {
        p.w.iter().all(|x| {
            also.contains(&x.as_str())
                || FILL.contains(&x.as_str())
                || [
                    "please", "a", "bit", "little", "much", "game", "the", "sound", "volume",
                ]
                .contains(&x.as_str())
        })
    };
    let v = if p.take(&["mute", "silence", "silent"]).is_some() {
        p.take_all(&["game", "the", "sound", "sounds", "all"]);
        0.0
    } else if p.take(&["unmute"]).is_some() {
        p.take_all(&["game", "the", "sound", "sounds"]);
        if now > 0.0 { now } else { 1.0 }
    } else if p.has(&["louder", "quieter", "softer"])
        && (named || lone(p, &["louder", "quieter", "softer", "it"]))
    {
        let louder = p.take(&["louder"]).is_some();
        p.take_all(&["quieter", "softer", "louder"]);
        p.take_all(&SOUND);
        p.take_all(&["game", "it"]);
        let f = p.factor().unwrap_or(1.5);
        if louder {
            if now > 0.0 { now * f } else { 0.5 }
        } else {
            now / f
        }
    } else if named {
        // "Half volume" is a level, "half the volume" a factor.
        let half = p.phrase(&["half", "volume"]).is_some();
        p.take_all(&SOUND);
        p.take_all(&["game", "level"]);
        if half {
            0.5
        } else if p.take(&NONE).is_some() {
            0.0
        } else if p.take(&["full", "max", "maximum", "loud"]).is_some() {
            if p.has(&["max", "maximum"]) { 2.0 } else { 1.0 }
        } else if p.take(&NORMAL).is_some() {
            1.0
        } else if let Some(f) = p.factor() {
            now * f
        } else if let Some(n) = p.number() {
            p.take(&["percent"]);
            if n > 2.0 { n / 100.0 } else { n }
        } else if p.take(&["on", "back"]).is_some() {
            p.take(&["again"]);
            if now > 0.0 { now } else { 1.0 }
        } else if p.take(&MORE).is_some() || p.take(&["up", "higher", "louder"]).is_some() {
            if now > 0.0 { now * 1.5 } else { 0.5 }
        } else if p.take(&FEWER).is_some() || p.take(&["down", "lower"]).is_some() {
            now / 1.5
        } else {
            return None;
        }
    } else {
        return None;
    };
    let mut patch = Patch::default();
    patch.knob(Knob::Volume, v);
    Some(patch.commands())
}

/// The watch's voice: "stop talking" / "be quiet" / "voice off" / "shut up" (text only), "talk again" /
/// "voice on", "speak slower" / "speak faster".
fn voice_part(p: &mut Words) -> Option<Vec<Command>> {
    let t = p.t;
    let mut patch = Patch::default();
    let quiet = p.phrase(&["be", "quiet"]).is_some()
        || p.phrase(&["shut", "up"]).is_some()
        || p.phrase(&["keep", "quiet"]).is_some()
        || p.phrase(&["text", "only"]).is_some();
    if quiet {
        p.take_all(&["please", "watch"]);
        patch.knob(Knob::Voice, 0.0);
        return Some(patch.commands());
    }
    p.at(&VOICE)?;
    p.take_all(&VOICE);
    p.take_all(&["to", "me", "watch", "aloud", "read"]);
    if p.has(&FAST) || p.has(&SLOW) {
        let now = t.get(Knob::VoiceRate);
        let v = if p.take(&SLOW).is_some() {
            now - 2.0
        } else {
            p.take_all(&FAST);
            now + 2.0
        };
        p.take_all(&["more", "a", "bit", "little"]);
        patch.knob(Knob::VoiceRate, v);
        return Some(patch.commands());
    }
    let off = p
        .take(&["stop", "quiet", "silent", "mute", "quit"])
        .is_some()
        || p.take(&NONE).is_some();
    let on = p
        .take(&["on", "again", "back", "resume", "start"])
        .is_some();
    if !off
        && !on
        && !p
            .w
            .iter()
            .all(|x| VOICE.contains(&x.as_str()) || FILL.contains(&x.as_str()))
    {
        return None;
    }
    if p.take(&NORMAL).is_some() {
        patch.knob(Knob::VoiceRate, Knob::VoiceRate.default_value());
    }
    patch.knob(Knob::Voice, f32::from(u8::from(!off)));
    Some(patch.commands())
}

/// The screen: "hide the radar", "show the radar", "bigger radar range", "hide the compass", "no crosshair",
/// "hide the hud" / "clean screen" (every part), "show everything"; the field of view: "wider view", "field
/// of view 100", "narrow view".
fn screen_part(p: &mut Words) -> Option<Vec<Command>> {
    let t = p.t;
    let mut patch = Patch::default();
    // The field of view.
    let fov = p.phrase(&["field", "of", "view"]).is_some() || p.take(&["fov", "view"]).is_some();
    if fov {
        let now = t.get(Knob::Fov);
        let v = if let Some(n) = p.number() {
            p.take(&["degrees", "deg"]);
            n
        } else if p
            .take(&["wider", "wide", "wider", "broader", "bigger"])
            .is_some()
        {
            now + 20.0
        } else if p
            .take(&["narrow", "narrower", "smaller", "tighter"])
            .is_some()
        {
            now - 20.0
        } else if p.take(&NORMAL).is_some() {
            Knob::Fov.default_value()
        } else {
            return None;
        };
        p.take_all(&["the", "a", "of", "angle"]);
        patch.knob(Knob::Fov, v);
        return Some(patch.commands());
    }
    let show = |p: &mut Words| p.take(&SHOW).is_some() || p.take(&ONS).is_some();
    let hide = |p: &mut Words| p.take(&HIDE).is_some() || p.take(&NONE).is_some();
    // Every part at once.
    let all = p.take(&HUD).is_some()
        || (p.has(&SHOW) || p.has(&["hide"])) && p.take(&["everything", "all"]).is_some();
    if all {
        let on = if hide(p) {
            false
        } else if show(p) {
            true
        } else {
            return None;
        };
        p.take_all(&["the", "everything", "all", "parts", "again"]);
        for (_, k) in SCREEN {
            patch.knob(k, f32::from(u8::from(on)));
        }
        return Some(patch.commands());
    }
    let (_, k) = SCREEN.iter().find(|(names, _)| p.has(names))?;
    let i = p.at(SCREEN.iter().find(|s| s.1 == *k).map(|s| s.0)?)?;
    // "cross hair", "health bar", "frame rate".
    match p.w[i].as_str() {
        "cross" if p.w.get(i + 1).is_some_and(|x| x == "hair") => p.used[i + 1] = true,
        "bar" if i > 0 && p.w[i - 1] == "health" => p.used[i - 1] = true,
        "bar" | "cross" | "map" => return None,
        _ => {}
    }
    p.used[i] = true;
    // The radar's range.
    if *k == Knob::Radar
        && p.has(&[
            "range", "reach", "distance", "radius", "bigger", "larger", "smaller", "longer",
            "shorter",
        ])
    {
        p.take_all(&["range", "reach", "distance", "radius"]);
        let now = t.get(Knob::RadarRange);
        let v = if let Some(n) = p.number() {
            p.take_all(&["meters", "metres", "m"]);
            n
        } else if let Some(f) = p.factor() {
            now * f
        } else if p
            .take(&["bigger", "larger", "longer", "wider", "more"])
            .is_some()
        {
            now * 1.5
        } else if p.take(&["smaller", "shorter", "less"]).is_some() {
            now / 1.5
        } else if p.take(&NORMAL).is_some() {
            Knob::RadarRange.default_value()
        } else {
            return None;
        };
        patch.knob(Knob::RadarRange, v);
        return Some(patch.commands());
    }
    let on = if hide(p) {
        false
    } else if show(p) {
        true
    } else {
        return None;
    };
    p.take_all(&["again", "the", "turn"]);
    patch.knob(*k, f32::from(u8::from(on)));
    Some(patch.commands())
}

/// Whether a line asks what the goal of the game is ("what is my goal?", "how do I win?", "how many lives do
/// I have left?"): the watch answers it from the game.
pub(crate) fn asks_goal(line: &str) -> bool {
    let w = words(line);
    super::asks(line)
        && (w
            .iter()
            .any(|x| ["goal", "objective", "mission", "rules", "lives"].contains(&x.as_str()))
            || (w.iter().any(|x| x == "win") && w.iter().any(|x| x == "how")))
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::calls::Thing;
    use crate::game::Design;
    use crate::teleport::Place;

    /// The game document after lines read by the rules one after the other (each read whole), and the
    /// actions they asked for.
    fn after(lines: &[&str]) -> (Value, Vec<Action>) {
        let mut d = Design::default();
        let mut acts = Vec::new();
        for line in lines {
            let r = read(line, &d.tuning);
            assert!(r.whole, "{line}: {r:?}");
            for c in &r.commands {
                if let Command::Act(a) = c {
                    acts.push(a.clone());
                }
            }
            carry_on(&r.commands, &mut d.parts());
        }
        (game::document(&d.parts(), false), acts)
    }

    /// The value a line leaves at a place of the document.
    fn at(line: &str, place: &str) -> Value {
        let (doc, _) = after(&[line]);
        doc.pointer(place)
            .cloned()
            .unwrap_or_else(|| panic!("{line}: nothing at {place} in {doc}"))
    }

    /// The wordings of the cars, clouds, weather, strangers, players, lights, sound, screen and director.
    #[test]
    fn world_by_rules() {
        for (line, place, want) in [
            ("more cars", "/settings/cars", json!(1.5)),
            ("no cars", "/settings/cars", json!(0)),
            ("twice as many cars", "/settings/cars", json!(2)),
            ("faster cars", "/settings/car_speed", json!(1.5)),
            ("big cars", "/settings/car_size", json!(1.5)),
            ("trucks", "/settings/car_size", json!(3)),
            ("tiny cars", "/settings/car_size", json!(0.5)),
            ("red cars", "/world/car_colors", json!(["red"])),
            (
                "red and yellow cars",
                "/world/car_colors",
                json!(["red", "yellow"]),
            ),
            (
                "paint the cars red and yellow",
                "/world/car_colors",
                json!(["red", "yellow"]),
            ),
            (
                "cars do not stop for me",
                "/settings/reckless_cars",
                json!(true),
            ),
            ("reckless drivers", "/settings/reckless_cars", json!(true)),
            ("parked cars", "/settings/parked_cars", json!(true)),
            ("stop the traffic", "/settings/parked_cars", json!(true)),
            ("more clouds", "/settings/clouds", json!(68)),
            ("no clouds", "/settings/clouds", json!(0)),
            ("a clear sky", "/settings/clouds", json!(0)),
            ("bigger clouds", "/settings/cloud_size", json!(1.5)),
            ("low clouds", "/settings/cloud_height", json!(0.5)),
            ("more wind", "/settings/wind", json!(1.5)),
            ("make it rain", "/weather/kind", json!("rain")),
            (
                "turn off weather changes",
                "/settings/changing_weather",
                json!(false),
            ),
            (
                "keep the weather",
                "/settings/changing_weather",
                json!(false),
            ),
            ("rain", "/weather/kind", json!("rain")),
            ("heavy rain", "/weather/strength", json!(2.5)),
            ("let it snow", "/weather/kind", json!("snow")),
            ("a snow storm", "/weather/strength", json!(2.5)),
            ("a thunderstorm", "/weather/kind", json!("storm")),
            ("a storm", "/weather/kind", json!("storm")),
            ("light snow", "/weather/strength", json!(0.5)),
            ("make it foggy", "/weather/kind", json!("fog")),
            ("misty weather", "/weather/kind", json!("fog")),
            ("sunny", "/settings/clouds", json!(22)),
            ("giant strangers", "/settings/stranger_size", json!(2)),
            ("tiny strangers", "/settings/stranger_size", json!(0.5)),
            ("red strangers", "/world/stranger_color", json!("red")),
            (
                "strangers with blue eyes",
                "/world/stranger_eyes",
                json!("blue"),
            ),
            ("faster strangers", "/settings/stranger_speed", json!(1.5)),
            ("tougher strangers", "/settings/stranger_health", json!(1.5)),
            ("giant soldiers", "/settings/rival_size", json!(2)),
            ("small players", "/settings/rival_size", json!(0.7)),
            ("a red flashlight", "/world/flashlight_color", json!("red")),
            (
                "a brighter flashlight",
                "/settings/flashlight_brightness",
                json!(1.5),
            ),
            (
                "blue light sticks",
                "/world/light_stick_color",
                json!("blue"),
            ),
            (
                "brighter light sticks",
                "/settings/light_stick_brightness",
                json!(1.5),
            ),
            (
                "more light sticks at once",
                "/settings/light_sticks",
                json!(15),
            ),
            ("green artifacts", "/world/artifact_color", json!("green")),
            (
                "more artifacts in the pits",
                "/settings/artifacts_per_pit",
                json!(1.5),
            ),
            ("no artifacts", "/settings/artifacts_per_pit", json!(0)),
            ("louder", "/settings/volume", json!(1.5)),
            ("half volume", "/settings/volume", json!(0.5)),
            ("mute the game", "/settings/volume", json!(0)),
            ("sound off", "/settings/volume", json!(0)),
            ("stop talking", "/settings/voice", json!(false)),
            ("be quiet", "/settings/voice", json!(false)),
            ("voice off", "/settings/voice", json!(false)),
            ("speak slower", "/settings/voice_speed", json!(-1)),
            ("speak faster", "/settings/voice_speed", json!(3)),
            ("hide the radar", "/settings/radar", json!(false)),
            ("bigger radar range", "/settings/radar_range", json!(90)),
            ("hide the compass", "/settings/compass", json!(false)),
            ("no crosshair", "/settings/crosshair", json!(false)),
            ("hide the hud", "/settings/health_bar", json!(false)),
            ("clean screen", "/settings/fps_clock", json!(false)),
            ("wider view", "/settings/field_of_view", json!(95)),
            ("field of view 100", "/settings/field_of_view", json!(100)),
            ("narrow view", "/settings/field_of_view", json!(55)),
            (
                "make the packs hunters",
                "/world/director",
                json!("hunters"),
            ),
            ("stalker dogs", "/world/director", json!("stalkers")),
            ("give me a break", "/world/director", json!("lull")),
            ("let the dogs rest", "/world/director", json!("lull")),
        ] {
            assert_eq!(at(line, place), want, "{line}");
        }
        // Back to the design: the document is the designed one again.
        for (first, back) in [
            ("red trucks", "normal cars"),
            ("make it rain", "stop the rain"),
            ("rain", "clear weather"),
            ("snow", "nice weather"),
            ("parked cars", "cars drive again"),
            ("mute the game", "sound on"),
            ("stop talking", "talk again"),
            ("hide the radar", "show the radar"),
            ("hide the hud", "show everything"),
            ("make the packs hunters", "let the dogs decide again"),
            ("giant red strangers", "normal strangers"),
        ] {
            // The parameters are shared by every test of a run, so other tests may have changed some.
            let (mut doc, _) = after(&[first, back]);
            doc.as_object_mut().expect("a document").remove("params");
            assert_eq!(doc, json!({"version": 1}), "{first}, {back}");
        }
        // "Stop the rain" while it snows says so and changes nothing.
        let (doc, _) = after(&["let it snow"]);
        let mut d = Design::default();
        game::apply(&doc, &mut d.parts());
        let r = read("stop the rain", &d.tuning);
        assert_eq!(r.commands, vec![Command::Say("It is not raining.".into())]);
    }

    /// The player's body, flying, teleports, things on call and the rules of a game.
    #[test]
    fn player_and_rules_by_rules() {
        for (line, place, want) in [
            ("make me a giant", "/settings/player_size", json!(3)),
            ("make me tiny", "/settings/player_size", json!(0.3)),
            ("make me twice as big", "/settings/player_size", json!(2)),
            ("give me 500 health", "/settings/max_health", json!(5)),
            ("more health", "/settings/max_health", json!(1.5)),
            ("double my health", "/settings/max_health", json!(2)),
            ("double jump", "/settings/jumps", json!(2)),
            ("triple jump", "/settings/jumps", json!(3)),
            ("no fall damage", "/settings/fall_damage", json!(false)),
            ("let me fly", "/settings/fly", json!(true)),
            ("I want to fly", "/settings/fly", json!(true)),
            ("fly mode", "/settings/fly", json!(true)),
            ("fly faster", "/settings/fly_speed", json!(1.5)),
            ("ghost mode", "/settings/ghost", json!(true)),
            ("let me walk through walls", "/settings/ghost", json!(true)),
            ("noclip", "/settings/ghost", json!(true)),
            (
                "the goal is to collect ten artifacts",
                "/rules/goal",
                json!("artifacts"),
            ),
            (
                "win by killing twenty spiders",
                "/rules/kind",
                json!("spider"),
            ),
            ("survive for five minutes", "/rules/count", json!(5)),
            (
                "I win when I reach 200 meters",
                "/rules/goal",
                json!("height"),
            ),
            (
                "a time limit of three minutes",
                "/rules/time_limit",
                json!(3),
            ),
            ("three lives", "/rules/lives", json!(3)),
            ("one life", "/rules/lives", json!(1)),
            ("permadeath", "/rules/lives", json!(1)),
            ("the game starts at midnight", "/rules/start_hour", json!(0)),
            ("start with 50 health", "/rules/start_health", json!(0.5)),
        ] {
            assert_eq!(at(line, place), want, "{line}");
        }
        for (first, back) in [
            ("make me a giant", "normal size"),
            ("let me fly", "stop flying"),
            ("let me fly", "land"),
            ("ghost mode", "ghost mode off"),
            ("double jump", "single jump"),
            ("no fall damage", "fall damage on"),
            ("the goal is to collect ten artifacts", "no goal"),
            ("a time limit of three minutes", "no time limit"),
            ("three lives", "endless lives"),
        ] {
            let (doc, _) = after(&[first, back]);
            assert_eq!(doc, json!({"version": 1}), "{first}, {back}");
        }
        let act = |line: &str| {
            let (_, acts) = after(&[line]);
            assert_eq!(acts.len(), 1, "{line}: {acts:?}");
            acts[0].clone()
        };
        for (line, place) in [
            ("teleport me there", Place::There),
            ("take me to the roof", Place::Roof),
            ("put me on top of that building", Place::Roof),
            ("take me to the highest tower", Place::Highest),
            ("take me down to the street", Place::Street),
            ("take me to a pit", Place::Pit(false)),
            ("take me to the bottom of a pit", Place::Pit(true)),
            ("take me to the nearest artifact", Place::Artifact),
            (
                "move me 100 meters north",
                Place::Move(Vec3::new(0.0, 0.0, -100.0)),
            ),
            ("lift me 50 meters", Place::Move(Vec3::new(0.0, 50.0, 0.0))),
            ("take me home", Place::Home),
            ("back to the start", Place::Home),
        ] {
            assert_eq!(act(line), Action::Teleport(place), "{line}");
        }
        for (line, thing, count, side) in [
            (
                "spawn three enemy players",
                Thing::Players,
                3,
                Some(Side::Enemy),
            ),
            (
                "bring two friendly soldiers",
                Thing::Players,
                2,
                Some(Side::Friend),
            ),
            ("spawn a stranger", Thing::Strangers, 1, None),
            ("spawn ten cars", Thing::Cars, 10, None),
            ("drop five artifacts here", Thing::Artifacts, 5, None),
            ("drop three light sticks", Thing::Sticks, 3, None),
        ] {
            assert_eq!(act(line), Action::Call { thing, count, side }, "{line}");
        }
        assert_eq!(act("remove all cars"), Action::Clear(Thing::Cars));
        assert_eq!(act("remove the strangers"), Action::Clear(Thing::Strangers));
        assert_eq!(act("kill all players"), Action::Clear(Thing::Players));
        assert_eq!(act("restart the round"), Action::RestartRound);
        assert_eq!(act("start over"), Action::RestartRound);
        // "New game" stays the reset of everything.
        let t = Tuning::default();
        assert_eq!(
            read("new game", &t).commands,
            vec![Command::Game(GameOp::New)]
        );
        assert_eq!(
            read("start a new game", &t).commands,
            vec![Command::Game(GameOp::New)]
        );
    }

    /// The wordings a review of the world and the player found read wrongly or not at all.
    #[test]
    fn world_wordings_after_review() {
        for (line, place, want) in [
            ("no clip", "/settings/ghost", json!(true)),
            ("let me jump twice", "/settings/jumps", json!(2)),
            ("let me jump three times", "/settings/jumps", json!(3)),
            (
                "field of view one hundred and ten",
                "/settings/field_of_view",
                json!(110),
            ),
            ("remove the clouds", "/settings/clouds", json!(0)),
            (
                "cars dont stop for me",
                "/settings/reckless_cars",
                json!(true),
            ),
            ("hunter mode", "/world/director", json!("hunters")),
            (
                "make the dogs stalk me",
                "/world/director",
                json!("stalkers"),
            ),
            ("lull", "/world/director", json!("lull")),
            ("shrink me", "/settings/player_size", json!(0.6666667)),
            (
                "give me a thousand health",
                "/settings/max_health",
                json!(10),
            ),
            (
                "give the other players more health",
                "/settings/rival_health",
                json!(1.5),
            ),
            (
                "give the strangers more health",
                "/settings/stranger_health",
                json!(1.5),
            ),
        ] {
            assert_eq!(at(line, place), want, "{line}");
        }
        // Another's health is never the player's.
        for line in [
            "give the other players more health",
            "give the strangers more health",
        ] {
            let (doc, _) = after(&[line]);
            assert!(
                doc.pointer("/settings/max_health").is_none(),
                "{line}: {doc}"
            );
        }
        // "No clip" takes no weapon's magazine.
        let (doc, _) = after(&["no clip"]);
        assert!(doc.pointer("/weapons").is_none(), "{doc}");
        // The weather's strength, never the snow palette.
        for (first, then) in [
            ("let it snow", "make the snow heavier"),
            ("make it rain", "make the rain stronger"),
        ] {
            let (doc, _) = after(&[first, then]);
            assert!(doc.pointer("/city").is_none(), "{then}: {doc}");
            assert!(
                doc.pointer("/weather/strength")
                    .and_then(Value::as_f64)
                    .is_some_and(|s| s > 1.0),
                "{then}: {doc}"
            );
        }
        // A distance in a compass direction.
        let (_, acts) = after(&["go 20 meters west"]);
        assert_eq!(
            acts,
            vec![Action::Teleport(Place::Move(Vec3::new(-20.0, 0.0, 0.0)))]
        );
        // What the weather is like is a remark.
        let t = Tuning::default();
        for line in [
            "its snowing",
            "it's raining",
            "it rains too much",
            "the weather is nice",
        ] {
            let r = read(line, &t);
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
    }

    /// Old wordings keep their meaning; questions and remarks change nothing; a part is read for its own
    /// thing.
    #[test]
    fn world_words_keep_old_meanings() {
        let t = Tuning::default();
        assert!(matches!(
            read("rain meteors", &t).commands.as_slice(),
            [Command::Act(Action::Meteors { .. })]
        ));
        assert!(matches!(
            read("a meteor storm", &t).commands.as_slice(),
            [Command::Act(Action::Meteors { .. })]
        ));
        // Something else falling is no weather, but rain said harder or now is.
        for line in ["make it rain marbles", "let it snow frogs"] {
            let r = read(line, &t);
            assert!(!r.whole && r.commands.is_empty(), "{line}: {r:?}");
        }
        for line in ["make it rain harder", "let it snow now please"] {
            assert!(read(line, &t).whole, "{line}");
        }
        for line in ["snow city", "snow world"] {
            let (doc, _) = after(&[line]);
            assert!(
                doc.pointer("/city/sky").is_some() && doc.pointer("/weather").is_none(),
                "{doc}"
            );
        }
        assert_eq!(
            read("make the dogs faster", &t).commands,
            vec![Command::Tune(Knob::DogSpeed, Change::Mul(1.5))]
        );
        assert_eq!(
            read("more strangers", &t).commands,
            vec![Command::Tune(Knob::Strangers, Change::Mul(1.5))]
        );
        assert_eq!(
            read("give me 5 artifacts", &t).commands,
            vec![Command::GiveArtifacts(5)]
        );
        assert!(matches!(
            read("give me more glow sticks", &t).commands.as_slice(),
            [Command::Tune(Knob::Sticks, _)]
        ));
        assert!(matches!(
            read("make it night", &t).commands.as_slice(),
            [Command::Time("night", _)]
        ));
        assert!(matches!(
            read("jump twice as high", &t).commands.as_slice(),
            [Command::Tune(Knob::Jump, _)]
        ));
        assert_eq!(
            at("make the dogs fly", "/creatures/kinds/0/hover"),
            json!(2)
        );
        assert!(matches!(
            read("make the buildings bigger", &t).commands.as_slice(),
            [Command::Patch(d)] if d.pointer("/city/form/footprint").is_some()
        ));
        assert_eq!(at("red dogs", "/creatures/kinds/0/color"), json!("red"));
        assert_eq!(at("make the sky green", "/city/sky/day"), json!("green"));
        assert_eq!(
            at("make the clouds pink", "/city/sky/clouds"),
            json!("pink")
        );
        for line in [
            "is it raining?",
            "how do I fly?",
            "why are the cars red?",
            "can I teleport?",
            "what is my goal?",
            "the cars are too fast",
            "the rain is too heavy",
            "there are too many clouds",
            "the strangers are bigger than the dogs",
            "don't make it rain",
            "never let me fly",
        ] {
            let r = read(line, &t);
            assert!(r.commands.is_empty(), "{line}: {r:?}");
        }
        assert!(asks_goal("what is my goal?") && asks_goal("how do I win?"));
        assert!(!asks_goal("the goal is to collect ten artifacts"));
        // A remark, then the wish.
        assert_eq!(
            at(
                "the cars are too fast, make them slower",
                "/settings/car_speed"
            ),
            json!(0.6666667)
        );
        // Each part its own thing.
        let (doc, _) = after(&["make the cars red and the strangers giant"]);
        assert_eq!(doc.pointer("/world/car_colors"), Some(&json!(["red"])));
        assert_eq!(doc.pointer("/settings/stranger_size"), Some(&json!(2)));
        let (doc, _) = after(&["make the dogs faster and the cars slower"]);
        assert_eq!(doc.pointer("/settings/creature_speed"), Some(&json!(1.5)));
        assert_eq!(doc.pointer("/settings/car_speed"), Some(&json!(0.6666667)));
        let (doc, _) = after(&["make the cars faster and bigger"]);
        assert_eq!(doc.pointer("/settings/car_speed"), Some(&json!(1.5)));
        assert_eq!(doc.pointer("/settings/car_size"), Some(&json!(1.5)));
        let (doc, _) = after(&["red trucks and heavy rain"]);
        assert_eq!(doc.pointer("/settings/car_size"), Some(&json!(3)));
        assert_eq!(doc.pointer("/weather/strength"), Some(&json!(2.5)));
        // Words the rules do not read are named, and the part with them is not carried out when a negation
        // is left.
        let r = read("make the cars dance", &t);
        assert!(!r.whole && r.rest.contains(&"dance".to_string()), "{r:?}");
    }

    /// Confirmations come from what the patch did, in plain words.
    #[test]
    fn world_confirmations() {
        let said = |lines: &[&str]| {
            let mut d = Design::default();
            let mut out = String::new();
            for line in lines {
                let r = read(line, &d.tuning);
                for c in &r.commands {
                    out = match c {
                        Command::Patch(doc) => game::apply(doc, &mut d.parts()).confirm(),
                        other => confirm(other, 0.0),
                    };
                }
            }
            out
        };
        assert_eq!(said(&["make it rain"]), "Done. It is raining.");
        assert_eq!(
            said(&["red and yellow trucks"]),
            "Done. The cars are trucks now, in red and yellow."
        );
        assert_eq!(
            said(&["make me three times bigger"]),
            "Done. You are 3 times your size."
        );
        assert_eq!(
            said(&["let me fly"]),
            "Done. You can fly: Space up, Ctrl down."
        );
        assert_eq!(
            said(&["the goal is to collect ten artifacts"]),
            "Done. The goal: collect 10 artifacts."
        );
        assert_eq!(said(&["three lives"]), "Done. Three lives.");
        assert_eq!(said(&["restart the round"]), "Done. A new round starts.");
        assert_eq!(
            said(&["rain", "rain"]),
            "Nothing to change: it is already so."
        );
        assert_eq!(
            said(&["make me ten times bigger"]),
            "Done. You are 4 times your size (the highest it goes)."
        );
    }

    /// The words the watch names are those the player typed.
    #[test]
    fn unread_words_as_typed() {
        let rest: Vec<String> = ["dance", "25", "do", "not"].map(String::from).to_vec();
        assert_eq!(
            as_typed("Make the cars Dance twenty five times, don't", &rest),
            ["Dance", "twenty five", "don't"]
        );
    }

    /// The agent's answers about the world, the player and the rules, realistic and sloppy; the prompt carries
    /// the player's actions only for a wish about them and stays short.
    #[test]
    fn agent_world_answers() {
        let (cmds, say) = agent_reply(
            r#"Sure! {"set": {"car_size": 3, "fly": true}, "weather": {"kind": "rain", "strength": 2},
               "world": {"car_colors": ["red", "yellow"]}, "rules": {"goal": "artifacts", "count": 2, "lives": 3},
               "do": [{"teleport": "roof"}, {"spawn": {"what": "players", "count": 3, "side": "enemy"}},
               {"clear": "cars"}, "restart_round"], "say": "Here you go."}"#,
        );
        assert_eq!(say.as_deref(), Some("Here you go."));
        let mut d = Design::default();
        carry_on(&cmds, &mut d.parts());
        let doc = game::document(&d.parts(), false);
        assert_eq!(doc.pointer("/settings/car_size"), Some(&json!(3)));
        assert_eq!(doc.pointer("/weather/kind"), Some(&json!("rain")));
        assert_eq!(doc.pointer("/rules/lives"), Some(&json!(3)));
        let acts: Vec<&Action> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::Act(a) => Some(a),
                _ => None,
            })
            .collect();
        assert_eq!(
            acts,
            [
                &Action::Teleport(Place::Roof),
                &Action::Call {
                    thing: Thing::Players,
                    count: 3,
                    side: Some(Side::Enemy)
                },
                &Action::Clear(Thing::Cars),
                &Action::RestartRound,
            ]
        );
        // Sloppy: one action alone, words for numbers, a kind of weather as a word.
        let (cmds, _) = agent_reply(
            r#"{"weather": "thunderstorm", "do": {"teleport": {"north": "100"}}, "rules": {"goal": {"survive": 5}}}"#,
        );
        let mut d = Design::default();
        carry_on(&cmds, &mut d.parts());
        let doc = game::document(&d.parts(), false);
        assert_eq!(doc.pointer("/weather/kind"), Some(&json!("storm")));
        assert_eq!(doc.pointer("/rules/goal"), Some(&json!("survive")));
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::Act(Action::Teleport(Place::Move(v))) if v.z == -100.0
        )));
        // The prompt: the actions only for a wish about them, under 9800 characters.
        let d = Design::default();
        let mut d = d;
        let games = Games::at(std::env::temp_dir().join("ggtestbim-no-games"));
        for wish in [
            "red trucks and heavy rain",
            "let me fly and take me to the roof",
            "spawn three enemy players",
            "the goal is to collect ten artifacts, three lives",
            "make me a giant and hide the radar",
        ] {
            let prompt = agent_prompt(&d.parts(), &games, wish);
            println!("agent prompt for \"{wish}\": {} characters", prompt.len());
            assert!(prompt.len() < 9800, "{wish}: {} characters", prompt.len());
        }
        let action = "{\"teleport\": \"there|roof";
        assert!(agent_prompt(&d.parts(), &games, "take me to the roof").contains(action));
        assert!(agent_prompt(&d.parts(), &games, "spawn three enemy players").contains(action));
        for wish in ["make them spiders", "red buildings", "blow that up"] {
            let prompt = agent_prompt(&d.parts(), &games, wish);
            assert!(!prompt.contains(action), "{wish}");
        }
    }

    /// Prints the readings of the lines in the file `GGTESTBIM_PROBE` names (a work aid, never in the gates).
    #[test]
    #[ignore]
    fn probe() {
        let Ok(path) = std::env::var("GGTESTBIM_PROBE") else {
            return;
        };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let t = Tuning::default();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Some(wish) = line.strip_prefix("prompt: ") {
                let mut d = crate::game::Design::default();
                let games = Games::at(std::env::temp_dir().join("ggtestbim-no-games"));
                println!("{}", agent_prompt(&d.parts(), &games, wish));
                continue;
            }
            let r = read(line, &t);
            println!("{line} => whole {} rest {:?}", r.whole, r.rest);
            for c in &r.commands {
                println!("    {c:?}");
            }
        }
    }
}
