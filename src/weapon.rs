//! The weapon in hand, driven by its definition (`arsenal::WeaponDef`, the one `Tuning::arsenal` holds as
//! equipped). The hand holds a weapon, the bombs or the light sticks (`Gun::hand`): keys 1-9 and 0 (slot 10)
//! take what is on that key (two on one key cycle; on 3 the bombs and on 4 the light sticks come first), Q the
//! next in key order (`next_holding`); not during a reload. As designed 1 is the pistol, 2 the artifact gun (its
//! detailed model `ARTIFACT_GUN_SIZE` times the pistol's), 5-0 the other presets. With the bombs or the light
//! sticks in hand a left click throws one (`Throw`: `destruction` throws the bomb, `lightsticks` the stick) and
//! the hand swings; the model is a bomb or a glowing stick in the sticks' colour.
//! Firing (`fire`): a pull of the left mouse button (with the mouse grabbed; in a scripted run any click) fires
//! a burst of the weapon's `burst` shots one gap (1 / rate) apart, an automatic weapon fires while held
//! (`arsenal::Trigger`). Each carried weapon keeps its own rounds while the game runs (`arsenal::Rounds`:
//! magazine and reserve, a loaded or new game starts full); R reloads over its reload time; empty, a pull only
//! clicks (dry fire). Ammo by kind: its own rounds (infinite ammo keeps them), or the carried artifacts
//! (`artifacts::Found`). Every hit's damage is times the `pistol_damage` setting.
//! Kinds: bullet and pellets are hitscan rays (`pellets` of them), each inside a random cone around the view:
//! its radius grows with movement (still, walk, run, in the air) and with each quick follow-up shot (the
//! streak cools down between shots), times the weapon's spread; a ray passes `pierce` bodies. Rockets and
//! grenades are projectiles (`Projectile`, at most `MOST_PROJECTILES`): flight by `arsenal::fly` with
//! `Level::raycast` between frames (nothing tunnels), gravity times the gravity setting, homing toward the
//! creature nearest its line (`arsenal::steer`), a glowing box with a short trail; a rocket blasts on contact,
//! a grenade bounces and blasts on its fuse, on a body, or at rest without a fuse. A beam is one ray every
//! frame while held (damage per second; effects, ammo and blasts once per pulse), drawn as a thin unlit
//! glowing box from the muzzle to its end. Melee strikes the nearest body within its range in front.
//! Hits: creatures and other players (`Shootable`) lose hit points, `Killed` at 0 (the hit one knows
//! the player hit it: a neutral pack is provoked); dark red bits spray; shots pass pets and friends unless
//! friendly fire is on (a healing weapon hits only friends and pets). A weapon's effect (`arsenal::Effect`)
//! goes to the owning module as `targets::Struck` (befriend, enrage, resize, heal); push and knockback throw
//! what is hit (`destruction::Thrown`). Level boxes get a bullet mark (a thin dark square, `MARK_LIFE` s, at
//! most `MAX_MARKS`) and sparks (fewer per pellet, at most `SPARK_CAP` alive); props only spark.
//! Blasts (`destruction::Blasts`) where a shot ends: the weapon's own, or for bullets the bullet blast setting
//! and for artifacts the artifact blast setting (the larger counts; `arsenal::blast_of`), times the blast
//! size. A tracer (a weapon's switch) shows each bullet; the shot is the synthesized one, pitched and as
//! loud as the weapon says, and heard that far (`Noises`).
//! The first-person model (a child of the camera) is built from the definition out of boxes (`build_model`):
//! the designed pistol and artifact gun keep their detailed model (slide, magazine, sights; the artifact gun's
//! steel glows violet); any other weapon has a body, grip, barrels by count (side by side or a ring), length
//! and thickness, a glow strip, a scope and a magazine; melee weapons a blade or a club. It is rebuilt only
//! when the look of the equipped weapon changes. Recoil (and a view kick above a pistol's), the reload (cant,
//! magazine out and in; the pistol's slide racks) and a melee swing animate it; it is hidden behind the
//! optic, which opens at the weapon's scope zoom. A crosshair in the middle (its gap is the next shot's spread
//! cone) and the weapon's slot, name and rounds at the bottom right ("endless" for an endless reserve).

use std::collections::HashMap;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::arsenal::{
    ARTIFACT_GUN, Ammo, Arsenal, Effect, Flight, PISTOL, Rounds, Shot, Trigger, WField, WeaponDef,
    blast_of, fly, hit_damage, key_of, steer, struck as struck_bodies,
};
use crate::artifacts::Found;
use crate::destruction::{Blast, Blasts, Thrown};
use crate::director::Profile;
use crate::game::Games;
use crate::level::{Level, PropBoxes, Rng, WorldCut, ray_box};
use crate::optic::Optic;
use crate::player::{Motion, Player};
use crate::sound::{HEAR_SHOT, Noises, Sfx, SoundQueue};
use crate::targets::{Attacker, Killed, Kind, Shootable, Side, Sided, Strike, Struck, player_hits};
use crate::tuning::{Knob, Tuning};

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Gun {
            trigger: Trigger::default(),
            rounds: HashMap::new(),
            seen: Vec::new(),
            fresh: u32::MAX,
            recoil: 0.0,
            reload: None,
            flash: 0.0,
            streak: 0.0,
            started_empty: false,
            held: String::new(),
            model: None,
            muzzle: Vec3::ZERO,
            fx: Handle::default(),
            shots: 0,
            sparks: 0,
            projectiles: 0,
            rng: Rng(0x5EED_F1E1),
            hand: Hand::Weapon,
        })
        .add_message::<Throw>()
        .add_systems(PostStartup, setup_weapon)
        .add_systems(
            Update,
            (draw, fire, projectiles, animate, sparks, marks, ui)
                .chain()
                .after(crate::player::PlayerSet),
        );
    }
}

/// Hit points a pistol bullet takes (a dog has about 20-175).
#[allow(non_snake_case)]
#[inline]
pub(crate) fn PISTOL_DAMAGE() -> f32 {
    crate::params::get(crate::params::WEAPON_PISTOL_DAMAGE)
}
/// Shortest time between two pistol shots, and the time its reload takes.
#[allow(non_snake_case)]
#[inline]
pub(crate) fn FIRE_GAP() -> f32 {
    crate::params::get(crate::params::WEAPON_FIRE_GAP)
}
#[allow(non_snake_case)]
#[inline]
pub(crate) fn RELOAD_TIME() -> f32 {
    crate::params::get(crate::params::WEAPON_RELOAD_TIME)
}
/// Spread: cone radius in degrees by movement, times a factor for the shot's place in a quick series
/// (1st, 2nd, 3rd, later). The series count drops by one every `STREAK_COOL` seconds without a shot.
#[allow(non_snake_case)]
#[inline]
fn SPREAD_STILL() -> f32 {
    crate::params::get(crate::params::WEAPON_SPREAD_STILL)
}
#[allow(non_snake_case)]
#[inline]
fn SPREAD_WALK() -> f32 {
    crate::params::get(crate::params::WEAPON_SPREAD_WALK)
}
#[allow(non_snake_case)]
#[inline]
fn SPREAD_RUN() -> f32 {
    crate::params::get(crate::params::WEAPON_SPREAD_RUN)
}
#[allow(non_snake_case)]
#[inline]
fn SPREAD_AIR() -> f32 {
    crate::params::get(crate::params::WEAPON_SPREAD_AIR)
}
const STREAK_FACTOR: [f32; 4] = [1.0, 1.6, 2.3, 3.0];
#[allow(non_snake_case)]
#[inline]
fn STREAK_COOL() -> f32 {
    crate::params::get(crate::params::WEAPON_STREAK_COOL)
}
/// The pistol's longest shot.
#[allow(non_snake_case)]
#[inline]
pub(crate) fn RANGE() -> f32 {
    crate::params::get(crate::params::WEAPON_RANGE)
}
/// Bullet marks last this long (the last `MARK_FADE` seconds they shrink away); at most `MAX_MARKS` exist.
#[allow(non_snake_case)]
#[inline]
fn MARK_LIFE() -> f32 {
    crate::params::get(crate::params::WEAPON_MARK_LIFE)
}
#[allow(non_snake_case)]
#[inline]
fn MARK_FADE() -> f32 {
    crate::params::get(crate::params::WEAPON_MARK_FADE)
}
#[allow(non_snake_case)]
#[inline]
fn MAX_MARKS() -> usize {
    crate::params::get(crate::params::WEAPON_MAX_MARKS)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn MARK_SIZE() -> f32 {
    crate::params::get(crate::params::WEAPON_MARK_SIZE)
}
/// Sparks per hit and their life.
#[allow(non_snake_case)]
#[inline]
fn SPARKS() -> usize {
    crate::params::get(crate::params::WEAPON_SPARKS)
        .round()
        .max(0.0) as usize
}
#[allow(non_snake_case)]
#[inline]
fn SPARK_LIFE() -> f32 {
    crate::params::get(crate::params::WEAPON_SPARK_LIFE)
}
/// Muzzle flash time.
#[allow(non_snake_case)]
#[inline]
fn FLASH() -> f32 {
    crate::params::get(crate::params::WEAPON_FLASH)
}
/// At most this many sparks, blood bits and trail embers live; past it a hit makes none.
const SPARK_CAP: usize = 400;
/// At most this many projectiles fly; a shot past it is fired but makes none.
pub(crate) const MOST_PROJECTILES: usize = 60;
/// A projectile without a fuse goes after this many seconds.
const PROJECTILE_LIFE: f32 = 20.0;
/// Seconds between a projectile's trail embers, and their life.
const TRAIL_EVERY: f32 = 0.04;
const TRAIL_LIFE: f32 = 0.25;
/// A tracer's life.
const TRACER_LIFE: f32 = 0.07;
/// A homing projectile looks for bodies within this angle of its flight and this far.
const HOMING_CONE: f32 = 0.6;
const HOMING_RANGE: f32 = 150.0;
/// A melee strike reaches bodies within this cosine of the view.
const MELEE_CONE: f32 = 0.6;
/// The least knockback of a push effect, m/s.
const PUSH: f32 = 25.0;
/// The view kick per unit of recoil above a pistol's, radians.
const VIEW_KICK: f32 = 0.012;
/// Pistol rest position in camera space (x right, y up, -z forward) and its muzzle, local to the pistol.
const REST: Vec3 = Vec3::new(0.17, -0.16, -0.33);
const MUZZLE: Vec3 = Vec3::new(0.0, 0.03, -0.11);
/// The artifact gun's detailed model, times the pistol's.
const ARTIFACT_GUN_SIZE: f32 = 1.6;
/// The keys of the bombs and the light sticks.
const BOMB_KEY: u32 = 3;
const STICK_KEY: u32 = 4;
/// The number keys and their slots (0 is slot 10).
const SLOT_KEYS: [KeyCode; 10] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
];

