//! The city's look: the colours, texture, glow and shine of each group of the city's materials (`Group`:
//! walls, floors, streets, paving, grass, stairs, water, stone, interior, metal, trunks), the colours of the
//! sky by day, at night and at dusk, of the fog, sun, moon and clouds, and the brightness of days and nights
//! (`SkyColor`, `Light`), and named palettes that set many of them at once (`PALETTES`: neon, pastel, snow,
//! desert, lava, noir, candy, jungle, toxic, sunset, ocean, gold, blood moon, autumn).
//! `CityLook` lives in `Tuning` (`Tuning::city`), so the rules, the AI agent and the game document reach it
//! like the settings. `level` rewrites its shared materials when the look changed (`surface` gives each
//! material's colour, texture, roughness and glow; no chunk is rebuilt), `daylight` and `clouds` read the sky.
//! The game document's section `city` (`CitySection`): `colors` (a colour, a list the group's styles take in
//! turn, "random" or "natural" per group), `textures`, `glow` (0-5), `shine` (0-1), `sky` and, in a patch
//! only, `palette` (applied first: the look as designed plus the palette's values, the other keys of the patch
//! on top; the document then holds the values). "random" colours are rolled when asked and saved as the
//! colours they made, so a loaded game looks the same.

use std::borrow::Cow;

use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::commands::{agent_number, color_text, look_color};
use crate::game::{
    Field, Form, Parts, Report, Section, brief, fields_json, fields_schema, object, plain,
};
use crate::level::Rng;
use crate::textures::Tex;

/// A group of the city's materials, coloured as one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Group {
    /// The outer walls of the buildings (16 styles per world).
    Walls,
    /// Floors, slabs and roofs (4 styles per world).
    Floors,
    Streets,
    /// Plazas, sidewalks and the road marks.
    Paving,
    Grass,
    Stairs,
    Water,
    /// Terraces, retaining walls, low walls, benches.
    Stone,
    /// The inner walls of the buildings.
    Interior,
    /// Railings and bridge rails.
    Metal,
    /// Tree trunks (the crowns are the `trees` section).
    Trunks,
}

impl Group {
    pub(crate) const ALL: [Group; 11] = [
        Group::Walls,
        Group::Floors,
        Group::Streets,
        Group::Paving,
        Group::Grass,
        Group::Stairs,
        Group::Water,
        Group::Stone,
        Group::Interior,
        Group::Metal,
        Group::Trunks,
    ];

    /// Its name in the game document.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Group::Walls => "walls",
            Group::Floors => "floors",
            Group::Streets => "streets",
            Group::Paving => "paving",
            Group::Grass => "grass",
            Group::Stairs => "stairs",
            Group::Water => "water",
            Group::Stone => "stone",
            Group::Interior => "interior",
            Group::Metal => "metal",
            Group::Trunks => "trunks",
        }
    }

    /// Words for it in the watch's answers.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Group::Walls => "the buildings",
            Group::Floors => "the floors",
            Group::Streets => "the streets",
            Group::Paving => "the paving",
            Group::Grass => "the grass",
            Group::Stairs => "the stairs",
            Group::Water => "the water",
            Group::Stone => "the stone",
            Group::Interior => "the inner walls",
            Group::Metal => "the railings",
            Group::Trunks => "the tree trunks",
        }
    }

    /// What it is, for the AI agent.
    fn meaning(self) -> &'static str {
        match self {
            Group::Walls => "outer walls of the buildings",
            Group::Floors => "floors and roofs",
            Group::Paving => "plazas, sidewalks, road marks",
            Group::Stone => "terraces, pit walls, low walls, benches",
            Group::Interior => "inner walls",
            Group::Metal => "railings",
            Group::Trunks => "tree trunks",
            _ => "",
        }
    }

    /// Said as one thing ("the grass is") rather than many ("the streets are").
    fn one(self) -> bool {
        matches!(
            self,
            Group::Paving | Group::Grass | Group::Water | Group::Stone
        )
    }

    /// "is" or "are".
    fn be(self) -> &'static str {
        if self.one() { "is" } else { "are" }
    }

    /// How many materials (styles) of it a world has.
    pub(crate) fn styles(self) -> usize {
        match self {
            Group::Walls => 16,
            Group::Floors => 4,
            _ => 1,
        }
    }

    /// The group a document key names: its id, the singular or a near word ("buildings", "roads").
    pub(crate) fn from_key(key: &str) -> Option<Group> {
        let k = key.trim().to_lowercase().replace([' ', '-'], "_");
        if let Some(g) = Group::ALL.iter().find(|g| g.id() == k) {
            return Some(*g);
        }
        Some(match k.as_str() {
            "wall" | "building" | "buildings" | "house" | "houses" | "outer_walls" | "facades"
            | "tower" | "towers" | "skyscrapers" => Group::Walls,
            "floor" | "roof" | "roofs" | "slabs" => Group::Floors,
            "street" | "road" | "roads" | "asphalt" => Group::Streets,
            "pavement" | "sidewalk" | "sidewalks" | "plaza" | "plazas" | "tiles" => Group::Paving,
            "lawn" | "lawns" | "parks" => Group::Grass,
            "stair" | "steps" | "staircase" | "staircases" => Group::Stairs,
            "pools" | "fountains" => Group::Water,
            "stones" | "rock" | "rocks" | "terraces" | "benches" => Group::Stone,
            "inner_walls" | "interior_walls" | "inside" | "rooms" | "indoor" | "indoors" => {
                Group::Interior
            }
            "railings" | "railing" | "rails" => Group::Metal,
            "trunk" | "tree_trunks" | "bark" => Group::Trunks,
            _ => return None,
        })
    }

    /// Whether a texture kind suits it: every built surface kind, and a kind of nature only its own group
    /// (grass and leaves the grass, water the water, bark the trunks).
    pub(crate) fn takes(self, tex: Tex) -> bool {
        !tex.natural_only()
            || matches!(
                (self, tex),
                (Group::Grass, Tex::Grass | Tex::Leaves)
                    | (Group::Water, Tex::Water)
                    | (Group::Trunks, Tex::Bark)
            )
    }
}

/// The look of one group: its colours (none: as the world's seed made them; several: its styles take them
/// in turn), its texture kind (None: as made), its glow (0-5, in its own colour) and shine (0-1: polished).
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct GroupLook {
    pub(crate) colors: Vec<Color>,
    pub(crate) texture: Option<Tex>,
    pub(crate) glow: f32,
    pub(crate) shine: f32,
}

/// A colour of the sky and the lights; None is as designed (the fog: it follows the sky).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SkyColor {
    Day,
    Night,
    Dusk,
    Fog,
    Sun,
    Moon,
    Clouds,
}

impl SkyColor {
    pub(crate) const ALL: [SkyColor; 7] = [
        SkyColor::Day,
        SkyColor::Night,
        SkyColor::Dusk,
        SkyColor::Fog,
        SkyColor::Sun,
        SkyColor::Moon,
        SkyColor::Clouds,
    ];

