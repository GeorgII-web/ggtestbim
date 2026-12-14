//! The game as one JSON document: everything the player changed, by section. `settings` holds every
//! `tuning::Knob` by its id, `params` every fine parameter of `params::DEFS` by its id, `trees` the crown colour
//! and whether the trees hold still, `creatures` the kinds of creatures (a list by name: each kind's base
//! preset, size, share, factors, every number of its body, its colours, its side) and `pet_kind` the kind the
//! pets are (`creatures_look`, the one species and its colours of older documents, still loads); `sides` the
//! strangers' side, and in a patch the side of every kind, of the other players (the two share knobs) and the
//! switches `friendly_fire` and `provoke` (knobs, written in `settings`); `city` the city's look (`look`:
//! colours, textures, glow and shine of the surfaces, the sky and its light; a `palette` in a patch first);
//! `world` the colours of the cars, strangers, flashlight, light sticks and artifacts and the dogs' director
//! style (`world`); `weather` its kind and strength (`weather`).
//! `document` writes it (every value, or only what differs from the design), `apply` patches the game with one
//! and tells in a `Report` what changed and what it skipped, `reset` goes back to the design. A patch changes
//! only the keys it has; an unknown key or a bad value is skipped and named, never a panic; numbers are kept in
//! their ranges; colours are a name of `commands::COLORS`, "#rrggbb" or "natural".
//! A part of the game is a `Section` (its JSON, patch, reset and text for the AI agent). A new part: its state
//! in `GameState` and `Parts`, its `Section`, and its line in `SECTIONS`. Numbers are listed as `Field` rows
//! (id, range, design value, meaning, getter, setter); the `fields_*` functions make the JSON, the patch, the
//! reset and the agent text from the rows, so a new number is one row.
//! `Games` keeps the saved games: one `<slug>.json` per game in `%LOCALAPPDATA%\ggtestbim\games` (else `games`
//! next to the working directory; `GGTESTBIM_GAMES` names another folder; a scripted run has its own,
//! `script::games_dir`), holding only what differs from the design, plus the spoken name. `last.txt` remembers
//! the game saved or loaded last: it comes back at the next start, and "new game" forgets it. Names are found
//! forgivingly (`closest`: case, punctuation, "the", small slips). `run` carries out a `GameOp` (save, load,
//! delete, list, new) and words the watch's answer.
//! `GameState` bundles everything a command may change for the systems that carry commands out.

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::artifacts::Found;
use crate::commands::{
    GameOp, agent_color, agent_number, capital, color_names, color_text, count_word,
};
use crate::creatures::{self, Body, BodyField, Kind, KindField, Species};
use crate::daylight::DayTime;
use crate::level::TreeLook;
use crate::params;
use crate::targets::{Side, Sides};
use crate::tuning::{Knob, Tuning, Unit};

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Games::open())
            .add_systems(Startup, load_last);
    }
}

/// The version of the document's format.
const VERSION: u32 = 1;

/// Keys of the document that are no sections.
const META: [&str; 2] = ["version", "name"];

/// A folder for the game's own files: `%LOCALAPPDATA%\ggtestbim\<name>`, else `<name>` next to the working
/// directory.
pub(crate) fn data_dir(name: &str) -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(
        || PathBuf::from(name),
        |d| PathBuf::from(d).join("ggtestbim").join(name),
    )
}

/// The state the game document describes, borrowed to read and to change it.
pub(crate) struct Parts<'a> {
    pub(crate) tuning: &'a mut Tuning,
    pub(crate) look: &'a mut TreeLook,
}

/// Everything a command may change, as one system parameter. A new resource that commands change: a field
/// here (and in `Parts`, `split` and `read` when the game document describes it).
#[derive(SystemParam)]
pub(crate) struct GameState<'w> {
    pub(crate) tuning: ResMut<'w, Tuning>,
    pub(crate) look: ResMut<'w, TreeLook>,
    pub(crate) day: ResMut<'w, DayTime>,
    pub(crate) found: ResMut<'w, Found>,
    pub(crate) games: ResMut<'w, Games>,
    /// What a command orders of the creatures now (`Command::Act`): no part of the document.
    pub(crate) orders: ResMut<'w, crate::dogs::Orders>,
    /// The player's call for the friends (`Command::Act(Action::Rally)`): no part of the document.
    pub(crate) rally: ResMut<'w, crate::targets::Rally>,
    /// What a command sets going in the city (blasts, demolitions, earthquakes, meteors, a rebuild) and the
    /// world it aims at: no part of the document, damage is never saved.
    pub(crate) havoc: ResMut<'w, crate::destruction::Havoc>,
    pub(crate) level: Res<'w, crate::level::Level>,
    /// Things called or cleared now (`Command::Act(Action::Call | Action::Clear)`), and where the
    /// artifacts lie (a teleport): no part of the document.
    pub(crate) calls: ResMut<'w, crate::calls::Calls>,
    /// The round of the game's rules (`Action::RestartRound`): progress is never saved.
    pub(crate) round: ResMut<'w, crate::rules::Round>,
    /// Whether the flashlight is on (`Action::Flashlight`): no part of the document, as the F key.
    pub(crate) flashlight: ResMut<'w, crate::flashlight::Flashlight>,
}

impl GameState<'_> {
    /// The parts the document describes and the saved games. Taking them flags the resources as changed, so
    /// take them for a command, not every frame.
    pub(crate) fn split(&mut self) -> (Parts<'_>, &mut Games) {
        (
            Parts {
                tuning: &mut self.tuning,
                look: &mut self.look,
            },
            &mut self.games,
        )
    }

    /// The same parts and the saved games to look at only: nothing is flagged as changed, so a check may
    /// take them every frame (a scripted run's `expect-doc`).
    pub(crate) fn read(&mut self) -> (Parts<'_>, &Games) {
        (
            Parts {
                tuning: self.tuning.bypass_change_detection(),
                look: self.look.bypass_change_detection(),
            },
            &self.games,
        )
    }

    /// Patches the game with a document and marks unsaved changes.
    pub(crate) fn patch(&mut self, doc: &Value) -> Report {
        let (mut parts, games) = self.split();
        let mut report = apply(doc, &mut parts);
        touch(&parts, games);
        self.turn_called(doc, &mut report);
        report
    }

    /// The living creatures called with a side of their own ("spawn three friendly bears") take their kind's
    /// side when a patch puts that kind (or all creatures) on a side: whatever was set before, "make the
    /// bears hostile" makes the living bears enemies. Told when the kind itself was so already.
    fn turn_called(&mut self, doc: &Value, report: &mut Report) {
        let Some(map) = doc.as_object() else {
            return;
        };
        let all = all_sides(map);
        let named = kind_sides(map);
        for kind in self.tuning.kinds() {
            let one = std::slice::from_ref(kind);
            let meant = all || named.iter().any(|n| creatures::named(one, &n.0).is_some());
            let other = self
                .orders
                .called_sides(&kind.name)
                .iter()
                .any(|s| kind.sides.share(*s) < 0.999);
            if !meant || !other {
                continue;
            }
            self.orders.turn(&kind.name);
            let plural = kind.plural();
            let told = report.changed.iter().any(|c| {
                c.starts_with(&format!("the {plural} "))
                    || c.starts_with("everyone")
                    || c.starts_with("the creatures ")
                    || c.starts_with("the other creatures ")
            });
            if !told {
                report.changed.push(side_words(&plural, kind.sides));
            }
        }
    }

    /// Carries out a game operation; the watch's answer.
    pub(crate) fn run(&mut self, op: &GameOp) -> String {
        let (mut parts, games) = self.split();
        let said = run(op, &mut parts, games);
        // A loaded game with rules of its own starts its round, also when they equal the rules before.
        if matches!(op, GameOp::Load(_)) && self.tuning.rules != crate::rules::GameRules::default()
        {
            self.round.start_over();
        }
        said
    }

    /// Everything back to the design (the game keeps its name).
    pub(crate) fn reset(&mut self) {
        let (mut parts, _) = self.split();
        reset(&mut parts);
    }

    /// The game as it is now, to bring back by undo (flags nothing as changed).
    pub(crate) fn snapshot(&mut self) -> Snap {
        let (parts, games) = self.read();
        games.snapshot(&parts)
    }

    /// Remembers a line carried out for undo (`Games::record`).
    pub(crate) fn record(&mut self, before: Snap, acted: bool) {
        let parts = Parts {
            tuning: self.tuning.bypass_change_detection(),
            look: self.look.bypass_change_detection(),
        };
        self.games
            .bypass_change_detection()
            .record(before, &parts, acted);
    }

    /// Marks the game as changed when it differs from what was saved or loaded last.
    pub(crate) fn touch(&mut self) {
        let (parts, games) = self.split();
        touch(&parts, games);
    }
}

/// What a patch did.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Report {
    /// What changed, in plain words ("gravity is 0.5 times normal").
    pub(crate) changed: Vec<String>,
    /// What was skipped, and why ("unknown setting bogus").
    pub(crate) skipped: Vec<String>,
    /// Values asked for that were so already.
    pub(crate) same: usize,
}

impl Report {
    /// The watch's answer to a patch: what changed, what was skipped, or why nothing happened; a change that
    /// rebuilds the city ends with "The city is being rebuilt." as a sentence of its own.
    pub(crate) fn confirm(&self) -> String {
        let mut changed: Vec<String> = Vec::new();
        for c in self.changed.iter().filter(|c| *c != REBUILT) {
            // "the cars are trucks now" and "the cars are red and yellow in turn": "the cars are trucks
            // now, in red and yellow".
            const CARS: &str = "the cars are ";
            if let (Some(last), Some(paint)) = (changed.last_mut(), c.strip_prefix(CARS))
                && last.starts_with(CARS)
                && last.ends_with(" now")
            {
                last.push_str(&format!(", in {}", paint.trim_end_matches(" in turn")));
                continue;
            }
            changed.push(c.clone());
        }
        let rebuilt = if self.changed.iter().any(|c| c == REBUILT) {
            format!(" {}.", capital(REBUILT))
        } else {
            String::new()
        };
        let skipped = self.skipped.join("; ");
        if !changed.is_empty() {
            let tail = if skipped.is_empty() {
                String::new()
            } else {
                format!(" I skipped: {skipped}.")
            };
            format!("Done. {}.{rebuilt}{tail}", capital(&listed(&changed, 6)))
        } else if !skipped.is_empty() {
            format!("I could not change that: {skipped}.")
        } else if self.same > 0 {
            "Nothing to change: it is already so.".into()
        } else {
            "Nothing to change.".into()
        }
    }
}

/// What a patch adds to its report when it changed the city's form or a building setting: the loaded world
/// is generated anew (`level::rebuild_city`).
pub(crate) const REBUILT: &str = "the city is being rebuilt";
/// What an undo of a line that damaged the city adds: the damage is no part of the game, undo leaves it.
pub(crate) const DAMAGE_STAYS: &str = "The damage in the city stays; say rebuild the city.";
/// What an undo of a line that rebuilt the city says: the rebuild happened in the world, the damage it
/// repaired does not come back.
pub(crate) const REBUILD_STAYS: &str = "The city was rebuilt in the world, that cannot be undone: the damage it repaired does not come back.";

/// The first `n` of a list in words, and how many more there are.
pub(crate) fn listed(list: &[String], n: usize) -> String {
    let shown = list[..list.len().min(n)].join(", ");
    if list.len() > n {
        format!("{shown} and {} more", list.len() - n)
    } else {
        shown
    }
}

/// One part of the game document.
pub(crate) trait Section {
    /// Its key in the document.
    fn key(&self) -> &'static str;
    /// Its JSON: every value (`full`), else only what differs from the design (null when nothing does).
    fn to_json(&self, p: &Parts, full: bool) -> Value;
    /// Changes what the patch names; what changed and what was skipped goes into the report.
    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report);
    /// Back to the design.
    fn reset(&self, p: &mut Parts);
    /// Its text for the AI agent's prompt: every field with its current value, meaning and range (the wish
    /// `line` picks the fields when there are too many).
    fn schema(&self, p: &Parts, line: &str) -> String;
}

/// The sections, in the document's order. A new part of the game: its `Section` and one line here.
const SECTIONS: [&dyn Section; 14] = [
    &Settings,
    &Params,
    &Trees,
    &CreaturesLook,
    &Creatures,
    &PetKind,
    &SidesPart,
    &crate::look::CitySection,
    &crate::arsenal::Weapons,
    &crate::arsenal::Equipped,
    &crate::arsenal::RivalWeapon,
    &crate::world::WorldSection,
    &crate::weather::WeatherSection,
    &crate::rules::RulesSection,
];

/// Whether a key is a section of the game document.
pub(crate) fn is_section(key: &str) -> bool {
    SECTIONS.iter().any(|s| s.key() == key)
}

/// The game document: its version and the sections; every value (`full`, for the AI agent and checks), else
/// only what differs from the design (for saving).
pub(crate) fn document(p: &Parts, full: bool) -> Value {
    let mut doc = Map::new();
    doc.insert("version".into(), VERSION.into());
    for s in SECTIONS {
        let v = s.to_json(p, full);
        if !v.is_null() {
            doc.insert(s.key().into(), v);
        }
    }
    Value::Object(doc)
}

/// Patches the game with a document: only the keys it has change; unknown keys and bad values are skipped
/// and reported, numbers kept in their ranges.
pub(crate) fn apply(doc: &Value, p: &mut Parts) -> Report {
    let mut report = Report::default();
    let Some(map) = doc.as_object() else {
        report
            .skipped
            .push(format!("{} is not a game document", brief(doc)));
        return report;
    };
    let city = crate::level::City::of(p.tuning);
    for s in SECTIONS {
        if let Some(v) = map.get(s.key()) {
            s.patch(p, v, &mut report);
        }
    }
    if crate::level::City::of(p.tuning) != city {
        report.changed.push(REBUILT.into());
    }
    for key in map.keys() {
        if !META.contains(&key.as_str()) && !is_section(key) {
            report.skipped.push(format!("unknown part {key}"));
        }
    }
    // A side given to a kind by name wins over the side of all creatures in the same patch ("the wolves
    // fight for me, everyone else leaves me alone").
    let own = kind_sides(map);
    if all_sides(map) && !own.is_empty() {
        let mut kinds = p.tuning.kinds().to_vec();
        for (name, sides) in own {
            if let Some(i) = creatures::named(&kinds, &name) {
                kinds[i].sides = sides;
            }
        }
        p.tuning.set_kinds(kinds);
        for line in &mut report.changed {
            if let Some(rest) = line.strip_prefix("the creatures ") {
                *line = format!("the other creatures {rest}");
            } else if let Some(rest) = line.strip_prefix("everyone is ") {
                *line = format!("everyone else is {rest}");
            }
        }
    }
    report
}

/// The kinds a patch gives a side by name, with that side: `{"creatures": [{"name": "wolf", "side":
/// "friend"}]}` (also one kind, or `{"kinds": [...]}`).
fn kind_sides(doc: &Map<String, Value>) -> Vec<(String, Sides)> {
    let items: Vec<&Value> = match doc.get("creatures") {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(map)) => match map.get("kinds").or_else(|| map.get("list")) {
            Some(Value::Array(items)) => items.iter().collect(),
            Some(one) => vec![one],
            None => vec![&doc["creatures"]],
        },
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str().and_then(creatures::clean_name)?;
            Some((name, Sides::from_json(item.get("side")?)?))
        })
        .collect()
}

/// Whether a patch puts all creatures on a side (`sides.creatures`, or everyone).
fn all_sides(doc: &Map<String, Value>) -> bool {
    doc.get("sides")
        .and_then(Value::as_object)
        .is_some_and(|s| {
            ["creatures", "everyone", "everybody", "all"]
                .iter()
                .any(|k| s.contains_key(*k))
        })
}

/// Everything the document describes back to the design.
pub(crate) fn reset(p: &mut Parts) {
    for s in SECTIONS {
        s.reset(p);
    }
}

/// The sections as text for the AI agent's prompt.
pub(crate) fn schema(p: &Parts, line: &str) -> String {
    SECTIONS.iter().map(|s| s.schema(p, line)).collect()
}

/// How a field's number reads in the document and in words.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Form {
    /// A plain number.
    Number,
    /// A whole number.
    Whole,
    /// On or off: true / false in the document.
    Switch,
    /// Times the designed value (1 = as designed).
    Factor,
    /// A share 0..1.
    Share,
}

