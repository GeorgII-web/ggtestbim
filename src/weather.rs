//! The weather (`Weather` in `Tuning::weather`, the `weather` section of the game document): clear as
//! designed, rain, snow, a storm, fog, hail, smog or meteors, each with a strength 0-3. Fog and smog let
//! nothing fall: the view closes in (`Weather::sight`, the distance fog drawn by `fog`; rain, snow, hail and a
//! storm close it a little too); smog tints the sky and the fog a dirty brown, meteors a dull red
//! (`Weather::tint`, `daylight`). Hail falls as small fast ice cubes; under meteors glowing embers drift
//! down and every few seconds a meteor (`destruction::Havoc::meteor_at`, not the player's) strikes 20-90 m
//! from the player (`meteor_weather`, sooner the stronger). Falling particles live only near the camera: a
//! pool (`Pool`) of at most `CAP` thin unlit boxes, grown once as the weather asks for them and reused, never
//! spawned and despawned per particle. A particle is placed only where the sky above it is open (one
//! `Level::raycast` up) and its fall ends at the first surface on its straight path (one raycast along it, at
//! placement); nothing is cast for the living ones. They fall with the wind (`wind`, the clouds' too, stronger
//! in a storm). The day's light darkens by `Weather::gloom` (`daylight`), the clouds grey with it; a storm
//! flashes lightning at random times (`Flash`, a short ambient flash in `daylight`) with thunder after a delay
//! by its distance. `Shelter` says whether a roof is over the camera (the rain and wind loops of `sound`
//! play quieter under it).
//! The weather changes by itself (`change_weather`, `Knob::Weathers`, on as designed, never in a scripted
//! run): after a spell of `SPELL` s a random weather (`next_weather`: clear most often, rain, a storm, snow,
//! fog, hail, smog, now and then meteors),
//! the old one fading out over `TURN` s and the new one in; a weather the player sets (or a loaded game's)
//! holds for a whole spell.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::commands::agent_number;
use crate::game::{Parts, Report, Section, brief, object, plain};
use crate::level::{Level, Rng};
use crate::player::{Player, PlayerSet};
use crate::sound::{Sfx, SoundQueue};
use crate::tuning::{Knob, Tuning};

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Flash::default())
            .insert_resource(Shelter(false))
            .insert_resource(Pool::default())
            .add_systems(Startup, setup_weather)
            .add_systems(
                Update,
                (change_weather, fall, storm, meteor_weather, fog)
                    .chain()
                    .after(PlayerSet),
            );
    }
}

/// The most particles that ever live (rain at strength 3).
pub(crate) const CAP: usize = 500;
/// The wind as designed (m/s): the clouds drift with it, rain and snow are blown by it.
pub(crate) const WIND: Vec3 = Vec3::new(3.0, 0.0, 1.2);
/// How far around the camera particles are placed (m), and how far one may drift before it is taken back.
const RADIUS: f32 = 22.0;
const KEEP: f32 = 34.0;
/// Particles placed per frame at most (each costs two raycasts).
const PLACE_PER_FRAME: usize = 40;
/// Pool entities made per frame at most while the pool grows.
const GROW_PER_FRAME: usize = 100;

/// How long a weather lasts before it changes by itself (s, random in the range), and how long its strength
/// takes to fade out or in.
const SPELL: (f32, f32) = (180.0, 480.0);
const TURN: f32 = 20.0;

/// What falls from the sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Kind {
    #[default]
    Clear,
    Rain,
    Snow,
    Storm,
    Fog,
    Hail,
    Smog,
    Meteors,
}

impl Kind {
    #[cfg(test)]
    pub(crate) const ALL: [Kind; 8] = [
        Kind::Clear,
        Kind::Rain,
        Kind::Snow,
        Kind::Storm,
        Kind::Fog,
        Kind::Hail,
        Kind::Smog,
        Kind::Meteors,
    ];