    /// Its name in the game document.
    pub(crate) fn id(self) -> &'static str {
        match self {
            SkyColor::Day => "day",
            SkyColor::Night => "night",
            SkyColor::Dusk => "dusk",
            SkyColor::Fog => "fog",
            SkyColor::Sun => "sun",
            SkyColor::Moon => "moon",
            SkyColor::Clouds => "clouds",
        }
    }

    /// The colour a key of the `sky` object names (its id or a near word).
    fn from_key(key: &str) -> Option<SkyColor> {
        let k = key.trim().to_lowercase().replace([' ', '-'], "_");
        Some(match k.as_str() {
            "day" | "sky" | "day_sky" | "sky_day" | "daytime" => SkyColor::Day,
            "night" | "night_sky" | "sky_night" | "nighttime" => SkyColor::Night,
            "dusk" | "dawn" | "sunset" | "sunrise" | "dusk_sky" | "evening" => SkyColor::Dusk,
            "fog" | "mist" | "haze" | "fog_color" | "fog_colour" => SkyColor::Fog,
            "sun" | "sun_color" | "sun_colour" => SkyColor::Sun,
            "moon" | "moon_color" | "moon_colour" => SkyColor::Moon,
            "clouds" | "cloud" | "cloud_color" | "cloud_colour" => SkyColor::Clouds,
            _ => return None,
        })
    }

    /// The watch's words for it in a colour (`Some(name)`) or as designed.
    fn words(self, name: Option<&str>) -> String {
        let that = name == Some("that colour");
        match (self, name) {
            (SkyColor::Day, Some(_)) if that => "the sky has that colour by day".into(),
            (SkyColor::Day, Some(n)) => format!("the sky is {n} by day"),
            (SkyColor::Day, None) => "the sky has its natural colour by day".into(),
            (SkyColor::Night, Some(_)) if that => "the sky has that colour at night".into(),
            (SkyColor::Night, Some(n)) => format!("the sky is {n} at night"),
            (SkyColor::Night, None) => "the night sky has its natural colour".into(),
            (SkyColor::Dusk, Some(_)) if that => "dusk and dawn have that colour".into(),
            (SkyColor::Dusk, Some(n)) => format!("dusk and dawn are {n}"),
            (SkyColor::Dusk, None) => "dusk and dawn have their natural colours".into(),
            (SkyColor::Fog, Some(_)) if that => "the fog has that colour".into(),
            (SkyColor::Fog, Some(n)) => format!("the fog is {n}"),
            (SkyColor::Fog, None) => "the fog follows the sky again".into(),
            (SkyColor::Clouds, Some(_)) if that => "the clouds have that colour".into(),
            (SkyColor::Clouds, Some(n)) => format!("the clouds are {n}"),
            (SkyColor::Clouds, None) => "the clouds have their natural colour".into(),
            (thing, Some(_)) if that => format!("the {} has that colour", thing.id()),
            (thing, Some(n)) => format!("the {} is {n}", thing.id()),
            (thing, None) => format!("the {} has its natural colour", thing.id()),
        }
    }
}

/// A brightness of the sky and the lights, a factor (1 = as designed).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Light {
    /// The sun's light.
    Sun,
    /// The moon's light.
    Moon,
    /// The sky's light (ambient) by day.
    Day,
    /// The sky's light (ambient) at night.
    Night,
}

impl Light {
    pub(crate) const ALL: [Light; 4] = [Light::Sun, Light::Moon, Light::Day, Light::Night];

    /// Its name in the game document.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Light::Sun => "sun_brightness",
            Light::Moon => "moon_brightness",
            Light::Day => "day_ambient",
            Light::Night => "night_ambient",
        }
    }

    /// Words for it in the watch's answers.
    fn label(self) -> &'static str {
        match self {
            Light::Sun => "the sun",
            Light::Moon => "the moon",
            Light::Day => "the light of the day sky",
            Light::Night => "the light of the night sky",
        }
    }

    /// What it is, for the AI agent.
    fn meaning(self) -> &'static str {
        match self {
            Light::Sun => "sunlight",
            Light::Moon => "moonlight",
            Light::Day => "sky light by day",
            Light::Night => "sky light at night (with moon_brightness: how bright nights are)",
        }
    }

    /// The light a key of the `sky` object names (its id or a near word).
    fn from_key(key: &str) -> Option<Light> {
        let k = key.trim().to_lowercase().replace([' ', '-'], "_");
        if let Some(l) = Light::ALL.iter().find(|l| l.id() == k) {
            return Some(*l);
        }
        Some(match k.as_str() {
            "sunlight" | "sun_light" | "sun_lux" | "sun_bright" => Light::Sun,
            "moonlight" | "moon_light" | "moon_lux" | "moon_bright" => Light::Moon,
            "day_light" | "daylight" | "day_brightness" | "ambient" => Light::Day,
            "night_light" | "night_brightness" => Light::Night,
            _ => return None,
        })
    }
}

/// How a pair of brightness factors reads ("the nights are 2 times brighter").
fn brighter(subject: &str, be: &str, v: f32) -> String {
    if v == 0.0 {
        format!("{subject} {be} pitch black")
    } else if v == 1.0 {
        format!("{subject} {be} as bright as designed")
    } else if v > 1.0 {
        format!("{subject} {be} {} times brighter", plain(v))
    } else {
        format!("{subject} {be} {} times darker", plain(1.0 / v))
    }
}

/// The look of the city (see the module doc). As designed: every group natural, the sky as designed.
#[derive(Clone, Debug)]
pub(crate) struct CityLook {
    groups: [GroupLook; 11],
    sky: [Option<Color>; 7],
    light: [f32; 4],
    /// The random numbers "random" colours are rolled from (no part of the look).
    rolls: u64,
}

impl Default for CityLook {
    fn default() -> Self {
        CityLook {
            groups: Default::default(),
            sky: [None; 7],
            light: [1.0; 4],
            rolls: 0x5EED_C0105,
        }
    }
}

/// Two looks are the same when they look the same (the random numbers left do not count).
impl PartialEq for CityLook {
    fn eq(&self, other: &Self) -> bool {
        self.groups == other.groups && self.sky == other.sky && self.light == other.light
    }
}

impl CityLook {
    /// The look of a group.
    pub(crate) fn group(&self, g: Group) -> &GroupLook {
        &self.groups[g as usize]
    }

    /// A colour of the sky (None: as designed).
    pub(crate) fn sky(&self, c: SkyColor) -> Option<Color> {
        self.sky[c as usize]
    }

    /// A brightness factor (1: as designed).
    pub(crate) fn light(&self, l: Light) -> f32 {
        self.light[l as usize]
    }

    /// Whether the materials look the same in both (the sky aside).
    pub(crate) fn same_surfaces(&self, other: &CityLook) -> bool {
        self.groups == other.groups
    }

    /// Everything as designed.
    pub(crate) fn designed(&self) -> bool {
        *self == CityLook::default()
    }

    /// Back to the design (the random numbers go on).
    pub(crate) fn reset(&mut self) {
        *self = CityLook {
            rolls: self.rolls,
            ..CityLook::default()
        };
    }

    /// What differs from the design, for the watch's facts: the section's saved JSON.
    pub(crate) fn changes(&self) -> String {
        self.json(false).to_string()
    }

    /// `n` fresh random colours, each a whole sRGB byte per channel (so they read back the same).
    fn roll(&mut self, n: usize) -> Vec<Color> {
        let mut rng = Rng(self.rolls);
        let colors = (0..n)
            .map(|_| {
                quantize(Color::hsl(
                    rng.range(0.0, 360.0),
                    rng.range(0.35, 0.85),
                    rng.range(0.35, 0.7),
                ))
            })
            .collect();
        self.rolls = rng.next();
        colors
    }

    /// The section's JSON: every value (`full`), else what differs from the design.
    fn json(&self, full: bool) -> Value {
        let mut map = Map::new();
        let colors: Map<String, Value> = Group::ALL
            .iter()
            .filter(|g| full || !self.group(**g).colors.is_empty())
            .map(|g| (g.id().to_string(), paint_json(&self.group(*g).colors)))
            .collect();
        let textures: Map<String, Value> = Group::ALL
            .iter()
            .filter(|g| full || self.group(**g).texture.is_some())
            .map(|g| {
                let t = self.group(*g).texture.map_or("natural", Tex::id);
                (g.id().to_string(), Value::from(t))
            })
            .collect();
        let mut sky: Map<String, Value> = SkyColor::ALL
            .iter()
            .filter(|c| full || self.sky(**c).is_some())
            .map(|c| {
                let text = match (c, self.sky(*c)) {
                    (SkyColor::Fog, None) => "sky".into(),
                    (_, color) => color_text(color),
                };
                (c.id().to_string(), Value::from(text))
            })
            .collect();
        sky.extend(fields_json(&light_fields(), self, full));
        for (key, part) in [
            ("colors", colors),
            ("textures", textures),
            ("glow", fields_json(&glow_fields(), self, full)),
            ("shine", fields_json(&shine_fields(), self, full)),
            ("sky", sky),
        ] {
            if full || !part.is_empty() {
                map.insert(key.into(), Value::Object(part));
            }
        }
        object(map, full)
    }
}

