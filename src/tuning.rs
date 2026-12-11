//! Game settings the player can change by voice or text (`commands`, or the AI agent there for any wish):
//! every `Knob` is a factor (1 = as designed), a switch, a share (0..1) or a count, read by the systems it
//! concerns; `Tuning` also holds the creatures' look (`Species`, fur colour, eye colour).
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

use crate::creatures::Species;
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

/// The settings: one value per knob, and the creatures' look (fur and eye colour: name and colour, None:
/// natural).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Tuning {
    values: [f32; Knob::COUNT],
    pub(crate) species: Species,
    pub(crate) color: Option<(&'static str, Color)>,
    pub(crate) eyes: Option<(&'static str, Color)>,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            values: Knob::ALL.map(Knob::default_value),
            species: Species::Dog,
            color: None,
            eyes: None,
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

    /// Sets a knob, kept in its range (a switch is on above 0.5, a count is whole).
    pub(crate) fn set(&mut self, k: Knob, v: f32) {
        let (lo, hi) = k.range();
        let v = v.clamp(lo, hi);
        self.values[k as usize] = match k.unit() {
            Unit::Switch => f32::from(u8::from(v > 0.5)),
            Unit::Count => v.round(),
            _ => v,
        };
    }

    /// The settings that differ from the design, in words (empty when none).
    pub(crate) fn changes(&self) -> String {
        let mut list: Vec<String> = Knob::ALL
            .iter()
            .filter(|k| self.get(**k) != k.default_value())
            .map(|k| format!("{} {}", k.id(), value_text(*k, self.get(*k))))
            .collect();
        if self.species != Species::Dog {
            list.push(format!("species {}", self.species.name()));
        }
        if let Some((name, _)) = self.color {
            list.push(format!("creature_color {name}"));
        }
        if let Some((name, _)) = self.eyes {
            list.push(format!("eye_color {name}"));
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
}
