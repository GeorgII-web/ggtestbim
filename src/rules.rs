//! The rules of a game (`GameRules` in `Tuning::rules`, the `rules` section of the game document; saved with
//! the game, progress never): a goal (none as designed; collect N artifacts, kill N creatures of any kind or of
//! one named kind, kill N other players, survive N minutes, reach a height of N metres standing), a time limit
//! in minutes (0 none: when it runs out before the goal is reached the round is lost), lives (0 endless: after
//! N deaths the round is lost), what follows a win or a loss (`restart` on: the round starts again in a new
//! world, as N makes one; off: play goes on without a goal) and the start (the hour, none = random as before;
//! the share of full health; the artifacts carried).
//! `Round` is the state of the round: its clock (game time), the player's kills (by kind), the other players
//! killed, the artifacts taken (`artifacts::Taken`), the deaths, the highest place stood on, the rounds
//! started, won and lost. `referee` counts the events (a `Killed` the player dealt, a death, an artifact taken)
//! when they happen and decides (`verdict`, a pure function of the rules and the progress) on an event and
//! once a second, never per entity per frame. A win or a loss shows a screen for `END_TIME` s ("You won: 10
//! artifacts in 6:12." / "Game over: time is up.", with kills, artifacts and time), then the next round
//! starts (`start_round`: progress at zero, the start applied; a new world by a press of N for one frame,
//! `press_n`) or the goal rests until the rules change. A change of the rules (a wish, a loaded game, an
//! undo) starts the round anew in the same world; `Action::RestartRound` starts it in a new world. While a
//! goal, a time limit or lives are set, the progress shows under the compass (`progress_line`: "artifacts 3 /
//! 10", "survive 4:12", "kills 7 / 20", "lives 2").

use std::collections::HashMap;

use bevy::input::InputSystems;
use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::artifacts::{Found, Taken};
use crate::daylight::DayTime;
use crate::dogs::Dog;
use crate::game::{
    Field, Form, Parts, Report, Section, brief, field_patch, fields_json, fields_reset, object,
    plain,
};
use crate::player::{Player, PlayerSet};
use crate::targets::{Killed, Kind, Shootable};
use crate::tuning::Tuning;

pub struct RulesPlugin;

impl Plugin for RulesPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Round::default())
            .add_systems(Startup, setup_rules)
            .add_systems(PreUpdate, press_n.after(InputSystems))
            .add_systems(Update, referee.after(PlayerSet));
    }
}

/// Seconds the win or loss screen shows.
pub(crate) const END_TIME: f32 = 5.0;

/// What a round is won by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Goal {
    #[default]
    None,
    Artifacts,
    Kills,
    Players,
    Survive,
    Height,
}

impl Goal {
    /// Its name in the document.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Goal::None => "none",
            Goal::Artifacts => "artifacts",
            Goal::Kills => "kills",
            Goal::Players => "players",
            Goal::Survive => "survive",
            Goal::Height => "height",
        }
    }

    /// A goal by a word of the agent's ("collect", "kill creatures", "survival", "climb").
    pub(crate) fn from_word(word: &str) -> Option<Goal> {
        let w = word.trim().to_lowercase().replace(['_', '-'], " ");
        Some(match w.as_str() {
            "none" | "no" | "nothing" | "free" | "no goal" | "" => Goal::None,
            "artifacts" | "artifact" | "collect" | "collect artifacts" => Goal::Artifacts,
            "kills" | "kill" | "creatures" | "kill creatures" | "hunt" => Goal::Kills,
            "players" | "rivals" | "soldiers" | "kill players" | "other players" => Goal::Players,
            "survive" | "survival" | "time" | "minutes" => Goal::Survive,
            "height" | "climb" | "reach" | "altitude" | "high" => Goal::Height,
            _ => return None,
        })
    }
}

/// The rules of a game.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GameRules {
    pub(crate) goal: Goal,
    /// How many artifacts, kills or other players, minutes to survive, metres to reach.
    pub(crate) count: f32,
    /// The kind of creature the kills count (None: any).
    pub(crate) kind: Option<String>,
    /// Minutes until the round is lost (0: none).
    pub(crate) time_limit: f32,
    /// Deaths until the round is lost (0: endless).
    pub(crate) lives: f32,
    /// After a win or a loss the round starts again (1), else play goes on without the goal (0).
    pub(crate) restart: f32,
    /// The hour a round starts at (-1: random, as before), the share of full health and the artifacts
    /// carried at the start.
    pub(crate) start_hour: f32,
    pub(crate) start_health: f32,
    pub(crate) start_artifacts: f32,
}

impl Default for GameRules {
    fn default() -> Self {
        GameRules {
            goal: Goal::None,
            count: 10.0,
            kind: None,
            time_limit: 0.0,
            lives: 0.0,
            restart: 1.0,
            start_hour: -1.0,
            start_health: 1.0,
            start_artifacts: 0.0,
        }
    }
}