/// One number of a section's state `T`. The row drives the section's JSON, patch, reset and agent text.
pub(crate) struct Field<T> {
    pub(crate) id: &'static str,
    /// Words for the watch's answer ("your jump height").
    pub(crate) label: Cow<'static, str>,
    /// What it does, for the AI agent.
    pub(crate) meaning: &'static str,
    pub(crate) form: Form,
    pub(crate) lo: f32,
    pub(crate) hi: f32,
    /// The value as designed.
    pub(crate) default: f32,
    /// Which one of its table this is (a knob's or a parameter's index), handed to `get` and `set`.
    pub(crate) tag: usize,
    pub(crate) get: fn(&T, usize) -> f32,
    pub(crate) set: fn(&mut T, usize, f32),
}

impl<T> Field<T> {
    /// A value of the field as JSON.
    pub(crate) fn json(&self, v: f32) -> Value {
        match self.form {
            Form::Switch => Value::Bool(v > 0.5),
            _ => num(v),
        }
    }

    /// A value of the field in words ("gravity is 0.5 times normal").
    fn words(&self, v: f32) -> String {
        if let Some(said) = own_words(self.id, v) {
            return said;
        }
        let label = &self.label;
        match self.form {
            Form::Switch => format!("{label} is {}", if v > 0.5 { "on" } else { "off" }),
            Form::Share => format!("{label} is {:.0} percent", v * 100.0),
            Form::Factor if v == 0.0 => format!("{label} is zero"),
            Form::Factor => format!("{label} is {} times normal", plain(v)),
            Form::Whole | Form::Number => format!("{label} is {}", plain(v)),
        }
    }

    /// Its line for the AI agent: name, current value, meaning, range.
    fn line(&self, v: f32) -> String {
        let (lo, hi) = (self.lo, self.hi);
        let (value, range) = match self.form {
            Form::Switch => ((v > 0.5).to_string(), "true or false".to_string()),
            Form::Factor => (plain(v), format!("factor {lo}-{hi}")),
            _ => (plain(v), format!("{lo} to {hi}, normal {}", self.default)),
        };
        format!("{} = {value}: {}; {range}\n", self.id, self.meaning)
    }
}

/// The words of a value that a field's label alone says badly: the player's body, flying, the cars, the
/// sound, the screen, lives ("you are 3 times your size", "you can fly: Space up, Ctrl down", "the cars are
/// trucks now", "three lives"). None: the field's own words.
fn own_words(id: &str, v: f32) -> Option<String> {
    let on = v > 0.5;
    let shown = |what: &str| {
        Some(if on {
            format!("{what} shows again")
        } else {
            format!("{what} is hidden")
        })
    };
    Some(match id {
        "player_size" if v == 1.0 => "you have your normal size again".into(),
        "player_size" => format!("you are {} times your size", plain(v)),
        "max_health" => format!("your health goes up to {}", plain((v * 100.0).round())),
        "jumps" if v <= 1.0 => "you jump once again, no jumps in the air".into(),
        "jumps" => format!("you can jump {} times before you land", plain(v)),
        "fall_damage" if on => "falls hurt you again".into(),
        "fall_damage" => "falls do not hurt you now".into(),
        "fly" if on => "you can fly: Space up, Ctrl down".into(),
        "fly" => "you walk again".into(),
        "ghost" if on => "you pass through walls now and fly: Space up, Ctrl down".into(),
        "ghost" => "walls stop you again".into(),
        "fly_speed" if v == 1.0 => "you fly at your normal speed".into(),
        "fly_speed" => format!("you fly {} times as fast", plain(v)),
        "walk_speed" if v == 1.0 => "you walk at your normal speed".into(),
        "walk_speed" => format!("you walk {} times as fast", plain(v)),
        "cars" if v == 0.0 => "there are no cars now".into(),
        "cars" if v == 1.0 => "there are as many cars as designed".into(),
        "cars" => format!("there are {} times the cars", plain(v)),
        "car_size" if v >= 2.5 => "the cars are trucks now".into(),
        "car_size" if v == 1.0 => "the cars have their normal size".into(),
        "car_size" => format!("the cars are {} times their size", plain(v)),
        "car_speed" if v == 1.0 => "the cars drive at their normal speed".into(),
        "car_speed" => format!("the cars drive {} times as fast", plain(v)),
        "reckless_cars" if on => "the cars do not stop for you now".into(),
        "reckless_cars" => "the cars brake for you again".into(),
        "parked_cars" if on => "the cars stand parked now".into(),
        "parked_cars" => "the cars drive again".into(),
        "clouds" if v == 0.0 => "there are no clouds now".into(),
        "clouds" => format!("there are {} clouds", plain(v)),
        "volume" if v == 0.0 => "the game is silent".into(),
        "volume" => format!("the volume is {} percent", plain((v * 100.0).round())),
        "voice" if on => "the watch talks again".into(),
        "voice" => "the watch shows text only now".into(),
        "radar" => return shown("the radar"),
        "compass" => return shown("the compass"),
        "crosshair" => return shown("the crosshair"),
        "fps_clock" => return shown("the fps and clock corner"),
        "health_bar" => return shown("the health bar"),
        "field_of_view" => format!("the field of view is {} degrees", plain(v)),
        "radar_range" => format!("the radar reaches {} m", plain(v)),
        "light_sticks" => format!("up to {} light sticks may lie at once", plain(v)),
        "artifacts_per_pit" if v == 0.0 => "no artifacts lie in the pits now".into(),
        "artifacts_per_pit" => format!("the pits hold {} times the artifacts", plain(v)),
        "lives" if v == 0.0 => "endless lives".into(),
        "lives" if v == 1.0 => "one life".into(),
        "lives" => format!("{} lives", crate::commands::count_word(v as u32)),
        "start_hour" if v < 0.0 => "a round starts at a random hour".into(),
        "start_hour" if v == 0.0 => "a round starts at midnight".into(),
        "start_hour" if v == 12.0 => "a round starts at noon".into(),
        "start_hour" => {
            let m = (v * 60.0).round() as u32;
            format!("a round starts at {}:{:02}", m / 60, m % 60)
        }
        "time_limit" if v == 0.0 => "no time limit".into(),
        "time_limit" => format!("a time limit of {} minutes", plain(v)),
        _ => return None,
    })
}

/// A number as JSON: a whole one without a fraction, any other as the shortest decimal that reads back the
/// same.
pub(crate) fn num(v: f32) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        return Value::from(v as i64);
    }
    v.to_string()
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map_or(Value::Null, Value::Number)
}

/// A number in words and prompts: two decimals at most, tiny ones in full.
pub(crate) fn plain(v: f32) -> String {
    if v != 0.0 && v.abs() < 0.01 {
        v.to_string()
    } else {
        params::short(v)
    }
}

/// A patch value as short text, for a report.
pub(crate) fn brief(v: &Value) -> String {
    let text = v.to_string();
    if text.chars().count() > 30 {
        format!("{}...", text.chars().take(30).collect::<String>())
    } else {
        text
    }
}

/// A section's JSON from its table: null when nothing differs from the design and not everything is asked for.
pub(crate) fn object(map: Map<String, Value>, full: bool) -> Value {
    if map.is_empty() && !full {
        Value::Null
    } else {
        Value::Object(map)
    }
}

/// The fields of a table as JSON: all of them (`full`), else those that differ from the design.
pub(crate) fn fields_json<T>(rows: &[Field<T>], s: &T, full: bool) -> Map<String, Value> {
    rows.iter()
        .map(|f| (f, (f.get)(s, f.tag)))
        .filter(|(f, v)| full || *v != f.default)
        .map(|(f, v)| (f.id.to_string(), f.json(v)))
        .collect()
}

/// Sets the field `id` of a table from a patch value, kept in its range (a number, true / false, or a
/// number as text); false when the table has no such field.
pub(crate) fn field_patch<T>(
    rows: &[Field<T>],
    s: &mut T,
    id: &str,
    v: &Value,
    report: &mut Report,
) -> bool {
    let Some(f) = rows.iter().find(|f| f.id == id) else {
        return false;
    };
    let Some(want) = agent_number(v) else {
        let kind = if f.form == Form::Switch {
            "true or false"
        } else {
            "a number"
        };
        report
            .skipped
            .push(format!("{id}: {} is not {kind}", brief(v)));
        return true;
    };
    let before = (f.get)(s, f.tag);
    let (kept, limit) = match f.form {
        Form::Switch => (f32::from(u8::from(want > 0.5)), ""),
        _ if want > f.hi => (f.hi, " (the highest it goes)"),
        _ if want < f.lo => (f.lo, " (the lowest it goes)"),
        Form::Whole => (want.round(), ""),
        _ => (want, ""),
    };
    (f.set)(s, f.tag, kept);
    let now = (f.get)(s, f.tag);
    if now != before {
        report.changed.push(format!("{}{limit}", f.words(now)));
    } else if !limit.is_empty() {
        report.skipped.push(format!(
            "{} is already at its limit of {}",
            f.label,
            plain(now)
        ));
    } else {
        report.same += 1;
    }
    true
}

/// Patches a table with an object of ids and values; an id the table does not have is reported as an unknown
/// `noun` ("setting").
pub(crate) fn fields_patch<T>(
    rows: &[Field<T>],
    s: &mut T,
    v: &Value,
    noun: &str,
    report: &mut Report,
) {
    let Some(map) = v.as_object() else {
        report.skipped.push(format!(
            "{noun}s: {} is not a list of names and values",
            brief(v)
        ));
        return;
    };
    for (id, value) in map {
        if !field_patch(rows, s, id, value, report) {
            report.skipped.push(format!("unknown {noun} {id}"));
        }
    }
}

/// Every field of a table back to its designed value.
pub(crate) fn fields_reset<T>(rows: &[Field<T>], s: &mut T) {
    for f in rows {
        (f.set)(s, f.tag, f.default);
    }
}

/// The lines of some fields for the AI agent: name = current value: meaning; range.
pub(crate) fn fields_schema<'a, T: 'a>(rows: impl Iterator<Item = &'a Field<T>>, s: &T) -> String {
    rows.map(|f| f.line((f.get)(s, f.tag))).collect()
}

/// The settings as a table: one row per `Knob`.
fn knob_fields() -> Vec<Field<Tuning>> {
    Knob::ALL
        .iter()
        .map(|k| {
            let (lo, hi) = k.range();
            Field {
                id: k.id(),
                label: Cow::Borrowed(if *k == Knob::Pets {
                    "the number of pets"
                } else {
                    k.label()
                }),
                meaning: k.meaning(),
                form: match k.unit() {
                    Unit::Factor => Form::Factor,
                    Unit::Switch => Form::Switch,
                    Unit::Share => Form::Share,
                    Unit::Count => Form::Whole,
                    Unit::Number => Form::Number,
                },
                lo,
                hi,
                default: k.default_value(),
                tag: *k as usize,
                get: |t: &Tuning, i| t.get(Knob::ALL[i]),
                set: |t: &mut Tuning, i, v| t.set(Knob::ALL[i], v),
            }
        })
        .collect()
}

/// The fine parameters as a table: one row per `params::DEFS` entry (they live in statics, so no state).
fn param_fields() -> Vec<Field<()>> {
    params::DEFS
        .iter()
        .enumerate()
        .map(|(i, d)| Field {
            id: d.id,
            label: Cow::Owned(d.id.replace('_', " ")),
            meaning: d.meaning,
            form: if d.whole { Form::Whole } else { Form::Number },
            lo: d.lo,
            hi: d.hi,
            default: d.default,
            tag: i,
            get: |_: &(), i| params::get(i),
            set: |_: &mut (), i, v| {
                params::set(i, v);
            },
        })
        .collect()
}

/// `settings`: every knob of `Tuning` by its id.
struct Settings;

impl Section for Settings {
    fn key(&self) -> &'static str {
        "settings"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        object(fields_json(&knob_fields(), p.tuning, full), full)
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        fields_patch(&knob_fields(), p.tuning, v, "setting", report);
    }

    fn reset(&self, p: &mut Parts) {
        fields_reset(&knob_fields(), p.tuning);
    }

    fn schema(&self, p: &Parts, line: &str) -> String {
        // The destruction settings only for a wish about destruction, those of the rest of the world only
        // for a wish about it: the prompt stays short.
        let about = crate::tuning::about_destruction(line);
        let world = crate::tuning::about_world(line);
        let me = crate::tuning::about_player(line);
        let wild = crate::tuning::about_wilds(line);
        let rows = knob_fields();
        let shown = rows.iter().filter(|f| {
            let k = Knob::ALL[f.tag];
            (about || !k.destruction())
                && (world || !k.world())
                && (me || !k.player())
                && (wild || k != Knob::Wilds)
        });
        format!(
            "Settings (name = current value: meaning; range; a factor is times the normal value, 1 = \
             normal):\n{}",
            fields_schema(shown, p.tuning)
        )
    }
}

/// `params`: every fine parameter by its id.
struct Params;

impl Section for Params {
    fn key(&self) -> &'static str {
        "params"
    }

    fn to_json(&self, _p: &Parts, full: bool) -> Value {
        object(fields_json(&param_fields(), &(), full), full)
    }

    fn patch(&self, _p: &mut Parts, v: &Value, report: &mut Report) {
        fields_patch(&param_fields(), &mut (), v, "parameter", report);
    }

    fn reset(&self, _p: &mut Parts) {
        params::reset();
    }

    /// Only the parameters the wish may be about (by its words): there are hundreds.
    fn schema(&self, _p: &Parts, line: &str) -> String {
        // A wish about the rules or about the player and the things on call needs few of them.
        let many = if crate::rules::about_rules(line) || crate::commands::names_other_thing(line) {
            8
        } else {
            30
        };
        let fine = params::relevant(line, many);
        if fine.is_empty() {
            return String::new();
        }
        let rows = param_fields();
        format!(
            "Fine parameters (name = current value: meaning; range):\n{}",
            fields_schema(fine.iter().map(|i| &rows[*i]), &())
        )
    }
}

/// `trees`: `color` (the crown colour of every tree, or "natural": leaves, changing at random) and `still`
/// (the trees hold still).
struct Trees;

impl Section for Trees {
    fn key(&self) -> &'static str {
        "trees"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let mut map = Map::new();
        if full || p.look.color.is_some() {
            map.insert("color".into(), color_text(p.look.color).into());
        }
        if full || !p.look.haunted {
            map.insert("still".into(), Value::Bool(!p.look.haunted));
        }
        object(map, full)
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let Some(map) = v.as_object() else {
            report.skipped.push(format!(
                "trees: {} is not a list of names and values",
                brief(v)
            ));
            return;
        };
        for (id, value) in map {
            match id.as_str() {
                "color" => match agent_color(value) {
                    Some(c) if c.map(|c| c.1) == p.look.color => report.same += 1,
                    Some(c) => {
                        p.look.color = c.map(|c| c.1);
                        p.look.dirty = true;
                        report.changed.push(match c {
                            Some(("that colour", _)) => "every tree has that colour".into(),
                            Some((name, _)) => format!("every tree is {name}"),
                            None => "the trees have their natural colours".into(),
                        });
                    }
                    None => report
                        .skipped
                        .push(format!("trees color: {} is not a colour", brief(value))),
                },
                "still" => match agent_number(value) {
                    Some(n) if (n > 0.5) != p.look.haunted => report.same += 1,
                    Some(n) => {
                        p.look.haunted = n <= 0.5;
                        report.changed.push(
                            if n > 0.5 {
                                "the trees hold still"
                            } else {
                                "the trees change again"
                            }
                            .into(),
                        );
                    }
                    None => report.skipped.push(format!(
                        "trees still: {} is not true or false",
                        brief(value)
                    )),
                },
                _ => report.skipped.push(format!("unknown trees field {id}")),
            }
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.look.color = None;
        p.look.haunted = true;
        p.look.dirty = true;
    }

    fn schema(&self, p: &Parts, _line: &str) -> String {
        format!(
            "tree_color = {}: crown colour of every tree; a colour or \"natural\" (leaves, changing at random)\n\
             trees_still = {}: the trees stop changing behind the player's back; true or false\n",
            color_text(p.look.color),
            !p.look.haunted
        )
    }
}