/// What the hand holds: the weapon in hand (`Arsenal::equipped`), the bombs (key 3) or the light sticks
/// (key 4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hand {
    #[default]
    Weapon,
    Bombs,
    Sticks,
}

/// A throw of what the hand holds (the bombs or the light sticks), by a left click.
#[derive(Message, Clone, Copy)]
pub(crate) struct Throw(pub(crate) Hand);

/// One thing the hand can hold.
#[derive(Clone, Debug, PartialEq)]
enum Holding {
    Weapon(String),
    Bombs,
    Sticks,
}

/// Everything the hand can hold, in key order (1-9, then 0 as slot 10) with its slot: the bombs first on key
/// 3, the light sticks first on key 4, each carried weapon on its slot (in the arsenal's order on one key).
fn holdings(a: &Arsenal) -> Vec<(u32, Holding)> {
    let mut all: Vec<(u32, Holding)> = a
        .weapons()
        .iter()
        .map(|w| (w.count(WField::Slot), Holding::Weapon(w.name.clone())))
        .collect();
    all.push((BOMB_KEY, Holding::Bombs));
    all.push((STICK_KEY, Holding::Sticks));
    all.sort_by_key(|(slot, h)| (*slot, matches!(h, Holding::Weapon(_))));
    all
}

/// The next thing to hold: on a key, the first thing on it, or the one after the held one when that is on
/// the key already (two on one key cycle); on Q (no key), the one after the held one in key order, from the
/// last back to the first. None: nothing on that key.
fn next_holding(all: &[(u32, Holding)], now: &Holding, key: Option<u32>) -> Option<Holding> {
    let on: Vec<&Holding> = all
        .iter()
        .filter(|(slot, _)| key.is_none_or(|k| *slot == k))
        .map(|(_, h)| h)
        .collect();
    let next = match on.iter().position(|h| *h == now) {
        Some(i) => on.get((i + 1) % on.len()),
        None => on.first(),
    };
    next.map(|h| (*h).clone())
}

/// What the hand holds now.
fn holding(hand: Hand, a: &Arsenal) -> Holding {
    match hand {
        Hand::Weapon => Holding::Weapon(a.equipped_name().to_string()),
        Hand::Bombs => Holding::Bombs,
        Hand::Sticks => Holding::Sticks,
    }
}

/// The name of what the hand holds: the weapon's, "bombs" or "light sticks" (the script's counters).
pub(crate) fn in_hand(gun: &Gun, a: &Arsenal) -> String {
    match holding(gun.hand, a) {
        Holding::Weapon(name) => name,
        Holding::Bombs => "bombs".into(),
        Holding::Sticks => "light sticks".into(),
    }
}

/// The weapon state while the game runs: the trigger, each carried weapon's rounds, the arsenal last seen
/// (to keep the rounds when a weapon changes), recoil, the reload, the flash, the shot series, the model in
/// hand, the shots fired, and the counts of sparks and projectiles alive.
#[derive(Resource)]
pub(crate) struct Gun {
    trigger: Trigger,
    rounds: HashMap<String, Rounds>,
    seen: Vec<WeaponDef>,
    /// `Games::fresh` when the rounds were last filled.
    fresh: u32,
    /// Recoil kick, 1 right after a shot, decaying to 0.
    recoil: f32,
    /// Seconds into a reload, while one runs.
    reload: Option<f32>,
    /// Seconds of muzzle flash left.
    flash: f32,
    /// Shots in the current quick series (0 = the next one is a first shot), cooling down over time.
    streak: f32,
    /// The running reload began with an empty magazine (slide locked back until the release).
    started_empty: bool,
    /// The weapon in hand last frame.
    held: String,
    /// What the model in hand was built from, and its muzzle in the model's space.
    model: Option<ModelKey>,
    muzzle: Vec3,
    /// The glowing material of the weapon in hand: tracers, the beam, projectiles.
    fx: Handle<StandardMaterial>,
    /// Shots fired since the start.
    pub(crate) shots: usize,
    sparks: usize,
    projectiles: usize,
    rng: Rng,
    /// What the hand holds: the weapon, the bombs or the light sticks.
    pub(crate) hand: Hand,
}

impl Gun {
    /// An ammo box (`supplies`): every carried weapon full again, magazine and reserve.
    pub(crate) fn resupply(&mut self, weapons: &[WeaponDef]) {
        for w in weapons {
            self.rounds.insert(w.name.clone(), Rounds::full(w));
        }
    }

    /// Rounds in the magazine of a weapon (a full one when it never fired).
    pub(crate) fn rounds_of(&self, w: &WeaponDef) -> u32 {
        self.rounds
            .get(&w.name)
            .map_or(Rounds::full(w).mag, |r| r.mag)
    }
}

#[derive(Resource)]
struct WeaponAssets {
    cube: Handle<Mesh>,
    mark: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    blood: Handle<StandardMaterial>,
    grip: Handle<StandardMaterial>,
    mag_steel: Handle<StandardMaterial>,
}

/// The model in hand (a child of the camera).
#[derive(Component)]
struct Held;

#[derive(Component)]
struct MuzzleFlash;

/// A part of the pistol's slide (it racks back during a reload), with its rest position.
#[derive(Component)]
struct Slide(Vec3);

/// The magazine, with its rest transform.
#[derive(Component)]
struct Magazine(Transform);

#[derive(Component)]
struct FlashLight;

/// The beam of a beam weapon (one, shown while it fires).
#[derive(Component)]
struct BeamRay;

/// A bullet mark on a level box: its age and full size.
#[derive(Component)]
pub(crate) struct Mark {
    age: f32,
    size: Vec3,
}

/// A spark, blood bit or trail ember: speed (falls unless `still`), age, size, life.
#[derive(Component)]
struct Spark {
    vel: Vec3,
    age: f32,
    size: f32,
    life: f32,
    still: bool,
}

/// A tracer line: age, full size.
#[derive(Component)]
struct Tracer(f32, Vec3);

/// A rocket or grenade in flight: its weapon and glowing material, flight, fuse left, age, time to the next
/// trail ember, metres flown.
#[derive(Component)]
pub(crate) struct Projectile {
    def: WeaponDef,
    fx: Handle<StandardMaterial>,
    flight: Flight,
    fuse: f32,
    age: f32,
    trail: f32,
    flown: f32,
    /// The world it was fired in (`Level::world`): N, a rebuild or a new game take it away.
    world: u32,
}

#[derive(Component)]
struct Crosshair;

/// One piece of the crosshair.
#[derive(Component, Clone, Copy)]
enum Tick {
    Dot,
    Left,
    Right,
    Up,
    Down,
}

/// Crosshair tick length and thickness, and the smallest gap, in logical pixels.
#[allow(non_snake_case)]
#[inline]
fn TICK_LEN() -> f32 {
    crate::params::get(crate::params::WEAPON_TICK_LEN)
}
#[allow(non_snake_case)]
#[inline]
fn TICK_W() -> f32 {
    crate::params::get(crate::params::WEAPON_TICK_W)
}
#[allow(non_snake_case)]
#[inline]
fn MIN_GAP() -> f32 {
    crate::params::get(crate::params::WEAPON_MIN_GAP)
}
#[derive(Component)]
struct AmmoText;

/// What a model is built from: the pistol's detailed model (its preset) or the boxes of any other weapon by
/// kind, colours, length, thickness, barrels, ring, scope, magazine and flash; or a bomb or a light stick (in
/// the sticks' colour, `glow`) when the hand holds them.
#[derive(Clone, Debug, PartialEq)]
struct ModelKey {
    hand: Hand,
    pistol: Option<usize>,
    shot: Shot,
    color: Color,
    glow: Color,
    nums: [f32; 7],
}

/// The model key of a weapon, or of the bombs or the light sticks (glowing in `stick`) in hand.
fn model_key(w: &WeaponDef, hand: Hand, stick: Color) -> ModelKey {
    let pistol = (w.looks_designed() && [PISTOL, ARTIFACT_GUN].contains(&w.base)).then_some(w.base);
    ModelKey {
        hand,
        pistol,
        shot: w.shot,
        color: w.color,
        glow: if hand == Hand::Sticks { stick } else { w.glow },
        nums: [
            w.get(WField::Length),
            w.get(WField::Thickness),
            w.get(WField::Barrels),
            w.get(WField::Ring),
            w.get(WField::Scope),
            f32::from(u8::from(w.count(WField::Magazine) > 0)),
            w.get(WField::Flash),
        ],
    }
}