impl GameRules {
    /// The goal in words: "collect 10 artifacts", "kill 20 spiders", "survive 5 minutes", "no goal".
    pub(crate) fn goal_words(&self) -> String {
        let n = plain(self.count);
        let one = self.count == 1.0;
        match self.goal {
            Goal::None => "no goal".into(),
            Goal::Artifacts if one => "collect 1 artifact".into(),
            Goal::Artifacts => format!("collect {n} artifacts"),
            Goal::Kills => match &self.kind {
                Some(k) if one => format!("kill 1 {k}"),
                Some(k) => format!("kill {n} {}", crate::creatures::plural(k)),
                None if one => "kill 1 creature".into(),
                None => format!("kill {n} creatures"),
            },
            Goal::Players if one => "kill 1 other player".into(),
            Goal::Players => format!("kill {n} other players"),
            Goal::Survive if one => "survive 1 minute".into(),
            Goal::Survive => format!("survive {n} minutes"),
            Goal::Height => format!("reach a height of {n} m"),
        }
    }

    /// The rules in words, for the facts and the watch: "the goal: collect 10 artifacts, a time limit of 3
    /// minutes, 3 lives".
    pub(crate) fn words(&self) -> String {
        let mut parts = vec![format!("the goal: {}", self.goal_words())];
        if self.time_limit > 0.0 {
            parts.push(format!(
                "a time limit of {} minutes",
                plain(self.time_limit)
            ));
        }
        if self.lives > 0.0 {
            parts.push(if self.lives == 1.0 {
                "1 life".into()
            } else {
                format!("{} lives", plain(self.lives))
            });
        }
        if self.restart < 0.5 {
            parts.push("play goes on after the end".into());
        }
        if self.start_hour >= 0.0 {
            parts.push(format!(
                "the round starts at {:02.0}:00",
                self.start_hour.floor()
            ));
        }
        if self.start_health < 1.0 {
            parts.push(format!(
                "start with {:.0} percent health",
                self.start_health * 100.0
            ));
        }
        if self.start_artifacts > 0.0 {
            parts.push(format!(
                "start with {} artifacts",
                plain(self.start_artifacts)
            ));
        }
        parts.join(", ")
    }

    /// Anything that ends a round is set: a goal, a time limit or lives.
    pub(crate) fn active(&self) -> bool {
        self.goal != Goal::None || self.time_limit > 0.0 || self.lives > 0.0
    }
}

/// The numbers of the rules as a table (`game::Field`): the goal and the kind are words of their own.
fn rule_fields() -> Vec<Field<GameRules>> {
    let row = |id: &'static str,
               label: &'static str,
               meaning: &'static str,
               form: Form,
               (lo, hi, default): (f32, f32, f32),
               tag: usize| Field {
        id,
        label: label.into(),
        meaning,
        form,
        lo,
        hi,
        default,
        tag,
        get: |r: &GameRules, i| match i {
            0 => r.count,
            1 => r.time_limit,
            2 => r.lives,
            3 => r.restart,
            4 => r.start_hour,
            5 => r.start_health,
            _ => r.start_artifacts,
        },
        set: |r: &mut GameRules, i, v| match i {
            0 => r.count = v,
            1 => r.time_limit = v,
            2 => r.lives = v,
            3 => r.restart = v,
            4 => r.start_hour = v,
            5 => r.start_health = v,
            _ => r.start_artifacts = v,
        },
    };
    vec![
        row(
            "count",
            "the goal's number",
            "artifacts, kills, other players, minutes or metres the goal asks for",
            Form::Whole,
            (1.0, 10000.0, 10.0),
            0,
        ),
        row(
            "time_limit",
            "the time limit in minutes",
            "minutes until the round is lost (0 = none)",
            Form::Number,
            (0.0, 600.0, 0.0),
            1,
        ),
        row(
            "lives",
            "the number of lives",
            "deaths until the round is lost (0 = endless)",
            Form::Whole,
            (0.0, 99.0, 0.0),
            2,
        ),
        row(
            "restart",
            "a new round after the end",
            "after a win or loss a new round starts (false: play goes on without the goal)",
            Form::Switch,
            (0.0, 1.0, 1.0),
            3,
        ),
        row(
            "start_hour",
            "the hour a round starts at",
            "hour of the day at the round's start (-1 = random)",
            Form::Number,
            (-1.0, 23.99, -1.0),
            4,
        ),
        row(
            "start_health",
            "the health at the start",
            "share of full health at the round's start",
            Form::Share,
            (0.01, 1.0, 1.0),
            5,
        ),
        row(
            "start_artifacts",
            "the artifacts at the start",
            "artifacts carried at the round's start",
            Form::Whole,
            (0.0, 200.0, 0.0),
            6,
        ),
    ]
}

