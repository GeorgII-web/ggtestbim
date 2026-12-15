//! Top line of the screen: "~ help" on the left (~ unfolds the controls under it), the compass in the center
//! (a strip of 15 degree ticks with N/E/S/W around the view direction, a marker under the middle, the heading
//! in degrees right of the strip; north is -z, headings grow clockwise) and the frame rate on the right.
//! The parts of the screen the player may hide (`HudPart`: the compass, the fps / clock / artifact corner,
//! the radar, the health bar) follow their switches in `tuning` on a change (`show_parts`); the crosshair
//! follows its switch in `weapon`.

use bevy::prelude::*;

use crate::player::Player;
use crate::tuning::{Knob, Tuning};

/// A part of the screen shown while its switch is on.
#[derive(Component)]
pub(crate) struct HudPart(pub(crate) Knob);

/// Shows or hides the parts of the screen by their switches, on a change of the settings.
fn show_parts(tuning: Res<Tuning>, mut parts: Query<(&HudPart, &mut Visibility)>) {
    if !tuning.is_changed() {
        return;
    }
    for (part, mut vis) in &mut parts {
        let want = if tuning.on(part.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (setup_compass, setup_corners))
            .add_systems(Update, (compass, toggle_help, show_parts));
    }
}

/// Ticks shown on each side of the heading.
const HALF: i32 = 8;
const TICK_DEG: i32 = 15;

const HELP_HINT: &str = "~ help";
const HELP: &str = "~ help
WASD move (runs) | Shift walk | Ctrl crouch | Space jump | mouse look
Ctrl + Space high jump (ledges, windows) | Flying: WASD along the view, Space up, Ctrl down | Right click optic, wheel zoom | Click grab mouse | Esc release
Left click shoot or throw | 1 pistol (weak) | 2 artifact gun (kills at once, uses your artifacts) | 3 bombs (blast after 1.5 s) | 4 light sticks (5 min) | 5-0 other weapons | Q next weapon | R reload | N new world | G shadows | F flashlight (you are seen from farther) | E rope: throw at a roof or wall and hang on it, W / S along it, Space jumps off, E lets go (the rope is gone then) | F2 render resolution | F9 download the watch's voice input | F4 switch the watch's AI model | F10 watch tip | Enter ask the watch (Enter send, Esc cancel) | hold Tab to ask it by voice; it speaks its answers | Say or type commands: \"more dogs\", \"low gravity\", \"god mode\", \"stop time\", \"make the trees red\", \"make it night\", \"reset everything\"
The clock under the fps: day and night pass in 20 minutes | Radar bottom left, colour by side: creatures red (enemies), amber (neutral), green (friends, pets); strangers pale (pink: they noticed you), grey (neutral), green (friends); other players violet (enemies), yellow (neutral), cyan (friends) | Dogs and strangers hear your steps (crouch to sneak) and shots | Deep pits hide glowing artifacts: walk into one to take it | Dogs hunt in bigger, harder packs at night";

#[derive(Component)]
struct Compass;

/// The compass text after "S": the root `Text` holds the strip up to S, this span the red S, the next one
/// the rest. Without an S in view the root holds everything and the spans are empty.
#[derive(Component)]
struct CompassSouth;

#[derive(Component)]
struct CompassRest;

const SOUTH_COLOR: Color = Color::srgb(0.95, 0.2, 0.15);

#[derive(Component)]
struct Help;

#[derive(Component)]
struct Fps;

/// The help hint at the top left and the frame rate at the top right.
fn setup_corners(mut commands: Commands) {
    let font = TextFont {
        font_size: FontSize::Px(18.0),
        ..default()
    };
    commands.spawn((
        Text::new(HELP_HINT),
        font.clone(),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(8.0),
            ..default()
        },
        Help,
    ));
    commands.spawn((
        Text::new(""),
        font,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            right: Val::Px(8.0),
            ..default()
        },
        Fps,
        HudPart(Knob::Corner),
    ));
}

/// ~ (the key left of 1) shows or hides the controls under the hint.
fn toggle_help(keys: Res<ButtonInput<KeyCode>>, mut text: Single<&mut Text, With<Help>>) {
    if keys.just_pressed(KeyCode::Backquote) {
        text.0 = if text.0 == HELP_HINT { HELP } else { HELP_HINT }.into();
    }
}

fn setup_compass(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            HudPart(Knob::Compass),
        ))
        .with_children(|c| {
            c.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                // Left-justified so the marker line lines up with the strip above it.
                TextLayout::justify(Justify::Left),
                Compass,
                children![
                    (TextSpan::new(""), TextColor(SOUTH_COLOR), CompassSouth),
                    (TextSpan::new(""), CompassRest),
                ],
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn compass(
    time: Res<Time>,
    mut fps: Local<f32>,
    camera: Single<&Transform, With<Player>>,
    mut text: Single<&mut Text, With<Compass>>,
    mut south: Single<&mut TextSpan, (With<CompassSouth>, Without<CompassRest>)>,
    mut rest: Single<&mut TextSpan, (With<CompassRest>, Without<CompassSouth>)>,
    mut fps_text: Single<&mut Text, (With<Fps>, Without<Compass>)>,
    scale: Option<Res<crate::render_scale::RenderScale>>,
) {
    // Frames per second, smoothed over about half a second.
    let dt = time.delta_secs().max(1e-4);
    *fps += (1.0 / dt - *fps) * (dt * 2.0).min(1.0);
    let f = camera.forward();
    let heading = f.x.atan2(-f.z).to_degrees().rem_euclid(360.0);
    let base = (heading / TICK_DEG as f32).round() as i32 * TICK_DEG;
    let strip: Vec<&str> = (-HALF..=HALF)
        .map(|i| match (base + i * TICK_DEG).rem_euclid(360) {
            0 => "N",
            90 => "E",
            180 => "S",
            270 => "W",
            45 | 135 | 225 | 315 => "+",
            _ => ".",
        })
        .collect();
    let marker = format!(
        "{}^{}",
        "  ".repeat(HALF as usize),
        "  ".repeat(HALF as usize)
    );
    // Five spaces in front balance the "  297" behind, so the strip stays centered on the screen.
    let all = format!(
        "     {}  {:03.0}\n     {}",
        strip.join(" "),
        heading,
        marker
    );
    // The strip has at most one S (17 ticks of 15 degrees cover 240).
    let (head, s, tail) = match all.find('S') {
        Some(i) => (&all[..i], "S", &all[i + 1..]),
        None => (all.as_str(), "", ""),
    };
    text.0 = head.into();
    south.0 = s.into();
    rest.0 = tail.into();
    // The render resolution (F2) next to the frame rate.
    let res = scale.map_or(String::new(), |s| format!("{}p  ", s.height()));
    fps_text.0 = format!("{res}{:.0} fps", *fps);
}
