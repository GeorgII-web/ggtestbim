//! The colours and words of the rest of the world that no knob holds (`WorldLook`, the `world` section of the
//! game document): the cars' colours (none: the random paints as designed; one; several in turn), the
//! strangers' body and eye colour (none: as designed; a friend's green eyes stay unless an eye colour is set),
//! the flashlight's, the light sticks' and the artifacts' colour, and the dogs' director style (none: the
//! director chooses, `director`; one of `Style::ALL`: that style always). The numbers of these things (how
//! many cars, their size and speed, the strangers' size, the lights' brightness, the screen's parts) are
//! knobs of `tuning`. `WorldSection` writes, patches, resets and explains it; the modules read it live.

use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::commands::{agent_color, color_text};
use crate::director::Style;
use crate::game::{Parts, Report, Section, brief, object};

/// The world's own colours and the director's style; all None or empty as designed.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct WorldLook {
    /// The cars' paint, in turn over the new cars; empty: the random paints.
    pub(crate) car_colors: Vec<Color>,
    /// The strangers' body (designed: nearly black).
    pub(crate) stranger_color: Option<Color>,
    /// The strangers' eyes, friends' too (designed: pale yellow, a friend's green).
    pub(crate) stranger_eyes: Option<Color>,
    /// The flashlight's light (designed: warm white).
    pub(crate) flashlight: Option<Color>,
    /// The light sticks' glow and light (designed: green).
    pub(crate) sticks: Option<Color>,
    /// The artifacts' glow and light (designed: violet).
    pub(crate) artifacts: Option<Color>,
    /// The dogs' style fixed by the player; None: the director chooses.
    pub(crate) director: Option<Style>,
}

/// The colour fields: id, the getter and setter of the colour, and the words for it set and as designed.
type ColorRow = (
    &'static str,
    fn(&WorldLook) -> Option<Color>,
    fn(&mut WorldLook, Option<Color>),
    &'static str,
    &'static str,
);

/// Every one-colour field of `WorldLook`. The words: "{}" is the colour's name.
const COLORS: [ColorRow; 5] = [
    (
        "stranger_color",
        |w| w.stranger_color,
        |w, c| w.stranger_color = c,
        "the strangers are {}",
        "the strangers are dark again",
    ),
    (
        "stranger_eyes",
        |w| w.stranger_eyes,
        |w, c| w.stranger_eyes = c,
        "the strangers' eyes are {}",
        "the strangers' eyes are as designed again",
    ),
    (
        "flashlight_color",
        |w| w.flashlight,
        |w, c| w.flashlight = c,
        "the flashlight shines {}",
        "the flashlight shines white again",
    ),
    (
        "light_stick_color",
        |w| w.sticks,
        |w, c| w.sticks = c,
        "the light sticks glow {}",
        "the light sticks glow green again",
    ),
    (
        "artifact_color",
        |w| w.artifacts,
        |w, c| w.artifacts = c,
        "the artifacts glow {}",
        "the artifacts glow violet again",
    ),
];

/// Other names the agent may use for a field.
const ALIASES: [(&str, &str); 10] = [
    ("car_color", "car_colors"),
    ("cars", "car_colors"),
    ("stranger_body", "stranger_color"),
    ("stranger_eye_color", "stranger_eyes"),
    ("flashlight", "flashlight_color"),
    ("stick_color", "light_stick_color"),
    ("light_sticks", "light_stick_color"),
    ("artifacts", "artifact_color"),
    ("artifact_colour", "artifact_color"),
    ("style", "director"),
];

