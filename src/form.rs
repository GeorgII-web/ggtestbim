//! The city's form: which building styles stand in the city and how often (`Style` by weight: plain blocks,
//! stepped setbacks, pyramids, slender towers, buildings on stilts, bunkers, ruins), which roofs they carry
//! (`Roof` by weight: flat, tiers, spires, gables, open roofs without a parapet), the windows
//! (width, height, share of the window places used), the doors (width), how much of its block a building
//! fills (`footprint`), the most floors a building has (`max_floors`, up to 60), the trees in the parks
//! (count, size up to giant), the benches, how many of the blocks without a building are parks or plazas,
//! and the share of window columns with balconies. As designed the city mixes the styles and roofs and a
//! quarter of the window columns have balconies; tests and scripted runs build the classic city (blocks,
//! flat roofs, no balconies: `CityForm::classic`), the one their checks know.
//! `CityForm` lives in `Tuning` (`Tuning::form`) next to the look; `level` reads it through `City`, and a
//! change rebuilds the loaded world. The game document keeps it in the `city` section under `form`:
//! `{"styles": {"blocks": 1, "pyramid": 0, ...}, "roofs": {...}, "windows": {"width", "height", "share"},
//! "doors": {"width"}, "footprint", "max_floors", "trees": {"count", "size"}, "benches", "parks", "plazas", "balconies"}`.
//! Styles and roofs are weights 0-10 (an object changes the weights it names; one word or a list makes
//! those the only ones, with equal weights; "mixed" gives every one the same weight). Saving writes only what
//! differs from the design, a weight table whole.

use std::borrow::Cow;

use serde_json::{Map, Value};

use crate::game::{Field, Form, Report, brief, fields_json, fields_patch, fields_schema, object};

/// The highest weight a style or roof can have.
const MOST_WEIGHT: f32 = 10.0;

/// One of the things a weight table chooses among (a building style, a roof form).
pub(crate) trait Choice: Copy + PartialEq + 'static {
    /// Every one, in the document's order; the first is the classic city's only one.
    const ALL: &'static [Self];
    /// The designed weights, in `ALL` order (a mix; `classic` the first alone).
    const DESIGN: &'static [f32];
    /// Its name in the document.
    fn id(self) -> &'static str;
    /// How the watch says it: of the buildings after "are" ("pyramids", "on stilts"), of the roofs with its
    /// verb ("have spires", "are flat").
    fn said(self) -> &'static str;
    /// What it is, for the AI agent.
    fn meaning(self) -> &'static str;
    /// Other words for it.
    fn words(self) -> &'static [&'static str];

    /// The one a word names: its id, its plural or a near word.
    fn from_word(word: &str) -> Option<Self> {
        let w = word.trim().to_lowercase().replace([' ', '-'], "_");
        let bare = w.strip_suffix('s').unwrap_or(&w);
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.id() == w || c.id() == bare || c.words().contains(&w.as_str()))
    }
}

/// A building style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style {
    /// The plain building: a rectangular core, rooms, a stairwell to a walkable roof, wings.
    Blocks,
    /// Setbacks: the core shrinks by a 2-5 m step every 1-2 floors; the terraces are walkable roofs.
    Stepped,
    /// A stepped building that shrinks every floor to a small top.
    Pyramid,
    /// A thin tower on a small footprint, one room per floor.
    Slender,
    /// The ground floor open on pillars, the stairwell in a small core down to the street.
    Stilts,
    /// 1-2 floors, thick walls, slit windows, a heavy parapet.
    Bunker,
    /// A block with its upper floors broken: no roof, walls and floor pieces missing.
    Ruin,
}

impl Choice for Style {
    const ALL: &'static [Style] = &[
        Style::Blocks,
        Style::Stepped,
        Style::Pyramid,
        Style::Slender,
        Style::Stilts,
        Style::Bunker,
        Style::Ruin,
    ];
    const DESIGN: &'static [f32] = &[10.0, 4.0, 2.0, 3.0, 2.0, 1.0, 0.0];

    fn id(self) -> &'static str {
        match self {
            Style::Blocks => "blocks",
            Style::Stepped => "stepped",
            Style::Pyramid => "pyramid",
            Style::Slender => "slender",
            Style::Stilts => "stilts",
            Style::Bunker => "bunker",
            Style::Ruin => "ruin",
        }
    }

    fn said(self) -> &'static str {
        match self {
            Style::Blocks => "plain blocks",
            Style::Stepped => "stepped",
            Style::Pyramid => "pyramids",
            Style::Slender => "slender towers",
            Style::Stilts => "on stilts",
            Style::Bunker => "bunkers",
            Style::Ruin => "ruins",
        }
    }

    fn meaning(self) -> &'static str {
        match self {
            Style::Blocks => "a box, rooms, wings",
            Style::Stepped => "setbacks, walkable terraces",
            Style::Pyramid => "shrinks every floor",
            Style::Slender => "thin tower",
            Style::Stilts => "open ground floor, pillars",
            Style::Bunker => "1-2 floors, thick walls",
            Style::Ruin => "broken top, no roof",
        }
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Style::Blocks => &["block", "box", "boxes", "plain", "normal", "cube", "cubes"],
            Style::Stepped => &[
                "steps",
                "setback",
                "setbacks",
                "terraced",
                "step",
                "wedding_cake",
            ],
            Style::Pyramid => &["pyramids", "ziggurat", "ziggurats", "pyramidal"],
            Style::Slender => &["thin", "needle", "needles", "slim", "skinny", "narrow"],
            Style::Stilts => &[
                "stilt",
                "pillars",
                "raised",
                "on_stilts",
                "piloti",
                "pilotis",
            ],
            Style::Bunker => &[
                "bunkers",
                "fortress",
                "fortresses",
                "fort",
                "forts",
                "blockhouse",
            ],
            Style::Ruin => &[
                "ruins",
                "ruined",
                "broken",
                "destroyed",
                "wrecked",
                "derelict",
            ],
        }
    }
}