    /// Its name in the document.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Clear => "clear",
            Kind::Rain => "rain",
            Kind::Snow => "snow",
            Kind::Storm => "storm",
            Kind::Fog => "fog",
            Kind::Hail => "hail",
            Kind::Smog => "smog",
            Kind::Meteors => "meteors",
        }
    }

    /// A kind from a word of the agent's (also "sunny", "rainy", "thunderstorm", "blizzard"...).
    pub(crate) fn from_word(word: &str) -> Option<Kind> {
        let w = word.trim().to_lowercase();
        Some(match w.as_str() {
            "clear" | "sunny" | "sun" | "none" | "fine" | "nice" | "dry" | "normal" | "natural" => {
                Kind::Clear
            }
            "rain" | "rainy" | "raining" | "drizzle" | "shower" | "showers" => Kind::Rain,
            "snow" | "snowy" | "snowing" | "snowfall" | "blizzard" => Kind::Snow,
            "storm" | "stormy" | "thunderstorm" | "thunder" | "lightning" => Kind::Storm,
            "fog" | "foggy" | "mist" | "misty" | "haze" | "hazy" => Kind::Fog,
            "hail" | "hailing" | "hailstorm" | "hailstones" | "sleet" => Kind::Hail,
            "smog" | "smoggy" | "pollution" | "polluted" => Kind::Smog,
            "meteors" | "meteor" | "meteor storm" | "meteor rain" | "falling stars" => {
                Kind::Meteors
            }
            _ => return None,
        })
    }
}

/// The weather: what falls and how strongly (0-3; 1 as designed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Weather {
    pub(crate) kind: Kind,
    pub(crate) strength: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Weather {
            kind: Kind::Clear,
            strength: 1.0,
        }
    }
}

/// The range of the strength.
pub(crate) const STRENGTH: (f32, f32) = (0.0, 3.0);

impl Weather {
    /// Something falls.
    pub(crate) fn active(&self) -> bool {
        self.kind != Kind::Clear && self.strength > 0.0
    }

    /// How many particles it wants alive: `CAP` at strength 3 (none in fog or smog, a third as many embers
    /// under meteors).
    pub(crate) fn particles(&self) -> usize {
        if !self.active() || matches!(self.kind, Kind::Fog | Kind::Smog) {
            return 0;
        }
        let share = if self.kind == Kind::Meteors { 0.3 } else { 1.0 };
        ((CAP as f32 * share * self.strength / STRENGTH.1).round() as usize).min(CAP)
    }

    /// The colour it tints the sky and the fog toward, and how far (smog a dirty brown, meteors a dull red).
    pub(crate) fn tint(&self) -> Option<(Vec3, f32)> {
        let s = self.strength.clamp(0.0, 2.0) / 2.0;
        match self.kind {
            Kind::Smog if self.active() => Some((Vec3::new(0.55, 0.45, 0.25), 0.35 + 0.4 * s)),
            Kind::Meteors if self.active() => Some((Vec3::new(0.6, 0.2, 0.1), 0.3 + 0.35 * s)),
            _ => None,
        }
    }

    /// How much it darkens the day's light (0 none, at most 0.85).
    pub(crate) fn gloom(&self) -> f32 {
        let per = match self.kind {
            Kind::Clear => 0.0,
            Kind::Rain => 0.18,
            Kind::Snow => 0.1,
            Kind::Storm => 0.26,
            Kind::Fog => 0.12,
            Kind::Hail => 0.2,
            Kind::Smog => 0.2,
            Kind::Meteors => 0.15,
        };
        (per * self.strength).min(0.85)
    }

    /// The share of the clear view distance left (1 clear; fog at strength 1 about 0.4, at 3 about 0.18).
    pub(crate) fn sight(&self) -> f32 {
        let per = match self.kind {
            Kind::Clear => 0.0,
            Kind::Rain => 0.15,
            Kind::Snow => 0.3,
            Kind::Storm => 0.2,
            Kind::Fog => 1.5,
            Kind::Hail => 0.2,
            Kind::Smog => 0.9,
            Kind::Meteors => 0.1,
        };
        1.0 / (1.0 + per * self.strength.max(0.0))
    }