/// A colour as whole sRGB bytes.
pub(crate) fn quantize(c: Color) -> Color {
    let s = c.to_srgba();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::srgb_u8(byte(s.red), byte(s.green), byte(s.blue))
}

/// A group's colours as the document writes them: "natural", one colour, or a list.
fn paint_json(colors: &[Color]) -> Value {
    match colors {
        [] => "natural".into(),
        [one] => color_text(Some(*one)).into(),
        many => Value::Array(
            many.iter()
                .map(|c| Value::from(color_text(Some(*c))))
                .collect(),
        ),
    }
}

/// How bright a glow of 1 is, in nits times the surface's colour at full strength (the faint indoor glow of
/// `level` is 15): a glowing city is clearly lit at night and still a surface by day.
const GLOW_NITS: f32 = 60.0;

/// A material as the world made it: colour, texture kind and its pattern seed, roughness.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Natural {
    pub(crate) color: Color,
    pub(crate) tex: Tex,
    pub(crate) seed: u32,
    pub(crate) roughness: f32,
}

/// A material as the look makes it: colour, texture kind and seed, roughness, metallic, its own glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Surface {
    pub(crate) color: Color,
    pub(crate) tex: Tex,
    pub(crate) seed: u32,
    pub(crate) roughness: f32,
    pub(crate) metallic: f32,
    pub(crate) glow: LinearRgba,
}

/// Style `style` of a group (of `styles`) as its look makes it from the way the world made it: the styles take
/// the colours in turn, each a little lighter or darker than the next so buildings still differ; a texture
/// kind other than its own takes one of four patterns (so a switch makes four images at most); shine lowers
/// the roughness and adds a little metal; the glow is the colour at full strength times `GLOW_NITS`.
pub(crate) fn surface(look: &GroupLook, natural: &Natural, style: usize, styles: usize) -> Surface {
    let color = match look.colors.as_slice() {
        [] => natural.color,
        list => {
            let c = list[style % list.len()];
            if styles > 1 {
                let mut hsla = Hsla::from(c);
                let step = Rng(style as u64 * 0x9E37 + 7).range(-1.0, 1.0);
                hsla.lightness = (hsla.lightness * (1.0 + 0.12 * step)).clamp(0.0, 1.0);
                Color::from(hsla)
            } else {
                c
            }
        }
    };
    let (tex, seed) = match look.texture {
        Some(t) if t != natural.tex => (t, 1 + (style % 4) as u32),
        _ => (natural.tex, natural.seed),
    };
    let lin = color.to_linear();
    let top = lin.red.max(lin.green).max(lin.blue);
    let glow = if look.glow > 0.0 && top > 0.0 {
        let k = GLOW_NITS * look.glow / top;
        LinearRgba::rgb(lin.red * k, lin.green * k, lin.blue * k)
    } else if look.glow > 0.0 {
        LinearRgba::rgb(1.0, 1.0, 1.0) * (GLOW_NITS * look.glow)
    } else {
        LinearRgba::BLACK
    };
    Surface {
        color,
        tex,
        seed,
        roughness: natural.roughness + (0.08 - natural.roughness) * look.shine,
        metallic: 0.25 * look.shine,
        glow,
    }
}

/// The glow of every group as a table (0-5, 0 as designed).
fn glow_fields() -> Vec<Field<CityLook>> {
    Group::ALL
        .iter()
        .enumerate()
        .map(|(i, g)| Field {
            id: g.id(),
            label: Cow::Borrowed(g.label()),
            meaning: "",
            form: Form::Number,
            lo: 0.0,
            hi: 5.0,
            default: 0.0,
            tag: i,
            get: |l: &CityLook, i| l.groups[i].glow,
            set: |l: &mut CityLook, i, v| l.groups[i].glow = v,
        })
        .collect()
}

/// The shine of every group as a table (0-1, 0 as designed).
fn shine_fields() -> Vec<Field<CityLook>> {
    Group::ALL
        .iter()
        .enumerate()
        .map(|(i, g)| Field {
            id: g.id(),
            label: Cow::Borrowed(g.label()),
            meaning: "",
            form: Form::Share,
            lo: 0.0,
            hi: 1.0,
            default: 0.0,
            tag: i,
            get: |l: &CityLook, i| l.groups[i].shine,
            set: |l: &mut CityLook, i, v| l.groups[i].shine = v,
        })
        .collect()
}

/// The brightness factors as a table (0-10, 1 as designed).
fn light_fields() -> Vec<Field<CityLook>> {
    Light::ALL
        .iter()
        .enumerate()
        .map(|(i, l)| Field {
            id: l.id(),
            label: Cow::Borrowed(l.label()),
            meaning: l.meaning(),
            form: Form::Factor,
            lo: 0.0,
            hi: 10.0,
            default: 1.0,
            tag: i,
            get: |look: &CityLook, i| look.light[i],
            set: |look: &mut CityLook, i, v| look.light[i] = v,
        })
        .collect()
}

/// Sets one number of a table from a patch value, kept in its range, and says what changed in the words
/// `say` makes of the new value.
fn number_patch(
    f: &Field<CityLook>,
    look: &mut CityLook,
    noun: &str,
    v: &Value,
    report: &mut Report,
    say: &dyn Fn(f32) -> String,
) {
    let Some(want) = agent_number(v) else {
        report.skipped.push(format!(
            "city {noun} {}: {} is not a number",
            f.id,
            brief(v)
        ));
        return;
    };
    let before = (f.get)(look, f.tag);
    let (kept, limit) = if want > f.hi {
        (f.hi, " (the highest it goes)")
    } else if want < f.lo {
        (f.lo, " (the lowest it goes)")
    } else {
        (want, "")
    };
    (f.set)(look, f.tag, kept);
    if kept != before {
        report.changed.push(format!("{}{limit}", say(kept)));
    } else if !limit.is_empty() {
        report.skipped.push(format!(
            "{} {noun} is already at its limit of {}",
            f.label,
            plain(kept)
        ));
    } else {
        report.same += 1;
    }
}

/// The watch's words for a group's glow.
fn glow_words(g: Group, v: f32) -> String {
    let label = g.label();
    match (v == 0.0, g.one()) {
        (true, true) => format!("{label} does not glow"),
        (true, false) => format!("{label} do not glow"),
        (false, true) => format!("{label} glows at strength {}", plain(v)),
        (false, false) => format!("{label} glow at strength {}", plain(v)),
    }
}

/// The watch's words for a group's shine.
fn shine_words(g: Group, v: f32) -> String {
    let (label, be) = (g.label(), g.be());
    if v == 0.0 {
        let have = if g.one() { "has its" } else { "have their" };
        format!("{label} {have} designed shine")
    } else if v >= 1.0 {
        format!("{label} {be} polished and shiny")
    } else {
        format!("{label} {be} {:.0} percent shiny", v * 100.0)
    }
}

/// What a colour value asks for.
enum Paint {
    Natural,
    Random,
    Colors(Vec<(String, Color)>),
}

/// A colour value of a group: "natural", "random", a colour ("dark red", "#rrggbb"), several in one text
/// ("blue and yellow", "red, white, blue") or a list of them. None: not a colour.
fn paint_of(v: &Value) -> Option<Paint> {
    let one = |s: &str| -> Option<Paint> {
        let s = s.trim().to_lowercase();
        if [
            "natural", "normal", "default", "none", "designed", "original",
        ]
        .contains(&s.as_str())
        {
            return Some(Paint::Natural);
        }
        if s.starts_with("random") {
            return Some(Paint::Random);
        }
        let parts: Vec<&str> = s
            .split([',', '/', '&'])
            .flat_map(|p| p.split(" and "))
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        let colors: Option<Vec<(String, Color)>> = parts.iter().map(|p| look_color(p)).collect();
        colors.filter(|c| !c.is_empty()).map(Paint::Colors)
    };
    match v {
        Value::String(s) => one(s),
        Value::Array(items) => {
            let mut all = Vec::new();
            for item in items {
                match item.as_str().and_then(one)? {
                    Paint::Colors(c) => all.extend(c),
                    other if items.len() == 1 => return Some(other),
                    _ => return None,
                }
            }
            Some(if all.is_empty() {
                Paint::Natural
            } else {
                Paint::Colors(all)
            })
        }
        _ => None,
    }
}

