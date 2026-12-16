//! Smartwatch at the top right, drawn as one (`setup_watch`): a strap from the screen's top edge through a metal
//! case with a side button down below it, and a black rounded screen with a header (the game's title and a
//! light for the AI: green ready, amber thinking or busy, red an error, grey off), the last message and, under
//! a thin line, the key hints with the AI's state and the dogs' current style.
//! The AI thinks through the local AI proxy (`ai`); F4 switches its model (`ai::MODELS`, remembered for the next start).
//! F9 downloads speech recognition (with progress). F10 asks for a tip: a random card of game knowledge that fits the
//! moment (`knowledge`), a random tone, something new. Enter opens a text line to ask anything (Enter sends,
//! Esc cancels; game keys are blocked while typing); holding Tab records the player's voice, which speech
//! recognition turns into the question. Every prompt carries the facts (time and how long until dawn or dusk,
//! health, artifacts, dogs within `NEAR`, what each chasing pack is doing, when the dogs last saw the player,
//! a rope) and the knowledge cards the question is about, so the player can ask how the
//! dogs, night, artifacts and tools work, plus the player's pets and every setting changed from
//! the design. A line that is a command changes the game and is confirmed instead: a simple one by the rules
//! at once (`commands::read`, which knows the game's kinds of creatures: "make the trees red", "turn the dogs
//! into spiders", "add giant spiders", "give the spiders ten legs", "spawn five spiders", "neon city"), any other or
//! compound wish ("make the dogs giant pink friendly bears") and a line the rules read only in part by the AI
//! agent, which sees every setting and answers with the changes (`agent_prompt`, `agent_reply`; waits up to
//! `ASK_WAIT` s); without the agent the rules' part is done and the watch names the words it did not
//! understand (`carry_all`, `in_one`). Commands are carried out by `carry_out` on the `GameState`: the old
//! ones directly, a `Command::Patch` through `game::apply` (confirmed with its report), a `Command::Game`
//! through `game::run` (save, load, list, delete, new game), a `Command::Act` through the creatures' order
//! queue (`dogs::Orders`: creatures called in front of the player, the living ones cleared). The facts name
//! the kinds of creatures and, with several kinds, how many of each are near. The title shows the game: "WATCH"
//! for the designed one, "WATCH - lava world" for a named one, with a star while it has unsaved changes.
//! Every message is read aloud (`Voice`): an AI answer once it is complete, a fixed sentence once no AI takes
//! the alert over; a typed question is not.
//! The watch also speaks up by itself (at most every `ALERT_GAP` s): at nightfall, when the player is badly hurt
//! with dogs near, when several dogs search nearby while the player hides, and when the director changes the dogs' style. The AI words alerts when it is free, else a fixed sentence.
//! Told at once: a group the player made angry, and a friendly pack it keeps hitting ("Careful: you are
//! hurting your friends, the bears.", `DogIntel::warned`).
//! It also advises from what it sees (`observe` every `OBSERVE_EVERY` s into `Notes`, `advice`): a pet under
//! attack and an earthquake coming (`QUAKE_WARN` s ahead) at once, then low health with nobody hunting, a
//! building with too little support around the player, a neutral being attacked near (save it to win it) and
//! friends to team up with when outnumbered, each once while it lasts and after a message stood `HOLD` s.
//! With nothing to warn of for `CALM_GAP` s and the AI free, the AI says one useful or interesting thing.
//! A question waits up to `ASK_WAIT` s while the AI is busy.
//! A scripted run (`script`) drives the watch without a keyboard and with the AI off: `Watch::send` is a typed
//! and sent line, `Watch::agent_says` an answer of the AI agent, `Watch::take_reply` the watch's answer to
//! either; a wish the rules do not understand and a question get a fixed answer at once (`NO_AGENT`,
//! `NO_ANSWER`).

use std::collections::HashMap;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;

use crate::ai::{Ai, MODELS, Status, missing_bytes};
use crate::arsenal::{Ammo, Rarity, WField};
use crate::artifacts::Found;
use crate::commands::{
    AGENT_SYSTEM, Action, Command, GameOp, Reading, SPAWN_MOST, agent_prompt, agent_reply,
    as_typed, asks_goal, asks_sides, changed, confirm, param_changed, read, wish_like,
};
use crate::daylight::{DayTime, sun_height};
use crate::destruction::{Havoc, QUAKE_WARN, QUAKE_WEAK};
use crate::director::{Director, Style};
use crate::dogs::{Dog, DogIntel, MOST_LIVING, Pet};
use crate::game::{GameState, Games, Snap};
use crate::knowledge::{Card, Moment, TONES, cards_for, tip_card};
use crate::level::{Level, Rng};
use crate::mic::Mic;
use crate::player::Player;
use crate::rivals::RivalIntel;
use crate::targets::{Blip, Killed, Kind, Shootable, Side, Sided, Sides};
use crate::tuning::{Knob, Tuning};
use crate::voice::Voice;
use crate::weapon::Gun;

pub struct WatchPlugin;

impl Plugin for WatchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Watch::default())
            .init_resource::<News>()
            .init_resource::<Notes>()
            .add_systems(Startup, setup_watch)
            .add_systems(PreUpdate, typing.after(InputSystems))
            .add_systems(
                Update,
                (keys, keep_reply, observe, alerts, ask, show, show_title).chain(),
            );
    }
}

/// Dogs within this distance count as near; several searching dogs are at least `SEARCHERS` within `SEARCH_NEAR`.
const NEAR: f32 = 60.0;
const SEARCHERS: usize = 3;
const SEARCH_NEAR: f32 = 40.0;
/// Badly hurt below this health.
const HURT: f32 = 30.0;
/// The watch's screen width; its bezel, the strap's width and the side button (px).
const WIDTH: f32 = 290.0;
const BEZEL: f32 = 7.0;
const STRAP: f32 = 180.0;
const BUTTON: (f32, f32) = (5.0, 26.0);
/// Longest typed question in characters.
pub(crate) const MAX_INPUT: usize = 120;
/// Seconds between two alerts at least; how long a question waits for a busy AI.
const ALERT_GAP: f32 = 120.0;
const ASK_WAIT: f32 = 60.0;
/// What the watch notices (`observe`): looked at every `OBSERVE_EVERY` s; a pet with an enemy within
/// `PET_DANGER` m is under attack, a neutral one losing hit points with an enemy within `ATTACK_NEAR` m is
/// attacked; friends (not pets) between `TEAM_NEAR` and `TEAM_FAR` m are worth teaming up with when
/// `OUTNUMBERED` hostile ones or more are near; health under `LOW_SHARE` of the full is low; an earthquake
/// is in the facts from `QUAKE_TELL` s before it.
const OBSERVE_EVERY: f32 = 0.5;
const PET_DANGER: f32 = 8.0;
const ATTACK_NEAR: f32 = 5.0;
const TEAM_NEAR: f32 = 25.0;
const TEAM_FAR: f32 = 200.0;
/// A weapon lying in the street nearer than this is in the facts, a rare or better one an alert, m.
const LOOT_NEAR: f32 = 60.0;
const OUTNUMBERED: usize = 3;
const LOW_SHARE: f32 = 0.35;
const QUAKE_TELL: f32 = 60.0;
/// A new alert of what the watch notices waits until the message shown has stood `HOLD` s; after
/// `CALM_GAP` s of the same message the AI (only the AI) says something useful or interesting.
const HOLD: f32 = 8.0;
const CALM_GAP: f32 = 150.0;
const SYSTEM: &str = "You are the smartwatch of a player in a survival game: a dark endless city, packs of \
stray dogs, other players. Apply the game facts to this very moment: pick what matters now, never list \
everything. Be specific and vary your words. Reply with one or two short sentences, plain text, no lists, no \
emojis.";

/// Shortest recording worth recognizing, in samples (0.3 s at 16 kHz).
const MIN_SPEECH: usize = 4_800;

/// The watch's answers while the AI is off (a scripted run): to a wish the rules do not understand, and to
/// a question.
const NO_AGENT: &str = "I do not understand that wish without the AI.";
const NO_ANSWER: &str = "I cannot answer questions without the AI.";
/// The answer to a wish that brings buildings down while they are indestructible.
const INDESTRUCTIBLE: &str =
    "The buildings are indestructible now; say make buildings destructible again.";

/// The watch's state: the shown message (or the AI's answer while it follows it), the text line being typed,
/// a question waiting for the AI, the last exchange, and what the alerts remember.
#[derive(Resource, Default)]
pub(crate) struct Watch {
    message: String,
    follow_ai: bool,
    typing: Option<String>,
    /// A question (the full prompt) and how long it has waited.
    pending: Option<(String, f32)>,
    /// A typed question to send, from the text line.
    submitted: Option<String>,
    last_question: Option<String>,
    cooldown: f32,
    /// What it told of what it notices (`advice`).
    told: Told,
    was_night: Option<bool>,
    hurt: bool,
    searched: bool,
    /// The last message read aloud.
    spoken: String,
    /// A recording waiting for speech recognition, and how long it has waited.
    listen: Option<(Vec<f32>, f32)>,
    /// A command line given to the AI agent, and how long it has waited for the answer.
    agent: Option<(String, f32)>,
    /// A scripted run sent a line or an agent's answer and waits for the watch's answer to it.
    sent: bool,
    /// That answer, until the scripted run takes it.
    reply: Option<String>,
}

impl Watch {
    /// A line as if typed into the text line and sent with Enter (a scripted run's `say`); `keys` takes it
    /// this frame, the answer comes with `take_reply`.
    pub(crate) fn send(&mut self, line: &str) {
        self.submitted = Some(line.trim().to_string());
        self.sent = true;
    }

