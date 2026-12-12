//! Game settings the player can change by voice or text (`commands`, or the AI agent there for any wish):
//! every `Knob` is a factor (1 = as designed), a switch, a share (0..1) or a count, read by the systems it
//! concerns; `Tuning` also holds the kinds of creatures (`creatures::Kind`: name, body, size, share, own
//! factors; several live at once, as designed one kind, the dog) and the kind the pets are. The knobs of the
//! creatures multiply every kind.
//! Creatures (`dogs`): pack count and size, speed, bite, health, sight, leaps, smartness, persistence,
//! barking, size, the tame share (wild creatures that never hunt the player) and pets (companions that follow
//! and defend the player). Strangers (`watchers`): count. Player (`player`, `health`): run speed, jump height,
//! gravity, god mode, health regrowth. Weapons (`weapon`): infinite ammo, pistol damage. World: the speed of
//! time (`daylight`), light stick life (`lightsticks`); fog distance and flashlight range are applied here.
//! City (`level::City`): building height, density, towers, pits and their depth, passages, wings, hills; a
//! change rebuilds the world around the player.
//! Other players (`rivals`): count, enemy share, teamwork share, aim, damage, health, speed, smartness, rope
//! use, night hiding share.
//! Each knob has an id (the AI agent's name for it), words for the watch, a range and a default.

use bevy::prelude::*;

use crate::creatures::{self, Kind, MAX_KINDS, Species};
use crate::player::Player;

pub struct TuningPlugin;

impl Plugin for TuningPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Tuning::default())
            .add_systems(Update, apply);
    }
}

/// A changeable setting (declared in the order of `ALL`, which is its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Knob {
    Dogs,
    PackSize,
    DogSpeed,
    DogBite,
    DogHealth,
    DogSight,
    DogLeap,
    DogSmart,
    DogChase,
    Barking,
    Size,
    Tame,
    Pets,
    Strangers,
    RunSpeed,
    Jump,
    Gravity,
    God,
    Regen,
    Ammo,
    PistolDamage,
    TimeSpeed,
    Fog,
    Sticks,
    Flashlight,
    BuildingHeight,
    BuildingDensity,
    Towers,
    Pits,
    PitDepth,
    Passages,
    Wings,
    Hills,
    Rivals,
    RivalEnemy,
    RivalTeam,
    RivalAim,
    RivalDamage,
    RivalHealth,
    RivalSpeed,
    RivalSmart,
    RivalRopes,
    RivalHide,
}

/// How a knob's value reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Times the designed value (default 1).
    Factor,
    /// On (1) or off (0, the default).
    Switch,
    /// A share 0..1 (default 0).
    Share,
    /// A whole number (default 0).
    Count,
}

impl Knob {
    pub(crate) const COUNT: usize = 43;
    pub(crate) const ALL: [Knob; Knob::COUNT] = [
        Knob::Dogs,
        Knob::PackSize,
        Knob::DogSpeed,
        Knob::DogBite,
        Knob::DogHealth,
        Knob::DogSight,
        Knob::DogLeap,
        Knob::DogSmart,
        Knob::DogChase,
        Knob::Barking,
        Knob::Size,
        Knob::Tame,
        Knob::Pets,
        Knob::Strangers,
        Knob::RunSpeed,
        Knob::Jump,
        Knob::Gravity,
        Knob::God,
        Knob::Regen,
        Knob::Ammo,
        Knob::PistolDamage,
        Knob::TimeSpeed,
        Knob::Fog,
        Knob::Sticks,
        Knob::Flashlight,
        Knob::BuildingHeight,
        Knob::BuildingDensity,
        Knob::Towers,
        Knob::Pits,
        Knob::PitDepth,
        Knob::Passages,
        Knob::Wings,
        Knob::Hills,
        Knob::Rivals,
        Knob::RivalEnemy,
        Knob::RivalTeam,
        Knob::RivalAim,
        Knob::RivalDamage,
        Knob::RivalHealth,
        Knob::RivalSpeed,
        Knob::RivalSmart,
        Knob::RivalRopes,
        Knob::RivalHide,
    ];

