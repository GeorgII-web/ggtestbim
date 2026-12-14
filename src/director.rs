//! Director: watches how the player plays and adapts the dogs. A `Profile` keeps the last few minutes
//! (everything decays with `WINDOW`): kills and shots, time running, crouching, indoors, on a rope, damage taken,
//! deaths. Every `EVERY` s (the first time after `WARMUP`) it picks the dogs' `Style` from a fixed menu: the local
//! AI chooses when it is ready (the option it scores highest, see `Ai::choose`), else the rules of `rule_style`;
//! an AI that does not answer within `AI_WAIT` s falls back to the rules too. The dogs read the style: pack
//! count and size, tactics, stealth. A change is announced on the watch. The player may fix the style
//! (`world::WorldLook::director`): it holds and nobody is asked until the director is set to auto again.

use bevy::prelude::*;

use crate::ai::{Ai, Status};
use crate::artifacts::Found;
use crate::level::Level;
use crate::player::{Motion, Player};

pub struct DirectorPlugin;

impl Plugin for DirectorPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Profile::default())
            .insert_resource(Director {
                timer: EVERY() - WARMUP(),
                ..default()
            })
            .add_systems(
                Update,
                (observe, direct).chain().after(crate::player::PlayerSet),
            );
    }
}

/// The profile's memory: values decay by e every this many seconds (about the last 3 minutes count).
#[allow(non_snake_case)]
#[inline]
fn WINDOW() -> f32 {
    crate::params::get(crate::params::DIRECTOR_WINDOW)
}
/// How often the director decides, the first decision after `WARMUP` s, and how long it waits for the AI.
#[allow(non_snake_case)]
#[inline]
fn EVERY() -> f32 {
    crate::params::get(crate::params::DIRECTOR_EVERY)
}
#[allow(non_snake_case)]
#[inline]
fn WARMUP() -> f32 {
    crate::params::get(crate::params::DIRECTOR_WARMUP)
}
#[allow(non_snake_case)]
#[inline]
fn AI_WAIT() -> f32 {
    crate::params::get(crate::params::DIRECTOR_AI_WAIT)
}
/// How the dogs play against the player.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Style {
    /// As designed.
    #[default]
    Balanced,
    /// Against a player who fights openly: bigger and more packs that rush and leap.
    Hunters,
    /// Against a player who hides: silent dogs that search, besiege and surround, sneaking in.
    Stalkers,
    /// For a player who struggles: fewer, smaller packs that back off sooner.
    Lull,
}

impl Style {
    pub(crate) const ALL: [Style; 4] = [
        Style::Hunters,
        Style::Stalkers,
        Style::Lull,
        Style::Balanced,
    ];

    /// The menu word the AI answers with.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Style::Balanced => "Balanced",
            Style::Hunters => "Hunters",
            Style::Stalkers => "Stalkers",
            Style::Lull => "Lull",
        }
    }
}

/// The player's recent play, decaying over `WINDOW`: seconds played, running, crouching, standing, indoors, on a
/// rope; shots, kills, damage taken, deaths, artifacts taken.
#[derive(Resource, Default, Clone, Copy)]
pub(crate) struct Profile {
    time: f32,
    run: f32,
    crouch: f32,
    indoor: f32,
    rope: f32,
    pub(crate) shots: f32,
    pub(crate) kills: f32,
    damage: f32,
    deaths: f32,
    artifacts: f32,
}

impl Profile {
    /// Minutes the window spans so far (at most `WINDOW`).
    fn minutes(&self) -> f32 {
        (self.time / 60.0).max(0.25)
    }
    fn share(&self, v: f32) -> f32 {
        v / self.time.max(1.0)
    }
    /// Fighting openly: kills and shots per minute, running.
    fn aggression(&self) -> f32 {
        self.kills / self.minutes() + 0.1 * self.shots / self.minutes() + 0.6 * self.share(self.run)
    }
    /// Hiding: crouching, indoors, on ropes.
    fn stealth(&self) -> f32 {
        self.share(self.crouch) + 0.6 * self.share(self.indoor) + 0.4 * self.share(self.rope)
    }
    /// Struggling: damage per minute and deaths.
    fn struggle(&self) -> f32 {
        self.damage / self.minutes() / 30.0 + 0.6 * self.deaths
    }

    /// The facts for the AI, in words.
    fn describe(&self) -> String {
        let pct = |v: f32| (self.share(v) * 100.0).round();
        format!(
            "In the last minutes the player made {:.1} kills and {:.0} shots per minute, ran {}% of the time, \
             crouched {}%, stayed indoors {}%, hung on ropes {}%, took {:.0} damage per minute, died {:.0} \
             times and took {:.0} artifacts.",
            self.kills / self.minutes(),
            self.shots / self.minutes(),
            pct(self.run),
            pct(self.crouch),
            pct(self.indoor),
            pct(self.rope),
            self.damage / self.minutes(),
            self.deaths,
            self.artifacts
        )
    }
}

/// The rules' choice (also the fallback without the AI).
pub(crate) fn rule_style(p: &Profile) -> Style {
    if p.struggle() > 1.0 {
        Style::Lull
    } else if p.aggression() > 1.0 && p.aggression() >= p.stealth() {
        Style::Hunters
    } else if p.stealth() > 0.6 {
        Style::Stalkers
    } else {
        Style::Balanced
    }
}