fn setup_weapon(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    commands.insert_resource(WeaponAssets {
        cube: cube.clone(),
        mark: materials.add(StandardMaterial {
            base_color: Color::srgb(0.04, 0.035, 0.03),
            perceptual_roughness: 1.0,
            ..default()
        }),
        spark: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.8, 0.4),
            emissive: LinearRgba::rgb(30.0, 14.0, 3.0),
            unlit: true,
            ..default()
        }),
        blood: materials.add(StandardMaterial {
            base_color: Color::srgb(0.35, 0.02, 0.02),
            unlit: true,
            ..default()
        }),
        grip: materials.add(StandardMaterial {
            base_color: Color::srgb(0.07, 0.06, 0.05),
            perceptual_roughness: 0.9,
            ..default()
        }),
        mag_steel: materials.add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.2, 0.21),
            metallic: 0.5,
            perceptual_roughness: 0.5,
            ..default()
        }),
    });
    // The beam: one thin box, placed every frame it fires.
    commands.spawn((
        Mesh3d(cube),
        MeshMaterial3d::<StandardMaterial>::default(),
        Transform::default(),
        NotShadowCaster,
        Visibility::Hidden,
        BeamRay,
    ));

    let font = TextFont {
        font_size: FontSize::Px(22.0),
        ..default()
    };
    // Crosshair: a dot and four ticks, placed in pixels by `ui` at the spread radius of the next shot.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            Crosshair,
        ))
        .with_children(|c| {
            for tick in [Tick::Dot, Tick::Left, Tick::Right, Tick::Up, Tick::Down] {
                c.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                    tick,
                ));
            }
        });
    commands.spawn((
        Text::new(""),
        font,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(16.0),
            // Over the artifact count (`artifacts`).
            bottom: Val::Px(34.0),
            ..default()
        },
        AmmoText,
    ));
}

/// A glowing unlit material of a colour (tracers, beams, projectiles, flashes).
fn glowing(color: Color, strength: f32) -> StandardMaterial {
    let l = color.to_linear();
    StandardMaterial {
        base_color: color,
        emissive: LinearRgba::rgb(l.red * strength, l.green * strength, l.blue * strength),
        unlit: true,
        ..default()
    }
}

/// Builds the model of a weapon (the root, at rest in camera space); returns the root and its muzzle relative
/// to the root's place. The designed pistol and artifact gun are the detailed pistol (the artifact gun
/// `ARTIFACT_GUN_SIZE` times bigger); any other weapon is made of boxes by its numbers; the bombs and the light
/// sticks in hand are one bomb or one stick.
fn build_model(
    commands: &mut Commands,
    a: &WeaponAssets,
    materials: &mut Assets<StandardMaterial>,
    w: &WeaponDef,
    key: &ModelKey,
) -> (Entity, Vec3) {
    let cube = a.cube.clone();
    let part = move |center: Vec3, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(center).with_scale(size),
            NotShadowCaster,
        )
    };
    let flash_size = w.get(WField::Flash);
    let flame = materials.add(glowing(w.glow, 40.0));
    let size = if key.pistol == Some(ARTIFACT_GUN) {
        ARTIFACT_GUN_SIZE
    } else {
        1.0
    };
    let root = commands
        .spawn((
            Transform::from_translation(REST).with_scale(Vec3::splat(size)),
            Visibility::default(),
            Held,
        ))
        .id();
    match key.hand {
        Hand::Weapon => {}
        Hand::Bombs => {
            // A dark bomb with a dim red glow, a short fuse and a burning tip.
            let body = materials.add(StandardMaterial {
                base_color: Color::srgb(0.08, 0.08, 0.08),
                emissive: LinearRgba::rgb(0.5, 0.03, 0.02),
                ..default()
            });
            let tip = materials.add(glowing(Color::srgb(1.0, 0.6, 0.15), 30.0));
            commands.entity(root).with_children(|c| {
                c.spawn(part(Vec3::new(0.0, -0.01, -0.02), Vec3::splat(0.05), &body));
                c.spawn(part(
                    Vec3::new(0.0, 0.025, -0.02),
                    Vec3::new(0.005, 0.02, 0.005),
                    &a.grip,
                ));
                c.spawn(part(Vec3::new(0.0, 0.037, -0.02), Vec3::splat(0.008), &tip));
            });
            return (root, Vec3::new(0.0, 0.0, -0.06));
        }
        Hand::Sticks => {
            // A glowing stick, tilted forward in the hand.
            let glow = materials.add(glowing(key.glow, 8.0));
            commands.entity(root).with_children(|c| {
                c.spawn((
                    Mesh3d(a.cube.clone()),
                    MeshMaterial3d(glow),
                    Transform::from_xyz(0.0, 0.0, -0.03)
                        .with_rotation(Quat::from_rotation_x(0.9) * Quat::from_rotation_y(0.3))
                        .with_scale(Vec3::new(0.014, 0.014, 0.12)),
                    NotShadowCaster,
                ));
            });
            return (root, Vec3::new(0.0, 0.0, -0.1));
        }
    }
    let muzzle = if let Some(base) = key.pistol {
        // The pistol as it always was: slide on top, frame under it, grip tilted back, trigger guard,
        // front sight, magazine in the grip; the artifact gun's steel glows violet.
        let steel = materials.add(StandardMaterial {
            base_color: w.color,
            metallic: 0.6,
            perceptual_roughness: 0.45,
            emissive: if base == ARTIFACT_GUN {
                LinearRgba::rgb(1.5, 0.5, 3.5)
            } else {
                LinearRgba::BLACK
            },
            ..default()
        });
        commands.entity(root).with_children(|c| {
            let slide = Vec3::new(0.0, 0.03, -0.02);
            c.spawn((
                part(slide, Vec3::new(0.032, 0.032, 0.18), &steel),
                Slide(slide),
            ));
            c.spawn(part(
                Vec3::new(0.0, 0.006, -0.03),
                Vec3::new(0.028, 0.02, 0.15),
                &steel,
            ));
            c.spawn((
                Mesh3d(a.cube.clone()),
                MeshMaterial3d(a.grip.clone()),
                Transform::from_xyz(0.0, -0.045, 0.045)
                    .with_rotation(Quat::from_rotation_x(0.3))
                    .with_scale(Vec3::new(0.03, 0.1, 0.045)),
                NotShadowCaster,
            ));
            c.spawn(part(
                Vec3::new(0.0, -0.012, -0.01),
                Vec3::new(0.006, 0.02, 0.04),
                &steel,
            ));
            let sight = Vec3::new(0.0, 0.05, -0.105);
            c.spawn((
                part(sight, Vec3::new(0.005, 0.008, 0.006), &steel),
                Slide(sight),
            ));
            let mag = Transform::from_xyz(0.0, -0.06, 0.05)
                .with_rotation(Quat::from_rotation_x(0.3))
                .with_scale(Vec3::new(0.026, 0.1, 0.038));
            c.spawn((
                Mesh3d(a.cube.clone()),
                MeshMaterial3d(a.mag_steel.clone()),
                mag,
                NotShadowCaster,
                Magazine(mag),
            ));
        });
        MUZZLE
    } else {
        let (l, k) = (w.get(WField::Length), w.get(WField::Thickness));
        let body = materials.add(StandardMaterial {
            base_color: w.color,
            metallic: 0.5,
            perceptual_roughness: 0.5,
            ..default()
        });
        let strip = materials.add(glowing(w.glow, 8.0));
        let mut muzzle = Vec3::ZERO;
        commands.entity(root).with_children(|c| {
            // Grip, tilted back, under the hand.
            c.spawn((
                Mesh3d(a.cube.clone()),
                MeshMaterial3d(a.grip.clone()),
                Transform::from_xyz(0.0, -0.045, 0.045)
                    .with_rotation(Quat::from_rotation_x(0.3))
                    .with_scale(Vec3::new(0.03, 0.1, 0.045)),
                NotShadowCaster,
            ));
            if w.shot == Shot::Melee {
                // A blade (thin and long, an edge that glows) or a club (thick).
                let len = 0.5 * l;
                let club = k >= 1.5;
                let size = if club {
                    Vec3::new(0.035 * k, 0.035 * k, len)
                } else {
                    Vec3::new(0.008 * k, 0.045 * k, len)
                };
                let center = Vec3::new(0.0, 0.01, 0.0 - len / 2.0);
                c.spawn(part(center, size, &body));
                if !club {
                    c.spawn(part(
                        center + Vec3::Y * size.y / 2.0,
                        Vec3::new(size.x * 0.6, 0.004, len * 0.95),
                        &strip,
                    ));
                }
                c.spawn(part(
                    Vec3::new(0.0, 0.01, 0.012),
                    Vec3::new(0.06 * k.min(2.0), 0.014, 0.014),
                    &a.mag_steel,
                ));
                muzzle = Vec3::new(0.0, 0.01, -len);
                return;
            }
            // Body, glow strip, barrels, scope, magazine.
            let (bw, bh, bl) = (0.04 * k, 0.05 * k, 0.2 * l);
            let y = 0.01 + (bh - 0.05) / 2.0;
            let bz = 0.07 - bl / 2.0;
            c.spawn(part(Vec3::new(0.0, y, bz), Vec3::new(bw, bh, bl), &body));
            c.spawn(part(
                Vec3::new(bw / 2.0 + 0.002, y + bh / 4.0, bz),
                Vec3::new(0.004, 0.006, bl * 0.8),
                &strip,
            ));
            let n = w.count(WField::Barrels).max(1);
            // Several barrels are thicker and stand apart, so three barrels are seen as three.
            let blen = 0.12 * l;
            let bthick = if n == 1 { 0.014 } else { 0.02 } * k.min(2.5);
            let front = bz - bl / 2.0;
            for i in 0..n {
                let off = if n == 1 {
                    Vec2::ZERO
                } else if w.on(WField::Ring) {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let r = (bthick / (std::f32::consts::PI / n as f32).sin()).max(bthick * 1.2);
                    Vec2::new(a.cos(), a.sin()) * r
                } else {
                    Vec2::new((i as f32 - (n - 1) as f32 / 2.0) * bthick * 2.0, 0.0)
                };
                c.spawn(part(
                    Vec3::new(off.x, y + off.y, front - blen / 2.0),
                    Vec3::new(bthick, bthick, blen),
                    &a.mag_steel,
                ));
            }
            // A beam or projectile weapon has a glowing emitter at the front.
            if matches!(w.shot, Shot::Beam | Shot::Rocket | Shot::Grenade) {
                c.spawn(part(
                    Vec3::new(0.0, y, front - blen - 0.005),
                    Vec3::new(bthick * 1.6, bthick * 1.6, 0.01),
                    &strip,
                ));
            }
            if w.get(WField::Scope) > 0.0 {
                c.spawn(part(
                    Vec3::new(0.0, y + bh / 2.0 + 0.02, bz),
                    Vec3::new(0.025, 0.025, 0.1 * l),
                    &a.grip,
                ));
            }
            if w.count(WField::Magazine) > 0 && w.ammo == Ammo::Rounds {
                let mag = Transform::from_xyz(0.0, y - bh / 2.0 - 0.035, bz - bl * 0.2)
                    .with_rotation(Quat::from_rotation_x(0.2))
                    .with_scale(Vec3::new(0.022 * k.min(2.0), 0.07, 0.03));
                c.spawn((
                    Mesh3d(a.cube.clone()),
                    MeshMaterial3d(a.mag_steel.clone()),
                    mag,
                    NotShadowCaster,
                    Magazine(mag),
                ));
            }
            muzzle = Vec3::new(0.0, y, front - blen);
        });
        muzzle
    };
    commands.entity(root).with_children(|c| {
        c.spawn((
            Mesh3d(a.cube.clone()),
            MeshMaterial3d(flame),
            Transform::from_translation(muzzle + Vec3::new(0.0, 0.0, -0.03))
                .with_scale(Vec3::new(0.05, 0.05, 0.08) * flash_size),
            NotShadowCaster,
            Visibility::Hidden,
            MuzzleFlash,
        ));
        c.spawn((
            PointLight {
                color: w.glow,
                intensity: 0.0,
                range: 8.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(muzzle + Vec3::new(0.0, 0.0, -0.1)),
            FlashLight,
        ));
    });
    (root, muzzle * size)
}