    /// In words, for the watch ("it is raining hard").
    pub(crate) fn words(&self) -> String {
        let s = self.strength;
        if self.kind == Kind::Clear {
            return "the weather is clear".into();
        }
        if s <= 0.0 {
            return format!("the {} is at zero strength", self.kind.name());
        }
        let step = if s < 0.7 {
            0
        } else if s < 1.6 {
            1
        } else if s < 2.4 {
            2
        } else {
            3
        };
        let adverb = |words: [&'static str; 4]| words[step];
        // A strength between the steps of the words is said as a number ("heavier": 1.5).
        let exact = if [0.5, 1.0, 2.0, 2.5, 3.0]
            .iter()
            .any(|x: &f32| (x - s).abs() < 0.01)
        {
            String::new()
        } else {
            format!(", at {} times normal strength", (s * 100.0).round() / 100.0)
        };
        let said = match self.kind {
            Kind::Rain => format!(
                "it is raining{}",
                adverb([" lightly", "", " hard", " very hard"])
            ),
            Kind::Snow => format!(
                "it is snowing{}",
                adverb([" lightly", "", " heavily", " very heavily"])
            ),
            Kind::Fog => adverb([
                "it is misty",
                "it is foggy",
                "a thick fog lies",
                "a dense fog lies",
            ])
            .into(),
            Kind::Hail => format!(
                "it is hailing{}",
                adverb([" lightly", "", " hard", " very hard"])
            ),
            Kind::Smog => adverb([
                "a light smog hangs over the city",
                "smog hangs over the city",
                "a thick smog hangs over the city",
                "a choking smog hangs over the city",
            ])
            .into(),
            Kind::Meteors => adverb([
                "a meteor falls now and then",
                "meteors are falling",
                "many meteors are falling",
                "a meteor storm is raging",
            ])
            .into(),
            _ => adverb([
                "a light storm is blowing",
                "a storm is raging",
                "a heavy storm is raging",
                "a violent storm is raging",
            ])
            .into(),
        };
        said + &exact
    }
}

/// The wind now: the designed wind times the wind setting, stronger in a storm.
pub(crate) fn wind(t: &Tuning) -> Vec3 {
    let storm = if t.weather.kind == Kind::Storm {
        1.0 + 0.8 * t.weather.strength
    } else {
        1.0
    };
    WIND * t.get(Knob::Wind) * storm
}

/// A random weather: clear 40 % of the time, else rain 18 %, a storm 12 %, snow 9 %, fog 7 %, hail 6 %,
/// smog 5 % or meteors 3 %, of a random strength (a storm at least 1, meteors at most 2); never `now`'s kind
/// again unless it is clear.
pub(crate) fn next_weather(now: Kind, rng: &mut Rng) -> Weather {
    const ODDS: [(f32, Kind); 8] = [
        (0.40, Kind::Clear),
        (0.58, Kind::Rain),
        (0.70, Kind::Storm),
        (0.79, Kind::Snow),
        (0.86, Kind::Fog),
        (0.92, Kind::Hail),
        (0.97, Kind::Smog),
        (1.01, Kind::Meteors),
    ];
    loop {
        let roll = rng.unit();
        let kind = ODDS
            .iter()
            .find(|o| roll < o.0)
            .map_or(Kind::Clear, |o| o.1);
        if kind == now && kind != Kind::Clear {
            continue;
        }
        let strength = match kind {
            Kind::Clear => 1.0,
            Kind::Storm => rng.range(1.0, 3.0),
            Kind::Meteors => rng.range(0.5, 2.0),
            _ => rng.range(0.5, 2.5),
        };
        return Weather { kind, strength };
    }
}

/// One step of a change from `now` toward `goal` over `dt` s: the strength fades out (to 0 over `TURN` s
/// from the top) before the kind changes, then in.
pub(crate) fn toward(now: Weather, goal: Weather, dt: f32) -> Weather {
    let rate = STRENGTH.1 / TURN * dt;
    if now.kind == goal.kind || !now.active() {
        let strength = if now.kind == goal.kind {
            now.strength
        } else {
            0.0
        };
        let s = if strength < goal.strength {
            (strength + rate).min(goal.strength)
        } else {
            (strength - rate).max(goal.strength)
        };
        return Weather {
            kind: goal.kind,
            strength: s,
        };
    }
    Weather {
        kind: now.kind,
        strength: (now.strength - rate).max(0.0),
    }
}

/// The weather's own changes: what it is heading for, the seconds until the next change, the weather it
/// wrote last (anything else was set by the player and holds for a spell).
#[derive(Default)]
struct Spell {
    goal: Option<Weather>,
    left: f32,
    wrote: Option<Weather>,
    rng: Option<Rng>,
}

/// Changes the weather by itself (`Knob::Weathers`): a random one after every spell, faded in.
fn change_weather(time: Res<Time>, mut tuning: ResMut<Tuning>, mut spell: Local<Spell>) {
    if crate::script::on() || !tuning.on(Knob::Weathers) {
        spell.goal = None;
        spell.wrote = None;
        return;
    }
    let dt = time.delta_secs();
    let spell = &mut *spell;
    let rng = spell.rng.get_or_insert_with(|| {
        Rng(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(7, |d| d.as_nanos() as u64))
    });
    let now = tuning.weather;
    if spell.wrote != Some(now) {
        // The player's (or a loaded game's) weather, or the first frame: it holds for a whole spell.
        spell.goal = None;
        spell.left = rng.range(SPELL.0, SPELL.1);
        spell.wrote = Some(now);
        return;
    }
    spell.left -= dt;
    if spell.left <= 0.0 && spell.goal.is_none() {
        spell.goal = Some(next_weather(now.kind, rng));
        spell.left = rng.range(SPELL.0, SPELL.1);
    }
    if let Some(goal) = spell.goal {
        let next = toward(now, goal, dt);
        if next == goal {
            spell.goal = None;
        }
        if next != now {
            tuning.bypass_change_detection().weather = next;
        }
        spell.wrote = Some(next);
    }
}

/// A lightning flash now (1 at the strike, fading in a fraction of a second); `daylight` brightens the
/// ambient light and the sky by it.
#[derive(Resource, Default)]
pub(crate) struct Flash(pub(crate) f32);

/// A roof (any box) is within 40 m above the camera, looked up twice a second.
#[derive(Resource)]
pub(crate) struct Shelter(pub(crate) bool);

/// A falling particle's entity (its state is in `Pool`).
#[derive(Component)]
struct Drop;

/// One particle of the pool: its entity, where it is, how it falls, seconds until it hits a surface, alive.
#[derive(Clone, Copy)]
struct Particle {
    entity: Entity,
    pos: Vec3,
    vel: Vec3,
    left: f32,
    live: bool,
}

/// The particles: grown up to what the weather wants, never above `CAP`, never shrunk (unused ones hide).
#[derive(Resource, Default)]
pub(crate) struct Pool {
    items: Vec<Particle>,
    /// The kind the pool's meshes are drawn as now.
    look: Kind,
    /// The next item to try when placing.
    cursor: usize,
    /// Seconds until the shelter is looked up again.
    shelter_in: f32,
}

impl Pool {
    /// Grows the pool toward `want` (at most `CAP`, at most `per_frame` this time) with entities from `make`;
    /// how many were made.
    fn grow(&mut self, want: usize, per_frame: usize, mut make: impl FnMut() -> Entity) -> usize {
        let goal = want.min(CAP);
        let mut made = 0;
        while self.items.len() < goal && made < per_frame {
            self.items.push(Particle {
                entity: make(),
                pos: Vec3::ZERO,
                vel: Vec3::ZERO,
                left: 0.0,
                live: false,
            });
            made += 1;
        }
        made
    }