/// A list of names in words: "red, white and blue".
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Colours one group as a value asks.
fn group_colors(look: &mut CityLook, g: Group, v: &Value, report: &mut Report) {
    let Some(paint) = paint_of(v) else {
        report.skipped.push(format!(
            "city colors {}: {} is not a colour",
            g.id(),
            brief(v)
        ));
        return;
    };
    let (label, be) = (g.label(), g.be());
    let (colors, words) = match paint {
        Paint::Natural => {
            let have = if g.one() {
                "has its natural colour"
            } else {
                "have their natural colours"
            };
            (Vec::new(), format!("{label} {have}"))
        }
        Paint::Random => {
            let n = g.styles().min(6);
            let have = if g.one() {
                "has a random colour"
            } else {
                "have random colours"
            };
            (look.roll(n), format!("{label} {have}"))
        }
        Paint::Colors(list) => {
            let names: Vec<String> = list.iter().map(|c| c.0.clone()).collect();
            let words = if names.iter().all(|n| n == "that colour") {
                let have = if g.one() { "has" } else { "have" };
                let what = if names.len() == 1 {
                    "that colour"
                } else {
                    "those colours"
                };
                format!("{label} {have} {what}")
            } else {
                format!("{label} {be} {}", and_list(&names))
            };
            (list.into_iter().map(|c| c.1).collect(), words)
        }
    };
    if look.groups[g as usize].colors == colors && !words.contains("random") {
        report.same += 1;
        return;
    }
    look.groups[g as usize].colors = colors;
    report.changed.push(words);
}

/// Gives one group a texture kind as a value asks ("brick", "wooden", "natural"; a list: its first).
fn group_texture(look: &mut CityLook, g: Group, v: &Value, report: &mut Report) {
    let text = match v {
        Value::Array(items) => items.first().and_then(Value::as_str),
        other => other.as_str(),
    };
    let want = match text.map(|t| t.trim().to_lowercase()) {
        Some(t) if ["natural", "normal", "default", "none", "designed"].contains(&t.as_str()) => {
            Some(None)
        }
        Some(t) => Tex::from_word(&t).map(Some),
        None => None,
    };
    let (label, be) = (g.label(), g.be());
    match want {
        None => report.skipped.push(format!(
            "city textures {}: {} is no texture ({})",
            g.id(),
            brief(v),
            texture_names()
        )),
        Some(Some(t)) if !g.takes(t) => report.skipped.push(format!(
            "city textures {}: {} is only for its own kind of surface",
            g.id(),
            t.id()
        )),
        Some(t) if look.groups[g as usize].texture == t => report.same += 1,
        Some(t) => {
            look.groups[g as usize].texture = t;
            report.changed.push(match t {
                Some(t) => format!("{label} {be} {}", t.adjective()),
                None if g.one() => format!("{label} has its natural texture"),
                None => format!("{label} have their natural textures"),
            });
        }
    }
}

/// The texture kinds by name, for the agent and a skipped value.
fn texture_names() -> String {
    let names: Vec<&str> = Tex::ALL
        .iter()
        .filter(|t| !t.natural_only())
        .map(|t| t.id())
        .collect();
    names.join(", ")
}

/// Every colour name the look knows.
fn color_list() -> String {
    let mut names: Vec<&str> = Vec::new();
    for c in crate::commands::COLORS {
        if !names.contains(&c.1) {
            names.push(c.1);
        }
    }
    names.join(", ")
}

/// The groups a key of a group object names: one, or every group for "all".
fn groups_of(key: &str) -> Option<Vec<Group>> {
    if ["all", "everything", "every", "city"].contains(&key.trim().to_lowercase().as_str()) {
        return Some(Group::ALL.to_vec());
    }
    Group::from_key(key).map(|g| vec![g])
}

/// Patches every group a per-group object names (`colors`, `textures`, `glow`, `shine`); a plain value is
/// taken for the walls (sloppy answers: `"colors": "red"`).
fn per_group(
    look: &mut CityLook,
    noun: &str,
    v: &Value,
    report: &mut Report,
    each: &dyn Fn(&mut CityLook, Group, &Value, &mut Report),
) {
    let Some(map) = v.as_object() else {
        each(look, Group::Walls, v, report);
        return;
    };
    for (key, value) in map {
        match groups_of(key) {
            Some(groups) => {
                for g in groups {
                    each(look, g, value, report);
                }
            }
            None => report
                .skipped
                .push(format!("city {noun}: unknown group {key}")),
        }
    }
}

/// Patches the sky: its colours by key, the brightness factors; both factors of the nights (or the days) set
/// alike in one patch are told as one ("the nights are 2 times brighter"). "nights" and "days" set both.
fn sky_patch(look: &mut CityLook, v: &Value, report: &mut Report) {
    let Some(map) = v.as_object() else {
        report.skipped.push(format!(
            "city sky: {} is not a list of names and values",
            brief(v)
        ));
        return;
    };
    let rows = light_fields();
    let mut lights: Vec<(Light, &Value)> = Vec::new();
    for (key, value) in map {
        let k = key.trim().to_lowercase();
        if let Some(l) = Light::from_key(&k) {
            lights.push((l, value));
        } else if k == "nights" {
            lights.extend([(Light::Night, value), (Light::Moon, value)]);
        } else if k == "days" {
            lights.extend([(Light::Day, value), (Light::Sun, value)]);
        } else if let Some(c) = SkyColor::from_key(&k) {
            sky_color(look, c, value, report);
        } else {
            report
                .skipped
                .push(format!("city sky: unknown field {key}"));
        }
    }
    // The factors, a pair that ends alike said as one.
    let mut said: Vec<(Light, String)> = Vec::new();
    for (l, value) in &lights {
        let mut part = Report::default();
        let f = &rows[*l as usize];
        let subject = l.label();
        number_patch(f, look, "sky", value, &mut part, &|x| {
            brighter(subject, "is", x)
        });
        report.skipped.append(&mut part.skipped);
        report.same += part.same;
        said.extend(part.changed.into_iter().map(|w| (*l, w)));
    }
    for (a, b, subject) in [
        (Light::Night, Light::Moon, "the nights"),
        (Light::Day, Light::Sun, "the days"),
    ] {
        let both = said.iter().any(|s| s.0 == a) && said.iter().any(|s| s.0 == b);
        if both && look.light(a) == look.light(b) {
            said.retain(|s| s.0 != a && s.0 != b);
            said.push((a, brighter(subject, "are", look.light(a))));
        }
    }
    report.changed.extend(said.into_iter().map(|s| s.1));
}

/// Sets one colour of the sky: a colour, "natural" (the fog also "sky"); a list: its first.
fn sky_color(look: &mut CityLook, c: SkyColor, v: &Value, report: &mut Report) {
    let text = match v {
        Value::Array(items) => items.first().and_then(Value::as_str),
        other => other.as_str(),
    };
    let want = match text.map(|t| t.trim().to_lowercase()) {
        Some(t)
            if ["natural", "normal", "default", "none", "designed", "sky"]
                .contains(&t.as_str()) =>
        {
            Some(None)
        }
        Some(t) => look_color(&t).map(Some),
        None => None,
    };
    match want {
        None => report
            .skipped
            .push(format!("city sky {}: {} is not a colour", c.id(), brief(v))),
        Some(w) if w.as_ref().map(|w| w.1) == look.sky(c) => report.same += 1,
        Some(w) => {
            look.sky[c as usize] = w.as_ref().map(|w| w.1);
            report
                .changed
                .push(c.words(w.as_ref().map(|w| w.0.as_str())));
        }
    }
}

/// A named palette: its name in the document, the watch's words for it, the words that name it (`commands`),
/// whether a word alone is enough (else it needs "city" or "world" next to it: "gold city", "sunset world"),
/// and its values as a patch of the `city` section.
pub(crate) struct Palette {
    pub(crate) name: &'static str,
    pub(crate) title: &'static str,
    pub(crate) words: &'static [&'static str],
    pub(crate) alone: bool,
    pub(crate) look: &'static str,
}

