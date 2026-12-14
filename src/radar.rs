//! Radar at the bottom left, above the health bar: a round screen turning with the view (up is where the
//! player looks), the player in the middle, everything alive within its range (`Knob::RadarRange`, 60 m as designed, read live) as a dot coloured by its side
//! (`dot_color`): creatures red (enemies), amber (neutral), green (friends and pets); strangers pale (enemies;
//! pink when they noticed the player), grey (neutral), green (friends); other players violet (enemies),
//! yellow (neutral), cyan (friends). Weapons lying in the streets (`loot`) come first, in their rarity's colour.

use bevy::prelude::*;

use crate::player::Player;
use crate::targets::{Blip, Killed, Kind, Side, Sided};

pub struct RadarPlugin;

impl Plugin for RadarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_radar)
            .add_systems(Update, radar.after(crate::player::PlayerSet));
    }
}

const SIZE: f32 = 150.0;
const DOT: f32 = 7.0;
/// Dot nodes kept for blips; more blips than this are not shown.
const DOTS: usize = 32;

#[derive(Component)]
struct Dot(usize);

fn setup_radar(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(36.0),
                width: Val::Px(SIZE),
                height: Val::Px(SIZE),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.08, 0.03, 0.55)),
            BorderColor::all(Color::srgba(0.4, 0.9, 0.5, 0.6)),
            crate::hud::HudPart(crate::tuning::Knob::Radar),
        ))
        .with_children(|c| {
            // Range ring at half distance and the player marker.
            c.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(SIZE / 4.0 - 1.0),
                    top: Val::Px(SIZE / 4.0 - 1.0),
                    width: Val::Px(SIZE / 2.0),
                    height: Val::Px(SIZE / 2.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(Color::srgba(0.4, 0.9, 0.5, 0.25)),
            ));
            c.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(SIZE / 2.0 - 4.0),
                    top: Val::Px(SIZE / 2.0 - 4.0),
                    width: Val::Px(6.0),
                    height: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.5, 1.0, 0.6)),
            ));
            for i in 0..DOTS {
                c.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(DOT),
                        height: Val::Px(DOT),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                    Visibility::Hidden,
                    Dot(i),
                ));
            }
        });
}

/// A dot's colour: by what it is, its side, and whether it noticed the player (a stranger).
fn dot_color(kind: Kind, side: Side, alert: bool) -> Color {
    match (kind, side) {
        (Kind::Pet, _) | (Kind::Dog | Kind::Stranger, Side::Friend) => Color::srgb(0.25, 1.0, 0.35),
        (Kind::Dog, Side::Enemy) => Color::srgb(1.0, 0.25, 0.2),
        (Kind::Dog, Side::Neutral) => Color::srgb(1.0, 0.75, 0.2),
        (Kind::Stranger, Side::Enemy) if alert => Color::srgb(1.0, 0.4, 0.8),
        (Kind::Stranger, Side::Enemy) => Color::srgb(0.9, 0.9, 0.8),
        (Kind::Stranger, Side::Neutral) => Color::srgb(0.5, 0.5, 0.5),
        (Kind::Rival, Side::Enemy) => Color::srgb(0.8, 0.3, 1.0),
        (Kind::Rival, Side::Neutral) => Color::srgb(0.95, 0.85, 0.3),
        (Kind::Rival, Side::Friend) => Color::srgb(0.3, 0.85, 1.0),
    }
}

fn radar(
    camera: Single<&Transform, With<Player>>,
    blips: Query<(&Blip, &GlobalTransform, Option<&Sided>), Without<Killed>>,
    loot: Query<(&crate::loot::Pickup, &GlobalTransform)>,
    mut dots: Query<(&Dot, &mut Node, &mut BackgroundColor, &mut Visibility)>,
    tuning: Res<crate::tuning::Tuning>,
) {
    if !tuning.on(crate::tuning::Knob::Radar) {
        return;
    }
    let range = tuning.get(crate::tuning::Knob::RadarRange);
    let eye = camera.translation;
    let f = camera.forward();
    // Screen up = the view direction, screen right = its right.
    let (fwd, right) = (
        Vec2::new(f.x, f.z).normalize_or_zero(),
        Vec2::new(-f.z, f.x).normalize_or_zero(),
    );
    // On the screen, whether a pet, the colour.
    let on_screen = |at: Vec3| {
        let d = at - eye;
        let flat = Vec2::new(d.x, d.z);
        (flat.length() < range).then(|| Vec2::new(flat.dot(right), -flat.dot(fwd)))
    };
    let mut shown: Vec<(Vec2, bool, Color)> = loot
        .iter()
        .filter_map(|(p, tf)| on_screen(tf.translation()).map(|at| (at, false, p.rarity().color())))
        .chain(blips.iter().filter_map(|(b, tf, sided)| {
            let side = sided.map_or(Side::Enemy, |s| s.side);
            on_screen(tf.translation()).map(|at| (at, b.0 == Kind::Pet, dot_color(b.0, side, b.1)))
        }))
        .collect();
    shown.truncate(DOTS);
    let scale = (SIZE / 2.0 - DOT) / range;
    for (dot, mut node, mut color, mut vis) in &mut dots {
        match shown.get(dot.0) {
            Some((p, pet, dot)) => {
                // A pet close by (they walk a few meters off) stays clear of the player mark in the middle.
                let min = 2.0 * DOT / scale;
                let p = &if *pet && p.length() < min {
                    p.normalize_or(Vec2::NEG_Y) * min
                } else {
                    *p
                };
                node.left = Val::Px(SIZE / 2.0 + p.x * scale - DOT / 2.0 - 1.0);
                node.top = Val::Px(SIZE / 2.0 + p.y * scale - DOT / 2.0 - 1.0);
                color.0 = *dot;
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every group shows its side in its own colours; a stranger that noticed the player is pink, a neutral
    /// one never is.
    #[test]
    fn colours_by_side() {
        let red = Color::srgb(1.0, 0.25, 0.2);
        let green = Color::srgb(0.25, 1.0, 0.35);
        assert_eq!(dot_color(Kind::Dog, Side::Enemy, false), red);
        assert_eq!(dot_color(Kind::Dog, Side::Friend, true), green);
        assert_eq!(dot_color(Kind::Pet, Side::Friend, false), green);
        assert_eq!(dot_color(Kind::Stranger, Side::Friend, false), green);
        assert_eq!(
            dot_color(Kind::Stranger, Side::Enemy, true),
            Color::srgb(1.0, 0.4, 0.8)
        );
        assert_eq!(
            dot_color(Kind::Stranger, Side::Neutral, true),
            dot_color(Kind::Stranger, Side::Neutral, false)
        );
        let rivals: Vec<Color> = Side::ALL
            .iter()
            .map(|s| dot_color(Kind::Rival, *s, false))
            .collect();
        assert!(rivals[0] != rivals[1] && rivals[1] != rivals[2] && rivals[0] != rivals[2]);
    }
}
