//! The enemies' coach: watches how the player fights the other players and picks the enemy squad's
//! doctrine. A `Record` keeps the last minutes (everything decays with `coach_window`): time indoors, standing
//! still, crouched, flying; while an enemy is within `ENGAGED` m, the time spent closing in on it or running
//! from it; shots and how far the nearest enemy was at each; damage taken. `Record::style` reads it as a play
//! `Style` (hider, rusher, sniper, runner, weak, balanced) and `Doctrine::against` answers it: siege a hider
//! (a tighter ring, the building blown up sooner), ambush a rusher (a wide ring held from cover, no closing
//! in), flank a sniper (a tight ring closed fast), cut a runner off (the ring ahead of where it goes), swarm a
//! weak player, surround otherwise. `Doctrine::orders` is what `rivals::plan_squad` reads.
//! The rules decide every `coach_rules_every` s. Every `coach_review` s, while enemies are angry at the
//! player, the real AI (the proxy of `ai`, the fast `COACH_MODEL` whatever the watch thinks with) reviews the record and the doctrine
//! on a thread of its own (it never holds up the watch or the director) and may change it; its choice holds
//! for one review period, then the rules take over again until the next answer. An answer that does not come
//! within `coach_ai_wait` s is dropped. A change is told on the watch (`RivalIntel::doctrine_news`, `news`):
//! where the enemy group is (`Situation`: how many, which way, how far, behind walls or in the open), what
//! they read in the player and do now, and advice against it (`Doctrine::advice`); a change the AI made is
//! told in the AI's own words (`Answer::warn`: it gets the situation too), the fixed words when it gave none.
//! The doctrine, the style and the AI's reason are in the watch's facts (`RivalIntel::coach`). A scripted run has
//! the AI off: only the rules decide.

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;

use crate::ai::{Ai, Status};
use crate::level::Level;
use crate::player::{Player, PlayerSet};
use crate::rivals::RivalIntel;
use crate::targets::{Group, Killed, Side, Sided};
use crate::weapon::Gun;

pub struct CoachPlugin;

impl Plugin for CoachPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Coach::default())
            .add_systems(Update, (observe, coach).chain().after(PlayerSet));
    }
}

/// The record's memory: values decay by e every this many seconds.
#[allow(non_snake_case)]
#[inline]
fn WINDOW() -> f32 {
    crate::params::get(crate::params::COACH_WINDOW)
}
/// How often the rules decide, how often the AI reviews, how long an answer may take.
#[allow(non_snake_case)]
#[inline]
fn RULES_EVERY() -> f32 {
    crate::params::get(crate::params::COACH_RULES_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn REVIEW() -> f32 {
    crate::params::get(crate::params::COACH_REVIEW)
}
#[allow(non_snake_case)]
#[inline]
fn AI_WAIT() -> f32 {
    crate::params::get(crate::params::COACH_AI_WAIT)
}

/// The model the coach thinks with: a fast one (a review must land while the fight is on; the slower
/// models of the watch's menu can take a minute or more).
const COACH_MODEL: &str = "claude/haiku";
/// An enemy this near counts as a fight (m).
const ENGAGED: f32 = 60.0;
/// Moving toward or away from the nearest enemy faster than this is closing in or running (m/s).
const PACE: f32 = 2.0;
/// The first review comes this many seconds after the enemies got angry.
const FIRST_REVIEW: f32 = 20.0;

/// How the player fights.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Style {
    #[default]
    Balanced,
    /// Holds out indoors, still or crouched.
    Hider,
    /// Runs at the enemies.
    Rusher,
    /// Shoots from far.
    Sniper,
    /// Runs off or flies away.
    Runner,
    /// Low on health.
    Weak,
}

impl Style {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Style::Balanced => "balanced",
            Style::Hider => "hider",
            Style::Rusher => "rusher",
            Style::Sniper => "sniper",
            Style::Runner => "runner",
            Style::Weak => "weak",
        }
    }

    /// The style as the watch says it to the player.
    fn words(self) -> &'static str {
        match self {
            Style::Balanced => "you fight them evenly",
            Style::Hider => "you hold out indoors",
            Style::Rusher => "you rush them",
            Style::Sniper => "you shoot them from far",
            Style::Runner => "you run from them",
            Style::Weak => "you are hurt",
        }
    }
}