    /// An answer as if the AI agent had given it to the wish `line` (a scripted run's `agent`): `keys`
    /// carries it out this frame, as it does when the AI is done thinking.
    pub(crate) fn agent_says(&mut self, ai: &mut Ai, line: &str, answer: &str) {
        ai.answer = answer.to_string();
        self.agent = Some((line.to_string(), 0.0));
        self.sent = true;
    }

    /// The watch's answer to what a scripted run sent last, once it is there.
    pub(crate) fn take_reply(&mut self) -> Option<String> {
        self.reply.take()
    }

    /// The message the watch shows.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

/// The title line as the watch shows it (for a scripted run's `expect-title`).
pub(crate) fn title(world: &mut World) -> String {
    world
        .query_filtered::<&Text, With<WatchTitle>>()
        .iter(world)
        .next()
        .map(|t| t.0.clone())
        .unwrap_or_default()
}

#[derive(Component)]
struct WatchTitle;

#[derive(Component)]
struct WatchStatus;

#[derive(Component)]
struct WatchText;

/// The AI's light in the watch's header.
#[derive(Component)]
struct WatchLight;

fn setup_watch(mut commands: Commands) {
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    let strap = Color::srgb(0.08, 0.085, 0.095);
    let strap_edge = Color::srgb(0.2, 0.21, 0.23);
    let metal = Color::srgb(0.2, 0.22, 0.25);
    let shine = Color::srgba(0.7, 0.75, 0.8, 0.7);
    // A piece of strap: `holes` punched in it, rounded at the free end (`down`: below the case).
    let band = |height: f32, holes: usize, down: bool| {
        let r = Val::Px(10.0);
        (
            Node {
                width: Val::Px(STRAP),
                height: Val::Px(height),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceEvenly,
                border: UiRect::horizontal(Val::Px(1.0)),
                border_radius: if down {
                    BorderRadius::bottom(r)
                } else {
                    BorderRadius::ZERO
                },
                ..default()
            },
            BackgroundColor(strap),
            BorderColor::all(strap_edge),
            Children::spawn(SpawnIter((0..holes).map(|_| {
                (
                    Node {
                        width: Val::Px(7.0),
                        height: Val::Px(7.0),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.02, 0.02, 0.025)),
                )
            }))),
        )
    };
    commands
        .spawn((Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },))
        .with_children(|w| {
            w.spawn(band(10.0, 0, false));
            // The case: a metal bezel round the screen, a button on its right side.
            w.spawn((
                Node {
                    padding: UiRect::all(Val::Px(BEZEL)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(24.0)),
                    ..default()
                },
                BackgroundColor(metal),
                BorderColor::all(shine),
            ))
            .with_children(|case| {
                case.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(-BUTTON.0),
                        top: Val::Percent(30.0),
                        width: Val::Px(BUTTON.0),
                        height: Val::Px(BUTTON.1),
                        border_radius: BorderRadius::right(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.32, 0.34, 0.37)),
                ));
                case.spawn((
                    Node {
                        width: Val::Px(WIDTH),
                        padding: UiRect::new(
                            Val::Px(14.0),
                            Val::Px(14.0),
                            Val::Px(10.0),
                            Val::Px(12.0),
                        ),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        border_radius: BorderRadius::all(Val::Px(17.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.015, 0.02, 0.94)),
                ))
                .with_children(|screen| {
                    // Header: the title and the AI's light.
                    screen
                        .spawn(Node {
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|head| {
                            head.spawn((
                                Text::new("WATCH"),
                                font(12.0),
                                TextColor(Color::srgb(0.5, 0.85, 0.95)),
                                WatchTitle,
                            ));
                            head.spawn((
                                Node {
                                    width: Val::Px(8.0),
                                    height: Val::Px(8.0),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.4, 0.4, 0.4)),
                                WatchLight,
                            ));
                        });
                    screen.spawn((
                        Text::new(""),
                        font(15.0),
                        TextColor(Color::srgb(0.92, 0.96, 0.96)),
                        WatchText,
                    ));
                    screen.spawn((
                        Node {
                            height: Val::Px(1.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.5, 0.85, 0.95, 0.25)),
                    ));
                    screen.spawn((
                        Text::new(""),
                        font(12.0),
                        TextColor(Color::srgb(0.55, 0.7, 0.75)),
                        WatchStatus,
                    ));
                });
            });
            w.spawn(band(46.0, 2, true));
        });
}

/// The text line: Enter opens it; while open, typed characters go into it and the game sees no keys.
fn typing(
    mut input: MessageReader<KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut watch: ResMut<Watch>,
) {
    let w = &mut *watch;
    let presses: Vec<KeyboardInput> = input
        .read()
        .filter(|k| k.state == ButtonState::Pressed)
        .cloned()
        .collect();
    let Some(line) = w.typing.as_mut() else {
        if presses
            .iter()
            .any(|k| k.key_code == KeyCode::Enter && !k.repeat)
        {
            w.typing = Some(String::new());
            keys.reset_all();
        }
        return;
    };
    let mut close: Option<bool> = None;
    for k in &presses {
        match &k.logical_key {
            Key::Enter => close = Some(true),
            Key::Escape => close = Some(false),
            Key::Backspace => {
                line.pop();
            }
            _ => {
                if let Some(t) = &k.text {
                    for c in t.chars().filter(|c| !c.is_control()) {
                        if line.chars().count() < MAX_INPUT {
                            line.push(c);
                        }
                    }
                }
            }
        }
    }
    keys.reset_all();
    match close {
        Some(true) => {
            let q = w.typing.take().unwrap_or_default();
            if !q.trim().is_empty() {
                w.submitted = Some(q.trim().to_string());
            }
        }
        Some(false) => w.typing = None,
        None => {}
    }
}

/// The saved game a line goes back to: a going-back verb ("bring back", "go back to", "return to", "play")
/// and then, after "my" / "the", exactly a saved game's name to the end of the line, any case.
fn back_to_saved(line: &str, saved: &[String]) -> Option<String> {
    let line = line
        .trim()
        .trim_end_matches(['.', '!'])
        .trim_end_matches(" please")
        .to_lowercase();
    let rest = ["bring back ", "go back to ", "return to ", "play "]
        .iter()
        .find_map(|v| line.strip_prefix(v))?;
    let rest = ["my ", "the "]
        .iter()
        .find_map(|a| rest.strip_prefix(a))
        .unwrap_or(rest)
        .trim();
    saved
        .iter()
        .find(|name| name.to_lowercase() == rest)
        .cloned()
}

/// Creatures by kind and other players in words: "3 bears, 1 rat, 2 players" (empty when none).
fn near_words(kinds: &[(String, u32)], players: usize) -> String {
    let mut list: Vec<String> = kinds
        .iter()
        .map(|(name, n)| match n {
            1 => format!("1 {name}"),
            n => format!("{n} {}", crate::creatures::plural(name)),
        })
        .collect();
    match players {
        0 => {}
        1 => list.push("1 player".into()),
        n => list.push(format!("{n} players")),
    }
    list.join(", ")
}

