//! Scripted game runs: `ggtestbim.exe --script <file>` plays a script in the real game with nobody at the
//! keyboard, the way every feature is proved end to end. The run does not disturb a person working on the
//! same desktop: the window is hidden (it still updates and renders, `window`), the mouse is never grabbed,
//! sound is off (global volume 0, no voice), and the AI is off (no proxy call, no download, no speech
//! recognition). The world seed is fixed (`SEED`; `--seed <n>` picks another, also without a script), the day
//! starts at noon, and the saved games live in a folder of the run's own, emptied at its start. Creatures
//! and other players behave as always.
//!
//! One line is one step. A line starting with `#` is a comment (copied to the log). A line the game does
//! not understand is a FAIL, so a typo cannot pass.
//!
//! | Line | Does |
//! |---|---|
//! | `say <text>` | the text as typed into the watch's text line and sent (rules, agent decision, `carry_out`); the watch's answer goes to the log |
//! | `agent <json>` | the JSON object as the AI agent's answer to the last `say` (`agent_reply`, `carry_out`) |
//! | `prompt <text>` | writes the agent prompt for this wish to the log (no AI call) |
//! | `wait <seconds>` | lets the game run |
//! | `expect <text>` | the watch's message, or its answer to the last `say` / `agent`, contains the text (any case) |
//! | `expect-doc <json pointer> <json value>` | the full game document (with its `name`) has this value there; numbers may differ by a thousandth; a bare word is a string |
//! | `expect-count <what> <op> <n>` | a count in the world (`COUNTERS`; `buildings` in the loaded chunks, `style:ruin` and `roof:spire` those of a style or roof, `trees`, `rebuilds` how often a change of the city's settings or form rebuilt the loaded world; `kind:spider` the living creatures of that kind (dashes for spaces: `kind:robot-ant`), `kind` the kinds that live, `kinds` the kinds the game has, `bodies` the dead creatures still lying; `aloft` the flying creatures in the air now, `perched` the flyers resting on a rooftop (over 3 m up); `enemies`, `neutrals`, `friends` every living creature and other player of that side, pets as friends, and `friends:bear`, `enemies:creatures`, `neutrals:players` those of a kind or group; `near:friends` those of a side and `near:bear` those of a kind within 15 m of the player, pets left out; `parts` the parts of the loaded chunks (`boxes` their collision boxes), `falling` the bodies falling now, `rubble` the parts that landed, `carves` how many carves there were, `cracks` how often a tipping building cracked in two, `crushes` how often one crushed a building it leaned on, `blasted-bodies` how often a blast cut a falling body, `flying-pieces` the broken-off pieces flying now, `top:<x>:<z>` the height of the highest standing part over that place in cm; `debris` the debris pieces alive (dust too), `blasts` how many blasts went off; `meteors` the meteors in the air, `demolitions` the blasts and demolitions the player's wishes still have to start, `standing` the buildings of the loaded chunks that still stand; `health` the player's health; `fps` the frames of the last second; `height` the player's feet above 0 in whole metres; `covered` 1 when a floor or roof is above the player's head; `weapons` the weapons carried, `equipped:<name>` 1 when that weapon is in hand (dashes for spaces: `equipped:friend-ray`; `equipped:bombs` and `equipped:light-sticks` while those are), `rounds` the rounds in its magazine, `shots` the shots fired since the start, `projectiles` those in flight; `size:spider` the mean own size of the living spiders in percent (75 to 115 as they come, changed by the shrink and growth rays); `clouds` the clouds; `particles` the weather's living particles; `weather:rain` 1 while that weather (clear, rain, snow, storm) falls; `area:desert` 1 while the player is in a district of that kind (city, downtown, forest, suburbs, desert, winter, craters, autumn, hills); `fov` the camera's field of view in whole degrees; `help` 1 while the help window is open; `supplies` the supplies lying around (`supplies:health`, `supplies:ammo`, `supplies:jetpack`, `supplies:god` those of a kind); `boosts:jetpack` and `boosts:god` 1 while the player has a jetpack's or god mode's time left; `scope` the optic's modules (`scope:night`, `scope:heat`, `scope:xray`, `scope:readout` 1 when it has that one), `vision:heat` 1 while that view is on screen (plain, night, heat, x-ray), `scope-marks` the heat or x-ray boxes on bodies, `readout` 1 while the readout shows a body; `away` the creatures and other players left far behind and remembered (`away:creatures`, `away:players` those of a group); `temper` the heat of the friend most fed up with the player's hits in hundredths (friendly fire; 100 turns it; `temper:creatures` the packs, `temper:players` the other players); `tactics:avoiding` the other players that avoid the fight they see, `tactics:ducking` those running into cover after a hit, `tactics:ducked` how often one did since the start, `tactics:dodged` how often one got off the player's line of aim, `tactics:regrouping` those falling back with their band to regroup, `tactics:healing` the medics healing now, `tactics:peeking` those fighting from a post behind cover (out only to shoot), `tactics:posts` how many posts they took since the start, `tactics:fighting` those with a foe in sight, `tactics:open` those fighting from a place with the lower body in the target's sight, `tactics:crowded` the pairs of fighting players of one side closer than 2.5 m, `tactics:sidearm` the sidearm shots of snipers with a foe close since the start, `role:tank` the other players of a role (soldier, tank, medic, sniper, scout), `armed` those firing a weapon of their own (not the sidearm), `callouts` how many shouts of the other players were said since the start (`callout:surrender` those of a call: spotted, sighting, surrender, reloading, dry, hit, medic, healing, man-down, regroup, aimed, dont-shoot, coming, check-fire, traitor), `tactics:angry` the enemies angry at the player, `tactics:demolished` how many buildings enemy squads brought down since the start; `coach:<doctrine|style>` 1 while the enemies' coach (`coach`) has that doctrine (surround, siege, ambush, flank, cutoff, swarm) or reads that play style (balanced, hider, rusher, sniper, runner, weak), `coach:ai` 1 while the AI's choice holds, `coach:reviews` the AI's answered reviews; `size` alone the player's eye height in cm, `health-max` the player's full health, `flying` 1 while flying; `lives` the lives left (0 when endless), `progress` the goal's count, `won` and `lost` the rounds won and lost, `round` the rounds started; `sticks` the light sticks; `loot` the weapons lying in the streets; `biting` the creatures in a bite's lunge now; `hanging` the weapons, supplies, artifacts, creatures and other players (alive or dead, not those holding on) with nothing standing under them within 1.5 m) against a number; op is one of `=` `<` `>` `<=` `>=` |
//! | `expect-title <text>` | the watch's title line is exactly this |
//! | `expect-pos <x> <y> <z> [<m>]` | the player's feet are within this many meters of the place (2 without a number) |
//! | `dump` / `dump full` | the game document (what differs from the design, or everything), the counts and the player into the log |
//! | `dump buildings` | the standing buildings of the loaded chunks into the log: block corner, the bounds of what stands on it, its top (to place a script's scenes) |
//! | `tp <x> <y> <z>` | puts the player's feet there |
//! | `tp-to style:<name>` / `tp-to roof:<name> [top \| view \| above]` | to the nearest loaded building of that style or roof: on its ground floor, 1.3 m from its south-east corner, looking across it (north-west); `top`: 80 m above its middle, to fall onto it; `view`: 9 m above the street crossing at the corner, looking at it; `above`: 30 m above that crossing, looking down at its roof |
//! | `tp-to rival` / `tp-to loot` / `tp-to supply` | above and off the nearest living other player, weapon lying in the street or supply (farther and higher the bigger it is), looking at it; the log says where it was; none there fails; `tp-to loot on` / `tp-to supply on` puts the feet where the weapon or supply lies (it is taken) |
//! | `look <heading> <pitch>` | turns the view: degrees as the compass shows them (0 north, 90 east), pitch up positive |
//! | `look-at <kind>` | turns the view at the middle of the nearest living creature of that kind (dashes for spaces: `look-at robot-ant`; `look-at player` the nearest other player); none fails |
//! | `key <KeyCode> [<seconds>]` | presses a key (`KEYS`: `KeyN`, `Digit2`, `Space` ...) for one frame, or holds it that long |
//! | `click` | a left click: one trigger pull of the weapon in hand (a burst fires all its shots) |
//! | `rclick` | a right click: the optic up or down |
//! | `hold <seconds>` | holds the left button that long (automatic weapons, beams) |
//! | `press` / `release` | presses the left button and keeps it down until `release` (a `shot` between sees a beam or a weapon firing) |
//! | `carve <x> <y> <z> <radius>` | cuts a blocky ball out of the world there (`Level::carve_ball`), as a blast will; the volume cut away goes to the log |
//! | `blast <x> <y> <z> <radius>` | a blast there as the player's bomb (`destruction::Blasts`, power 1; the radius is cut to 30 m): a hole, debris, damage and push |
//! | `drop <x> <y> <z>` | lays a weapon, a health box, an ammo box and an artifact 1 m round that place on a floor, as a fallen player's things |
//! | `supply <kind> <x> <y> <z>` | lays a supply of that kind (`health`, `ammo`, `jetpack`, `god`, `scope`) on the floor there |
//! | `shot <name>` | saves what the player sees (the 3D view with the UI) as `<name>.png` next to the log |
//! | `quit` | ends the run (the end of the file does too) |
//!
//! Every `expect` waits up to `PATIENCE` s to come true before it fails. `say`, `agent`, `tp`, `look`, `key`
//! and `click` take one frame each, so the next line sees what they did.
//!
//! The log is `<script>.log` next to the script (the script's name without its ending): every line with its
//! game time, the watch's answer after each `say` / `agent`, PASS or FAIL per check with what was there
//! instead, and at the end `RESULT: ok` or `RESULT: failed (n)`. The process ends by itself with code 0 or 1;
//! a script that cannot be read ends it with code 2 and a message on stderr. A run longer than `LIMIT` fails
//! (`watchdog` ends it even when no frame runs any more). With `--busy` (another copy of the game runs on the
//! machine and takes its cores and GPU) an `expect-count fps` that falls short is logged as `SKIP (the
//! machine is busy)` and counted apart, never as a FAIL; the last lines say how many were skipped.
//!
//! `scripts/play-script.sh <file>...` builds the exe, runs each script on Windows and brings the log and
//! the screenshots back to `var/smoke-out/<script>/`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bevy::ecs::query::QueryFilter;
use bevy::ecs::system::SystemState;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::{WindowPosition, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};
use serde_json::Value;

use crate::ai::Ai;
use crate::artifacts::{Artifact, Found};
use crate::commands::agent_prompt;
use crate::destruction::{Blast, Blasts, Debris, Havoc};
use crate::dogs::Dog;
use crate::form::{Choice, Roof, Style};
use crate::game::{self, GameState, Games, Parts};
use crate::level::{Level, PropState};
use crate::player::Player;
use crate::render_scale::RenderScale;
use crate::targets::{Blip, Group, Killed, Kind, Side, Sided};
use crate::watch::{self, MAX_INPUT, Watch};
use crate::weapon::Mark;

pub struct ScriptPlugin;

impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) {
        let Some(script) = RUN.get().and_then(|r| r.script.as_ref()) else {
            return;
        };
        // The hidden window has no focus: the same steady pace with and without it.
        let pace = UpdateMode::reactive_low_power(Duration::from_secs_f64(1.0 / 60.0));
        app.insert_resource(WinitSettings {
            focused_mode: pace,
            unfocused_mode: pace,
        })
        .insert_resource(Runner::new(script))
        .add_systems(PreUpdate, play.after(InputSystems));
        let log = Log(script.files.log.clone());
        let _ = std::thread::Builder::new()
            .name("script watchdog".into())
            .spawn(move || watchdog(&log));
    }
}

/// The world seed of a scripted run.
const SEED: u64 = 0x5C21_97ED;
/// The hidden window's size in pixels, whatever the screen's scale.
const SIZE: (u32, u32) = (1280, 720);
/// Seconds an `expect` waits to come true, the watch may take to answer, and a screenshot may take.
const PATIENCE: f32 = 5.0;
const ANSWER_WAIT: f32 = 2.0;
const SHOT_WAIT: f32 = 10.0;
/// The longest run; the time the game has to close after its result before the watchdog ends it.
const LIMIT: Duration = Duration::from_secs(180);
const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// A picture whose brightest colour value is below this is black.
const BLACK: u8 = 16;
/// How far the player may stand from the place of an `expect-pos` without a number.
const NEAR: f32 = 2.0;

/// What the game was started with, set once by `start`.
struct Run {
    script: Option<Script>,
    seed: Option<u64>,
    /// The machine is busy with another game (`--busy`): a frame rate that falls short is skipped.
    busy: bool,
}

static RUN: OnceLock<Run> = OnceLock::new();
/// The run's exit code and when it was decided, for the watchdog.
static OVER: OnceLock<(u8, Instant)> = OnceLock::new();

/// A script ready to play: its files and its lines.
struct Script {
    files: Files,
    lines: Vec<Line>,
}

/// The files of a run, all next to the script: the log, the folder of saved games, the screenshots' folder.
#[derive(Clone, Debug, PartialEq)]
struct Files {
    log: PathBuf,
    games: PathBuf,
    dir: PathBuf,
}

/// A line of the script: its number in the file, its text, and the step it asks for (or why it is none).
#[derive(Clone, Debug)]
struct Line {
    number: usize,
    text: String,
    step: Result<Step, String>,
}

/// What a line of the script does (the module's table).
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Comment,
    Say(String),
    Agent(String),
    Prompt(String),
    Wait(f32),
    Expect(String),
    ExpectDoc(String, Value),
    ExpectCount(String, Op, usize),
    ExpectTitle(String),
    ExpectPos(Vec3, f32),
    /// Everything (true) or what differs from the design.
    Dump(bool),
    /// The standing buildings of the loaded chunks into the log (to place a script's scenes).
    Buildings,
    Tp(Vec3),
    /// To the nearest building of a style or roof ("style:stilts", "roof:spire"), at a spot of its block.
    TpTo(String, Spot),
    /// Compass heading and pitch in degrees.
    Look(f32, f32),
    /// The view at the middle of the nearest living creature of a kind.
    LookAt(String),
    /// The key and how long it is held (0: one frame).
    Key(KeyCode, f32),
    Click,
    /// A right click (the optic).
    RightClick,
    /// The left button held this many seconds.
    Hold(f32),
    /// The left button pressed and kept down (a `shot` sees the beam), until `Release`.
    Press,
    /// The left button let go.
    Release,
    /// A blocky ball cut out of the world: center and radius.
    Carve(Vec3, f32),
    /// A blast (the player's): center and radius.
    Blast(Vec3, f32),
    /// Things lying round a place on a floor: a weapon, a health and an ammo box, an artifact.
    Drop(Vec3),
    /// A supply of a kind lying on the floor at a place.
    Supply(crate::supplies::Kind, Vec3),
    Shot(String),
    Quit,
}

/// What `tp-to` finds besides buildings: the nearest living one of these.
const THINGS: [&str; 3] = ["rival", "loot", "supply"];

/// Puts the player above and off the nearest living other player, weapon or supply, looking at it (a
/// screenshot shows it whole whatever its size): its place and how far it was.
fn view_of(world: &mut World, what: &str, on: bool) -> Option<(Vec3, f32)> {
    let feet = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(Player::feet)?;
    let nearest = |list: Vec<(Vec3, f32)>| {
        list.into_iter()
            .min_by(|a, b| a.0.distance(feet).total_cmp(&b.0.distance(feet)))
    };
    let living: Vec<(Vec3, f32)> = if what == "supply" {
        world
            .query::<&crate::supplies::Supply>()
            .iter(world)
            .map(|s| (s.base - Vec3::Y * 0.6, 1.0))
            .collect()
    } else if what == "loot" {
        world
            .query::<&crate::loot::Pickup>()
            .iter(world)
            .map(|p| (p.base - Vec3::Y * 0.9, 1.0))
            .collect()
    } else {
        world
            .query_filtered::<(&Blip, &Transform, &crate::targets::Shootable), Without<Killed>>()
            .iter(world)
            .filter(|(b, _, _)| b.0 == Kind::Rival)
            .map(|(_, tf, s)| (tf.translation, s.height))
            .collect()
    };
    let (at, tall) = nearest(living)?;
    if on {
        let mut player = world.query::<&mut Player>().single_mut(world).ok()?;
        player.place(at);
        return Some((at, at.distance(feet)));
    }
    let d = at.distance(feet);
    let away = Vec3::new(feet.x - at.x, 0.0, feet.z - at.z).normalize_or(Vec3::Z);
    let eye = at + away * (8.0 + tall * 2.5) + Vec3::Y * (4.0 + tall * 1.2);
    let to = at + Vec3::Y * tall * 0.5 - eye;
    let heading = to.x.atan2(-to.z).to_degrees().rem_euclid(360.0);
    let pitch = to.y.atan2(Vec2::new(to.x, to.z).length()).to_degrees();
    let mut player = world.query::<&mut Player>().single_mut(world).ok()?;
    player.place(eye - Vec3::Y * 1.6);
    player.face(heading, pitch);
    Some((at, d))
}

/// Turns the view at the middle of the nearest living creature of a kind (`player`: the nearest other
/// player), from where the player stands; how far that is.
fn look_at(world: &mut World, kind: &str) -> Option<f32> {
    let eye = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.feet() + Vec3::Y * p.eye_height())?;
    let middle = |tf: &Transform, s: &crate::targets::Shootable| {
        let b = s.aabb(tf.translation);
        (b.min + b.max) / 2.0
    };
    let bodies: Vec<Vec3> = if kind == "player" {
        world
            .query_filtered::<(&Transform, &crate::targets::Shootable), (With<crate::rivals::Rival>, Without<Killed>)>()
            .iter(world)
            .map(|(tf, s)| middle(tf, s))
            .collect()
    } else {
        world
            .query_filtered::<(&Dog, &Transform, &crate::targets::Shootable), Without<Killed>>()
            .iter(world)
            .filter(|(d, _, _)| d.kind() == kind)
            .map(|(_, tf, s)| middle(tf, s))
            .collect()
    };
    let at = bodies
        .into_iter()
        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))?;
    let to = at - eye;
    let heading = to.x.atan2(-to.z).to_degrees().rem_euclid(360.0);
    let pitch = to.y.atan2(Vec2::new(to.x, to.z).length()).to_degrees();
    world
        .query::<&mut Player>()
        .single_mut(world)
        .ok()?
        .face(heading, pitch);
    Some(to.length())
}

/// Where `tp-to` puts the player at a building's block.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// On the ground floor inside the building, 1.3 m from its south-east corner, looking across it to the
    /// north-west.
    Corner,
    /// 80 m above the middle, to fall onto the building's top.
    Top,
    /// 9 m above the street crossing at the corner, looking at the building (a screenshot of it whole).
    View,
    /// 30 m above the street crossing at the corner, looking down at the building's roof.
    Above,
}

/// How an `expect-count` compares.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
}

impl Op {
    fn of(word: &str) -> Option<Op> {
        Some(match word {
            "=" | "==" => Op::Eq,
            "<" => Op::Lt,
            ">" => Op::Gt,
            "<=" => Op::Le,
            ">=" => Op::Ge,
            _ => return None,
        })
    }

    fn holds(self, have: usize, want: usize) -> bool {
        match self {
            Op::Eq => have == want,
            Op::Lt => have < want,
            Op::Gt => have > want,
            Op::Le => have <= want,
            Op::Ge => have >= want,
        }
    }
}

/// A count of things in the world; it gets the text after a colon in the name it was asked by ("kind:spider").
type Counter = fn(&mut World, &str) -> usize;