/// Keys 1-9 and 0 take what is on that key in hand, Q the next thing (not during a reload; `next_holding`);
/// another weapon in hand (by key, voice or a find) puts the bombs or sticks away. The rounds follow the
/// arsenal (a new weapon full, a changed one kept within its numbers, all full in a loaded or new game); the
/// model is rebuilt when what is in hand or its look changed; the optic takes the weapon's scope.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut tuning: ResMut<Tuning>,
    games: Res<Games>,
    mut gun: ResMut<Gun>,
    mut optic: ResMut<Optic>,
    mut sound: ResMut<SoundQueue>,
    assets: Res<WeaponAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<Entity, With<Player>>,
    held: Query<Entity, With<Held>>,
    mut beam: Single<&mut MeshMaterial3d<StandardMaterial>, With<BeamRay>>,
    mut shown: Local<Hand>,
) {
    if gun.reload.is_none() {
        let key = if keys.just_pressed(KeyCode::KeyQ) {
            Some(None)
        } else {
            SLOT_KEYS
                .iter()
                .position(|k| keys.just_pressed(*k))
                .map(|i| Some(i as u32 + 1))
        };
        if let Some(key) = key {
            let now = holding(gun.hand, &tuning.arsenal);
            match next_holding(&holdings(&tuning.arsenal), &now, key) {
                Some(Holding::Weapon(name)) => {
                    if name != tuning.arsenal.equipped_name() {
                        tuning.arsenal.equip(&name);
                    }
                    gun.hand = Hand::Weapon;
                }
                Some(Holding::Bombs) => gun.hand = Hand::Bombs,
                Some(Holding::Sticks) => gun.hand = Hand::Sticks,
                None => {}
            }
        }
    }
    let gun = &mut *gun;
    let weapons = tuning.arsenal.weapons();
    if games.fresh != gun.fresh {
        gun.fresh = games.fresh;
        gun.rounds.clear();
        gun.seen.clear();
    }
    if weapons != gun.seen.as_slice() {
        for w in weapons {
            match (
                gun.rounds.get_mut(&w.name),
                gun.seen.iter().find(|s| s.name == w.name),
            ) {
                (Some(r), Some(was)) => r.fit(w, was),
                (Some(_), None) => {}
                (None, _) => {
                    gun.rounds.insert(w.name.clone(), Rounds::full(w));
                }
            }
        }
        gun.rounds
            .retain(|name, _| weapons.iter().any(|w| w.name == *name));
        gun.seen = weapons.to_vec();
    }
    let def = tuning.arsenal.equipped();
    let switched = def.name != gun.held;
    if switched {
        if !gun.held.is_empty() {
            sound.play(Sfx::Switch, None, 0.4);
        }
        gun.held.clone_from(&def.name);
        gun.trigger.draw();
        gun.reload = None;
        gun.hand = Hand::Weapon;
    }
    if gun.hand != *shown {
        if !switched {
            sound.play(Sfx::Switch, None, 0.4);
        }
        *shown = gun.hand;
    }
    optic.scope = if gun.hand == Hand::Weapon {
        def.get(WField::Scope)
    } else {
        0.0
    };
    let stick = crate::lightsticks::glow_of(tuning.world.sticks).0;
    let key = model_key(def, gun.hand, stick);
    if gun.model.as_ref() != Some(&key) {
        for e in &held {
            commands.entity(e).despawn();
        }
        let (root, muzzle) = build_model(&mut commands, &assets, &mut materials, def, &key);
        commands.entity(*camera).add_child(root);
        gun.muzzle = muzzle;
        gun.fx = materials.add(glowing(def.glow, 30.0));
        beam.0 = gun.fx.clone();
        gun.model = Some(key);
    }
}

/// Spread cone radius (radians) of the next shot for this movement and series count, and the shot's place
/// in the series (0 = first). The shot and the crosshair both use it (times the weapon's spread).
fn spread(motion: Motion, streak: f32) -> (f32, usize) {
    let base = match motion {
        Motion::Still => SPREAD_STILL(),
        Motion::Walk => SPREAD_WALK(),
        Motion::Run => SPREAD_RUN(),
        Motion::Air => SPREAD_AIR(),
    };
    let nth = (streak.ceil() as usize).min(STREAK_FACTOR.len() - 1);
    ((base * STREAK_FACTOR[nth]).to_radians(), nth)
}

/// The bodies a weapon may hit: a healing weapon only friends and pets, a ray of another effect (befriend,
/// enrage, shrink, grow, push) every body, any other what `harms` allows.
fn targets(w: &WeaponDef, side: Option<&Sided>, pet: bool, friendly_fire: bool) -> bool {
    let friend = pet || side.is_some_and(|s| s.side == Side::Friend);
    match w.effect {
        Effect::Heal => friend,
        Effect::None => harms(side, pet, friendly_fire),
        _ => true,
    }
}

/// Whether a weapon's damage reaches a body: never a pet, a friend only with friendly fire (`player_hits`).
fn harms(side: Option<&Sided>, pet: bool, friendly_fire: bool) -> bool {
    !pet && player_hits(side.map_or(Side::Enemy, |s| s.side), friendly_fire)
}

/// The figures a shot can hit.
type Figures<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Transform,
        &'static mut Shootable,
        Option<&'static Sided>,
        Has<crate::dogs::Pet>,
    ),
    (Without<Killed>, Without<Player>, Without<Projectile>),
>;