const SYSTEM: &str = "You direct the stray dog packs in a survival game so that it stays exciting for this player. \
Answer with exactly one word from the options.";

/// The current style, who chose it, and a change for the watch to announce.
#[derive(Resource, Default)]
pub(crate) struct Director {
    pub(crate) style: Style,
    pub(crate) by_ai: bool,
    /// A new style the watch has not announced yet.
    pub(crate) announce: Option<Style>,
    timer: f32,
    /// Seconds since the AI was asked, while waiting.
    waiting: Option<f32>,
}

/// Samples the player into the profile every frame.
#[allow(clippy::too_many_arguments)]
fn observe(
    time: Res<Time>,
    level: Res<Level>,
    found: Res<Found>,
    camera: Single<(&Player, &Transform)>,
    mut profile: ResMut<Profile>,
    mut last: Local<Option<(f32, bool, u32)>>,
) {
    let dt = time.delta_secs();
    let (player, tf) = *camera;
    let k = (-dt / WINDOW()).exp();
    let p = &mut *profile;
    for v in [
        &mut p.time,
        &mut p.run,
        &mut p.crouch,
        &mut p.indoor,
        &mut p.rope,
        &mut p.shots,
        &mut p.kills,
        &mut p.damage,
        &mut p.deaths,
        &mut p.artifacts,
    ] {
        *v *= k;
    }
    let (health, dead, artifacts) = last.unwrap_or((player.health, player.dead, found.0));
    *last = Some((player.health, player.dead, found.0));
    if player.dead {
        if !dead {
            p.deaths += 1.0;
        }
        return;
    }
    p.time += dt;
    if player.rope.is_some() {
        p.rope += dt;
    } else if player.crouched() {
        p.crouch += dt;
    } else if player.motion() == Motion::Run {
        p.run += dt;
    }
    if level.raycast(tf.translation, Vec3::Y, 8.0).is_some() {
        p.indoor += dt;
    }
    if player.health < health {
        p.damage += health - player.health;
    }
    if found.0 > artifacts {
        p.artifacts += (found.0 - artifacts) as f32;
    }
}

/// Every `EVERY` s: asks the AI for a style (or uses the rules), applies the answer.
fn direct(
    time: Res<Time>,
    profile: Res<Profile>,
    mut ai: ResMut<Ai>,
    mut director: ResMut<Director>,
    tuning: Res<crate::tuning::Tuning>,
) {
    let dt = time.delta_secs();
    let d = &mut *director;
    // A style the player fixed (`world::WorldLook::director`) holds; nobody is asked.
    if let Some(style) = tuning.world.director {
        if d.style != style || d.by_ai || d.waiting.is_some() {
            if d.style != style {
                d.announce = Some(style);
            }
            d.style = style;
            d.by_ai = false;
            d.waiting = None;
            d.timer = 0.0;
        }
        return;
    }
    let mut decided: Option<(Style, bool)> = None;
    if let Some(w) = d.waiting.as_mut() {
        *w += dt;
        if let Some(i) = ai.choice.take() {
            decided = Some((Style::ALL[i.min(Style::ALL.len() - 1)], true));
        } else if *w > AI_WAIT() {
            decided = Some((rule_style(&profile), false));
        }
    } else {
        d.timer += dt;
        if d.timer >= EVERY() {
            d.timer = 0.0;
            let options: Vec<&str> = Style::ALL.iter().map(|s| s.name()).collect();
            let user = format!(
                "{} Options: Hunters (more and bigger packs that rush and leap, for a player who fights \
                 openly), Stalkers (silent dogs that search, besiege and surround, for a player who hides), \
                 Lull (fewer and smaller packs, for a player who is struggling), Balanced (no change). Which \
                 option?",
                profile.describe()
            );
            if ai.status == Status::Ready && ai.choose(SYSTEM, &user, &options) {
                d.waiting = Some(0.0);
            } else {
                decided = Some((rule_style(&profile), false));
            }
        }
    }
    if let Some((style, by_ai)) = decided {
        d.waiting = None;
        if style != d.style {
            d.announce = Some(style);
        }
        d.style = style;
        d.by_ai = by_ai;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(minutes: f32) -> Profile {
        Profile {
            time: minutes * 60.0,
            ..default()
        }
    }

    /// The rules match the play style.
    #[test]
    fn rules_follow_the_player() {
        assert_eq!(rule_style(&played(3.0)), Style::Balanced);
        let fighter = Profile {
            kills: 4.0,
            shots: 30.0,
            run: 120.0,
            ..played(3.0)
        };
        assert_eq!(rule_style(&fighter), Style::Hunters);
        let hider = Profile {
            crouch: 100.0,
            indoor: 120.0,
            ..played(3.0)
        };
        assert_eq!(rule_style(&hider), Style::Stalkers);
        let beaten = Profile {
            damage: 150.0,
            deaths: 1.0,
            ..fighter
        };
        assert_eq!(rule_style(&beaten), Style::Lull);
    }

    /// The menu words are the ones the AI is offered, each once.
    #[test]
    fn menu_words_are_distinct() {
        let names: Vec<&str> = Style::ALL.iter().map(|s| s.name()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }
}