    /// The AI agent's name for it.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Knob::Dogs => "creature_packs",
            Knob::PackSize => "pack_size",
            Knob::DogSpeed => "creature_speed",
            Knob::DogBite => "creature_bite",
            Knob::DogHealth => "creature_health",
            Knob::DogSight => "creature_sight",
            Knob::DogLeap => "creature_leaps",
            Knob::DogSmart => "creature_smartness",
            Knob::DogChase => "creature_persistence",
            Knob::Barking => "barking",
            Knob::Size => "creature_size",
            Knob::Tame => "tame_share",
            Knob::Pets => "pets",
            Knob::Strangers => "strangers",
            Knob::RunSpeed => "run_speed",
            Knob::Jump => "jump_height",
            Knob::Gravity => "gravity",
            Knob::God => "god_mode",
            Knob::Regen => "health_regen",
            Knob::Ammo => "infinite_ammo",
            Knob::PistolDamage => "pistol_damage",
            Knob::TimeSpeed => "time_speed",
            Knob::Fog => "fog_distance",
            Knob::Sticks => "light_stick_time",
            Knob::Flashlight => "flashlight_range",
            Knob::BuildingHeight => "building_height",
            Knob::BuildingDensity => "building_density",
            Knob::Towers => "towers",
            Knob::Pits => "pits",
            Knob::PitDepth => "pit_depth",
            Knob::Passages => "passages",
            Knob::Wings => "building_wings",
            Knob::Hills => "hills",
            Knob::Rivals => "rivals",
            Knob::RivalEnemy => "rival_enemy_share",
            Knob::RivalTeam => "rival_teamwork",
            Knob::RivalAim => "rival_aim",
            Knob::RivalDamage => "rival_damage",
            Knob::RivalHealth => "rival_health",
            Knob::RivalSpeed => "rival_speed",
            Knob::RivalSmart => "rival_smartness",
            Knob::RivalRopes => "rival_ropes",
            Knob::RivalHide => "rival_night_hiding",
        }
    }

    /// Words for the watch's answer.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Knob::Dogs => "the number of packs",
            Knob::PackSize => "the pack size",
            Knob::DogSpeed => "creature speed",
            Knob::DogBite => "creature bite strength",
            Knob::DogHealth => "creature health",
            Knob::DogSight => "creature sight",
            Knob::DogLeap => "creature leaps",
            Knob::DogSmart => "creature smartness",
            Knob::DogChase => "how long creatures chase",
            Knob::Barking => "barking",
            Knob::Size => "creature size",
            Knob::Tame => "the tame share",
            Knob::Pets => "your pets",
            Knob::Strangers => "the number of strangers",
            Knob::RunSpeed => "your running speed",
            Knob::Jump => "your jump height",
            Knob::Gravity => "gravity",
            Knob::God => "god mode",
            Knob::Regen => "health regrowth",
            Knob::Ammo => "infinite ammo",
            Knob::PistolDamage => "pistol damage",
            Knob::TimeSpeed => "the speed of time",
            Knob::Fog => "fog distance",
            Knob::Sticks => "light stick time",
            Knob::Flashlight => "flashlight range",
            Knob::BuildingHeight => "building height",
            Knob::BuildingDensity => "the number of buildings",
            Knob::Towers => "the number of towers",
            Knob::Pits => "the number of pits",
            Knob::PitDepth => "pit depth",
            Knob::Passages => "the bridges and corridors between buildings",
            Knob::Wings => "building wings",
            Knob::Hills => "hill height",
            Knob::Rivals => "the number of other players",
            Knob::RivalEnemy => "the share of enemy players",
            Knob::RivalTeam => "enemy teamwork",
            Knob::RivalAim => "the other players' aim",
            Knob::RivalDamage => "the other players' damage",
            Knob::RivalHealth => "the other players' health",
            Knob::RivalSpeed => "the other players' speed",
            Knob::RivalSmart => "the other players' smartness",
            Knob::RivalRopes => "the other players' rope use",
            Knob::RivalHide => "night hiding of other players",
        }
    }

    /// What it does, for the AI agent.
    pub(crate) fn meaning(self) -> &'static str {
        match self {
            Knob::Dogs => "how many hostile packs roam (0 = none)",
            Knob::PackSize => "creatures per pack",
            Knob::DogSpeed => "how fast creatures run",
            Knob::DogBite => "damage of a bite (0 = harmless)",
            Knob::DogHealth => "how many hits a creature takes",
            Knob::DogSight => "how far creatures see",
            Knob::DogLeap => "how often creatures leap at the face",
            Knob::DogSmart => "how well creatures find paths",
            Knob::DogChase => "how long creatures chase without a trace",
            Knob::Barking => "how often creatures bark (0 = silent)",
            Knob::Size => "body size of creatures",
            Knob::Tame => {
                "share of wild creatures that are tame and never hunt the player (1 = all)"
            }
            Knob::Pets => "pet creatures that follow the player and fight hostile ones",
            Knob::Strangers => "how many strangers watch",
            Knob::RunSpeed => "player run speed",
            Knob::Jump => "player jump height",
            Knob::Gravity => "gravity",
            Knob::God => "player takes no damage",
            Knob::Regen => "how fast health regrows",
            Knob::Ammo => "magazine never empties",
            Knob::PistolDamage => "damage of a pistol hit",
            Knob::TimeSpeed => "speed of the day (0 = time stands still)",
            Knob::Fog => "how far the fog starts",
            Knob::Sticks => "how long light sticks glow",
            Knob::Flashlight => "how far the flashlight shines",
            Knob::BuildingHeight => {
                "floors of the buildings and towers (rebuilds the city around the player)"
            }
            Knob::BuildingDensity => {
                "share of blocks with a building instead of plazas and parks (rebuilds)"
            }
            Knob::Towers => "how often a building is a tower of 10-18 floors (rebuilds)",
            Knob::Pits => "how often a block is a deep pit with artifacts (0 = none; rebuilds)",
            Knob::PitDepth => "how deep the pits go (rebuilds)",
            Knob::Passages => {
                "corridors and bridges joining buildings over the streets (0 = none; rebuilds)"
            }
            Knob::Wings => {
                "wings that give buildings L, T, U and cross shapes (0 = plain boxes; rebuilds)"
            }
            Knob::Hills => "height of the terraced hills (0 = flat city; rebuilds)",
            Knob::Rivals => "how many other armed players roam (4 as designed; 0 = none)",
            Knob::RivalEnemy => {
                "share of other players that are enemies hunting the player (the rest are friends; 1 = all enemies)"
            }
            Knob::RivalTeam => {
                "share of enemy players that team up in a squad to surround the player"
            }
            Knob::RivalAim => "how well other players hit",
            Knob::RivalDamage => "damage of other players' shots",
            Knob::RivalHealth => "how many hits other players take",
            Knob::RivalSpeed => "how fast other players run",
            Knob::RivalSmart => "how well other players find paths, cover and react",
            Knob::RivalRopes => {
                "how often other players throw ropes to reach roofs and other buildings (0 = never)"
            }
            Knob::RivalHide => "share of other players that hide in buildings at night",
        }
    }

    pub(crate) fn unit(self) -> Unit {
        match self {
            Knob::God | Knob::Ammo => Unit::Switch,
            Knob::Tame | Knob::RivalEnemy | Knob::RivalTeam | Knob::RivalHide => Unit::Share,
            Knob::Pets => Unit::Count,
            _ => Unit::Factor,
        }
    }

    /// A switch (on / off) rather than an amount.
    pub(crate) fn is_switch(self) -> bool {
        self.unit() == Unit::Switch
    }

    /// The value as designed.
    pub(crate) fn default_value(self) -> f32 {
        match self {
            Knob::RivalEnemy => return 0.6,
            Knob::RivalTeam => return 0.6,
            Knob::RivalHide => return 0.7,
            _ => {}
        }
        if self.unit() == Unit::Factor {
            1.0
        } else {
            0.0
        }
    }

    /// The range the value stays in.
    pub(crate) fn range(self) -> (f32, f32) {
        match self {
            Knob::Dogs | Knob::Strangers => (0.0, 3.0),
            Knob::PackSize => (0.3, 3.0),
            Knob::DogBite => (0.0, 5.0),
            Knob::DogHealth => (0.1, 10.0),
            Knob::DogSight => (0.2, 4.0),
            Knob::DogLeap => (0.0, 3.0),
            Knob::DogSmart => (0.0, 3.0),
            Knob::DogChase => (0.2, 5.0),
            Knob::Barking => (0.0, 4.0),
            Knob::Size => (0.3, 4.0),
            Knob::Tame => (0.0, 1.0),
            Knob::Pets => (0.0, 8.0),
            Knob::DogSpeed | Knob::RunSpeed => (0.3, 3.0),
            Knob::Jump => (0.3, 4.0),
            Knob::Gravity => (0.15, 3.0),
            Knob::Regen => (0.0, 20.0),
            Knob::PistolDamage => (0.2, 10.0),
            Knob::TimeSpeed => (0.0, 20.0),
            Knob::Fog => (0.3, 5.0),
            Knob::Sticks | Knob::Flashlight => (0.25, 4.0),
            Knob::BuildingHeight => (0.3, 3.0),
            Knob::BuildingDensity => (0.0, 2.0),
            Knob::Towers | Knob::Pits => (0.0, 5.0),
            Knob::PitDepth => (0.3, 2.0),
            Knob::Passages => (0.0, 2.0),
            Knob::Wings => (0.0, 3.0),
            Knob::Hills => (0.0, 3.0),
            Knob::God | Knob::Ammo => (0.0, 1.0),
            Knob::Rivals => (0.0, 3.0),
            Knob::RivalEnemy | Knob::RivalTeam | Knob::RivalHide => (0.0, 1.0),
            Knob::RivalAim | Knob::RivalSmart | Knob::RivalRopes => (0.0, 3.0),
            Knob::RivalDamage => (0.0, 5.0),
            Knob::RivalHealth => (0.1, 10.0),
            Knob::RivalSpeed => (0.3, 3.0),
        }
    }
}