/// What happened in a round so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Progress {
    /// Artifacts taken, creatures killed (of every kind and by kind), other players killed, deaths.
    pub(crate) artifacts: u32,
    pub(crate) kills: u32,
    pub(crate) by_kind: HashMap<String, u32>,
    pub(crate) players: u32,
    pub(crate) deaths: u32,
    /// Seconds of the round, and the highest the feet stood above the street (m).
    pub(crate) secs: f32,
    pub(crate) height: f32,
}

impl Progress {
    /// The goal's count now (artifacts, kills, other players, whole minutes survived, metres reached).
    pub(crate) fn count(&self, r: &GameRules) -> u32 {
        match r.goal {
            Goal::None => 0,
            Goal::Artifacts => self.artifacts,
            Goal::Kills => match &r.kind {
                Some(k) => self.by_kind.get(&k.to_lowercase()).copied().unwrap_or(0),
                None => self.kills,
            },
            Goal::Players => self.players,
            Goal::Survive => (self.secs / 60.0) as u32,
            Goal::Height => self.height.max(0.0).floor() as u32,
        }
    }
}

/// How a round ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outcome {
    Won,
    /// Lost, and why ("time is up", "no lives left").
    Lost(&'static str),
}

/// Whether the round is over: won when the goal is reached, lost when the lives are used up or the time limit
/// ran out first (a time limit with no goal ends the round as lost too). None while it goes on.
pub(crate) fn verdict(r: &GameRules, p: &Progress) -> Option<Outcome> {
    if r.lives > 0.0 && p.deaths as f32 >= r.lives {
        return Some(Outcome::Lost("no lives left"));
    }
    let reached = match r.goal {
        Goal::None => false,
        Goal::Survive => p.secs >= r.count * 60.0,
        Goal::Height => p.height >= r.count,
        _ => p.count(r) as f32 >= r.count,
    };
    if reached {
        return Some(Outcome::Won);
    }
    if r.time_limit > 0.0 && p.secs >= r.time_limit * 60.0 {
        return Some(Outcome::Lost("time is up"));
    }
    None
}