/// The nearest body along a ray (within `max`) the weapon may hit: distance, entity, face normal.
fn body_on_ray(
    figures: &Figures,
    w: &WeaponDef,
    ff: bool,
    o: Vec3,
    dir: Vec3,
    max: f32,
) -> Option<(f32, Entity, Vec3)> {
    figures
        .iter()
        .filter(|f| targets(w, f.3, f.4, ff))
        .filter_map(|(e, tf, s, _, _)| {
            ray_box(o, dir, max, &s.aabb(tf.translation)).map(|h| (h.0, e, h.1))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The world and props along a ray: distance, face normal, and whether it is a level box (marks stay only
/// there).
fn world_on_ray(
    level: &Level,
    props: &PropBoxes,
    o: Vec3,
    dir: Vec3,
    max: f32,
) -> Option<(f32, Vec3, bool)> {
    let world = level.raycast(o, dir, max);
    let moving = props
        .0
        .iter()
        .filter_map(|bx| ray_box(o, dir, max, bx))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match (world, moving) {
        (Some(w), Some(m)) if m.0 < w.0 => Some((m.0, m.1, false)),
        (Some(w), _) => Some((w.0, w.1, true)),
        (None, Some(m)) => Some((m.0, m.1, false)),
        (None, None) => None,
    }
}

/// What a hit on a body needs besides the body: commands, the effects' messages, the director's profile,
/// sounds, the bits' look and count.
struct HitCtx<'a, 'w, 's, 'm> {
    commands: &'a mut Commands<'w, 's>,
    struck: &'a mut MessageWriter<'m, Struck>,
    profile: &'a mut Profile,
    sound: &'a mut SoundQueue,
    cube: &'a Handle<Mesh>,
    blood: &'a Handle<StandardMaterial>,
    rng: &'a mut Rng,
    sparks: &'a mut usize,
    /// The damage setting (`pistol_damage`).
    setting: f32,
    /// Whether the body struck takes damage (`harms`); an effect ray reaches friends and pets without it.
    harm: bool,
    /// What one shot's hit counts for a friend's temper (`targets::Harm`): 1, a pellet its share.
    share: f32,
}

/// One hit of a weapon on a body: its effect (a message to the owner; push and knockback throw it), its
/// damage (`scale`: 1 for a shot, the frame's share of a second for a beam; `effect`: whether the effect
/// acts now), blood bits, a cry, `Killed` at 0. Befriending and healing do not count as an attack. A hit that
/// harms is noted for a friend's temper (`Shootable::harm`: a shot or a pulse counts `share`, a beam its time).
#[allow(clippy::too_many_arguments)]
fn strike(
    c: &mut HitCtx,
    w: &WeaponDef,
    e: Entity,
    s: &mut Shootable,
    at: Vec3,
    normal: Vec3,
    dir: Vec3,
    scale: f32,
    effect: bool,
    bits: usize,
) {
    let mut push = w.get(WField::Knockback);
    if effect {
        let what = match w.effect {
            Effect::None => None,
            Effect::Befriend => Some(Strike::Befriend),
            Effect::Enrage => Some(Strike::Enrage),
            Effect::Shrink => Some(Strike::Resize(crate::arsenal::SHRINK)),
            Effect::Grow => Some(Strike::Resize(crate::arsenal::GROW)),
            Effect::Heal => Some(Strike::Heal(w.get(WField::Damage) * scale)),
            Effect::Push => {
                push = push.max(PUSH);
                None
            }
        };
        if let Some(what) = what {
            c.struck.write(Struck { target: e, what });
        }
        if push > 0.0 {
            let mut away = dir;
            away.y = 0.0;
            c.commands
                .entity(e)
                .insert(Thrown(away.normalize_or(Vec3::X) * push));
        }
        if w.effect == Effect::Push && c.harm {
            s.hurt_by = Some(Attacker::Player);
        }
    }
    if w.effect == Effect::Heal || !c.harm {
        return;
    }
    let damage = if effect || !w.on(WField::Kills) {
        hit_damage(w, c.setting) * scale
    } else {
        0.0
    };
    if damage <= 0.0 {
        return;
    }
    s.hurt_by = Some(Attacker::Player);
    s.hp -= damage;
    s.harm.aimed(if effect { c.share } else { scale }, damage);
    if effect {
        c.sound.play(Sfx::Hit, Some(at), 1.0);
    }
    if s.hp <= 0.0 {
        c.commands.entity(e).insert(Killed::by_player());
        c.profile.kills += 1.0;
        let cry = match s.kind {
            Kind::Rival => Sfx::Kill,
            Kind::Dog | Kind::Pet => Sfx::Yelp,
        };
        c.sound.play(cry, Some(at), 1.0);
    } else if s.kind == Kind::Dog && effect {
        c.sound.play(Sfx::Yelp, Some(at), 0.5);
    }
    if *c.sparks < SPARK_CAP {
        *c.sparks += bits;
        burst(
            c.commands, c.cube, c.blood, c.rng, at, normal, bits, 0.025, false,
        );
    }
}

/// Fires the weapon in hand: the trigger by its numbers, the rounds, the reload, dry fire, and each shot by
/// its kind; the beam while it fires.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fire(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    mut camera: Single<(&Transform, &mut Player)>,
    (level, props): (Res<Level>, Res<PropBoxes>),
    mut figures: Figures,
    assets: Res<WeaponAssets>,
    mut gun: ResMut<Gun>,
    (mut found, mut profile, tuning): (ResMut<Found>, ResMut<Profile>, Res<Tuning>),
    (mut sound, mut noises, mut blasts): (ResMut<SoundQueue>, ResMut<Noises>, ResMut<Blasts>),
    (mut struck, mut throws): (MessageWriter<Struck>, MessageWriter<Throw>),
    mut beam: Single<
        (&mut Transform, &mut Visibility),
        (With<BeamRay>, Without<Player>, Without<Shootable>),
    >,
) {
    let dt = time.delta_secs();
    let def = tuning.arsenal.equipped().clone();
    let g = &mut *gun;
    let mut rounds = g
        .rounds
        .get(&def.name)
        .copied()
        .unwrap_or_else(|| Rounds::full(&def));
    g.streak = (g.streak - dt / STREAK_COOL()).max(0.0);
    if let Some(t) = g.reload.as_mut() {
        *t += dt;
        if *t >= def.get(WField::Reload) {
            g.reload = None;
            rounds.reload(&def);
        }
    }
    *beam.1 = Visibility::Hidden;
    let (cam, player) = &mut *camera;
    // Dead: no reload, no shots.
    if player.dead {
        g.trigger.stop();
        g.rounds.insert(def.name.clone(), rounds);
        return;
    }
    // The click that grabs the mouse doesn't shoot (a scripted run never grabs it: there every click shoots).
    let grabbed = cursor.grab_mode != CursorGrabMode::None || crate::script::on();
    // The bombs or the light sticks in hand: a click throws one and the hand swings.
    if g.hand != Hand::Weapon {
        g.trigger.stop();
        if grabbed && mouse.just_pressed(MouseButton::Left) {
            throws.write(Throw(g.hand));
            g.recoil = 1.0;
        }
        g.rounds.insert(def.name.clone(), rounds);
        return;
    }
    if keys.just_pressed(KeyCode::KeyR) && g.reload.is_none() && rounds.can_reload(&def) {
        g.reload = Some(0.0);
        g.started_empty = rounds.mag == 0;
        g.trigger.stop();
        sound.play(Sfx::Reload, None, 0.6);
    }
    let ready = g.reload.is_none();
    let pressed = grabbed && ready && mouse.just_pressed(MouseButton::Left);
    let held = grabbed && ready && mouse.pressed(MouseButton::Left);
    let n = g.trigger.step(
        def.gap(),
        def.on(WField::Automatic),
        def.count(WField::Burst),
        pressed,
        held,
        dt,
    );
    let ff = tuning.on(Knob::FriendlyFire);
    let setting = tuning.get(Knob::PistolDamage);
    let blast = blast_of(
        &def,
        tuning.get(Knob::BulletBlast),
        tuning.get(Knob::ArtifactBlast),
    );
    let blast_size = tuning.get(Knob::BlastSize);
    let o = cam.translation;
    let muzzle = cam.translation + cam.rotation * (REST + g.muzzle);
    let range = def.get(WField::Range);
    let volume = def.get(WField::Volume);
    let mut sparks = g.sparks;
    let boom = |blasts: &mut Blasts, at: Vec3| {
        if let Some((radius, power)) = blast {
            blasts.push(Blast {
                center: at,
                radius: radius * blast_size,
                power,
                by_player: true,
            });
        }
    };
    let mut pulses = 0;
    for _ in 0..n {
        if !rounds.ready(&def, found.0) {
            // Dry fire: the trigger clicks, the weapon twitches.
            g.recoil = 0.3;
            g.trigger.stop();
            sound.play(Sfx::DryFire, None, 0.7);
            break;
        }
        rounds.take(&def, tuning.on(Knob::Ammo));
        if def.ammo == Ammo::Artifacts && def.shot != Shot::Melee {
            found.0 -= 1;
        }
        g.shots += 1;
        profile.shots += 1.0;
        if def.shot == Shot::Melee {
            sound.play_pitched(Sfx::Switch, None, 0.5 * volume, def.get(WField::Pitch));
        } else if def.shot != Shot::Beam || pulses == 0 {
            sound.play_pitched(Sfx::Shot, None, 0.8 * volume, def.get(WField::Pitch));
        }
        noises.make(player.feet(), HEAR_SHOT() * volume);
        g.recoil = 1.0;
        g.flash = if def.get(WField::Flash) > 0.0 {
            FLASH()
        } else {
            0.0
        };
        player.kick((def.get(WField::Recoil) - 1.0).max(0.0) * VIEW_KICK);
        let (radius, nth) = spread(player.motion(), g.streak);
        g.streak = (nth + 1) as f32;
        let radius = radius * def.get(WField::Spread);
        let mut ctx = HitCtx {
            commands: &mut commands,
            struck: &mut struck,
            profile: &mut profile,
            sound: &mut sound,
            cube: &assets.cube,
            blood: &assets.blood,
            rng: &mut g.rng,
            sparks: &mut sparks,
            setting,
            harm: true,
            share: 1.0,
        };
        match def.shot {
            Shot::Bullet | Shot::Pellets => {
                let pellets = def.count(WField::Pellets).max(1) as usize;
                let bits = (14 / pellets).max(3);
                let spark_n = SPARKS().div_ceil(pellets).min(SPARKS());
                // A load of pellets in a friend counts as one shot.
                ctx.share = 1.0 / pellets as f32;
                for _ in 0..pellets {
                    // Uniform over the cone's disk: angle off center ~ sqrt(u), any direction around it.
                    let off = radius * ctx.rng.unit().sqrt();
                    let around = ctx.rng.range(0.0, std::f32::consts::TAU);
                    let dir = (cam.forward().as_vec3()
                        + (cam.right().as_vec3() * around.cos()
                            + cam.up().as_vec3() * around.sin())
                            * off.tan())
                    .normalize();
                    let wall = world_on_ray(&level, &props, o, dir, range);
                    let t = wall.map_or(range, |w| w.0);
                    let hits: Vec<(f32, (Entity, Vec3))> = figures
                        .iter()
                        .filter(|f| targets(&def, f.3, f.4, ff))
                        .filter_map(|(e, tf, s, _, _)| {
                            ray_box(o, dir, t, &s.aabb(tf.translation)).map(|h| (h.0, (e, h.1)))
                        })
                        .collect();
                    let pierce = def.count(WField::Pierce);
                    let hit = struck_bodies(hits, t, pierce);
                    for (ft, (e, normal)) in &hit {
                        if let Ok((_, _, mut s, side, pet)) = figures.get_mut(*e) {
                            ctx.harm = harms(side, pet, ff);
                            strike(
                                &mut ctx,
                                &def,
                                *e,
                                &mut s,
                                o + dir * ft,
                                *normal,
                                dir,
                                1.0,
                                true,
                                bits,
                            );
                        }
                    }
                    // The shot ends in the last body when it pierced no further, else at the wall.
                    let stopped = hit.len() > pierce as usize;
                    let end = if stopped {
                        o + dir * hit.last().map_or(t, |h| h.0)
                    } else {
                        o + dir * t
                    };
                    if def.on(WField::Tracer) {
                        tracer(ctx.commands, &assets.cube, &g.fx, muzzle, end);
                    }
                    if stopped {
                        boom(&mut blasts, end);
                        continue;
                    }
                    let Some((_, normal, mark)) = wall else {
                        continue;
                    };
                    boom(&mut blasts, end);
                    ctx.sound.play(Sfx::Hit, Some(end), 1.0 / pellets as f32);
                    if mark {
                        // A thin dark square on the face, 2 mm off it; the size jitters a little.
                        let s = MARK_SIZE() * ctx.rng.range(0.8, 1.2);
                        let size =
                            Vec3::splat(s) * (Vec3::ONE - normal.abs()) + normal.abs() * 0.004;
                        ctx.commands.spawn((
                            Mesh3d(assets.cube.clone()),
                            MeshMaterial3d(assets.mark.clone()),
                            Transform::from_translation(end + normal * 0.002).with_scale(size),
                            NotShadowCaster,
                            Mark { age: 0.0, size },
                        ));
                    }
                    if *ctx.sparks < SPARK_CAP {
                        *ctx.sparks += spark_n;
                        burst(
                            ctx.commands,
                            &assets.cube,
                            &assets.spark,
                            ctx.rng,
                            end,
                            normal,
                            spark_n,
                            0.015,
                            false,
                        );
                    }
                }
            }
            Shot::Rocket | Shot::Grenade => {
                let n = def.count(WField::Pellets).max(1);
                for _ in 0..n {
                    if g.projectiles >= MOST_PROJECTILES {
                        break;
                    }
                    let off = radius * ctx.rng.unit().sqrt();
                    let around = ctx.rng.range(0.0, std::f32::consts::TAU);
                    let dir = (cam.forward().as_vec3()
                        + (cam.right().as_vec3() * around.cos()
                            + cam.up().as_vec3() * around.sin())
                            * off.tan())
                    .normalize();
                    // Aimed from the muzzle at what the crosshair points to.
                    let reach = world_on_ray(&level, &props, o, dir, range).map_or(range, |w| w.0);
                    let aim = o + dir * reach;
                    // From the eye when a wall stands between the eye and the muzzle, or the aim is nearer.
                    let to_muzzle = muzzle - o;
                    let walled = to_muzzle.try_normalize().is_some_and(|m| {
                        world_on_ray(&level, &props, o, m, to_muzzle.length() + 0.1).is_some()
                    });
                    let from = launch_from(o, muzzle, reach, walled);
                    let dir = (aim - from).try_normalize().unwrap_or(dir);
                    let size = 0.08 * def.get(WField::Thickness).min(3.0);
                    g.projectiles += 1;
                    ctx.commands.spawn((
                        Mesh3d(assets.cube.clone()),
                        MeshMaterial3d(g.fx.clone()),
                        Transform::from_translation(from)
                            .looking_to(dir, Vec3::Y)
                            .with_scale(Vec3::new(size, size, size * 2.5)),
                        NotShadowCaster,
                        Projectile {
                            def: def.clone(),
                            fx: g.fx.clone(),
                            flight: Flight {
                                pos: from,
                                vel: dir * def.get(WField::Speed),
                                bounces: def.count(WField::Bounces),
                                resting: false,
                            },
                            fuse: def.get(WField::Fuse),
                            age: 0.0,
                            trail: 0.0,
                            flown: 0.0,
                            world: level.world,
                        },
                    ));
                }
            }
            Shot::Beam => pulses += 1,
            Shot::Melee => {
                // The nearest body in front within reach.
                let forward = cam.forward().as_vec3();
                let best = figures
                    .iter()
                    .filter(|f| targets(&def, f.3, f.4, ff))
                    .filter_map(|(e, tf, s, _, _)| {
                        let to = s.center(tf.translation) - o;
                        let dist = (to.length() - s.half).max(0.0);
                        (dist <= range && to.normalize_or_zero().dot(forward) > MELEE_CONE)
                            .then_some((dist, e, to))
                    })
                    // Never through a wall or a floor: the way to the body is clear.
                    .filter(|(dist, _, to)| {
                        to.try_normalize()
                            .is_none_or(|d| world_on_ray(&level, &props, o, d, *dist).is_none())
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((dist, e, to)) = best
                    && let Ok((_, _, mut s, side, pet)) = figures.get_mut(e)
                {
                    ctx.harm = harms(side, pet, ff);
                    let dir = to.normalize_or(forward);
                    strike(
                        &mut ctx,
                        &def,
                        e,
                        &mut s,
                        o + dir * dist,
                        -dir,
                        dir,
                        1.0,
                        true,
                        10,
                    );
                    boom(&mut blasts, o + dir * dist);
                } else if let Some((t, normal, _)) = world_on_ray(&level, &props, o, forward, range)
                {
                    let at = o + forward * t;
                    ctx.sound.play(Sfx::Hit, Some(at), 0.5);
                    boom(&mut blasts, at);
                    if *ctx.sparks < SPARK_CAP {
                        *ctx.sparks += 4;
                        burst(
                            ctx.commands,
                            &assets.cube,
                            &assets.spark,
                            ctx.rng,
                            at,
                            normal,
                            4,
                            0.012,
                            false,
                        );
                    }
                }
            }
        }
    }
    // The beam: one ray every frame while held and fed; effects, ammo and blasts once per pulse.
    if def.shot == Shot::Beam && held && rounds.ready(&def, found.0) {
        let dir = cam.forward().as_vec3();
        let wall = world_on_ray(&level, &props, o, dir, range);
        let t = wall.map_or(range, |w| w.0);
        let body = body_on_ray(&figures, &def, ff, o, dir, t);
        let end = o + dir * body.map_or(t, |b| b.0);
        let mut ctx = HitCtx {
            commands: &mut commands,
            struck: &mut struck,
            profile: &mut profile,
            sound: &mut sound,
            cube: &assets.cube,
            blood: &assets.blood,
            rng: &mut g.rng,
            sparks: &mut sparks,
            setting,
            harm: true,
            share: 1.0,
        };
        if let Some((_, e, normal)) = body
            && let Ok((_, _, mut s, side, pet)) = figures.get_mut(e)
        {
            ctx.harm = harms(side, pet, ff);
            // Damage by time, the effect on each pulse (heal: per pulse, so a second heals the damage).
            let (scale, bits) = if pulses > 0 { (1.0, 3) } else { (0.0, 0) };
            if def.effect == Effect::Heal {
                let per = 1.0 / def.get(WField::Rate);
                if pulses > 0 {
                    strike(
                        &mut ctx,
                        &def,
                        e,
                        &mut s,
                        end,
                        normal,
                        dir,
                        per * pulses as f32,
                        true,
                        0,
                    );
                }
            } else {
                strike(&mut ctx, &def, e, &mut s, end, normal, dir, dt, false, 0);
                if pulses > 0 {
                    let kills = def.on(WField::Kills);
                    let effect_scale = if kills { scale } else { 0.0 };
                    strike(
                        &mut ctx,
                        &def,
                        e,
                        &mut s,
                        end,
                        normal,
                        dir,
                        effect_scale,
                        true,
                        bits,
                    );
                }
            }
        }
        if pulses > 0 {
            boom(&mut blasts, end);
            if body.is_none()
                && let Some((_, normal, _)) = wall
                && *ctx.sparks < SPARK_CAP
            {
                *ctx.sparks += 3;
                burst(
                    ctx.commands,
                    &assets.cube,
                    &assets.spark,
                    ctx.rng,
                    end,
                    normal,
                    3,
                    0.012,
                    false,
                );
            }
        }
        // A thin glowing box from the muzzle to the end.
        let len = muzzle.distance(end).max(0.01);
        let width = 0.025 * def.get(WField::Thickness).min(3.0);
        *beam.0 = Transform::from_translation((muzzle + end) / 2.0)
            .looking_to(end - muzzle, Vec3::Y)
            .with_scale(Vec3::new(width, width, len));
        *beam.1 = Visibility::Inherited;
    }
    g.sparks = sparks;
    g.rounds.insert(def.name.clone(), rounds);
}

/// Where a rocket or grenade starts: at the muzzle, or at the eye `o` when a wall stands between the eye and
/// the muzzle (`walled`) or what the crosshair points to is no farther than the muzzle (`reach`), so a shot
/// close to a wall never starts behind it or flies back.
fn launch_from(o: Vec3, muzzle: Vec3, reach: f32, walled: bool) -> Vec3 {
    if walled || reach <= o.distance(muzzle) + 0.1 {
        o
    } else {
        muzzle
    }
}

/// A tracer: a thin glowing box from the muzzle to where the shot ended, gone in `TRACER_LIFE` s.
fn tracer(
    commands: &mut Commands,
    cube: &Handle<Mesh>,
    mat: &Handle<StandardMaterial>,
    from: Vec3,
    to: Vec3,
) {
    let len = from.distance(to);
    if len < 0.5 {
        return;
    }
    let size = Vec3::new(0.012, 0.012, len);
    commands.spawn((
        Mesh3d(cube.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation((from + to) / 2.0)
            .looking_to(to - from, Vec3::Y)
            .with_scale(size),
        NotShadowCaster,
        Tracer(0.0, size),
    ));
}

/// Rockets and grenades fly (`arsenal::fly`, `steer`), hit bodies on their way, bounce, blast on contact,
/// on the fuse or at rest, and leave a short trail of embers.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn projectiles(
    mut commands: Commands,
    time: Res<Time>,
    (level, props, tuning): (Res<Level>, Res<PropBoxes>, Res<Tuning>),
    mut flying: Query<(Entity, &mut Projectile, &mut Transform)>,
    mut figures: Figures,
    assets: Res<WeaponAssets>,
    mut gun: ResMut<Gun>,
    (mut sound, mut blasts, mut profile): (ResMut<SoundQueue>, ResMut<Blasts>, ResMut<Profile>),
    mut struck: MessageWriter<Struck>,
) {
    let dt = time.delta_secs().min(0.1);
    let g = &mut *gun;
    let ff = tuning.on(Knob::FriendlyFire);
    let gravity = 9.8 * tuning.get(Knob::Gravity);
    let mut sparks = g.sparks;
    let mut count = 0;
    for (e, mut p, mut tf) in &mut flying {
        let p = &mut *p;
        // Fired in a world that is gone: it goes with it, before it can blast into the new one.
        if p.world != level.world {
            commands.entity(e).despawn();
            continue;
        }
        let w = &p.def;
        p.age += dt;
        let homing = w.get(WField::Homing);
        if homing > 0.0 && !p.flight.resting {
            let pos = p.flight.pos;
            let vel = p.flight.vel;
            let aim = figures
                .iter()
                .filter(|f| targets(w, f.3, f.4, ff))
                .map(|(_, tf, s, _, _)| s.center(tf.translation) - pos)
                .filter(|to| to.length() < HOMING_RANGE && vel.angle_between(*to) < HOMING_CONE)
                .min_by(|a, b| vel.angle_between(*a).total_cmp(&vel.angle_between(*b)));
            if let Some(to) = aim {
                p.flight.vel = steer(vel, to, homing, dt);
            }
        }
        let blast = blast_of(w, 0.0, tuning.get(Knob::ArtifactBlast));
        let mut ctx = HitCtx {
            commands: &mut commands,
            struck: &mut struck,
            profile: &mut profile,
            sound: &mut sound,
            cube: &assets.cube,
            blood: &assets.blood,
            rng: &mut g.rng,
            sparks: &mut sparks,
            setting: tuning.get(Knob::PistolDamage),
            harm: true,
            share: 1.0,
        };
        // Where it ends this frame, if it does: a body on its way, the world, the fuse, rest, its range.
        let mut end: Option<Vec3> = None;
        let step = p.flight.vel * dt;
        if !p.flight.resting
            && let Some(dir) = step.try_normalize()
            && let Some((t, be, normal)) =
                body_on_ray(&figures, w, ff, p.flight.pos, dir, step.length())
            && level
                .raycast(p.flight.pos, dir, step.length())
                .is_none_or(|h| h.0 > t)
            && let Ok((_, _, mut s, side, pet)) = figures.get_mut(be)
        {
            ctx.harm = harms(side, pet, ff);
            let at = p.flight.pos + dir * t;
            strike(&mut ctx, w, be, &mut s, at, normal, dir, 1.0, true, 10);
            end = Some(at);
        }
        let was = p.flight.pos;
        if end.is_none() {
            let bouncy = w.shot == Shot::Grenade;
            let fall = gravity * w.get(WField::Gravity);
            let cast = |from: Vec3, dir: Vec3, len: f32| {
                world_on_ray(&level, &props, from, dir, len).map(|h| (h.0, h.1))
            };
            if let Some((at, n)) = fly(&mut p.flight, dt, fall, bouncy, cast) {
                end = Some(at + n * 0.05);
            }
        }
        p.flown += p.flight.pos.distance(was);
        let fuse = w.get(WField::Fuse);
        if fuse > 0.0 {
            p.fuse -= dt;
        }
        if end.is_none() && ((fuse > 0.0 && p.fuse <= 0.0) || (p.flight.resting && fuse <= 0.0)) {
            end = Some(p.flight.pos);
        }
        let gone = p.age > PROJECTILE_LIFE.max(fuse + 1.0)
            || (w.shot == Shot::Rocket && p.flown > w.get(WField::Range));
        if let Some(at) = end {
            match blast {
                Some((radius, power)) => blasts.push(Blast {
                    center: at,
                    radius: radius * tuning.get(Knob::BlastSize),
                    power,
                    by_player: true,
                }),
                None => {
                    ctx.sound.play(Sfx::Hit, Some(at), 1.0);
                    if *ctx.sparks < SPARK_CAP {
                        *ctx.sparks += SPARKS();
                        burst(
                            ctx.commands,
                            &assets.cube,
                            &assets.spark,
                            ctx.rng,
                            at,
                            Vec3::Y,
                            SPARKS(),
                            0.015,
                            false,
                        );
                    }
                }
            }
            ctx.commands.entity(e).despawn();
            continue;
        }
        if gone {
            ctx.commands.entity(e).despawn();
            continue;
        }
        count += 1;
        tf.translation = p.flight.pos;
        if let Some(dir) = p.flight.vel.try_normalize() {
            tf.look_to(dir, if dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y });
        }
        p.trail -= dt;
        if p.trail <= 0.0 && !p.flight.resting && *ctx.sparks < SPARK_CAP {
            p.trail = TRAIL_EVERY;
            *ctx.sparks += 1;
            let size = tf.scale.x * 0.8;
            ctx.commands.spawn((
                Mesh3d(assets.cube.clone()),
                MeshMaterial3d(p.fx.clone()),
                Transform::from_translation(p.flight.pos).with_scale(Vec3::splat(size)),
                NotShadowCaster,
                Spark {
                    vel: Vec3::ZERO,
                    age: 0.0,
                    size,
                    life: TRAIL_LIFE,
                    still: true,
                },
            ));
        }
    }
    g.projectiles = count;
    g.sparks = sparks;
}

/// `n` small bits flying off a hit point, mostly along the face normal, falling under gravity.
#[allow(clippy::too_many_arguments)]
fn burst(
    commands: &mut Commands,
    cube: &Handle<Mesh>,
    mat: &Handle<StandardMaterial>,
    rng: &mut Rng,
    hit: Vec3,
    normal: Vec3,
    n: usize,
    size: f32,
    still: bool,
) {
    for _ in 0..n {
        let r = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-0.3, 1.0),
            rng.range(-1.0, 1.0),
        );
        let vel = (normal * 1.2 + r).normalize_or_zero() * rng.range(2.0, 5.0);
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(hit + normal * 0.02).with_scale(Vec3::splat(size)),
            NotShadowCaster,
            Spark {
                vel,
                age: 0.0,
                size,
                life: SPARK_LIFE(),
                still,
            },
        ));
    }
}