/// `creatures_look`, the creatures' section of older documents: `species`, `creature_color` (fur) and
/// `eye_color` of all creatures. It still loads (the species becomes the one kind, the colours paint every
/// kind) and is never written: `creatures` describes the kinds now.
struct CreaturesLook;

impl Section for CreaturesLook {
    fn key(&self) -> &'static str {
        "creatures_look"
    }

    fn to_json(&self, _p: &Parts, _full: bool) -> Value {
        Value::Null
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let Some(map) = v.as_object() else {
            report.skipped.push(format!(
                "creatures_look: {} is not a list of names and values",
                brief(v)
            ));
            return;
        };
        let t = &mut *p.tuning;
        for (id, value) in map {
            match id.as_str() {
                "species" => match value.as_str().and_then(Species::from_word) {
                    Some(s) if t.kinds().len() == 1 && t.kinds()[0].body.base == s => {
                        report.same += 1;
                    }
                    Some(s) => {
                        t.set_species(s);
                        report
                            .changed
                            .push(format!("the creatures are {}", s.plural()));
                    }
                    None => report.skipped.push(format!(
                        "species: {} is not a creature I know",
                        brief(value)
                    )),
                },
                "creature_color" => match agent_color(value) {
                    Some(c) if t.kinds().iter().all(|k| k.body.color == c.map(|c| c.1)) => {
                        report.same += 1;
                    }
                    Some(c) => {
                        t.paint_creatures(c.map(|c| c.1));
                        report.changed.push(match c {
                            Some(("that colour", _)) => "the creatures have that colour".into(),
                            Some((name, _)) => format!("the creatures are {name}"),
                            None => "the creatures have their natural colours".into(),
                        });
                    }
                    None => report
                        .skipped
                        .push(format!("creature_color: {} is not a colour", brief(value))),
                },
                "eye_color" => match agent_color(value) {
                    Some(c) if t.kinds().iter().all(|k| k.body.eyes == c.map(|c| c.1)) => {
                        report.same += 1;
                    }
                    Some(c) => {
                        t.paint_eyes(c.map(|c| c.1));
                        report.changed.push(match c {
                            Some(("that colour", _)) => "their eyes glow in that colour".into(),
                            Some((name, _)) => format!("their eyes glow {name}"),
                            None => "their eyes glow red again".into(),
                        });
                    }
                    None => report
                        .skipped
                        .push(format!("eye_color: {} is not a colour", brief(value))),
                },
                _ => report
                    .skipped
                    .push(format!("unknown creatures_look field {id}")),
            }
        }
    }

    fn reset(&self, _p: &mut Parts) {}

    fn schema(&self, _p: &Parts, _line: &str) -> String {
        String::new()
    }
}

/// A creature kind's numbers as a table: its own (`creatures::KindField`: size, share, factors, voice) and
/// its body's (`BodyField`), a body field designed as the kind's base preset has it. The words name the
/// kind ("the number of legs of the spiders").
fn kind_fields(kind: &Kind) -> Vec<Field<Kind>> {
    let who = kind.plural();
    let design = Body::preset(kind.body.base);
    let own = KindField::ALL.iter().map(|f| {
        let d = f.def();
        Field {
            id: d.id,
            label: Cow::Owned(format!("{} of the {who}", d.label)),
            meaning: d.meaning,
            form: d.form,
            lo: d.lo,
            hi: d.hi,
            default: d.default,
            tag: *f as usize,
            get: |k: &Kind, i| k.get(KindField::ALL[i]),
            set: |k: &mut Kind, i, v| k.set(KindField::ALL[i], v),
        }
    });
    let body = BodyField::ALL.iter().map(|f| {
        let d = f.def();
        Field {
            id: d.id,
            label: Cow::Owned(format!("{} of the {who}", d.label)),
            meaning: d.meaning,
            form: d.form,
            lo: d.lo,
            hi: d.hi,
            default: design.get(*f),
            tag: *f as usize,
            get: |k: &Kind, i| k.body.get(BodyField::ALL[i]),
            set: |k: &mut Kind, i, v| k.body.set(BodyField::ALL[i], v),
        }
    });
    own.chain(body).collect()
}

/// The colours of a kind in the document: the body's, the second one (legs, snout, horns) and the eyes'.
const KIND_COLORS: [&str; 3] = ["color", "second_color", "eye_color"];

/// Other names a patch may give a kind's fields.
const KIND_ALIASES: [(&str, &str); 14] = [
    ("colour", "color"),
    ("body_color", "color"),
    ("second_colour", "second_color"),
    ("leg_color", "second_color"),
    ("eye_colour", "eye_color"),
    ("neck", "neck_length"),
    ("tail", "tail_length"),
    ("wingspan", "wings"),
    ("wing_span", "wings"),
    ("leg_count", "legs"),
    ("head_count", "heads"),
    ("pack", "pack_size"),
    ("smart", "smartness"),
    ("pitch", "voice"),
];

/// A kind as JSON: its name, its base preset, its numbers and colours; all of them (`full`), else those
/// that differ from the preset's design.
pub(crate) fn kind_json(kind: &Kind, full: bool) -> Value {
    let mut map = Map::new();
    map.insert("name".into(), kind.name.clone().into());
    map.insert("base".into(), kind.body.base.name().into());
    map.extend(fields_json(&kind_fields(kind), kind, full));
    let colors = [kind.body.color, kind.body.second, kind.body.eyes];
    for (id, color) in KIND_COLORS.iter().zip(colors) {
        if full || color.is_some() {
            map.insert((*id).into(), color_text(color).into());
        }
    }
    if full || kind.sides != Sides::ENEMY {
        map.insert("side".into(), kind.sides.to_json());
    }
    Value::Object(map)
}

/// What a side value may be, for a report.
const SIDE_FORMS: &str = "enemy (hunts the player), neutral, friend (fights its enemies) or weights {\"enemy\": 1, \"friend\": 1}";

/// Puts a group on the sides a patch value names (`targets::Sides::from_json`) and tells it: "the spiders are
/// friends now", "the other players are 50 % enemies, 50 % friends now". `key` names the field in a report;
/// `is_now` says whether the group is on those sides already.
fn sides_patch(
    key: &str,
    who: &str,
    value: &Value,
    is_now: impl FnOnce(Sides) -> bool,
    set: impl FnOnce(Sides),
    report: &mut Report,
) {
    let Some(sides) = Sides::from_json(value) else {
        report.skipped.push(format!(
            "{key}: {} is not a side ({SIDE_FORMS})",
            brief(value)
        ));
        return;
    };
    if is_now(sides) {
        report.same += 1;
        return;
    }
    set(sides);
    report.changed.push(side_words(who, sides));
}

/// A group's new sides in the player's words: "the spiders are your friends now", "the strangers are on your
/// side now", "the dogs are neutral now", "the rats are your enemies now", "half of the spiders are your
/// friends, half are enemies now".
pub(crate) fn side_words(who: &str, sides: Sides) -> String {
    let people = ["strangers", "other players"].contains(&who);
    let what = |side: Side| match side {
        Side::Friend if people => "on your side",
        Side::Friend => "your friends",
        Side::Neutral => "neutral",
        Side::Enemy => "enemies",
    };
    if let Some(side) = sides.only() {
        let what = if side == Side::Enemy {
            "your enemies"
        } else {
            what(side)
        };
        return format!("the {who} are {what} now");
    }
    // The largest share first; of equal shares friends first, then neutrals.
    let mut parts: Vec<(f32, Side)> = [Side::Friend, Side::Neutral, Side::Enemy]
        .iter()
        .map(|s| (sides.share(*s), *s))
        .filter(|p| p.0 > 0.0)
        .collect();
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let share = |v: f32| {
        if (v - 0.5).abs() < 0.005 {
            "half".to_string()
        } else {
            format!("{:.0} %", v * 100.0)
        }
    };
    let rest: Vec<String> = parts[1..]
        .iter()
        .map(|(v, s)| format!("{} are {}", share(*v), what(*s)))
        .collect();
    format!(
        "{} of the {who} are {}, {} now",
        share(parts[0].0),
        what(parts[0].1),
        rest.join(", ")
    )
}

/// Changes the fields of a kind a patch item names: numbers kept in their ranges, colours, and the same
/// under `body` when an item nests them there.
fn kind_patch(kind: &mut Kind, map: &Map<String, Value>, report: &mut Report) {
    let who = kind.plural();
    for (id, value) in map {
        let id = KIND_ALIASES
            .iter()
            .find(|a| a.0 == id)
            .map_or(id.as_str(), |a| a.1);
        match id {
            "name" | "base" | "remove" | "reset" => {}
            "side" | "sides" => {
                let now = kind.sides;
                sides_patch(id, &who, value, |s| s == now, |s| kind.sides = s, report);
            }
            "body" => match value.as_object() {
                Some(inner) => kind_patch(kind, inner, report),
                None => report
                    .skipped
                    .push(format!("body: {} is not a list of fields", brief(value))),
            },
            // "eyes" may be their number or their colour.
            "eyes" if value.is_string() && agent_number(value).is_none() => {
                kind_color(kind, 2, &who, value, report);
            }
            "eyes" => {
                let pairs = agent_number(value).map(|n| Value::from((n / 2.0).ceil()));
                let pairs = pairs.unwrap_or_else(|| value.clone());
                kind_field(kind, &who, "eye_pairs", &pairs, report);
            }
            _ => {
                if let Some(which) = KIND_COLORS.iter().position(|c| *c == id) {
                    kind_color(kind, which, &who, value, report);
                    continue;
                }
                if !kind_field(kind, &who, id, value, report) {
                    report.skipped.push(format!("unknown creature field {id}"));
                }
            }
        }
    }
}

/// Sets a number of a kind from a patch value (`field_patch`) and tells a change the way one speaks of a
/// body where there are words for it (`kind_words`); false when a kind has no such field.
fn kind_field(kind: &mut Kind, who: &str, id: &str, value: &Value, report: &mut Report) -> bool {
    let told = report.changed.len();
    let glow = kind.body.get(BodyField::Glow);
    if !field_patch(&kind_fields(kind), kind, id, value, report) {
        return false;
    }
    if report.changed.len() > told
        && let Some(words) = kind_words(kind, who, id, glow)
    {
        let limit = report.changed[told]
            .find(" (the ")
            .map_or(String::new(), |at| report.changed[told][at..].to_string());
        report.changed[told] = format!("{words}{limit}");
    }
    true
}

/// The parts of a body one counts: the field, one of them, several of them.
const COUNTED: [(&str, &str, &str); 7] = [
    ("legs", "leg", "legs"),
    ("heads", "head", "heads"),
    ("horns", "horn", "horns"),
    ("spikes", "spike", "spikes"),
    ("arms", "pair of arms", "pairs of arms"),
    ("eye_pairs", "pair of eyes", "pairs of eyes"),
    ("segments", "body segment", "body segments"),
];

/// A changed field of a kind in the words one says of a body ("the spiders have ten legs now", "the dogs
/// are metal now", "the birds fly 2 m up", "the dogs glow less now": `glow` is the glow before); None: the
/// plain words of the field's table.
fn kind_words(kind: &Kind, who: &str, id: &str, glow: f32) -> Option<String> {
    let body = &kind.body;
    if let Some((_, one, many)) = COUNTED.iter().find(|c| c.0 == id) {
        let field = BodyField::ALL.iter().find(|f| f.def().id == id)?;
        let n = body.get(*field);
        return Some(match n as u32 {
            0 => format!("the {who} have no {many} now"),
            1 => format!("the {who} have one {one} now"),
            n => format!("the {who} have {} {many} now", count_word(n)),
        });
    }
    let length = |f: BodyField, part: &str| {
        let v = body.get(f);
        if v == 0.0 {
            format!("the {who} have no {part} now")
        } else {
            format!("the {who} have {part} {} m long now", plain(v))
        }
    };
    Some(match id {
        "size" => format!("the {who} are {} times their normal size", plain(kind.size)),
        "share" if kind.share == 0.0 => format!("the {who} come only when called"),
        "metal" if body.metal() => format!("the {who} are metal now"),
        "metal" => format!("the {who} have their skin back"),
        "glow" if glow > 0.0 && body.get(BodyField::Glow) > glow => {
            format!("the {who} glow more now")
        }
        "glow" if glow > 0.0 && body.get(BodyField::Glow) > 0.0 => {
            format!("the {who} glow less now")
        }
        "glow" if body.get(BodyField::Glow) > 0.0 => format!("the {who} glow now"),
        "glow" => format!("the {who} glow no more"),
        "hover" if body.get(BodyField::Hover) > 0.0 => format!(
            "the {who} fly {} m up now",
            plain(body.get(BodyField::Hover))
        ),
        "hover" => format!("the {who} walk on the ground now"),
        "upright" if body.get(BodyField::Upright) >= 0.75 => format!("the {who} stand upright now"),
        "upright" if body.get(BodyField::Upright) == 0.0 => {
            format!("the {who} walk on all legs now")
        }
        "wings" if body.get(BodyField::Wings) > 0.0 => format!(
            "the {who} have wings {} m wide now",
            plain(body.get(BodyField::Wings))
        ),
        "wings" => format!("the {who} have no wings now"),
        "tail_length" => length(BodyField::TailLength, "tails"),
        "neck_length" => length(BodyField::NeckLength, "necks"),
        "ears" => length(BodyField::Ears, "ears"),
        "snout" => length(BodyField::Snout, "snouts"),
        _ => return None,
    })
}