/// The settings: one value per knob, the kinds of creatures that live in the world (never none; as designed
/// one kind, the dog) and the kind the pets are (None: the first kind).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Tuning {
    values: [f32; Knob::COUNT],
    kinds: Vec<Kind>,
    pet_kind: Option<String>,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            values: Knob::ALL.map(Knob::default_value),
            kinds: vec![Kind::preset(Species::Dog)],
            pet_kind: None,
        }
    }
}

impl Tuning {
    /// A knob's value (a switch as 0 or 1).
    pub(crate) fn get(&self, k: Knob) -> f32 {
        self.values[k as usize]
    }

    /// A switch is on.
    pub(crate) fn on(&self, k: Knob) -> bool {
        self.get(k) > 0.5
    }

    /// Sets a knob, kept in its range (a switch is on above 0.5, a count is whole); a value that is not a
    /// number changes nothing.
    pub(crate) fn set(&mut self, k: Knob, v: f32) {
        if v.is_nan() {
            return;
        }
        let (lo, hi) = k.range();
        let v = v.clamp(lo, hi);
        self.values[k as usize] = match k.unit() {
            Unit::Switch => f32::from(u8::from(v > 0.5)),
            Unit::Count => v.round(),
            _ => v,
        };
    }

    /// The kinds of creatures, at least one.
    pub(crate) fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    /// Replaces the kinds: at most `MAX_KINDS`, one per name (the first of a name stays); none brings the
    /// designed dog back. A pet kind that is gone is forgotten.
    pub(crate) fn set_kinds(&mut self, kinds: Vec<Kind>) {
        self.kinds.clear();
        for kind in kinds {
            if self.kinds.len() < MAX_KINDS && self.kinds.iter().all(|k| k.name != kind.name) {
                self.kinds.push(kind);
            }
        }
        if self.kinds.is_empty() {
            self.kinds.push(Kind::preset(Species::Dog));
        }
        let pets = self.pet_kind.take();
        self.set_pet_kind(pets);
    }