/// What the enemy squad does about the player.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Doctrine {
    #[default]
    Surround,
    Siege,
    Ambush,
    Flank,
    Cutoff,
    Swarm,
}

/// What a doctrine changes in the squad's plan (`rivals::plan_squad`): the ring's size and how fast it
/// closes in (factors of `rivals_ring_*` and `rivals_close_in`), how soon and with how few a building is
/// blown up (a factor of `rivals_demolish_after`, the fewest members: None as the parameter says), and how
/// many seconds ahead of the player's run the ring is set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Orders {
    pub(crate) ring: f32,
    pub(crate) close_in: f32,
    pub(crate) demolish_after: f32,
    pub(crate) demolish_squad: Option<usize>,
    pub(crate) lead: f32,
}

impl Doctrine {
    pub(crate) const ALL: [Doctrine; 6] = [
        Doctrine::Surround,
        Doctrine::Siege,
        Doctrine::Ambush,
        Doctrine::Flank,
        Doctrine::Cutoff,
        Doctrine::Swarm,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Doctrine::Surround => "surround",
            Doctrine::Siege => "siege",
            Doctrine::Ambush => "ambush",
            Doctrine::Flank => "flank",
            Doctrine::Cutoff => "cutoff",
            Doctrine::Swarm => "swarm",
        }
    }

    /// The doctrine for the AI's menu.
    fn menu(self) -> &'static str {
        match self {
            Doctrine::Surround => {
                "surround: spread round the player from cover and close the ring slowly"
            }
            Doctrine::Siege => {
                "siege: a tight ring round the player's hiding place, blow the building up soon, also with two"
            }
            Doctrine::Ambush => {
                "ambush: hold a wide ring from cover, never close in, let the player run into crossfire"
            }
            Doctrine::Flank => {
                "flank: a tight ring closed fast from the sides, to get under long range fire"
            }
            Doctrine::Cutoff => {
                "cutoff: set the ring ahead of where the player runs, to cut off the escape"
            }
            Doctrine::Swarm => "swarm: all close in at once on a weakened player",
        }
    }

    /// What the squad does now, as the watch says it.
    fn words(self) -> &'static str {
        match self {
            Doctrine::Surround => "they spread round you from cover",
            Doctrine::Siege => "they besiege you and will blow up your building sooner",
            Doctrine::Ambush => "they fall back to cover and wait for you to come",
            Doctrine::Flank => "they rush in from the sides",
            Doctrine::Cutoff => "they try to cut you off ahead",
            Doctrine::Swarm => "they all close in at once",
        }
    }

    /// What the player can do against it, for the watch.
    pub(crate) fn advice(self) -> &'static str {
        match self {
            Doctrine::Surround => {
                "Keep moving and break out before the ring closes; fight from a corner so only one side sees you."
            }
            Doctrine::Siege => {
                "Do not stay put: get out by another door before they blow the building up, or go up and pick them off from a window."
            }
            Doctrine::Ambush => {
                "Do not charge in: stop in cover and let them come to you, or blast them out from behind their wall."
            }
            Doctrine::Flank => {
                "Change your place now and watch your sides; let them come close and fight them at short range."
            }
            Doctrine::Cutoff => {
                "Do not run the open street: double back or cut through a building."
            }
            Doctrine::Swarm => {
                "Heal and fall back to a door or a stairwell, so they come at you one at a time."
            }
        }
    }

    /// The rules' answer to a play style.
    pub(crate) fn against(style: Style) -> Doctrine {
        match style {
            Style::Balanced => Doctrine::Surround,
            Style::Hider => Doctrine::Siege,
            Style::Rusher => Doctrine::Ambush,
            Style::Sniper => Doctrine::Flank,
            Style::Runner => Doctrine::Cutoff,
            Style::Weak => Doctrine::Swarm,
        }
    }

    pub(crate) fn orders(self) -> Orders {
        let base = Orders {
            ring: 1.0,
            close_in: 1.0,
            demolish_after: 1.0,
            demolish_squad: None,
            lead: 0.0,
        };
        match self {
            Doctrine::Surround => base,
            Doctrine::Siege => Orders {
                ring: 0.8,
                close_in: 1.5,
                demolish_after: 0.5,
                demolish_squad: Some(2),
                ..base
            },
            Doctrine::Ambush => Orders {
                ring: 1.6,
                close_in: 0.0,
                ..base
            },
            Doctrine::Flank => Orders {
                ring: 0.7,
                close_in: 2.0,
                ..base
            },
            Doctrine::Cutoff => Orders {
                ring: 1.2,
                close_in: 1.5,
                lead: 3.0,
                ..base
            },
            Doctrine::Swarm => Orders {
                ring: 0.5,
                close_in: 3.0,
                ..base
            },
        }
    }
}