/// Minutes and seconds: "6:12".
pub(crate) fn clock(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The line under the compass while something can end the round: "artifacts 3 / 10  time 2:31  lives 2".
pub(crate) fn progress_line(r: &GameRules, p: &Progress) -> String {
    let n = plain(r.count);
    let have = p.count(r);
    let mut parts = Vec::new();
    match r.goal {
        Goal::None => {}
        Goal::Artifacts => parts.push(format!("artifacts {have} / {n}")),
        Goal::Kills => parts.push(match &r.kind {
            Some(k) => format!("{} {have} / {n}", crate::creatures::plural(k)),
            None => format!("kills {have} / {n}"),
        }),
        Goal::Players => parts.push(format!("players {have} / {n}")),
        Goal::Survive => parts.push(format!("survive {}", clock(r.count * 60.0 - p.secs))),
        Goal::Height => parts.push(format!("height {} / {n} m", p.height.max(0.0).floor())),
    }
    if r.time_limit > 0.0 {
        parts.push(format!("time {}", clock(r.time_limit * 60.0 - p.secs)));
    }
    if r.lives > 0.0 {
        parts.push(format!(
            "lives {}",
            (r.lives as u32).saturating_sub(p.deaths)
        ));
    }
    parts.join("  ")
}

/// The watch's answer to "what is my goal?": the rules in words and how far the round is ("Your goal:
/// collect 10 artifacts; you have 3. Time left 2:31. Lives left 2."), or how to set one.
pub(crate) fn goal_answer(r: &GameRules, round: &Round) -> String {
    if !r.active() {
        return "You have no goal: play as you like. Say \"the goal is to collect ten artifacts\", \"survive \
                for five minutes\" or \"three lives\" to make one."
            .into();
    }
    let p = &round.progress;
    let mut out = match r.goal {
        Goal::None => "You have no goal".to_string(),
        Goal::Survive => format!(
            "Your goal: {}; {} left",
            r.goal_words(),
            clock(r.count * 60.0 - p.secs)
        ),
        Goal::Height => format!(
            "Your goal: {}; your best is {} m",
            r.goal_words(),
            p.height.max(0.0).floor()
        ),
        _ => format!("Your goal: {}; you have {}", r.goal_words(), p.count(r)),
    };
    out.push('.');
    if r.time_limit > 0.0 {
        out.push_str(&format!(
            " Time left {}.",
            clock(r.time_limit * 60.0 - p.secs)
        ));
    }
    if r.lives > 0.0 {
        out.push_str(&format!(" Lives left {}.", round.lives_left(r)));
    }
    out
}

/// The end screen's text: "You won: 10 artifacts in 6:12." / "Game over: time is up.", then the round in
/// numbers.
pub(crate) fn end_text(r: &GameRules, p: &Progress, outcome: &Outcome) -> String {
    let head = match outcome {
        Outcome::Won => {
            let what = match r.goal {
                Goal::Survive => format!("you survived {}", clock(p.secs)),
                Goal::Height => format!("you reached {} m", p.height.floor()),
                _ => {
                    let g = r.goal_words();
                    // "collect 10 artifacts" -> "10 artifacts"; "kill 20 spiders" -> "20 spiders".
                    g.split_once(' ')
                        .map_or(g.clone(), |(_, rest)| rest.to_string())
                }
            };
            let what = match r.goal {
                Goal::Survive | Goal::Height => what,
                _ => format!("{what} in {}", clock(p.secs)),
            };
            format!("You won: {what}.")
        }
        Outcome::Lost(why) => format!("Game over: {why}."),
    };
    format!(
        "{head}\nKills {}, other players {}, artifacts {}, time {}.",
        p.kills,
        p.players,
        p.artifacts,
        clock(p.secs)
    )
}

/// The state of the round.
#[derive(Resource, Default)]
pub(crate) struct Round {
    /// Rounds started, won and lost since the game started.
    pub(crate) number: u32,
    pub(crate) won: u32,
    pub(crate) lost: u32,
    pub(crate) progress: Progress,
    /// The artifacts the player had taken in all when the round started.
    taken_at_start: u32,
    /// The end screen: its text and the seconds it still shows.
    ended: Option<(String, f32)>,
    /// The round ended and play goes on without its goal (until the rules change or a restart).
    resting: bool,
    /// The rules the round was started with (None before the first frame).
    seen: Option<GameRules>,
    /// The player was dead last frame.
    was_dead: bool,
    /// A new world is asked for: N is pressed in the next frame, and released in the one after.
    pub(crate) new_world: bool,
    n_down: bool,
    /// The start hour of a round in a new world, set again when N is let go (N rolls a random hour).
    hour_after_n: Option<f32>,
    /// Seconds until the next once-a-second check.
    tick: f32,
}

impl Round {
    /// The player asks for the round to start again (in a new world).
    pub(crate) fn restart(&mut self) {
        self.seen = None;
        self.new_world = true;
    }

    /// The rules press N now for their new round (a new round, not a new game).
    pub(crate) fn pressing_n(&self) -> bool {
        self.n_down
    }

    /// A game was loaded: its round starts from its start, in the world as it is (progress is never saved).
    pub(crate) fn start_over(&mut self) {
        self.seen = None;
    }

    /// Lives left (0 when they are endless).
    pub(crate) fn lives_left(&self, r: &GameRules) -> u32 {
        (r.lives as u32).saturating_sub(self.progress.deaths)
    }

    /// The goal's count now.
    pub(crate) fn count(&self, r: &GameRules) -> u32 {
        self.progress.count(r)
    }
}

/// Presses N for one frame when a new world is asked for (every module makes its new world on N), and lets
/// it go the frame after.
fn press_n(
    mut round: ResMut<Round>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut day: ResMut<DayTime>,
) {
    if round.n_down {
        keys.release(KeyCode::KeyN);
        round.n_down = false;
        // The new world rolled a random hour: the round's start hour again.
        if let Some(hour) = round.hour_after_n.take() {
            day.hour = hour;
        }
    }
    if round.new_world {
        keys.press(KeyCode::KeyN);
        round.new_world = false;
        round.n_down = true;
    }
}

/// The line under the compass and the end screen.
#[derive(Component)]
struct GoalText;

#[derive(Component)]
struct EndScreen;

#[derive(Component)]
struct EndText;

fn setup_rules(mut commands: Commands) {
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.85, 0.4)),
        TextLayout::justify(Justify::Center),
        crate::hud::HudPart(crate::tuning::Knob::Corner),
        // Under the compass, in the middle: the corner at the right is the clock's and the watch's.
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(44.0),
            width: Val::Percent(100.0),
            ..default()
        },
        GoalText,
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        GlobalZIndex(6),
        Visibility::Hidden,
        EndScreen,
        children![(
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(40.0),
                ..default()
            },
            TextLayout::justify(Justify::Center),
            TextColor(Color::srgb(1.0, 0.95, 0.85)),
            EndText,
        )],
    ));
}