/// The palettes: each sets the colours of every group, glow and shine where it has them, and the sky.
pub(crate) const PALETTES: [Palette; 14] = [
    Palette {
        name: "neon",
        title: "neon city",
        words: &["neon", "cyberpunk", "synthwave"],
        alone: true,
        look: r##"{"colors": {"walls": ["#3a0a4a", "#082a40", "#40082a", "#0a3a2a", "#2a1060"],
            "floors": "#101018", "streets": "#07070b", "paving": "#24103a", "grass": "#0a2a1a",
            "stairs": "#16162a", "water": "#00b8d8", "stone": "#16121c", "interior": "#1c1024",
            "metal": "#ff20c0", "trunks": "#101010"},
            "glow": {"walls": 2.5, "paving": 1, "water": 2.5, "metal": 3, "interior": 0.5},
            "shine": {"streets": 0.7, "floors": 0.5},
            "sky": {"day": "#2a1040", "night": "#0b0418", "dusk": "#7a1a7a", "fog": "#1a0a2c",
            "sun": "#ff60d0", "moon": "#80f0ff", "clouds": "#40205a", "day_ambient": 0.35,
            "sun_brightness": 0.5}}"##,
    },
    Palette {
        name: "pastel",
        title: "pastel city",
        words: &["pastel", "pastels", "pastell"],
        alone: true,
        look: r##"{"colors": {"walls": ["#f6c4cc", "#c4e2f6", "#d6f4c4", "#f6e8c4", "#e2ccf6"],
            "floors": "#f2e2da", "streets": "#a6a8bc", "paving": "#f4dce6", "grass": "#bce8b4",
            "stairs": "#ece2f2", "water": "#a8dcf4", "stone": "#efe2d4", "interior": "#fff4f2",
            "metal": "#c4cce6", "trunks": "#c8a8a0"},
            "sky": {"day": "#cce6ff", "dusk": "#ffc8dc", "night": "#1a1830", "clouds": "#fff2fa",
            "sun": "#fff4e8", "day_ambient": 1.2}}"##,
    },
    Palette {
        name: "snow",
        title: "snow world",
        words: &[
            "snow", "snowy", "winter", "wintry", "frozen", "icy", "arctic",
        ],
        alone: true,
        look: r##"{"colors": {"walls": ["#c8d2dc", "#a8b6c4", "#dcd4cc", "#b4aca4"], "floors": "#f2f6fa",
            "streets": "#e6ecf2", "paving": "#f0f4f8", "grass": "#f6f9fc", "stairs": "#e2e9f0",
            "water": "#9cc8e8", "stone": "#dde5ec", "interior": "#eef2f6", "metal": "#5a6878",
            "trunks": "#3a3430"},
            "shine": {"water": 0.9}, "textures": {"grass": "concrete"},
            "sky": {"day": "#c4daf0", "dusk": "#e8c8d8", "night": "#0e1626", "fog": "#eef3f8",
            "clouds": "#ffffff", "sun": "#fff6ee", "day_ambient": 1.3, "night_ambient": 1.5}}"##,
    },
    Palette {
        name: "desert",
        title: "desert world",
        words: &["desert", "deserts", "dune", "dunes", "sahara"],
        alone: true,
        look: r##"{"colors": {"walls": ["#dab282", "#c89a62", "#e2c292", "#b88252"], "floors": "#c8a272",
            "streets": "#c4a474", "paving": "#dabb8b", "grass": "#ccb474", "stairs": "#d2aa7a",
            "water": "#5aa0a0", "stone": "#c89a6a", "interior": "#eed6ac", "metal": "#7a5a3a",
            "trunks": "#6a4a30"},
            "textures": {"grass": "concrete", "streets": "concrete"},
            "sky": {"day": "#e8d29a", "dusk": "#ec9452", "night": "#16120a", "fog": "#e2ca94",
            "sun": "#fff0c4", "clouds": "#f2e4b8", "sun_brightness": 1.25}}"##,
    },
    Palette {
        name: "lava",
        title: "lava world",
        words: &[
            "lava", "volcanic", "volcano", "hell", "hellish", "inferno", "magma",
        ],
        alone: true,
        look: r##"{"colors": {"walls": ["#1c1616", "#261c1a", "#141010", "#2a1a14"], "floors": "#1c1412",
            "streets": "#0c0808", "paving": "#3a1408", "grass": "#ff4a00", "stairs": "#221a16",
            "water": "#ff6a10", "stone": "#1a1210", "interior": "#2a1c18", "metal": "#3a1410",
            "trunks": "#100808"},
            "textures": {"grass": "stone", "walls": "stone"},
            "glow": {"grass": 2.5, "water": 3.5, "paving": 1.2},
            "sky": {"day": "#7a1a0a", "dusk": "#c43a12", "night": "#220404", "fog": "#4a1008",
            "sun": "#ff8a40", "moon": "#ff6a40", "clouds": "#3a1010", "day_ambient": 0.55}}"##,
    },
    Palette {
        name: "noir",
        title: "black and white world",
        words: &[
            "noir",
            "monochrome",
            "greyscale",
            "grayscale",
            "colorless",
            "colourless",
        ],
        alone: true,
        look: r##"{"colors": {"walls": ["#2a2a2a", "#505050", "#7a7a7a", "#a4a4a4", "#d0d0d0"],
            "floors": "#626262", "streets": "#1e1e1e", "paving": "#929292", "grass": "#444444",
            "stairs": "#727272", "water": "#303030", "stone": "#8a8a8a", "interior": "#b4b4b4",
            "metal": "#383838", "trunks": "#262626"},
            "textures": {"grass": "concrete"}, "shine": {"water": 1},
            "sky": {"day": "#bcbcbc", "dusk": "#848484", "night": "#080808", "fog": "#a4a4a4",
            "sun": "#ffffff", "moon": "#ffffff", "clouds": "#d4d4d4"}}"##,
    },
    Palette {
        name: "candy",
        title: "candy city",
        words: &["candy", "candyland", "sweets", "sweet", "bubblegum"],
        alone: true,
        look: r##"{"colors": {"walls": ["#ff74b4", "#74d4ff", "#ffd444", "#a474ff", "#74ffb4"],
            "floors": "#ffe2f2", "streets": "#d474b4", "paving": "#fff2a4", "grass": "#84ffc4",
            "stairs": "#ffb4d4", "water": "#64c4ff", "stone": "#f2c4ff", "interior": "#fff2fa",
            "metal": "#ff64a4", "trunks": "#a46444"},
            "textures": {"walls": "stripes", "paving": "checker"},
            "shine": {"walls": 0.6, "stairs": 0.6, "metal": 1},
            "sky": {"day": "#ffc4e4", "dusk": "#ff94c4", "night": "#2a1030", "clouds": "#ffffff",
            "sun": "#fff0f8", "fog": "#ffd4ec"}}"##,
    },
    Palette {
        name: "jungle",
        title: "jungle city",
        words: &["jungle", "jungles", "rainforest", "overgrown", "tropical"],
        alone: true,
        look: r##"{"colors": {"walls": ["#4a6a3a", "#5a5232", "#3a5a42", "#6a7a4a"], "floors": "#5a4a32",
            "streets": "#36442a", "paving": "#4a5a3a", "grass": "#2a7a22", "stairs": "#50603e",
            "water": "#2a6a52", "stone": "#5a6a4a", "interior": "#8a9a72", "metal": "#3a4a32",
            "trunks": "#4a3022"},
            "textures": {"walls": "stone", "paving": "stone"},
            "sky": {"day": "#a4d4b4", "dusk": "#d4b474", "night": "#06120a", "fog": "#84b494",
            "clouds": "#e2f2e2", "day_ambient": 0.9}}"##,
    },
    Palette {
        name: "toxic",
        title: "toxic world",
        words: &[
            "toxic",
            "radioactive",
            "poison",
            "poisonous",
            "acid",
            "nuclear",
            "contaminated",
        ],
        alone: true,
        look: r##"{"colors": {"walls": ["#4a5a22", "#3a4a32", "#5a6a2a", "#2a3a22"], "floors": "#404a22",
            "streets": "#1a2010", "paving": "#3a4a1a", "grass": "#84ff22", "stairs": "#506022",
            "water": "#64ff22", "stone": "#4a5032", "interior": "#a4b482", "metal": "#304012",
            "trunks": "#202812"},
            "glow": {"grass": 1.2, "water": 3},
            "sky": {"day": "#a4c444", "dusk": "#a4a422", "night": "#081000", "fog": "#74a422",
            "sun": "#d4ff64", "moon": "#c4ff84", "clouds": "#94b454", "day_ambient": 0.8}}"##,
    },
    Palette {
        name: "sunset",
        title: "sunset city",
        words: &["sunset", "sundown", "twilight"],
        alone: false,
        look: r##"{"colors": {"walls": ["#ea9262", "#d27252", "#f2b272", "#c26272"], "floors": "#c28262",
            "streets": "#524248", "paving": "#d2a282", "grass": "#a28242", "stairs": "#d29272",
            "water": "#d27282", "stone": "#d2a282", "interior": "#f2d2b2", "metal": "#624252",
            "trunks": "#623222"},
            "shine": {"water": 0.8},
            "sky": {"day": "#f2a262", "dusk": "#f26242", "night": "#20102a", "fog": "#e29272",
            "sun": "#ff8442", "clouds": "#ffb482", "sun_brightness": 0.9}}"##,
    },
    Palette {
        name: "ocean",
        title: "ocean city",
        words: &[
            "ocean",
            "underwater",
            "sea",
            "marine",
            "oceanic",
            "atlantis",
        ],
        alone: true,
        look: r##"{"colors": {"walls": ["#2a6a9a", "#3a8aaa", "#1a4a7a", "#62a2c2"], "floors": "#a2cada",
            "streets": "#1a3a5a", "paving": "#82b2ca", "grass": "#42a292", "stairs": "#92c2d2",
            "water": "#1272c2", "stone": "#729ab2", "interior": "#d2eaf2", "metal": "#224262",
            "trunks": "#325252"},
            "textures": {"walls": "tiles"}, "shine": {"water": 1, "walls": 0.4},
            "glow": {"water": 0.6},
            "sky": {"day": "#62aae2", "dusk": "#82a2d2", "night": "#020a1a", "fog": "#4282b2",
            "clouds": "#e2f2ff", "sun": "#e2f2ff"}}"##,
    },
    Palette {
        name: "gold",
        title: "golden city",
        words: &["gold", "golden", "gilded"],
        alone: false,
        look: r##"{"colors": {"walls": ["#d6aa32", "#b28a22", "#eac252", "#c49a3a"], "floors": "#a28242",
            "streets": "#3a3222", "paving": "#caaa52", "grass": "#a29242", "stairs": "#e2ba42",
            "water": "#e2c262", "stone": "#cab282", "interior": "#f2e2b2", "metal": "#eac242",
            "trunks": "#5a4222"},
            "shine": {"walls": 0.8, "stairs": 0.8, "metal": 1, "water": 1},
            "sky": {"day": "#f2e2a2", "dusk": "#f2b242", "night": "#141006", "fog": "#eada92",
            "sun": "#ffe282", "clouds": "#fff2c2"}}"##,
    },
    Palette {
        name: "blood_moon",
        title: "blood moon",
        words: &["bloodmoon", "blood"],
        alone: true,
        look: r##"{"colors": {"walls": ["#3a2222", "#2a1a1a", "#4a2a2a", "#341c24"], "floors": "#2a1a1a",
            "streets": "#180c0c", "paving": "#3a2222", "grass": "#3a1212", "stairs": "#2e1c1c",
            "water": "#600a0a", "stone": "#3a2a2a", "interior": "#5a3a3a", "metal": "#2a1010",
            "trunks": "#140808"},
            "glow": {"water": 1, "grass": 0.15},
            "sky": {"day": "#904444", "dusk": "#c22212", "night": "#4a0808", "fog": "#4a0a0a",
            "sun": "#ff9a7a", "moon": "#ff2a1a", "clouds": "#4a1414", "moon_brightness": 5,
            "night_ambient": 4, "day_ambient": 0.7}}"##,
    },
    Palette {
        name: "autumn",
        title: "autumn city",
        words: &["autumn", "autumnal", "fall"],
        alone: false,
        look: r##"{"colors": {"walls": ["#b26232", "#c28242", "#8a4a32", "#d2a262"], "floors": "#8a5a32",
            "streets": "#504032", "paving": "#b28252", "grass": "#b28232", "stairs": "#a27252",
            "water": "#506272", "stone": "#a28262", "interior": "#e2caa2", "metal": "#5a4232",
            "trunks": "#4a2a1a"},
            "sky": {"day": "#cac8b8", "dusk": "#e28242", "night": "#100c0a", "fog": "#c2b2a2",
            "clouds": "#e2dac8", "sun": "#ffe2b2"}}"##,
    },
];

