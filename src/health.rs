//! Health: a bar at the bottom left (green, yellow, red), a red flash on every hit, regeneration
//! (`REGEN` per second, times the player's setting, after `REGEN_AFTER` seconds without damage) and death: at 0 the screen goes dark red
//! with "You died" for `DEAD_TIME` seconds (no control meanwhile), then the player respawns at the spawn point with full health.
//! Full health is the player's (`Player::max_health`, 100 × `Knob::MaxHealth`): the bar, its number and the
//! regrowth follow it.

use bevy::prelude::*;

use crate::player::Player;
use crate::sound::{Sfx, SoundQueue};

pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_health)
            .add_systems(Update, health.after(crate::player::PlayerSet));
    }
}

/// A hit smaller than this (a tiny creature's nibble) only flashes faintly; such nibbles are heard at most
/// every `NIBBLE_GAP` s.
const NIBBLE: f32 = 2.0;
const NIBBLE_GAP: f32 = 0.6;
#[allow(non_snake_case)]
#[inline]
fn REGEN() -> f32 {
    crate::params::get(crate::params::HEALTH_REGEN)
}
#[allow(non_snake_case)]
#[inline]
fn REGEN_AFTER() -> f32 {
    crate::params::get(crate::params::HEALTH_REGEN_AFTER)
}
#[allow(non_snake_case)]
#[inline]
fn DEAD_TIME() -> f32 {
    crate::params::get(crate::params::HEALTH_DEAD_TIME)
}
#[allow(non_snake_case)]
#[inline]
fn BAR_W() -> f32 {
    crate::params::get(crate::params::HEALTH_BAR_W)
}
#[derive(Component)]
struct Fill;

#[derive(Component)]
struct HealthText;

/// Full-screen red: a flash on damage, solid while dead.
#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct DeadText;

fn setup_health(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(12.0),
                width: Val::Px(BAR_W()),
                height: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            crate::hud::HudPart(crate::tuning::Knob::HealthBar),
        ))
        .with_children(|c| {
            c.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.3, 0.8, 0.3)),
                Fill,
            ));
        });
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(BAR_W() + 22.0),
            bottom: Val::Px(9.0),
            ..default()
        },
        HealthText,
        crate::hud::HudPart(crate::tuning::Knob::HealthBar),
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
        GlobalZIndex(5),
        Overlay,
        children![(
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(48.0),
                ..default()
            },
            TextColor(Color::srgb(0.9, 0.85, 0.8)),
            DeadText,
        )],
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn health(
    time: Res<Time>,
    mut player: Single<&mut Player>,
    mut fill: Single<(&mut Node, &mut BackgroundColor), With<Fill>>,
    mut text: Single<&mut Text, (With<HealthText>, Without<DeadText>)>,
    mut overlay: Single<&mut BackgroundColor, (With<Overlay>, Without<Fill>)>,
    mut dead_text: Single<&mut Text, With<DeadText>>,
    mut sound: ResMut<SoundQueue>,
    tuning: Res<crate::tuning::Tuning>,
    level: Res<crate::level::Level>,
    mut state: Local<(f32, f32, Option<f32>)>,
    mut nibbles: Local<(f32, f32)>,
) {
    let dt = time.delta_secs();
    // (last health, flash, seconds dead)
    let (last, flash, dead) = &mut *state;
    if *last == 0.0 && dead.is_none() {
        *last = player.health;
    }
    show_bar(player.health, player.max_health(), &mut fill, &mut text);
    if let Some(t) = dead {
        *t += dt;
        overlay.0 = Color::srgba(0.25, 0.0, 0.0, 0.85);
        dead_text.0 = "You died".into();
        if *t > DEAD_TIME() {
            player.respawn(level.home);
            *dead = None;
            *last = player.health;
            dead_text.0 = String::new();
            overlay.0 = Color::NONE;
        }
        return;
    }
    // A real hit flashes and is heard at once; the nibbles of tiny creatures (below `NIBBLE` a hit) add up
    // to a faint flash and a soft sound at most every `NIBBLE_GAP` s.
    let (nibbled, gap) = &mut *nibbles;
    *gap -= dt;
    if player.health < *last {
        let hit = *last - player.health;
        if hit >= NIBBLE {
            *flash = (hit / 30.0).clamp(0.25, 0.7);
            sound.play(Sfx::Hurt, None, 0.7);
        } else {
            *nibbled += hit;
            *flash = flash.max((*nibbled / 30.0).clamp(0.03, 0.2));
            if *gap <= 0.0 {
                *gap = NIBBLE_GAP;
                sound.play(Sfx::Hurt, None, 0.2);
                *nibbled = 0.0;
            }
        }
    }
    if player.health <= 0.0 {
        *dead = Some(0.0);
        player.dead = true;
        return;
    }
    player.since_hurt += dt;
    if player.since_hurt > REGEN_AFTER() {
        player.health = (player.health + REGEN() * tuning.get(crate::tuning::Knob::Regen) * dt)
            .min(player.max_health());
    }
    *last = player.health;
    *flash = (*flash - dt * 1.5).max(0.0);
    overlay.0 = Color::srgba(0.7, 0.0, 0.0, *flash * 0.5);

    show_bar(player.health, player.max_health(), &mut fill, &mut text);
}

/// The bar's width in percent, its colour and its number for a health out of a full one (0 while dead).
fn bar(health: f32, full: f32) -> (f32, Color, String) {
    let health = health.max(0.0);
    let k = (health / full).clamp(0.0, 1.0);
    let color = if k > 0.6 {
        Color::srgb(0.3, 0.8, 0.3)
    } else if k > 0.3 {
        Color::srgb(0.9, 0.75, 0.2)
    } else {
        Color::srgb(0.9, 0.2, 0.15)
    };
    (k * 100.0, color, format!("{health:.0}"))
}

/// Shows the health on the bar and its number, every frame, also on the death screen.
fn show_bar(
    health: f32,
    full: f32,
    fill: &mut (Mut<Node>, Mut<BackgroundColor>),
    text: &mut Mut<Text>,
) {
    let (width, color, number) = bar(health, full);
    fill.0.width = Val::Percent(width);
    fill.1.0 = color;
    text.0 = number;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The death screen's bar is empty and red, never the full bar of the frame before.
    #[test]
    fn dead_bar_is_empty() {
        let (width, color, number) = bar(-12.0, 100.0);
        assert_eq!(width, 0.0);
        assert_eq!(color, Color::srgb(0.9, 0.2, 0.15));
        assert_eq!(number, "0");
        assert_eq!(bar(100.0, 100.0).0, 100.0);
    }
}