/// Starts a round: progress at zero, the start of the rules applied (hour, health, artifacts carried). `was`:
/// the rules before when a change of them starts it; then only the start values that changed apply, so a
/// new goal or limit mid-game keeps the artifacts carried and the health (None: all of the start applies).
fn start_round(
    round: &mut Round,
    rules: &GameRules,
    was: Option<&GameRules>,
    player: &mut Player,
    found: &mut Found,
    day: &mut DayTime,
    taken: u32,
) {
    let new = |f: fn(&GameRules) -> f32| was.is_none_or(|w| f(w) != f(rules));
    round.number += 1;
    round.progress = Progress::default();
    round.taken_at_start = taken;
    round.ended = None;
    round.resting = false;
    round.seen = Some(rules.clone());
    round.tick = 1.0;
    if rules.start_hour >= 0.0 && new(|r| r.start_hour) {
        day.hour = rules.start_hour;
        if round.new_world || round.n_down {
            round.hour_after_n = Some(rules.start_hour);
        }
    }
    if !player.dead && new(|r| r.start_health) {
        player.health = player.max_health() * rules.start_health;
    }
    if new(|r| r.start_artifacts) {
        found.0 = rules.start_artifacts as u32;
    }
}

/// Counts the round's events, decides on them and once a second, shows the progress and the end screen,
/// and starts the next round.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn referee(
    time: Res<Time>,
    tuning: Res<Tuning>,
    mut round: ResMut<Round>,
    mut player: Single<&mut Player>,
    (mut found, taken, mut day): (ResMut<Found>, Res<Taken>, ResMut<DayTime>),
    killed: Query<(&Killed, &Shootable, Option<&Dog>), Added<Killed>>,
    mut goal_text: Single<&mut Text, (With<GoalText>, Without<EndText>)>,
    mut screen: Single<(&mut Visibility, &mut BackgroundColor), With<EndScreen>>,
    mut end_line: Single<&mut Text, (With<EndText>, Without<GoalText>)>,
) {
    let rules = &tuning.rules;
    let dt = time.delta_secs();
    // The first frame: the round of the game that is there (a game loaded at the start with rules of its own
    // starts its round); a change of the rules starts the round anew.
    if round.seen.as_ref() != Some(rules) {
        let first = round.number == 0;
        if first && *rules == GameRules::default() {
            round.number = 1;
            round.seen = Some(rules.clone());
            round.taken_at_start = taken.0;
        } else {
            let was = round.seen.clone();
            start_round(
                &mut round,
                rules,
                was.as_ref(),
                &mut player,
                &mut found,
                &mut day,
                taken.0,
            );
        }
    }
    let round = &mut *round;
    // Events: kills the player dealt, deaths, artifacts taken.
    let mut event = false;
    for (k, body, dog) in &killed {
        if !k.by_player {
            continue;
        }
        event = true;
        match (body.kind, dog) {
            (Kind::Rival, _) => round.progress.players += 1,
            (Kind::Dog, Some(d)) => {
                round.progress.kills += 1;
                *round
                    .progress
                    .by_kind
                    .entry(d.kind().to_lowercase())
                    .or_default() += 1;
            }
            (Kind::Dog | Kind::Stranger, _) => round.progress.kills += 1,
            (Kind::Pet, _) => {}
        }
    }
    if player.dead && !round.was_dead {
        round.progress.deaths += 1;
        event = true;
    }
    round.was_dead = player.dead;
    let artifacts = taken.0.saturating_sub(round.taken_at_start);
    if artifacts != round.progress.artifacts {
        round.progress.artifacts = artifacts;
        event = true;
    }
    // The end screen, then the next round or play without the goal.
    if let Some((_, left)) = &mut round.ended {
        *left -= dt;
        if *left <= 0.0 {
            round.ended = None;
            if rules.restart >= 0.5 {
                round.new_world = true;
                start_round(
                    round,
                    rules,
                    None,
                    &mut player,
                    &mut found,
                    &mut day,
                    taken.0,
                );
            } else {
                round.resting = true;
            }
        }
    } else if !round.resting {
        round.progress.secs += dt;
        round.tick -= dt;
        if round.tick <= 0.0 {
            round.tick = 1.0;
            event = true;
            if player.standing() && !player.flying() {
                round.progress.height = round.progress.height.max(player.feet().y);
            }
        }
        if event
            && rules.active()
            && let Some(outcome) = verdict(rules, &round.progress)
        {
            match outcome {
                Outcome::Won => round.won += 1,
                Outcome::Lost(_) => round.lost += 1,
            }
            round.ended = Some((end_text(rules, &round.progress, &outcome), END_TIME));
        }
    }
    // What shows.
    let line = if rules.active() && !round.resting {
        progress_line(rules, &round.progress)
    } else {
        String::new()
    };
    if goal_text.0 != line {
        goal_text.0 = line;
    }
    let (vis, bg) = &mut *screen;
    match &round.ended {
        Some((text, _)) => {
            if end_line.0 != *text {
                end_line.0 = text.clone();
            }
            **vis = Visibility::Inherited;
            bg.0 = Color::srgba(0.0, 0.0, 0.0, 0.6);
        }
        None if **vis != Visibility::Hidden => **vis = Visibility::Hidden,
        None => {}
    }
}