    /// The particles alive now.
    pub(crate) fn alive(&self) -> usize {
        self.items.iter().filter(|p| p.live).count()
    }
}

#[derive(Resource)]
struct WeatherAssets {
    streak: Handle<Mesh>,
    flake: Handle<Mesh>,
    stone: Handle<Mesh>,
    rain: Handle<StandardMaterial>,
    snow: Handle<StandardMaterial>,
    ice: Handle<StandardMaterial>,
    ember: Handle<StandardMaterial>,
}

fn setup_weather(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(WeatherAssets {
        streak: meshes.add(Cuboid::new(0.012, 0.55, 0.012)),
        flake: meshes.add(Cuboid::new(0.06, 0.06, 0.06)),
        stone: meshes.add(Cuboid::new(0.07, 0.11, 0.07)),
        ice: materials.add(StandardMaterial {
            base_color: Color::srgb(0.82, 0.88, 0.95),
            unlit: true,
            ..default()
        }),
        ember: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.5, 0.15),
            emissive: LinearRgba::rgb(6.0, 1.8, 0.3),
            unlit: true,
            ..default()
        }),
        rain: materials.add(StandardMaterial {
            base_color: Color::srgb(0.62, 0.68, 0.78),
            unlit: true,
            ..default()
        }),
        snow: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.96, 1.0),
            unlit: true,
            ..default()
        }),
    });
}

/// The distance fog as designed (m) and as the fog setting and the weather make it: the weather closes it in.
const FOG: (f32, f32) = (45.0, 115.0);

/// The distance fog: the designed one times the fog setting (`Knob::Fog`) and the weather's `sight`.
fn fog(tuning: Res<Tuning>, mut fog: Query<&mut DistanceFog, With<Player>>) {
    let k = tuning.get(Knob::Fog) * tuning.weather.sight();
    let want = FogFalloff::Linear {
        start: FOG.0 * k,
        end: FOG.1 * k,
    };
    for mut f in &mut fog {
        if !matches!(f.falloff, FogFalloff::Linear { start, end } if (start - FOG.0 * k).abs() < 0.01 && (end - FOG.1 * k).abs() < 0.01)
        {
            f.falloff = want.clone();
        }
    }
}

/// How a kind's particles fall: speed down (m/s) and how much of the wind they take.
fn fall_of(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Snow => (1.4, 0.6),
        Kind::Storm => (15.0, 0.45),
        Kind::Hail => (20.0, 0.15),
        Kind::Meteors => (2.0, 0.8),
        _ => (12.0, 0.35),
    }
}