/// The colours in words: "red", "red and yellow", "red, yellow and blue".
pub(crate) fn colors_text(colors: &[Color]) -> String {
    let names: Vec<String> = colors.iter().map(|c| color_text(Some(*c))).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// A list of colours from the agent: one colour, a list, or "red and yellow" / "red, blue"; "natural" (or an
/// empty list) is none. None when a part is no colour.
fn colors_of(v: &Value) -> Option<Vec<Color>> {
    let items: Vec<Value> = match v {
        Value::Array(list) => list.clone(),
        Value::String(s) => s
            .replace(" and ", ",")
            .split(',')
            .map(|p| Value::String(p.trim().to_string()))
            .filter(|p| p.as_str() != Some(""))
            .collect(),
        _ => return None,
    };
    let mut out = Vec::new();
    for item in &items {
        match agent_color(item)? {
            Some((_, c)) => out.push(c),
            None if items.len() == 1 => return Some(Vec::new()),
            None => return None,
        }
    }
    out.truncate(8);
    Some(out)
}

/// The director's style from a word: Some(None) for automatic, Some(Some(style)) for a fixed one.
pub(crate) fn director_of(word: &str) -> Option<Option<Style>> {
    let w = word.trim().to_lowercase();
    match w.as_str() {
        "auto" | "automatic" | "director" | "adaptive" | "none" | "natural" | "default"
        | "normal" | "designed" => Some(None),
        "hunters" | "hunter" | "hunt" | "aggressive" => Some(Some(Style::Hunters)),
        "stalkers" | "stalker" | "stalk" | "sneaky" => Some(Some(Style::Stalkers)),
        "lull" | "rest" | "calm" | "easy" | "break" => Some(Some(Style::Lull)),
        "balanced" => Some(Some(Style::Balanced)),
        _ => None,
    }
}

/// The section's JSON: every field (`full`), else those that differ from the design.
pub(crate) fn json(w: &WorldLook, full: bool) -> Value {
    let mut map = Map::new();
    if full || !w.car_colors.is_empty() {
        let list: Vec<Value> = w
            .car_colors
            .iter()
            .map(|c| Value::String(color_text(Some(*c))))
            .collect();
        map.insert("car_colors".into(), Value::Array(list));
    }
    for (id, get, _, _, _) in COLORS {
        if full || get(w).is_some() {
            map.insert(id.into(), color_text(get(w)).into());
        }
    }
    if full || w.director.is_some() {
        let name = w
            .director
            .map_or("auto".to_string(), |s| s.name().to_lowercase());
        map.insert("director".into(), name.into());
    }
    object(map, full)
}

/// Patches the world's colours and the director's style; what changed goes into the report in words.
pub(crate) fn patch(w: &mut WorldLook, v: &Value, report: &mut Report) {
    let Some(map) = v.as_object() else {
        report.skipped.push(format!(
            "world: {} is not a list of names and values",
            brief(v)
        ));
        return;
    };
    for (key, value) in map {
        let id = ALIASES
            .iter()
            .find(|a| a.0 == key)
            .map_or(key.as_str(), |a| a.1);
        if id == "car_colors" {
            match colors_of(value) {
                Some(c) if c == w.car_colors => report.same += 1,
                Some(c) => {
                    report.changed.push(match c.len() {
                        0 => "the cars have their random colours again".into(),
                        1 => format!("the cars are {}", colors_text(&c)),
                        _ => format!("the cars are {} in turn", colors_text(&c)),
                    });
                    w.car_colors = c;
                }
                None => report
                    .skipped
                    .push(format!("car_colors: {} is not a colour", brief(value))),
            }
        } else if id == "director" {
            match value.as_str().and_then(director_of) {
                Some(s) if s == w.director => report.same += 1,
                Some(s) => {
                    report.changed.push(match s {
                        Some(style) => {
                            format!("the dogs play {} now", style.name().to_lowercase())
                        }
                        None => "the director chooses the dogs' style again".into(),
                    });
                    w.director = s;
                }
                None => report.skipped.push(format!(
                    "director: {} is not auto, hunters, stalkers, lull or balanced",
                    brief(value)
                )),
            }
        } else if let Some((_, get, set, words, natural)) = COLORS.iter().find(|r| r.0 == id) {
            match agent_color(value) {
                Some(c) if c.map(|c| c.1) == get(w) => report.same += 1,
                Some(c) => {
                    set(w, c.map(|c| c.1));
                    report.changed.push(match c {
                        Some((name, _)) => words.replace("{}", name),
                        None => (*natural).into(),
                    });
                }
                None => report
                    .skipped
                    .push(format!("{id}: {} is not a colour", brief(value))),
            }
        } else {
            report.skipped.push(format!("unknown world field {key}"));
        }
    }
}

/// `world`: the cars' colours, the strangers', the lights' and the artifacts' colour, the director's style.
pub(crate) struct WorldSection;

impl Section for WorldSection {
    fn key(&self) -> &'static str {
        "world"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        json(&p.tuning.world, full)
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        patch(&mut p.tuning.world, v, report);
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.world = WorldLook::default();
    }

    /// Only for a wish about the rest of the world (`tuning::about_world`): the other prompts stay short.
    fn schema(&self, p: &Parts, line: &str) -> String {
        if !crate::tuning::about_world(line) {
            return String::new();
        }
        format!(
            "World colours now, under \"world\" (a colour name, \"#rrggbb\" or \"natural\" = as designed): \
             {}. car_colors is a list the new cars take in turn (\"natural\": random paints); director: auto \
             (the director adapts the dogs) or hunters, stalkers, lull, balanced (that style always). Example: \
             {{\"world\": {{\"car_colors\": [\"red\", \"yellow\"], \"director\": \"lull\"}}}}\n",
            json(&p.tuning.world, true)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Design, apply, document};
    use serde_json::json;

    /// Every field comes back from the document, saved (only the changes) and in full; the design writes
    /// nothing; colours in turn keep their order; wrong values are skipped and named.
    #[test]
    fn world_round_trip() {
        let mut d = Design::default();
        assert_eq!(json(&d.tuning.world, false), Value::Null);
        let patch = json!({"world": {
            "car_colors": "red and yellow and blue",
            "stranger_color": "white",
            "stranger_eyes": "#00ff80",
            "flashlight_color": "red",
            "light_stick_color": "blue",
            "artifact_color": "green",
            "director": "hunters"
        }});
        let report = apply(&patch, &mut d.parts());
        assert!(report.skipped.is_empty(), "{report:?}");
        assert!(
            report
                .changed
                .contains(&"the cars are red, yellow and blue in turn".to_string())
        );
        assert!(
            report
                .changed
                .contains(&"the dogs play hunters now".to_string())
        );
        assert_eq!(d.tuning.world.car_colors.len(), 3);
        assert_eq!(d.tuning.world.director, Some(Style::Hunters));
        for full in [false, true] {
            let doc = document(&d.parts(), full);
            let mut e = Design::default();
            apply(&doc, &mut e.parts());
            assert_eq!(e.tuning.world, d.tuning.world, "full {full}");
        }
        let saved = document(&d.parts(), false);
        assert_eq!(
            saved["world"]["car_colors"],
            json!(["red", "yellow", "blue"])
        );
        assert_eq!(saved["world"]["director"], "hunters");

        // Back to the design, word by word; nothing left in the saved document.
        let back = json!({"world": {"car_colors": "natural", "stranger_color": "natural",
            "stranger_eyes": "natural", "flashlight": "natural", "stick_color": "natural",
            "artifacts": "natural", "style": "auto"}});
        let report = apply(&back, &mut d.parts());
        assert!(report.skipped.is_empty(), "{report:?}");
        assert!(
            report
                .changed
                .contains(&"the director chooses the dogs' style again".to_string())
        );
        assert_eq!(d.tuning.world, WorldLook::default());
        assert_eq!(document(&d.parts(), false), json!({"version": 1}));

        // Wrong values change nothing and are named.
        let report = apply(
            &json!({"world": {"car_colors": ["red", "plaid"], "director": "chess", "bogus": 1}}),
            &mut d.parts(),
        );
        assert_eq!(report.skipped.len(), 3, "{report:?}");
        assert_eq!(d.tuning.world, WorldLook::default());
    }

    /// Colours in words, the director's words, the prompt only for a wish about the world.
    #[test]
    fn world_words() {
        let red = Color::srgb(0.85, 0.1, 0.1);
        assert_eq!(colors_of(&json!("natural")), Some(Vec::new()));
        assert_eq!(colors_of(&json!([])), Some(Vec::new()));
        assert_eq!(colors_of(&json!("red, blue")).map(|c| c.len()), Some(2));
        assert_eq!(colors_of(&json!(3)), None);
        assert_eq!(colors_text(&[]), "");
        assert!(!colors_text(&[red]).is_empty());
        assert_eq!(director_of("Stalkers"), Some(Some(Style::Stalkers)));
        assert_eq!(director_of("automatic"), Some(None));
        assert_eq!(director_of("normal"), Some(None));
        assert_eq!(director_of("balanced"), Some(Some(Style::Balanced)));
        assert_eq!(director_of("chess"), None);
        let mut d = Design::default();
        let schema = WorldSection.schema(&d.parts(), "make the cars red");
        assert!(schema.contains("car_colors"));
        assert!(
            WorldSection
                .schema(&d.parts(), "giant purple spiders")
                .is_empty()
        );
    }
}