/// Names in words: "a", "a and b", "a, b and c".
fn and_list(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// Every group by the side it is on: (friends, neutral, enemies), each a list of "the spiders", "half of
/// the bears", "your pets". A kind that does not come by itself (it comes only when called, or the packs
/// are off) and has no creature living now (`living`) is left out: nobody of it is on any side.
fn side_lists(tuning: &Tuning, living: &[String]) -> [Vec<String>; 3] {
    let mut lists: [Vec<String>; 3] = Default::default();
    if tuning.get(Knob::Pets) >= 1.0 {
        lists[0].push("your pets".into());
    }
    let mut put = |who: String, sides: Sides| {
        for (i, side) in [Side::Friend, Side::Neutral, Side::Enemy]
            .iter()
            .enumerate()
        {
            let share = sides.share(*side);
            if share >= 0.999 {
                lists[i].push(format!("the {who}"));
            } else if (share - 0.5).abs() < 0.005 {
                lists[i].push(format!("half of the {who}"));
            } else if share > 0.0 {
                lists[i].push(format!("{:.0} % of the {who}", share * 100.0));
            }
        }
    };
    for kind in tuning.kinds() {
        let comes = kind.share > 0.0 && tuning.get(Knob::Dogs) > 0.0;
        if comes || living.contains(&kind.name) {
            put(kind.plural(), kind.sides);
        }
    }
    put("other players".into(), tuning.players());
    lists
}

/// The answer to "who is on my side?": every group by its side, and the friends and neutrals near.
fn sides_answer(tuning: &Tuning, intel: &DogIntel, rivals: &RivalIntel) -> String {
    let [friends, neutral, enemies] = side_lists(tuning, &intel.living);
    let near_friends = near_words(&intel.friends, rivals.friends);
    let mut text = Vec::new();
    // Friends called with a side of their own count, whatever their kind is.
    if !friends.is_empty() {
        text.push(format!("On your side: {}.", and_list(&friends)));
    } else if near_friends.is_empty() {
        text.push("Nobody is on your side.".to_string());
    }
    if !neutral.is_empty() {
        text.push(format!("Neutral: {}.", and_list(&neutral)));
    }
    if !enemies.is_empty() {
        text.push(format!("Against you: {}.", and_list(&enemies)));
    }
    if !near_friends.is_empty() {
        text.push(format!("Friends near you: {near_friends}."));
    }
    let near = near_words(&intel.neutrals, rivals.neutrals_near);
    if !near.is_empty() {
        text.push(format!("Neutral near you: {near}."));
    }
    // Enemies near count whatever their kind is (also creatures called as enemies).
    let near = near_words(&intel.near, rivals.enemies_near);
    if !near.is_empty() {
        text.push(format!("Enemies near you: {near}."));
    }
    text.join(" ")
}

/// What the watch knows about the moment, in words.
fn facts(
    (day, found, intel, tuning, games): (&DayTime, &Found, &DogIntel, &Tuning, &Games),
    (rivals, gun, notes): (&RivalIntel, Option<&Gun>, &Notes),
    player: &Player,
    eye: Vec3,
    blips: &Query<(&Blip, &GlobalTransform), Without<Killed>>,
) -> String {
    // Hostile creatures (not tame ones, not pets).
    let dogs = blips
        .iter()
        .filter(|(b, tf)| b.0 == Kind::Dog && !b.1 && tf.translation().distance(eye) < NEAR)
        .count();
    let pets = blips.iter().filter(|(b, _)| b.0 == Kind::Pet).count();
    let pets = if pets > 0 {
        format!(" My pets with me: {pets} ({}).", tuning.pet_kind().plural())
    } else {
        String::new()
    };
    // Who is on my side near me, and who stays out of it (only hostile ones count as hostile above).
    let mut sides = String::new();
    let friends = near_words(&intel.friends, rivals.friends);
    if !friends.is_empty() {
        sides += &format!(" Friends near me: {friends}.");
    }
    let neutrals = near_words(&intel.neutrals, rivals.neutrals_near);
    if !neutrals.is_empty() {
        sides += &format!(" Neutral near me: {neutrals}.");
    }
    // Who is on which side, every group.
    let [on, out, against] = side_lists(tuning, &intel.living);
    for (list, name) in [
        (on, "my friends"),
        (out, "neutral"),
        (against, "my enemies"),
    ] {
        if !list.is_empty() {
            sides += &format!(" Sides, {name}: {}.", and_list(&list));
        }
    }
    let fine = crate::params::changes();
    let changes = match (tuning.changes(), fine.is_empty()) {
        (c, true) => c,
        (c, false) if c.is_empty() => fine,
        (c, false) => format!("{c}, {fine}"),
    };
    let settings = if changes.is_empty() {
        String::new()
    } else {
        format!(" Settings changed from normal: {changes}.")
    };
    let minutes = (day.hour * 60.0) as u32;
    let night = if sun_height(day.hour) < 0.0 {
        "night"
    } else {
        "day"
    };
    // Real minutes until dawn (06:00) or dusk (18:00): a game day lasts 20 minutes.
    let (next, at) = if night == "night" {
        ("dawn", 6.0)
    } else {
        ("dusk", 18.0)
    };
    let until = ((at - day.hour).rem_euclid(24.0) * 20.0 / 24.0).ceil();
    let packs = if intel.packs.is_empty() {
        "No pack is chasing me.".to_string()
    } else {
        let list: Vec<String> = intel
            .packs
            .iter()
            .map(|(plan, n, d)| format!("{n} dogs, plan {plan}, nearest {d:.0} m"))
            .collect();
        format!("Chasing packs: {}.", list.join("; "))
    };
    let seen = intel
        .seen_ago
        .map(|s| format!(" The dogs saw me {s:.0} s ago."))
        .unwrap_or_default();
    // The hostile ones near by kind, when there are several kinds ("3 spiders, 2 dogs").
    let by_kind = if tuning.kinds().len() > 1 && !intel.near.is_empty() {
        let list: Vec<String> = intel
            .near
            .iter()
            .map(|(name, n)| match n {
                1 => format!("1 {name}"),
                n => format!("{n} {}", crate::creatures::plural(name)),
            })
            .collect();
        format!(" ({})", list.join(", "))
    } else {
        String::new()
    };
    format!(
        "Time {:02}:{:02} ({night}, {next} in {until:.0} min). Health {:.0} of {:.0}. Artifacts \
         carried: {}. Hostile {} within {NEAR:.0} m: {dogs}{by_kind}. {packs}{seen}{pets}{}{sides}{}{}{settings} {} {}",
        minutes / 60,
        minutes % 60,
        player.health,
        player.max_health(),
        found.0,
        tuning.kinds_text(),
        notes.text(),
        if player.rope.is_some() {
            " I am hanging on a rope."
        } else {
            ""
        },
        rivals.text(),
        weapon_facts(tuning, gun),
        games.describe(),
    )
}

/// The weapon in hand with its rounds and the weapons carried, for the facts: "In hand: the shotgun, 6 of 8
/// rounds. Weapons carried: pistol (key 1), artifact gun (key 2), shotgun (key 3)."
fn weapon_facts(tuning: &Tuning, gun: Option<&Gun>) -> String {
    let a = &tuning.arsenal;
    let held = a.equipped();
    let rounds = match (held.ammo, held.count(WField::Magazine)) {
        (Ammo::Artifacts, _) => "it fires carried artifacts".to_string(),
        (_, 0) => "it needs no rounds".to_string(),
        (_, mag) => {
            let now = gun.map_or(mag, |g| g.rounds_of(held));
            format!("{now} of {mag} rounds")
        }
    };
    let carried: Vec<String> = a
        .weapons()
        .iter()
        .map(|w| format!("{} (key {})", w.name, w.count(WField::Slot)))
        .collect();
    format!(
        "In hand: the {}, {rounds}. Weapons carried: {}.",
        held.name,
        carried.join(", ")
    )
}

/// Carries out a command and returns the watch's confirmation. A change of the game marks it as unsaved
/// (`GameState::touch`). What could not be done (an unknown creature, a value skipped, no room for more
/// creatures) is also added to `trouble`, for an answer that is not the confirmation (`agent_answer`).
fn carry_out(
    cmd: &Command,
    game: &mut GameState,
    player: &mut Player,
    trouble: &mut Vec<String>,
) -> String {
    let mut value = 0.0;
    // A setting asked beyond its range is held at its end, and the answer says so.
    let mut clamped = None;
    // An answer that says what was not done.
    let mut refused = |text: String| {
        trouble.push(text.clone());
        text
    };
    match cmd {
        Command::Patch(doc) => {
            let report = game.patch(doc);
            if !report.skipped.is_empty() {
                trouble.push(format!("I skipped: {}.", report.skipped.join("; ")));
            }
            return report.confirm();
        }
        Command::Game(op) => return game.run(op),
        Command::Say(text) => return text.clone(),
        Command::Act(Action::Rally) => {
            // The friends within reach, and those ordered by the same answer that are not made yet.
            let ordered = game.orders.rally_ordered(game.tuning.kinds());
            let coming = game.rally.call() + ordered;
            let said = confirm(cmd, coming as f32);
            if coming == 0 {
                return refused(said);
            }
            return said;
        }
        Command::Act(Action::Spawn { kind, count, side }) => {
            // The kind by its name as spoken; one that is not there yet but names a preset is made, to
            // come only when called.
            if game.tuning.find_kind(kind).is_none() && crate::creatures::base_of(kind).is_some() {
                game.patch(&serde_json::json!({"creatures": [{"name": kind, "share": 0}]}));
            }
            let Some(at) = game.tuning.find_kind(kind) else {
                return refused(format!("I know no creature called {kind}."));
            };
            let name = game.tuning.kinds()[at].name.clone();
            let count = (*count).clamp(1, SPAWN_MOST);
            // As many as there is room for.
            let came = game.orders.spawn_as(&name, count, *side);
            if came == 0 {
                return refused(format!(
                    "No room for more creatures: {MOST_LIVING} live already."
                ));
            }
            let said = confirm(
                &Command::Act(Action::Spawn {
                    kind: name,
                    count: came,
                    side: *side,
                }),
                0.0,
            );
            if came < count {
                return refused(format!(
                    "{said} No room for more: {MOST_LIVING} creatures live."
                ));
            }
            return said;
        }
        Command::Act(Action::ClearCreatures(kind)) => {
            let name = match kind {
                None => None,
                Some(kind) => match game.tuning.find_kind(kind) {
                    Some(at) => Some(game.tuning.kinds()[at].name.clone()),
                    None => return refused(format!("I know no creature called {kind}.")),
                },
            };
            game.orders.clear(name.as_deref());
            return confirm(&Command::Act(Action::ClearCreatures(name)), 0.0);
        }
        Command::Act(Action::ClearSide(side)) => {
            game.orders.clear_side(*side);
            return confirm(cmd, 0.0);
        }
        // Destruction: the blasts and demolitions start in the city (`destruction::Havoc`).
        Command::Act(Action::Blast(r)) => {
            game.havoc.blast(&game.level, &game.tuning, *r);
            return confirm(cmd, 0.0);
        }
        Command::Act(Action::BombKind { kind, radius }) => {
            let name = match kind {
                None => None,
                Some(kind) => match game.tuning.find_kind(kind) {
                    Some(at) => Some(game.tuning.kinds()[at].name.clone()),
                    None => {
                        return refused(format!(
                            "There are no {}.",
                            crate::creatures::plural(kind)
                        ));
                    }
                },
            };
            let hit = game
                .havoc
                .bomb(&game.level, &game.tuning, name.as_deref(), *radius);
            let said = confirm(
                &Command::Act(Action::BombKind {
                    kind: name,
                    radius: *radius,
                }),
                f32::from(u8::from(hit)),
            );
            return if hit { said } else { refused(said) };
        }
        Command::Act(Action::DestroyBuilding | Action::LevelCity)
            if !game.tuning.on(Knob::Destructible) =>
        {
            return refused(INDESTRUCTIBLE.into());
        }
        Command::Act(Action::DestroyBuilding) => {
            let hit = game.havoc.destroy_in_view(&game.level, &game.tuning);
            let said = confirm(cmd, f32::from(u8::from(hit)));
            return if hit { said } else { refused(said) };
        }
        Command::Act(Action::LevelCity) => {
            let n = game.havoc.level_city(&game.level, &game.tuning);
            let said = confirm(cmd, n as f32);
            return if n > 0 { said } else { refused(said) };
        }
        Command::Act(Action::Earthquake(strength)) => {
            game.havoc.earthquake(&game.level, &game.tuning, *strength);
            return confirm(cmd, 0.0);
        }
        Command::Act(Action::Meteors { count, strike }) => {
            game.havoc.meteors(&game.level, *count, *strike);
            return confirm(cmd, 0.0);
        }
        Command::Act(Action::RebuildCity) => {
            game.havoc.rebuild();
            return confirm(cmd, 0.0);
        }
        // A teleport: the player lands where `teleport::target` finds room, or the answer says why not.
        Command::Act(Action::Teleport(place)) => {
            let size = game.tuning.get(Knob::PlayerSize);
            let here = crate::teleport::Here {
                feet: player.feet(),
                eye: player.feet() + Vec3::Y * player.eye_height(),
                view: player.view(),
                body: crate::player::body_of(size),
                fly: game.tuning.on(Knob::Fly) || game.tuning.on(Knob::Ghost),
            };
            return match crate::teleport::target(&game.level, *place, here, &game.calls.lying) {
                Ok((feet, words)) => {
                    player.place(feet);
                    format!("Done. {words}")
                }
                Err(why) => refused(why),
            };
        }
        // Things on call: as many as there is room for, and the answer says how many came.
        Command::Act(Action::Call { thing, count, side }) => {
            let side = side.filter(|_| thing.sided());
            let fit = match thing {
                crate::calls::Thing::Sticks => {
                    (*count).min(crate::lightsticks::most(&game.tuning) as u32)
                }
                _ => *count,
            };
            let came = game.calls.order(*thing, fit, side);
            let said = confirm(
                &Command::Act(Action::Call {
                    thing: *thing,
                    count: came,
                    side,
                }),
                came as f32,
            );
            if came == 0 {
                return refused(said);
            }
            if came < *count {
                return refused(format!("{said} No room for more."));
            }
            return said;
        }
        Command::Act(Action::Clear(thing)) => {
            let n = game.calls.clear(*thing);
            let said = confirm(cmd, n as f32);
            return if n == 0 { refused(said) } else { said };
        }
        Command::Act(Action::RestartRound) => {
            game.round.restart();
            return confirm(cmd, 0.0);
        }
        Command::Act(Action::Flashlight(on)) => {
            let already = game.flashlight.0 == *on;
            game.flashlight.0 = *on;
            return confirm(cmd, f32::from(u8::from(already)));
        }
        Command::TreeColor(c) => {
            game.look.color = c.map(|(_, color)| color);
            game.look.haunted = true;
            game.look.dirty = true;
        }
        Command::TreesStill(still) => game.look.haunted = !still,
        Command::Time(_, hour) => game.day.hour = *hour,
        Command::Tune(k, c) => {
            let v = changed(*k, game.tuning.get(*k), *c);
            game.tuning.set(*k, v);
            value = game.tuning.get(*k);
            if (v - value).abs() > 1e-4 {
                clamped = Some(if v > value {
                    "the highest it goes"
                } else {
                    "the lowest it goes"
                });
            }
        }
        Command::Param(i, c) => {
            value = crate::params::set(*i, param_changed(*i, crate::params::get(*i), *c));
        }
        Command::Heal => player.health = player.max_health(),
        Command::GiveArtifacts(n) => game.found.0 += n,
        Command::ResetAll => game.reset(),
        Command::Species(s) => game.tuning.set_species(*s),
        Command::CreatureColor(c) => game.tuning.paint_creatures(c.map(|c| c.1)),
        Command::EyeColor(c) => game.tuning.paint_eyes(c.map(|c| c.1)),
    }
    game.touch();
    // Pets of a chosen kind are named by it.
    if let (Command::Tune(Knob::Pets, _), Some(_)) = (cmd, game.tuning.pet_choice())
        && value >= 1.0
    {
        let kind = game.tuning.pet_kind();
        return if value == 1.0 {
            format!(
                "Done. A pet {} is coming to you: it fights for you.",
                kind.name
            )
        } else {
            format!(
                "Done. {value:.0} pet {} follow you and fight for you.",
                kind.plural()
            )
        };
    }
    let said = confirm(cmd, value);
    match clamped {
        Some(note) => format!("{} ({note}).", said.trim_end_matches('.')),
        None => said,
    }
}

/// Carries out what the rules read in a line, in order, and returns the watch's answer: the confirmations
/// in one go ("Done. New kind: spiders, they come only when called. Five spiders are in front of you."), and
/// the words the rules did not understand, when there are any (the AI agent was not there to read them).
fn carry_all(reading: &Reading, game: &mut GameState, player: &mut Player) -> String {
    let before = game.snapshot();
    let said: Vec<String> = reading
        .commands
        .iter()
        .map(|cmd| carry_out(cmd, game, player, &mut Vec::new()))
        .collect();
    remember(game, before, &reading.commands);
    in_one(&said, &reading.rest)
}

/// Remembers a line carried out for undo (`game::Games::record`), unless it was an undo or redo itself;
/// a line that did something in the world (creatures came or died, healing, time) is told apart, as that
/// cannot be undone.
fn remember(game: &mut GameState, before: Snap, cmds: &[Command]) {
    if cmds
        .iter()
        .any(|c| matches!(c, Command::Game(GameOp::Undo | GameOp::Redo)))
    {
        return;
    }
    let acted = cmds.iter().any(|c| {
        matches!(
            c,
            Command::Act(_) | Command::Heal | Command::GiveArtifacts(_) | Command::Time(..)
        )
    });
    game.record(before, acted);
    // Damage in the city stays: its undo says so.
    if cmds
        .iter()
        .any(|c| matches!(c, Command::Act(a) if a.damages()))
    {
        game.games.bypass_change_detection().damaged();
    }
    // A rebuild stays too, and so does the damage it repaired.
    if cmds
        .iter()
        .any(|c| matches!(c, Command::Act(Action::RebuildCity)))
    {
        game.games.bypass_change_detection().rebuilt();
    }
}

/// Several confirmations as one answer: "Done." only once, a part that changed nothing ("spawn five giant
/// spiders" when the spiders are giant already) left out next to one that did something, and the words nobody
/// understood at the end.
fn in_one(said: &[String], rest: &[String]) -> String {
    let did: Vec<&String> = said
        .iter()
        .filter(|s| !s.starts_with("Nothing to change"))
        .collect();
    let said: Vec<&String> = match did.is_empty() {
        true => said.iter().take(1).collect(),
        false => did,
    };
    let mut text = String::new();
    for said in said {
        let said = match text.is_empty() {
            true => said.as_str(),
            false => said.strip_prefix("Done. ").unwrap_or(said),
        };
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(said);
    }
    if !rest.is_empty() {
        text.push_str(&format!(" I did not understand: {}.", rest.join(" ")));
    }
    text
}

/// Carries out the AI agent's answer to a wish. The message for the player: the agent's sentence, with the
/// result of a game operation after it (the agent cannot know whether a game was found) and what could not
/// be done (an unknown creature, a skipped value: the agent's sentence does not know of it); without a
/// sentence the confirmations.
fn agent_answer(answer: &str, game: &mut GameState, player: &mut Player) -> String {
    let (cmds, say) = agent_reply(answer);
    let before = game.snapshot();
    let mut done = Vec::new();
    let mut results = Vec::new();
    for cmd in &cmds {
        let mut trouble = Vec::new();
        let text = carry_out(cmd, game, player, &mut trouble);
        if matches!(cmd, Command::Game(_)) {
            results.push(text.clone());
        }
        // Where a teleport put the player: the agent's sentence cannot know it.
        if matches!(cmd, Command::Act(Action::Teleport(_))) && trouble.is_empty() {
            results.push(text.trim_start_matches("Done. ").to_string());
        }
        results.append(&mut trouble);
        done.push(text);
    }
    remember(game, before, &cmds);
    // A change of the city's form rebuilds the world: the agent's sentence does not know it.
    if done
        .iter()
        .any(|t| t.to_lowercase().contains(crate::game::REBUILT))
    {
        results.push(format!(
            "{}.",
            crate::commands::capital(crate::game::REBUILT)
        ));
    }
    match (say, done.is_empty()) {
        (Some(say), _) if results.is_empty() => say,
        (Some(say), _) => format!("{say} {}", results.join(" ")),
        (None, false) => done.join(" "),
        (None, true) => "I could not change that.".into(),
    }
}

/// The knowledge cards as prompt text.
fn knowledge(cards: &[&Card]) -> String {
    cards
        .iter()
        .map(|c| format!(" Game facts on {}: {}", c.topic, c.text))
        .collect()
}

/// F9 download, F10 tip, Tab talk, a typed or spoken question: each becomes a pending prompt with the facts
/// and the knowledge it needs.
#[allow(clippy::too_many_arguments)]
fn keys(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut ai: ResMut<Ai>,
    mut mic: ResMut<Mic>,
    mut watch: ResMut<Watch>,
    mut game: GameState,
    (intel, rivals, gun, notes): (Res<DogIntel>, Res<RivalIntel>, Option<Res<Gun>>, Res<Notes>),
    player: Single<(&mut Player, &Transform)>,
    blips: Query<(&Blip, &GlobalTransform), Without<Killed>>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng(time.elapsed().as_nanos() as u64 ^ 0x5EED));
    if keys.just_pressed(KeyCode::F9) {
        ai.download();
    }
    // F4: the next model, at once (the next request uses it).
    if keys.just_pressed(KeyCode::F4) {
        let m = (ai.model + 1) % MODELS.len();
        ai.switch(m);
        watch.message = format!("Thinking with {} now.", MODELS[m].0);
        watch.follow_ai = false;
    }
    let (mut player, camera) = player.into_inner();
    let player = &mut *player;
    let facts = facts(
        (&game.day, &game.found, &intel, &game.tuning, &game.games),
        (&rivals, gun.as_deref(), &notes),
        player,
        camera.translation,
        &blips,
    );
    let w = &mut *watch;

    // Push-to-talk: hold Tab, speak, release; the recording goes to speech recognition.
    if keys.just_pressed(KeyCode::Tab) && ai.hears {
        mic.start();
    }
    if keys.just_released(KeyCode::Tab) {
        mic.stop();
    }
    match mic.take() {
        Some(Ok(samples)) if samples.len() >= MIN_SPEECH => w.listen = Some((samples, 0.0)),
        Some(Ok(_)) => {}
        Some(Err(e)) => {
            w.message = format!("Microphone: {e}");
            w.follow_ai = false;
        }
        None => {}
    }
    // The recording waits for a free AI (up to `ASK_WAIT` s).
    if let Some((_, waited)) = w.listen.as_mut() {
        *waited += time.delta_secs();
        let late = *waited > ASK_WAIT;
        if ai.hears && ai.status == Status::Ready {
            if let Some((samples, _)) = w.listen.take() {
                ai.transcribe(samples);
                w.message = "> ...".into();
                w.follow_ai = false;
            }
        } else if late {
            w.listen = None;
        }
    }
    if let Some(heard) = ai.heard.take() {
        if heard.trim().is_empty() {
            w.message = "I did not catch that.".into();
            w.follow_ai = false;
        } else {
            w.submitted = Some(heard);
        }
    }

    // The AI agent's answer to a command: its changes carried out, its sentence (else the confirmations).
    if let Some((_, waited)) = w.agent.as_mut() {
        *waited += time.delta_secs();
        if ai.status != Status::Thinking {
            w.agent = None;
            w.message = agent_answer(&ai.answer, &mut game, player);
            w.follow_ai = false;
        } else if *waited > ASK_WAIT {
            w.agent = None;
        }
    }

    if keys.just_pressed(KeyCode::F10) {
        let moment = Moment {
            night: sun_height(game.day.hour) < 0.0,
            dogs_near: blips
                .iter()
                .filter(|(b, tf)| {
                    b.0 == Kind::Dog && !b.1 && tf.translation().distance(camera.translation) < NEAR
                })
                .count(),
            seen_lately: intel.seen_ago.is_some(),
            artifacts: game.found.0,
            hurt: player.health < HURT * 2.0,
            on_rope: player.rope.is_some(),
        };
        let card = tip_card(&moment, rng);
        let tone = TONES[rng.below(TONES.len() as u32) as usize];
        w.pending = Some((
            format!(
                "{facts}{} Give me one fresh, specific tip about {} for this very moment, {tone}. Not just \
                 \"hide\" or \"stay low\".",
                knowledge(&[card]),
                card.topic
            ),
            0.0,
        ));
    }
    if let Some(q) = w.submitted.take() {
        // A simple command changes the game at once by the rules; any other command and every compound wish
        // goes to the AI agent (the rules too when the AI is busy); anything else is a question.
        // Who is on which side: answered from the sides of all groups, at once.
        if asks_sides(&q) {
            w.message = sides_answer(&game.tuning, &intel, &rivals);
            w.follow_ai = false;
            return;
        }
        // The goal of the game: answered from its rules and the round's progress, at once.
        if asks_goal(&q) {
            w.message = crate::rules::goal_answer(&game.tuning.rules, &game.round);
            w.follow_ai = false;
            return;
        }
        let mut rule = read(&q, &game.tuning);
        // "bring back my lava town": a saved game named after a going-back verb is loaded, whatever the
        // rules made of its words ("lava" is a palette too).
        if let Some(name) = back_to_saved(&q, &game.games.list()) {
            rule = Reading {
                commands: vec![Command::Game(GameOp::Load(name))],
                whole: true,
                rest: Vec::new(),
            };
        }
        // The words not read are named as the player typed them.
        rule.rest = as_typed(&q, &rule.rest);
        // What the rules did not read whole is the agent's: a compound wish, a command they do not know.
        let for_agent =
            !rule.whole && (!rule.commands.is_empty() || !rule.rest.is_empty() || wish_like(&q));
        if for_agent && ai.status == Status::Ready {
            let (parts, games) = game.split();
            if ai.ask(AGENT_SYSTEM, &agent_prompt(&parts, games, &q)) {
                w.message = format!("> {q}");
                w.follow_ai = false;
                w.agent = Some((q, 0.0));
                return;
            }
        }
        if !rule.commands.is_empty() {
            w.message = carry_all(&rule, &mut game, player);
            w.follow_ai = false;
            return;
        }
        // With the AI off (a scripted run) nobody else takes the line: the watch says so at once, with
        // the words the rules did not know when they read the rest.
        if ai.status == Status::Off {
            w.message = match (for_agent, rule.rest.is_empty()) {
                (true, false) => {
                    format!("{NO_AGENT} I did not understand: {}.", rule.rest.join(" "))
                }
                (true, true) => NO_AGENT.into(),
                (false, _) => NO_ANSWER.into(),
            };
            w.follow_ai = false;
            return;
        }
        let earlier = w
            .last_question
            .as_ref()
            .map(|lq| {
                format!(
                    " Earlier I asked: \"{lq}\" and you said: \"{}\".",
                    w.message
                )
            })
            .unwrap_or_default();
        let cards = cards_for(&q);
        w.pending = Some((
            format!(
                "{facts}{}{}{earlier} My question: {q}",
                knowledge(&cards),
                fine_list(&q)
            ),
            0.0,
        ));
        w.message = format!("> {q}");
        w.follow_ai = false;
        w.last_question = Some(q);
    }
}