/// The counts an `expect-count` can ask for. A new one is one line here.
const COUNTERS: [(&str, Counter); 78] = [
    ("creatures", |w, _| blips(w, Kind::Dog)),
    ("pets", |w, _| blips(w, Kind::Pet)),
    ("aloft", |w, _| {
        w.query_filtered::<&crate::dogs::Dog, Without<Killed>>()
            .iter(w)
            .filter(|d| d.aloft())
            .count()
    }),
    ("perched", |w, _| {
        w.query_filtered::<&crate::dogs::Dog, Without<Killed>>()
            .iter(w)
            .filter(|d| d.perched().is_some_and(|y| y > 3.0))
            .count()
    }),
    ("rivals", |w, _| blips(w, Kind::Rival)),
    ("clouds", |w, _| all::<With<crate::clouds::Cloud>>(w)),
    ("particles", |w, _| {
        w.resource::<crate::weather::Pool>().alive()
    }),
    ("area", |w, of| {
        let feet = w.query::<&Player>().iter(w).next().map(Player::feet);
        let level = w.resource::<crate::level::Level>();
        usize::from(feet.is_some_and(|f| level.area_at(f).id() == of))
    }),
    ("weather", |w, of| {
        let weather = w.resource::<crate::tuning::Tuning>().weather;
        usize::from(weather.active() && crate::weather::Kind::from_word(of) == Some(weather.kind))
    }),
    ("tactics", |w, of| {
        let i = w.resource::<crate::rivals::RivalIntel>();
        match of {
            "avoiding" => i.avoiding,
            "ducking" => i.ducking,
            "ducked" => i.ducked as usize,
            "dodged" => i.dodged as usize,
            "regrouping" => i.regrouping,
            "healing" => i.healing,
            "angry" => i.mad,
            "demolished" => i.demolished as usize,
            "peeking" => i.peeking,
            "posts" => i.posts as usize,
            "fighting" => i.fighting,
            "open" => i.open,
            "crowded" => i.crowded,
            "sidearm" => i.sidearm as usize,
            _ => 0,
        }
    }),
    ("role", |w, of| {
        w.query_filtered::<&crate::rivals::Rival, Without<crate::targets::Killed>>()
            .iter(w)
            .filter(|r| r.role.name() == of)
            .count()
    }),
    ("armed", |w, _| {
        w.query_filtered::<&crate::rivals::Rival, Without<crate::targets::Killed>>()
            .iter(w)
            .filter(|r| r.armed())
            .count()
    }),
    ("callouts", |w, _| {
        w.resource::<crate::callouts::Callouts>().said as usize
    }),
    ("callout", |w, of| {
        let c = w.resource::<crate::callouts::Callouts>();
        crate::callouts::Call::ALL
            .iter()
            .find(|k| k.name() == of)
            .and_then(|k| c.by_call.get(k))
            .map_or(0, |n| *n as usize)
    }),
    ("coach", |w, of| {
        let c = w.resource::<crate::coach::Coach>();
        match of {
            "reviews" => c.reviews as usize,
            "ai" => usize::from(c.by_ai),
            x => usize::from(c.doctrine.name() == x || c.style.name() == x),
        }
    }),
    ("supplies", |w, of| {
        w.query::<&crate::supplies::Supply>()
            .iter(w)
            .filter(|s| of.is_empty() || s.kind.word() == of)
            .count()
    }),
    ("scope", |w, of| {
        let kit = w.resource::<crate::scope::ScopeKit>();
        crate::scope::Module::ALL
            .iter()
            .filter(|m| kit.has(**m) && (of.is_empty() || m.word() == of))
            .count()
    }),
    ("vision", |w, of| {
        let vision = crate::scope::active(
            w.resource::<crate::scope::ScopeKit>(),
            w.resource::<crate::optic::Optic>(),
        );
        usize::from(vision.word() == of)
    }),
    ("scope-marks", |w, _| all::<With<crate::scope::Mark>>(w)),
    ("readout", |w, _| {
        usize::from(w.resource::<crate::scope::Reading>().0.is_some())
    }),
    ("away", |w, of| match of {
        "creatures" => w.resource::<crate::dogs::Away>().count(),
        "players" => w.resource::<crate::rivals::RivalDirector>().away(),
        _ => {
            w.resource::<crate::dogs::Away>().count()
                + w.resource::<crate::rivals::RivalDirector>().away()
        }
    }),
    ("temper", |w, of| {
        let packs = w
            .resource::<crate::dogs::Tempers>()
            .0
            .values()
            .map(|t| t.heat)
            .fold(0.0, f32::max);
        let players = w
            .query_filtered::<&crate::rivals::Rival, Without<Killed>>()
            .iter(w)
            .map(|r| r.temper())
            .fold(0.0, f32::max);
        let heat = match of {
            "creatures" => packs,
            "players" => players,
            _ => packs.max(players),
        };
        (heat * 100.0).round() as usize
    }),
    ("boosts", |w, of| {
        w.query::<&Player>().iter(w).next().map_or(0, |p| {
            usize::from(match of {
                "jetpack" => p.fly_for > 0.0,
                "god" => p.god_for > 0.0,
                _ => p.fly_for > 0.0 || p.god_for > 0.0,
            })
        })
    }),
    ("help", |w, _| {
        w.query_filtered::<&Visibility, With<crate::help::HelpWindow>>()
            .iter(w)
            .filter(|v| **v != Visibility::Hidden)
            .count()
    }),
    ("fov", |w, _| {
        w.query_filtered::<&Projection, With<Player>>()
            .iter(w)
            .next()
            .map_or(0, |p| match p {
                Projection::Perspective(p) => p.fov.to_degrees().round() as usize,
                _ => 0,
            })
    }),
    ("chunks", |w, _| w.resource::<Level>().chunk_count()),
    ("boxes", |w, _| w.resource::<Level>().box_count()),
    ("parts", |w, _| w.resource::<Level>().part_count()),
    ("falling", |w, _| w.resource::<Level>().falling_count()),
    ("rubble", |w, _| w.resource::<Level>().rubble_count()),
    ("carves", |w, _| w.resource::<Level>().carves),
    ("cracks", |w, _| w.resource::<Level>().cracks),
    ("crushes", |w, _| w.resource::<Level>().crushes),
    ("blasted-bodies", |w, _| w.resource::<Level>().broken),
    ("flying-pieces", |w, _| w.resource::<Level>().flying_count()),
    ("debris", |w, _| w.resource::<Debris>().count()),
    ("health", |w, _| {
        w.query::<&Player>()
            .iter(w)
            .next()
            .map_or(0, |p| p.health.max(0.0).ceil() as usize)
    }),
    ("health-max", |w, _| player_value(w, |p| p.max_health())),
    ("flashlight", |w, _| {
        usize::from(w.resource::<crate::flashlight::Flashlight>().0)
    }),
    ("flying", |w, _| {
        player_value(w, |p| f32::from(u8::from(p.flying())))
    }),
    ("lives", |w, _| {
        let rules = w.resource::<crate::tuning::Tuning>().rules.clone();
        w.resource::<crate::rules::Round>().lives_left(&rules) as usize
    }),
    ("progress", |w, _| {
        let rules = w.resource::<crate::tuning::Tuning>().rules.clone();
        w.resource::<crate::rules::Round>().count(&rules) as usize
    }),
    ("won", |w, _| {
        w.resource::<crate::rules::Round>().won as usize
    }),
    ("lost", |w, _| {
        w.resource::<crate::rules::Round>().lost as usize
    }),
    ("round", |w, _| {
        w.resource::<crate::rules::Round>().number as usize
    }),
    ("blasts", |w, _| w.resource::<Blasts>().done),
    ("meteors", |w, _| w.resource::<Havoc>().meteor_count()),
    ("demolitions", |w, _| w.resource::<Havoc>().job_count()),
    ("standing", |w, _| w.resource::<Level>().standing().len()),
    ("top", |w, at| {
        let mut n = at.split(':').map(|v| v.trim().parse::<f32>());
        let (Some(Ok(x)), Some(Ok(z))) = (n.next(), n.next()) else {
            return 0;
        };
        w.resource::<Level>()
            .top(x, z)
            .map_or(0, |y| (y.max(0.0) * 100.0).round() as usize)
    }),
    ("buildings", |w, _| {
        w.resource::<Level>().building_count(|_, _| true)
    }),
    ("style", |w, of| {
        let style = Style::from_word(of);
        w.resource::<Level>()
            .building_count(|s, _| Some(s) == style)
    }),
    ("roof", |w, of| {
        let roof = Roof::from_word(of);
        w.resource::<Level>().building_count(|_, r| Some(r) == roof)
    }),
    ("rebuilds", |w, _| w.resource::<Level>().epoch as usize),
    ("trees", |w, _| {
        w.query::<&PropState>()
            .iter(w)
            .filter(|p| p.is_tree())
            .count()
    }),
    ("marks", |w, _| all::<With<Mark>>(w)),
    ("sticks", |w, _| all::<With<crate::lightsticks::Stick>>(w)),
    ("loot", |w, _| all::<With<crate::loot::Pickup>>(w)),
    ("biting", |w, _| {
        w.query::<&crate::dogs::Dog>()
            .iter(w)
            .filter(|d| d.biting())
            .count()
    }),
    ("artifacts", |w, _| all::<With<Artifact>>(w)),
    ("carried", |w, _| w.resource::<Found>().0 as usize),
    ("kind", kind_count),
    ("kinds", |w, _| {
        w.resource::<crate::tuning::Tuning>().kinds().len()
    }),
    ("bodies", |w, _| all::<(With<Dog>, With<Killed>)>(w)),
    ("enemies", |w, of| sided(w, Side::Enemy, of)),
    ("neutrals", |w, of| sided(w, Side::Neutral, of)),
    ("friends", |w, of| sided(w, Side::Friend, of)),
    ("near", near_count),
    ("fps", |w, _| {
        w.get_resource::<FrameRate>().map_or(0, |f| f.0)
    }),
    ("height", |w, _| {
        w.query::<&Player>()
            .iter(w)
            .next()
            .map_or(0, |p| p.feet().y.max(0.0) as usize)
    }),
    ("covered", |w, _| {
        let Some(feet) = w.query::<&Player>().iter(w).next().map(Player::feet) else {
            return 0;
        };
        let up = w
            .resource::<Level>()
            .raycast(feet + Vec3::Y * 1.0, Vec3::Y, 20.0);
        usize::from(up.is_some())
    }),
    ("weapons", |w, _| {
        w.resource::<crate::tuning::Tuning>()
            .arsenal
            .weapons()
            .len()
    }),
    ("projectiles", |w, _| {
        all::<With<crate::weapon::Projectile>>(w)
    }),
    ("rounds", |w, _| {
        let tuning = w.resource::<crate::tuning::Tuning>();
        w.resource::<crate::weapon::Gun>()
            .rounds_of(tuning.arsenal.equipped()) as usize
    }),
    ("equipped", |w, name| {
        let tuning = w.resource::<crate::tuning::Tuning>();
        let held = crate::weapon::in_hand(w.resource::<crate::weapon::Gun>(), &tuning.arsenal);
        usize::from(held == name.replace(['-', '_'], " "))
    }),
    ("shots", |w, _| w.resource::<crate::weapon::Gun>().shots),
    ("size", size_count),
    ("hanging", |w, _| crate::destruction::hanging(w)),
];

/// The player's eye height in cm ("size"); the mean own size of the living creatures of a kind, in percent: 75 to 115 as they come,
/// 60 % of that after a shrink ray, 150 % after a growth ray ("size:spider").
fn size_count(world: &mut World, name: &str) -> usize {
    // Bare: the player's eye height in cm.
    if name.is_empty() {
        return player_value(world, |p| p.eye_height() * 100.0);
    }
    let mut dogs = world.query_filtered::<&Dog, Without<Killed>>();
    let sizes: Vec<f32> = dogs
        .iter(world)
        .filter(|d| name.is_empty() || d.kind() == name)
        .map(Dog::size)
        .collect();
    if sizes.is_empty() {
        return 0;
    }
    (sizes.iter().sum::<f32>() / sizes.len() as f32 * 100.0).round() as usize
}

/// The side of a city block, m (a scripted run's `tp-to` aims at its middle).
const BLOCK_SIDE: f32 = 22.0;

/// How many frames ran in the last second of real time (set by the runner every frame; the `fps` counter).
#[derive(Resource)]
struct FrameRate(usize);

/// How near the player `near:<side>` counts, metres.
const NEAR_PLAYER: f32 = 15.0;

/// The living things of a side ("near:friends", "near:enemies", "near:neutrals"; friends without one), or the
/// creatures of a kind ("near:bear"), within `NEAR_PLAYER` m of the player, pets left out (they are always
/// near): the friends a call brought.
fn near_count(world: &mut World, of: &str) -> usize {
    let Some(feet) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(Player::feet)
    else {
        return 0;
    };
    let near = |tf: &Transform| tf.translation.distance(feet) < NEAR_PLAYER;
    let side = match (Side::from_word(of), of) {
        (Some(side), _) => side,
        (None, "") => Side::Friend,
        (None, kind) => {
            return world
                .query_filtered::<(&Dog, &Blip, &Transform), Without<Killed>>()
                .iter(world)
                .filter(|(d, b, tf)| d.kind() == kind && b.0 != Kind::Pet && near(tf))
                .count();
        }
    };
    world
        .query_filtered::<(&Sided, &Blip, &Transform), Without<Killed>>()
        .iter(world)
        .filter(|(s, b, tf)| s.side == side && b.0 != Kind::Pet && near(tf))
        .count()
}

/// The living things on a side (pets are friends): all, or of a group (`creatures`, `players`)
/// or of a kind of creature by its name.
fn sided(world: &mut World, side: Side, of: &str) -> usize {
    let group = match of {
        "" => None,
        "creatures" => Some(Group::Creature),
        "players" | "rivals" => Some(Group::Player),
        _ => {
            return world
                .query_filtered::<(&Sided, &Dog), Without<Killed>>()
                .iter(world)
                .filter(|(s, d)| s.side == side && d.kind() == of)
                .count();
        }
    };
    world
        .query_filtered::<&Sided, Without<Killed>>()
        .iter(world)
        .filter(|s| s.side == side && group.is_none_or(|g| s.group == g))
        .count()
}