/// `rules`: `goal` (none, artifacts, kills, players, survive, height), `count`, `kind` (the kills of one
/// kind of creature; "" or "any" for all), `time_limit`, `lives`, `restart`, `start_hour`, `start_health`,
/// `start_artifacts`. A goal may be given with its number as `{"artifacts": 10}`.
pub(crate) struct RulesSection;

impl Section for RulesSection {
    fn key(&self) -> &'static str {
        "rules"
    }

    fn to_json(&self, p: &Parts, full: bool) -> Value {
        let r = &p.tuning.rules;
        let mut map = Map::new();
        if full || r.goal != Goal::None {
            map.insert("goal".into(), r.goal.name().into());
        }
        if full || r.kind.is_some() {
            map.insert(
                "kind".into(),
                r.kind
                    .clone()
                    .map_or(Value::String(String::new()), Value::String),
            );
        }
        map.extend(fields_json(&rule_fields(), r, full));
        object(map, full)
    }

    fn patch(&self, p: &mut Parts, v: &Value, report: &mut Report) {
        let before = p.tuning.rules.clone();
        let rows = rule_fields();
        let mut numbers = Report::default();
        let Some(map) = v.as_object() else {
            match v.as_str().and_then(Goal::from_word) {
                Some(g) => p.tuning.rules.goal = g,
                None => report.skipped.push(format!(
                    "rules: {} is not a goal or a list of rules",
                    brief(v)
                )),
            }
            words_of(&before, &p.tuning.rules, &numbers, report);
            return;
        };
        let r = &mut p.tuning.rules;
        for (key, value) in map {
            match key.as_str() {
                "goal" => match value {
                    Value::Object(g) if g.len() == 1 => {
                        let (name, n) = g.iter().next().expect("one");
                        match Goal::from_word(name) {
                            Some(goal) => {
                                r.goal = goal;
                                field_patch(&rows, r, "count", n, &mut numbers);
                            }
                            None => report.skipped.push(format!("goal: {name} is not a goal")),
                        }
                    }
                    _ => match value.as_str().and_then(Goal::from_word) {
                        Some(g) => r.goal = g,
                        None => report.skipped.push(format!(
                            "goal: {} is not none, artifacts, kills, players, survive or height",
                            brief(value)
                        )),
                    },
                },
                "kind" | "creature" | "of" => match value {
                    Value::Null => r.kind = None,
                    Value::String(s) => {
                        let s = s.trim().to_lowercase();
                        r.kind = (!["", "any", "all", "creatures", "creature"]
                            .contains(&s.as_str()))
                        .then(|| crate::creatures::singular(&s));
                    }
                    _ => report
                        .skipped
                        .push(format!("kind: {} is not a creature's name", brief(value))),
                },
                // Forgiving names of the numbers.
                id => {
                    let id = match id {
                        "number" | "amount" | "target" => "count",
                        "time" | "minutes" | "limit" => "time_limit",
                        "life" => "lives",
                        "hour" => "start_hour",
                        "health" => "start_health",
                        "artifacts" if r.goal != Goal::Artifacts || map.contains_key("count") => {
                            "start_artifacts"
                        }
                        "artifacts" => "count",
                        other => other,
                    };
                    if !field_patch(&rows, r, id, value, &mut numbers) {
                        report.skipped.push(format!("unknown rule {key}"));
                    }
                }
            }
        }
        words_of(&before, &p.tuning.rules, &numbers, report);
    }

    fn reset(&self, p: &mut Parts) {
        p.tuning.rules = GameRules::default();
        fields_reset(&rule_fields(), &mut p.tuning.rules);
    }

    /// Only for a wish about the rules (`about_rules`): the rules now, their fields and an example.
    fn schema(&self, p: &Parts, line: &str) -> String {
        if !about_rules(line) {
            return String::new();
        }
        let r = &p.tuning.rules;
        format!(
            "Rules of the game now, under \"rules\": goal = {} (none, artifacts, kills, players, survive, \
             height), kind = {} (the creature the kills count, \"\" any){}Example: {{\"rules\": {{\"goal\": \
             \"artifacts\", \"count\": 10, \"time_limit\": 5, \"lives\": 3}}}}\n",
            r.goal.name(),
            r.kind.as_deref().unwrap_or("\"\""),
            crate::game::fields_schema(rule_fields().iter(), r)
                .lines()
                .map(|l| format!("; {l}"))
                .collect::<String>()
                + ". "
        )
    }
}

/// The report of a rules patch: the goal in words when it or its number or kind changed, the other numbers
/// as their fields word them; skipped numbers and those that were so already as the fields said.
fn words_of(before: &GameRules, now: &GameRules, numbers: &Report, report: &mut Report) {
    let goal_changed =
        before.goal != now.goal || before.count != now.count || before.kind != now.kind;
    if goal_changed && now.goal == Goal::None {
        report.changed.push("there is no goal now".into());
    } else if goal_changed {
        report
            .changed
            .push(format!("the goal: {}", now.goal_words()));
    }
    for c in &numbers.changed {
        if !c.starts_with("the goal's number") {
            report.changed.push(c.clone());
        }
    }
    report.skipped.extend(numbers.skipped.iter().cloned());
    report.same += numbers.same;
    if before == now && numbers.same == 0 && report.skipped.is_empty() {
        report.same += 1;
    }
}

