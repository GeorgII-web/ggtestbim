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
//! change rebuilds the world around the player. `city` is the city's look (`look::CityLook`), painted live;
//! `form` is the city's form (`form::CityForm`: building styles, roofs, windows, sizes, trees), a change of
//! it rebuilds the world like the city settings.
//! Other players (`rivals`): count, enemy share, teamwork share, aim, damage, health, speed, smartness, rope
//! use, night hiding share.
//! Destruction (`level`, `destruction`): collapse, destructible, blast size and damage, debris amount and
//! life, self damage, chain reactions of cars, the size from which creatures smash buildings, the blast
//! radius of pistol bullets and of the artifact gun (the last three are plain numbers, `Unit::Number`).
//! Each knob has an id (the AI agent's name for it), words for the watch, a range and a default.

use bevy::prelude::*;

use crate::creatures::{self, Kind, MAX_KINDS, Species};
use crate::form::CityForm;
use crate::look::CityLook;
use crate::targets::Sides;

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
    Wilds,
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
    FriendlyFire,
    Provoke,
    RivalNeutral,
    Collapse,
    Destructible,
    BlastSize,
    BlastDamage,
    DebrisAmount,
    DebrisLife,
    SelfDamage,
    ChainReaction,
    SmashSize,
    BulletBlast,
    ArtifactBlast,
    Quakes,
    Cars,
    CarSpeed,
    CarSize,
    Reckless,
    Parked,
    Clouds,
    CloudSize,
    CloudHeight,
    Wind,
    Weathers,
    StrangerSize,
    StrangerSpeed,
    StrangerHealth,
    RivalSize,
    FlashBright,
    StickBright,
    StickCount,
    ArtifactCount,
    Volume,
    Voice,
    VoiceRate,
    Radar,
    Compass,
    Crosshair,
    Corner,
    HealthBar,
    RadarRange,
    Fov,
    PlayerSize,
    MaxHealth,
    Jumps,
    FallDamage,
    WalkSpeed,
    Fly,
    FlySpeed,
    Ghost,
}

/// How a knob's value reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Times the designed value (default 1).
    Factor,
    /// On (1) or off (0); off as designed unless `default_value` says otherwise.
    Switch,
    /// A share 0..1 (default 0).
    Share,
    /// A whole number (default 0).
    Count,
    /// A plain number in its own measure (metres, a creature's size), its default from `default_value`.
    Number,
}