/// The palette a word names: its name ("blood_moon", "blood moon") or one of its words.
pub(crate) fn palette_named(word: &str) -> Option<&'static Palette> {
    let w = word.trim().to_lowercase().replace([' ', '-'], "_");
    let w = w
        .trim_end_matches("_city")
        .trim_end_matches("_world")
        .trim_end_matches("_palette");
    PALETTES
        .iter()
        .find(|p| p.name == w || p.words.contains(&w))
}

/// Words that ask for the designed look as a palette.
const DESIGNED: [&str; 7] = [
    "natural", "normal", "default", "designed", "design", "none", "original",
];

/// Applies a palette by name: the look as designed, then the palette's values. Told as the palette's title
/// ("Neon city"); "natural" brings the designed look back.
fn palette_patch(look: &mut CityLook, v: &Value, report: &mut Report) {
    let name = v.as_str().unwrap_or("").trim().to_lowercase();
    let before = look.clone();
    let words = if DESIGNED.contains(&name.as_str()) {
        look.reset();
        "the city has its designed look again".to_string()
    } else if let Some(p) = palette_named(&name) {
        look.reset();
        let values: Value = serde_json::from_str(p.look).expect("a palette is a JSON object");
        let mut inner = Report::default();
        patch(look, &values, &mut inner);
        report.skipped.extend(inner.skipped);
        p.title.to_string()
    } else {
        let names: Vec<&str> = PALETTES.iter().map(|p| p.name).collect();
        report.skipped.push(format!(
            "city palette: {} is none of {}",
            brief(v),
            names.join(", ")
        ));
        return;
    };
    if *look == before {
        report.same += 1;
    } else {
        report.changed.push(words);
    }
}

/// What a key of the `city` object is with its value (with the spellings the agent may use).
fn city_key<'a>(key: &'a str, value: &Value) -> &'a str {
    match key.trim().to_lowercase().as_str() {
        "colors" | "colours" | "color" | "colour" | "paint" => "colors",
        "textures" | "texture" | "materials" => "textures",
        "glow" | "glows" | "glowing" | "emissive" => "glow",
        "shine" | "shiny" | "shininess" | "gloss" | "polish" => "shine",
        "sky" | "light" | "lights" | "lighting" | "skies" => "sky",
        "palette" | "palettes" | "theme" => "palette",
        _ if crate::form::takes(key, value) => "form",
        _ => "",
    }
}

/// Patches the look with the `city` section of a patch (see the module doc). A palette comes first; a group,
/// a sky colour or a brightness given without its object is taken too (sloppy answers).
pub(crate) fn patch(look: &mut CityLook, v: &Value, report: &mut Report) {
    let Some(map) = v.as_object() else {
        report.skipped.push(format!(
            "city: {} is not a list of names and values",
            brief(v)
        ));
        return;
    };
    let (before, told) = (look.clone(), report.changed.len());
    let named = map.iter().find(|(k, v)| city_key(k, v) == "palette");
    if let Some((_, p)) = named {
        palette_patch(look, p, report);
    }
    patch_keys(look, map, report);
    // A palette written as its plain values (a saved game) is told by its title ("snow world"), not value
    // by value.
    if named.is_none()
        && *look != before
        && let Some(p) = PALETTES.iter().find(|p| {
            let values: Value = serde_json::from_str(p.look).expect("a palette is a JSON object");
            let mut made = CityLook::default();
            if let Some(values) = values.as_object() {
                patch_keys(&mut made, values, &mut Report::default());
            }
            made.json(false) == look.json(false)
        })
    {
        report.changed.truncate(told);
        report.changed.push(p.title.to_string());
    }
}