/// What the second colour of a body paints, in words: of its legs, snouts, horns and wings those it has
/// ("legs", "legs and horns").
fn second_parts(body: &Body) -> String {
    let parts = [
        (BodyField::Legs, "legs"),
        (BodyField::Snout, "snouts"),
        (BodyField::Horns, "horns"),
        (BodyField::Wings, "wings"),
    ];
    let has: Vec<&str> = parts
        .iter()
        .filter(|p| body.get(p.0) > 0.0)
        .map(|p| p.1)
        .collect();
    match has.as_slice() {
        [] => "legs".into(),
        [one] => (*one).into(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Sets one of a kind's colours (`KIND_COLORS` by index) from a patch value.
fn kind_color(kind: &mut Kind, which: usize, who: &str, value: &Value, report: &mut Report) {
    let parts = second_parts(&kind.body);
    let slot = match which {
        0 => &mut kind.body.color,
        1 => &mut kind.body.second,
        _ => &mut kind.body.eyes,
    };
    let Some(color) = agent_color(value) else {
        report.skipped.push(format!(
            "{}: {} is not a colour",
            KIND_COLORS[which],
            brief(value)
        ));
        return;
    };
    if color.map(|c| c.1) == *slot {
        report.same += 1;
        return;
    }
    *slot = color.map(|c| c.1);
    let named = color.map(|c| c.0);
    report.changed.push(match (which, named) {
        (0, Some("that colour")) => format!("the {who} have that colour"),
        (0, Some(name)) => format!("the {who} are {name}"),
        (0, None) => format!("the {who} have their natural colours"),
        (1, Some("that colour")) => format!("the {parts} of the {who} have that colour"),
        (1, Some(name)) => format!("the {parts} of the {who} are {name}"),
        (1, None) => format!("the {parts} of the {who} are dark again"),
        (_, Some("that colour")) => format!("the eyes of the {who} glow in that colour"),
        (_, Some(name)) => format!("the eyes of the {who} glow {name}"),
        (_, None) => format!("the eyes of the {who} glow red again"),
    });
}

/// Patches the kinds with a list of items, each a kind by its `name`: a new name adds a kind (its body the
/// preset `base` names, else the one its name names, else a dog's), a known one changes the fields the item
/// has (a new `base` gives it that preset's body), `"remove": true` removes it, `"reset": true` makes it
/// as its preset is designed again (before the item's other fields). With `replace` the list becomes
/// exactly the items (a kind that was there keeps what its item does not name). Removing the last kind
/// brings the designed dog back.
fn kinds_patch(t: &mut Tuning, items: &[Value], replace: bool, report: &mut Report) {
    let old: Vec<Kind> = t.kinds().to_vec();
    let mut list: Vec<Kind> = if replace { Vec::new() } else { old.clone() };
    // What happened inside the kinds that were there before.
    let mut inner = Report::default();
    // What a new kind is made of besides its name, share and side ("the spiders are 15 times their normal
    // size"), told after it joins.
    let mut told: Vec<(String, Vec<String>)> = Vec::new();
    for item in items {
        let Some(map) = item.as_object() else {
            report
                .skipped
                .push(format!("creatures: {} is not a kind", brief(item)));
            continue;
        };
        let name = map
            .get("name")
            .and_then(Value::as_str)
            .and_then(creatures::clean_name);
        let Some(name) = name else {
            report
                .skipped
                .push(format!("creatures: the kind {} has no name", brief(item)));
            continue;
        };
        let at = creatures::named(&list, &name);
        if map
            .get("remove")
            .and_then(agent_number)
            .is_some_and(|n| n > 0.5)
        {
            match at {
                Some(i) => {
                    list.remove(i);
                }
                None => report.same += 1,
            }
            continue;
        }
        let base = match map.get("base") {
            None => None,
            Some(b) => {
                let base = b.as_str().and_then(creatures::base_of);
                if base.is_none() {
                    report
                        .skipped
                        .push(format!("base: {} is not a creature I know", brief(b)));
                }
                base
            }
        };
        let was = at
            .map(|i| list[i].clone())
            .or_else(|| creatures::named(&old, &name).map(|i| old[i].clone()));
        let known = was.is_some();
        let mut kind = match was {
            Some(kind) => kind,
            None if list.len() >= creatures::MAX_KINDS => {
                report.skipped.push(format!(
                    "no room for {name}: at most {} kinds",
                    creatures::MAX_KINDS
                ));
                continue;
            }
            None => {
                let base = base.or_else(|| creatures::base_of(&name));
                Kind::named(&name, base.unwrap_or_default())
            }
        };
        // A kind there before tells its changes field by field; a new one after its joining (`told`).
        let mut fields = Report::default();
        if map
            .get("reset")
            .and_then(agent_number)
            .is_some_and(|n| n > 0.5)
        {
            let designed = Kind::named(&kind.name, kind.body.base);
            if kind != designed {
                fields
                    .changed
                    .push(format!("the {} are as designed again", kind.plural()));
                kind = designed;
            } else {
                fields.same += 1;
            }
        }
        if let Some(base) = base.filter(|b| *b != kind.body.base) {
            let before = kind.body;
            kind.body = Body::preset(base);
            (kind.body.color, kind.body.second, kind.body.eyes) =
                (before.color, before.second, before.eyes);
            fields.changed.push(format!(
                "the {} have the body of a {}",
                kind.plural(),
                base.name()
            ));
        }
        if known {
            kind_patch(&mut kind, map, &mut fields);
            inner.changed.append(&mut fields.changed);
            inner.same += fields.same;
        } else {
            // Its share and side are told with its joining; the rest field by field.
            let joining = ["share", "side", "sides"];
            let (own, rest): (Map<String, Value>, Map<String, Value>) = map
                .clone()
                .into_iter()
                .partition(|(id, _)| joining.contains(&id.as_str()));
            let mut joined = Report::default();
            kind_patch(&mut kind, &own, &mut joined);
            fields.skipped.append(&mut joined.skipped);
            kind_patch(&mut kind, &rest, &mut fields);
            told.push((kind.name.clone(), std::mem::take(&mut fields.changed)));
        }
        inner.skipped.append(&mut fields.skipped);
        match at {
            Some(i) => list[i] = kind,
            None => list.push(kind),
        }
    }
    t.set_kinds(list);
    let new = t.kinds();
    if new == old.as_slice() {
        report.same += 1 + inner.same;
    } else if replace {
        report
            .changed
            .push(format!("the creatures are {}", t.kinds_text()));
    } else {
        for kind in &old {
            if new.iter().all(|k| k.name != kind.name) {
                report
                    .changed
                    .push(format!("the {} are gone", kind.plural()));
            }
        }
        // The kinds that were there and stay, in words ("dogs and bears").
        let mut stay = t.clone();
        stay.set_kinds(
            old.iter()
                .filter(|k| new.iter().any(|n| n.name == k.name))
                .cloned()
                .collect(),
        );
        let stayed = old.iter().any(|k| new.iter().any(|n| n.name == k.name));
        for kind in new {
            if old.iter().all(|k| k.name != kind.name) {
                let many = kind.plural();
                report.changed.push(if !stayed {
                    format!("the creatures are {many}")
                } else if kind.share == 0.0 {
                    format!("new kind: {many}, they come only when called")
                } else {
                    format!("{many} join the {}", stay.kinds_text())
                });
                // A new kind on other sides than designed says so ("add friendly cats").
                if kind.sides != Sides::ENEMY {
                    report.changed.push(side_words(&many, kind.sides));
                }
                if let Some((_, lines)) = told.iter_mut().find(|t| t.0 == kind.name) {
                    report.changed.append(lines);
                }
            }
        }
        report.changed.append(&mut inner.changed);
        report.same += inner.same;
    }
    report.skipped.append(&mut inner.skipped);
}

/// Chooses the kind the pets are by a name as spoken; "natural" and the like: the first kind again.
fn pet_patch(t: &mut Tuning, v: &Value, report: &mut Report) {
    let Some(name) = v.as_str() else {
        report
            .skipped
            .push(format!("pet_kind: {} is not a name", brief(v)));
        return;
    };
    let kind = if agent_color(v) == Some(None) {
        Some(0)
    } else {
        t.find_kind(name)
    };
    let Some(kind) = kind else {
        report.skipped.push(format!(
            "pet_kind: no kind of creature is called {}",
            name.trim()
        ));
        return;
    };
    let before = t.pet_kind().name.clone();
    let name = t.kinds()[kind].name.clone();
    if name == before {
        report.same += 1;
        return;
    }
    t.set_pet_kind(Some(name));
    report
        .changed
        .push(format!("your pets are {}", t.pet_kind().plural()));
}

/// Words of `CREATURE_WORDS` that a wish about the city uses too.
const CITY_SHARED: [&str; 8] = [
    "giant", "tiny", "nano", "colossal", "huge", "fly", "flying", "glowing",
];
/// Words that make a wish one about the creatures (besides the kinds' and the presets' names).
const CREATURE_WORDS: [&str; 44] = [
    "creature",
    "creatures",
    "monster",
    "monsters",
    "animal",
    "animals",
    "beast",
    "beasts",
    "pet",
    "pets",
    "kind",
    "kinds",
    "them",
    "they",
    "their",
    "leg",
    "legs",
    "head",
    "heads",
    "neck",
    "necks",
    "wing",
    "wings",
    "horn",
    "horns",
    "tail",
    "tails",
    "eye",
    "eyes",
    "spike",
    "spikes",
    "arm",
    "arms",
    "body",
    "bodies",
    "giant",
    "tiny",
    "nano",
    "colossal",
    "huge",
    "spawn",
    "fly",
    "flying",
    "glowing",
];

/// `creatures`: the kinds of creatures (`Tuning::kinds`). The document writes
/// `{"replace": true, "kinds": [...]}`: the list is exactly these kinds, each with its `name`, its `base`
/// preset and what differs from that preset's design. A patch may be that (without `replace`: only the
/// kinds it names change), a plain list of kinds, or one kind; `pet_kind` may ride along.
struct Creatures;

impl Section for Creatures {
    fn key(&self) -> &'static str {
        "creatures"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        if !full && p.tuning.designed_kinds() {
            return Value::Null;
        }
        let kinds: Vec<Value> = p
            .tuning
            .kinds()
            .iter()
            .map(|k| kind_json(k, full))
            .collect();
        serde_json::json!({ "replace": true, "kinds": kinds })
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let t = &mut *p.tuning;
        match v {
            Value::Array(items) => kinds_patch(t, items, false, report),
            Value::Object(map) if map.contains_key("name") => {
                kinds_patch(t, std::slice::from_ref(v), false, report);
            }
            Value::Object(map) => {
                let replace = map
                    .get("replace")
                    .and_then(agent_number)
                    .is_some_and(|n| n > 0.5);
                match map.get("kinds").or_else(|| map.get("list")) {
                    Some(Value::Array(items)) => kinds_patch(t, items, replace, report),
                    Some(other) => report.skipped.push(format!(
                        "creatures: {} is not a list of kinds",
                        brief(other)
                    )),
                    None if replace => kinds_patch(t, &[], true, report),
                    None => {}
                }
                if let Some(pets) = map.get("pet_kind") {
                    pet_patch(t, pets, report);
                }
                for key in map.keys() {
                    if !["replace", "kinds", "list", "pet_kind"].contains(&key.as_str()) {
                        report
                            .skipped
                            .push(format!("unknown creatures field {key}"));
                    }
                }
                if map.is_empty() {
                    report
                        .skipped
                        .push("creatures: {} is not a list of kinds".into());
                }
            }
            _ => report
                .skipped
                .push(format!("creatures: {} is not a list of kinds", brief(v))),
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.set_kinds(Vec::new());
    }

    /// The kinds as they are, the old names for all creatures at once, and, when the wish is about
    /// creatures, how to change kinds: every field of a kind once, with its meaning and range.
    fn schema(&self, p: &Parts, line: &str) -> String {
        let t = &p.tuning;
        let kinds: Vec<Value> = t.kinds().iter().map(|k| kind_json(k, false)).collect();
        let main = t.main_kind();
        let mut text = format!(
            "Creature kinds now: {}\n\
             species = {}: turns all creatures into one kind of this preset\n\
             creature_color = {}: body colour of every kind; a colour ({}), \"#rrggbb\" or \"natural\"\n\
             eye_color = {}: eye colour of the hostile creatures of every kind; a colour or \"natural\" (red)\n",
            Value::Array(kinds),
            main.body.base.name(),
            color_text(main.body.color),
            color_names(),
            color_text(main.body.eyes),
        );
        let lower = line.to_lowercase();
        // A size or glow word alone is the city's in a wish about the city ("giant trees", "glowing
        // pyramids"), and so is it the weapon's in a wish about a weapon ("a glowing laser").
        // Creatures in general are what a weapon hits ("rockets that follow the creatures").
        let weapon = crate::arsenal::about(line);
        let city = crate::look::about(line) || crate::form::about(line) || weapon;
        // So are they the player's or another thing's in a wish about them ("make me a giant", "let me fly",
        // "giant strangers", "spawn three enemy players").
        let other = crate::commands::names_other_thing(line);
        const OTHER_SHARED: [&str; 16] = [
            "giant", "tiny", "nano", "colossal", "huge", "spawn", "fly", "flying", "glowing",
            "eye", "eyes", "body", "bodies", "them", "they", "their",
        ];
        let targets = [
            "creature",
            "creatures",
            "them",
            "they",
            "their",
            "monsters",
            "animals",
        ];
        let about = lower.split(|c: char| !c.is_alphanumeric()).any(|w| {
            (CREATURE_WORDS.contains(&w)
                && !(city && CITY_SHARED.contains(&w))
                && !(weapon && targets.contains(&w))
                && !(other && OTHER_SHARED.contains(&w)))
                || Species::from_word(w).is_some()
        }) || t.kinds().iter().any(|k| lower.contains(&k.name));
        // Creatures named only as a blast's target ("blow up the spiders") need no fields.
        let target = |w: &str| {
            CREATURE_WORDS.contains(&w)
                || Species::from_word(w).is_some()
                || t.kinds().iter().any(|k| k.name == w || k.plural() == w)
        };
        // A wish that is only about weapons names no creature ("shoot slugs").
        if !about
            || crate::commands::only_bomb_targets(line, target)
            || crate::commands::weapons_only(line, t)
        {
            return text;
        }
        let presets: Vec<&str> = Species::ALL.iter().map(|s| s.name()).collect();
        text.push_str(&format!(
            "Several kinds live at once. \"creatures\" is a list of kinds, each changed by its \"name\": a \
             new name adds a kind (\"base\": its preset body, one of {}), a known name changes only the \
             fields given, {{\"name\": \"x\", \"remove\": true}} removes it, \"reset\": true makes it as \
             designed. Fields of a kind (name: meaning; range):\n",
            presets.join(", ")
        ));
        let defs = KindField::ALL
            .iter()
            .map(|f| f.def())
            .chain(BodyField::ALL.iter().map(|f| f.def()));
        for d in defs {
            let range = match d.form {
                Form::Switch => "true or false".to_string(),
                Form::Factor => format!("factor {}-{}", d.lo, d.hi),
                _ => format!("{}-{}", d.lo, d.hi),
            };
            text.push_str(&format!("{}: {}; {range}\n", d.id, d.meaning));
        }
        text.push_str("side: see Sides\n");
        text.push_str(
            "color, second_color (legs, snout, horns, wings), eye_color: a colour, \"#rrggbb\" or \
             \"natural\"\n\
             Examples. A new kind next to the others: {\"creatures\": [{\"name\": \"shredder\", \"base\": \
             \"spider\", \"size\": 2, \"color\": \"purple\", \"heads\": 2, \"wings\": 3, \"speed\": 2}]}. A \
             body changed: {\"creatures\": [{\"name\": \"dog\", \"legs\": 6, \"tail_length\": 0}]}. A kind \
             gone: {\"creatures\": [{\"name\": \"spider\", \"remove\": true}]}. Only one kind left: \
             {\"creatures\": {\"replace\": true, \"kinds\": [{\"name\": \"bear\"}]}}. Pets of a kind: \
             {\"creatures\": [{\"name\": \"dragon\", \"share\": 0}], \"pet_kind\": \"dragon\", \"set\": \
             {\"pets\": 1}}.\n",
        );
        text
    }
}

/// `pet_kind`: the name of the kind the pets are (as designed the first kind).
struct PetKind;

impl Section for PetKind {
    fn key(&self) -> &'static str {
        "pet_kind"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        match p.tuning.pet_choice() {
            Some(name) => name.into(),
            None if full => p.tuning.pet_kind().name.clone().into(),
            None => Value::Null,
        }
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        pet_patch(p.tuning, v, report);
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.set_pet_kind(None);
    }

    fn schema(&self, p: &Parts, _line: &str) -> String {
        format!(
            "pet_kind = \"{}\": the kind of creature the pets are; the name of a kind\n",
            p.tuning.pet_kind().name
        )
    }
}

/// `sides`: who is on whose side. The document writes only `strangers` (the kinds' sides are written with the
/// kinds, the other players' as the knobs `rival_neutral_share` and `rival_enemy_share`, the switches
/// `friendly_fire` and `provoke` in `settings`); a patch may set `creatures` (every kind there is, also those
/// the same patch added), `strangers`, `players` and the two switches.
struct SidesPart;

impl Section for SidesPart {
    fn key(&self) -> &'static str {
        "sides"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let strangers = p.tuning.strangers();
        if !full && strangers == Sides::ENEMY {
            return Value::Null;
        }
        serde_json::json!({ "strangers": strangers.to_json() })
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let Some(map) = v.as_object() else {
            report.skipped.push(format!(
                "sides: {} is not a list of groups and sides",
                brief(v)
            ));
            return;
        };
        let t = &mut *p.tuning;
        // The groups by their names in the document ("everyone" is all three).
        let mut fields: Vec<(&str, &Value)> = Vec::new();
        for (key, value) in map {
            match key.as_str() {
                "everyone" | "everybody" | "all" => {
                    for group in ["creatures", "strangers", "players"] {
                        fields.push((group, value));
                    }
                }
                "rivals" | "other_players" => fields.push(("players", value)),
                "watchers" => fields.push(("strangers", value)),
                k => fields.push((k, value)),
            }
        }
        // Everyone put on one side is told in one sentence.
        let one_side = |group: &str| {
            fields
                .iter()
                .rev()
                .find(|f| f.0 == group)
                .and_then(|f| Sides::from_json(f.1))
                .and_then(Sides::only)
        };
        let everyone = one_side("creatures")
            .filter(|s| one_side("strangers") == Some(*s) && one_side("players") == Some(*s));
        let start = report.changed.len();
        for (key, value) in fields {
            match key {
                "creatures" => {
                    // Every kind at once, told once for all of them.
                    let now: Vec<Sides> = t.kinds().iter().map(|k| k.sides).collect();
                    sides_patch(
                        key,
                        "creatures",
                        value,
                        |s| now.iter().all(|k| *k == s),
                        |s| t.set_creature_sides(s),
                        report,
                    );
                }
                "strangers" => {
                    let now = t.strangers();
                    sides_patch(
                        key,
                        "strangers",
                        value,
                        |s| s == now,
                        |s| t.set_strangers(s),
                        report,
                    );
                }
                "players" => {
                    let now = t.players();
                    sides_patch(
                        key,
                        "other players",
                        value,
                        |s| {
                            Side::ALL
                                .iter()
                                .all(|x| (s.share(*x) - now.share(*x)).abs() < 1e-4)
                        },
                        |s| t.set_players(s),
                        report,
                    );
                }
                "friendly_fire" | "provoke" => {
                    field_patch(&knob_fields(), t, key, value, report);
                }
                _ => report.skipped.push(format!("unknown sides field {key}")),
            }
        }
        if let Some(side) = everyone {
            let groups = ["the creatures ", "the strangers ", "the other players "];
            let told = report.changed.len();
            let mut i = 0;
            report.changed.retain(|c| {
                i += 1;
                i <= start || !groups.iter().any(|g| c.starts_with(g))
            });
            if report.changed.len() < told {
                let words = match side {
                    Side::Friend => "everyone is your friend now",
                    Side::Neutral => "everyone is neutral now: nobody attacks you",
                    Side::Enemy => "everyone is your enemy now",
                };
                report.changed.insert(start, words.into());
            }
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.set_strangers(Sides::ENEMY);
    }

    fn schema(&self, p: &Parts, _line: &str) -> String {
        let t = &p.tuning;
        let kinds: Vec<String> = t
            .kinds()
            .iter()
            .map(|k| format!("{} {}", k.name, k.sides.words()))
            .collect();
        format!(
            "Sides now: creatures {}; strangers {}; players {}. A side: \"enemy\" (hunts the player), \
             \"neutral\" (minds its business), \"friend\" (fights the player's enemies) or weights {{\"enemy\": \
             1, \"friend\": 1}}. A kind's own: \"side\" in its creatures item; groups: {{\"sides\": \
             {{\"creatures\", \"strangers\", \"players\", \"everyone\": side, \"friendly_fire\", \"provoke\": \
             true / false}}}}. E.g. \"spiders fight for me, dogs stay away\": {{\"creatures\": [{{\"name\": \
             \"spider\", \"side\": \"friend\"}}, {{\"name\": \"dog\", \"side\": \"neutral\"}}]}}; \
             \"everyone is my friend\": {{\"sides\": {{\"everyone\": \"friend\"}}}}.\n",
            kinds.join(", "),
            t.strangers().words(),
            t.players().words(),
        )
    }
}

/// The saved games and which one is being played.
#[derive(Resource)]
pub(crate) struct Games {
    dir: PathBuf,
    /// The game's name as spoken (None: not saved under a name).
    pub(crate) name: Option<String>,
    /// Changed since it was saved or loaded (or, without a name, changed from the design).
    pub(crate) dirty: bool,
    /// The document as saved or loaded last (the designed game's for a new game); `touch` compares with it.
    saved: Value,
    /// What undo and redo bring back.
    history: History,
    /// Counts the games started anew (loaded, new, the last one at the start): the weapons are full again.
    pub(crate) fresh: u32,
}

/// How many lines undo can take back.
pub(crate) const UNDO_STEPS: usize = 20;

/// The game as it was at one moment: the full document, the name, the unsaved mark and the document saved
/// last that went with it.
#[derive(Clone, Debug)]
pub(crate) struct Snap {
    doc: Value,
    name: Option<String>,
    dirty: bool,
    saved: Value,
}

/// One line the player sent: the game before it, whether the line changed the game at all (else it only
/// did something in the world, which stays) and whether it damaged the city (that stays too).
struct Step {
    before: Snap,
    changed: bool,
    damage: bool,
    /// The line rebuilt the city ("rebuild the city").
    rebuilt: bool,
}

/// The last `UNDO_STEPS` lines to undo, and the games undo left, to redo (a new change forgets them).
#[derive(Default)]
struct History {
    undo: Vec<Step>,
    redo: Vec<Snap>,
}

/// A saved game: its file name without ".json", its spoken name, when it was written.
struct Entry {
    slug: String,
    name: String,
    time: SystemTime,
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// A game file's document, if it is one.
fn read(path: &Path) -> Option<Value> {
    let doc: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    doc.is_object().then_some(doc)
}

/// A name as a file name: lower case letters and digits, dashes for everything between them.
fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.chars().take(60).collect();
    let s = s.trim_end_matches('-');
    // Names Windows keeps for devices cannot be files.
    let device = matches!(s, "con" | "prn" | "aux" | "nul")
        || (s.len() == 4
            && (s.starts_with("com") || s.starts_with("lpt"))
            && s.ends_with(|c: char| c.is_ascii_digit()));
    if device {
        format!("{s}-game")
    } else {
        s.to_string()
    }
}

/// Words that do not tell one saved game from another.
const NOISE: [&str; 6] = ["the", "a", "an", "my", "game", "called"];

/// A name as it is compared: lower case words, without "the", "my", "game" and the like.
fn key(name: &str) -> String {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let kept: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !NOISE.contains(w))
        .collect();
    (if kept.is_empty() { words } else { kept }).join(" ")
}

/// Letters to change, add or drop to turn one text into the other.
pub(crate) fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let swap = diagonal + usize::from(ca != cb);
            diagonal = row[j + 1];
            row[j + 1] = swap.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

/// The saved name a spoken one means: the same words whatever the case, punctuation, spaces and "the"; with
/// `slips` also the one name that has every word asked for ("lava" for "lava world"), or the nearest name
/// when it is near (a letter or two per ten) and clearly nearer than the next. None: no clear match.
fn closest(want: &str, names: &[String], slips: bool) -> Option<usize> {
    let want = key(want);
    if want.is_empty() {
        return None;
    }
    let keys: Vec<String> = names.iter().map(|n| key(n)).collect();
    let squeeze = |s: &str| s.replace(' ', "");
    if let Some(i) = keys
        .iter()
        .position(|k| *k == want || squeeze(k) == squeeze(&want))
    {
        return Some(i);
    }
    if !slips {
        return None;
    }
    let with_all: Vec<usize> = (0..keys.len())
        .filter(|i| want.split(' ').all(|w| keys[*i].split(' ').any(|x| x == w)))
        .collect();
    if let [i] = with_all[..] {
        return Some(i);
    }
    let mut near: Vec<(usize, usize)> = keys
        .iter()
        .enumerate()
        .map(|(i, k)| (distance(&want, k), i))
        .collect();
    near.sort_unstable();
    let (d, i) = *near.first()?;
    let limit = (want.chars().count().max(keys[i].chars().count()) / 4).max(1);
    let clear = near.get(1).is_none_or(|next| next.0 >= d + 2);
    (d <= limit && clear).then_some(i)
}

impl Games {
    /// The saved games of a folder; the game played is the designed one, without a name.
    pub(crate) fn at(dir: PathBuf) -> Self {
        Games {
            dir,
            name: None,
            dirty: false,
            saved: serde_json::json!({ "version": VERSION }),
            history: History::default(),
            fresh: 0,
        }
    }

    /// The game as it is now, to bring back by undo.
    pub(crate) fn snapshot(&self, p: &Parts) -> Snap {
        Snap {
            doc: document(p, true),
            name: self.name.clone(),
            dirty: self.dirty,
            saved: self.saved.clone(),
        }
    }

    /// Remembers a line the player sent, after it was carried out: the game `before` it comes back by undo.
    /// A line that changed nothing is not kept unless it did something in the world (`acted`: undo then
    /// says that cannot be taken back). The last `UNDO_STEPS` are kept; a new line forgets what undo left.
    pub(crate) fn record(&mut self, before: Snap, p: &Parts, acted: bool) {
        let changed = before.doc != document(p, true) || before.name != self.name;
        if !changed && !acted {
            return;
        }
        let undo = &mut self.history.undo;
        undo.push(Step {
            before,
            changed,
            damage: false,
            rebuilt: false,
        });
        if undo.len() > UNDO_STEPS {
            undo.remove(0);
        }
        self.history.redo.clear();
    }

    /// The line remembered last damaged the city (`commands::Action::damages`): its undo says the damage stays.
    pub(crate) fn damaged(&mut self) {
        if let Some(step) = self.history.undo.last_mut() {
            step.damage = true;
        }
    }

    /// The line remembered last rebuilt the city: its undo says the rebuild stays.
    pub(crate) fn rebuilt(&mut self) {
        if let Some(step) = self.history.undo.last_mut() {
            step.rebuilt = true;
        }
    }

    /// Takes the last line back: the game as it was before it; the watch's answer says what came back.
    fn undo(&mut self, p: &mut Parts) -> String {
        let Some(step) = self.history.undo.pop() else {
            return "Nothing to undo.".into();
        };
        if !step.changed && step.rebuilt {
            return REBUILD_STAYS.into();
        }
        if !step.changed && step.damage {
            return format!("That happened in the world and cannot be undone. {DAMAGE_STAYS}");
        }
        if !step.changed {
            return "That only happened in the world: what came, went or moved stays, that cannot be \
                    undone."
                .into();
        }
        let now = self.snapshot(p);
        let words = self.restore(step.before, p);
        self.history.redo.push(now);
        let said = match words {
            Some(words) => format!("Undone: {words}."),
            None => "Undone. The game is as it was before.".into(),
        };
        if step.damage {
            return format!("{said} {DAMAGE_STAYS}");
        }
        if step.rebuilt {
            return format!("{said} {REBUILD_STAYS}");
        }
        said
    }

    /// Does what undo took back again.
    fn redo(&mut self, p: &mut Parts) -> String {
        let Some(snap) = self.history.redo.pop() else {
            return "Nothing to redo.".into();
        };
        let now = self.snapshot(p);
        let words = self.restore(snap, p);
        self.history.undo.push(Step {
            before: now,
            changed: true,
            damage: false,
            rebuilt: false,
        });
        match words {
            Some(words) => format!("Redone: {words}."),
            None => "Redone.".into(),
        }
    }

    /// The game as a snapshot has it (everything else back to the design); what changed by it, in words.
    fn restore(&mut self, snap: Snap, p: &mut Parts) -> Option<String> {
        let report = apply(&diff(&document(p, true), &snap.doc), p);
        reset(p);
        apply(&snap.doc, p);
        self.name = snap.name;
        self.dirty = snap.dirty;
        self.saved = snap.saved;
        let rebuilt = report.changed.iter().any(|c| c == REBUILT);
        let changed: Vec<String> = report
            .changed
            .into_iter()
            .filter(|c| c != REBUILT)
            .collect();
        let words = (!changed.is_empty()).then(|| listed(&changed, 6));
        match (words, rebuilt) {
            (Some(words), true) => Some(format!("{words}. {}", capital(REBUILT))),
            (words, _) => words,
        }
    }

    /// The player's saved games: a scripted run's own folder (`script::games_dir`), else the folder
    /// `GGTESTBIM_GAMES` names, else `games` in the game's data folder.
    fn open() -> Self {
        let dir = crate::script::games_dir()
            .or_else(|| {
                std::env::var_os("GGTESTBIM_GAMES")
                    .filter(|d| !d.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| data_dir("games"));
        Games::at(dir)
    }

    fn path(&self, slug: &str) -> PathBuf {
        self.dir.join(format!("{slug}.json"))
    }

    /// The saved games, newest first.
    fn entries(&self) -> Vec<Entry> {
        let Ok(dir) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut list: Vec<Entry> = dir
            .flatten()
            .filter_map(|file| {
                let path = file.path();
                if path.extension()? != "json" {
                    return None;
                }
                let slug = path.file_stem()?.to_str()?.to_string();
                let name = read(&path)
                    .and_then(|doc| doc.get("name")?.as_str().map(str::to_string))
                    .unwrap_or_else(|| slug.replace('-', " "));
                let time = file
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                Some(Entry { slug, name, time })
            })
            .collect();
        list.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.name.cmp(&b.name)));
        list
    }

    /// The names of the saved games, newest first.
    pub(crate) fn list(&self) -> Vec<String> {
        self.entries().into_iter().map(|e| e.name).collect()
    }

    /// The saved games in a sentence.
    fn list_text(&self) -> String {
        let names = self.list();
        if names.is_empty() {
            "No saved games yet. Say: save game as, and a name.".into()
        } else {
            format!("Your games: {}.", listed(&names, 8))
        }
    }

    /// The saved game a name means (`closest`), else a sentence that says which games there are.
    fn find(&self, want: &str, slips: bool) -> Result<Entry, String> {
        let mut all = self.entries();
        let names: Vec<String> = all.iter().map(|e| e.name.clone()).collect();
        match closest(want, &names, slips) {
            Some(i) => Ok(all.swap_remove(i)),
            None if names.is_empty() => Err(self.list_text()),
            None if key(want).is_empty() => Err(format!("Say which game. {}", self.list_text())),
            None => Err(format!(
                "No game called {}. {}",
                want.trim(),
                self.list_text()
            )),
        }
    }

    /// Writes or clears `last.txt`, the game the next start loads.
    fn remember(&self, slug: Option<&str>) {
        let path = self.dir.join("last.txt");
        match slug {
            Some(slug) => {
                let _ = fs::write(path, slug);
            }
            None => {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Saves a document under a name (a game of the same name is replaced): it becomes the game played and
    /// the last game. The name as saved, else why it failed.
    pub(crate) fn save(&mut self, name: &str, doc: &Value) -> Result<String, String> {
        let name = name.trim();
        let slug = slug(name);
        if slug.is_empty() {
            return Err("a name needs letters or digits".into());
        }
        let mut file = Map::new();
        file.insert("version".into(), VERSION.into());
        file.insert("name".into(), name.into());
        for (k, v) in doc.as_object().into_iter().flatten() {
            if !META.contains(&k.as_str()) {
                file.insert(k.clone(), v.clone());
            }
        }
        let json = serde_json::to_string_pretty(&Value::Object(file)).map_err(text)?;
        fs::create_dir_all(&self.dir).map_err(text)?;
        fs::write(self.path(&slug), json).map_err(text)?;
        self.remember(Some(&slug));
        self.name = Some(name.to_string());
        self.settle(doc.clone());
        Ok(name.to_string())
    }

    /// The saved game a spoken name means: its name and document. It becomes the game played and the last
    /// game; the caller applies the document. Else a sentence that says which games there are.
    pub(crate) fn load(&mut self, name: &str) -> Result<(String, Value), String> {
        let entry = self.find(name, true)?;
        let doc = read(&self.path(&entry.slug))
            .ok_or_else(|| format!("The file of {} is broken.", entry.name))?;
        self.remember(Some(&entry.slug));
        self.name = Some(entry.name.clone());
        Ok((entry.name, doc))
    }

    /// Deletes the saved game of this name (no guessing at slips); its name. The game played stays as it
    /// is, without a name when it was this one.
    pub(crate) fn delete(&mut self, name: &str) -> Result<String, String> {
        let entry = self.find(name, false)?;
        fs::remove_file(self.path(&entry.slug))
            .map_err(|e| format!("I could not delete {}: {e}.", entry.name))?;
        if self.last_slug().as_deref() == Some(entry.slug.as_str()) {
            self.remember(None);
        }
        if self.name.as_deref().is_some_and(|n| slug(n) == entry.slug) {
            self.name = None;
            self.saved = serde_json::json!({ "version": VERSION });
        }
        Ok(entry.name)
    }

    /// The file name in `last.txt`, when it is one of ours.
    fn last_slug(&self) -> Option<String> {
        let last = fs::read_to_string(self.dir.join("last.txt")).ok()?;
        let last = last.trim();
        (!last.is_empty() && slug(last) == last).then(|| last.to_string())
    }

    /// The document of the game saved or loaded last, for the start; it becomes the game played. A last
    /// game whose file is gone or broken is forgotten.
    pub(crate) fn last(&mut self) -> Option<Value> {
        let slug = self.last_slug()?;
        let Some(doc) = read(&self.path(&slug)) else {
            self.remember(None);
            return None;
        };
        self.name = Some(
            doc.get("name")
                .and_then(Value::as_str)
                .map_or_else(|| slug.replace('-', " "), str::to_string),
        );
        Some(doc)
    }

    /// A new game: no name, no last game.
    pub(crate) fn forget(&mut self) {
        self.name = None;
        self.remember(None);
    }

    /// The game is now as saved: this is its document, nothing is unsaved.
    pub(crate) fn settle(&mut self, doc: Value) {
        self.saved = doc;
        self.dirty = false;
    }

    /// The watch's title: the game's name, and a star while it has unsaved changes.
    pub(crate) fn title(&self) -> String {
        let star = if self.dirty { " *" } else { "" };
        match &self.name {
            Some(name) => format!("WATCH - {name}{star}"),
            None => format!("WATCH{star}"),
        }
    }

    /// Which game is played, in a sentence (for the watch's facts and the AI agent).
    pub(crate) fn describe(&self) -> String {
        match (&self.name, self.dirty) {
            (Some(name), false) => format!("This game is saved as \"{name}\"."),
            (Some(name), true) => format!("This game is \"{name}\", with unsaved changes."),
            (None, false) => "This game is the designed one, not saved under a name.".into(),
            (None, true) => "This game has changes and is not saved under a name.".into(),
        }
    }
}

/// The patch that turns one full document into another: in each section only what differs; the kinds
/// item by item (a new one whole, a changed one with the fields that differ, a gone one removed).
fn diff(from: &Value, to: &Value) -> Value {
    let mut patch = Map::new();
    let (Some(from), Some(to)) = (from.as_object(), to.as_object()) else {
        return to.clone();
    };
    for (key, want) in to {
        let have = from.get(key).unwrap_or(&Value::Null);
        if META.contains(&key.as_str()) || have == want {
            continue;
        }
        let kinds = |v: &Value| v.get("kinds").and_then(Value::as_array).cloned();
        let part = match (have.as_object(), want.as_object()) {
            _ if key == "creatures" => match (kinds(have), kinds(want)) {
                (Some(old), Some(new)) => {
                    let name = |k: &Value| k.get("name").cloned();
                    let mut items: Vec<Value> = old
                        .iter()
                        .filter(|o| new.iter().all(|n| name(n) != name(o)))
                        .map(|o| serde_json::json!({"name": name(o), "remove": true}))
                        .collect();
                    for n in &new {
                        match old.iter().find(|o| name(o) == name(n)) {
                            None => items.push(n.clone()),
                            Some(o) if o != n => {
                                let mut item = Map::new();
                                for (field, v) in n.as_object().into_iter().flatten() {
                                    if field == "name" || o.get(field) != Some(v) {
                                        item.insert(field.clone(), v.clone());
                                    }
                                }
                                items.push(Value::Object(item));
                            }
                            Some(_) => {}
                        }
                    }
                    Value::Array(items)
                }
                _ => want.clone(),
            },
            (Some(old), Some(new)) => Value::Object(
                new.iter()
                    .filter(|(k, v)| old.get(*k) != Some(v))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            ),
            _ => want.clone(),
        };
        patch.insert(key.clone(), part);
    }
    Value::Object(patch)
}

/// Marks the game as changed when its document differs from the one saved or loaded last.
pub(crate) fn touch(p: &Parts, games: &mut Games) {
    games.dirty = document(p, false) != games.saved;
}

/// Carries out a game operation; the watch's answer.
pub(crate) fn run(op: &GameOp, p: &mut Parts, games: &mut Games) -> String {
    match op {
        GameOp::Save(name) => {
            let name = name.clone().filter(|n| !n.trim().is_empty());
            let Some(name) = name.or_else(|| games.name.clone()) else {
                return "This game has no name yet. Say: save game as, and a name.".into();
            };
            match games.save(&name, &document(p, false)) {
                Ok(name) => format!("Saved as {name}."),
                Err(e) => format!("I could not save the game: {e}."),
            }
        }
        GameOp::Load(name) => match games.load(name) {
            Ok((name, doc)) => {
                reset(p);
                let mut report = apply(&doc, p);
                report.changed.retain(|c| c != REBUILT);
                games.settle(document(p, false));
                games.fresh += 1;
                if report.changed.is_empty() {
                    format!("Loaded {name}. It plays as designed.")
                } else {
                    format!("Loaded {name}: {}.", listed(&report.changed, 3))
                }
            }
            Err(e) => e,
        },
        GameOp::Delete(name) => match games.delete(name) {
            Ok(name) => {
                touch(p, games);
                format!("Deleted {name}.")
            }
            Err(e) => e,
        },
        GameOp::List => games.list_text(),
        GameOp::Undo => games.undo(p),
        GameOp::Redo => games.redo(p),
        GameOp::New => {
            reset(p);
            games.forget();
            games.settle(document(p, false));
            games.fresh += 1;
            "New game. Everything is as designed.".into()
        }
    }
}

/// The start of the game: the game saved or loaded last comes back.
fn start(p: &mut Parts, games: &mut Games) {
    if let Some(doc) = games.last() {
        apply(&doc, p);
        games.settle(document(p, false));
        games.fresh += 1;
    }
}

/// Startup: brings the last game back.
fn load_last(mut game: GameState) {
    let (mut parts, games) = game.split();
    start(&mut parts, games);
}

/// The game as designed, owned: what tests make their `Parts` from.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Design {
    pub(crate) tuning: Tuning,
    pub(crate) look: TreeLook,
}

#[cfg(test)]
impl Design {
    pub(crate) fn parts(&mut self) -> Parts<'_> {
        Parts {
            tuning: &mut self.tuning,
            look: &mut self.look,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An empty folder for saved games under the temp folder.
    fn folder(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ggtestbim-games-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// Fine parameters no other test reads, to change in tests.
    const SAMPLE: [&str; 6] = [
        "health_bar_w",
        "weapon_tick_len",
        "weapon_max_marks",
        "optic_lens",
        "clouds_range",
        "player_sensitivity",
    ];

    fn sample() -> Vec<f32> {
        SAMPLE
            .iter()
            .map(|id| params::get(params::by_id(id).unwrap()))
            .collect()
    }

    /// Every knob, a sample of parameters, the trees and the creatures' look come back from the document,
    /// as saved (only the changes) and in full; a designed game is an empty document.
    #[test]
    fn document_round_trip() {
        let _lock = params::test_lock();
        params::reset();
        let mut a = Design::default();
        assert_eq!(document(&a.parts(), false), json!({"version": 1}));
        for (n, k) in Knob::ALL.iter().enumerate() {
            let (lo, hi) = k.range();
            let v = match k.unit() {
                Unit::Switch => 1.0 - k.default_value(),
                Unit::Count => 3.0,
                _ => lo + (hi - lo) * (0.11 + 0.017 * n as f32),
            };
            a.tuning.set(*k, v);
            assert_ne!(a.tuning.get(*k), k.default_value(), "{k:?}");
        }
        for (n, id) in SAMPLE.iter().enumerate() {
            let i = params::by_id(id).unwrap();
            let d = &params::DEFS[i];
            params::set(i, d.lo + (d.hi - d.lo) * (0.13 + 0.07 * n as f32));
            assert_ne!(params::get(i), d.default, "{id}");
        }
        let fine = sample();
        a.look.color = Some(Color::srgb_u8(18, 52, 86));
        a.look.haunted = false;
        // Three kinds: a painted preset, a freely named one with its own body and strength, a plain one.
        let mut spider = Kind::preset(Species::Spider);
        spider.body.color = agent_color(&json!("pink")).unwrap().map(|c| c.1);
        spider.body.eyes = agent_color(&json!("#00ff80")).unwrap().map(|c| c.1);
        let mut hydra = Kind::named("hydra", Species::Dragon);
        for (n, f) in BodyField::ALL.iter().enumerate() {
            let d = f.def();
            hydra
                .body
                .set(*f, d.lo + (d.hi - d.lo) * (0.21 + 0.023 * n as f32));
        }
        for (n, f) in KindField::ALL.iter().enumerate() {
            let d = f.def();
            hydra.set(*f, d.lo + (d.hi - d.lo) * (0.17 + 0.031 * n as f32));
            assert_ne!(hydra.get(*f), d.default, "{}", d.id);
        }
        hydra.body.second = Some(Color::srgb_u8(1, 2, 3));
        a.tuning
            .set_kinds(vec![spider, hydra, Kind::preset(Species::Ghost)]);
        a.tuning.set_pet_kind(Some("hydra".into()));
        for full in [false, true] {
            // Through text, as a saved file goes.
            let doc: Value = serde_json::from_str(&document(&a.parts(), full).to_string()).unwrap();
            assert_eq!(doc.pointer("/trees/color"), Some(&json!("#123456")));
            assert_eq!(doc.pointer("/creatures/replace"), Some(&json!(true)));
            if !full {
                assert_eq!(
                    doc.pointer("/creatures/kinds/0"),
                    Some(&json!({"name": "spider", "base": "spider", "color": "pink",
                        "eye_color": "#00ff80"}))
                );
            }
            assert_eq!(
                doc.pointer("/creatures/kinds/1/base"),
                Some(&json!("dragon"))
            );
            assert_eq!(
                doc.pointer("/creatures/kinds/1/second_color"),
                Some(&json!("#010203"))
            );
            assert_eq!(
                doc.pointer("/creatures/kinds/2")
                    .map(|k| k.as_object().unwrap().len()),
                Some(if full {
                    // Name, base, the numbers, the colours, the side.
                    3 + KindField::COUNT + BodyField::COUNT + KIND_COLORS.len()
                } else {
                    2
                })
            );
            assert_eq!(doc.pointer("/pet_kind"), Some(&json!("hydra")));
            assert!(doc.get("creatures_look").is_none());
            assert_eq!(doc.pointer("/settings/god_mode"), Some(&json!(true)));
            assert_eq!(doc.pointer("/settings/pets"), Some(&json!(3)));
            assert_eq!(
                doc["settings"].as_object().unwrap().len(),
                Knob::COUNT,
                "every knob is in the document"
            );
            assert_eq!(
                doc["params"].as_object().unwrap().len(),
                if full { params::COUNT } else { SAMPLE.len() }
            );
            params::reset();
            let mut b = Design::default();
            let report = apply(&doc, &mut b.parts());
            assert!(report.skipped.is_empty(), "{:?}", report.skipped);
            assert_eq!(b.tuning, a.tuning);
            assert_eq!(
                (b.look.color, b.look.haunted),
                (a.look.color, a.look.haunted)
            );
            assert_eq!(sample(), fine);
            assert_eq!(document(&b.parts(), full), doc);
        }
        // Applying the same again changes nothing.
        let doc = document(&a.parts(), false);
        let again = apply(&doc, &mut a.parts());
        assert!(again.changed.is_empty() && again.skipped.is_empty() && again.same > 40);
        // Back to the design.
        reset(&mut a.parts());
        assert_eq!(a.tuning, Tuning::default());
        assert!(a.look.color.is_none() && a.look.haunted);
        assert_eq!(document(&a.parts(), false), json!({"version": 1}));
        // Awkward numbers are written short.
        assert_eq!(num(0.15), json!(0.15));
        assert_eq!(num(0.0006), json!(0.0006));
        assert_eq!(num(1.0 / 1.5).as_f64().map(|f| f as f32), Some(1.0 / 1.5));
        assert_eq!(num(2.0), json!(2));
    }

    /// A side given to a kind by name wins over the side of all creatures in the same patch, and the answer
    /// says the others ("the wolves fight for me, everyone else leaves me alone").
    #[test]
    fn own_side_wins_over_all() {
        use crate::targets::Side;
        let mut a = Design::default();
        let r = apply(
            &json!({"creatures": [{"name": "Wolves", "side": "Ally"}],
                "sides": {"creatures": "peaceful", "strangers": "calm"}}),
            &mut a.parts(),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        let side = |t: &Tuning, name: &str| t.kinds()[t.find_kind(name).unwrap()].sides;
        assert_eq!(side(&a.tuning, "wolves"), Sides::pure(Side::Friend));
        assert_eq!(side(&a.tuning, "dog"), Sides::pure(Side::Neutral));
        assert_eq!(a.tuning.strangers(), Sides::pure(Side::Neutral));
        assert!(
            r.changed
                .contains(&"the other creatures are neutral now".to_string()),
            "{:?}",
            r.changed
        );
        // Without a side of its own a kind the same patch adds takes the side of all creatures.
        let r = apply(
            &json!({"creatures": [{"name": "rat"}], "sides": {"creatures": "friend"}}),
            &mut a.parts(),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(side(&a.tuning, "rat"), Sides::pure(Side::Friend));
    }

    /// Sides: a kind's own side (a word or weights) and the `sides` section (every kind, also one the same
    /// patch adds, the strangers, the other players, the two switches) are patched, told, saved where they
    /// live, loaded back and reset; old documents with the tame share and the enemy share still load.
    #[test]
    fn sides_in_the_document() {
        use crate::targets::Side;
        // A reset touches the parameters, which other tests read.
        let _lock = params::test_lock();
        let close = |a: Sides, b: Sides| {
            Side::ALL
                .iter()
                .all(|s| (a.share(*s) - b.share(*s)).abs() < 1e-5)
        };
        let mut a = Design::default();
        let r = apply(
            &json!({"creatures": [{"name": "spider", "side": "friendly"},
                {"name": "dog", "side": {"enemy": 1, "friend": 1}}]}),
            &mut a.parts(),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert!(
            r.changed
                .contains(&"half of the dogs are your friends, half are enemies now".to_string()),
            "{:?}",
            r.changed
        );
        let spider = &a.tuning.kinds()[1];
        assert_eq!(spider.sides, Sides::pure(Side::Friend));
        let saved = document(&a.parts(), false);
        assert_eq!(
            saved.pointer("/creatures/kinds/0/side"),
            Some(&json!({"enemy": 0.5, "friend": 0.5}))
        );
        assert_eq!(
            saved.pointer("/creatures/kinds/1/side"),
            Some(&json!("friend"))
        );
        // The same again changes nothing; a word that is no side is skipped.
        let r = apply(
            &json!({"creatures": [{"name": "spider", "side": "ally"}, {"name": "dog", "side": "purple"}]}),
            &mut a.parts(),
        );
        assert!(r.changed.is_empty(), "{:?}", r.changed);
        assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
        // The groups at once; a kind added by the same patch gets the side of all creatures.
        let r = apply(
            &json!({"creatures": [{"name": "bear"}], "sides": {"creatures": "neutral",
                "strangers": "friend", "players": {"enemy": 1, "neutral": 2, "friend": 1},
                "friendly_fire": true, "provoke": false, "bogus": 1}}),
            &mut a.parts(),
        );
        assert_eq!(r.skipped, vec!["unknown sides field bogus".to_string()]);
        assert!(
            r.changed
                .contains(&"the creatures are neutral now".to_string()),
            "{:?}",
            r.changed
        );
        assert!(
            r.changed
                .contains(&"the strangers are on your side now".to_string())
        );
        assert!(
            r.changed.contains(
                &"half of the other players are neutral, 25 % are on your side, 25 % are enemies now".to_string()
            ),
            "{:?}",
            r.changed
        );
        assert!(r.changed.contains(&"friendly fire is on".to_string()));
        assert!(
            a.tuning
                .kinds()
                .iter()
                .all(|k| k.sides == Sides::pure(Side::Neutral))
        );
        assert_eq!(a.tuning.strangers(), Sides::pure(Side::Friend));
        assert_eq!(a.tuning.get(Knob::RivalNeutral), 0.5);
        assert_eq!(a.tuning.get(Knob::RivalEnemy), 0.5);
        assert!(a.tuning.on(Knob::FriendlyFire) && !a.tuning.on(Knob::Provoke));
        // Saved where each value lives: the strangers in `sides`, the players and switches in `settings`.
        let saved: Value = serde_json::from_str(&document(&a.parts(), false).to_string()).unwrap();
        assert_eq!(saved["sides"], json!({"strangers": "friend"}));
        assert_eq!(
            saved.pointer("/settings/rival_neutral_share"),
            Some(&json!(0.5))
        );
        assert_eq!(saved.pointer("/settings/friendly_fire"), Some(&json!(true)));
        assert_eq!(saved.pointer("/settings/provoke"), Some(&json!(false)));
        assert_eq!(
            saved.pointer("/creatures/kinds/2/side"),
            Some(&json!("neutral"))
        );
        let mut b = Design::default();
        let r = apply(&saved, &mut b.parts());
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(b.tuning, a.tuning);
        let full = document(&a.parts(), true);
        assert_eq!(full.pointer("/sides/strangers"), Some(&json!("friend")));
        assert_eq!(
            full.pointer("/creatures/kinds/0/side"),
            Some(&json!("neutral"))
        );
        // The agent sees the sides of every group.
        let text = SidesPart.schema(&a.parts(), "");
        assert!(text.contains("strangers friends"), "{text}");
        assert!(text.contains("players 25 % enemies"), "{text}");
        // Back to the design: enemies everywhere, players 60 % enemies, no neutrals.
        reset(&mut a.parts());
        assert_eq!(a.tuning, Tuning::default());
        assert_eq!(a.tuning.strangers(), Sides::ENEMY);
        assert!(close(
            a.tuning.players(),
            Sides::new(0.6, 0.0, 0.4).unwrap()
        ));
        assert!(a.tuning.on(Knob::Provoke) && !a.tuning.on(Knob::FriendlyFire));
        // An old document: the tame share and the enemy share as they were.
        let r = apply(
            &json!({"settings": {"tame_share": 0.5, "rival_enemy_share": 0.2}}),
            &mut a.parts(),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(a.tuning.get(Knob::Tame), 0.5);
        assert!(close(
            a.tuning.players(),
            Sides::new(0.2, 0.0, 0.8).unwrap()
        ));
        // Players all neutral keep the enemy share for the day they are not.
        a.tuning.set_players(Sides::pure(Side::Neutral));
        assert_eq!(a.tuning.get(Knob::RivalEnemy), 0.2);
        assert_eq!(a.tuning.players().only(), Some(Side::Neutral));
    }

    /// A wrong document never panics: unknown keys and bad values are skipped and named, numbers out of
    /// range are clamped and said so, the rest of the patch still applies.
    #[test]
    fn apply_clamps_and_skips() {
        let _lock = params::test_lock();
        params::reset();
        let mut d = Design::default();
        let report = apply(
            &json!({
                "version": 1,
                "name": "x",
                "settings": {"gravity": 99, "god_mode": "on", "pets": 2.4, "bogus": 3,
                    "tame_share": "lots", "run_speed": [1], "jump_height": -4},
                "params": {"health_bar_w": -5, "weapon_max_marks": 10.6, "nope": 1, "optic_lens": "nan"},
                "trees": {"color": "#12345", "still": "maybe", "height": 3},
                "creatures_look": {"species": "unicorn", "creature_color": 7, "eye_color": "blue"},
                "weather": {"rain": true}
            }),
            &mut d.parts(),
        );
        assert_eq!(d.tuning.get(Knob::Gravity), Knob::Gravity.range().1);
        assert_eq!(d.tuning.get(Knob::Jump), Knob::Jump.range().0);
        assert!(d.tuning.on(Knob::God));
        assert_eq!(d.tuning.get(Knob::Pets), 2.0);
        assert_eq!(d.tuning.get(Knob::Tame), 0.0);
        assert_eq!(d.tuning.get(Knob::RunSpeed), 1.0);
        assert_eq!(params::get(params::by_id("health_bar_w").unwrap()), 0.0);
        assert_eq!(
            params::get(params::by_id("weapon_max_marks").unwrap()),
            11.0
        );
        assert_eq!(params::get(params::by_id("optic_lens").unwrap()), 0.48);
        assert!(d.look.color.is_none() && d.look.haunted);
        let blue = agent_color(&json!("blue")).unwrap().map(|c| c.1);
        let dog = d.tuning.main_kind();
        assert_eq!(d.tuning.kinds().len(), 1);
        assert_eq!((dog.body.base, dog.body.color), (Species::Dog, None));
        assert_eq!(dog.body.eyes, blue);
        for bad in [
            "unknown setting bogus",
            "tame_share",
            "run_speed",
            "unknown parameter nope",
            "optic_lens",
            "#12345",
            "maybe",
            "unknown trees field height",
            "unicorn",
            "creature_color",
            "unknown weather field rain",
        ] {
            assert!(
                report.skipped.iter().any(|s| s.contains(bad)),
                "{bad} is not in {:?}",
                report.skipped
            );
        }
        assert_eq!(report.skipped.len(), 11);
        assert!(
            report
                .changed
                .contains(&"gravity is 3 times normal (the highest it goes)".to_string()),
            "{:?}",
            report.changed
        );
        assert!(
            report
                .changed
                .iter()
                .any(|c| c.contains("jump height") && c.contains("lowest"))
        );
        // At the limit already: said, not done again.
        let again = apply(&json!({"settings": {"gravity": 50}}), &mut d.parts());
        assert!(again.changed.is_empty());
        assert_eq!(again.skipped, ["gravity is already at its limit of 3"]);
        // Junk of any shape changes nothing.
        for junk in [
            json!(null),
            json!(3),
            json!("settings"),
            json!([1, 2]),
            json!({"settings": 5}),
            json!({"params": [1]}),
            json!({"trees": "red"}),
            json!({"creatures_look": null}),
            json!({"creatures": 5}),
            json!({"creatures": "spiders"}),
            json!({"creatures": {}}),
            json!({"creatures": [3]}),
            json!({"creatures": [{"legs": 3}]}),
            json!({"creatures": [{"name": "!?", "legs": 3}]}),
            json!({"creatures": {"kinds": {"name": "cat"}}}),
            json!({"creatures": [{"name": "dog", "legs": "many", "tentacles": 4}]}),
            json!({"creatures": [{"name": "dog", "base": "unicorn", "color": 7}]}),
            json!({"pet_kind": 4}),
            json!({"pet_kind": "unicorn"}),
            json!({"settings": {"gravity": null}}),
            json!({"settings": {"gravity": {"a": 1}}}),
            json!({"params": {"health_bar_w": "1e999"}}),
        ] {
            let before = d.tuning.clone();
            let report = apply(&junk, &mut d.parts());
            assert!(
                report.changed.is_empty() && !report.skipped.is_empty(),
                "{junk}"
            );
            assert_eq!(d.tuning, before, "{junk}");
        }
        let nothing = apply(&json!({}), &mut d.parts());
        assert_eq!(nothing, Report::default());
        params::reset();
    }

    /// A patch is answered in words: what changed, what was skipped, or that nothing had to change.
    #[test]
    fn reports_in_words() {
        let mut d = Design::default();
        let report = apply(
            &json!({"settings": {"gravity": 0.5, "god_mode": true, "tame_share": 0.25, "pets": 2,
                "creature_bite": 0, "oops": 1}, "trees": {"color": "red", "still": true},
                "creatures_look": {"species": "bears", "eye_color": "natural"}}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            [
                "creature bite strength is zero",
                "god mode is on",
                "gravity is 0.5 times normal",
                "the number of pets is 2",
                "the tame share is 25 percent",
                "every tree is red",
                "the trees hold still",
                "the creatures are bears",
            ]
        );
        assert_eq!(report.same, 1);
        assert_eq!(
            report.confirm(),
            "Done. Creature bite strength is zero, god mode is on, gravity is 0.5 times normal, the number \
             of pets is 2, the tame share is 25 percent, every tree is red and 2 more. I skipped: unknown \
             setting oops."
        );
        let report = apply(&json!({"settings": {"gravity": 0.5}}), &mut d.parts());
        assert_eq!(report.confirm(), "Nothing to change: it is already so.");
        let report = apply(&json!({"settings": {"oops": 1}}), &mut d.parts());
        assert_eq!(
            report.confirm(),
            "I could not change that: unknown setting oops."
        );
    }

    /// The kinds of creatures are a list patched by name: a new name adds a kind, a known one changes only
    /// what the item names, `remove` removes it, the last kind gone brings the designed dog back.
    #[test]
    fn creature_kinds_by_name() {
        let mut d = Design::default();
        let names = |d: &Design| -> Vec<String> {
            d.tuning.kinds().iter().map(|k| k.name.clone()).collect()
        };
        // New kinds join the dog: one by its name's preset, one by its base.
        let report = apply(
            &json!({"creatures": [
                {"name": "Giant Spiders", "size": 4, "legs": 12, "color": "purple"},
                {"name": "shredder", "base": "robots", "heads": 3, "bite": 2.5, "share": 0.5}
            ]}),
            &mut d.parts(),
        );
        assert_eq!(names(&d), ["dog", "giant spiders", "shredder"]);
        // Each tells what it is made of besides its name, share and side.
        assert_eq!(
            report.changed,
            [
                "giant spiders join the dogs",
                "the giant spiders are purple",
                "the giant spiders have twelve legs now",
                "the giant spiders are 4 times their normal size",
                "shredders join the dogs",
                "the bite strength of the shredders is 2.5 times normal",
                "the shredders have three heads now"
            ]
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let spider = &d.tuning.kinds()[1];
        assert_eq!(spider.body.base, Species::Spider);
        assert_eq!((spider.size, spider.body.get(BodyField::Legs)), (4.0, 12.0));
        assert!(spider.body.color.is_some());
        let shredder = &d.tuning.kinds()[2];
        assert_eq!(shredder.body.base, Species::Robot);
        assert_eq!(
            (
                shredder.body.get(BodyField::Heads),
                shredder.bite,
                shredder.share
            ),
            (3.0, 2.5, 0.5)
        );
        assert_eq!(d.tuning.kinds_text(), "dogs, giant spiders and shredders");

        // A known kind keeps what the item does not name; numbers stay in their ranges; the plural, a
        // nested body and other names of a field are read.
        let report = apply(
            &json!({"creatures": [{"name": "shredders", "size": 99, "wingspan": 2,
                "body": {"neck": 1.5, "eyes": 6}, "eyes": "green"}]}),
            &mut d.parts(),
        );
        let shredder = &d.tuning.kinds()[2];
        assert_eq!(shredder.size, creatures::SIZE.1);
        assert_eq!(
            (
                shredder.body.get(BodyField::Heads),
                shredder.bite,
                shredder.share
            ),
            (3.0, 2.5, 0.5)
        );
        assert_eq!(shredder.body.get(BodyField::Wings), 2.0);
        assert_eq!(shredder.body.get(BodyField::NeckLength), 1.5);
        assert_eq!(shredder.body.get(BodyField::EyePairs), 3.0);
        assert!(shredder.body.eyes.is_some());
        assert_eq!(report.changed.len(), 5, "{:?}", report.changed);
        assert!(
            report
                .changed
                .iter()
                .any(|c| c.starts_with("the shredders are 30 times their normal size (the highest")),
            "{:?}",
            report.changed
        );
        assert!(
            report
                .changed
                .contains(&"the eyes of the shredders glow green".to_string())
        );
        // One kind without the list; the same again changes nothing.
        let one = json!({"creatures": {"name": "dog", "legs": 6, "glow": 1}});
        let report = apply(&one, &mut d.parts());
        assert_eq!(report.changed.len(), 2, "{:?}", report.changed);
        assert_eq!(d.tuning.kinds()[0].body.get(BodyField::Legs), 6.0);
        let again = apply(&one, &mut d.parts());
        assert!(again.changed.is_empty() && again.skipped.is_empty() && again.same > 0);
        // A new base gives a kind that preset's body; its colours and strength stay.
        let report = apply(
            &json!({"creatures": [{"name": "giant spiders", "base": "crab"}]}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            ["the giant spiders have the body of a crab"]
        );
        let crab = &d.tuning.kinds()[1];
        assert_eq!(crab.body.base, Species::Crab);
        assert_eq!(
            crab.body.get(BodyField::Legs),
            Body::preset(Species::Crab).get(BodyField::Legs)
        );
        assert!(crab.body.color.is_some() && crab.size == 4.0);
        // The second colour is told of the parts it paints.
        let report = apply(
            &json!({"creatures": [{"name": "dog", "horns": 2, "second_color": "red"}]}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            [
                "the dogs have two horns now",
                "the legs, snouts and horns of the dogs are red"
            ]
        );
        // `reset` makes a kind as designed again, under its name; what the item names besides comes on top.
        let report = apply(
            &json!({"creatures": [{"name": "dog", "reset": true},
                {"name": "giant spiders", "reset": true, "size": 2}]}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            [
                "the dogs are as designed again",
                "the giant spiders are as designed again",
                "the giant spiders are 2 times their normal size"
            ]
        );
        assert_eq!(d.tuning.kinds()[0], Kind::preset(Species::Dog));
        let spiders = &d.tuning.kinds()[1];
        assert_eq!(spiders.body, Body::preset(Species::Crab));
        assert_eq!((spiders.size, spiders.speed), (2.0, 1.0));
        let report = apply(
            &json!({"creatures": [{"name": "giant spiders", "size": 4, "color": "purple"}]}),
            &mut d.parts(),
        );
        assert!(report.skipped.is_empty());
        apply(&one, &mut d.parts());

        // Pets of a kind, by its name as spoken; a kind that is removed takes the choice with it.
        let report = apply(&json!({"pet_kind": "the Shredders"}), &mut d.parts());
        assert_eq!(report.changed, ["your pets are shredders"]);
        assert_eq!(d.tuning.pet_kind().name, "shredder");
        assert_eq!(document(&d.parts(), false)["pet_kind"], json!("shredder"));
        let report = apply(
            &json!({"creatures": [{"name": "shredder", "remove": true},
                {"name": "unicorn", "remove": true}]}),
            &mut d.parts(),
        );
        assert_eq!(report.changed, ["the shredders are gone"]);
        assert_eq!(names(&d), ["dog", "giant spiders"]);
        assert_eq!(d.tuning.pet_kind().name, "dog");
        assert!(document(&d.parts(), false).get("pet_kind").is_none());
        // The object form: `replace` makes the list exactly the items (a kind that stays keeps what its
        // item does not name), `pet_kind` may ride along.
        let report = apply(
            &json!({"creatures": {"replace": true, "pet_kind": "ghost", "kinds": [
                {"name": "giant spiders"}, {"name": "ghost"}]}}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            [
                "the creatures are giant spiders and ghosts",
                "your pets are ghosts"
            ]
        );
        assert_eq!(d.tuning.kinds()[0].size, 4.0);
        assert_eq!(d.tuning.kinds()[1].body.base, Species::Ghost);
        // Removing the last kind brings the designed dog back; so does an empty list that replaces.
        let report = apply(
            &json!({"creatures": [{"name": "ghost", "remove": true},
                {"name": "giant spiders", "remove": true}]}),
            &mut d.parts(),
        );
        assert_eq!(d.tuning, Tuning::default());
        assert_eq!(
            report.changed,
            [
                "the giant spiders are gone",
                "the ghosts are gone",
                "the creatures are dogs"
            ]
        );
        apply(&json!({"creatures": [{"name": "cat"}]}), &mut d.parts());
        apply(
            &json!({"creatures": {"replace": true, "kinds": []}}),
            &mut d.parts(),
        );
        assert_eq!(d.tuning, Tuning::default());
        // No more kinds than there is room for.
        let many: Vec<Value> = (0..20)
            .map(|n| json!({"name": format!("kind {n}")}))
            .collect();
        let report = apply(&json!({ "creatures": many }), &mut d.parts());
        assert_eq!(d.tuning.kinds().len(), creatures::MAX_KINDS);
        assert_eq!(report.skipped.len(), 21 - creatures::MAX_KINDS);
        // Back to the design (not the whole game: the parameters are shared by all tests).
        Creatures.reset(&mut d.parts());
        PetKind.reset(&mut d.parts());
        assert_eq!(d.tuning, Tuning::default());
    }

    /// A document from before the kinds (`creatures_look`: one species and its colours) still loads, and
    /// is written as kinds from then on.
    #[test]
    fn old_creature_documents_load() {
        let mut d = Design::default();
        let report = apply(
            &json!({"version": 1, "creatures_look": {"species": "spider", "creature_color": "pink",
                "eye_color": "green"}}),
            &mut d.parts(),
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let mut changed = report.changed.clone();
        changed.sort();
        assert_eq!(
            changed,
            [
                "the creatures are pink",
                "the creatures are spiders",
                "their eyes glow green"
            ]
        );
        // (Only these parts of the document: the parameters are shared by all tests.)
        let doc = document(&d.parts(), false);
        assert_eq!(
            doc["creatures"],
            json!({"replace": true, "kinds": [
                {"name": "spider", "base": "spider", "color": "pink", "eye_color": "green"}]})
        );
        assert!(doc.get("creatures_look").is_none() && doc.get("pet_kind").is_none());
        // The colours paint every kind there is.
        apply(
            &json!({"creatures": [{"name": "bear"}], "creatures_look": {"creature_color": "natural"}}),
            &mut d.parts(),
        );
        apply(
            &json!({"creatures_look": {"eye_color": "blue"}}),
            &mut d.parts(),
        );
        let kinds = d.tuning.kinds();
        assert_eq!(kinds.len(), 2);
        assert!(kinds.iter().all(|k| k.body.color.is_none()));
        assert!(kinds.iter().all(|k| k.body.eyes == kinds[0].body.eyes));
        assert_eq!(color_text(kinds[1].body.eyes), "blue");
        // The agent's text names the kinds, how to change them, and the old names for all at once.
        let text = schema(&d.parts(), "give the spiders wings");
        for part in [
            "\"name\":\"spider\"",
            "species = spider",
            "creature_color = natural",
            "eye_color = blue",
            "pet_kind = \"spider\"",
            "\"remove\": true",
            "legs: ",
            "hover: ",
            "pack_size: ",
            "giraffe",
        ] {
            assert!(text.contains(part), "{part} is not in {text}");
        }
        // A wish about something else gets the short form.
        let long = Creatures.schema(&d.parts(), "give the spiders wings");
        let short = Creatures.schema(&d.parts(), "make it night");
        assert!(short.contains("species = spider") && !short.contains("hover: "));
        assert!(short.len() + 1500 < long.len());
    }

    /// Games are saved, loaded, listed and deleted in a folder; the watch's title follows; the last game
    /// comes back at the next start and a new game forgets it.
    #[test]
    fn games_are_saved_and_come_back() {
        let _lock = params::test_lock();
        params::reset();
        let dir = folder("files");
        let bar = params::by_id("health_bar_w").unwrap();
        let mut games = Games::at(dir.clone());
        let mut d = Design::default();
        assert!(games.list().is_empty());
        assert_eq!(games.title(), "WATCH");
        assert_eq!(
            run(&GameOp::List, &mut d.parts(), &mut games),
            "No saved games yet. Say: save game as, and a name."
        );
        assert_eq!(
            run(&GameOp::Save(None), &mut d.parts(), &mut games),
            "This game has no name yet. Say: save game as, and a name."
        );
        assert!(
            run(&GameOp::Save(Some("?!".into())), &mut d.parts(), &mut games).contains("could not")
        );

        // A changed game, saved under a name: only the changes are in the file.
        apply(
            &json!({"settings": {"gravity": 0.5, "god_mode": true}, "params": {"health_bar_w": 200},
                "trees": {"color": "red"}}),
            &mut d.parts(),
        );
        touch(&d.parts(), &mut games);
        assert_eq!(games.title(), "WATCH *");
        assert_eq!(
            run(
                &GameOp::Save(Some("Lava World".into())),
                &mut d.parts(),
                &mut games
            ),
            "Saved as Lava World."
        );
        assert_eq!(games.title(), "WATCH - Lava World");
        let file: Value =
            serde_json::from_str(&fs::read_to_string(dir.join("lava-world.json")).unwrap())
                .unwrap();
        assert_eq!(
            file,
            json!({"version": 1, "name": "Lava World", "settings": {"gravity": 0.5, "god_mode": true},
                "params": {"health_bar_w": 200}, "trees": {"color": "red"}})
        );

        // A change marks the game; going back unmarks it; "save the game" keeps the name.
        apply(&json!({"settings": {"pets": 2}}), &mut d.parts());
        touch(&d.parts(), &mut games);
        assert_eq!(games.title(), "WATCH - Lava World *");
        assert!(games.describe().contains("unsaved"));
        apply(&json!({"settings": {"pets": 0}}), &mut d.parts());
        touch(&d.parts(), &mut games);
        assert_eq!(games.title(), "WATCH - Lava World");
        apply(&json!({"settings": {"pets": 2}}), &mut d.parts());
        assert_eq!(
            run(&GameOp::Save(None), &mut d.parts(), &mut games),
            "Saved as Lava World."
        );
        assert!(!games.dirty);

        // A new game is the design and forgets the last game.
        assert_eq!(
            run(&GameOp::New, &mut d.parts(), &mut games),
            "New game. Everything is as designed."
        );
        assert_eq!(d.tuning, Tuning::default());
        assert!(d.look.color.is_none());
        assert_eq!(params::get(bar), 180.0);
        assert_eq!(games.title(), "WATCH");
        assert!(Games::at(dir.clone()).last().is_none());

        // Loading brings every change back, by a name said loosely.
        let said = run(
            &GameOp::Load("the lava world!".into()),
            &mut d.parts(),
            &mut games,
        );
        assert!(
            said.starts_with("Loaded Lava World: ") && said.ends_with("and 2 more."),
            "{said}"
        );
        assert_eq!(d.tuning.get(Knob::Gravity), 0.5);
        assert!(d.tuning.on(Knob::God));
        assert_eq!(d.tuning.get(Knob::Pets), 2.0);
        assert_eq!(params::get(bar), 200.0);
        assert_eq!(
            d.look.color,
            agent_color(&json!("red")).unwrap().map(|c| c.1)
        );
        assert_eq!(games.title(), "WATCH - Lava World");

        // A second game: loading replaces, it does not add up; the list is newest first.
        run(&GameOp::New, &mut d.parts(), &mut games);
        apply(&json!({"settings": {"gravity": 2}}), &mut d.parts());
        run(
            &GameOp::Save(Some("ice city".into())),
            &mut d.parts(),
            &mut games,
        );
        let old = SystemTime::now() - std::time::Duration::from_secs(600);
        fs::File::options()
            .write(true)
            .open(dir.join("lava-world.json"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(games.list(), ["ice city", "Lava World"]);
        assert_eq!(
            run(&GameOp::List, &mut d.parts(), &mut games),
            "Your games: ice city, Lava World."
        );
        run(
            &GameOp::Load("lava world".into()),
            &mut d.parts(),
            &mut games,
        );
        run(&GameOp::Load("ice".into()), &mut d.parts(), &mut games);
        assert_eq!(d.tuning.get(Knob::Gravity), 2.0);
        assert!(!d.tuning.on(Knob::God));
        assert_eq!(params::get(bar), 180.0);
        assert!(d.look.color.is_none());

        // The next start: the last game is back.
        params::reset();
        let (mut next, mut fresh) = (Games::at(dir.clone()), Design::default());
        start(&mut fresh.parts(), &mut next);
        assert_eq!(fresh.tuning.get(Knob::Gravity), 2.0);
        assert_eq!(next.title(), "WATCH - ice city");

        // A name nobody saved: the games are named. Deleting takes the exact name.
        assert_eq!(
            run(&GameOp::Load("moon".into()), &mut d.parts(), &mut games),
            "No game called moon. Your games: ice city, Lava World."
        );
        assert_eq!(
            run(
                &GameOp::Delete("ice cities".into()),
                &mut d.parts(),
                &mut games
            ),
            "No game called ice cities. Your games: ice city, Lava World."
        );
        assert_eq!(
            run(
                &GameOp::Delete("Ice City".into()),
                &mut d.parts(),
                &mut games
            ),
            "Deleted ice city."
        );
        assert_eq!(games.list(), ["Lava World"]);
        assert!(!dir.join("ice-city.json").exists());
        // The deleted game was the one played: it stays as it is, unnamed and unsaved, and no start loads it.
        assert_eq!(games.title(), "WATCH *");
        let (mut next, mut fresh) = (Games::at(dir.clone()), Design::default());
        start(&mut fresh.parts(), &mut next);
        assert_eq!(fresh.tuning, Tuning::default());
        assert_eq!(next.title(), "WATCH");

        // A broken file is listed by its file name and does not load.
        fs::write(dir.join("old-junk.json"), "{ not json").unwrap();
        assert!(games.list().contains(&"old junk".to_string()));
        assert_eq!(
            run(&GameOp::Load("old junk".into()), &mut d.parts(), &mut games),
            "The file of old junk is broken."
        );
        let _ = fs::remove_dir_all(&dir);
        params::reset();
    }

    /// Saved names are found whatever the case, punctuation and "the", and through small slips; a guess
    /// between near names is not made, and deleting takes no slips. File names are plain.
    #[test]
    fn names_are_forgiving() {
        let names = ["Lava World", "ice city", "Level 2"].map(String::from);
        let pick = |want: &str| closest(want, &names, true).map(|i| names[i].as_str());
        assert_eq!(pick("lava world"), Some("Lava World"));
        assert_eq!(pick("The Lava World!"), Some("Lava World"));
        assert_eq!(pick("my game lava-world"), Some("Lava World"));
        assert_eq!(pick("lavaworld"), Some("Lava World"));
        assert_eq!(pick("larva world"), Some("Lava World"));
        assert_eq!(pick("lava word"), Some("Lava World"));
        assert_eq!(pick("ice"), Some("ice city"));
        assert_eq!(pick("ice sity"), Some("ice city"));
        assert_eq!(pick("level 2."), Some("Level 2"));
        assert_eq!(pick("moon"), None);
        assert_eq!(pick("the"), None);
        assert_eq!(pick(""), None);
        let twins = ["cave 1", "cave 2"].map(String::from);
        assert_eq!(closest("cave 3", &twins, true), None);
        assert_eq!(closest("cave", &twins, true), None);
        assert_eq!(closest("cave 2", &twins, true), Some(1));
        assert_eq!(closest("larva world", &names, false), None);
        assert_eq!(closest("lava", &names, false), None);
        assert_eq!(closest("the LAVA-world", &names, false), Some(0));
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(slug("Lava World!"), "lava-world");
        assert_eq!(slug("  --A  b__c "), "a-b-c");
        assert_eq!(slug("?!"), "");
        assert_eq!(slug("CON"), "con-game");
        assert_eq!(slug("com1"), "com1-game");
        assert_eq!(slug("command"), "command");
    }

    /// Undo takes the lines back one by one (the documents come back as they were), redo does them again,
    /// a new line forgets what undo left, only the last `UNDO_STEPS` are kept, a line that only did
    /// something in the world says so, and saving and a new game can be undone too.
    #[test]
    fn city_look_undo_save_and_load() {
        // Undo, new game and load reset to the design, which touches the parameters other tests read.
        let _lock = params::test_lock();
        let dir = folder("city");
        let mut games = Games::at(dir.clone());
        let mut a = Design::default();
        let before = games.snapshot(&a.parts());
        let report = apply(
            &json!({"city": {"palette": "lava", "colors": {"walls": "random"}}}),
            &mut a.parts(),
        );
        assert_eq!(
            report.changed,
            ["lava world", "the buildings have random colours"]
        );
        games.record(before, &a.parts(), false);
        let lava = document(&a.parts(), false);
        assert!(lava["city"]["colors"]["walls"].is_array(), "{lava}");
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(text.starts_with("Undone: "), "{text}");
        assert!(a.tuning.city.designed());
        run(&GameOp::Redo, &mut a.parts(), &mut games);
        assert_eq!(document(&a.parts(), false), lava);
        // Saved with the colours "random" made, loaded the same; a new game is the designed city.
        run(
            &GameOp::Save(Some("lava".into())),
            &mut a.parts(),
            &mut games,
        );
        run(&GameOp::New, &mut a.parts(), &mut games);
        assert!(a.tuning.city.designed());
        let text = run(&GameOp::Load("lava".into()), &mut a.parts(), &mut games);
        assert!(text.starts_with("Loaded lava: "), "{text}");
        assert_eq!(document(&a.parts(), false), lava);
        // An older document without the section loads as designed.
        reset(&mut a.parts());
        apply(
            &json!({"version": 1, "settings": {"gravity": 0.5}}),
            &mut a.parts(),
        );
        assert!(a.tuning.city.designed());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_and_redo() {
        // Undo resets to the design, which touches the parameters other tests read.
        let _lock = params::test_lock();
        let dir = folder("undo");
        let mut games = Games::at(dir.clone());
        let mut a = Design::default();
        let mut docs = vec![document(&a.parts(), true)];
        let line = |a: &mut Design, games: &mut Games, doc: Value| {
            let before = games.snapshot(&a.parts());
            apply(&doc, &mut a.parts());
            games.record(before, &a.parts(), false);
            document(&a.parts(), true)
        };
        docs.push(line(
            &mut a,
            &mut games,
            json!({"creatures": [{"name": "spider", "side": "friend"}]}),
        ));
        docs.push(line(
            &mut a,
            &mut games,
            json!({"sides": {"everyone": "neutral"}}),
        ));
        docs.push(line(
            &mut a,
            &mut games,
            json!({"settings": {"gravity": 0.5}}),
        ));
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(text.starts_with("Undone: gravity"), "{text}");
        assert_eq!(document(&a.parts(), true), docs[2]);
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(text.starts_with("Undone: "), "{text}");
        assert_eq!(document(&a.parts(), true), docs[1]);
        // Redo brings it back; undo again.
        let text = run(&GameOp::Redo, &mut a.parts(), &mut games);
        assert!(text.contains("the spiders are neutral now"), "{text}");
        assert_eq!(document(&a.parts(), true), docs[2]);
        run(&GameOp::Undo, &mut a.parts(), &mut games);
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(text.contains("spiders"), "{text}");
        assert_eq!(document(&a.parts(), true), docs[0]);
        assert_eq!(
            run(&GameOp::Undo, &mut a.parts(), &mut games),
            "Nothing to undo."
        );
        // A new line forgets what undo left.
        line(&mut a, &mut games, json!({"settings": {"god_mode": true}}));
        assert_eq!(
            run(&GameOp::Redo, &mut a.parts(), &mut games),
            "Nothing to redo."
        );
        run(&GameOp::Undo, &mut a.parts(), &mut games);
        // A line that changed nothing is not kept; one that only acted in the world is, and says so.
        let before = games.snapshot(&a.parts());
        games.record(before, &a.parts(), false);
        assert_eq!(
            run(&GameOp::Undo, &mut a.parts(), &mut games),
            "Nothing to undo."
        );
        let before = games.snapshot(&a.parts());
        games.record(before, &a.parts(), true);
        assert!(run(&GameOp::Undo, &mut a.parts(), &mut games).contains("cannot be undone"));
        // Damage in the city stays: a blast alone, and a blast with a change of a setting.
        let before = games.snapshot(&a.parts());
        games.record(before, &a.parts(), true);
        games.damaged();
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(text.ends_with(DAMAGE_STAYS), "{text}");
        let before = games.snapshot(&a.parts());
        a.tuning.set(Knob::DebrisAmount, 2.0);
        games.record(before, &a.parts(), true);
        games.damaged();
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert!(
            text.starts_with("Undone: ") && text.ends_with(DAMAGE_STAYS),
            "{text}"
        );
        assert_eq!(a.tuning.get(Knob::DebrisAmount), 1.0);
        // A rebuild of the city stays, and its undo says so (not the creatures' words).
        let before = games.snapshot(&a.parts());
        games.record(before, &a.parts(), true);
        games.rebuilt();
        let text = run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert_eq!(text, REBUILD_STAYS);
        // Only the last 20 lines.
        for n in 0..25 {
            line(
                &mut a,
                &mut games,
                json!({"settings": {"gravity": 0.2 + 0.1 * n as f32}}),
            );
        }
        let mut undone = 0;
        while run(&GameOp::Undo, &mut a.parts(), &mut games) != "Nothing to undo." {
            undone += 1;
        }
        assert_eq!(undone, UNDO_STEPS);
        assert!(
            (a.tuning.get(Knob::Gravity) - 0.6).abs() < 1e-4,
            "{}",
            a.tuning.get(Knob::Gravity)
        );
        // Saving and a new game are undone too: the name and the document come back, the file stays.
        reset(&mut a.parts());
        line(&mut a, &mut games, json!({"settings": {"pets": 2}}));
        let before = games.snapshot(&a.parts());
        run(
            &GameOp::Save(Some("undo world".into())),
            &mut a.parts(),
            &mut games,
        );
        games.record(before, &a.parts(), false);
        let before = games.snapshot(&a.parts());
        run(&GameOp::New, &mut a.parts(), &mut games);
        games.record(before, &a.parts(), false);
        assert_eq!(a.tuning.get(Knob::Pets), 0.0);
        run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert_eq!(a.tuning.get(Knob::Pets), 2.0);
        assert_eq!(games.name.as_deref(), Some("undo world"));
        assert!(!games.dirty);
        run(&GameOp::Undo, &mut a.parts(), &mut games);
        assert_eq!(games.name, None);
        assert_eq!(games.list(), vec!["undo world".to_string()]);
        reset(&mut a.parts());
        let _ = fs::remove_dir_all(dir);
    }
}