impl Knob {
    pub(crate) const COUNT: usize = 95;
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
        Knob::Wilds,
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
        Knob::FriendlyFire,
        Knob::Provoke,
        Knob::RivalNeutral,
        Knob::Collapse,
        Knob::Destructible,
        Knob::BlastSize,
        Knob::BlastDamage,
        Knob::DebrisAmount,
        Knob::DebrisLife,
        Knob::SelfDamage,
        Knob::ChainReaction,
        Knob::SmashSize,
        Knob::BulletBlast,
        Knob::ArtifactBlast,
        Knob::Quakes,
        Knob::Cars,
        Knob::CarSpeed,
        Knob::CarSize,
        Knob::Reckless,
        Knob::Parked,
        Knob::Clouds,
        Knob::CloudSize,
        Knob::CloudHeight,
        Knob::Wind,
        Knob::Weathers,
        Knob::StrangerSize,
        Knob::StrangerSpeed,
        Knob::StrangerHealth,
        Knob::RivalSize,
        Knob::FlashBright,
        Knob::StickBright,
        Knob::StickCount,
        Knob::ArtifactCount,
        Knob::Volume,
        Knob::Voice,
        Knob::VoiceRate,
        Knob::Radar,
        Knob::Compass,
        Knob::Crosshair,
        Knob::Corner,
        Knob::HealthBar,
        Knob::RadarRange,
        Knob::Fov,
        Knob::PlayerSize,
        Knob::MaxHealth,
        Knob::Jumps,
        Knob::FallDamage,
        Knob::WalkSpeed,
        Knob::Fly,
        Knob::FlySpeed,
        Knob::Ghost,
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
            Knob::Wilds => "wild_kinds",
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
            Knob::FriendlyFire => "friendly_fire",
            Knob::Provoke => "provoke",
            Knob::RivalNeutral => "rival_neutral_share",
            Knob::Collapse => "collapse",
            Knob::Destructible => "destructible",
            Knob::BlastSize => "blast_size",
            Knob::BlastDamage => "blast_damage",
            Knob::DebrisAmount => "debris_amount",
            Knob::DebrisLife => "debris_life",
            Knob::SelfDamage => "self_damage",
            Knob::ChainReaction => "chain_reaction",
            Knob::SmashSize => "smash_size",
            Knob::BulletBlast => "bullet_blast",
            Knob::ArtifactBlast => "artifact_blast",
            Knob::Quakes => "random_quakes",
            Knob::Cars => "cars",
            Knob::CarSpeed => "car_speed",
            Knob::CarSize => "car_size",
            Knob::Reckless => "reckless_cars",
            Knob::Parked => "parked_cars",
            Knob::Clouds => "clouds",
            Knob::CloudSize => "cloud_size",
            Knob::CloudHeight => "cloud_height",
            Knob::Wind => "wind",
            Knob::Weathers => "changing_weather",
            Knob::StrangerSize => "stranger_size",
            Knob::StrangerSpeed => "stranger_speed",
            Knob::StrangerHealth => "stranger_health",
            Knob::RivalSize => "rival_size",
            Knob::FlashBright => "flashlight_brightness",
            Knob::StickBright => "light_stick_brightness",
            Knob::StickCount => "light_sticks",
            Knob::ArtifactCount => "artifacts_per_pit",
            Knob::Volume => "volume",
            Knob::Voice => "voice",
            Knob::VoiceRate => "voice_speed",
            Knob::Radar => "radar",
            Knob::Compass => "compass",
            Knob::Crosshair => "crosshair",
            Knob::Corner => "fps_clock",
            Knob::HealthBar => "health_bar",
            Knob::RadarRange => "radar_range",
            Knob::Fov => "field_of_view",
            Knob::PlayerSize => "player_size",
            Knob::MaxHealth => "max_health",
            Knob::Jumps => "jumps",
            Knob::FallDamage => "fall_damage",
            Knob::WalkSpeed => "walk_speed",
            Knob::Fly => "fly",
            Knob::FlySpeed => "fly_speed",
            Knob::Ghost => "ghost",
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
            Knob::Wilds => "wild kinds",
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
            Knob::FriendlyFire => "friendly fire",
            Knob::Provoke => "turning neutrals hostile when hit",
            Knob::RivalNeutral => "the share of neutral players",
            Knob::Collapse => "how buildings collapse",
            Knob::Destructible => "destructible buildings",
            Knob::BlastSize => "the size of blasts",
            Knob::BlastDamage => "blast damage",
            Knob::DebrisAmount => "the amount of debris",
            Knob::DebrisLife => "how long debris stays",
            Knob::SelfDamage => "damage from your own blasts",
            Knob::ChainReaction => "chain reactions of cars",
            Knob::SmashSize => "the size from which creatures smash buildings",
            Knob::BulletBlast => "the blast of pistol bullets",
            Knob::ArtifactBlast => "the blast of the artifact gun",
            Knob::Quakes => "random earthquakes",
            Knob::Cars => "the number of cars",
            Knob::CarSpeed => "car speed",
            Knob::CarSize => "car size",
            Knob::Reckless => "reckless driving",
            Knob::Parked => "parked cars",
            Knob::Clouds => "the number of clouds",
            Knob::CloudSize => "cloud size",
            Knob::CloudHeight => "cloud height",
            Knob::Wind => "the wind",
            Knob::Weathers => "changing weather",
            Knob::StrangerSize => "stranger size",
            Knob::StrangerSpeed => "stranger speed",
            Knob::StrangerHealth => "stranger health",
            Knob::RivalSize => "the other players' size",
            Knob::FlashBright => "flashlight brightness",
            Knob::StickBright => "light stick brightness",
            Knob::StickCount => "the number of light sticks that may lie",
            Knob::ArtifactCount => "the artifacts in a pit",
            Knob::Volume => "the volume",
            Knob::Voice => "the watch's voice",
            Knob::VoiceRate => "the voice's speed",
            Knob::Radar => "the radar",
            Knob::Compass => "the compass",
            Knob::Crosshair => "the crosshair",
            Knob::Corner => "the fps and clock corner",
            Knob::HealthBar => "the health bar",
            Knob::RadarRange => "the radar's range",
            Knob::Fov => "the field of view",
            Knob::PlayerSize => "your size",
            Knob::MaxHealth => "your full health",
            Knob::Jumps => "your jumps in a row",
            Knob::FallDamage => "fall damage",
            Knob::WalkSpeed => "your walking speed",
            Knob::Fly => "flying",
            Knob::FlySpeed => "your flying speed",
            Knob::Ghost => "ghost mode",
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
            Knob::Tame => "share of hostile creatures that are neutral instead (1 = all)",
            Knob::Pets => "pet creatures that follow the player and fight hostile ones",
            Knob::Wilds => "made-up kinds at once",
            Knob::Strangers => "how many strangers watch",
            Knob::RunSpeed => "player run speed",
            Knob::Jump => "player jump height",
            Knob::Gravity => "gravity",
            Knob::God => "player takes no damage",
            Knob::Regen => "how fast health regrows",
            Knob::Ammo => "magazine never empties",
            Knob::PistolDamage => "damage factor of every weapon",
            Knob::TimeSpeed => "speed of the day (0 = time stands still)",
            Knob::Fog => "how far the fog starts",
            Knob::Sticks => "how long light sticks glow",
            Knob::Flashlight => "how far the flashlight shines",
            Knob::BuildingHeight => "floors of the buildings and towers (rebuilds)",
            Knob::BuildingDensity => "share of blocks with a building (rebuilds)",
            Knob::Towers => "how often a building is a tower of 10-18 floors (rebuilds)",
            Knob::Pits => "how often a block is a deep pit with artifacts (0 = none; rebuilds)",
            Knob::PitDepth => "how deep the pits go (rebuilds)",
            Knob::Passages => "bridges and corridors between buildings (0 = none; rebuilds)",
            Knob::Wings => {
                "wings that give buildings L, T, U and cross shapes (0 = plain boxes; rebuilds)"
            }
            Knob::Hills => "height of the terraced hills (0 = flat city; rebuilds)",
            Knob::Rivals => "how many other armed players roam (4 as designed; 0 = none)",
            Knob::RivalEnemy => {
                "share of non-neutral other players that are enemies (the rest friends)"
            }
            Knob::RivalTeam => "share of enemy players that team up to surround the player",
            Knob::RivalAim => "how well other players hit",
            Knob::RivalDamage => "damage of other players' shots",
            Knob::RivalHealth => "how many hits other players take",
            Knob::RivalSpeed => "how fast other players run",
            Knob::RivalSmart => "how well other players find paths, cover and react",
            Knob::RivalRopes => "how often other players use ropes (0 = never)",
            Knob::RivalHide => "share of other players that hide in buildings at night",
            Knob::FriendlyFire => "the player's bullets hit friends too",
            Knob::Provoke => "a neutral the player hits turns hostile (off: it flees)",
            Knob::RivalNeutral => "share of other players that are neutral",
            Knob::Collapse => "what falls: 0 nothing, 1 parts cut off, 2 weak overhangs too",
            Knob::Destructible => "blasts cut holes into the city (off: they only hurt and push)",
            Knob::BlastSize => "radius of every blast (capped at 30 m)",
            Knob::BlastDamage => "damage and push of every blast",
            Knob::DebrisAmount => "how many pieces a blast or a collapse throws (0 = none)",
            Knob::DebrisLife => "how long debris lies before it goes (20 s as designed)",
            Knob::SelfDamage => "the player's own blasts hurt the player",
            Knob::ChainReaction => "a car hit hard by a blast explodes itself",
            Knob::SmashSize => {
                "creatures at least this size smash through buildings (5 as designed; 0 = never)"
            }
            Knob::BulletBlast => "blast radius of a pistol bullet in metres (0 = none)",
            Knob::ArtifactBlast => "blast radius of an artifact gun shot in metres",
            Knob::Quakes => "earthquakes come by themselves",
            Knob::Cars => "cars per street chunk (0 = no cars)",
            Knob::CarSpeed => "how fast cars drive",
            Knob::CarSize => "size of the cars (3 = trucks)",
            Knob::Reckless => "cars do not brake for the player and hurt and push on a hit",
            Knob::Parked => "the cars stand still (a parked city)",
            Knob::Clouds => "how many clouds float (45 as designed)",
            Knob::CloudSize => "size of the clouds",
            Knob::CloudHeight => "how high the clouds float",
            Knob::Wind => "how fast the wind drives clouds, rain and snow",
            Knob::Weathers => "weather changes by itself",
            Knob::StrangerSize => "body size of the strangers (model and hit box)",
            Knob::StrangerSpeed => "how fast the strangers creep and run",
            Knob::StrangerHealth => "how many hits a stranger takes",
            Knob::RivalSize => "body size of the other players (model, hit box, eye height)",
            Knob::FlashBright => "how bright the flashlight is",
            Knob::StickBright => "how bright light sticks glow",
            Knob::StickCount => "how many light sticks may lie at once (the oldest goes)",
            Knob::ArtifactCount => "artifacts in each new pit (0 = none)",
            Knob::Volume => "volume of the game's sounds (0 = mute)",
            Knob::Voice => "the watch reads its messages aloud (off: text only)",
            Knob::VoiceRate => "speed of the watch's voice",
            Knob::Radar => "the radar is shown",
            Knob::Compass => "the compass strip is shown",
            Knob::Crosshair => "the crosshair is shown",
            Knob::Corner => "the fps, clock and artifact count are shown",
            Knob::HealthBar => "the health bar is shown",
            Knob::RadarRange => "how far the radar reaches in metres",
            Knob::Fov => "the field of view in degrees",
            Knob::PlayerSize => "the player's body: eye height, width, step and jump",
            Knob::MaxHealth => "the player's full health (100 as designed)",
            Knob::Jumps => "jumps in a row: 1 only from the ground, 2 a double jump in the air",
            Knob::FallDamage => "a hard landing hurts the player",
            Knob::WalkSpeed => "player walk speed (Shift)",
            Knob::Fly => "no gravity: WASD along the view, Space up, Ctrl down",
            Knob::FlySpeed => "how fast the player flies, times the run speed",
            Knob::Ghost => "the player flies through walls (creatures still see and hurt)",
        }
    }

    pub(crate) fn unit(self) -> Unit {
        match self {
            Knob::God
            | Knob::Ammo
            | Knob::FriendlyFire
            | Knob::Provoke
            | Knob::Destructible
            | Knob::SelfDamage
            | Knob::ChainReaction
            | Knob::Reckless
            | Knob::Parked
            | Knob::Voice
            | Knob::Radar
            | Knob::Compass
            | Knob::Crosshair
            | Knob::Corner
            | Knob::HealthBar
            | Knob::FallDamage
            | Knob::Fly
            | Knob::Weathers
            | Knob::Quakes
            | Knob::Ghost => Unit::Switch,
            Knob::SmashSize
            | Knob::BulletBlast
            | Knob::ArtifactBlast
            | Knob::RadarRange
            | Knob::Fov => Unit::Number,
            Knob::Tame
            | Knob::RivalEnemy
            | Knob::RivalTeam
            | Knob::RivalHide
            | Knob::RivalNeutral => Unit::Share,
            Knob::Pets
            | Knob::Wilds
            | Knob::Collapse
            | Knob::Clouds
            | Knob::StickCount
            | Knob::VoiceRate
            | Knob::Jumps => Unit::Count,
            _ => Unit::Factor,
        }
    }

    /// A setting of the destructible world (the agent's prompt carries it only for a wish about destruction).
    pub(crate) fn destruction(self) -> bool {
        matches!(
            self,
            Knob::Collapse
                | Knob::Destructible
                | Knob::BlastSize
                | Knob::BlastDamage
                | Knob::DebrisAmount
                | Knob::DebrisLife
                | Knob::SelfDamage
                | Knob::ChainReaction
                | Knob::SmashSize
                | Knob::BulletBlast
                | Knob::ArtifactBlast
                | Knob::Quakes
        )
    }

    /// A setting of the rest of the world (cars, clouds, strangers' and players' bodies, lights, sound, the
    /// screen): the agent's prompt carries it only for a wish about those things (`about_world`).
    pub(crate) fn world(self) -> bool {
        (Knob::Cars as usize..=Knob::Fov as usize).contains(&(self as usize))
    }

    /// A setting of the player's body and moves (size, health, jumps, flying): the agent's prompt carries it
    /// only for a wish about them (`about_player`).
    pub(crate) fn player(self) -> bool {
        (self as usize) > Knob::Fov as usize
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
            Knob::Provoke
            | Knob::Collapse
            | Knob::Destructible
            | Knob::SelfDamage
            | Knob::ChainReaction
            | Knob::Voice
            | Knob::Radar
            | Knob::Compass
            | Knob::Crosshair
            | Knob::Corner
            | Knob::HealthBar
            | Knob::VoiceRate
            | Knob::Jumps
            | Knob::Weathers
            | Knob::Quakes
            | Knob::FallDamage => return 1.0,
            Knob::SmashSize => return 5.0,
            Knob::Wilds => return 2.0,
            Knob::Clouds => return 45.0,
            Knob::StickCount => return 10.0,
            Knob::RadarRange => return 60.0,
            Knob::Fov => return 75.0,
            Knob::BulletBlast => return 0.0,
            Knob::ArtifactBlast => return 2.5,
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
            Knob::Wilds => (0.0, 6.0),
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
            Knob::God
            | Knob::Ammo
            | Knob::FriendlyFire
            | Knob::Provoke
            | Knob::Destructible
            | Knob::SelfDamage
            | Knob::ChainReaction => (0.0, 1.0),
            Knob::Rivals => (0.0, 3.0),
            Knob::RivalEnemy | Knob::RivalTeam | Knob::RivalHide | Knob::RivalNeutral => (0.0, 1.0),
            Knob::RivalAim | Knob::RivalSmart | Knob::RivalRopes => (0.0, 3.0),
            Knob::RivalDamage => (0.0, 5.0),
            Knob::RivalHealth => (0.1, 10.0),
            Knob::RivalSpeed => (0.3, 3.0),
            Knob::Collapse => (0.0, 2.0),
            Knob::BlastSize => (0.2, 5.0),
            Knob::BlastDamage => (0.0, 5.0),
            Knob::DebrisAmount => (0.0, 3.0),
            Knob::DebrisLife => (0.1, 5.0),
            Knob::SmashSize => (0.0, 40.0),
            Knob::BulletBlast => (0.0, 3.0),
            Knob::ArtifactBlast => (0.5, 10.0),
            Knob::Cars => (0.0, 5.0),
            Knob::CarSpeed => (0.2, 3.0),
            Knob::CarSize | Knob::StrangerSize | Knob::RivalSize => (0.5, 3.0),
            Knob::Reckless
            | Knob::Parked
            | Knob::Voice
            | Knob::Radar
            | Knob::Compass
            | Knob::Crosshair
            | Knob::Corner
            | Knob::HealthBar => (0.0, 1.0),
            Knob::Clouds => (0.0, 200.0),
            Knob::CloudSize => (0.3, 4.0),
            Knob::CloudHeight => (0.3, 3.0),
            Knob::Wind => (0.0, 5.0),
            Knob::Weathers | Knob::Quakes => (0.0, 1.0),
            Knob::StrangerSpeed => (0.3, 3.0),
            Knob::StrangerHealth => (0.1, 10.0),
            Knob::FlashBright | Knob::StickBright => (0.1, 5.0),
            Knob::StickCount => (1.0, 40.0),
            Knob::ArtifactCount => (0.0, 4.0),
            Knob::Volume => (0.0, 2.0),
            Knob::VoiceRate => (-5.0, 5.0),
            Knob::RadarRange => (20.0, 200.0),
            Knob::Fov => (50.0, 120.0),
            Knob::PlayerSize => (0.3, 4.0),
            Knob::MaxHealth => (0.1, 10.0),
            Knob::Jumps => (1.0, 5.0),
            Knob::FallDamage | Knob::Fly | Knob::Ghost => (0.0, 1.0),
            Knob::WalkSpeed => (0.3, 3.0),
            Knob::FlySpeed => (0.5, 10.0),
        }
    }
}