/// Patches the look with the keys of a `city` object other than the palette.
fn patch_keys(look: &mut CityLook, map: &Map<String, Value>, report: &mut Report) {
    for (key, value) in map {
        match city_key(key, value) {
            // The form is patched by the section (`CitySection::patch`).
            "palette" | "form" => {}
            "colors" => per_group(look, "colors", value, report, &group_colors),
            "textures" => per_group(look, "textures", value, report, &group_texture),
            "glow" => per_group(look, "glow", value, report, &|l, g, v, r| {
                number_patch(&glow_fields()[g as usize], l, "glow", v, r, &|x| {
                    glow_words(g, x)
                })
            }),
            "shine" => per_group(look, "shine", value, report, &|l, g, v, r| {
                number_patch(&shine_fields()[g as usize], l, "shine", v, r, &|x| {
                    shine_words(g, x)
                })
            }),
            "sky" => sky_patch(look, value, report),
            _ if Group::from_key(key).is_some() => per_group(
                look,
                "colors",
                &Value::Object(Map::from_iter([(key.clone(), value.clone())])),
                report,
                &group_colors,
            ),
            _ if SkyColor::from_key(key).is_some() || Light::from_key(key).is_some() => sky_patch(
                look,
                &Value::Object(Map::from_iter([(key.clone(), value.clone())])),
                report,
            ),
            _ => report.skipped.push(format!("unknown city field {key}")),
        }
    }
}

/// Words that make a wish one about the city's look (the agent then gets the `city` part of the prompt).
const LOOK_WORDS: &[&str] = &[
    "building",
    "buildings",
    "house",
    "houses",
    "wall",
    "walls",
    "city",
    "town",
    "street",
    "streets",
    "road",
    "roads",
    "floor",
    "floors",
    "roof",
    "roofs",
    "grass",
    "lawn",
    "water",
    "stair",
    "stairs",
    "stone",
    "paving",
    "pavement",
    "sidewalk",
    "plaza",
    "plazas",
    "railings",
    "trunk",
    "trunks",
    "sky",
    "skies",
    "fog",
    "mist",
    "sun",
    "moon",
    "cloud",
    "clouds",
    "nights",
    "days",
    "daylight",
    "moonlight",
    "sunlight",
    "palette",
    "texture",
    "textures",
    "brick",
    "world",
    "interior",
];

/// The things of the city a wish about destruction names as its target ("destroy that building", "level the
/// city"): no wish about their look unless a look word comes with them.
const TARGETS: [&str; 14] = [
    "building",
    "buildings",
    "house",
    "houses",
    "wall",
    "walls",
    "city",
    "town",
    "street",
    "streets",
    "road",
    "floor",
    "roof",
    "world",
];

/// Whether a wish is about the city's look: a word of it or a palette's. In a wish about destruction the
/// things it blows up count only with a colour or look word ("blow up that building" is none, "make the
/// buildings red and blow that up" is one).
pub(crate) fn about(line: &str) -> bool {
    let lower = line.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let looks = |w: &str| {
        look_color(w).is_some()
            || [
                "glow", "glowing", "shiny", "matte", "paint", "colour", "color", "colours",
                "colors", "brighter", "darker", "neon",
            ]
            .contains(&w)
    };
    let targets_only = crate::tuning::about_destruction(line) && !words.iter().any(|w| looks(w));
    words.iter().any(|w| {
        (LOOK_WORDS.contains(w) && !(targets_only && TARGETS.contains(w)))
            || palette_named(w).is_some()
    })
}

/// `city`: the city's look (see the module doc) and, under `form`, its form (`form::CityForm`: building
/// styles, roofs, windows, sizes, trees).
pub(crate) struct CitySection;

impl Section for CitySection {
    fn key(&self) -> &'static str {
        "city"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let look = p.tuning.city.json(full);
        let form = p.tuning.form.json(full);
        if form.is_null() {
            return look;
        }
        let mut map = match look {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        map.insert("form".into(), form);
        Value::Object(map)
    }

    /// The look, then the form: what stands under `form`, and the form's own keys the agent put next to it.
    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        patch(&mut p.tuning.city, v, report);
        let Some(map) = v.as_object() else {
            return;
        };
        let mut form = Map::new();
        for (key, value) in map.iter().filter(|(k, v)| city_key(k, v) == "form") {
            let whole = ["form", "forms", "shape"].contains(&key.trim().to_lowercase().as_str());
            match value {
                Value::Object(inner) if whole => form.extend(inner.clone()),
                _ if whole => report.skipped.push(format!(
                    "city form: {} is not a list of names and values",
                    brief(value)
                )),
                _ => {
                    form.insert(key.clone(), value.clone());
                }
            }
        }
        if !form.is_empty() {
            crate::form::patch(&mut p.tuning.form, &Value::Object(form), report);
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.city.reset();
        p.tuning.form = crate::form::CityForm::default();
    }