/// A number of the player's, rounded (0 without a player).
fn player_value(world: &mut World, f: impl Fn(&Player) -> f32) -> usize {
    world
        .query::<&Player>()
        .iter(world)
        .next()
        .map_or(0, |p| f(p).max(0.0).round() as usize)
}

/// The living things the radar shows as this kind.
fn blips(world: &mut World, kind: Kind) -> usize {
    world
        .query_filtered::<&Blip, Without<Killed>>()
        .iter(world)
        .filter(|b| b.0 == kind)
        .count()
}

/// The living creatures of the kind with this name, pets too ("kind:spider", "kind:robot-ant"); without a name, how many
/// kinds have a living creature.
fn kind_count(world: &mut World, name: &str) -> usize {
    let mut dogs = world.query_filtered::<&Dog, Without<Killed>>();
    if name.is_empty() {
        let mut kinds: Vec<&str> = dogs.iter(world).map(|d| d.kind()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        return kinds.len();
    }
    // Dashes for spaces: "kind:robot-ant".
    let name = name.replace('-', " ");
    dogs.iter(world).filter(|d| d.kind() == name).count()
}

/// How many entities pass a filter.
fn all<F: QueryFilter>(world: &mut World) -> usize {
    world.query_filtered::<(), F>().iter(world).count()
}

/// The counter a name asks for, and the text after its colon.
fn counter(name: &str) -> Option<(Counter, &str)> {
    let (base, rest) = name.split_once(':').unwrap_or((name, ""));
    COUNTERS.iter().find(|c| c.0 == base).map(|c| (c.1, rest))
}

/// The keys a script can press, by their `KeyCode` names.
macro_rules! keys {
    ($($name:ident)*) => {
        &[$((stringify!($name), KeyCode::$name)),*]
    };
}

const KEYS: &[(&str, KeyCode)] = keys!(
    KeyA KeyB KeyC KeyD KeyE KeyF KeyG KeyH KeyI KeyJ KeyK KeyL KeyM KeyN KeyO KeyP KeyQ KeyR KeyS KeyT KeyU
    KeyV KeyW KeyX KeyY KeyZ Digit0 Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 F1 F2 F3
    F4 F5 F6 F7 F8 F9 F10 F11 F12 Space Enter Escape Tab Backspace Backquote ShiftLeft ShiftRight
    ControlLeft ControlRight AltLeft ArrowUp ArrowDown ArrowLeft ArrowRight
);

/// A scripted run is on.
pub(crate) fn on() -> bool {
    RUN.get().is_some_and(|r| r.script.is_some())
}

/// The fixed world seed: the one `--seed` names, else a scripted run's `SEED`; None: a world from the clock.
pub(crate) fn seed() -> Option<u64> {
    let run = RUN.get()?;
    run.seed.or(run.script.is_some().then_some(SEED))
}

/// The machine is busy with another game (`--busy`).
fn busy() -> bool {
    RUN.get().is_some_and(|r| r.busy)
}

/// Whether a check that failed is only skipped: a frame rate on a machine busy with another game.
fn skipped(step: Option<&Step>, busy: bool) -> bool {
    busy && matches!(step, Some(Step::ExpectCount(what, ..)) if what == "fps")
}

/// Whether a test may assert how long something took: not while the machine is busy with another game
/// (`GGTESTBIM_BUSY=1`, set by the gates when one runs); such a test prints its time either way.
#[cfg(test)]
pub(crate) fn times_count() -> bool {
    std::env::var("GGTESTBIM_BUSY").ok().as_deref() != Some("1")
}

/// The folder of a scripted run's saved games.
pub(crate) fn games_dir() -> Option<PathBuf> {
    Some(RUN.get()?.script.as_ref()?.files.games.clone())
}

/// The game's window: as always, or for a scripted run hidden, without focus, off the taskbar and of a fixed
/// size in pixels, so the run takes nothing from the person at the desktop and its screenshots compare.
pub(crate) fn window() -> Window {
    if !on() {
        return Window::default();
    }
    Window {
        resolution: WindowResolution::new(SIZE.0, SIZE.1).with_scale_factor_override(1.0),
        position: WindowPosition::At(IVec2::ZERO),
        visible: false,
        focused: false,
        skip_taskbar: true,
        resizable: false,
        ..default()
    }
}

/// What the command line asks for.
#[derive(Debug, Default, PartialEq)]
struct Args {
    script: Option<PathBuf>,
    seed: Option<u64>,
    busy: bool,
}

/// The command line: `--script <file>`, `--seed <n>` and `--busy` (`scripts/play-script.sh` passes it when
/// another copy of the game runs on the machine); anything else is an error.
fn arguments(mut list: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args::default();
    while let Some(arg) = list.next() {
        match arg.as_str() {
            "--script" => {
                let file = list.next().ok_or("--script needs a file")?;
                args.script = Some(PathBuf::from(file));
            }
            "--seed" => {
                let n = list.next().ok_or("--seed needs a number")?;
                let seed = n
                    .parse()
                    .map_err(|_| format!("--seed needs a whole number, not {n}"))?;
                args.seed = Some(seed);
            }
            "--busy" => args.busy = true,
            other => {
                return Err(format!(
                    "unknown argument {other} (there are --script <file>, --seed <n> and --busy)"
                ));
            }
        }
    }
    Ok(args)
}

/// Reads the command line and gets a scripted run ready: its lines read, its log begun, its folder of saved
/// games emptied. Call once at the start of `main`, before the app is built; an error is for stderr and the
/// exit code 2.
pub(crate) fn start(list: impl Iterator<Item = String>) -> Result<(), String> {
    let args = arguments(list)?;
    let script = match &args.script {
        Some(path) => Some(open(path, args.seed.unwrap_or(SEED))?),
        None => None,
    };
    let _ = RUN.set(Run {
        script,
        seed: args.seed,
        busy: args.busy,
    });
    Ok(())
}

/// Reads a script and begins its log.
fn open(path: &Path, seed: u64) -> Result<Script, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read the script {}: {e}", path.display()))?;
    let files = files(path)?;
    fs::write(
        &files.log,
        format!(
            "ggtestbim scripted run of {}: seed {seed}, hidden window of {} x {}, no sound, AI off\n",
            path.display(),
            SIZE.0,
            SIZE.1
        ),
    )
    .map_err(|e| format!("cannot write the log {}: {e}", files.log.display()))?;
    empty_games(&files.games);
    Ok(Script {
        files,
        lines: lines(&text),
    })
}

/// The files of the run of a script: `<script>.log` and `<script>.games` next to it, by its name without the
/// ending.
fn files(script: &Path) -> Result<Files, String> {
    let dir = script.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = script
        .file_stem()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| format!("{} is no script file", script.display()))?;
    let log = dir.join(format!("{name}.log"));
    if log == script {
        return Err(format!(
            "the script {} would be overwritten by its own log",
            script.display()
        ));
    }
    Ok(Files {
        log,
        games: dir.join(format!("{name}.games")),
        dir,
    })
}

/// Empties a run's folder of saved games: the games and `last.txt` of an earlier run go, anything else stays.
fn empty_games(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for file in entries.flatten() {
        let path = file.path();
        let ours = path.extension().is_some_and(|e| e == "json")
            || path.file_name().is_some_and(|n| n == "last.txt");
        if ours && path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

/// The lines of a script that do something or are comments (empty lines are left out).
fn lines(text: &str) -> Vec<Line> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| Line {
            number: i + 1,
            text: l.trim().to_string(),
            step: step(l),
        })
        .collect()
}

/// The numbers in a line's rest, when there are `least` to `most` of them and nothing else.
fn numbers(rest: &str, least: usize, most: usize, usage: &str) -> Result<Vec<f32>, String> {
    let list: Option<Vec<f32>> = rest
        .split_whitespace()
        .map(|w| w.parse::<f32>().ok().filter(|n| n.is_finite()))
        .collect();
    list.filter(|l| (least..=most).contains(&l.len()))
        .ok_or_else(|| format!("it goes: {usage}"))
}