/// Words of a wish about the destructible world: its settings go into the agent's prompt then.
const DESTRUCTION_WORDS: [&str; 32] = [
    "collaps",
    "destr",
    "fall",
    "gravit",
    "rubble",
    "debris",
    "blast",
    "blow",
    "explo",
    "crumbl",
    "ruin",
    "hole",
    "break",
    "support",
    "bomb",
    "boom",
    "nuke",
    "quake",
    "meteor",
    "level",
    "flatten",
    "demolish",
    "rebuild",
    "repair",
    "smash",
    "air strike",
    "tear",
    "wreck",
    "rain fire",
    "fire rain",
    "from the sky",
    "shatter",
];

/// Whether a line is about the destructible world (collapse, blasts, rubble ...).
pub(crate) fn about_destruction(line: &str) -> bool {
    let line = line.to_lowercase();
    DESTRUCTION_WORDS.iter().any(|w| line.contains(w))
}

/// Words of a wish about the rest of the world (cars, clouds and weather, strangers, other players, lights,
/// artifacts, sound, the screen, the dogs' director): a word of the line that starts with one of these.
const WORLD_WORDS: [&str; 51] = [
    "car",
    "traffic",
    "truck",
    "vehicle",
    "driv",
    "park",
    "reckless",
    "cloud",
    "weather",
    "rain",
    "snow",
    "storm",
    "thunder",
    "lightning",
    "wind",
    "sunny",
    "stranger",
    "watcher",
    "rival",
    "soldier",
    "player",
    "people",
    "flashlight",
    "torch",
    "lamp",
    "stick",
    "artifact",
    "sound",
    "volume",
    "loud",
    "quiet",
    "mute",
    "silen",
    "voice",
    "talk",
    "speak",
    "radar",
    "compass",
    "crosshair",
    "hud",
    "screen",
    "fps",
    "clock",
    "fov",
    "view",
    "zoom",
    "director",
    "hunter",
    "stalker",
    "lull",
    "bar",
];

