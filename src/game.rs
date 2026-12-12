//! The game as one JSON document: everything the player changed, by section. `settings` holds every
//! `tuning::Knob` by its id, `params` every fine parameter of `params::DEFS` by its id, `trees` the crown colour
//! and whether the trees hold still, `creatures` the kinds of creatures (a list by name: each kind's base
//! preset, size, share, factors, every number of its body, its colours) and `pet_kind` the kind the pets are
//! (`creatures_look`, the one species and its colours of older documents, still loads).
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
        let report = apply(doc, &mut parts);
        touch(&parts, games);
        report
    }

    /// Carries out a game operation; the watch's answer.
    pub(crate) fn run(&mut self, op: &GameOp) -> String {
        let (mut parts, games) = self.split();
        run(op, &mut parts, games)
    }

    /// Everything back to the design (the game keeps its name).
    pub(crate) fn reset(&mut self) {
        let (mut parts, _) = self.split();
        reset(&mut parts);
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
    /// The watch's answer to a patch: what changed, what was skipped, or why nothing happened.
    pub(crate) fn confirm(&self) -> String {
        let skipped = self.skipped.join("; ");
        if !self.changed.is_empty() {
            let tail = if skipped.is_empty() {
                String::new()
            } else {
                format!(" I skipped: {skipped}.")
            };
            format!("Done. {}.{tail}", capital(&listed(&self.changed, 6)))
        } else if !skipped.is_empty() {
            format!("I could not change that: {skipped}.")
        } else if self.same > 0 {
            "Nothing to change: it is already so.".into()
        } else {
            "Nothing to change.".into()
        }
    }
}

/// The first `n` of a list in words, and how many more there are.
fn listed(list: &[String], n: usize) -> String {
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
const SECTIONS: [&dyn Section; 6] = [
    &Settings,
    &Params,
    &Trees,
    &CreaturesLook,
    &Creatures,
    &PetKind,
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
    for s in SECTIONS {
        if let Some(v) = map.get(s.key()) {
            s.patch(p, v, &mut report);
        }
    }
    for key in map.keys() {
        if !META.contains(&key.as_str()) && !is_section(key) {
            report.skipped.push(format!("unknown part {key}"));
        }
    }
    report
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
    fn json(&self, v: f32) -> Value {
        match self.form {
            Form::Switch => Value::Bool(v > 0.5),
            _ => num(v),
        }
    }

    /// A value of the field in words ("gravity is 0.5 times normal").
    fn words(&self, v: f32) -> String {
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

/// A number as JSON: a whole one without a fraction, any other as the shortest decimal that reads back the
/// same.
fn num(v: f32) -> Value {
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
fn plain(v: f32) -> String {
    if v != 0.0 && v.abs() < 0.01 {
        v.to_string()
    } else {
        params::short(v)
    }
}

/// A patch value as short text, for a report.
fn brief(v: &Value) -> String {
    let text = v.to_string();
    if text.chars().count() > 30 {
        format!("{}...", text.chars().take(30).collect::<String>())
    } else {
        text
    }
}

/// A section's JSON from its table: null when nothing differs from the design and not everything is asked for.
fn object(map: Map<String, Value>, full: bool) -> Value {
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

    fn schema(&self, p: &Parts, _line: &str) -> String {
        format!(
            "Settings (name = current value: meaning; range; a factor is times the normal value, 1 = \
             normal):\n{}",
            fields_schema(knob_fields().iter(), p.tuning)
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
        let fine = params::relevant(line, 30);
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
fn kind_json(kind: &Kind, full: bool) -> Value {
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
    Value::Object(map)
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
    if !field_patch(&kind_fields(kind), kind, id, value, report) {
        return false;
    }
    if report.changed.len() > told
        && let Some(words) = kind_words(kind, who, id)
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
/// are metal now", "the birds fly 2 m up"); None: the plain words of the field's table.
fn kind_words(kind: &Kind, who: &str, id: &str) -> Option<String> {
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
        // What a new kind is made of is not told field by field.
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
        kind_patch(&mut kind, map, &mut fields);
        if known {
            inner.changed.append(&mut fields.changed);
            inner.same += fields.same;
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
        let about = lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| CREATURE_WORDS.contains(&w) || Species::from_word(w).is_some())
            || t.kinds().iter().any(|k| lower.contains(&k.name));
        if !about {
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
fn distance(a: &str, b: &str) -> usize {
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
                let report = apply(&doc, p);
                games.settle(document(p, false));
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
        GameOp::New => {
            reset(p);
            games.forget();
            games.settle(document(p, false));
            "New game. Everything is as designed.".into()
        }
    }
}

/// The start of the game: the game saved or loaded last comes back.
fn start(p: &mut Parts, games: &mut Games) {
    if let Some(doc) = games.last() {
        apply(&doc, p);
        games.settle(document(p, false));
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
                Unit::Switch => 1.0,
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
                    2 + KindField::COUNT + BodyField::COUNT + KIND_COLORS.len()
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
            "unknown part weather",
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
        assert_eq!(
            report.changed,
            ["giant spiders join the dogs", "shredders join the dogs"]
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
}