    /// Nothing for a wish about something else; else the keys, groups, palettes, the look now and two
    /// examples, and the form's part for a wish about the form.
    fn schema(&self, p: &Parts, line: &str) -> String {
        // A wish that is only about weapons names no part of the city ("go through walls").
        if crate::commands::weapons_only(line, p.tuning) {
            return String::new();
        }
        // The city as a whole may be changed in its form too ("give the city a medieval look").
        let whole = line
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| ["city", "town", "cities", "towns", "village", "metropolis"].contains(&w));
        let form = if crate::form::about(line) || (whole && about(line)) {
            crate::form::schema(&p.tuning.form)
        } else {
            String::new()
        };
        if !about(line) {
            return form;
        }
        let look = &p.tuning.city;
        let groups: Vec<String> = Group::ALL
            .iter()
            .map(|g| match g.meaning() {
                "" => g.id().to_string(),
                m => format!("{} ({m})", g.id()),
            })
            .collect();
        let palettes: Vec<&str> = PALETTES.iter().map(|p| p.name).collect();
        let now = if look.designed() {
            "as designed".to_string()
        } else {
            look.json(false).to_string()
        };
        form + &format!(
            "City look, key \"city\" (give only what changes). A colour: {}, with \"dark\", \"light\", \
             \"pale\" or \"bright\" before it, or \"#rrggbb\". \"colors\": {{<group>: a colour, a list of \
             colours (the group's styles take them in turn), \"random\" or \"natural\"}}; \"textures\": \
             {{<group>: {} or \"natural\"}}; \"glow\": {{<group>: 0-5 (shines in its own colour)}}; \"shine\": \
             {{<group>: 0-1 (1 polished)}}; \"sky\": {{\"day\", \"night\", \"dusk\", \"fog\" (\"sky\": follows \
             the sky), \"sun\", \"moon\", \"clouds\": a colour or \"natural\"; {}}}; \"palette\": one of {} or \
             \"natural\" (sets the whole look; the other keys go on top).\n\
             Groups: {}.\n\
             City look now: {now}\n\
             Examples. \"red and white buildings, glowing blue streets\": {{\"city\": {{\"colors\": {{\"walls\": \
             [\"red\", \"white\"], \"streets\": \"blue\"}}, \"glow\": {{\"streets\": 2}}}}}}. \"a dark city with \
             bright nights\": {{\"city\": {{\"palette\": \"noir\", \"sky\": {{\"night_ambient\": 3, \
             \"moon_brightness\": 3}}}}}}.\n",
            color_list(),
            texture_names(),
            fields_schema(light_fields().iter(), look).replace('\n', "; "),
            palettes.join(", "),
            groups.join(", "),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Patches a look and returns the report.
    fn apply(look: &mut CityLook, v: Value) -> Report {
        let mut report = Report::default();
        patch(look, &v, &mut report);
        report
    }

    #[test]
    fn the_section_round_trips() {
        let mut look = CityLook::default();
        assert!(look.designed());
        assert_eq!(look.json(false), Value::Null);
        let r = apply(
            &mut look,
            json!({"colors": {"walls": ["red", "#102030"], "grass": "pink", "streets": "random"},
                "textures": {"floors": "wooden", "walls": "brick"}, "glow": {"streets": 2.5},
                "shine": {"water": 0.4}, "sky": {"day": "green", "fog": "red", "moon": "dark red",
                "night_ambient": 2, "sun_brightness": 0.5}}),
        );
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        let saved = look.json(false);
        let full = look.json(true);
        assert_eq!(full["colors"]["floors"], "natural");
        assert_eq!(full["sky"]["night"], "natural");
        assert_eq!(full["sky"]["fog"], "red");
        assert_eq!(saved["textures"]["floors"], "wood");
        assert_eq!(saved["colors"]["walls"], json!(["red", "#102030"]));
        // "random" is saved as the colours it rolled.
        assert!(
            saved["colors"]["streets"]
                .as_str()
                .unwrap()
                .starts_with('#')
        );
        for doc in [saved, full] {
            let mut back = CityLook::default();
            let r = apply(&mut back, doc.clone());
            assert!(r.skipped.is_empty(), "{:?}", r.skipped);
            assert_eq!(back.json(true), look.json(true));
            assert_eq!(back.json(false), look.json(false));
        }
        look.reset();
        assert!(look.designed());
    }

    #[test]
    fn palettes_apply_and_differ() {
        let mut seen: Vec<Value> = Vec::new();
        assert!(PALETTES.len() >= 12);
        for p in &PALETTES {
            let mut look = CityLook::default();
            let r = apply(&mut look, json!({"palette": p.name}));
            assert!(r.skipped.is_empty(), "{}: {:?}", p.name, r.skipped);
            assert_eq!(r.changed, vec![p.title.to_string()], "{}", p.name);
            assert!(!look.designed(), "{}", p.name);
            // Every group gets a colour of the palette.
            for g in Group::ALL {
                assert!(!look.group(g).colors.is_empty(), "{} {}", p.name, g.id());
            }
            let doc = look.json(false);
            // Saved as plain values and loaded: told by its title again.
            let mut back = CityLook::default();
            let r = apply(&mut back, doc.clone());
            assert_eq!(r.changed, vec![p.title.to_string()], "{} loaded", p.name);
            assert!(!seen.contains(&doc), "{} repeats a palette", p.name);
            seen.push(doc);
            // Again: nothing changes.
            let r = apply(&mut look, json!({"palette": p.name}));
            assert_eq!((r.changed.len(), r.same), (0, 1));
            for w in p.words {
                assert_eq!(palette_named(w).map(|x| x.name), Some(p.name));
            }
        }
        // A palette and keys on top; the designed look back.
        let mut look = CityLook::default();
        apply(
            &mut look,
            json!({"palette": "neon", "colors": {"walls": "white"}}),
        );
        assert_eq!(look.json(false)["colors"]["walls"], "white");
        assert!(look.group(Group::Walls).glow > 0.0);
        let r = apply(&mut look, json!({"palette": "natural"}));
        assert!(look.designed() && r.changed == ["the city has its designed look again"]);
        let r = apply(&mut look, json!({"palette": "rainbow"}));
        assert!(r.skipped[0].contains("rainbow"), "{r:?}");
    }

    #[test]
    fn colours_lists_and_random() {
        let mut look = CityLook::default();
        let r = apply(&mut look, json!({"colors": {"walls": "blue and yellow"}}));
        assert_eq!(r.changed, ["the buildings are blue and yellow"]);
        let r = apply(
            &mut look,
            json!({"colours": {"buildings": ["red", "white", "blue"]}}),
        );
        assert_eq!(r.changed, ["the buildings are red, white and blue"]);
        let r = apply(
            &mut look,
            json!({"colors": {"grass": ["pink"]}, "water": "green"}),
        );
        assert_eq!(r.changed, ["the grass is pink", "the water is green"]);
        // The same again changes nothing; "random" always rolls new colours.
        let r = apply(&mut look, json!({"colors": {"grass": "pink"}}));
        assert_eq!((r.changed.len(), r.same), (0, 1));
        apply(&mut look, json!({"colors": {"walls": "random"}}));
        let first = look.group(Group::Walls).colors.clone();
        assert_eq!(first.len(), 6);
        let r = apply(&mut look, json!({"colors": {"walls": "random"}}));
        assert_eq!(r.changed, ["the buildings have random colours"]);
        assert_ne!(look.group(Group::Walls).colors, first);
        // Several colours: the styles take them in turn, each a little lighter or darker.
        let natural = Natural {
            color: Color::WHITE,
            tex: Tex::Plaster,
            seed: 9,
            roughness: 0.9,
        };
        apply(&mut look, json!({"colors": {"walls": ["red", "blue"]}}));
        let g = look.group(Group::Walls);
        let s: Vec<Surface> = (0..4).map(|i| surface(g, &natural, i, 16)).collect();
        let hue = |c: Color| Hsla::from(c).hue;
        assert!((hue(s[0].color) - hue(s[2].color)).abs() < 1.0);
        assert!((hue(s[0].color) - hue(s[1].color)).abs() > 100.0);
        assert_ne!(s[0].color, s[2].color);
        // Unknown groups and bad values are skipped and named.
        let r = apply(
            &mut look,
            json!({"colors": {"towers2": "red", "walls": "bright nothing"}, "bogus": 1}),
        );
        assert_eq!(r.skipped.len(), 3, "{r:?}");
        assert!(r.changed.is_empty());
    }

    #[test]
    fn glow_shine_texture_and_light() {
        let mut look = CityLook::default();
        let r = apply(
            &mut look,
            json!({"glow": {"walls": 9}, "shine": {"walls": 1},
                "textures": {"walls": "bricks", "grass": "brick", "water": "grass"}}),
        );
        assert_eq!(look.group(Group::Walls).glow, 5.0);
        assert!(
            r.changed
                .contains(&"the buildings glow at strength 5 (the highest it goes)".to_string()),
            "{r:?}"
        );
        assert!(
            r.changed
                .contains(&"the buildings are polished and shiny".to_string())
        );
        assert!(r.changed.contains(&"the buildings are brick".to_string()));
        assert!(r.changed.contains(&"the grass is brick".to_string()));
        assert_eq!(r.skipped.len(), 1, "{r:?}");
        let natural = Natural {
            color: Color::srgb(0.2, 0.1, 0.4),
            tex: Tex::Plaster,
            seed: 77,
            roughness: 0.9,
        };
        let s = surface(look.group(Group::Walls), &natural, 5, 16);
        assert_eq!((s.tex, s.seed), (Tex::Brick, 2));
        assert!(s.roughness < 0.1 && s.metallic > 0.0);
        let top = s.glow.red.max(s.glow.green).max(s.glow.blue);
        assert!((top - GLOW_NITS * 5.0).abs() < 0.01, "{top}");
        let plain_surface = surface(look.group(Group::Streets), &natural, 0, 1);
        assert_eq!(plain_surface.glow, LinearRgba::BLACK);
        assert_eq!((plain_surface.tex, plain_surface.seed), (Tex::Plaster, 77));
        // The nights and days as one; a factor kept in its range; NaN refused.
        let r = apply(
            &mut look,
            json!({"sky": {"night_ambient": 2, "moon_brightness": 2, "sun_brightness": 20}}),
        );
        assert_eq!(
            r.changed,
            [
                "the sun is 10 times brighter (the highest it goes)",
                "the nights are 2 times brighter"
            ]
        );
        let r = apply(&mut look, json!({"sky": {"nights": 0}}));
        assert_eq!(r.changed, ["the nights are pitch black"]);
        let r = apply(&mut look, json!({"sky": {"days": 0.5}}));
        assert_eq!(r.changed, ["the days are 2 times darker"]);
        let r = apply(&mut look, json!({"sky": {"moon": "nan", "day": ["green"]}}));
        assert_eq!(r.changed, ["the sky is green by day"]);
        assert_eq!(r.skipped.len(), 1);
        let r = apply(&mut look, json!({"sky": {"fog": "sky"}}));
        assert_eq!(r.same, 1);
    }
}