/// Where the enemy group is: how many within `SITUATION_RANGE` m, how many of them behind walls (no line of
/// sight to the player), the compass way to their middle, how far.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Situation {
    pub(crate) count: usize,
    pub(crate) hidden: usize,
    pub(crate) way: &'static str,
    pub(crate) distance: f32,
}

/// Enemies this near make up the group the watch tells of (m).
const SITUATION_RANGE: f32 = 90.0;

/// The compass way of a flat direction (north is -z, east +x): "north", "north-east", ...
pub(crate) fn compass(dir: Vec3) -> &'static str {
    const WAYS: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    let deg = dir.x.atan2(-dir.z).to_degrees().rem_euclid(360.0);
    WAYS[((deg + 22.5) / 45.0) as usize % 8]
}

impl Situation {
    /// The group of `enemies` (their eye points) round the player's `feet`; `hidden` says whether one has no
    /// line of sight to the player.
    pub(crate) fn of(feet: Vec3, enemies: &[Vec3], hidden: impl Fn(Vec3) -> bool) -> Situation {
        let near: Vec<Vec3> = enemies
            .iter()
            .copied()
            .filter(|e| e.distance(feet) < SITUATION_RANGE)
            .collect();
        if near.is_empty() {
            return Situation::default();
        }
        let mid = near.iter().sum::<Vec3>() / near.len() as f32;
        Situation {
            count: near.len(),
            hidden: near.iter().filter(|e| hidden(**e)).count(),
            way: compass((mid - feet).with_y(0.0)),
            distance: (mid - feet).with_y(0.0).length(),
        }
    }

    /// The group in words: "Four enemies wait behind the walls to the north-east, about 30 m away." (empty
    /// without one).
    pub(crate) fn words(&self) -> String {
        const NUMBERS: [&str; 7] = ["No", "One", "Two", "Three", "Four", "Five", "Six"];
        let n = self.count;
        if n == 0 {
            return String::new();
        }
        let who = match NUMBERS.get(n) {
            Some(w) if n == 1 => format!("{w} enemy"),
            Some(w) => format!("{w} enemies"),
            None => format!("{n} enemies"),
        };
        let hidden = self.hidden * 2 >= n;
        let what = match (n == 1, hidden) {
            (true, true) => "waits behind a wall",
            (true, false) => "moves in the open",
            (false, true) => "wait behind the walls",
            (false, false) => "move in the open",
        };
        if self.distance < 8.0 {
            return format!("{who} {what} right next to you.");
        }
        format!(
            "{who} {what} to the {}, about {:.0} m away.",
            self.way,
            (self.distance / 5.0).round() * 5.0
        )
    }
}

/// The news of a change: where the group is, what they read and do now, the advice.
pub(crate) fn news(situation: &Situation, style: Style, doctrine: Doctrine) -> String {
    let at = situation.words();
    let sep = if at.is_empty() { "" } else { " " };
    format!(
        "{at}{sep}They see that {}: {}. {}",
        style.words(),
        doctrine.words(),
        doctrine.advice()
    )
}