/// Keeps the watch's answer to what a scripted run sent this frame (`Watch::send`, `Watch::agent_says`) apart
/// from the message: an alert later in the same frame may replace that.
fn keep_reply(mut watch: ResMut<Watch>) {
    if watch.sent {
        watch.sent = false;
        watch.reply = Some(watch.message.clone());
    }
}

/// The fine parameters a question is about, with values and meanings (the player can ask what to change).
fn fine_list(q: &str) -> String {
    let list: Vec<String> = crate::params::relevant(q, 12)
        .into_iter()
        .map(|i| {
            let d = &crate::params::DEFS[i];
            format!(
                "{} = {} ({})",
                d.id.replace('_', " "),
                crate::params::short(crate::params::get(i)),
                d.meaning
            )
        })
        .collect();
    if list.is_empty() {
        String::new()
    } else {
        format!(
            " Game parameters I can change by saying \"set <name> to <value>\": {}.",
            list.join("; ")
        )
    }
}

/// What happened in the world that the watch tells by itself (new creatures, creatures or players that
/// changed sides), oldest first: one a time, right away.
#[derive(Resource, Default)]
pub(crate) struct News(pub(crate) Vec<String>);

/// What the watch notices around the player (`observe`), for its alerts (`advice`) and every prompt's
/// facts.
#[derive(Resource, Default)]
pub(crate) struct Notes {
    /// Seconds until an earthquake that comes by itself.
    quake_in: Option<f32>,
    /// A pet under attack: its kind, how many enemies, how far and which way.
    pet: Option<(String, usize, f32, &'static str)>,
    /// The nearest neutral one being attacked: what it is, how far and which way.
    neutral: Option<(String, f32, &'static str)>,
    /// The nearest friends (not pets) when none is near: what they are, how far and which way.
    friends: Option<(String, f32, &'static str)>,
    /// The share of its walls the building over the player stands on.
    shelter: Option<f32>,
    /// The nearest weapon lying in the streets within `LOOT_NEAR`: its name, rarity, how far and which way.
    loot: Option<(String, Rarity, f32, &'static str)>,
}

impl Notes {
    /// In words, for the facts.
    fn text(&self) -> String {
        let mut out = String::new();
        if let Some(s) = self.quake_in.filter(|s| *s <= QUAKE_TELL) {
            out += &format!(" An earthquake comes in about {s:.0} s.");
        }
        if let Some((kind, n, d, dir)) = &self.pet {
            out += &format!(" My pet {kind} is attacked by {n} enemies {d:.0} m to the {dir}.");
        }
        if let Some((what, d, dir)) = &self.neutral {
            out += &format!(
                " A neutral {what} is being attacked {d:.0} m to the {dir}; saving it wins it over."
            );
        }
        if let Some((what, d, dir)) = &self.friends {
            out += &format!(" Nearest friends: {what}, {d:.0} m to the {dir}.");
        }
        if let Some(s) = self.shelter.filter(|s| *s < 0.95) {
            out += &format!(
                " The building I am in stands on {:.0} % of its walls.",
                s * 100.0
            );
        }
        if let Some((name, rarity, d, dir)) = &self.loot {
            out += &format!(
                " A {} {name} lies in the street {d:.0} m to the {dir}; walking into it takes it.",
                rarity.name()
            );
        }
        out
    }
}

/// The compass direction from `from` to `to` in words (north is -z, east +x).
fn compass(from: Vec3, to: Vec3) -> &'static str {
    const WORDS: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    let d = to - from;
    let deg = d.x.atan2(-d.z).to_degrees().rem_euclid(360.0);
    WORDS[((deg + 22.5) / 45.0) as usize % 8]
}

/// Looks around every `OBSERVE_EVERY` s (`Notes`): the next earthquake, the pet under attack with the most
/// enemies on it, the nearest neutral one losing hit points with an enemy at it, the nearest friends when
/// none is near, the building over the player.
#[allow(clippy::type_complexity)]
fn observe(
    time: Res<Time>,
    mut notes: ResMut<Notes>,
    (havoc, level): (Res<Havoc>, Res<Level>),
    player: Single<&Transform, With<Player>>,
    living: Query<
        (
            Entity,
            &GlobalTransform,
            &Sided,
            &Shootable,
            &Blip,
            Option<&Dog>,
            Has<Pet>,
        ),
        (Without<Killed>, Without<Player>),
    >,
    loot: Query<&crate::loot::Pickup>,
    (mut every, mut was_hp): (Local<f32>, Local<HashMap<Entity, f32>>),
) {
    *every -= time.delta_secs();
    if *every > 0.0 {
        return;
    }
    *every = OBSERVE_EVERY;
    let eye = player.translation;
    let name = |blip: &Blip, dog: Option<&Dog>| match (blip.0, dog) {
        (Kind::Rival, _) => "other player".to_string(),
        (_, Some(d)) => d.kind().to_string(),
        (_, None) => "creature".to_string(),
    };
    let mut hp = HashMap::new();
    let all: Vec<(Vec3, Side, String, bool, bool)> = living
        .iter()
        .map(|(e, tf, sided, s, blip, dog, pet)| {
            let hurt = was_hp.get(&e).is_some_and(|h| s.hp < h - 0.01);
            hp.insert(e, s.hp);
            (tf.translation(), sided.side, name(blip, dog), pet, hurt)
        })
        .collect();
    *was_hp = hp;
    let enemies: Vec<Vec3> = all
        .iter()
        .filter(|a| a.1 == Side::Enemy)
        .map(|a| a.0)
        .collect();
    let attackers = |p: Vec3, r: f32| enemies.iter().filter(|e| e.distance(p) < r).count();
    let away = |p: Vec3| (p.distance(eye), compass(eye, p));
    notes.quake_in = havoc.quake_in();
    notes.pet = all
        .iter()
        .filter(|a| a.3)
        .filter_map(|a| {
            let n = attackers(a.0, PET_DANGER);
            let (d, dir) = away(a.0);
            (n > 0).then(|| (a.2.clone(), n, d, dir))
        })
        .max_by_key(|p| p.1);
    let nearest = |list: Vec<&(Vec3, Side, String, bool, bool)>| {
        list.into_iter()
            .min_by(|a, b| a.0.distance(eye).total_cmp(&b.0.distance(eye)))
            .map(|a| {
                let (d, dir) = away(a.0);
                (a.2.clone(), d, dir)
            })
    };
    notes.neutral = nearest(
        all.iter()
            .filter(|a| {
                a.1 == Side::Neutral
                    && a.4
                    && a.0.distance(eye) < NEAR
                    && attackers(a.0, ATTACK_NEAR) > 0
            })
            .collect(),
    );
    notes.friends = nearest(all.iter().filter(|a| a.1 == Side::Friend && !a.3).collect())
        .filter(|f| (TEAM_NEAR..TEAM_FAR).contains(&f.1));
    notes.shelter = level
        .raycast(eye, Vec3::Y, 40.0)
        .and_then(|_| level.support_at(eye));
    notes.loot = loot
        .iter()
        .filter(|p| p.base.distance(eye) < LOOT_NEAR)
        .min_by(|a, b| a.base.distance(eye).total_cmp(&b.base.distance(eye)))
        .map(|p| {
            let (d, dir) = away(p.base);
            (p.name().to_string(), p.rarity(), d, dir)
        });
}

/// What the watch told of what it notices: each is told once when it starts.
#[derive(Default)]
struct Told {
    pet: bool,
    quake: bool,
    low: bool,
    shaky: bool,
    neutral: bool,
    friends: bool,
    loot: bool,
}

/// An alert: the situation to give the AI (in the player's words) and the sentence shown without it.
#[derive(Debug)]
struct Alert {
    ai: String,
    plain: String,
}

/// The newest thing worth telling of what the watch notices (`Notes`), most urgent first: a pet under
/// attack, an earthquake about to hit (both urgent), low health with nothing hunting (`hunted` hostile ones
/// near), the building over the player about to come down, a neutral one being attacked (save it, it
/// becomes a friend), friends to team up with when outnumbered. Each once when it starts (`told`); the
/// ones that are not urgent only when the alerts' gap is over (`ready`).
fn advice(notes: &Notes, low: bool, hunted: usize, ready: bool, told: &mut Told) -> Option<Alert> {
    let outnumbered = hunted >= OUTNUMBERED;
    // What is over may be told again when it comes back.
    told.pet &= notes.pet.is_some();
    told.quake &= notes.quake_in.is_some_and(|s| s <= QUAKE_WARN + 1.0);
    told.low &= low;
    told.shaky &= notes.shelter.is_some_and(|s| s < QUAKE_WEAK);
    told.neutral &= notes.neutral.is_some();
    told.friends &= notes.friends.is_some() && outnumbered;
    told.loot &= notes.loot.is_some();
    if let Some((kind, n, d, dir)) = &notes.pet
        && !told.pet
    {
        told.pet = true;
        let who = if *n == 1 { "an enemy" } else { "enemies" };
        return Some(Alert {
            ai: format!("My pet {kind} is under attack by {who} ({n}), {d:.0} m to the {dir}."),
            plain: format!("Your {kind} is under attack {d:.0} m to the {dir}. Help it!"),
        });
    }
    if let Some(s) = notes.quake_in
        && s <= QUAKE_WARN + 0.5
        && !told.quake
    {
        told.quake = true;
        let inside = notes.shelter.map_or(String::new(), |sh| {
            format!(
                " I am in a building that stands on {:.0} % of its walls.",
                sh * 100.0
            )
        });
        return Some(Alert {
            ai: format!("An earthquake will hit in about {s:.0} seconds.{inside}"),
            plain: format!(
                "An earthquake is coming in about {s:.0} s. Get out into the open, away from \
                 damaged buildings."
            ),
        });
    }
    if !ready {
        return None;
    }
    if low && hunted == 0 && !told.low {
        told.low = true;
        return Some(Alert {
            ai: "My health is low and nothing is hunting me right now.".into(),
            plain: "Your health is low. Hide somewhere quiet and let it come back.".into(),
        });
    }
    if let Some(sh) = notes.shelter
        && sh < QUAKE_WEAK
        && !told.shaky
    {
        told.shaky = true;
        return Some(Alert {
            ai: format!(
                "The building I am in stands on only {:.0} % of its walls; it may come down.",
                sh * 100.0
            ),
            plain: "This building has lost most of its walls. Get out before it comes down.".into(),
        });
    }
    if let Some((what, d, dir)) = &notes.neutral
        && !told.neutral
    {
        told.neutral = true;
        return Some(Alert {
            ai: format!(
                "A neutral {what} is being attacked {d:.0} m to the {dir}; if I save it, it becomes my \
                 friend."
            ),
            plain: format!(
                "A {what} is being attacked {d:.0} m to the {dir}. Save it and it will be your friend."
            ),
        });
    }
    if let Some((what, d, dir)) = &notes.friends
        && outnumbered
        && !told.friends
    {
        told.friends = true;
        return Some(Alert {
            ai: format!("I am outnumbered; friendly {what}s are {d:.0} m to the {dir}."),
            plain: format!("Friends are {d:.0} m to the {dir}: team up with them."),
        });
    }
    if let Some((name, rarity, d, dir)) = &notes.loot
        && *rarity >= Rarity::Rare
        && !told.loot
    {
        told.loot = true;
        let rarity = rarity.name();
        return Some(Alert {
            ai: format!("A {rarity} weapon, a {name}, lies in the street {d:.0} m to the {dir}."),
            plain: format!("A {rarity} {name} lies {d:.0} m to the {dir}. Go and take it."),
        });
    }
    None
}

/// The watch speaks up by itself: nightfall, badly hurt with dogs near, dogs searching while the player hides,
/// a new dog style; what it notices
/// (`advice`: a pet under attack, an earthquake coming, low health, a building about to fall, a neutral one
/// to save, friends to team up with, a rare weapon lying near), once the shown message stood `HOLD` s; and with the AI free and
/// nothing said for `CALM_GAP` s, something useful or interesting the AI picks from the facts.
#[allow(clippy::too_many_arguments)]
fn alerts(
    time: Res<Time>,
    mut watch: ResMut<Watch>,
    mut director: ResMut<Director>,
    level: Res<Level>,
    (day, found, mut intel, tuning): (Res<DayTime>, Res<Found>, ResMut<DogIntel>, Res<Tuning>),
    (games, gun): (Res<Games>, Option<Res<Gun>>),
    mut rivals: ResMut<RivalIntel>,
    player: Single<(&Player, &Transform)>,
    blips: Query<(&Blip, &GlobalTransform), Without<Killed>>,
    mut squad_was: Local<bool>,
    mut news: ResMut<News>,
    (notes, ai, mut shown): (Res<Notes>, Res<Ai>, Local<(String, f32)>),
) {
    let w = &mut *watch;
    w.cooldown -= time.delta_secs();
    // How long the message shown has stood.
    if shown.0 != w.message {
        *shown = (w.message.clone(), 0.0);
    } else {
        shown.1 += time.delta_secs();
    }
    let (player, camera) = *player;
    let eye = camera.translation;
    let night = sun_height(day.hour) < 0.0;
    let nightfall = w.was_night == Some(false) && night;
    w.was_night = Some(night);
    let dogs_within = |r: f32| {
        blips
            .iter()
            .filter(|(b, tf)| b.0 == Kind::Dog && !b.1 && tf.translation().distance(eye) < r)
            .count()
    };
    let hurt = !player.dead && player.health < HURT && dogs_within(NEAR) > 0;
    let hiding = player.crouched() || level.raycast(eye, Vec3::Y, 8.0).is_some();
    let searched = hiding && dogs_within(SEARCH_NEAR) >= SEARCHERS;
    // Each condition alerts once when it starts.
    let new_hurt = hurt && !w.hurt;
    let new_searched = searched && !w.searched;
    (w.hurt, w.searched) = (hurt, searched);
    // An enemy squad starts to close in on the player.
    let squad = rivals.squad >= 2 && rivals.plan != crate::rivals::Plan::None;
    let new_squad = squad && !*squad_was;
    *squad_was = squad;

    // An enemy squad clears out of the player's building to bring it down: told at once.
    if std::mem::take(&mut rivals.demolish) {
        w.message =
            "The enemies are leaving your building: they are going to blow it up. Get out!".into();
        w.follow_ai = false;
        return;
    }
    // The enemy squad changed its doctrine (`coach`).
    if let Some(news) = rivals.doctrine_news.take() {
        w.message = news;
        w.follow_ai = false;
        return;
    }
    // A neutral group the player provoked: told when it happens.
    let angry = std::mem::take(&mut intel.angry);
    let players = std::mem::take(&mut rivals.angry);
    if !angry.is_empty() || players {
        let mut who: Vec<String> = angry
            .iter()
            .map(|k| format!("the {}", crate::creatures::plural(k)))
            .collect();
        if players {
            who.push("the other players".into());
        }
        w.message = format!("You made {} angry.", and_list(&who));
        w.follow_ai = false;
        return;
    }
    // A friendly pack the player keeps hitting warns (friendly fire): told when it happens.
    let warned = std::mem::take(&mut intel.warned);
    if !warned.is_empty() {
        let who: Vec<String> = warned
            .iter()
            .map(|k| format!("the {}", crate::creatures::plural(k)))
            .collect();
        w.message = format!(
            "Careful: you are hurting your friends, {}. Hit them more and they turn on you.",
            and_list(&who)
        );
        w.follow_ai = false;
        return;
    }
    // News of the world, one a time.
    if !news.0.is_empty() {
        w.message = news.0.remove(0);
        w.follow_ai = false;
        return;
    }
    // A new dog style is told in a fixed sentence (not more often than the alerts; the state line shows it).
    if let Some(style) = director.announce.take()
        && w.cooldown <= 0.0
    {
        w.message = match style {
            Style::Hunters => "The packs are growing and rushing in: they hunt you openly now.",
            Style::Stalkers => "The dogs went quiet: they stalk and surround you without a sound.",
            Style::Lull => "The packs pulled back for now. Use the calm to heal and collect.",
            Style::Balanced => "The dogs are back to their usual ways.",
        }
        .to_string();
        w.follow_ai = false;
        w.cooldown = ALERT_GAP;
        return;
    }
    if w.pending.is_some() {
        return;
    }
    let ready = w.cooldown <= 0.0;
    let facts_now = || {
        facts(
            (&day, &found, &intel, &tuning, &games),
            (&rivals, gun.as_deref(), &notes),
            player,
            eye,
            &blips,
        )
    };
    // What the watch notices, once the message shown has stood a while (badly hurt with dogs near first).
    let low = !player.dead && player.health < LOW_SHARE * player.max_health();
    if !(ready && new_hurt)
        && shown.1 >= HOLD
        && let Some(alert) = advice(&notes, low, dogs_within(NEAR), ready, &mut w.told)
    {
        w.cooldown = ALERT_GAP;
        let cards = knowledge(&cards_for(&alert.ai));
        w.pending = Some((
            format!(
                "Alert: {} {}{cards} Warn me in one sentence with a concrete move.",
                alert.ai,
                facts_now()
            ),
            ASK_WAIT - 1.0,
        ));
        w.message = alert.plain;
        w.follow_ai = false;
        return;
    }
    if !ready {
        return;
    }
    let situation = if new_hurt {
        "I am badly hurt and dogs are near."
    } else if new_squad {
        "An enemy squad has found me and is spreading out to surround me."
    } else if new_searched {
        "Several dogs are searching close by but have not found me yet."
    } else if nightfall {
        "Night is falling; the packs get bigger and meaner."
    } else {
        // Calm for a while: the AI (only the AI) says something useful or interesting.
        if shown.1 >= CALM_GAP && matches!(ai.status, Status::Ready) {
            w.cooldown = ALERT_GAP;
            shown.1 = 0.0;
            w.pending = Some((
                format!(
                    "Nothing urgent right now. {} Tell me one useful or interesting thing for this very \
                     moment: a chance, a risk or something worth trying nearby, with a concrete move.",
                    facts_now()
                ),
                ASK_WAIT - 1.0,
            ));
        }
        return;
    };
    w.cooldown = ALERT_GAP;
    let facts = facts_now();
    let cards = knowledge(&cards_for(situation));
    // Without a free AI the situation itself is the alert.
    w.message = situation.to_string();
    w.follow_ai = false;
    w.pending = Some((
        format!("Alert: {situation} {facts}{cards} Warn me in one sentence with a concrete move."),
        ASK_WAIT - 1.0,
    ));
}

/// Sends the pending question when the AI is free; gives up after `ASK_WAIT` s.
fn ask(time: Res<Time>, mut ai: ResMut<Ai>, mut watch: ResMut<Watch>) {
    let w = &mut *watch;
    let Some((prompt, waited)) = w.pending.as_mut() else {
        return;
    };
    *waited += time.delta_secs();
    if ai.ask(SYSTEM, prompt) {
        w.pending = None;
        w.follow_ai = true;
    } else if *waited > ASK_WAIT || matches!(ai.status, Status::Error(_) | Status::Off) {
        w.pending = None;
    }
}

/// The state line (the text line while typing) and the message.
#[allow(clippy::too_many_arguments)]
fn show(
    time: Res<Time>,
    ai: Res<Ai>,
    mic: Res<Mic>,
    voice: Res<Voice>,
    mut watch: ResMut<Watch>,
    director: Res<Director>,
    mut missing: Local<Option<(f32, u64)>>,
    (tuning, mut was_speaking): (Res<Tuning>, Local<bool>),
    mut status: Single<&mut Text, (With<WatchStatus>, Without<WatchText>)>,
    mut message: Single<&mut Text, (With<WatchText>, Without<WatchStatus>)>,
    mut light: Single<&mut BackgroundColor, With<WatchLight>>,
) {
    let mb = |b: u64| b / 1_000_000;
    // What is left to download, looked up every few seconds (it checks files).
    let m = missing.get_or_insert((0.0, missing_bytes()));
    m.0 += time.delta_secs();
    if m.0 > 3.0 {
        *m = (0.0, missing_bytes());
    }
    let total = m.1;
    let state = match &ai.status {
        Status::Downloading { done, total } => format!(
            "downloading {}% ({} / {} MB)",
            done * 100 / (*total).max(1),
            mb(*done),
            mb(*total)
        ),
        Status::Loading => "connecting to the AI...".into(),
        Status::Ready if ai.hears => "F10 tip | Enter ask | hold Tab talk".into(),
        Status::Ready if total > 0 => {
            format!("F10 tip | Enter ask | F9 voice input ({} MB)", mb(total))
        }
        Status::Ready => "F10 tip | Enter ask".into(),
        Status::Thinking => "thinking...".into(),
        Status::Error(e) => format!("AI error: {e}"),
        Status::Off => "AI off (scripted run)".into(),
    };
    let lit = match &ai.status {
        Status::Ready => Color::srgb(0.3, 0.95, 0.45),
        Status::Thinking | Status::Loading | Status::Downloading { .. } => {
            Color::srgb(1.0, 0.75, 0.2)
        }
        Status::Error(_) => Color::srgb(1.0, 0.3, 0.25),
        Status::Off => Color::srgb(0.4, 0.4, 0.4),
    };
    if light.0 != lit {
        light.0 = lit;
    }
    let model = MODELS[ai.model].0;
    let dogs = format!(
        "dogs: {}{} | {model} (F4 change)",
        director.style.name().to_lowercase(),
        if director.by_ai { " (AI)" } else { "" }
    );
    status.0 = match &watch.typing {
        Some(line) => format!("> {line}_   (Enter send, Esc cancel)"),
        None if mic.recording => "listening... (release Tab)".into(),

        None => format!("{state}\n{dogs}"),
    };
    if watch.follow_ai && !ai.answer.is_empty() && watch.message != ai.answer {
        watch.message = ai.answer.clone();
    }
    if message.0 != watch.message {
        message.0 = watch.message.clone();
    }
    // Read aloud once complete: an AI answer when the AI is done, a fixed message when no AI takes it over;
    // the echo of a typed question stays silent.
    let complete = if watch.follow_ai {
        ai.status != Status::Thinking
    } else {
        watch.pending.is_none()
    };
    // The voice switch off: the text only, and what is being read stops.
    let speaks = tuning.on(Knob::Voice);
    if !speaks && *was_speaking {
        voice.hush();
    }
    *was_speaking = speaks;
    if complete
        && !watch.message.is_empty()
        && !watch.message.starts_with("> ")
        && watch.message != watch.spoken
    {
        if speaks {
            voice.say(&watch.message, tuning.get(Knob::VoiceRate) as i32);
        }
        watch.spoken = watch.message.clone();
    }
}

/// The title line: the game's name, with a star while it has unsaved changes.
fn show_title(games: Res<Games>, mut title: Single<&mut Text, With<WatchTitle>>) {
    let text = games.title();
    if title.0 != text {
        title.0 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Directions read as on the compass: north is -z, east +x.
    #[test]
    fn compass_words() {
        let o = Vec3::ZERO;
        assert_eq!(compass(o, Vec3::new(0.0, 0.0, -10.0)), "north");
        assert_eq!(compass(o, Vec3::new(10.0, 3.0, 0.0)), "east");
        assert_eq!(compass(o, Vec3::new(-5.0, 0.0, 5.0)), "south-west");
        assert_eq!(compass(o, Vec3::new(7.0, 0.0, -7.0)), "north-east");
    }

    /// What the watch notices is told most urgent first, each once while it lasts and again when it comes
    /// back; low health, a weak building, a neutral to save and friends wait for the alerts' gap; friends
    /// only when outnumbered.
    #[test]
    fn advice_tells_the_urgent_first_and_once() {
        let mut told = Told::default();
        let mut notes = Notes {
            quake_in: Some(18.0),
            pet: Some(("wolf".into(), 2, 30.0, "north")),
            neutral: Some(("horse".into(), 40.0, "east")),
            friends: Some(("bear".into(), 90.0, "south")),
            shelter: Some(0.4),
            loot: None,
        };
        let next = |notes: &Notes, told: &mut Told, low, hunted, ready| {
            advice(notes, low, hunted, ready, told).map(|a| a.plain)
        };
        let pet = next(&notes, &mut told, true, 0, false).unwrap();
        assert!(pet.contains("wolf") && pet.contains("north"), "{pet}");
        let quake = next(&notes, &mut told, true, 0, false).unwrap();
        assert!(quake.contains("earthquake"), "{quake}");
        // The rest waits for the gap.
        assert_eq!(next(&notes, &mut told, true, 0, false), None);
        assert!(
            next(&notes, &mut told, true, 0, true)
                .unwrap()
                .contains("health")
        );
        assert!(
            next(&notes, &mut told, true, 0, true)
                .unwrap()
                .contains("building")
        );
        assert!(
            next(&notes, &mut told, true, 0, true)
                .unwrap()
                .contains("horse")
        );
        // Friends only when outnumbered.
        assert_eq!(next(&notes, &mut told, true, 0, true), None);
        assert!(
            next(&notes, &mut told, true, 3, true)
                .unwrap()
                .contains("team up")
        );
        assert_eq!(next(&notes, &mut told, true, 3, true), None);
        // A pet attacked again after it was safe is told again.
        notes.pet = None;
        assert_eq!(next(&notes, &mut told, true, 3, true), None);
        notes.pet = Some(("wolf".into(), 1, 12.0, "west"));
        assert!(
            next(&notes, &mut told, true, 3, true)
                .unwrap()
                .contains("west")
        );
        // A rare weapon near is told once; a common one only goes into the facts.
        let mut found = Notes {
            loot: Some(("keen railgun".into(), Rarity::Rare, 30.0, "north")),
            ..Notes::default()
        };
        let mut told = Told::default();
        let rare = next(&found, &mut told, false, 0, true).unwrap();
        assert_eq!(
            rare,
            "A rare keen railgun lies 30 m to the north. Go and take it."
        );
        assert_eq!(next(&found, &mut told, false, 0, true), None);
        found.loot = Some(("old pistol".into(), Rarity::Common, 12.0, "east"));
        assert_eq!(next(&found, &mut Told::default(), false, 0, true), None);
        assert!(
            found
                .text()
                .contains("A common old pistol lies in the street 12 m to the east")
        );
        // An earthquake far off is in the facts, not an alert.
        let far = Notes {
            quake_in: Some(45.0),
            ..Notes::default()
        };
        assert_eq!(next(&far, &mut Told::default(), false, 0, true), None);
        assert!(far.text().contains("earthquake comes in about 45 s"));
    }

    /// A saved game named after a going-back verb is loaded; other lines and other names are not.
    #[test]
    fn back_to_a_saved_game() {
        let saved = vec!["Lava Town".to_string(), "spider winter".to_string()];
        assert_eq!(
            back_to_saved("bring back my lava town", &saved).as_deref(),
            Some("Lava Town")
        );
        assert_eq!(
            back_to_saved("go back to spider winter please", &saved).as_deref(),
            Some("spider winter")
        );
        for line in [
            "bring back my pets",
            "make it a lava town",
            "bring back the lava",
        ] {
            assert_eq!(back_to_saved(line, &saved), None, "{line}");
        }
    }

    /// The confirmations of one line read as one answer.
    #[test]
    fn confirmations_in_one_answer() {
        let said = |texts: &[&str], rest: &[&str]| {
            let texts: Vec<String> = texts.iter().map(|t| t.to_string()).collect();
            let rest: Vec<String> = rest.iter().map(|t| t.to_string()).collect();
            in_one(&texts, &rest)
        };
        assert_eq!(
            said(
                &[
                    "Done. New kind: bears, they come only when called.",
                    "Done. Three bears are in front of you."
                ],
                &[]
            ),
            "Done. New kind: bears, they come only when called. Three bears are in front of you."
        );
        // A part that changed nothing is left out next to one that did something; alone it is the answer.
        assert_eq!(
            said(
                &[
                    "Nothing to change: it is already so.",
                    "Done. Five spiders are in front of you."
                ],
                &[]
            ),
            "Done. Five spiders are in front of you."
        );
        assert_eq!(
            said(&["Nothing to change: it is already so."], &[]),
            "Nothing to change: it is already so."
        );
        assert_eq!(
            said(
                &["Done. The health of the spiders is 1.5 times normal."],
                &["teach", "chess"]
            ),
            "Done. The health of the spiders is 1.5 times normal. I did not understand: teach chess."
        );
        assert_eq!(said(&[], &[]), "");
    }

    /// "Who is on my side?" names every group by its side and the friends near, without the AI.
    #[test]
    fn sides_in_answers() {
        let mut t = Tuning::default();
        let design = sides_answer(&t, &DogIntel::default(), &RivalIntel::default());
        assert_eq!(
            design,
            "On your side: 40 % of the other players. Against you: the dogs and 60 % of the other players."
        );
        let mut spider = crate::creatures::Kind::named("spider", crate::creatures::Species::Spider);
        spider.sides = Sides::new(1.0, 0.0, 1.0).unwrap();
        let mut dog = crate::creatures::Kind::named("dog", crate::creatures::Species::Dog);
        dog.sides = Sides::pure(Side::Neutral);
        t.set_kinds(vec![dog, spider]);
        t.set_players(Sides::pure(Side::Friend));
        t.set(Knob::Pets, 2.0);
        let intel = DogIntel {
            friends: vec![("spider".into(), 3)],
            ..Default::default()
        };
        let rivals = RivalIntel {
            friends: 1,
            ..default()
        };
        assert_eq!(
            sides_answer(&t, &intel, &rivals),
            "On your side: your pets, half of the spiders and the other players. Neutral: \
             the dogs. Against you: half of the spiders. Friends near you: 3 spiders, 1 player."
        );
        // Kinds that come only when called and have nobody living on the kind's side are on no side; bears
        // called as friends are friends near, whatever their kind is.
        let mut t = Tuning::default();
        let mut bear = crate::creatures::Kind::named("bear", crate::creatures::Species::Bear);
        bear.share = 0.0;
        let mut wolf = crate::creatures::Kind::named("wolf", crate::creatures::Species::Wolf);
        wolf.share = 0.0;
        t.set_kinds(vec![bear, wolf]);
        t.set_players(Sides::ENEMY);
        let mut intel = DogIntel {
            friends: vec![("bear".into(), 4)],
            ..Default::default()
        };
        assert_eq!(
            sides_answer(&t, &intel, &RivalIntel::default()),
            "Against you: the other players. Friends near you: 4 bears."
        );
        intel.living = vec!["wolf".into()];
        assert!(
            sides_answer(&t, &intel, &RivalIntel::default())
                .starts_with("Against you: the wolves and the other players")
        );
        // Enemies near are named, also those called as enemies; a kind whose packs are off and that has
        // nobody living is on no side.
        let mut t = Tuning::default();
        t.set(Knob::Dogs, 0.0);
        let intel = DogIntel {
            friends: vec![("wolf".into(), 3)],
            near: vec![("rat".into(), 3)],
            ..Default::default()
        };
        let rivals = RivalIntel {
            enemies_near: 1,
            ..default()
        };
        assert_eq!(
            sides_answer(&t, &intel, &rivals),
            "On your side: 40 % of the other players. Against you: 60 % of the other players. Friends near \
             you: 3 wolves. Enemies near you: 3 rats, 1 player."
        );
    }
}
