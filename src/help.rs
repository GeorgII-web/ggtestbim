//! The help window: "~ help" at the top left; ~ (the key left of 1) opens a window in the middle of the screen
//! with every control as a key cap and what it does, in four groups (`SECTIONS`: moving, weapons, tools,
//! world and watch), and tips under them (`TIPS`); ~ again or Esc closes it. The game runs on behind it.

use bevy::prelude::*;

pub struct HelpPlugin;

impl Plugin for HelpPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_help)
            .add_systems(Update, toggle_help);
    }
}

/// The groups of controls: a title and its keys with what they do.
pub(crate) const SECTIONS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Moving",
        &[
            ("W A S D", "move (runs)"),
            ("Shift", "walk"),
            ("Ctrl", "crouch: sneak, fit windows"),
            ("Space", "jump"),
            ("Ctrl+Space", "high jump onto a ledge"),
            ("Mouse", "look"),
            ("Click", "grab the mouse"),
            ("Esc", "free the mouse"),
        ],
    ),
    (
        "Weapons",
        &[
            ("L click", "shoot or throw"),
            ("1", "pistol"),
            ("2", "artifact gun: kills at once"),
            ("3", "bombs (blast after 1.5 s)"),
            ("4", "light sticks (5 min)"),
            ("5 - 0", "other weapons"),
            ("Q", "next weapon"),
            ("R", "reload"),
            ("R click", "optic, wheel zooms"),
            ("V", "optic view: night, heat, x-ray"),
        ],
    ),
    (
        "Tools",
        &[
            ("E", "throw a rope, hang on it"),
            ("W / S", "move along the rope"),
            ("Space", "jump off the rope"),
            ("E", "let go of the rope"),
            ("F", "flashlight (you are seen)"),
            ("Flying", "Space up, Ctrl down"),
        ],
    ),
    (
        "World and watch",
        &[
            ("N", "new world, random game"),
            ("Enter", "ask the watch"),
            ("Hold Tab", "ask it by voice"),
            ("F10", "a tip from the watch"),
            ("F4", "the watch's AI model"),
            ("F9", "save the voice input"),
            ("G", "shadows"),
            ("F2", "render resolution"),
            ("~", "this help"),
        ],
    ),
];

/// Tips under the controls.
pub(crate) const TIPS: [&str; 7] = [
    "Say or type commands: \"more dogs\", \"low gravity\", \"god mode\", \"make it night\", \"reset everything\".",
    "Day and night pass in 20 minutes; dogs hunt in bigger packs at night.",
    "Radar: red enemies, amber neutral, green friends; other players violet.",
    "Hold out in a building and an angry gang may blow it up: when the watch warns, get out.",
    "Dogs hear your steps and shots: crouch to sneak.",
    "Deep pits hide glowing artifacts: walk into one to take it.",
    "Supplies (health, ammo, jetpack, god mode, scope boxes) lie in buildings, pits and streets; the fallen drop all they carried.",
];

const HINT: &str = "~ help";
const ACCENT: Color = Color::srgb(0.5, 0.85, 0.95);
const MUTED: Color = Color::srgb(0.62, 0.68, 0.72);

/// The window (hidden while closed).
#[derive(Component)]
pub(crate) struct HelpWindow;

fn font(px: f32) -> TextFont {
    TextFont {
        font_size: FontSize::Px(px),
        ..default()
    }
}

/// A key cap: the key's name in a small bordered box, `width` wide (one width a group, so the words line
/// up).
fn key_cap(key: &str, width: f32) -> impl Bundle {
    (
        Node {
            width: Val::Px(width),
            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
            justify_content: JustifyContent::Center,
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(5.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.08)),
        BorderColor::all(Color::srgba(0.5, 0.85, 0.95, 0.55)),
        children![(
            Text::new(key),
            font(14.0),
            TextColor(Color::WHITE),
            TextLayout::new(Justify::Center, LineBreak::NoWrap)
        )],
    )
}

fn setup_help(mut commands: Commands) {
    commands.spawn((
        Text::new(HINT),
        font(18.0),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(8.0),
            ..default()
        },
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            GlobalZIndex(20),
            Visibility::Hidden,
            HelpWindow,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(1140.0),
                    max_width: Val::Percent(94.0),
                    max_height: Val::Percent(92.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(10.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.02, 0.05, 0.07)),
                BorderColor::all(Color::srgba(0.4, 0.8, 0.9, 0.6)),
            ))
            .with_children(|panel| {
                // Title line: the name and how to close it.
                panel
                    .spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|t| {
                        t.spawn((Text::new("CONTROLS"), font(24.0), TextColor(ACCENT)));
                        t.spawn((Text::new("~ or Esc to close"), font(14.0), TextColor(MUTED)));
                    });
                // The groups side by side.
                panel
                    .spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(16.0),
                        row_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|groups| {
                        for (title, rows) in SECTIONS {
                            groups
                                .spawn(Node {
                                    width: Val::Px(262.0),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(6.0),
                                    ..default()
                                })
                                .with_children(|g| {
                                    let longest =
                                        rows.iter().map(|(k, _)| k.len()).max().unwrap_or(1);
                                    let cap = longest as f32 * 8.8 + 20.0;
                                    g.spawn((
                                        Text::new(title.to_uppercase()),
                                        font(15.0),
                                        TextColor(ACCENT),
                                        Node {
                                            margin: UiRect::bottom(Val::Px(2.0)),
                                            ..default()
                                        },
                                    ));
                                    for (key, what) in rows {
                                        g.spawn(Node {
                                            column_gap: Val::Px(8.0),
                                            align_items: AlignItems::Center,
                                            ..default()
                                        })
                                        .with_children(
                                            |r| {
                                                r.spawn(key_cap(key, cap));
                                                r.spawn((Text::new(*what), font(14.0)));
                                            },
                                        );
                                    }
                                });
                        }
                    });
                // Tips.
                panel
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            padding: UiRect::top(Val::Px(10.0)),
                            border: UiRect::top(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.4, 0.8, 0.9, 0.25)),
                    ))
                    .with_children(|tips| {
                        tips.spawn((Text::new("TIPS"), font(15.0), TextColor(ACCENT)));
                        for tip in TIPS {
                            tips.spawn((
                                Text::new(format!("- {tip}")),
                                font(14.0),
                                TextColor(MUTED),
                            ));
                        }
                    });
            });
        });
}

/// ~ opens or closes the window, Esc closes it.
fn toggle_help(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Visibility, With<HelpWindow>>,
) {
    let open = **window != Visibility::Hidden;
    let want = if keys.just_pressed(KeyCode::Backquote) {
        !open
    } else if keys.just_pressed(KeyCode::Escape) {
        false
    } else {
        open
    };
    if want != open {
        **window = if want {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every group has keys, every key says what it does, and the main keys are there.
    #[test]
    fn help_lists_the_controls() {
        let keys: Vec<&str> = SECTIONS
            .iter()
            .flat_map(|(_, rows)| rows.iter().map(|(k, _)| *k))
            .collect();
        for k in [
            "W A S D", "Space", "1", "2", "3", "4", "5 - 0", "Q", "R", "E", "F", "N", "~",
        ] {
            assert!(keys.contains(&k), "{k}");
        }
        for (title, rows) in SECTIONS {
            assert!(!rows.is_empty(), "{title}");
            assert!(rows.iter().all(|(k, w)| !k.is_empty() && !w.is_empty()));
        }
    }
}