/// Smooth 0..1 over [a, b] of x.
fn ease(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Recoil, the reload, a melee swing, muzzle flash and its light; hidden behind the optic.
/// Reload over the weapon's reload time (phase 0..1): cant the weapon (0-0.15), magazine out (0.15-0.35,
/// then hidden), new magazine in (0.45-0.7), the pistol's slide racked back and released (0.75-0.88), back to
/// rest (0.88-1). The kick grows with the weapon's recoil (a pistol's as it always was).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn animate(
    time: Res<Time>,
    optic: Res<Optic>,
    tuning: Res<Tuning>,
    mut gun: ResMut<Gun>,
    mut held: Query<(&mut Transform, &mut Visibility), With<Held>>,
    mut flash: Query<&mut Visibility, (With<MuzzleFlash>, Without<Held>)>,
    mut light: Query<&mut PointLight, With<FlashLight>>,
    mut slides: Query<(&Slide, &mut Transform), Without<Held>>,
    mut mags: Query<
        (&Magazine, &mut Transform, &mut Visibility),
        (Without<Held>, Without<Slide>, Without<MuzzleFlash>),
    >,
) {
    let dt = time.delta_secs();
    let def = tuning.arsenal.equipped();
    gun.recoil = (gun.recoil - dt * 8.0).max(0.0);
    gun.flash = (gun.flash - dt).max(0.0);
    let kick = def.get(WField::Recoil).min(3.0);
    let r = gun.recoil * gun.recoil;
    let reload = def.get(WField::Reload);
    let p = gun.reload.filter(|_| reload > 0.0).map(|t| t / reload);
    let cant = p
        .map(|p| ease(p, 0.0, 0.15) - ease(p, 0.88, 1.0))
        .unwrap_or(0.0);
    // A melee strike and a throw swing the hand; a shot kicks it back.
    let swung = def.shot == Shot::Melee || gun.hand != Hand::Weapon;
    let swing = if swung { r } else { 0.0 };
    let rk = if swung { 0.0 } else { r * kick };
    for (mut tf, mut vis) in &mut held {
        tf.translation = REST
            + Vec3::new(
                -0.04 * cant - 0.08 * swing,
                0.012 * rk + 0.03 * cant,
                0.05 * rk + 0.04 * cant - 0.06 * swing,
            );
        tf.rotation = Quat::from_rotation_x(0.25 * rk + 0.25 * cant - 1.1 * swing)
            * Quat::from_rotation_z(0.7 * cant)
            * Quat::from_rotation_y(0.8 * swing);
        *vis = if optic.on {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }

    // Magazine: out along its axis, gone, then a new one in.
    let out = p
        .map(|p| {
            if p < 0.4 {
                ease(p, 0.15, 0.35)
            } else {
                1.0 - ease(p, 0.45, 0.7)
            }
        })
        .unwrap_or(0.0);
    for (rest, mut mtf, mut mvis) in &mut mags {
        let axis = rest.0.rotation * Vec3::NEG_Y;
        mtf.translation = rest.0.translation + axis * 0.16 * out;
        *mvis = if p.is_some_and(|p| (0.35..0.45).contains(&p)) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }

    // Slide: racked back by the hand, snapping forward; also kicks back a little with each shot.
    // Empty: locked back. A reload from empty keeps it back until the release snaps it forward.
    let empty = gun.rounds_of(def) == 0 && def.count(WField::Magazine) > 0;
    let rack = match p {
        Some(p) if gun.started_empty => 1.0 - ease(p, 0.84, 0.88),
        Some(p) => ease(p, 0.75, 0.82) - ease(p, 0.84, 0.88),
        None if empty => 1.0,
        None => 0.0,
    };
    for (slide, mut stf) in &mut slides {
        stf.translation = slide.0 + Vec3::Z * (0.045 * rack + 0.02 * r);
    }

    let on = gun.flash > 0.0 && !optic.on;
    for mut v in &mut flash {
        *v = if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for mut l in &mut light {
        l.intensity = if gun.flash > 0.0 {
            60_000.0 * def.get(WField::Flash).min(2.0)
        } else {
            0.0
        };
        l.color = def.glow;
    }
}

/// Sparks, blood bits and trail embers fly (unless still), fall and shrink away; tracers fade. Counts the
/// bits alive for the caps.
fn sparks(
    mut commands: Commands,
    time: Res<Time>,
    mut gun: ResMut<Gun>,
    mut q: Query<(Entity, &mut Spark, &mut Transform), Without<Tracer>>,
    mut tracers: Query<(Entity, &mut Tracer, &mut Transform), Without<Spark>>,
) {
    let dt = time.delta_secs();
    let mut alive = 0;
    for (e, mut s, mut tf) in &mut q {
        s.age += dt;
        if s.age > s.life {
            commands.entity(e).despawn();
            continue;
        }
        alive += 1;
        if !s.still {
            s.vel.y -= 9.8 * dt;
            tf.translation += s.vel * dt;
        }
        tf.scale = Vec3::splat(s.size * (1.0 - s.age / s.life));
    }
    gun.sparks = alive;
    for (e, mut t, mut tf) in &mut tracers {
        t.0 += dt;
        if t.0 > TRACER_LIFE {
            commands.entity(e).despawn();
            continue;
        }
        let k = 1.0 - t.0 / TRACER_LIFE;
        tf.scale = Vec3::new(t.1.x * k, t.1.y * k, t.1.z);
    }
}

/// Marks age, shrink away at the end, and go with their chunk or the face they were on (cut away, fallen);
/// the oldest go first past `MAX_MARKS`.
fn marks(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    mut q: Query<(Entity, &mut Mark, &mut Transform)>,
    mut cuts: MessageReader<WorldCut>,
) {
    let dt = time.delta_secs();
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    let mut all: Vec<(f32, Entity)> = Vec::new();
    for (e, mut m, mut tf) in &mut q {
        m.age += dt;
        let cut = cuts.iter().any(|c| c.near(tf.translation, 0.1));
        if cut || m.age > MARK_LIFE() || !level.loaded(tf.translation) {
            commands.entity(e).despawn();
            continue;
        }
        let fade = ((MARK_LIFE() - m.age) / MARK_FADE()).min(1.0);
        tf.scale = m.size * fade.max(0.05);
        all.push((m.age, e));
    }
    if all.len() > MAX_MARKS() {
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, e) in &all[..all.len() - MAX_MARKS()] {
            commands.entity(*e).despawn();
        }
    }
}

/// Crosshair gap = the next shot's spread cone on screen: tan(radius) / tan(fov / 2) of half the window
/// height (vertical fov), eased so it opens on a shot and closes as the series cools; the weapon's slot,
/// name and rounds.
#[allow(clippy::too_many_arguments)]
fn ui(
    time: Res<Time>,
    gun: Res<Gun>,
    optic: Res<Optic>,
    tuning: Res<Tuning>,
    window: Single<&Window>,
    camera: Single<(&Player, &Projection)>,
    mut gap: Local<f32>,
    mut cross: Single<&mut Visibility, With<Crosshair>>,
    mut ticks: Query<(&Tick, &mut Node)>,
    mut ammo: Single<&mut Text, With<AmmoText>>,
    found: Res<Found>,
) {
    **cross = if optic.on || !tuning.on(crate::tuning::Knob::Crosshair) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let def = tuning.arsenal.equipped();
    let (player, projection) = *camera;
    let fov = match projection {
        Projection::Perspective(p) => p.fov,
        _ => crate::player::FOV,
    };
    let (w, h) = (window.width(), window.height());
    let (radius, _) = spread(player.motion(), gun.streak);
    let radius = if gun.hand != Hand::Weapon || matches!(def.shot, Shot::Beam | Shot::Melee) {
        0.0
    } else {
        radius * def.get(WField::Spread)
    };
    let target = (radius.tan() / (fov / 2.0).tan() * h / 2.0).max(MIN_GAP());
    *gap += (target - *gap) * (time.delta_secs() * 20.0).min(1.0);
    let (cx, cy, g) = (w / 2.0, h / 2.0, *gap);
    for (tick, mut node) in &mut ticks {
        let (left, top, width, height) = match tick {
            Tick::Dot => (cx - TICK_W() / 2.0, cy - TICK_W() / 2.0, TICK_W(), TICK_W()),
            Tick::Left => (
                cx - g - TICK_LEN(),
                cy - TICK_W() / 2.0,
                TICK_LEN(),
                TICK_W(),
            ),
            Tick::Right => (cx + g, cy - TICK_W() / 2.0, TICK_LEN(), TICK_W()),
            Tick::Up => (
                cx - TICK_W() / 2.0,
                cy - g - TICK_LEN(),
                TICK_W(),
                TICK_LEN(),
            ),
            Tick::Down => (cx - TICK_W() / 2.0, cy + g, TICK_W(), TICK_LEN()),
        };
        node.left = Val::Px(left);
        node.top = Val::Px(top);
        node.width = Val::Px(width);
        node.height = Val::Px(height);
    }
    let slot = key_of(def.count(WField::Slot));
    let rounds = gun
        .rounds
        .get(&def.name)
        .copied()
        .unwrap_or_else(|| Rounds::full(def));
    let text = rounds.text(def, found.0);
    ammo.0 = match (gun.hand, gun.reload) {
        (Hand::Bombs, _) => format!("{BOMB_KEY} bombs"),
        (Hand::Sticks, _) => format!("{STICK_KEY} light sticks"),
        (_, Some(_)) => format!("{slot} {}  reloading", def.name),
        (_, None) if !rounds.ready(def, found.0) && rounds.can_reload(def) => {
            format!("{slot} {}  {text}  R reload", def.name)
        }
        (_, None) => format!("{slot} {}  {text}", def.name),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::Group;

    /// What the hand can hold goes in key order: 1 the pistol, 2 the artifact gun, 3 the bombs, 4 the light
    /// sticks, 5-0 the other presets (a weapon put on key 3 shares it with the bombs); a key takes the first
    /// thing on it or the next one there, Q the next in key order around; an empty key takes nothing.
    #[test]
    fn keys_and_q_take_things_in_key_order() {
        let preset = |name: &str| {
            let i = (0..crate::arsenal::preset_count())
                .find(|&i| crate::arsenal::preset_name(i) == name)
                .expect("a preset");
            WeaponDef::preset(i)
        };
        let design = Arsenal::default();
        let names = |a: &Arsenal| {
            holdings(a)
                .into_iter()
                .map(|(slot, h)| {
                    let name = match h {
                        Holding::Weapon(n) => n,
                        Holding::Bombs => "bombs".into(),
                        Holding::Sticks => "sticks".into(),
                    };
                    format!("{} {name}", key_of(slot))
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&design),
            ["1 pistol", "2 artifact gun", "3 bombs", "4 sticks"]
        );
        let mut a = design.clone();
        for name in ["sword", "shotgun", "laser", "revolver"] {
            a.take_found(preset(name));
        }
        let mut laser = preset("laser");
        laser.name = "laser 2".into();
        laser.set(WField::Slot, 3.0);
        a.take_found(laser);
        assert_eq!(
            names(&a),
            [
                "1 pistol",
                "2 artifact gun",
                "3 bombs",
                "3 laser 2",
                "4 sticks",
                "5 shotgun",
                "5 revolver",
                "9 laser",
                "0 sword"
            ]
        );
        let all = holdings(&a);
        let w = |n: &str| Holding::Weapon(n.into());
        let pistol = w("pistol");
        assert_eq!(next_holding(&all, &pistol, Some(3)), Some(Holding::Bombs));
        assert_eq!(
            next_holding(&all, &Holding::Bombs, Some(3)),
            Some(w("laser 2"))
        );
        assert_eq!(
            next_holding(&all, &w("laser 2"), Some(3)),
            Some(Holding::Bombs)
        );
        assert_eq!(next_holding(&all, &pistol, Some(4)), Some(Holding::Sticks));
        assert_eq!(
            next_holding(&all, &Holding::Sticks, Some(4)),
            Some(Holding::Sticks)
        );
        assert_eq!(next_holding(&all, &pistol, Some(10)), Some(w("sword")));
        assert_eq!(
            next_holding(&all, &w("shotgun"), Some(5)),
            Some(w("revolver"))
        );
        assert_eq!(next_holding(&all, &pistol, Some(7)), None);
        assert_eq!(next_holding(&all, &pistol, None), Some(w("artifact gun")));
        assert_eq!(
            next_holding(&all, &w("artifact gun"), None),
            Some(Holding::Bombs)
        );
        assert_eq!(
            next_holding(&all, &Holding::Sticks, None),
            Some(w("shotgun"))
        );
        assert_eq!(next_holding(&all, &w("sword"), None), Some(pistol));
        // What the hand holds by name.
        let mut gun = Gun {
            trigger: Trigger::default(),
            rounds: HashMap::new(),
            seen: Vec::new(),
            fresh: 0,
            recoil: 0.0,
            reload: None,
            flash: 0.0,
            streak: 0.0,
            started_empty: false,
            held: String::new(),
            model: None,
            muzzle: Vec3::ZERO,
            fx: Handle::default(),
            shots: 0,
            sparks: 0,
            projectiles: 0,
            rng: Rng(1),
            hand: Hand::Weapon,
        };
        assert_eq!(in_hand(&gun, &design), "pistol");
        gun.hand = Hand::Sticks;
        assert_eq!(in_hand(&gun, &design), "light sticks");
        gun.hand = Hand::Bombs;
        assert_eq!(in_hand(&gun, &design), "bombs");
    }

    /// A rocket starts at the eye when a wall stands between the eye and the muzzle or the aim is nearer
    /// than the muzzle, else at the muzzle.
    #[test]
    fn launch_never_starts_behind_a_wall() {
        let eye = Vec3::ZERO;
        let muzzle = Vec3::new(0.2, -0.2, -1.0);
        assert_eq!(launch_from(eye, muzzle, 50.0, false), muzzle);
        assert_eq!(launch_from(eye, muzzle, 50.0, true), eye);
        assert_eq!(launch_from(eye, muzzle, 0.6, false), eye);
    }

    /// Effect rays reach friends and pets without hurting them; a plain weapon passes friends unless
    /// friendly fire is on; a healing weapon only friends and pets.
    #[test]
    fn effect_rays_reach_friends() {
        let friend = Sided::new(Group::Creature, Side::Friend);
        let enemy = Sided::new(Group::Creature, Side::Enemy);
        let base = |e: Effect| {
            let mut w = WeaponDef::preset(crate::arsenal::PISTOL);
            w.effect = e;
            w
        };
        for e in [
            Effect::Enrage,
            Effect::Shrink,
            Effect::Grow,
            Effect::Push,
            Effect::Befriend,
        ] {
            assert!(targets(&base(e), Some(&friend), false, false), "{e:?}");
            assert!(targets(&base(e), None, true, false), "{e:?} pet");
        }
        assert!(!targets(&base(Effect::None), Some(&friend), false, false));
        assert!(targets(&base(Effect::None), Some(&friend), false, true));
        assert!(targets(&base(Effect::Heal), Some(&friend), false, false));
        assert!(!targets(&base(Effect::Heal), Some(&enemy), false, false));
        assert!(!harms(Some(&friend), false, false));
        assert!(!harms(None, true, true));
        assert!(harms(Some(&enemy), false, false));
    }
}