/// A roof form on top of the walkable roof.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Roof {
    /// The plain roof: walkable, with a parapet.
    Flat,
    /// 2-3 shrinking box tiers on the roof.
    Tiers,
    /// A tall thin stack of shrinking boxes.
    Spire,
    /// A ridge of long boxes stepping up from two sides.
    Gable,
    /// Walkable, no parapet.
    Open,
}

impl Choice for Roof {
    const ALL: &'static [Roof] = &[
        Roof::Flat,
        Roof::Tiers,
        Roof::Spire,
        Roof::Gable,
        Roof::Open,
    ];
    const DESIGN: &'static [f32] = &[3.0, 2.0, 1.0, 3.0, 1.0];

    fn id(self) -> &'static str {
        match self {
            Roof::Flat => "flat",
            Roof::Tiers => "tiers",
            Roof::Spire => "spire",
            Roof::Gable => "gable",
            Roof::Open => "open",
        }
    }

    fn said(self) -> &'static str {
        match self {
            Roof::Flat => "are flat",
            Roof::Tiers => "have tiers",
            Roof::Spire => "have spires",
            Roof::Gable => "have gables",
            Roof::Open => "are open, without a parapet",
        }
    }

    fn meaning(self) -> &'static str {
        match self {
            Roof::Flat => "parapet",
            Roof::Tiers => "2-3 boxes on top",
            Roof::Spire => "tall spire",
            Roof::Gable => "ridge",
            Roof::Open => "no parapet",
        }
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Roof::Flat => &["flat_roof", "flat_roofs", "plain"],
            Roof::Tiers => &["tier", "tiered", "stacked", "crown", "crowns"],
            Roof::Spire => &[
                "spires", "pointed", "needle", "spike", "spikes", "steeple", "steeples",
            ],
            Roof::Gable => &[
                "gables", "gabled", "ridge", "pitched", "slanted", "sloped", "peaked",
            ],
            Roof::Open => &["no_parapet", "without_parapet", "bare", "none"],
        }
    }
}

/// The form of the city (see the module doc). As designed: a mix of styles and roofs (`Choice::DESIGN`), a
/// quarter of the window columns with balconies, every other number 1 (the most floors 18, the tallest towers
/// of the design). The classic city (`classic`) is blocks with flat roofs and no balconies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CityForm {
    /// Weights of the building styles, in `Style::ALL` order.
    pub(crate) styles: [f32; 7],
    /// Weights of the roof forms, in `Roof::ALL` order.
    pub(crate) roofs: [f32; 5],
    /// The numbers, by the `NUMBERS` rows.
    nums: [f32; 12],
}

/// The numbers of the form: (place in the document: object key or "" at the top, id, label for the watch,
/// meaning for the agent, form, lowest, highest, design).
type Number = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Form,
    f32,
    f32,
    f32,
);