/// The last minutes of the player's fighting; every value decays (`WINDOW`).
#[derive(Clone, Default, Debug)]
pub(crate) struct Record {
    /// Seconds played, indoors, standing still, crouched, flying.
    pub(crate) time: f32,
    pub(crate) indoor: f32,
    pub(crate) still: f32,
    pub(crate) crouch: f32,
    pub(crate) flying: f32,
    /// Seconds with an enemy within `ENGAGED` m, of them closing in on the nearest and running from it.
    pub(crate) engaged: f32,
    pub(crate) closing: f32,
    pub(crate) running: f32,
    /// Shots at an enemy in range, and the sum of the distances to the nearest enemy at each.
    pub(crate) shots: f32,
    pub(crate) range: f32,
    /// Damage taken.
    pub(crate) damage: f32,
}

impl Record {
    fn decay(&mut self, dt: f32) {
        let k = (-dt / WINDOW().max(1.0)).exp();
        for v in [
            &mut self.time,
            &mut self.indoor,
            &mut self.still,
            &mut self.crouch,
            &mut self.flying,
            &mut self.engaged,
            &mut self.closing,
            &mut self.running,
            &mut self.shots,
            &mut self.range,
            &mut self.damage,
        ] {
            *v *= k;
        }
    }

    fn share(&self, v: f32) -> f32 {
        v / self.time.max(1.0)
    }

    fn in_fight(&self, v: f32) -> f32 {
        v / self.engaged.max(1.0)
    }

    /// The mean distance to the nearest enemy at a shot (0 without shots).
    fn shot_range(&self) -> f32 {
        if self.shots < 1.0 {
            0.0
        } else {
            self.range / self.shots
        }
    }

    /// The play style it shows; `health` is the player's health share now.
    pub(crate) fn style(&self, health: f32) -> Style {
        let fighting = self.engaged >= 8.0;
        if health < 0.35 {
            Style::Weak
        } else if self.share(self.indoor) > 0.55
            && self.share(self.still) + self.share(self.crouch) > 0.5
        {
            Style::Hider
        } else if fighting && self.in_fight(self.closing) > 0.3 {
            Style::Rusher
        } else if self.shots >= 5.0 && self.shot_range() > 35.0 {
            Style::Sniper
        } else if (fighting && self.in_fight(self.running) > 0.3) || self.share(self.flying) > 0.3 {
            Style::Runner
        } else if self.share(self.indoor) > 0.75 {
            Style::Hider
        } else {
            Style::Balanced
        }
    }

    /// The record in words for the AI.
    pub(crate) fn describe(&self, health: f32) -> String {
        let pct = |v: f32| (v * 100.0).round();
        format!(
            "In the last minutes the player stayed indoors {}% of the time, stood still {}%, crouched {}%, \
             flew {}%. With an enemy within {ENGAGED:.0} m ({:.0} s) it closed in on the nearest one {}% of that \
             time and ran from it {}%. It fired {:.0} shots at enemies, from {:.0} m on average, took {:.0} \
             damage, and has {}% of its health now.",
            pct(self.share(self.indoor)),
            pct(self.share(self.still)),
            pct(self.share(self.crouch)),
            pct(self.share(self.flying)),
            self.engaged,
            pct(self.in_fight(self.closing)),
            pct(self.in_fight(self.running)),
            self.shots,
            self.shot_range(),
            self.damage,
            pct(health),
        )
    }
}

/// The coach's state: the record, the doctrine and who chose it, the timers, the AI's answer on its way.
#[derive(Resource, Default)]
pub(crate) struct Coach {
    pub(crate) record: Record,
    pub(crate) style: Style,
    pub(crate) doctrine: Doctrine,
    /// The AI chose the doctrine, and why; it holds this many seconds more.
    pub(crate) by_ai: bool,
    pub(crate) why: String,
    ai_holds: f32,
    /// Seconds until the rules decide, and until the next review.
    rules_in: f32,
    review_in: f32,
    /// The answer on its way and how long it has been waited for.
    pending: Option<Mutex<mpsc::Receiver<Result<String, String>>>>,
    waited: f32,
    /// How many reviews the AI answered.
    pub(crate) reviews: u32,
    /// The player's velocity now (m/s), for a ring set ahead of it.
    pub(crate) velocity: Vec3,
    /// The last frame's player place, health and shots.
    last: Option<(Vec3, f32, usize)>,
}