/// The step a line asks for, or why it is none.
fn step(line: &str) -> Result<Step, String> {
    let line = line.trim();
    if line.starts_with('#') {
        return Ok(Step::Comment);
    }
    let (word, rest) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(w, r)| (w, r.trim()));
    let text = |usage: &str| {
        if rest.is_empty() {
            Err(format!("it goes: {usage}"))
        } else {
            Ok(rest.to_string())
        }
    };
    let bare = |step: Step| {
        if rest.is_empty() {
            Ok(step)
        } else {
            Err(format!("{word} takes nothing after it"))
        }
    };
    match word {
        "say" => {
            let said = text("say <text>")?;
            if said.chars().count() > MAX_INPUT {
                return Err(format!(
                    "the watch's text line takes {MAX_INPUT} characters at most"
                ));
            }
            Ok(Step::Say(said))
        }
        "agent" => match serde_json::from_str::<Value>(rest) {
            Ok(Value::Object(_)) => Ok(Step::Agent(rest.to_string())),
            Ok(_) => Err("it goes: agent <one JSON object>".into()),
            Err(e) => Err(format!("this is no JSON object: {e}")),
        },
        "prompt" => text("prompt <text>").map(Step::Prompt),
        "wait" => {
            let n = numbers(rest, 1, 1, "wait <seconds>")?[0];
            if (0.0..=LIMIT.as_secs_f32()).contains(&n) {
                Ok(Step::Wait(n))
            } else {
                Err(format!("a wait is 0 to {} seconds", LIMIT.as_secs()))
            }
        }
        "expect" => text("expect <text>").map(Step::Expect),
        "expect-doc" => {
            let usage = "it goes: expect-doc <json pointer> <json value>";
            let (pointer, value) = rest.split_once(char::is_whitespace).ok_or(usage)?;
            if !pointer.starts_with('/') {
                return Err(format!(
                    "a JSON pointer starts with a slash: /settings/gravity, not {pointer}"
                ));
            }
            let value = value.trim();
            // A bare word is a string: `red` for `"red"`.
            let value =
                serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.to_string()));
            Ok(Step::ExpectDoc(pointer.to_string(), value))
        }
        "expect-count" => {
            let usage = "it goes: expect-count <what> <op> <n>, op one of = < > <= >=";
            let words: Vec<&str> = rest.split_whitespace().collect();
            let [what, op, n] = words[..] else {
                return Err(usage.into());
            };
            if counter(what).is_none() {
                let known: Vec<&str> = COUNTERS.iter().map(|c| c.0).collect();
                return Err(format!(
                    "there is no count of {what}; there are {}",
                    known.join(", ")
                ));
            }
            let op = Op::of(op).ok_or(usage)?;
            let n = n.parse().map_err(|_| usage)?;
            Ok(Step::ExpectCount(what.to_string(), op, n))
        }
        "expect-title" => text("expect-title <text>").map(Step::ExpectTitle),
        "expect-pos" => {
            let n = numbers(rest, 3, 4, "expect-pos <x> <y> <z> [<meters>]")?;
            Ok(Step::ExpectPos(
                Vec3::new(n[0], n[1], n[2]),
                n.get(3).copied().unwrap_or(NEAR),
            ))
        }
        "dump" => match rest {
            "" => Ok(Step::Dump(false)),
            "full" => Ok(Step::Dump(true)),
            "buildings" => Ok(Step::Buildings),
            _ => Err("it goes: dump, dump full or dump buildings".into()),
        },
        "tp" => {
            let n = numbers(rest, 3, 3, "tp <x> <y> <z>")?;
            Ok(Step::Tp(Vec3::new(n[0], n[1], n[2])))
        }
        "tp-to" => {
            let usage = "it goes: tp-to style:<name> or roof:<name>, then top (to fall onto it), view or above; or tp-to rival, loot or supply (loot and supply also with on)";
            let (what, top) = rest
                .split_once(char::is_whitespace)
                .map_or((rest, ""), |(w, t)| (w, t.trim()));
            if THINGS.contains(&what) && top.is_empty() {
                return Ok(Step::TpTo(what.to_string(), Spot::Corner));
            }
            if (what == "loot" || what == "supply") && top == "on" {
                return Ok(Step::TpTo(what.to_string(), Spot::Top));
            }
            let known = match what.split_once(':') {
                Some(("style", name)) => Style::from_word(name).is_some(),
                Some(("roof", name)) => Roof::from_word(name).is_some(),
                _ => false,
            };
            let spot = match top {
                "" => Spot::Corner,
                "top" => Spot::Top,
                "view" => Spot::View,
                "above" => Spot::Above,
                _ => return Err(usage.into()),
            };
            if !known {
                return Err(usage.into());
            }
            Ok(Step::TpTo(what.to_string(), spot))
        }
        "look" => {
            let n = numbers(rest, 2, 2, "look <heading degrees> <pitch degrees>")?;
            Ok(Step::Look(n[0], n[1]))
        }
        "look-at" => {
            if rest.is_empty() || rest.contains(char::is_whitespace) {
                return Err(
                    "it goes: look-at <creature kind> or player (dashes for spaces: look-at robot-ant)"
                        .into(),
                );
            }
            Ok(Step::LookAt(rest.replace('-', " ")))
        }
        "key" => {
            let usage = "it goes: key <KeyCode> [<seconds held>]";
            let (name, held) = rest
                .split_once(char::is_whitespace)
                .map_or((rest, ""), |(n, h)| (n, h.trim()));
            let key = KEYS
                .iter()
                .find(|k| k.0 == name)
                .ok_or_else(|| format!("there is no key {name} (KeyN, Digit2, Space, F2 ...)"))?
                .1;
            let held = if held.is_empty() {
                0.0
            } else {
                numbers(held, 1, 1, usage)?[0]
            };
            if (0.0..=60.0).contains(&held) {
                Ok(Step::Key(key, held))
            } else {
                Err("a key is held 0 to 60 seconds".into())
            }
        }
        "click" => bare(Step::Click),
        "rclick" => bare(Step::RightClick),
        "press" => bare(Step::Press),
        "release" => bare(Step::Release),
        "hold" => {
            let held = numbers(rest, 1, 1, "hold <seconds>")?[0];
            if (0.0..=60.0).contains(&held) {
                Ok(Step::Hold(held))
            } else {
                Err("the trigger is held 0 to 60 seconds".into())
            }
        }
        "carve" => {
            let n = numbers(rest, 4, 4, "carve <x> <y> <z> <radius>")?;
            if !(0.05..=30.0).contains(&n[3]) {
                return Err("a carve's radius is 0.05 to 30 m".into());
            }
            Ok(Step::Carve(Vec3::new(n[0], n[1], n[2]), n[3]))
        }
        "blast" => {
            let n = numbers(rest, 4, 4, "blast <x> <y> <z> <radius>")?;
            if !(0.05..=30.0).contains(&n[3]) {
                return Err("a blast's radius is 0.05 to 30 m".into());
            }
            Ok(Step::Blast(Vec3::new(n[0], n[1], n[2]), n[3]))
        }
        "drop" => {
            let n = numbers(rest, 3, 3, "drop <x> <y> <z>")?;
            Ok(Step::Drop(Vec3::new(n[0], n[1], n[2])))
        }
        "supply" => {
            let usage = "supply <health|ammo|jetpack|god|scope> <x> <y> <z>";
            let (what, at) = rest
                .split_once(char::is_whitespace)
                .ok_or(format!("it goes: {usage}"))?;
            let kind = crate::supplies::Kind::ALL
                .into_iter()
                .find(|k| k.word() == what)
                .ok_or(format!("no supply {what}; it goes: {usage}"))?;
            let n = numbers(at.trim(), 3, 3, usage)?;
            Ok(Step::Supply(kind, Vec3::new(n[0], n[1], n[2])))
        }
        "shot" => {
            let name = text("shot <name>")?;
            let plain = name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if plain {
                Ok(Step::Shot(name))
            } else {
                Err("a screenshot's name has only letters, digits, - and _".into())
            }
        }
        "quit" => bare(Step::Quit),
        _ => Err(format!("unknown line \"{word}\"")),
    }
}

/// Whether a text holds another, whatever the case.
fn holds(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

/// Whether a value of the game document is the expected one: numbers within a thousandth (of the number,
/// above 1), everything else the same, lists and objects part by part.
fn same(have: &Value, want: &Value) -> bool {
    match (have, want) {
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-3 * b.abs().max(1.0),
            _ => a == b,
        },
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        _ => have == want,
    }
}

/// The brightest colour value of a picture's bytes and their mean (0 to 1).
fn light(bytes: &[u8]) -> (u8, f32) {
    let brightest = bytes.iter().copied().max().unwrap_or(0);
    let sum: u64 = bytes.iter().map(|b| u64::from(*b)).sum();
    (brightest, sum as f32 / (bytes.len().max(1) as f32 * 255.0))
}

/// A place as text.
fn place(p: Vec3) -> String {
    format!("({:.1}, {:.1}, {:.1})", p.x, p.y, p.z)
}

/// A line of the log: under the game time, or indented under the line it belongs to.
fn log_line(time: Option<f32>, text: &str) -> String {
    match time {
        Some(t) => format!("[{t:7.2}] {text}"),
        None => format!("            {text}"),
    }
}

/// The run's log file; every line is written at once, so a run that dies leaves what it did.
#[derive(Clone)]
struct Log(PathBuf);

impl Log {
    fn write(&self, line: &str) {
        if let Ok(mut file) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.0)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

/// Ends a run from outside the game loop: when its result stands but the game does not close, and when no
/// frame got the script to its end in time (a frozen game cannot fail itself).
fn watchdog(log: &Log) {
    let begun = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        match OVER.get() {
            Some((code, at)) if at.elapsed() > CLOSE_WAIT => std::process::exit(i32::from(*code)),
            None if begun.elapsed() > LIMIT + CLOSE_WAIT => {
                log.write(&format!(
                    "FAIL: the game stopped playing the script; ended after {} s",
                    begun.elapsed().as_secs()
                ));
                log.write("RESULT: failed (1)");
                std::process::exit(1);
            }
            _ => {}
        }
    }
}

/// What became of a screenshot: saved (width, height, mean brightness), or all black and not kept.
enum Picture {
    Saved(u32, u32, f32),
    Black,
}

/// Where the screenshot's observer leaves its result for the runner.
type Slot = Arc<Mutex<Option<Result<Picture, String>>>>;

/// What a held input is.
#[derive(Clone, Copy)]
enum Input {
    Key(KeyCode),
    Click,
    RightClick,
}

/// What the runner waits for before the next line.
enum State {
    /// Nothing: the next line.
    Next,
    /// Game seconds to pass.
    Wait(f32),
    /// The watch's answer to a `say` or `agent` sent at this time.
    Sent(f32),
    /// An input to let go after this many seconds.
    Held(Input, f32),
    /// The line's check to come true, tried since this time.
    Expect(f32),
    /// A screenshot being taken: its name, since when, its entity, and whether it is the 3D view alone.
    Shot(String, f32, Entity, bool),
    /// The run is over.
    Over,
}

/// Plays the script: the lines, the place in them, what it waits for, and the tally.
#[derive(Resource)]
struct Runner {
    lines: Vec<Line>,
    at: usize,
    state: State,
    passed: usize,
    failed: usize,
    /// Checks skipped on a busy machine (`skipped`); they count neither way.
    skipped: usize,
    log: Log,
    /// Where screenshots go.
    dir: PathBuf,
    begun: Instant,
    frames: u64,
    /// The callouts written to the log so far (`callouts::Callouts::said`).
    callouts: u32,
    /// When the frames of the last second of real time ran.
    recent: Vec<Instant>,
    /// The last `say` and the watch's answer to the last `say` or `agent`.
    wish: String,
    reply: String,
    slot: Slot,
    /// The game's state for reading, made at the first use.
    game: Option<SystemState<GameState<'static>>>,
}

/// One frame of the script, after the frame's input and before the game's systems.
fn play(world: &mut World) {
    world.resource_scope(|world, mut runner: Mut<Runner>| runner.frame(world));
}

impl Runner {
    fn new(script: &Script) -> Self {
        Runner {
            lines: script.lines.clone(),
            at: 0,
            state: State::Next,
            passed: 0,
            failed: 0,
            skipped: 0,
            log: Log(script.files.log.clone()),
            dir: script.files.dir.clone(),
            begun: Instant::now(),
            frames: 0,
            callouts: 0,
            recent: Vec::new(),
            wish: String::new(),
            reply: String::new(),
            slot: Slot::default(),
            game: None,
        }
    }

    /// Writes under the line being played.
    fn note(&self, text: &str) {
        self.log.write(&log_line(None, text));
    }

    fn pass(&mut self, text: &str) {
        self.passed += 1;
        self.note(&format!("PASS{text}"));
    }

    fn fail(&mut self, why: &str) {
        self.failed += 1;
        self.note(&format!("FAIL: {why}"));
    }

    /// A check that failed only because the machine is busy with another game (`skipped`).
    fn skip(&mut self, why: &str) {
        self.skipped += 1;
        self.note(&format!("SKIP (the machine is busy): {why}"));
    }

    /// Plays lines until one has to wait for the game.
    fn frame(&mut self, world: &mut World) {
        if matches!(self.state, State::Over) {
            return;
        }
        self.frames += 1;
        // The frames of the last second of real time, for the `fps` counter.
        let real = Instant::now();
        self.recent.push(real);
        self.recent
            .retain(|t| real.duration_since(*t) < Duration::from_secs(1));
        world.insert_resource(FrameRate(self.recent.len()));
        // What the other players shouted, as the subtitle showed it.
        let calls = world.resource::<crate::callouts::Callouts>();
        if calls.said > self.callouts {
            self.callouts = calls.said;
            let line = format!("callout: {}", calls.last);
            self.note(&line);
        }
        let time = world.resource::<Time>();
        let (now, dt) = (time.elapsed_secs(), time.delta_secs());
        if self.begun.elapsed() > LIMIT {
            self.fail(&format!("the run took longer than {} s", LIMIT.as_secs()));
            self.finish(world);
            return;
        }
        while self.advance(world, now, dt) {}
    }