/// How a kind's particles are drawn: rain and storm as streaks (`Rain`), snow as flakes, hail as stones,
/// meteors as embers.
fn look_of(kind: Kind) -> Kind {
    match kind {
        Kind::Snow | Kind::Hail | Kind::Meteors => kind,
        _ => Kind::Rain,
    }
}

/// Moves the living particles, takes back those that hit their surface or drifted away, places new ones
/// where the sky is open, and looks up the shelter twice a second.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fall(
    mut commands: Commands,
    time: Res<Time>,
    tuning: Res<Tuning>,
    level: Res<Level>,
    assets: Res<WeatherAssets>,
    camera: Single<&Transform, (With<Player>, Without<Drop>)>,
    mut pool: ResMut<Pool>,
    mut shelter: ResMut<Shelter>,
    mut drops: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        With<Drop>,
    >,
    mut rng: Local<Option<Rng>>,
) {
    let dt = time.delta_secs().min(0.1);
    let eye = camera.translation;
    let pool = &mut *pool;
    pool.shelter_in -= dt;
    if pool.shelter_in <= 0.0 {
        pool.shelter_in = 0.5;
        let covered = level.raycast(eye, Vec3::Y, 40.0).is_some();
        if shelter.0 != covered {
            shelter.0 = covered;
        }
    }
    let weather = tuning.weather;
    let want = weather.particles();
    if want == 0 && pool.items.iter().all(|p| !p.live) {
        return;
    }
    let rng = rng.get_or_insert(Rng(0x5EA7_4E12));
    // The pool's meshes change only with the look (`look_of`).
    let look = look_of(weather.kind);
    let (mesh, mat) = match look {
        Kind::Snow => (&assets.flake, &assets.snow),
        Kind::Hail => (&assets.stone, &assets.ice),
        Kind::Meteors => (&assets.stone, &assets.ember),
        _ => (&assets.streak, &assets.rain),
    };
    // Flakes and embers drift slowly and sway; the rest fall from higher up.
    let drifts = matches!(look, Kind::Snow | Kind::Meteors);
    if pool.look != look {
        pool.look = look;
        for p in &pool.items {
            if let Ok((_, _, mut m, mut mt)) = drops.get_mut(p.entity) {
                m.0 = mesh.clone();
                mt.0 = mat.clone();
            }
        }
    }
    pool.grow(want, GROW_PER_FRAME, || {
        commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                Drop,
            ))
            .id()
    });

    // The living: fall, end at their surface, go when they drifted off or are too many.
    let t = time.elapsed_secs();
    let mut alive = 0;
    for (i, p) in pool.items.iter_mut().enumerate() {
        if !p.live {
            continue;
        }
        p.left -= dt;
        p.pos += p.vel * dt;
        if drifts {
            p.pos.x += (t * 1.3 + i as f32).sin() * 0.25 * dt;
        }
        let far = Vec2::new(p.pos.x - eye.x, p.pos.z - eye.z).length() > KEEP;
        if p.left <= 0.0 || far || alive >= want {
            p.live = false;
            if let Ok((_, mut v, _, _)) = drops.get_mut(p.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        alive += 1;
        if let Ok((mut tf, _, _, _)) = drops.get_mut(p.entity) {
            tf.translation = p.pos;
        }
    }

    // New ones where the sky is open above, up to what the weather wants.
    let (speed, carried) = fall_of(weather.kind);
    let vel = wind(&tuning) * carried - Vec3::Y * speed;
    let dir = vel.normalize();
    let (low, high, radius) = if drifts {
        (1.0, 9.0, RADIUS * 0.7)
    } else {
        (3.0, 16.0, RADIUS)
    };
    let n = pool.items.len();
    let mut tries = (want.saturating_sub(alive)).min(PLACE_PER_FRAME);
    let mut scanned = 0;
    while tries > 0 && scanned < n {
        let i = pool.cursor % n;
        pool.cursor = (pool.cursor + 1) % n;
        scanned += 1;
        if pool.items[i].live {
            continue;
        }
        tries -= 1;
        let a = rng.unit() * std::f32::consts::TAU;
        let r = radius * rng.unit().sqrt();
        let pos = eye + Vec3::new(a.cos() * r, rng.range(low, high), a.sin() * r);
        if level.raycast(pos, Vec3::Y, 120.0).is_some() {
            continue;
        }
        let reach = 80.0;
        let left = level.raycast(pos, dir, reach).map_or(reach, |(d, _)| d) / vel.length();
        let p = &mut pool.items[i];
        *p = Particle {
            entity: p.entity,
            pos,
            vel,
            left,
            live: true,
        };
        if let Ok((mut tf, mut v, _, _)) = drops.get_mut(p.entity) {
            tf.translation = pos;
            tf.rotation = Quat::from_rotation_arc(Vec3::NEG_Y, dir);
            *v = Visibility::Inherited;
        }
    }
}

/// How loud the nearest thunder plays (a far one down to 15 % of it).
const THUNDER: f32 = 0.45;

/// Lightning in a storm: every 4-14 s (sooner the stronger it is) a flash, and the thunder after the time
/// the sound takes from its distance (300-3000 m), louder when near.
fn storm(
    time: Res<Time>,
    tuning: Res<Tuning>,
    mut flash: ResMut<Flash>,
    mut sound: ResMut<SoundQueue>,
    mut next: Local<f32>,
    mut thunder: Local<Vec<(f32, f32)>>,
    mut rng: Local<Option<Rng>>,
) {
    let dt = time.delta_secs();
    if flash.0 > 0.0 {
        flash.0 = (flash.0 - dt * 4.0).max(0.0);
    }
    for t in thunder.iter_mut() {
        t.0 -= dt;
        if t.0 <= 0.0 {
            sound.play(Sfx::Thunder, None, t.1);
        }
    }
    thunder.retain(|t| t.0 > 0.0);
    let w = tuning.weather;
    if w.kind != Kind::Storm || w.strength <= 0.0 {
        *next = 2.0;
        return;
    }
    let rng = rng.get_or_insert(Rng(0x0007_4E11_DE12));
    *next -= dt;
    if *next <= 0.0 {
        *next = rng.range(4.0, 14.0) / w.strength.max(0.3);
        let dist = rng.range(300.0, 3000.0);
        flash.0 = 1.0 - dist / 4000.0;
        thunder.push((dist / 343.0, THUNDER * (1.0 - dist / 3500.0).max(0.15)));
    }
}

/// Meteors as weather: every 3-9 s (divided by the strength) one strikes 20-90 m from the player in any
/// direction (`Havoc::meteor_at`, a blast not counted as the player's).
fn meteor_weather(
    time: Res<Time>,
    tuning: Res<Tuning>,
    player: Single<&Player>,
    mut havoc: ResMut<crate::destruction::Havoc>,
    mut next: Local<f32>,
    mut rng: Local<Option<Rng>>,
) {
    let w = tuning.weather;
    if w.kind != Kind::Meteors || !w.active() {
        *next = 3.0;
        return;
    }
    let rng = rng.get_or_insert(Rng(0x3E7E_0125));
    *next -= time.delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = rng.range(3.0, 9.0) / w.strength.max(0.3);
    havoc.meteor_at(meteor_place(player.feet(), rng), false);
}

/// Where a meteor of the weather strikes: 20-90 m from the feet in a random direction, at their height (it
/// falls on whatever is there).
pub(crate) fn meteor_place(feet: Vec3, rng: &mut Rng) -> Vec3 {
    let a = rng.range(0.0, std::f32::consts::TAU);
    let d = rng.range(20.0, 90.0);
    feet + Vec3::new(a.cos() * d, 0.0, a.sin() * d)
}

/// `weather`: `kind` (clear, rain, snow, storm, fog, hail, smog, meteors) and `strength` (0-3, 1 as designed); a patch may be a kind
/// alone ("rain").
pub(crate) struct WeatherSection;

impl Section for WeatherSection {
    fn key(&self) -> &'static str {
        "weather"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let w = p.tuning.weather;
        let mut map = Map::new();
        if full || w.kind != Kind::Clear {
            map.insert("kind".into(), w.kind.name().into());
        }
        if full || w.strength != Weather::default().strength {
            map.insert("strength".into(), crate::game::num(w.strength));
        }
        object(map, full)
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let before = p.tuning.weather;
        let w = &mut p.tuning.weather;
        let (kind, strength) = match v {
            Value::String(_) => (Some(v), None),
            Value::Object(map) => {
                for key in map.keys() {
                    if !["kind", "type", "strength", "intensity"].contains(&key.as_str()) {
                        report.skipped.push(format!("unknown weather field {key}"));
                    }
                }
                (
                    map.get("kind").or_else(|| map.get("type")),
                    map.get("strength").or_else(|| map.get("intensity")),
                )
            }
            _ => {
                report
                    .skipped
                    .push(format!("weather: {} is not a kind of weather", brief(v)));
                return;
            }
        };
        if let Some(k) = kind {
            match k.as_str().and_then(Kind::from_word) {
                Some(k) => w.kind = k,
                None => report.skipped.push(format!(
                    "weather kind: {} is not clear, rain, snow or storm",
                    brief(k)
                )),
            }
        }
        let mut limit = "";
        if let Some(s) = strength {
            match agent_number(s) {
                Some(n) if n > STRENGTH.1 => {
                    (w.strength, limit) = (STRENGTH.1, " (the strongest it goes)")
                }
                Some(n) if n < STRENGTH.0 => {
                    (w.strength, limit) = (STRENGTH.0, " (the weakest it goes)")
                }
                Some(n) => w.strength = n,
                None => report
                    .skipped
                    .push(format!("weather strength: {} is not a number", brief(s))),
            }
        }
        if *w != before {
            report.changed.push(format!("{}{limit}", w.words()));
        } else if !limit.is_empty() {
            report.skipped.push(format!(
                "the weather's strength is already at its limit of {}",
                plain(w.strength)
            ));
        } else if kind.is_some() || strength.is_some() {
            report.same += 1;
        }
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.weather = Weather::default();
    }

    /// Only for a wish about the rest of the world (`tuning::about_world`).
    fn schema(&self, p: &Parts, line: &str) -> String {
        if !crate::tuning::about_world(line) {
            return String::new();
        }
        let w = p.tuning.weather;
        format!(
            "Weather now, under \"weather\": kind = {} (clear, rain, snow, storm, fog, hail, smog or meteors: \
             a storm has lightning and strong wind, meteors strike around the player and break buildings), \
             strength = {} (0 to 3, normal 1). Example: {{\"weather\": {{\"kind\": \"rain\", \
             \"strength\": 2}}}}\n",
            w.kind.name(),
            plain(w.strength)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Design, apply, document};
    use serde_json::json;

    /// The pool never grows above `CAP`, whatever is asked, and grows only as fast as allowed.
    #[test]
    fn pool_keeps_its_cap() {
        let mut pool = Pool::default();
        let mut n = 0u32;
        let mut make = || {
            n += 1;
            Entity::from_raw_u32(n).expect("entity")
        };
        assert_eq!(pool.grow(10_000, 100, &mut make), 100);
        for _ in 0..20 {
            pool.grow(10_000, 100, &mut make);
        }
        assert_eq!(pool.items.len(), CAP);
        assert_eq!(pool.grow(CAP + 1, 100, &mut make), 0);
        assert_eq!(pool.alive(), 0);
        // The strongest weather wants the cap, never more; clear weather none.
        for kind in Kind::ALL {
            let w = Weather {
                kind,
                strength: 3.0,
            };
            assert!(w.particles() <= CAP);
            assert_eq!(
                w.particles() == 0,
                matches!(kind, Kind::Clear | Kind::Fog | Kind::Smog)
            );
        }
        assert_eq!(
            Weather {
                kind: Kind::Rain,
                strength: 3.0
            }
            .particles(),
            CAP
        );
    }

    /// The weather comes back from the document (saved and full), a kind alone patches, strength is kept
    /// in 0-3 and said so, words and gloom follow kind and strength, the design writes nothing.
    #[test]
    fn weather_round_trip() {
        let mut d = Design::default();
        assert_eq!(document(&d.parts(), false), json!({"version": 1}));
        let report = apply(&json!({"weather": "rain"}), &mut d.parts());
        assert_eq!(report.changed, vec!["it is raining".to_string()]);
        let report = apply(
            &json!({"weather": {"kind": "thunderstorm", "strength": 9}}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            vec!["a violent storm is raging (the strongest it goes)".to_string()]
        );
        assert_eq!(d.tuning.weather.strength, 3.0);
        for full in [false, true] {
            let doc = document(&d.parts(), full);
            let mut e = Design::default();
            apply(&doc, &mut e.parts());
            assert_eq!(e.tuning.weather, d.tuning.weather, "full {full}");
        }
        assert_eq!(
            document(&d.parts(), false)["weather"],
            json!({"kind": "storm", "strength": 3})
        );
        let report = apply(&json!({"weather": {"kind": "lava rain"}}), &mut d.parts());
        assert_eq!(report.skipped.len(), 1, "{report:?}");
        let report = apply(
            &json!({"weather": {"kind": "snow", "strength": 0.5}}),
            &mut d.parts(),
        );
        assert_eq!(report.changed, vec!["it is snowing lightly".to_string()]);
        // A strength between the words' steps is said as a number.
        let report = apply(&json!({"weather": {"strength": 1.5}}), &mut d.parts());
        assert_eq!(
            report.changed,
            vec!["it is snowing, at 1.5 times normal strength".to_string()]
        );
        assert!(d.tuning.weather.gloom() > 0.0);
        apply(
            &json!({"weather": {"kind": "clear", "strength": 1}}),
            &mut d.parts(),
        );
        assert_eq!(d.tuning.weather.gloom(), 0.0);
        assert_eq!(document(&d.parts(), false), json!({"version": 1}));
        assert_eq!(Kind::from_word("Sunny"), Some(Kind::Clear));
        assert_eq!(Kind::from_word("blizzard"), Some(Kind::Snow));
        let storm = Weather {
            kind: Kind::Storm,
            strength: 3.0,
        };
        assert!(storm.gloom() <= 0.85 && storm.gloom() > 0.5);
    }

    /// The wind follows its setting and blows harder in a storm.
    #[test]
    fn wind_follows_settings() {
        let mut t = Tuning::default();
        assert_eq!(wind(&t), WIND);
        t.set(Knob::Wind, 0.0);
        assert_eq!(wind(&t), Vec3::ZERO);
        t.set(Knob::Wind, 2.0);
        t.weather = Weather {
            kind: Kind::Storm,
            strength: 2.0,
        };
        assert!(wind(&t).length() > WIND.length() * 2.0 * 2.0);
    }

    /// The weather changes by itself to another random one, faded: the old one fades out, then the new one
    /// fades in; never the same rain, snow or storm again.
    /// Hail, smog and meteors: their words, names and sentences; smog and meteors tint the sky (smog more,
    /// stronger the thicker), the others do not; smog closes the view in, meteors strike 20-90 m away.
    #[test]
    fn hail_smog_and_meteors() {
        for (word, kind) in [
            ("hailstorm", Kind::Hail),
            ("smoggy", Kind::Smog),
            ("meteor storm", Kind::Meteors),
        ] {
            assert_eq!(Kind::from_word(word), Some(kind));
            assert_eq!(Kind::from_word(kind.name()), Some(kind));
        }
        let w = |kind, strength| Weather { kind, strength };
        assert_eq!(w(Kind::Hail, 2.0).words(), "it is hailing hard");
        assert_eq!(w(Kind::Smog, 1.0).words(), "smog hangs over the city");
        assert_eq!(w(Kind::Meteors, 3.0).words(), "a meteor storm is raging");
        let (_, thin) = w(Kind::Smog, 0.5).tint().unwrap();
        let (_, thick) = w(Kind::Smog, 2.0).tint().unwrap();
        assert!(thick > thin && thick > w(Kind::Meteors, 2.0).tint().unwrap().1);
        for kind in [Kind::Clear, Kind::Rain, Kind::Fog, Kind::Hail] {
            assert!(w(kind, 2.0).tint().is_none(), "{kind:?}");
        }
        assert!(w(Kind::Smog, 0.0).tint().is_none());
        assert!(w(Kind::Smog, 1.0).sight() < w(Kind::Rain, 1.0).sight());
        assert!(w(Kind::Smog, 1.0).sight() > w(Kind::Fog, 1.0).sight());
        let feet = Vec3::new(10.0, 2.0, -5.0);
        let mut rng = Rng(4);
        for _ in 0..200 {
            let at = meteor_place(feet, &mut rng);
            let d = at.distance(feet);
            assert!((20.0..=90.0).contains(&d) && at.y == feet.y, "{at}");
        }
    }

    #[test]
    fn weather_changes_by_itself() {
        let mut rng = Rng(3);
        let mut kinds = std::collections::HashSet::new();
        for _ in 0..1000 {
            let now = Kind::ALL[rng.below(Kind::ALL.len() as u32) as usize];
            let w = next_weather(now, &mut rng);
            assert!(w.kind == Kind::Clear || w.kind != now, "{now:?} again");
            assert!((STRENGTH.0..=STRENGTH.1).contains(&w.strength), "{w:?}");
            assert!(w.kind != Kind::Storm || w.strength >= 1.0, "{w:?}");
            assert!(w.kind != Kind::Meteors || w.strength <= 2.0, "{w:?}");
            kinds.insert(w.kind.name());
        }
        assert_eq!(kinds.len(), Kind::ALL.len(), "every kind comes");
        let rain = Weather {
            kind: Kind::Rain,
            strength: 2.0,
        };
        let snow = Weather {
            kind: Kind::Snow,
            strength: 1.0,
        };
        let mut w = rain;
        let mut seen_zero = false;
        for _ in 0..(3.0 * TURN / 0.1) as usize {
            let next = toward(w, snow, 0.1);
            assert!(
                next.kind == w.kind || !w.active(),
                "a kind changes only when faded out"
            );
            seen_zero |= next.strength == 0.0;
            w = next;
        }
        assert!(seen_zero);
        assert_eq!(w, snow);
        assert_eq!(toward(snow, snow, 0.1), snow);
    }
}