/// Every number of the form; their index is their place in `CityForm::nums`.
const NUMBERS: [Number; 12] = [
    (
        "windows",
        "width",
        "the window width",
        "window width",
        Form::Factor,
        0.3,
        2.0,
        1.0,
    ),
    (
        "windows",
        "height",
        "the window height",
        "window height",
        Form::Factor,
        0.3,
        2.0,
        1.0,
    ),
    (
        "windows",
        "share",
        "the share of windows",
        "share of the window places used, 0 = no windows",
        Form::Share,
        0.0,
        1.0,
        1.0,
    ),
    (
        "doors",
        "width",
        "the door width",
        "door width",
        Form::Factor,
        0.8,
        1.6,
        1.0,
    ),
    (
        "",
        "footprint",
        "the building footprint",
        "how much of its block a building fills",
        Form::Factor,
        0.4,
        1.0,
        1.0,
    ),
    (
        "",
        "max_floors",
        "the most floors of a building",
        "floors of the tallest towers (over 30 cost frame rate)",
        Form::Whole,
        2.0,
        60.0,
        18.0,
    ),
    (
        "trees",
        "count",
        "the number of trees",
        "trees per park",
        Form::Factor,
        0.0,
        4.0,
        1.0,
    ),
    (
        "trees",
        "size",
        "the tree size",
        "tree size (5 = giant trees)",
        Form::Factor,
        0.3,
        6.0,
        1.0,
    ),
    (
        "",
        "benches",
        "the number of benches",
        "benches per park",
        Form::Factor,
        0.0,
        3.0,
        1.0,
    ),
    (
        "",
        "parks",
        "the share of parks",
        "parks among the blocks without a building",
        Form::Factor,
        0.0,
        4.0,
        1.0,
    ),
    (
        "",
        "plazas",
        "the share of plazas",
        "plazas among the blocks without a building",
        Form::Factor,
        0.0,
        4.0,
        1.0,
    ),
    (
        "",
        "balconies",
        "the share of balconies",
        "share of the window columns with balconies, 0 = none",
        Form::Share,
        0.0,
        1.0,
        BALCONIES,
    ),
];

/// The designed share of the window columns with balconies (none in the classic city).
const BALCONIES: f32 = 0.25;

/// The index of the balconies in `NUMBERS`.
const BALCONY_ROW: usize = 11;

/// The classic city is the design in tests and scripted runs: their checks know its streets and buildings.
fn classic_design() -> bool {
    cfg!(test) || crate::script::on()
}

/// A number's design: its row's, the balconies none in the classic city.
fn number_design(i: usize) -> f32 {
    if i == BALCONY_ROW && classic_design() {
        0.0
    } else {
        NUMBERS[i].7
    }
}

/// The objects of the document that hold numbers, in its order.
const OBJECTS: [&str; 3] = ["windows", "doors", "trees"];

impl Default for CityForm {
    fn default() -> Self {
        if classic_design() {
            CityForm::classic()
        } else {
            CityForm::varied()
        }
    }
}

/// The designed weights of a table (`Choice::DESIGN`; the classic city's, the first alone, in tests and
/// scripted runs).
fn design<C: Choice, const N: usize>() -> [f32; N] {
    let mut w = [0.0; N];
    if classic_design() {
        w[0] = 1.0;
    } else {
        w.copy_from_slice(C::DESIGN);
    }
    w
}

impl CityForm {
    /// The window width factor.
    pub(crate) fn window_width(&self) -> f32 {
        self.nums[0]
    }

    /// The window height factor.
    pub(crate) fn window_height(&self) -> f32 {
        self.nums[1]
    }

    /// The share of the window places that get a window (1 as designed, 0 none).
    pub(crate) fn window_share(&self) -> f32 {
        self.nums[2]
    }

    /// The door width factor.
    pub(crate) fn door_width(&self) -> f32 {
        self.nums[3]
    }

    /// How much of its block a building fills (1 as designed).
    pub(crate) fn footprint(&self) -> f32 {
        self.nums[4]
    }

    /// The floors of the tallest towers (18 as designed).
    pub(crate) fn max_floors(&self) -> u32 {
        self.nums[5] as u32
    }

    /// The number of trees per park, a factor.
    pub(crate) fn tree_count(&self) -> f32 {
        self.nums[6]
    }

    /// The tree size factor.
    pub(crate) fn tree_size(&self) -> f32 {
        self.nums[7]
    }

    /// The number of benches per park, a factor.
    pub(crate) fn benches(&self) -> f32 {
        self.nums[8]
    }

    /// The parks' weight among the blocks without a building, a factor.
    pub(crate) fn parks(&self) -> f32 {
        self.nums[9]
    }

    /// The plazas' weight among the blocks without a building, a factor.
    pub(crate) fn plazas(&self) -> f32 {
        self.nums[10]
    }

    /// The share of the window columns with balconies (0 none).
    pub(crate) fn balconies(&self) -> f32 {
        self.nums[BALCONY_ROW]
    }

    /// The game's design: a mix of styles and roofs, balconies.
    pub(crate) fn varied() -> CityForm {
        let mut f = CityForm {
            styles: [0.0; 7],
            roofs: [0.0; 5],
            nums: NUMBERS.map(|n| n.7),
        };
        f.styles.copy_from_slice(Style::DESIGN);
        f.roofs.copy_from_slice(Roof::DESIGN);
        f
    }

    /// The classic city: plain blocks with flat roofs, no balconies (the city before styles and roofs).
    pub(crate) fn classic() -> CityForm {
        let mut f = CityForm {
            styles: [0.0; 7],
            roofs: [0.0; 5],
            nums: NUMBERS.map(|n| n.7),
        };
        f.styles[0] = 1.0;
        f.roofs[0] = 1.0;
        f.nums[BALCONY_ROW] = 0.0;
        f
    }