    /// One step of the state; true: go on in this frame.
    fn advance(&mut self, world: &mut World, now: f32, dt: f32) -> bool {
        match std::mem::replace(&mut self.state, State::Next) {
            State::Over => {
                self.state = State::Over;
                false
            }
            State::Next => self.begin(world, now),
            State::Wait(left) if left > dt => {
                self.state = State::Wait(left - dt);
                false
            }
            State::Wait(_) => true,
            State::Sent(since) => match world.resource_mut::<Watch>().take_reply() {
                Some(reply) => {
                    self.note(&format!("watch: {reply}"));
                    self.reply = reply;
                    true
                }
                None if now - since > ANSWER_WAIT => {
                    self.fail("the watch did not answer");
                    true
                }
                None => {
                    self.state = State::Sent(since);
                    false
                }
            },
            State::Held(input, left) if left > dt => {
                self.state = State::Held(input, left - dt);
                false
            }
            State::Held(input, _) => {
                match input {
                    Input::Key(key) => world.resource_mut::<ButtonInput<KeyCode>>().release(key),
                    Input::Click => world
                        .resource_mut::<ButtonInput<MouseButton>>()
                        .release(MouseButton::Left),
                    Input::RightClick => world
                        .resource_mut::<ButtonInput<MouseButton>>()
                        .release(MouseButton::Right),
                }
                true
            }
            State::Expect(since) => match self.check(world) {
                Ok(()) => {
                    // A count says what it was (a probe asks `>= 0` to learn a place's height).
                    let seen = match self.step() {
                        Some(Step::ExpectCount(what, ..)) => {
                            let n = counter(&what).map_or(0, |(count, rest)| count(world, rest));
                            format!(": {what} is {n}")
                        }
                        _ => String::new(),
                    };
                    self.pass(&seen);
                    true
                }
                Err(there) if now - since >= PATIENCE => {
                    if skipped(self.step().as_ref(), busy()) {
                        self.skip(&there);
                    } else {
                        self.fail(&there);
                    }
                    true
                }
                Err(_) => {
                    self.state = State::Expect(since);
                    false
                }
            },
            State::Shot(name, since, entity, plain) => {
                self.shot(world, now, name, since, entity, plain)
            }
        }
    }