/// Whether a line is about the rest of the world (`WORLD_WORDS`); "car" only as a word of its own (not
/// "carry" or "scary"), "wind" not in "windows", "bar" (the health bar) alone.
pub(crate) fn about_world(line: &str) -> bool {
    let line = line.to_lowercase();
    line.split(|c: char| !c.is_alphanumeric()).any(|w| {
        WORLD_WORDS.iter().any(|s| match *s {
            "car" => w == "car" || w == "cars",
            "bar" => w == "bar",
            "wind" => w.starts_with("wind") && !w.starts_with("window"),
            "park" => w == "parked" || w == "park" && line.contains("park the"),
            "view" => w == "view",
            s => w.starts_with(s),
        })
    })
}

/// Whether a line is about the creature kinds nobody designed (`wilds`): the agent's prompt carries
/// `Knob::Wilds` only then.
pub(crate) fn about_wilds(line: &str) -> bool {
    let line = line.to_lowercase();
    line.split(|c: char| !c.is_alphanumeric())
        .any(|w| ["wild", "random", "made", "invented", "surprise", "unknown"].contains(&w))
}

/// Words of a wish about the player's body and moves: a word of the line that is one of these.
const PLAYER_WORDS: [&str; 9] = [
    "fly", "flight", "ghost", "noclip", "jump", "jumps", "myself", "teleport", "walking",
];