impl Coach {
    /// The orders of the doctrine in force.
    pub(crate) fn orders(&self) -> Orders {
        self.doctrine.orders()
    }

    /// The coach for the watch's facts.
    fn text(&self) -> String {
        let by = if self.by_ai && !self.why.is_empty() {
            format!(" (the AI: {})", self.why)
        } else {
            String::new()
        };
        format!(
            " Enemy tactics: {} against a {} player{by}.",
            self.doctrine.name(),
            self.style.name()
        )
    }
}

/// Every frame: what the player does against the nearest enemy, into the record.
#[allow(clippy::type_complexity)]
fn observe(
    time: Res<Time>,
    level: Res<Level>,
    gun: Option<Res<Gun>>,
    mut coach: ResMut<Coach>,
    player: Single<(&Player, &Transform)>,
    others: Query<(&Transform, &Sided), (Without<Killed>, Without<Player>)>,
) {
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 {
        return;
    }
    let (player, tf) = *player;
    let c = &mut *coach;
    let feet = player.feet();
    let shots = gun.map_or(0, |g| g.shots);
    let (was, health, fired) = c.last.unwrap_or((feet, player.health, shots));
    c.last = Some((feet, player.health, shots));
    if player.dead {
        c.velocity = Vec3::ZERO;
        return;
    }
    let r = &mut c.record;
    r.decay(dt);
    r.time += dt;
    let v = (feet - was) / dt;
    // A teleport is no run.
    c.velocity = if v.length() > 40.0 { Vec3::ZERO } else { v };
    let flat = c.velocity.with_y(0.0);
    if level.raycast(tf.translation, Vec3::Y, 8.0).is_some() {
        r.indoor += dt;
    }
    if player.flying() {
        r.flying += dt;
    } else if player.crouched() {
        r.crouch += dt;
    } else if flat.length() < 0.5 {
        r.still += dt;
    }
    if player.health < health {
        r.damage += health - player.health;
    }
    let nearest = others
        .iter()
        .filter(|(_, s)| s.group == Group::Player && s.side == Side::Enemy)
        .map(|(t, _)| t.translation)
        .min_by(|a, b| a.distance(feet).total_cmp(&b.distance(feet)));
    if let Some(e) = nearest {
        let d = e.distance(feet);
        if d < ENGAGED {
            r.engaged += dt;
            let toward = flat.dot((e - feet).with_y(0.0).normalize_or_zero());
            if toward > PACE {
                r.closing += dt;
            } else if toward < -PACE {
                r.running += dt;
            }
        }
        if shots > fired && d < 150.0 {
            let n = (shots - fired) as f32;
            r.shots += n;
            r.range += d * n;
        }
    }
}