    /// The form a district builds with (`districts::Mods`): its factors on the trees per park, their size and
    /// the plazas' weight, kept in their ranges, and ruins given that share of all the styles' weights.
    pub(crate) fn in_area(&self, m: &crate::districts::Mods) -> CityForm {
        let mut f = *self;
        for (i, k) in [(6, m.trees), (7, m.tree_size), (10, m.plazas)] {
            f.nums[i] = (f.nums[i] * k).clamp(NUMBERS[i].5, NUMBERS[i].6);
        }
        if m.ruins > 0.0 {
            let total: f32 = f.styles.iter().sum();
            f.styles[Style::Ruin as usize] += total * m.ruins;
        }
        f
    }

    /// Everything as designed.
    pub(crate) fn designed(&self) -> bool {
        *self == CityForm::default()
    }

    /// The form with only this style and the designed rest (for tests and checks).
    #[cfg(test)]
    pub(crate) fn only(style: Style, roof: Roof) -> CityForm {
        let mut f = CityForm {
            styles: [0.0; 7],
            roofs: [0.0; 5],
            ..CityForm::default()
        };
        f.styles[style as usize] = 1.0;
        f.roofs[roof as usize] = 1.0;
        f
    }

    /// Every style and every roof with the same weight (for tests).
    #[cfg(test)]
    pub(crate) fn mixed() -> CityForm {
        CityForm {
            styles: [1.0; 7],
            roofs: [1.0; 5],
            ..CityForm::default()
        }
    }

    /// Sets a number by its id (as the document has it, "windows.share" or "footprint"), kept in its range.
    #[cfg(test)]
    pub(crate) fn with(mut self, id: &str, v: f32) -> CityForm {
        let i = NUMBERS
            .iter()
            .position(|n| {
                (if n.0.is_empty() {
                    n.1.to_string()
                } else {
                    format!("{}.{}", n.0, n.1)
                }) == id
            })
            .expect("a number of the form");
        self.nums[i] = v.clamp(NUMBERS[i].5, NUMBERS[i].6);
        self
    }

    /// The JSON under `city.form`: every value (`full`), else what differs from the design (null when
    /// nothing does); a weight table is written whole.
    pub(crate) fn json(&self, full: bool) -> Value {
        let mut map = Map::new();
        if full || self.styles != design::<Style, 7>() {
            map.insert("styles".into(), weights_json::<Style>(&self.styles));
        }
        if full || self.roofs != design::<Roof, 5>() {
            map.insert("roofs".into(), weights_json::<Roof>(&self.roofs));
        }
        for (key, value) in fields_json(&fields(""), self, full) {
            map.insert(key, value);
        }
        for key in OBJECTS {
            let part = fields_json(&fields(key), self, full);
            if full || !part.is_empty() {
                map.insert(key.into(), Value::Object(part));
            }
        }
        object(map, full)
    }
}

/// The rows of the numbers in one object of the document ("" the top level).
fn fields(place: &str) -> Vec<Field<CityForm>> {
    NUMBERS
        .iter()
        .enumerate()
        .filter(|(_, n)| n.0 == place)
        .map(
            |(i, &(_, id, label, meaning, form, lo, hi, default))| Field {
                id,
                label: Cow::Borrowed(label),
                meaning,
                form,
                lo,
                hi,
                default: if i == BALCONY_ROW {
                    number_design(i)
                } else {
                    default
                },
                tag: i,
                get: |f: &CityForm, i| f.nums[i],
                set: |f: &mut CityForm, i, v| f.nums[i] = v,
            },
        )
        .collect()
}

/// A weight table as JSON: every name with its weight.
fn weights_json<C: Choice>(w: &[f32]) -> Value {
    Value::Object(
        C::ALL
            .iter()
            .zip(w)
            .map(|(c, v)| (c.id().to_string(), num(*v)))
            .collect(),
    )
}

/// A number as JSON: whole ones without a fraction.
fn num(v: f32) -> Value {
    if v.fract() == 0.0 {
        Value::from(v as i64)
    } else {
        serde_json::Number::from_f64(f64::from(v)).map_or(Value::Null, Value::Number)
    }
}

/// Words that ask for the design of a table.
const DESIGN: [&str; 6] = [
    "natural", "normal", "default", "designed", "design", "original",
];

/// Words that ask for every one with the same weight.
const MIXED: [&str; 7] = ["mixed", "mix", "all", "every", "any", "random", "varied"];