/// Whether a line is about the player's body and moves (`PLAYER_WORDS`; "flying" said of the player; health,
/// size or speed said as "my", "max" or "full"; fall damage; "make me", "I want to be", "walk through").
pub(crate) fn about_player(line: &str) -> bool {
    let line = line.to_lowercase();
    let w: Vec<&str> = line
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |x: &str| w.contains(&x);
    PLAYER_WORDS.iter().any(|x| has(x))
        || (has("flying") && (has("me") || has("i")))
        || ((has("health") || has("size") || has("speed"))
            && (has("my") || has("max") || has("full")))
        || (has("fall") && has("damage"))
        || ["make me", "i want to be", "walk through"]
            .iter()
            .any(|p| line.contains(p))
}

/// The settings: one value per knob, the kinds of creatures that live in the world (never none; as designed
/// one kind, the dog), the kind the pets are (None: the first kind) and the sides of the strangers (each kind
/// has its own; the other players' are two knobs).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Tuning {
    values: [f32; Knob::COUNT],
    kinds: Vec<Kind>,
    pet_kind: Option<String>,
    strangers: Sides,
    /// The look of the city (`look`): colours, textures, glow, shine of the materials, the sky and its light.
    pub(crate) city: CityLook,
    /// The form of the city (`form`): building styles, roofs, windows, doors, sizes, trees, parks and plazas
    /// (a change rebuilds the loaded world).
    pub(crate) form: CityForm,
    /// The weapons the player carries, the one in hand and the other players' weapon (`arsenal`).
    pub(crate) arsenal: crate::arsenal::Arsenal,
    /// The colours and words of the rest of the world (`world`): cars, strangers, lights, the director.
    pub(crate) world: crate::world::WorldLook,
    /// The weather (`weather`): clear, rain, snow or a storm, and how strong.
    pub(crate) weather: crate::weather::Weather,
    /// The rules of a game (`rules`): the goal, the time limit, the lives, the start.
    pub(crate) rules: crate::rules::GameRules,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            values: Knob::ALL.map(Knob::default_value),
            kinds: vec![Kind::preset(Species::Dog)],
            pet_kind: None,
            strangers: Sides::ENEMY,
            city: CityLook::default(),
            form: CityForm::default(),
            arsenal: crate::arsenal::Arsenal::default(),
            world: crate::world::WorldLook::default(),
            weather: crate::weather::Weather::default(),
            rules: crate::rules::GameRules::default(),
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

    /// Every kind of creature on these sides.
    pub(crate) fn set_creature_sides(&mut self, sides: Sides) {
        for kind in &mut self.kinds {
            kind.sides = sides;
        }
    }

    /// The sides of the strangers (each rolls its own when it appears).
    pub(crate) fn strangers(&self) -> Sides {
        self.strangers
    }

    pub(crate) fn set_strangers(&mut self, sides: Sides) {
        self.strangers = sides;
    }

    /// The sides of the other players, from the neutral share and the enemy share of the rest.
    pub(crate) fn players(&self) -> Sides {
        let neutral = self.get(Knob::RivalNeutral);
        let enemy = self.get(Knob::RivalEnemy);
        Sides::new(
            (1.0 - neutral) * enemy,
            neutral,
            (1.0 - neutral) * (1.0 - enemy),
        )
        .unwrap_or(Sides::ENEMY)
    }

    /// The other players on these sides: the neutral share, and the enemy share of the rest (kept when there
    /// is no rest).
    pub(crate) fn set_players(&mut self, sides: Sides) {
        self.set(Knob::RivalNeutral, sides.neutral);
        let rest = sides.enemy + sides.friend;
        if rest > 0.0 {
            self.set(Knob::RivalEnemy, sides.enemy / rest);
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
        if self.strangers != Sides::ENEMY {
            list.push(format!("strangers {}", self.strangers.words()));
        }
        if !self.city.designed() {
            list.push(format!("city look {}", self.city.changes()));
        }
        if !self.form.designed() {
            list.push(format!("city form {}", self.form.json(false)));
        }
        if !self.arsenal.designed_weapons_carried() {
            list.push(format!("weapons {}", self.arsenal.text()));
        }
        if let Some(name) = self.arsenal.rival_name() {
            list.push(format!("rival_weapon {name}"));
        }
        if self.world != crate::world::WorldLook::default() {
            list.push(format!("world {}", crate::world::json(&self.world, false)));
        }
        if self.weather != crate::weather::Weather::default() {
            list.push(format!("weather {}", self.weather.words()));
        }
        if self.rules != crate::rules::GameRules::default() {
            list.push(format!("rules: {}", self.rules.words()));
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

/// The flashlight range (`flashlight::BEAM`, 45 m) follows its factor (the fog distance: `weather::fog`).
fn apply(tuning: Res<Tuning>, mut lamps: Query<&mut SpotLight>) {
    if !tuning.is_changed() {
        return;
    }
    let l = tuning.get(Knob::Flashlight);
    for mut lamp in &mut lamps {
        lamp.range = crate::flashlight::BEAM * l;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The collapse setting is a whole number 0-2, 1 as designed; the destruction settings go into the
    /// agent's prompt only for a wish about destruction.
    #[test]
    fn collapse_setting() {
        let mut t = Tuning::default();
        assert_eq!(t.get(Knob::Collapse), 1.0);
        t.set(Knob::Collapse, 1.7);
        assert_eq!(t.get(Knob::Collapse), 2.0);
        t.set(Knob::Collapse, 9.0);
        assert_eq!(t.get(Knob::Collapse), 2.0);
        assert!(Knob::Collapse.destruction() && !Knob::Gravity.destruction());
        assert!(about_destruction("make the buildings collapse more easily"));
        assert!(about_destruction("more debris"));
        assert!(!about_destruction("giant purple spiders"));
    }

    /// The blast settings as designed: destructible, chain reactions and self damage on, creatures from
    /// size 5 smash, bullets do not blast, the artifact gun's blast 2.5 m; numbers keep fractions and ranges.
    #[test]
    fn blast_settings() {
        let mut t = Tuning::default();
        assert!(t.on(Knob::Destructible) && t.on(Knob::ChainReaction) && t.on(Knob::SelfDamage));
        assert_eq!(t.get(Knob::SmashSize), 5.0);
        assert_eq!(t.get(Knob::BulletBlast), 0.0);
        assert_eq!(t.get(Knob::ArtifactBlast), 2.5);
        for k in [
            Knob::BlastSize,
            Knob::BlastDamage,
            Knob::DebrisAmount,
            Knob::DebrisLife,
        ] {
            assert_eq!(t.get(k), 1.0, "{}", k.id());
            assert_eq!(k.unit(), Unit::Factor, "{}", k.id());
        }
        t.set(Knob::BulletBlast, 1.25);
        assert_eq!(t.get(Knob::BulletBlast), 1.25);
        t.set(Knob::BulletBlast, 9.0);
        assert_eq!(t.get(Knob::BulletBlast), 3.0);
        t.set(Knob::SmashSize, 0.0);
        assert_eq!(t.get(Knob::SmashSize), 0.0);
        assert!(Knob::ALL.iter().filter(|k| k.destruction()).count() == 12);
    }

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

    /// The settings of the rest of the world: as designed the screen parts and the voice on, 45 clouds, 10
    /// light sticks, a 60 m radar and a 75 degree view; ranges clamp, counts are whole; they are the world's
    /// group (the agent's prompt carries them only for a wish about the world) and the designed game shows no
    /// change; the wishes about the world are told by their words.
    #[test]
    fn world_settings() {
        let mut t = Tuning::default();
        for k in [
            Knob::Voice,
            Knob::Radar,
            Knob::Compass,
            Knob::Crosshair,
            Knob::Corner,
            Knob::HealthBar,
        ] {
            assert!(t.on(k), "{}", k.id());
        }
        assert!(!t.on(Knob::Reckless) && !t.on(Knob::Parked));
        let designed = [
            (Knob::Clouds, 45.0),
            (Knob::StickCount, 10.0),
            (Knob::RadarRange, 60.0),
            (Knob::Fov, 75.0),
            (Knob::VoiceRate, 1.0),
            (Knob::Cars, 1.0),
            (Knob::CarSize, 1.0),
            (Knob::Volume, 1.0),
        ];
        for (k, v) in designed {
            assert_eq!(t.get(k), v, "{}", k.id());
        }
        assert_eq!(t.changes(), "");
        t.set(Knob::CarSize, 9.0);
        t.set(Knob::Clouds, 250.4);
        t.set(Knob::VoiceRate, -7.0);
        t.set(Knob::Fov, 100.0);
        t.set(Knob::StickCount, 0.0);
        assert_eq!(
            (
                t.get(Knob::CarSize),
                t.get(Knob::Clouds),
                t.get(Knob::VoiceRate),
                t.get(Knob::Fov),
                t.get(Knob::StickCount)
            ),
            (3.0, 200.0, -5.0, 100.0, 1.0)
        );
        t.set(Knob::Clouds, 12.6);
        assert_eq!(t.get(Knob::Clouds), 13.0);
        assert_eq!(
            Knob::ALL.iter().filter(|k| k.world()).count(),
            Knob::Fov as usize + 1 - Knob::Cars as usize
        );
        assert!(!Knob::ArtifactBlast.world() && Knob::Fov.world() && !Knob::Fly.world());
        for line in [
            "make the cars red",
            "let it rain",
            "giant strangers",
            "a red flashlight",
            "hide the radar",
            "mute the game",
            "wider view",
            "bigger soldiers",
            "blue light sticks",
        ] {
            assert!(about_world(line), "{line}");
        }
        for line in [
            "giant purple spiders",
            "carry five rats",
            "make the city like tokyo at night",
            "red buildings",
            "turn the buildings into pyramids with spires and no windows",
            "set the health of the spiders to 2",
        ] {
            assert!(!about_world(line), "{line}");
        }
    }

    /// The player's knobs keep their ranges and designed values; a line about the player's body or moves
    /// says so, a creature wish does not.
    #[test]
    fn player_settings() {
        let mut t = Tuning::default();
        assert_eq!(
            Knob::ALL.iter().filter(|k| k.player()).count(),
            Knob::COUNT - 1 - Knob::Fov as usize
        );
        assert!(Knob::Ghost.player() && !Knob::Fov.player() && !Knob::RunSpeed.player());
        assert_eq!(
            (t.get(Knob::Jumps), t.on(Knob::FallDamage), t.on(Knob::Fly)),
            (1.0, true, false)
        );
        t.set(Knob::PlayerSize, 9.0);
        t.set(Knob::Jumps, 0.0);
        t.set(Knob::FlySpeed, 2.4);
        assert_eq!(
            (
                t.get(Knob::PlayerSize),
                t.get(Knob::Jumps),
                t.get(Knob::FlySpeed)
            ),
            (4.0, 1.0, 2.4)
        );
        for line in [
            "let me fly",
            "ghost mode",
            "triple jump",
            "no fall damage",
            "double my health",
            "make me tiny",
            "I want to be a giant",
            "let me walk through walls",
        ] {
            assert!(about_player(line), "{line}");
        }
        for line in [
            "flying spiders",
            "set the health of the spiders to 2",
            "give me five spiders",
            "make the buildings taller",
        ] {
            assert!(!about_player(line), "{line}");
        }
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