    /// The creatures are as designed: one kind, the dog.
    pub(crate) fn designed_kinds(&self) -> bool {
        self.kinds == [Kind::preset(Species::Dog)]
    }

    /// The kind most creatures are: the one with the largest share (the first of equals).
    pub(crate) fn main_kind(&self) -> &Kind {
        self.kinds
            .iter()
            .reduce(|best, k| if k.share > best.share { k } else { best })
            .expect("at least one kind")
    }

    /// The kind spoken words mean (`creatures::find`).
    pub(crate) fn find_kind(&self, words: &str) -> Option<usize> {
        creatures::find(&self.kinds, words)
    }

    /// The kind the pets are: the chosen one, else the first.
    pub(crate) fn pet_kind(&self) -> &Kind {
        self.pet_kind
            .as_ref()
            .and_then(|name| self.kinds.iter().find(|k| k.name == *name))
            .unwrap_or(&self.kinds[0])
    }

    /// The pet kind when one was chosen that is not the first kind anyway.
    pub(crate) fn pet_choice(&self) -> Option<&str> {
        self.pet_kind.as_deref()
    }

    /// Chooses the kind the pets are by its name; None, the first kind's name or a name no kind has: the
    /// first kind.
    pub(crate) fn set_pet_kind(&mut self, name: Option<String>) {
        self.pet_kind = name.filter(|n| self.kinds.iter().skip(1).any(|k| k.name == *n));
    }