/// How a weight table reads (`roofs`: the roofs' table, whose `said` carries its verb): one alone "the
/// buildings are pyramids now", "the roofs have spires"; two alike "half of the buildings are pyramids, half
/// are ruins"; more alike "the buildings are a mix of plain blocks, pyramids and ruins" ("of every style");
/// by weight "the buildings are 67 percent pyramids and 33 percent ruins", "of the roofs, 67 percent have
/// spires and 33 percent are flat".
fn mix_words<C: Choice>(w: &[f32], roofs: bool) -> String {
    let used: Vec<(C, f32)> = C::ALL
        .iter()
        .copied()
        .zip(w.iter().copied())
        .filter(|(_, v)| *v > 0.0)
        .collect();
    let total: f32 = used.iter().map(|(_, v)| v).sum();
    let equal = used.iter().all(|(_, v)| *v == used[0].1);
    let list = |names: Vec<String>| match names.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    let (noun, are) = if roofs {
        ("the roofs", "")
    } else {
        ("the buildings", "are ")
    };
    match used.as_slice() {
        [(one, _)] if roofs => format!("{noun} {}", one.said()),
        [(one, _)] => format!("{noun} are {} now", one.said()),
        [(a, _), (b, _)] if equal => {
            format!("half of {noun} {are}{}, half {are}{}", a.said(), b.said())
        }
        _ if equal && used.len() == C::ALL.len() => {
            format!(
                "{noun} are a mix of every {}",
                if roofs { "form" } else { "style" }
            )
        }
        _ if equal && roofs => format!(
            "{noun} are a mix: they {}",
            list(used.iter().map(|(c, _)| c.said().to_string()).collect())
        ),
        _ if equal => format!(
            "{noun} are a mix of {}",
            list(used.iter().map(|(c, _)| c.said().to_string()).collect())
        ),
        _ if roofs => {
            let parts: Vec<String> = used
                .iter()
                .map(|(c, v)| format!("{:.0} percent {}", v / total * 100.0, c.said()))
                .collect();
            format!("of the roofs, {}", list(parts))
        }
        _ => format!(
            "{noun} are {}",
            list(
                used.iter()
                    .map(|(c, v)| format!("{:.0} percent {}", v / total * 100.0, c.said()))
                    .collect()
            )
        ),
    }
}

/// The names a text or a list gives ("pyramid", "blocks and ruins", ["spire", "gable"]); None when one of
/// them names nothing.
fn names_of<C: Choice>(v: &Value) -> Option<Vec<C>> {
    let texts: Vec<String> = match v {
        Value::String(s) => s
            .to_lowercase()
            .replace(" and ", ",")
            .replace(['/', '+', '&'], ",")
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        Value::Array(list) => list
            .iter()
            .map(|x| x.as_str().map(str::to_string))
            .collect::<Option<_>>()?,
        _ => return None,
    };
    let names: Vec<C> = texts
        .iter()
        .map(|t| C::from_word(t))
        .collect::<Option<_>>()?;
    (!names.is_empty()).then_some(names)
}

/// Patches a weight table (`noun`: "styles" or "roofs"): one word or a list makes those the only ones with
/// equal weights, "mixed" every one, "natural" the design, an object changes the weights it names (0-10).
/// A table left with no weight above 0 is not taken.
fn weights_patch<C: Choice>(w: &mut [f32], v: &Value, noun: &str, report: &mut Report) {
    let before = w.to_vec();
    let text = v
        .as_str()
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let mut limit = "";
    if DESIGN.contains(&text.as_str()) {
        w.fill(0.0);
        if classic_design() {
            w[0] = 1.0;
        } else {
            w.copy_from_slice(C::DESIGN);
        }
    } else if MIXED.contains(&text.as_str()) {
        w.fill(1.0);
    } else if let Some(map) = v.as_object() {
        for (key, value) in map {
            let Some(c) = C::from_word(key) else {
                report.skipped.push(format!("city {noun}: unknown {key}"));
                continue;
            };
            let Some(x) = crate::commands::agent_number(value) else {
                report.skipped.push(format!(
                    "city {noun} {key}: {} is not a number",
                    brief(value)
                ));
                continue;
            };
            if x > MOST_WEIGHT {
                limit = " (a weight goes up to 10)";
            }
            let i = C::ALL.iter().position(|o| *o == c).unwrap_or(0);
            w[i] = x.clamp(0.0, MOST_WEIGHT);
        }
    } else if let Some(names) = names_of::<C>(v) {
        for (i, c) in C::ALL.iter().enumerate() {
            w[i] = f32::from(u8::from(names.contains(c)));
        }
    } else {
        let known: Vec<&str> = C::ALL.iter().map(|c| c.id()).collect();
        report.skipped.push(format!(
            "city {noun}: {} is none of {}",
            brief(v),
            known.join(", ")
        ));
        return;
    }
    if w.iter().all(|x| *x <= 0.0) {
        w.copy_from_slice(&before);
        report
            .skipped
            .push(format!("city {noun}: one of them needs a weight above 0"));
    } else if w != before.as_slice() {
        report
            .changed
            .push(format!("{}{limit}", mix_words::<C>(w, noun == "roofs")));
    } else {
        report.same += 1;
    }
}