/// The rules decide, the AI reviews now and then; a change goes to the watch.
#[allow(clippy::type_complexity)]
fn coach(
    time: Res<Time>,
    ai: Res<Ai>,
    level: Res<Level>,
    mut coach: ResMut<Coach>,
    mut intel: ResMut<RivalIntel>,
    player: Single<&Player>,
    others: Query<(&Transform, &Sided), (Without<Killed>, Without<Player>)>,
) {
    let dt = time.delta_secs();
    let c = &mut *coach;
    // Where the enemy group is (only worked out when it is told or asked about).
    let situation = || {
        let enemies: Vec<Vec3> = others
            .iter()
            .filter(|(_, s)| s.group == Group::Player && s.side == Side::Enemy)
            .map(|(t, _)| t.translation + Vec3::Y * 1.4)
            .collect();
        let feet = player.feet();
        Situation::of(feet, &enemies, |e| level.blocked(feet + Vec3::Y * 1.5, e))
    };
    let health = player.health / player.max_health().max(1.0);
    c.style = c.record.style(health);
    let engaged = intel.mad > 0 || intel.squad >= 2;
    let mut chosen: Option<(Answer, bool)> = None;
    // The AI's answer.
    if let Some(rx) = &c.pending {
        c.waited += dt;
        let got = rx.lock().ok().and_then(|rx| rx.try_recv().ok());
        match got {
            Some(Ok(answer)) => {
                c.pending = None;
                if let Some(a) = read_answer(&answer) {
                    c.reviews += 1;
                    chosen = Some((a, true));
                }
            }
            Some(Err(_)) => c.pending = None,
            None if c.waited > AI_WAIT() => c.pending = None,
            None => {}
        }
    }
    // A review now and then while the enemies fight the player.
    c.review_in -= dt;
    if !engaged {
        c.review_in = c.review_in.max(FIRST_REVIEW);
    }
    let usable = matches!(ai.status, Status::Ready | Status::Thinking);
    if engaged && usable && c.pending.is_none() && c.review_in <= 0.0 {
        c.review_in = REVIEW();
        c.waited = 0.0;
        c.pending = Some(Mutex::new(ask(
            COACH_MODEL,
            prompt(&c.record, health, c.style, c.doctrine, &situation()),
        )));
    }
    // The rules, when no AI choice holds.
    c.ai_holds -= dt;
    c.rules_in -= dt;
    if chosen.is_none() && c.ai_holds <= 0.0 && c.rules_in <= 0.0 {
        c.rules_in = RULES_EVERY();
        chosen = Some((
            Answer {
                doctrine: Doctrine::against(c.style),
                ..default()
            },
            false,
        ));
    }
    if let Some((a, by_ai)) = chosen {
        if by_ai {
            c.ai_holds = REVIEW();
        }
        if a.doctrine != c.doctrine && engaged {
            // The AI's own warning when it gave one, else the fixed words with the situation.
            intel.doctrine_news = Some(if a.warn.is_empty() {
                news(&situation(), c.style, a.doctrine)
            } else {
                a.warn.clone()
            });
        }
        c.doctrine = a.doctrine;
        c.by_ai = by_ai;
        c.why = a.why;
    }
    intel.coach = c.text();
}

/// The AI's instructions.
const SYSTEM: &str = "You are the tactical commander of a squad of enemy soldiers in a city shooter game. You \
read how the human player fights and pick the squad's doctrine that beats that play style. You also write the \
warning the player's smart watch speaks when the doctrine changes: two short sentences to the player (\"you\"), \
first where the enemy group is and what it does now (\"An enemy group waits for you behind the wall to the \
north.\"), then what the player should do against it; no numbers from the statistics. Reply with JSON only: \
{\"doctrine\": \"<one of the options>\", \"why\": \"<one short sentence>\", \"warn\": \"<the warning>\"}.";

/// The question for a review: the record, the style the rules read, where the group is, the doctrine now,
/// the menu.
pub(crate) fn prompt(
    record: &Record,
    health: f32,
    style: Style,
    now: Doctrine,
    situation: &Situation,
) -> String {
    let menu: Vec<String> = Doctrine::ALL
        .iter()
        .map(|d| format!("- {}", d.menu()))
        .collect();
    format!(
        "{} The rules read it as a {} player. The squad: {} The squad's doctrine now: {}. Options:\n{}\nWhich \
         doctrine beats this player now?",
        record.describe(health),
        style.name(),
        match situation.words() {
            w if w.is_empty() => "no enemy near the player.".to_string(),
            w => w,
        },
        now.name(),
        menu.join("\n")
    )
}

/// Asks the proxy on a thread of its own; the answer (or the error) comes through the channel.
fn ask(model: &'static str, user: String) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("coach".into())
        .spawn(move || {
            let _ = tx.send(crate::ai::complete(model, SYSTEM, &user, &mut |_| {}));
        });
    rx
}

/// A text cut to about `most` characters at a word.
fn short(why: &str, most: usize) -> String {
    let why = why.trim();
    if why.chars().count() <= most {
        return why.to_string();
    }
    let cut: String = why.chars().take(most).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    format!("{}...", cut[..end].trim_end_matches([',', ';', ' ']))
}