    /// Every creature becomes one kind of this preset, in the colours the creatures had (as the old single
    /// species did); the settings stay.
    pub(crate) fn set_species(&mut self, base: Species) {
        let mut kind = Kind::preset(base);
        let old = self.main_kind().body;
        (kind.body.color, kind.body.eyes) = (old.color, old.eyes);
        self.set_kinds(vec![kind]);
    }

    /// Paints the body of every kind (None: natural colours).
    pub(crate) fn paint_creatures(&mut self, color: Option<Color>) {
        for kind in &mut self.kinds {
            kind.body.color = color;
        }
    }

    /// Colours the eyes of every kind's hostile creatures (None: red as designed).
    pub(crate) fn paint_eyes(&mut self, color: Option<Color>) {
        for kind in &mut self.kinds {
            kind.body.eyes = color;
        }
    }

    /// The kinds in words: "dogs", "dogs and giant spiders", "dogs, wolves and bears".
    pub(crate) fn kinds_text(&self) -> String {
        let names: Vec<String> = self.kinds.iter().map(Kind::plural).collect();
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.concat(),
        }
    }

    /// The settings that differ from the design, in words (empty when none).
    pub(crate) fn changes(&self) -> String {
        let mut list: Vec<String> = Knob::ALL
            .iter()
            .filter(|k| self.get(**k) != k.default_value())
            .map(|k| format!("{} {}", k.id(), value_text(*k, self.get(*k))))
            .collect();
        if !self.designed_kinds() {
            // A kind that is no plain preset under its own name was changed by the player.
            let changed = self
                .kinds
                .iter()
                .any(|k| *k != Kind::named(&k.name, k.body.base));
            let note = if changed { " (changed)" } else { "" };
            list.push(format!("creatures {}{note}", self.kinds_text()));
        }
        if let Some(name) = &self.pet_kind {
            list.push(format!("pet_kind {name}"));
        }
        list.join(", ")
    }
}

/// A value as the agent and the facts read it.
pub(crate) fn value_text(k: Knob, v: f32) -> String {
    match k.unit() {
        Unit::Switch => if v > 0.5 { "on" } else { "off" }.into(),
        Unit::Count => format!("{v:.0}"),
        _ => format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string(),
    }
}