/// What a key of `city.form` is (with the spellings the agent may use): "styles", "roofs", one of `OBJECTS`,
/// a top-level number's id, or "".
fn form_key(key: &str) -> &'static str {
    match key.trim().to_lowercase().replace([' ', '-'], "_").as_str() {
        "styles" | "style" | "building_styles" | "building_style" | "buildings" | "shapes" => {
            "styles"
        }
        "roofs" | "roof" | "roof_forms" | "roof_form" | "roof_shapes" => "roofs",
        "windows" | "window" => "windows",
        "doors" | "door" => "doors",
        "trees" | "tree" => "trees",
        "footprint" | "building_footprint" | "size" | "building_size" => "footprint",
        "max_floors" | "floors" | "most_floors" | "highest" | "max_height" | "tallest" => {
            "max_floors"
        }
        "benches" | "bench" => "benches",
        "parks" | "park" => "parks",
        "plazas" | "plaza" | "squares" => "plazas",
        "balconies" | "balcony" => "balconies",
        _ => "",
    }
}

/// Whether a key of the `city` object belongs to the form (`form`, and the form's own keys the agent may put
/// next to it that are no look group: styles, roof forms, windows, doors, trees, footprint, max floors).
pub(crate) fn is_key(key: &str) -> bool {
    let k = key.trim().to_lowercase().replace([' ', '-'], "_");
    matches!(
        k.as_str(),
        "form"
            | "forms"
            | "shape"
            | "styles"
            | "style"
            | "building_styles"
            | "roof_forms"
            | "roof_form"
            | "roof_shapes"
            | "windows"
            | "window"
            | "doors"
            | "door"
            | "trees"
            | "footprint"
            | "max_floors"
            | "most_floors"
    )
}

/// Whether a key of the `city` object with this value belongs to the form: one of `is_key`, the roofs given
/// as roof forms ("roofs": "spire", ["gable", "flat"], {"spire": 1}; a colour stays the roofs' colour), parks,
/// plazas or benches given as a number.
pub(crate) fn takes(key: &str, value: &Value) -> bool {
    if is_key(key) {
        return true;
    }
    match form_key(key) {
        "roofs" => match value {
            Value::Object(map) => {
                !map.is_empty() && map.keys().all(|k| Roof::from_word(k).is_some())
            }
            _ => names_of::<Roof>(value).is_some(),
        },
        "parks" | "plazas" | "benches" => value.is_number(),
        _ => false,
    }
}

/// Patches the form with `city.form` (see the module doc); numbers are kept in their ranges, unknown keys and
/// bad values are skipped and named. An object of numbers may also be one number: "windows": 0 is the share
/// of windows, "doors": 1.5 their width, "trees": 2 their count.
pub(crate) fn patch(form: &mut CityForm, v: &Value, report: &mut Report) {
    let Some(map) = v.as_object() else {
        report.skipped.push(format!(
            "city form: {} is not a list of names and values",
            brief(v)
        ));
        return;
    };
    for (key, value) in map {
        match form_key(key) {
            "styles" => weights_patch::<Style>(&mut form.styles, value, "styles", report),
            "roofs" => weights_patch::<Roof>(&mut form.roofs, value, "roofs", report),
            "" => report
                .skipped
                .push(format!("unknown city form field {key}")),
            object if OBJECTS.contains(&object) => {
                let rows = fields(object);
                let value = match value {
                    Value::Object(_) => value.clone(),
                    Value::String(s) if DESIGN.contains(&s.trim().to_lowercase().as_str()) => {
                        Value::Object(rows.iter().map(|f| (f.id.into(), num(f.default))).collect())
                    }
                    Value::String(s)
                        if object == "windows" && ["none", "no"].contains(&s.trim()) =>
                    {
                        serde_json::json!({"share": 0})
                    }
                    one => {
                        let id = match object {
                            "windows" => "share",
                            "doors" => "width",
                            _ => "count",
                        };
                        Value::Object(Map::from_iter([(id.to_string(), one.clone())]))
                    }
                };
                fields_patch(&rows, form, &value, &format!("city {object} field"), report);
            }
            id => {
                let value = Value::Object(Map::from_iter([(id.to_string(), value.clone())]));
                fields_patch(&fields(""), form, &value, "city form field", report);
            }
        }
    }
    // None of a thing reads as such ("no building has windows now").
    let mut open = false;
    for line in &mut report.changed {
        if let Some((_, plain)) = NONE_WORDS.iter().find(|(said, _)| line == said) {
            open |= plain.starts_with("there are no");
            *line = (*plain).to_string();
        }
    }
    // Without parks and plazas the generator puts a building on every block (`level::City::apply`).
    if open && form.parks() == 0.0 && form.plazas() == 0.0 {
        report.changed.push("every block has a building".into());
    }
}

/// How a number of the form at 0 is said: (the field's words, the plain sentence).
const NONE_WORDS: [(&str, &str); 6] = [
    (
        "the share of windows is 0 percent",
        "no building has windows now",
    ),
    ("the number of trees is zero", "the parks have no trees now"),
    (
        "the number of benches is zero",
        "the parks have no benches now",
    ),
    ("the share of parks is zero", "there are no parks now"),
    ("the share of plazas is zero", "there are no plazas now"),
    (
        "the share of balconies is 0 percent",
        "no building has balconies now",
    ),
];

