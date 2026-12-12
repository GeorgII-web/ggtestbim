//! Smartwatch at the right edge: the local AI's state, the dogs' current style and the last message.
//! The AI thinks through the local AI proxy (`ai`); F4 switches its model (`ai::MODELS`, remembered for the next start).
//! F9 downloads speech recognition (with progress). F10 asks for a tip: a random card of game knowledge that fits the
//! moment (`knowledge`), a random tone, something new. Enter opens a text line to ask anything (Enter sends,
//! Esc cancels; game keys are blocked while typing); holding Tab records the player's voice, which speech
//! recognition turns into the question. Every prompt carries the facts (time and how long until dawn or dusk,
//! health, artifacts, dogs within `NEAR`, what each chasing pack is doing, when the dogs last saw the player,
//! strangers that noticed, a rope) and the knowledge cards the question is about, so the player can ask how the
//! dogs, strangers, night, artifacts and tools work, plus the player's pets and every setting changed from
//! the design. A line that is a command changes the game and is confirmed instead: a simple one by the rules
//! at once (`commands::read`, which knows the game's kinds of creatures: "make the trees red", "turn the dogs
//! into spiders", "add giant spiders", "give the spiders ten legs", "spawn five spiders"), any other or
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
//! with dogs near, when several dogs search nearby while the player hides, when a stranger notices the player,
//! and when the director changes the dogs' style. The AI words alerts when it is free, else a fixed sentence.
//! A question waits up to `ASK_WAIT` s while the AI is busy.
//! A scripted run (`script`) drives the watch without a keyboard and with the AI off: `Watch::send` is a typed
//! and sent line, `Watch::agent_says` an answer of the AI agent, `Watch::take_reply` the watch's answer to
//! either; a wish the rules do not understand and a question get a fixed answer at once (`NO_AGENT`,
//! `NO_ANSWER`).

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;

use crate::ai::{Ai, MODELS, Status, missing_bytes};
use crate::artifacts::Found;
use crate::commands::{
    AGENT_SYSTEM, Action, Command, Reading, SPAWN_MOST, agent_prompt, agent_reply, changed,
    confirm, is_command_like, param_changed, read,
};
use crate::daylight::{DayTime, sun_height};
use crate::director::{Director, Style};
use crate::dogs::{DogIntel, MOST_LIVING};
use crate::game::{GameState, Games};
use crate::knowledge::{Card, Moment, TONES, cards_for, tip_card};
use crate::level::{Level, Rng};
use crate::mic::Mic;
use crate::player::{MAX_HEALTH, Player};
use crate::rivals::RivalIntel;
use crate::targets::{Blip, Killed, Kind};
use crate::tuning::{Knob, Tuning};
use crate::voice::Voice;

pub struct WatchPlugin;

impl Plugin for WatchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Watch::default())
            .add_systems(Startup, setup_watch)
            .add_systems(PreUpdate, typing.after(InputSystems))
            .add_systems(
                Update,
                (keys, keep_reply, alerts, ask, show, show_title).chain(),
            );
    }
}

/// Dogs within this distance count as near; several searching dogs are at least `SEARCHERS` within `SEARCH_NEAR`.
const NEAR: f32 = 60.0;
const SEARCHERS: usize = 3;
const SEARCH_NEAR: f32 = 40.0;
/// Badly hurt below this health.
const HURT: f32 = 30.0;
const WIDTH: f32 = 300.0;
/// Longest typed question in characters.
pub(crate) const MAX_INPUT: usize = 120;
/// Seconds between two alerts at least; how long a question waits for a busy AI.
const ALERT_GAP: f32 = 120.0;
const ASK_WAIT: f32 = 60.0;
const SYSTEM: &str = "You are the smartwatch of a player in a survival game: a dark endless city, packs of \
stray dogs, silent strangers. Apply the game facts to this very moment: pick what matters now, never list \
everything. Be specific and vary your words. Reply with one or two short sentences, plain text, no lists, no \
emojis.";

/// Shortest recording worth recognizing, in samples (0.3 s at 16 kHz).
const MIN_SPEECH: usize = 4_800;

/// The watch's answers while the AI is off (a scripted run): to a wish the rules do not understand, and to
/// a question.
const NO_AGENT: &str = "I do not understand that wish without the AI.";
const NO_ANSWER: &str = "I cannot answer questions without the AI.";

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
    was_night: Option<bool>,
    noticed: bool,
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