/// Words of a wish about the rules of a game.
const RULE_WORDS: [&str; 14] = [
    "goal",
    "win",
    "lose",
    "lost",
    "lives",
    "life",
    "round",
    "rules",
    "survive",
    "limit",
    "permadeath",
    "objective",
    "score",
    "mission",
];

/// Whether a line is about the rules of a game (`RULE_WORDS`, "game over", "start with").
pub(crate) fn about_rules(line: &str) -> bool {
    let line = line.to_lowercase();
    line.split(|c: char| !c.is_alphanumeric())
        .any(|w| RULE_WORDS.contains(&w))
        || ["game over", "start with", "starts at"]
            .iter()
            .any(|p| line.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Design, apply, document};
    use serde_json::json;

    fn rules(goal: Goal, count: f32) -> GameRules {
        GameRules {
            goal,
            count,
            ..GameRules::default()
        }
    }

    /// The goal's progress and the win or loss as functions of the events and the time.
    #[test]
    fn verdicts_follow_events_and_time() {
        let mut p = Progress::default();
        let collect = rules(Goal::Artifacts, 2.0);
        assert_eq!(verdict(&collect, &p), None);
        p.artifacts = 1;
        assert_eq!(progress_line(&collect, &p), "artifacts 1 / 2");
        assert_eq!(verdict(&collect, &p), None);
        p.artifacts = 2;
        assert_eq!(verdict(&collect, &p), Some(Outcome::Won));
        p.secs = 372.0;
        assert_eq!(
            end_text(&collect, &p, &Outcome::Won).lines().next(),
            Some("You won: 2 artifacts in 6:12.")
        );
        // Kills of one kind count only that kind.
        let spiders = GameRules {
            kind: Some("spider".into()),
            ..rules(Goal::Kills, 3.0)
        };
        let mut p = Progress {
            kills: 5,
            ..Progress::default()
        };
        p.by_kind.insert("dog".into(), 5);
        assert_eq!(verdict(&spiders, &p), None);
        p.by_kind.insert("spider".into(), 3);
        assert_eq!(verdict(&spiders, &p), Some(Outcome::Won));
        assert_eq!(progress_line(&spiders, &p), "spiders 3 / 3");
        assert_eq!(verdict(&rules(Goal::Kills, 5.0), &p), Some(Outcome::Won));
        // A time limit runs out before the goal: lost; the goal reached first wins.
        let timed = GameRules {
            time_limit: 2.0,
            ..rules(Goal::Artifacts, 10.0)
        };
        let mut p = Progress {
            secs: 119.0,
            artifacts: 3,
            ..Progress::default()
        };
        assert_eq!(verdict(&timed, &p), None);
        assert_eq!(progress_line(&timed, &p), "artifacts 3 / 10  time 0:01");
        p.secs = 120.0;
        assert_eq!(verdict(&timed, &p), Some(Outcome::Lost("time is up")));
        assert!(
            end_text(&timed, &p, &Outcome::Lost("time is up"))
                .starts_with("Game over: time is up.")
        );
        // Lives: lost after as many deaths.
        let lives = GameRules {
            lives: 2.0,
            ..GameRules::default()
        };
        let mut p = Progress {
            deaths: 1,
            ..Progress::default()
        };
        assert_eq!(progress_line(&lives, &p), "lives 1");
        assert_eq!(verdict(&lives, &p), None);
        p.deaths = 2;
        assert_eq!(verdict(&lives, &p), Some(Outcome::Lost("no lives left")));
        // Survive and height.
        let survive = rules(Goal::Survive, 5.0);
        let p = Progress {
            secs: 48.0,
            ..Progress::default()
        };
        assert_eq!(progress_line(&survive, &p), "survive 4:12");
        assert_eq!(
            verdict(
                &survive,
                &Progress {
                    secs: 300.0,
                    ..p.clone()
                }
            ),
            Some(Outcome::Won)
        );
        let high = rules(Goal::Height, 40.0);
        assert_eq!(
            verdict(
                &high,
                &Progress {
                    height: 39.0,
                    ..p.clone()
                }
            ),
            None
        );
        assert_eq!(
            verdict(&high, &Progress { height: 41.5, ..p }),
            Some(Outcome::Won)
        );
        // No goal, no limit, no lives: the round never ends.
        let mut p = Progress {
            secs: 1e6,
            deaths: 50,
            ..Progress::default()
        };
        p.artifacts = 99;
        assert!(!GameRules::default().active());
        assert_eq!(verdict(&GameRules::default(), &p), None);
    }

    /// The rules come back from the document (saved and full); the designed rules write nothing; forgiving
    /// names, a goal with its number, the kind, clamps and skips are reported in words.
    #[test]
    fn rules_round_trip() {
        let mut d = Design::default();
        assert_eq!(document(&d.parts(), false), json!({"version": 1}));
        let report = apply(
            &json!({"rules": {"goal": "collect", "count": 10, "time_limit": 3, "lives": 3}}),
            &mut d.parts(),
        );
        assert_eq!(
            report.changed,
            vec![
                "the goal: collect 10 artifacts".to_string(),
                "three lives".into(),
                "a time limit of 3 minutes".into()
            ]
        );
        let report = apply(
            &json!({"rules": {"goal": {"kills": 20}, "kind": "Spiders", "start_hour": 0, "health": 0.5,
                "restart": false, "start_artifacts": 2, "bogus": 1}}),
            &mut d.parts(),
        );
        assert_eq!(report.changed[0], "the goal: kill 20 spiders");
        assert_eq!(report.skipped, vec!["unknown rule bogus".to_string()]);
        let r = &d.tuning.rules;
        assert_eq!(
            (
                r.goal,
                r.count,
                r.kind.as_deref(),
                r.start_health,
                r.restart
            ),
            (Goal::Kills, 20.0, Some("spider"), 0.5, 0.0)
        );
        for full in [false, true] {
            let doc = document(&d.parts(), full);
            let mut e = Design::default();
            apply(&doc, &mut e.parts());
            assert_eq!(e.tuning.rules, d.tuning.rules, "full {full}");
        }
        assert_eq!(
            document(&d.parts(), false)["rules"],
            json!({"goal": "kills", "kind": "spider", "count": 20, "time_limit": 3, "lives": 3,
                "restart": false, "start_hour": 0, "start_health": 0.5, "start_artifacts": 2})
        );
        let report = apply(&json!({"rules": {"lives": 500}}), &mut d.parts());
        assert_eq!(
            report.changed,
            vec!["99 lives (the highest it goes)".to_string()]
        );
        let report = apply(&json!({"rules": {"goal": "chess"}}), &mut d.parts());
        assert_eq!(report.skipped.len(), 1, "{report:?}");
        apply(&json!({"rules": "survive"}), &mut d.parts());
        assert_eq!(d.tuning.rules.goal, Goal::Survive);
        apply(
            &json!({"rules": {"goal": "none", "kind": "", "count": 10, "time_limit": 0, "lives": 0,
                "restart": true, "start_hour": -1, "start_health": 1, "start_artifacts": 0}}),
            &mut d.parts(),
        );
        assert_eq!(document(&d.parts(), false), json!({"version": 1}));
        assert!(about_rules("the goal is to collect ten artifacts") && about_rules("three lives"));
        assert!(!about_rules("make the dogs faster"));
        assert_eq!(
            rules(Goal::Artifacts, 10.0).words(),
            "the goal: collect 10 artifacts"
        );
    }

    /// A change of the rules mid-game keeps the artifacts carried, the health and the hour unless it changes
    /// that start; a new round starts it all; a round in a new world keeps its start hour after N.
    #[test]
    fn round_start_keeps_what_did_not_change() {
        let mut round = Round::default();
        let mut player = crate::player::test_player(Vec3::ZERO, 1.0);
        player.health = 30.0;
        let mut found = Found(5);
        let mut day = DayTime::at(12.0);
        let old = GameRules::default();
        let lives = GameRules {
            lives: 3.0,
            ..GameRules::default()
        };
        start_round(
            &mut round,
            &lives,
            Some(&old),
            &mut player,
            &mut found,
            &mut day,
            0,
        );
        assert_eq!((found.0, player.health, day.hour), (5, 30.0, 12.0));
        let midnight = GameRules {
            start_hour: 0.0,
            ..lives.clone()
        };
        start_round(
            &mut round,
            &midnight,
            Some(&lives),
            &mut player,
            &mut found,
            &mut day,
            0,
        );
        assert_eq!((found.0, day.hour), (5, 0.0));
        day.hour = 9.0;
        round.new_world = true;
        start_round(
            &mut round,
            &midnight,
            None,
            &mut player,
            &mut found,
            &mut day,
            0,
        );
        assert_eq!(found.0, 0);
        assert_eq!(player.health, player.max_health());
        // N is pressed, rolls an hour, is let go: the start hour again.
        let mut app = App::new();
        app.insert_resource(round)
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(DayTime::at(7.0))
            .add_systems(Update, press_n);
        app.update();
        app.world_mut().resource_mut::<DayTime>().hour = 17.0;
        app.update();
        assert_eq!(app.world().resource::<DayTime>().hour, 0.0);
    }
}