/// Words that make a wish one about the city's form (the agent then gets its part of the prompt); "buildings"
/// or "city" alone do not, so a wish about the colours keeps its prompt short.
const FORM_WORDS: &[&str] = &[
    "tower",
    "towers",
    "skyscraper",
    "skyscrapers",
    "style",
    "styles",
    "roof",
    "roofs",
    "window",
    "windows",
    "door",
    "balcony",
    "balconies",
    "doors",
    "floor",
    "floors",
    "storey",
    "storeys",
    "story",
    "stories",
    "tree",
    "trees",
    "park",
    "parks",
    "plaza",
    "plazas",
    "bench",
    "benches",
    "footprint",
    "spire",
    "spires",
    "gable",
    "gables",
    "ruin",
    "ruins",
    "ruined",
    "pyramid",
    "pyramids",
    "stilts",
    "bunker",
    "bunkers",
    "stepped",
    "slender",
    "parapet",
    "form",
    "shape",
    "shapes",
];

/// Whether a wish is about the city's form.
pub(crate) fn about(line: &str) -> bool {
    line.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| FORM_WORDS.contains(&w))
}

/// The form's text for the AI agent: the keys with their ranges, the styles and roofs, the form now.
pub(crate) fn schema(form: &CityForm) -> String {
    let table = |all: Vec<(&str, &str)>| {
        all.iter()
            .map(|(id, m)| format!("{id} ({m})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let styles = table(Style::ALL.iter().map(|s| (s.id(), s.meaning())).collect());
    let roofs = table(Roof::ALL.iter().map(|r| (r.id(), r.meaning())).collect());
    let mut numbers = String::new();
    for place in ["", "windows", "doors", "trees"] {
        for line in fields_schema(fields(place).iter(), form).lines() {
            let line = if place.is_empty() {
                line.to_string()
            } else {
                format!("{place}.{line}")
            };
            numbers.push_str(&line);
            numbers.push_str("; ");
        }
    }
    let now = if form.designed() {
        "as designed".to_string()
    } else {
        form.json(false).to_string()
    };
    format!(
        "City form, key \"city\": {{\"form\": {{...}}}} (rebuilds the city; give only what changes). \"styles\" \
         and \"roofs\": weights 0-10 by name ({{\"pyramid\": 1, \"ruin\": 2}} changes those), one name or a \
         list (only those), \"mixed\" or \"natural\". Styles: {styles}. Roofs: {roofs}. Numbers (nested \
         under their object): {numbers}\n\
         City form now: {now}\n\
         Examples. \"a city of glowing pyramids with no windows\": {{\"city\": {{\"form\": {{\"styles\": \
         \"pyramid\", \"windows\": {{\"share\": 0}}}}, \"glow\": {{\"walls\": 2}}}}}}. \"some ruins, spires, \
         giant trees\": {{\"city\": {{\"form\": {{\"styles\": {{\"ruin\": 0.5}}, \"roofs\": \"spire\", \
         \"trees\": {{\"size\": 5}}}}}}}}.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn apply(form: &mut CityForm, v: Value) -> Report {
        let mut report = Report::default();
        patch(form, &v, &mut report);
        report
    }

    #[test]
    fn the_form_round_trips() {
        let mut form = CityForm::default();
        assert!(form.designed());
        assert_eq!(form.json(false), Value::Null);
        let full = form.json(true);
        assert_eq!(full["styles"]["blocks"], 1);
        assert_eq!(full["max_floors"], 18);
        assert_eq!(full["windows"]["share"], 1);
        let r = apply(
            &mut form,
            json!({"styles": {"pyramid": 2, "ruin": 1}, "roofs": "spire", "windows": {"width": 1.5,
                "share": 0.5}, "doors": {"width": 1.2}, "footprint": 0.6, "max_floors": 60,
                "trees": {"count": 2, "size": 5}, "benches": 0, "parks": 2, "plazas": 0.5}),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert!(
            r.changed
                .contains(&"the buildings are 25 percent plain blocks, 50 percent pyramids and 25 percent ruins".to_string()),
            "{:?}",
            r.changed
        );
        assert!(r.changed.contains(&"the roofs have spires".to_string()));
        assert!(
            r.changed
                .contains(&"the parks have no benches now".to_string())
        );
        assert!(
            r.changed
                .contains(&"the most floors of a building is 60".to_string())
        );
        let saved = form.json(false);
        // A weight table is saved whole, so loading it gives the same mix.
        assert_eq!(saved["styles"]["stepped"], 0);
        assert_eq!(saved["trees"]["size"], 5);
        assert!(saved.get("windows").unwrap().get("height").is_none());
        for doc in [saved, form.json(true)] {
            let mut back = CityForm::default();
            let r = apply(&mut back, doc);
            assert!(r.skipped.is_empty(), "{:?}", r.skipped);
            assert_eq!(back, form);
        }
        assert!(!form.designed());
        assert_eq!(crate::game::plain(form.footprint()), "0.6");
    }

    /// The game's design is a mix with balconies; tests build the classic city. The mix saves as what differs
    /// from the classic one, balconies go by their word, none reads as such.
    #[test]
    fn the_design_mixes_and_has_balconies() {
        let varied = CityForm::varied();
        assert_eq!(CityForm::default(), CityForm::classic());
        assert_eq!(CityForm::classic().balconies(), 0.0);
        assert_eq!(varied.balconies(), BALCONIES);
        assert!(varied.styles.iter().filter(|w| **w > 0.0).count() >= 5);
        assert!(varied.roofs.iter().all(|w| *w > 0.0));
        let saved = varied.json(false);
        assert_eq!(saved["styles"]["stepped"], 4);
        assert_eq!(saved["roofs"]["gable"], 3);
        assert_eq!(saved["balconies"], 0.25);
        let mut back = CityForm::default();
        let r = apply(&mut back, saved);
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(back, varied);
        let r = apply(&mut back, json!({"balcony": 0}));
        assert!(
            r.changed
                .contains(&"no building has balconies now".to_string()),
            "{:?}",
            r.changed
        );
        assert_eq!(back.balconies(), 0.0);
        assert!(about("more balconies please"));
    }

    #[test]
    fn clamps_words_and_lists() {
        let mut form = CityForm::default();
        let r = apply(
            &mut form,
            json!({"max_floors": 500, "footprint": 0.1, "trees": {"size": "nan"}, "windows": "none",
                "bogus": 1, "styles": {"castle": 1}}),
        );
        assert_eq!(form.max_floors(), 60);
        assert_eq!(form.footprint(), 0.4);
        assert_eq!(form.window_share(), 0.0);
        assert_eq!(form.tree_size(), 1.0);
        assert_eq!(r.skipped.len(), 3, "{r:?}");
        assert!(r.changed.iter().any(|c| c.contains("the highest it goes")));
        // One word, a list, "mixed", "natural"; a table with no weight left is refused.
        apply(&mut form, json!({"styles": "pyramids"}));
        assert_eq!(form.styles, [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        let r = apply(&mut form, json!({"style": "ruins and bunkers"}));
        assert_eq!(
            r.changed,
            ["half of the buildings are bunkers, half are ruins"]
        );
        let r = apply(&mut form, json!({"styles": "pyramid"}));
        assert_eq!(r.changed, ["the buildings are pyramids now"]);
        let r = apply(&mut form, json!({"styles": ["blocks", "pyramid", "ruin"]}));
        assert_eq!(
            r.changed,
            ["the buildings are a mix of plain blocks, pyramids and ruins"]
        );
        let r = apply(&mut form, json!({"roofs": ["gabled", "spire"]}));
        assert_eq!(form.roofs, [0.0, 0.0, 1.0, 1.0, 0.0]);
        assert_eq!(
            r.changed,
            ["half of the roofs have spires, half have gables"]
        );
        let r = apply(&mut form, json!({"roofs": {"spire": 0, "flat": 3}}));
        assert_eq!(
            r.changed,
            ["of the roofs, 75 percent are flat and 25 percent have gables"]
        );
        let r = apply(&mut form, json!({"roofs": "mixed", "trees": 0}));
        assert_eq!(form.roofs, [1.0; 5]);
        assert_eq!(
            r.changed,
            [
                "the roofs are a mix of every form",
                "the parks have no trees now"
            ]
        );
        let r = apply(
            &mut form,
            json!({"styles": {"ruin": 0, "blocks": 0, "pyramid": 0}}),
        );
        assert_eq!(form.styles[Style::Ruin as usize], 1.0);
        assert!(r.skipped[0].contains("weight above 0"), "{r:?}");
        let r = apply(&mut form, json!({"styles": {"ruin": 50}}));
        assert!(r.changed[0].ends_with("(a weight goes up to 10)"), "{r:?}");
        apply(
            &mut form,
            json!({"styles": "natural", "roofs": "normal", "windows": "natural", "trees": 1,
                "max_floors": 18, "footprint": 1}),
        );
        assert!(form.designed(), "{:?}", form.json(false));
        let r = apply(&mut form, json!({"windows": 0, "doors": 9, "trees": 3}));
        assert_eq!(
            (form.window_share(), form.door_width(), form.tree_count()),
            (0.0, 1.6, 3.0),
            "{r:?}"
        );
        assert!(about("make the buildings pyramids") && about("giant trees"));
        assert!(!about("purple dogs") && !about("make the buildings red"));
        assert!(is_key("roof_forms") && !is_key("roofs") && !is_key("walls"));
        let text = schema(&form);
        for key in [
            "styles",
            "roofs",
            "windows.share",
            "doors.width",
            "trees.size",
            "max_floors",
            "plazas",
        ] {
            assert!(text.contains(key), "{key} missing in {text}");
        }
    }
}