/// An AI's review: the doctrine, why, and the watch's warning (empty when it gave none).
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct Answer {
    pub(crate) doctrine: Doctrine,
    pub(crate) why: String,
    pub(crate) warn: String,
}

/// The review in an answer: its JSON (`doctrine`, `why`, `warn`), else the first doctrine it names.
pub(crate) fn read_answer(answer: &str) -> Option<Answer> {
    let by_name = |s: &str| {
        let s = s.trim().to_lowercase();
        Doctrine::ALL
            .iter()
            .copied()
            .find(|d| s == d.name() || s.starts_with(d.name()))
    };
    if let (Some(a), Some(b)) = (answer.find('{'), answer.rfind('}'))
        && a < b
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&answer[a..=b])
        && let Some(d) = v.get("doctrine").and_then(|d| d.as_str()).and_then(by_name)
    {
        let text =
            |key: &str, most: usize| short(v.get(key).and_then(|w| w.as_str()).unwrap_or(""), most);
        return Some(Answer {
            doctrine: d,
            why: text("why", 160),
            warn: text("warn", 260),
        });
    }
    let names: Vec<String> = Doctrine::ALL.iter().map(|d| d.name().into()).collect();
    crate::ai::pick_option(answer, &names).map(|i| Answer {
        doctrine: Doctrine::ALL[i],
        ..default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(m: f32) -> Record {
        Record {
            time: m * 60.0,
            ..default()
        }
    }

    /// The record reads as the style the player shows, and each style gets its answer.
    #[test]
    fn styles_and_answers() {
        assert_eq!(minutes(2.0).style(1.0), Style::Balanced);
        assert_eq!(minutes(2.0).style(0.2), Style::Weak);
        let hider = Record {
            indoor: 100.0,
            still: 50.0,
            crouch: 20.0,
            ..minutes(2.0)
        };
        assert_eq!(hider.style(1.0), Style::Hider);
        let rusher = Record {
            engaged: 40.0,
            closing: 20.0,
            ..minutes(2.0)
        };
        assert_eq!(rusher.style(1.0), Style::Rusher);
        let sniper = Record {
            shots: 10.0,
            range: 500.0,
            ..minutes(2.0)
        };
        assert_eq!(sniper.style(1.0), Style::Sniper);
        let runner = Record {
            engaged: 40.0,
            running: 20.0,
            ..minutes(2.0)
        };
        assert_eq!(runner.style(1.0), Style::Runner);
        // A short brush with an enemy is no fight yet.
        let brush = Record {
            engaged: 3.0,
            closing: 3.0,
            ..minutes(2.0)
        };
        assert_eq!(brush.style(1.0), Style::Balanced);
        assert_eq!(Doctrine::against(Style::Hider), Doctrine::Siege);
        assert_eq!(Doctrine::against(Style::Rusher), Doctrine::Ambush);
        assert_eq!(Doctrine::against(Style::Sniper), Doctrine::Flank);
        assert_eq!(Doctrine::against(Style::Runner), Doctrine::Cutoff);
        assert_eq!(Doctrine::against(Style::Weak), Doctrine::Swarm);
        // An ambush holds its ring, a siege blows up sooner and with fewer, a cut-off runs ahead.
        assert_eq!(Doctrine::Ambush.orders().close_in, 0.0);
        assert!(Doctrine::Ambush.orders().ring > 1.0);
        assert!(Doctrine::Siege.orders().demolish_after < 1.0);
        assert_eq!(Doctrine::Siege.orders().demolish_squad, Some(2));
        assert!(Doctrine::Cutoff.orders().lead > 0.0);
        assert!(Doctrine::Swarm.orders().close_in > Doctrine::Surround.orders().close_in);
    }

    /// The AI's answers, clean and sloppy.
    #[test]
    fn answers() {
        assert_eq!(
            read_answer(r#"{"doctrine": "ambush", "why": "It charges in."}"#),
            Some(Answer {
                doctrine: Doctrine::Ambush,
                why: "It charges in.".into(),
                ..default()
            })
        );
        assert_eq!(
            read_answer(
                "Sure! ```json\n{\"doctrine\": \"Siege\", \"why\": \"hides\", \"warn\": \"Get out!\"}\n```"
            ),
            Some(Answer {
                doctrine: Doctrine::Siege,
                why: "hides".into(),
                warn: "Get out!".into(),
            })
        );
        assert_eq!(
            read_answer("I would flank this one."),
            Some(Answer {
                doctrine: Doctrine::Flank,
                ..default()
            })
        );
        assert_eq!(read_answer("No idea."), None);
        let long = short(&"word ".repeat(60), 160);
        assert!(long.len() <= 163 && long.ends_with("word..."), "{long}");
        let p = prompt(
            &minutes(1.0),
            0.8,
            Style::Balanced,
            Doctrine::Surround,
            &Situation::default(),
        );
        assert!(
            p.contains("cutoff:") && p.contains("80% of its health") && p.contains("no enemy near"),
            "{p}"
        );
    }

    /// Where the enemy group is, in words, and the watch's news with the advice.
    #[test]
    fn situation_and_advice() {
        assert_eq!(compass(Vec3::NEG_Z), "north");
        assert_eq!(compass(Vec3::new(1.0, 0.0, -1.0)), "north-east");
        assert_eq!(compass(Vec3::X), "east");
        assert_eq!(compass(Vec3::Z), "south");
        assert_eq!(compass(Vec3::new(-1.0, 0.0, -1.0)), "north-west");
        // Four to the north-east, three of them behind a wall; one far away is not in the group.
        let enemies = [
            Vec3::new(20.0, 1.4, -20.0),
            Vec3::new(22.0, 1.4, -22.0),
            Vec3::new(18.0, 1.4, -24.0),
            Vec3::new(24.0, 1.4, -18.0),
            Vec3::new(200.0, 1.4, 0.0),
        ];
        let s = Situation::of(Vec3::ZERO, &enemies, |e| e.x < 23.0);
        assert_eq!((s.count, s.hidden, s.way), (4, 3, "north-east"));
        assert_eq!(
            s.words(),
            "Four enemies wait behind the walls to the north-east, about 30 m away."
        );
        let one = Situation::of(Vec3::ZERO, &[Vec3::new(0.0, 1.4, 3.0)], |_| false);
        assert_eq!(
            one.words(),
            "One enemy moves in the open right next to you."
        );
        assert_eq!(Situation::of(Vec3::ZERO, &[], |_| true).words(), "");
        let n = news(&s, Style::Rusher, Doctrine::Ambush);
        assert!(
            n.starts_with("Four enemies wait behind the walls")
                && n.contains("They see that you rush them")
                && n.ends_with(Doctrine::Ambush.advice()),
            "{n}"
        );
        for d in Doctrine::ALL {
            assert!(d.advice().ends_with('.'), "{d:?}");
        }
    }

    /// A real review by the AI proxy (needs it running): `t.exe coach_asks_the_proxy --ignored --nocapture`.
    #[test]
    #[ignore]
    fn coach_asks_the_proxy() {
        let rusher = Record {
            engaged: 50.0,
            closing: 30.0,
            shots: 12.0,
            range: 120.0,
            damage: 40.0,
            ..minutes(2.0)
        };
        let near = Situation {
            count: 4,
            hidden: 4,
            way: "north-east",
            distance: 30.0,
        };
        let user = prompt(&rusher, 0.7, rusher.style(0.7), Doctrine::Surround, &near);
        let started = std::time::Instant::now();
        let answer = ask(COACH_MODEL, user)
            .recv_timeout(std::time::Duration::from_secs(90))
            .expect("an answer in time")
            .expect("the proxy answers");
        println!(
            "AI answer in {:.1} s: {answer}",
            started.elapsed().as_secs_f32()
        );
        let a = read_answer(&answer).expect("a doctrine in the answer");
        println!(
            "doctrine {}, why: {}\nwatch: {}",
            a.doctrine.name(),
            a.why,
            a.warn
        );
        assert!(!a.warn.is_empty(), "a warning for the watch");
    }
}