fn setup_watch(mut commands: Commands) {
    let font = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(8.0),
                top: Val::Px(84.0),
                width: Val::Px(WIDTH),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.06, 0.08, 0.6)),
            BorderColor::all(Color::srgba(0.4, 0.8, 0.9, 0.5)),
        ))
        .with_children(|c| {
            c.spawn((
                Text::new("WATCH"),
                font(12.0),
                TextColor(Color::srgb(0.5, 0.85, 0.95)),
                WatchTitle,
            ));
            c.spawn((
                Text::new(""),
                font(13.0),
                TextColor(Color::srgb(0.6, 0.75, 0.8)),
                WatchStatus,
            ));
            c.spawn((
                Text::new(""),
                font(15.0),
                TextColor(Color::srgb(0.9, 0.95, 0.95)),
                WatchText,
            ));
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

/// What the watch knows about the moment, in words.
fn facts(
    (day, found, intel, tuning, games): (&DayTime, &Found, &DogIntel, &Tuning, &Games),
    rivals: &RivalIntel,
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
    let watching = blips
        .iter()
        .filter(|(b, _)| b.0 == Kind::Stranger && b.1)
        .count();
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
        "Time {:02}:{:02} ({night}, {next} in {until:.0} min). Health {:.0} of {MAX_HEALTH:.0}. Artifacts \
         carried: {}. Hostile {} within {NEAR:.0} m: {dogs}{by_kind}. {packs}{seen} Strangers that noticed \
         me: {watching}.{pets}{}{}{settings} {}",
        minutes / 60,
        minutes % 60,
        player.health,
        found.0,
        tuning.kinds_text(),
        if player.rope.is_some() {
            " I am hanging on a rope."
        } else {
            ""
        },
        rivals.text(),
        games.describe(),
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
        Command::Act(Action::Spawn { kind, count }) => {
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
            let came = game.orders.spawn(&name, count);
            if came == 0 {
                return refused(format!(
                    "No room for more creatures: {MOST_LIVING} live already."
                ));
            }
            let said = confirm(
                &Command::Act(Action::Spawn {
                    kind: name,
                    count: came,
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
        }
        Command::Param(i, c) => {
            value = crate::params::set(*i, param_changed(*i, crate::params::get(*i), *c));
        }
        Command::Heal => player.health = MAX_HEALTH,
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
    confirm(cmd, value)
}

/// Carries out what the rules read in a line, in order, and returns the watch's answer: the confirmations
/// in one go ("Done. New kind: spiders, they come only when called. Five spiders are in front of you."), and
/// the words the rules did not understand, when there are any (the AI agent was not there to read them).
fn carry_all(reading: &Reading, game: &mut GameState, player: &mut Player) -> String {
    let said: Vec<String> = reading
        .commands
        .iter()
        .map(|cmd| carry_out(cmd, game, player, &mut Vec::new()))
        .collect();
    in_one(&said, &reading.rest)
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
    let mut done = Vec::new();
    let mut results = Vec::new();
    for cmd in &cmds {
        let mut trouble = Vec::new();
        let text = carry_out(cmd, game, player, &mut trouble);
        if matches!(cmd, Command::Game(_)) {
            results.push(text.clone());
        }
        results.append(&mut trouble);
        done.push(text);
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
    (intel, rivals): (Res<DogIntel>, Res<RivalIntel>),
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
        &rivals,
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
            noticed: blips.iter().any(|(b, _)| b.0 == Kind::Stranger && b.1),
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
        let rule = read(&q, &game.tuning);
        // What the rules did not read whole is the agent's: a compound wish, a command they do not know.
        let for_agent = !rule.whole
            && (!rule.commands.is_empty() || !rule.rest.is_empty() || is_command_like(&q));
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

/// The watch speaks up by itself: nightfall, badly hurt with dogs near, dogs searching while the player hides,
/// noticed by a stranger, a new dog style.
#[allow(clippy::too_many_arguments)]
fn alerts(
    time: Res<Time>,
    mut watch: ResMut<Watch>,
    mut director: ResMut<Director>,
    level: Res<Level>,
    (day, found, intel, tuning): (Res<DayTime>, Res<Found>, Res<DogIntel>, Res<Tuning>),
    games: Res<Games>,
    rivals: Res<RivalIntel>,
    player: Single<(&Player, &Transform)>,
    blips: Query<(&Blip, &GlobalTransform), Without<Killed>>,
    mut squad_was: Local<bool>,
) {
    let w = &mut *watch;
    w.cooldown -= time.delta_secs();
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
    let noticed = blips.iter().any(|(b, _)| b.0 == Kind::Stranger && b.1);
    let hurt = !player.dead && player.health < HURT && dogs_within(NEAR) > 0;
    let hiding = player.crouched() || level.raycast(eye, Vec3::Y, 8.0).is_some();
    let searched = hiding && dogs_within(SEARCH_NEAR) >= SEARCHERS;
    // Each condition alerts once when it starts.
    let new_noticed = noticed && !w.noticed;
    let new_hurt = hurt && !w.hurt;
    let new_searched = searched && !w.searched;
    (w.noticed, w.hurt, w.searched) = (noticed, hurt, searched);
    // An enemy squad starts to close in on the player.
    let squad = rivals.squad >= 2 && rivals.plan != crate::rivals::Plan::None;
    let new_squad = squad && !*squad_was;
    *squad_was = squad;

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
    if w.cooldown > 0.0 || w.pending.is_some() {
        return;
    }
    let situation = if new_hurt {
        "I am badly hurt and dogs are near."
    } else if new_squad {
        "An enemy squad has found me and is spreading out to surround me."
    } else if new_noticed {
        "A stranger has noticed me; the dogs will learn where I am."
    } else if new_searched {
        "Several dogs are searching close by but have not found me yet."
    } else if nightfall {
        "Night is falling; the packs get bigger and meaner."
    } else {
        return;
    };
    w.cooldown = ALERT_GAP;
    let facts = facts(
        (&day, &found, &intel, &tuning, &games),
        &rivals,
        player,
        eye,
        &blips,
    );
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
    mut status: Single<&mut Text, (With<WatchStatus>, Without<WatchText>)>,
    mut message: Single<&mut Text, (With<WatchText>, Without<WatchStatus>)>,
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
    if complete
        && !watch.message.is_empty()
        && !watch.message.starts_with("> ")
        && watch.message != watch.spoken
    {
        voice.say(&watch.message);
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
}