/// Fog distance (45-115 m as designed) and flashlight range (90 m) follow their factors.
fn apply(
    tuning: Res<Tuning>,
    mut fog: Query<&mut DistanceFog, With<Player>>,
    mut lamps: Query<&mut SpotLight>,
) {
    if !tuning.is_changed() {
        return;
    }
    let (f, l) = (tuning.get(Knob::Fog), tuning.get(Knob::Flashlight));
    for mut fog in &mut fog {
        fog.falloff = FogFalloff::Linear {
            start: 45.0 * f,
            end: 115.0 * f,
        };
    }
    for mut lamp in &mut lamps {
        lamp.range = 90.0 * l;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values stay in their ranges, switches follow 0 / 1, counts are whole, and get reads back what set wrote.
    #[test]
    fn knobs_keep_their_ranges() {
        let mut t = Tuning::default();
        t.set(Knob::Gravity, 0.0);
        assert_eq!(t.get(Knob::Gravity), Knob::Gravity.range().0);
        t.set(Knob::Dogs, 10.0);
        assert_eq!(t.get(Knob::Dogs), 3.0);
        t.set(Knob::God, 0.7);
        assert!(t.on(Knob::God));
        t.set(Knob::God, 0.0);
        assert!(!t.on(Knob::God));
        t.set(Knob::Pets, 2.4);
        assert_eq!(t.get(Knob::Pets), 2.0);
        assert_eq!(t.changes(), "creature_packs 3, pets 2, gravity 0.15");
        // Not a number: nothing changes.
        t.set(Knob::Gravity, f32::NAN);
        t.set(Knob::Pets, f32::NAN);
        assert_eq!(t.changes(), "creature_packs 3, pets 2, gravity 0.15");
        for (i, k) in Knob::ALL.iter().enumerate() {
            assert_eq!(*k as usize, i, "{k:?} out of order");
            let (lo, hi) = k.range();
            let d = k.default_value();
            assert!(lo <= d && d <= hi, "{k:?}");
        }
        let mut ids: Vec<&str> = Knob::ALL.iter().map(|k| k.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Knob::COUNT);
    }

    /// The kinds are never none and one per name; the old single species and its colours still work on
    /// them; the pet kind follows the kinds; the changes name the kinds.
    #[test]
    fn kinds_of_creatures() {
        let mut t = Tuning::default();
        assert!(t.designed_kinds());
        assert_eq!((t.kinds().len(), t.kinds()[0].name.as_str()), (1, "dog"));
        assert_eq!(t.kinds_text(), "dogs");
        assert_eq!(t.pet_kind().name, "dog");
        assert_eq!(t.changes(), "");

        // The old way: one species, the colours of all.
        let pink = Color::srgb(0.95, 0.45, 0.7);
        t.paint_creatures(Some(pink));
        t.paint_eyes(Some(Color::WHITE));
        t.set_species(Species::Spider);
        assert_eq!(t.kinds().len(), 1);
        let spider = &t.kinds()[0];
        assert_eq!(
            (spider.name.as_str(), spider.body.base),
            ("spider", Species::Spider)
        );
        assert_eq!(
            (spider.body.color, spider.body.eyes),
            (Some(pink), Some(Color::WHITE))
        );
        assert_eq!(t.changes(), "creatures spiders (changed)");
        t.paint_creatures(None);
        t.paint_eyes(None);
        assert_eq!(t.changes(), "creatures spiders");

        // Several kinds: one per name, at most `MAX_KINDS`, never none.
        let mut giant = Kind::named("giant spider", Species::Spider);
        giant.size = 3.0;
        giant.share = 2.0;
        t.set_kinds(vec![
            Kind::preset(Species::Dog),
            giant,
            Kind::preset(Species::Dog),
            Kind::preset(Species::Bear),
        ]);
        assert_eq!(t.kinds_text(), "dogs, giant spiders and bears");
        assert_eq!(t.main_kind().name, "giant spider");
        assert_eq!(t.find_kind("the bears"), Some(2));
        assert_eq!(
            t.changes(),
            "creatures dogs, giant spiders and bears (changed)"
        );
        let mut even = t.kinds().to_vec();
        even[1].share = 1.0;
        t.set_kinds(even);
        assert_eq!(t.main_kind().name, "dog");

        // Pets are of the first kind until one is chosen; a removed pet kind is forgotten.
        t.set_pet_kind(Some("bear".into()));
        assert_eq!(
            (t.pet_kind().name.as_str(), t.pet_choice()),
            ("bear", Some("bear"))
        );
        assert!(t.changes().ends_with("pet_kind bear"));
        t.set_pet_kind(Some("dog".into()));
        assert_eq!((t.pet_kind().name.as_str(), t.pet_choice()), ("dog", None));
        t.set_pet_kind(Some("unicorn".into()));
        assert_eq!(t.pet_choice(), None);
        t.set_pet_kind(Some("bear".into()));
        t.set_kinds(vec![Kind::preset(Species::Dog), Kind::preset(Species::Cat)]);
        assert_eq!((t.pet_kind().name.as_str(), t.pet_choice()), ("dog", None));
        t.set_kinds(
            (0..30)
                .map(|i| Kind::named(&format!("kind {i}"), Species::Rat))
                .collect(),
        );
        assert_eq!(t.kinds().len(), MAX_KINDS);
        t.set_kinds(Vec::new());
        assert!(t.designed_kinds());
        assert_eq!(t, Tuning::default());
    }
}