    /// Starts the next line; true: it is done already.
    fn begin(&mut self, world: &mut World, now: f32) -> bool {
        let Some(line) = self.lines.get(self.at).cloned() else {
            self.finish(world);
            return false;
        };
        self.at += 1;
        let step = match line.step {
            Ok(Step::Comment) => {
                self.log.write(&line.text);
                return true;
            }
            Ok(step) => step,
            Err(why) => {
                self.log.write(&log_line(Some(now), &line.text));
                self.fail(&format!("line {}: {why}", line.number));
                return true;
            }
        };
        self.log.write(&log_line(Some(now), &line.text));
        match step {
            Step::Comment => true,
            Step::Say(text) => {
                world.resource_mut::<Watch>().send(&text);
                self.wish = text;
                self.state = State::Sent(now);
                false
            }
            Step::Agent(answer) => {
                world.resource_scope(|world, mut ai: Mut<Ai>| {
                    world
                        .resource_mut::<Watch>()
                        .agent_says(&mut ai, &self.wish, &answer);
                });
                self.state = State::Sent(now);
                false
            }
            Step::Prompt(text) => {
                let prompt = self.read(world, |parts, games| agent_prompt(parts, games, &text));
                for line in prompt.lines() {
                    self.note(&format!("| {line}"));
                }
                true
            }
            Step::Wait(seconds) => {
                self.state = State::Wait(seconds);
                false
            }
            Step::Expect(_)
            | Step::ExpectDoc(..)
            | Step::ExpectCount(..)
            | Step::ExpectTitle(_)
            | Step::ExpectPos(..) => {
                self.state = State::Expect(now);
                true
            }
            Step::Dump(full) => {
                self.dump(world, full);
                true
            }
            Step::Buildings => {
                let mut all = world.resource::<Level>().standing();
                all.sort_by(|a, b| {
                    a.block
                        .x
                        .total_cmp(&b.block.x)
                        .then(a.block.z.total_cmp(&b.block.z))
                });
                for s in all {
                    let (lo, hi) = (s.bound.min, s.bound.max);
                    // What stands above 8 m: the core, without terraces, stairs and low wings.
                    let tall = world.resource::<Level>().bound_above(s.block, 8.0).map_or(
                        String::new(),
                        |b| {
                            format!(
                                "; above 8 m x {:.1}..{:.1}, z {:.1}..{:.1}",
                                b.min.x, b.max.x, b.min.z, b.max.z
                            )
                        },
                    );
                    self.note(&format!(
                        "building: block {:.0} {:.0} at {:.1} m, x {:.1}..{:.1}, z {:.1}..{:.1}, up to {:.1} m{tall}",
                        s.block.x, s.block.z, s.block.y, lo.x, hi.x, lo.z, hi.z, hi.y
                    ));
                }
                true
            }
            Step::Tp(pos) => {
                if let Ok(mut player) = world.query::<&mut Player>().single_mut(world) {
                    player.place(pos);
                }
                false
            }
            Step::Look(heading, pitch) => {
                if let Ok(mut player) = world.query::<&mut Player>().single_mut(world) {
                    player.face(heading, pitch);
                }
                false
            }
            Step::LookAt(kind) => {
                match look_at(world, &kind) {
                    Some(d) => self.note(&format!("looks at the nearest {kind}, {d:.1} m away")),
                    None => self.fail(&format!("no living {kind} is there")),
                }
                false
            }
            Step::TpTo(what, spot) if THINGS.contains(&what.as_str()) => {
                match view_of(world, &what, spot == Spot::Top) {
                    Some((thing, d)) => self.note(&format!(
                        "the nearest {what} is at {}, {d:.0} m away",
                        place(thing)
                    )),
                    None => self.fail(&format!("no living {what} is there")),
                }
                false
            }
            Step::TpTo(what, spot) => {
                let (style, roof) = match what.split_once(':') {
                    Some(("style", name)) => (Style::from_word(name), None),
                    _ => (
                        None,
                        what.split_once(':').and_then(|w| Roof::from_word(w.1)),
                    ),
                };
                let Some(feet) = world
                    .query::<&Player>()
                    .iter(world)
                    .next()
                    .map(Player::feet)
                else {
                    return true;
                };
                let found = world.resource::<Level>().building_near(feet, |s, r| {
                    style.is_none_or(|x| x == s) && roof.is_none_or(|x| x == r)
                });
                let Some((corner, far)) = found else {
                    self.fail(&format!("no building of {what} is loaded"));
                    return true;
                };
                let mut player = world
                    .query::<&mut Player>()
                    .single_mut(world)
                    .expect("the player");
                let middle = corner + Vec3::new(BLOCK_SIDE / 2.0, 0.0, BLOCK_SIDE / 2.0);
                match spot {
                    Spot::Top => {
                        player.place(middle + Vec3::Y * 80.0);
                        player.face(135.0, -30.0);
                    }
                    Spot::Corner => {
                        player.place(Vec3::new(far.x - 1.3, corner.y + 0.5, far.y - 1.3));
                        player.face(315.0, 0.0);
                    }
                    Spot::View => {
                        player.place(Vec3::new(corner.x - 4.0, 9.0, corner.z - 4.0));
                        player.face(135.0, 8.0);
                    }
                    Spot::Above => {
                        player.place(Vec3::new(corner.x - 4.0, 30.0, corner.z - 4.0));
                        player.face(135.0, -35.0);
                    }
                }
                self.note(&format!("the block's corner is at {}", place(corner)));
                false
            }
            Step::Key(key, held) => {
                world.resource_mut::<ButtonInput<KeyCode>>().press(key);
                self.state = State::Held(Input::Key(key), held);
                false
            }
            Step::Click => {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Left);
                self.state = State::Held(Input::Click, 0.0);
                false
            }
            Step::RightClick => {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Right);
                self.state = State::Held(Input::RightClick, 0.0);
                false
            }
            Step::Hold(held) => {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Left);
                self.state = State::Held(Input::Click, held);
                false
            }
            Step::Press => {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Left);
                false
            }
            Step::Release => {
                world
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .release(MouseButton::Left);
                false
            }
            Step::Carve(center, radius) => {
                let cut = world.resource_mut::<Level>().carve_ball(center, radius);
                self.note(&format!(
                    "carved {:.1} m³ in {} pieces, {} props",
                    cut.volume(),
                    cut.pieces.len(),
                    cut.props.len()
                ));
                false
            }
            Step::Blast(center, radius) => {
                world.resource_mut::<Blasts>().push(Blast {
                    center,
                    radius,
                    power: 1.0,
                    by_player: true,
                });
                false
            }
            Step::Drop(at) => {
                use crate::destruction::Lying;
                let weapon = crate::arsenal::random_weapon(&mut crate::level::Rng(7), &[]);
                let lift = |x: f32, z: f32, h: f32| at + Vec3::new(x, h, z);
                world
                    .resource_mut::<crate::loot::WeaponDrops>()
                    .0
                    .push((weapon, lift(1.0, 0.0, crate::loot::Pickup::LIFT)));
                let box_lift = crate::supplies::Supply::LIFT;
                world
                    .resource_mut::<crate::supplies::SupplyDrops>()
                    .0
                    .extend([
                        (crate::supplies::Kind::Health, lift(-1.0, 0.0, box_lift)),
                        (crate::supplies::Kind::Ammo, lift(0.0, 1.0, box_lift)),
                    ]);
                world
                    .resource_mut::<crate::artifacts::ArtifactDrops>()
                    .0
                    .push(lift(0.0, -1.0, crate::artifacts::Artifact::LIFT));
                false
            }
            Step::Supply(kind, at) => {
                use crate::destruction::Lying;
                world
                    .resource_mut::<crate::supplies::SupplyDrops>()
                    .0
                    .push((kind, at + Vec3::Y * crate::supplies::Supply::LIFT));
                false
            }
            Step::Shot(name) => {
                let entity = self.capture(world, &name, false);
                self.state = State::Shot(name, now, entity, false);
                false
            }
            Step::Quit => {
                self.finish(world);
                false
            }
        }
    }

    /// Reads the game's parts and saved games; nothing is flagged as changed.
    fn read<T>(&mut self, world: &mut World, look: impl FnOnce(&Parts, &Games) -> T) -> T {
        let state = self.game.get_or_insert_with(|| SystemState::new(world));
        let mut game = state
            .get_mut(world)
            .expect("the game's resources are there");
        let (parts, games) = game.read();
        look(&parts, games)
    }

    /// The game document with the game's name: everything, or what differs from the design.
    fn document(&mut self, world: &mut World, full: bool) -> Value {
        self.read(world, |parts, games| {
            let mut doc = game::document(parts, full);
            if let (Some(name), Some(map)) = (&games.name, doc.as_object_mut()) {
                map.insert("name".into(), name.clone().into());
            }
            doc
        })
    }

    /// The step of the line being played.
    fn step(&self) -> Option<Step> {
        self.at
            .checked_sub(1)
            .and_then(|i| self.lines.get(i))
            .and_then(|l| l.step.clone().ok())
    }

    /// The check of the line being played: Ok, or what is there instead.
    fn check(&mut self, world: &mut World) -> Result<(), String> {
        match self.step() {
            Some(Step::Expect(text)) => {
                let shown = world.resource::<Watch>().message().to_string();
                if holds(&shown, &text) || holds(&self.reply, &text) {
                    Ok(())
                } else if shown == self.reply {
                    Err(format!("the watch says \"{shown}\""))
                } else {
                    Err(format!(
                        "the watch says \"{shown}\" and answered \"{}\"",
                        self.reply
                    ))
                }
            }
            Some(Step::ExpectDoc(pointer, want)) => {
                match self.document(world, true).pointer(&pointer) {
                    Some(have) if same(have, &want) => Ok(()),
                    Some(have) => Err(format!("{pointer} is {have}")),
                    None => Err(format!("the document has nothing at {pointer}")),
                }
            }
            Some(Step::ExpectCount(what, op, want)) => {
                let have = counter(&what).map_or(0, |(count, rest)| count(world, rest));
                if op.holds(have, want) {
                    Ok(())
                } else {
                    Err(format!("{what} is {have}"))
                }
            }
            Some(Step::ExpectTitle(want)) => {
                let have = watch::title(world);
                if have == want {
                    Ok(())
                } else {
                    Err(format!("the title is \"{have}\""))
                }
            }
            Some(Step::ExpectPos(want, within)) => {
                let feet = world
                    .query::<&Player>()
                    .single(world)
                    .map_or(Vec3::NAN, |p| p.feet());
                let off = feet.distance(want);
                if off <= within {
                    Ok(())
                } else {
                    Err(format!("the player is at {}, {off:.1} m away", place(feet)))
                }
            }
            _ => Ok(()),
        }
    }

    /// The game document, the counts and the player into the log.
    fn dump(&mut self, world: &mut World, full: bool) {
        let doc = self.document(world, full);
        let game = self.read(world, |_, games| games.describe());
        self.note(&game);
        self.note(&format!("document: {doc}"));
        let counts: Vec<String> = COUNTERS
            .iter()
            .map(|(name, count)| format!("{name} {}", count(world, "")))
            .collect();
        self.note(&format!("counts: {}", counts.join(", ")));
        if let Ok((player, view)) = world.query::<(&Player, &Transform)>().single(world) {
            let f = view.forward();
            // Whole degrees; adding 0 turns a minus zero into zero.
            self.note(&format!(
                "player: feet at {}, heading {}, pitch {}, health {:.0}",
                place(player.feet()),
                f.x.atan2(-f.z).to_degrees().round().rem_euclid(360.0) + 0.0,
                f.y.clamp(-1.0, 1.0).asin().to_degrees().round() + 0.0,
                player.health
            ));
        }
    }

    /// Asks for a screenshot: of the window (the 3D view with the UI), or `plain`, of the 3D view's own
    /// image. Its observer saves the picture and leaves the result in the slot.
    fn capture(&mut self, world: &mut World, name: &str, plain: bool) -> Entity {
        if let Ok(mut slot) = self.slot.lock() {
            *slot = None;
        }
        let path = self.dir.join(format!("{name}.png"));
        let slot = self.slot.clone();
        let shot = if plain {
            Screenshot::image(world.resource::<RenderScale>().image())
        } else {
            Screenshot::primary_window()
        };
        world
            .spawn(shot)
            .observe(move |captured: On<ScreenshotCaptured>| {
                let result = captured
                    .image
                    .clone()
                    .try_into_dynamic()
                    .map_err(|e| e.to_string())
                    .and_then(|picture| {
                        let rgb = picture.to_rgb8();
                        let (brightest, mean) = light(rgb.as_raw());
                        // A black window picture is not kept: the 3D view is tried next.
                        if brightest < BLACK && !plain {
                            return Ok(Picture::Black);
                        }
                        rgb.save(&path).map_err(|e| e.to_string())?;
                        Ok(if brightest < BLACK {
                            Picture::Black
                        } else {
                            Picture::Saved(rgb.width(), rgb.height(), mean)
                        })
                    });
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(result);
                }
            })
            .id()
    }

    /// Waits for the screenshot; true: it is saved or has failed. A window that gives no picture or a black
    /// one (it is hidden) is replaced by the 3D view without the UI, and the log says so.
    fn shot(
        &mut self,
        world: &mut World,
        now: f32,
        name: String,
        since: f32,
        entity: Entity,
        plain: bool,
    ) -> bool {
        let got = self.slot.lock().ok().and_then(|mut slot| slot.take());
        let late = now - since > SHOT_WAIT;
        let trouble = match got {
            Some(Ok(Picture::Saved(w, h, mean))) => {
                let what = if plain {
                    ", the 3D view without the UI"
                } else {
                    ""
                };
                self.pass(&format!(
                    ": saved {name}.png ({w} x {h}, brightness {mean:.2}{what})"
                ));
                return true;
            }
            Some(Ok(Picture::Black)) => "a black picture".to_string(),
            Some(Err(e)) => format!("no picture ({e})"),
            None if late => {
                let _ = world.try_despawn(entity);
                format!("no picture within {SHOT_WAIT:.0} s")
            }
            None => {
                self.state = State::Shot(name, since, entity, plain);
                return false;
            }
        };
        if plain {
            self.fail(&format!("the 3D view gave {trouble}"));
            return true;
        }
        self.note(&format!(
            "the hidden window gave {trouble}: taking the 3D view without the UI instead"
        ));
        let entity = self.capture(world, &name, true);
        self.state = State::Shot(name, now, entity, true);
        false
    }

    /// Writes the result and ends the game with it as the exit code.
    fn finish(&mut self, world: &mut World) {
        let seconds = self.begun.elapsed().as_secs_f32();
        let skipped = if self.skipped > 0 {
            format!(", {} skipped (the machine is busy)", self.skipped)
        } else {
            String::new()
        };
        self.log.write(&format!(
            "{} passed, {} failed{skipped}; {} frames in {seconds:.1} s ({:.0} a second)",
            self.passed,
            self.failed,
            self.frames,
            self.frames as f32 / seconds.max(0.001)
        ));
        self.log.write(&if self.failed == 0 {
            "RESULT: ok".to_string()
        } else {
            format!("RESULT: failed ({})", self.failed)
        });
        let code = u8::from(self.failed > 0);
        let _ = OVER.set((code, Instant::now()));
        world.write_message(AppExit::from_code(code));
        self.state = State::Over;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Every line of the table is read; comments are kept as comments.
    #[test]
    fn lines_are_read() {
        assert_eq!(step("# a comment"), Ok(Step::Comment));
        assert_eq!(
            step("say set gravity to 0.5"),
            Ok(Step::Say("set gravity to 0.5".into()))
        );
        assert_eq!(
            step("  say   make the trees #ff0000  "),
            Ok(Step::Say("make the trees #ff0000".into()))
        );
        assert_eq!(
            step(r#"agent {"set": {"gravity": 2}, "say": "Heavy now."}"#),
            Ok(Step::Agent(
                r#"{"set": {"gravity": 2}, "say": "Heavy now."}"#.into()
            ))
        );
        assert_eq!(
            step("prompt make the dogs pink"),
            Ok(Step::Prompt("make the dogs pink".into()))
        );
        assert_eq!(step("wait 2.5"), Ok(Step::Wait(2.5)));
        assert_eq!(
            step("expect Heavy now"),
            Ok(Step::Expect("Heavy now".into()))
        );
        assert_eq!(
            step("expect-doc /settings/gravity 0.5"),
            Ok(Step::ExpectDoc("/settings/gravity".into(), json!(0.5)))
        );
        assert_eq!(
            step("expect-doc /settings/god_mode true"),
            Ok(Step::ExpectDoc("/settings/god_mode".into(), json!(true)))
        );
        assert_eq!(
            step(r#"expect-doc /trees/color "red""#),
            Ok(Step::ExpectDoc("/trees/color".into(), json!("red")))
        );
        assert_eq!(
            step("expect-doc /name lava world"),
            Ok(Step::ExpectDoc("/name".into(), json!("lava world")))
        );
        assert_eq!(
            step("expect-count creatures >= 3"),
            Ok(Step::ExpectCount("creatures".into(), Op::Ge, 3))
        );
        assert_eq!(
            step("expect-count boxes = 0"),
            Ok(Step::ExpectCount("boxes".into(), Op::Eq, 0))
        );
        assert_eq!(
            step("expect-title WATCH - lava world *"),
            Ok(Step::ExpectTitle("WATCH - lava world *".into()))
        );
        assert_eq!(
            step("expect-pos 30 0.5 -12"),
            Ok(Step::ExpectPos(Vec3::new(30.0, 0.5, -12.0), NEAR))
        );
        assert_eq!(
            step("expect-pos 30 0.5 -12 0.25"),
            Ok(Step::ExpectPos(Vec3::new(30.0, 0.5, -12.0), 0.25))
        );
        assert_eq!(step("dump"), Ok(Step::Dump(false)));
        assert_eq!(step("dump buildings"), Ok(Step::Buildings));
        assert_eq!(step("dump full"), Ok(Step::Dump(true)));
        assert_eq!(
            step("tp 30 0.5 -12"),
            Ok(Step::Tp(Vec3::new(30.0, 0.5, -12.0)))
        );
        assert_eq!(
            step("tp-to style:stilts"),
            Ok(Step::TpTo("style:stilts".into(), Spot::Corner))
        );
        assert_eq!(
            step("tp-to style:pyramids top"),
            Ok(Step::TpTo("style:pyramids".into(), Spot::Top))
        );
        assert_eq!(
            step("tp-to roof:spire view"),
            Ok(Step::TpTo("roof:spire".into(), Spot::View))
        );
        for wrong in ["tp-to style:castle", "tp-to pyramid", "tp-to roof:spire up"] {
            assert!(step(wrong).is_err(), "{wrong}");
        }
        assert_eq!(step("look 90 -15"), Ok(Step::Look(90.0, -15.0)));
        assert_eq!(
            step("look-at robot-ant"),
            Ok(Step::LookAt("robot ant".into()))
        );
        assert!(step("look-at").is_err());
        assert_eq!(step("key KeyN"), Ok(Step::Key(KeyCode::KeyN, 0.0)));
        assert_eq!(step("key Digit2"), Ok(Step::Key(KeyCode::Digit2, 0.0)));
        assert_eq!(step("key KeyW 1.5"), Ok(Step::Key(KeyCode::KeyW, 1.5)));
        assert_eq!(step("click"), Ok(Step::Click));
        assert_eq!(step("rclick"), Ok(Step::RightClick));
        assert_eq!(
            step("supply scope 1 2 -3"),
            Ok(Step::Supply(
                crate::supplies::Kind::Scope,
                Vec3::new(1.0, 2.0, -3.0)
            ))
        );
        assert!(step("supply cake 1 2 3").is_err() && step("supply scope 1 2").is_err());
        assert_eq!(step("hold 1.5"), Ok(Step::Hold(1.5)));
        assert_eq!(step("press"), Ok(Step::Press));
        assert_eq!(step("release"), Ok(Step::Release));
        assert!(step("hold").is_err() && step("hold 99").is_err());
        assert_eq!(
            step("carve 1 2.5 -3 1.5"),
            Ok(Step::Carve(Vec3::new(1.0, 2.5, -3.0), 1.5))
        );
        assert!(step("carve 1 2 3").is_err());
        assert!(step("carve 1 2 3 0").is_err());
        assert_eq!(
            step("blast 4 1 -2 3"),
            Ok(Step::Blast(Vec3::new(4.0, 1.0, -2.0), 3.0))
        );
        assert!(step("blast 4 1 -2 31").is_err());
        assert_eq!(
            step("drop 4 12 -2"),
            Ok(Step::Drop(Vec3::new(4.0, 12.0, -2.0)))
        );
        assert!(step("drop 4 12").is_err());
        assert_eq!(counter("top:12.5:-3").map(|c| c.1), Some("12.5:-3"));
        assert_eq!(step("shot city-1"), Ok(Step::Shot("city-1".into())));
        assert_eq!(step("quit"), Ok(Step::Quit));
    }

    /// A typo, a missing part or a wrong value is an error with a reason, never a step.
    #[test]
    fn typos_do_not_pass() {
        for bad in [
            "expcet Heavy now",
            "say",
            "agent",
            "agent gravity 2",
            "agent [1, 2]",
            r#"agent {"set": {"gravity": 2}"#,
            "prompt",
            "wait",
            "wait soon",
            "wait -1",
            "wait 9999",
            "wait 1 2",
            "expect",
            "expect-doc",
            "expect-doc /settings/gravity",
            "expect-doc settings/gravity 1",
            "expect-count",
            "expect-count creatures 3",
            "expect-count unicorns = 3",
            "expect-count creatures != 3",
            "expect-count creatures = many",
            "expect-count creatures = -1",
            "expect-title",
            "expect-pos 1 2",
            "expect-pos 1 2 x",
            "dump everything",
            "tp 1 2",
            "tp 1 2 3 4",
            "tp a b c",
            "tp 1 2 inf",
            "look 90",
            "key",
            "key N",
            "key KeyN long",
            "key KeyN 600",
            "click twice",
            "shot",
            "shot ../../evil",
            "shot two words",
            "quit now",
            "Say hello",
        ] {
            assert!(step(bad).is_err(), "{bad} passed as {:?}", step(bad));
        }
        assert_eq!(
            step("expcet Heavy now"),
            Err("unknown line \"expcet\"".into())
        );
        let long = format!("say {}", "a".repeat(MAX_INPUT + 1));
        assert!(step(&long).unwrap_err().contains("120 characters"));
        assert!(step(&format!("say {}", "a".repeat(MAX_INPUT))).is_ok());
        assert!(
            step("expect-count unicorns = 3")
                .unwrap_err()
                .contains("creatures, pets, aloft, perched, rivals")
        );
    }

    /// A script's lines keep their numbers; empty lines are left out, a wrong line stays as a failure.
    #[test]
    fn scripts_are_read() {
        let script = lines("# start\n\nsay new game\n  \nexpect New game\nexpcet x\nquit\n");
        let got: Vec<(usize, &str, bool)> = script
            .iter()
            .map(|l| (l.number, l.text.as_str(), l.step.is_ok()))
            .collect();
        assert_eq!(
            got,
            [
                (1, "# start", true),
                (3, "say new game", true),
                (5, "expect New game", true),
                (6, "expcet x", false),
                (7, "quit", true),
            ]
        );
        assert!(lines("").is_empty());
    }

    /// Counts compare by their operator, and every counter is found by its name, also with a colon part.
    #[test]
    fn counts_compare() {
        assert!(Op::Eq.holds(3, 3) && !Op::Eq.holds(3, 4));
        assert!(Op::Lt.holds(2, 3) && !Op::Lt.holds(3, 3));
        assert!(Op::Gt.holds(4, 3) && !Op::Gt.holds(3, 3));
        assert!(Op::Le.holds(3, 3) && Op::Le.holds(2, 3) && !Op::Le.holds(4, 3));
        assert!(Op::Ge.holds(3, 3) && Op::Ge.holds(4, 3) && !Op::Ge.holds(2, 3));
        assert_eq!(Op::of("=="), Some(Op::Eq));
        assert_eq!(Op::of("=>"), None);
        for name in [
            "creatures",
            "pets",
            "rivals",
            "chunks",
            "boxes",
            "marks",
            "sticks",
            "artifacts",
            "carried",
            "kind",
            "bodies",
            "enemies",
            "neutrals",
            "friends",
            "parts",
            "falling",
            "rubble",
            "carves",
            "top",
            "debris",
            "blasts",
            "health",
            "weapons",
            "projectiles",
            "rounds",
            "equipped",
            "shots",
            "size",
            "clouds",
            "particles",
            "weather",
            "area",
            "fov",
            "help",
            "coach",
            "temper",
        ] {
            assert!(counter(name).is_some(), "{name}");
        }
        assert_eq!(counter("creatures:spider").map(|c| c.1), Some("spider"));
        assert_eq!(counter("creatures").map(|c| c.1), Some(""));
        assert_eq!(counter("friends:bear").map(|c| c.1), Some("bear"));
        assert_eq!(counter("neutrals:players").map(|c| c.1), Some("players"));
        assert!(counter("creature").is_none());
        let mut names: Vec<&str> = COUNTERS.iter().map(|c| c.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), COUNTERS.len());
    }

    /// Document values compare with a small tolerance for numbers and exactly for everything else; texts
    /// are found whatever the case.
    #[test]
    fn values_compare() {
        assert!(same(&json!(0.5), &json!(0.5)));
        assert!(same(&json!(0.6667), &json!(0.667)));
        assert!(same(&json!(2), &json!(2.0)));
        assert!(same(&json!(1200), &json!(1200.5)));
        assert!(!same(&json!(0.5), &json!(0.51)));
        assert!(!same(&json!(1), &json!(true)));
        assert!(same(&json!("red"), &json!("red")));
        assert!(!same(&json!("red"), &json!("Red")));
        assert!(same(&json!(true), &json!(true)));
        assert!(same(&json!(null), &json!(null)));
        assert!(same(
            &json!({"color": "red", "still": true, "n": [1, 2.0004]}),
            &json!({"still": true, "color": "red", "n": [1, 2]})
        ));
        assert!(!same(&json!({"a": 1}), &json!({"a": 1, "b": 2})));
        assert!(!same(&json!([1, 2]), &json!([1])));
        assert!(holds(
            "Done. Gravity is at 0.5 times normal.",
            "gravity IS at"
        ));
        assert!(!holds("Done.", "gravity"));
        assert!(holds("anything", ""));
    }

    /// The command line: a script, a seed, both or nothing; anything else is refused.
    #[test]
    fn arguments_are_read() {
        let args = |list: &[&str]| arguments(list.iter().map(|a| a.to_string()));
        assert_eq!(args(&[]), Ok(Args::default()));
        assert_eq!(
            args(&["--script", "smoke/step0.txt"]),
            Ok(Args {
                script: Some("smoke/step0.txt".into()),
                seed: None,
                busy: false
            })
        );
        assert_eq!(
            args(&["--seed", "42", "--script", "a.txt"]),
            Ok(Args {
                script: Some("a.txt".into()),
                seed: Some(42),
                busy: false
            })
        );
        assert_eq!(
            args(&["--seed", "7"]),
            Ok(Args {
                script: None,
                seed: Some(7),
                busy: false
            })
        );
        assert!(args(&["--script"]).is_err());
        assert!(args(&["--seed"]).is_err());
        assert!(args(&["--seed", "lots"]).is_err());
        assert!(args(&["--seed", "-3"]).is_err());
        assert!(args(&["step0.txt"]).unwrap_err().contains("--script"));
        assert_eq!(
            args(&["--script", "a.txt", "--busy"]),
            Ok(Args {
                script: Some("a.txt".into()),
                seed: None,
                busy: true
            })
        );
    }

    /// On a busy machine only a frame rate that falls short is skipped; without the flag nothing is.
    #[test]
    fn busy_machine_skips_frame_rates() {
        let fps = step("expect-count fps >= 45").ok();
        let creatures = step("expect-count creatures >= 3").ok();
        assert!(skipped(fps.as_ref(), true));
        assert!(!skipped(fps.as_ref(), false));
        assert!(!skipped(creatures.as_ref(), true));
        assert!(!skipped(step("expect done").ok().as_ref(), true));
        assert!(!skipped(None, true));
    }

    /// A run's files sit next to its script, by the script's name without its ending; a script is never its
    /// own log.
    #[test]
    fn files_sit_next_to_the_script() {
        let f = files(Path::new("smoke/step0.txt")).unwrap();
        assert_eq!(f.log, Path::new("smoke/step0.log"));
        assert_eq!(f.games, Path::new("smoke/step0.games"));
        assert_eq!(f.dir, Path::new("smoke"));
        let f = files(Path::new("step0.txt")).unwrap();
        assert_eq!(f.log, Path::new("step0.log"));
        assert_eq!(f.dir.join("city.png"), Path::new("city.png"));
        assert_eq!(
            files(Path::new("a/plain")).unwrap().log,
            Path::new("a/plain.log")
        );
        assert!(files(Path::new("a/step0.log")).is_err());
        assert!(files(Path::new("")).is_err());
    }

    /// The games folder of a run is emptied of saved games and the last game's note, nothing else; a script
    /// that is not there is an error, one that is begins its log.
    #[test]
    fn a_run_starts_clean() {
        let dir = std::env::temp_dir().join(format!("ggtestbim-script-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let games = dir.join("run.games");
        fs::create_dir_all(&games).unwrap();
        for name in ["lava-world.json", "last.txt", "notes.md"] {
            fs::write(games.join(name), "x").unwrap();
        }
        let script = dir.join("run.txt");
        assert!(
            open(&script, 1)
                .err()
                .is_some_and(|e| e.contains("cannot read the script"))
        );
        fs::write(&script, "# check\nsay new game\nquit\n").unwrap();
        let opened = open(&script, 1).unwrap();
        assert_eq!(opened.lines.len(), 3);
        assert_eq!(opened.files.games, games);
        assert!(!games.join("lava-world.json").exists());
        assert!(!games.join("last.txt").exists());
        assert!(games.join("notes.md").exists());
        let log = fs::read_to_string(dir.join("run.log")).unwrap();
        assert!(log.starts_with("ggtestbim scripted run of ") && log.contains("seed 1,"));
        // The log grows line by line.
        let log_file = Log(dir.join("run.log"));
        log_file.write(&log_line(Some(1.5), "say new game"));
        log_file.write(&log_line(None, "PASS"));
        let log = fs::read_to_string(dir.join("run.log")).unwrap();
        assert!(
            log.ends_with("[   1.50] say new game\n            PASS\n"),
            "{log}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A picture's light: black is told from a dark scene, and the mean is a share of white.
    #[test]
    fn black_pictures_are_told() {
        assert_eq!(light(&[]), (0, 0.0));
        assert_eq!(light(&[0, 0, 0, 0, 0, 0]).0, 0);
        assert!(light(&[3, 5, 2, 0, 9, 1]).0 < BLACK);
        let dark_scene = [5, 8, 18, 5, 8, 18, 230, 240, 240];
        assert!(light(&dark_scene).0 >= BLACK);
        assert_eq!(light(&[255, 255, 255]), (255, 1.0));
        assert!((light(&[0, 255]).1 - 0.5).abs() < 1e-6);
        assert_eq!(place(Vec3::new(1.0, 0.54, -12.26)), "(1.0, 0.5, -12.3)");
    }

    /// Every key name is its `KeyCode`, once.
    #[test]
    fn keys_have_their_names() {
        assert!(KEYS.contains(&("KeyN", KeyCode::KeyN)));
        assert!(KEYS.contains(&("Digit2", KeyCode::Digit2)));
        assert!(KEYS.contains(&("F10", KeyCode::F10)));
        assert!(KEYS.contains(&("Space", KeyCode::Space)));
        let mut names: Vec<&str> = KEYS.iter().map(|k| k.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KEYS.len());
    }
}
