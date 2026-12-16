//! Day and night: the clock runs `DAY_SECONDS` real seconds per 24 h and starts at a random hour on launch
//! and on every new world (N); a scripted run (`script`) starts at noon. The one directional light is the sun by day (rising in the east at 6:00,
//! highest at noon, warm near the horizon) and the moon by night (dim, bluish, from the opposite side);
//! sky, fog and ambient light follow: blue day, orange dusk and dawn, dark navy night; the city's look
//! (`look`) may give the sky, fog, sun, moon their own colours and the light its own brightness. A sun disc and a moon
//! disc sit far away in the sky along the light directions (unlit, no fog, behind clouds and buildings). The
//! hour is shown under the fps. The weather (`weather`) darkens the sun or moon, the ambient light and the
//! sky toward grey by its gloom (a heavy one hides the discs), smog and meteors tint the sky and the fog
//! (`Weather::tint`), and a storm's lightning flashes the ambient light and the sky.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::level::Rng;
use crate::look::{Light, SkyColor};
use crate::player::Player;
use crate::tuning::Tuning;

pub struct DaylightPlugin;

impl Plugin for DaylightPlugin {
    fn build(&self, app: &mut App) {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        // A scripted run starts at noon with a fixed seed, so its screenshots compare.
        let mut rng = Rng(crate::script::seed().unwrap_or(seed) ^ 0xDA7);
        let hour = if crate::script::on() {
            12.0
        } else {
            rng.range(0.0, 24.0)
        };
        app.insert_resource(DayTime { hour, rng })
            .add_systems(Startup, (setup_clock, setup_discs))
            .add_systems(
                Update,
                (advance, apply, place_discs)
                    .chain()
                    .after(crate::player::PlayerSet),
            );
    }
}

/// Real seconds for a full day.
#[allow(non_snake_case)]
#[inline]
fn DAY_SECONDS() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_DAY_SECONDS)
}
#[allow(non_snake_case)]
#[inline]
fn SUN_LUX() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_SUN_LUX)
}
#[allow(non_snake_case)]
#[inline]
fn MOON_LUX() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_MOON_LUX)
}
#[allow(non_snake_case)]
#[inline]
fn DAY_AMBIENT() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_DAY_AMBIENT)
}
#[allow(non_snake_case)]
#[inline]
fn NIGHT_AMBIENT() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_NIGHT_AMBIENT)
}
const DAY_SKY: Vec3 = Vec3::new(0.62, 0.77, 0.93);
const DUSK_SKY: Vec3 = Vec3::new(0.86, 0.55, 0.38);
const NIGHT_SKY: Vec3 = Vec3::new(0.02, 0.03, 0.07);

/// How far the sun and moon discs sit from the camera (inside the 1000 m far plane, beyond the clouds).
#[allow(non_snake_case)]
#[inline]
fn DISC_DISTANCE() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_DISC_DISTANCE)
}
#[allow(non_snake_case)]
#[inline]
fn SUN_RADIUS() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_SUN_RADIUS)
}
#[allow(non_snake_case)]
#[inline]
fn MOON_RADIUS() -> f32 {
    crate::params::get(crate::params::DAYLIGHT_MOON_RADIUS)
}
#[derive(Component)]
enum Disc {
    Sun,
    Moon,
}

#[derive(Resource)]
pub struct DayTime {
    /// Hour of the day, 0..24.
    pub hour: f32,
    rng: Rng,
}

impl DayTime {
    /// A time of day at this hour (for tests).
    #[cfg(test)]
    pub(crate) fn at(hour: f32) -> DayTime {
        DayTime { hour, rng: Rng(1) }
    }
}

#[derive(Component)]
struct Clock;

fn setup_clock(mut commands: Commands) {
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(crate::hud::CORNER_TOP + crate::hud::CORNER_LINE),
            left: Val::Px(crate::hud::CORNER_LEFT),
            ..default()
        },
        Clock,
        crate::hud::HudPart(crate::tuning::Knob::Corner),
    ));
}

fn setup_discs(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (disc, radius, color) in [
        (Disc::Sun, SUN_RADIUS(), Color::srgb(1.0, 0.95, 0.8)),
        (Disc::Moon, MOON_RADIUS(), Color::srgb(0.8, 0.84, 0.92)),
    ] {
        commands.spawn((
            // A flat square turned to the player (`place_discs`).
            Mesh3d(meshes.add(Cuboid::new(radius * 1.8, radius * 1.8, radius * 0.01))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                fog_enabled: false,
                ..default()
            })),
            Transform::default(),
            NotShadowCaster,
            disc,
        ));
    }
}

/// The clock runs; N rolls a new hour.
pub(crate) fn advance(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    tuning: Res<crate::tuning::Tuning>,
    mut day: ResMut<DayTime>,
) {
    if keys.just_pressed(KeyCode::KeyN) {
        day.hour = day.rng.range(0.0, 24.0);
    }
    // The player can speed time up or stop it (`Tuning::time_speed`).
    day.hour = (day.hour
        + time.delta_secs() * tuning.get(crate::tuning::Knob::TimeSpeed) * 24.0 / DAY_SECONDS())
    .rem_euclid(24.0);
}

/// Sun height for an hour: -1 at midnight, 0 at 6:00 and 18:00, 1 at noon.
pub fn sun_height(hour: f32) -> f32 {
    ((hour - 6.0) / 24.0 * std::f32::consts::TAU).sin()
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Unit directions to the sun and to the moon for an hour, and the sun height (`sun_height`).
fn directions(hour: f32) -> (f32, Vec3, Vec3) {
    let h = sun_height(hour);
    // Compass angle of the sun: east (+x) at 6:00, south (+z) at noon, west at 18:00.
    let az = (hour - 6.0) / 24.0 * std::f32::consts::TAU;
    let sun = Vec3::new(az.cos(), 0.0, az.sin()) * (1.0 - h * h).max(0.0).sqrt() + Vec3::Y * h;
    let moon = Vec3::new(-sun.x, -sun.y * 0.8 + 0.2, -sun.z).normalize_or(Vec3::Y);
    (h, sun, moon)
}

/// Low sun is warm (1), high sun white (0).
fn warmth(h: f32) -> f32 {
    1.0 - smooth(0.05, 0.4, h)
}

/// A colour as a vector of its sRGB channels.
fn rgb(c: Color) -> Vec3 {
    let s = c.to_srgba();
    Vec3::new(s.red, s.green, s.blue)
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn apply(
    day: Res<DayTime>,
    tuning: Res<Tuning>,
    mut light: Single<(&mut DirectionalLight, &mut Transform), Without<Player>>,
    mut fog: Single<&mut DistanceFog, With<Player>>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clock: Single<&mut Text, With<Clock>>,
    flash: Res<crate::weather::Flash>,
) {
    let (h, sun_dir, moon_dir) = directions(day.hour);
    let day_k = smooth(-0.05, 0.25, h);
    let night_k = smooth(0.0, -0.2, h);
    let (lit, dir) = if h > -0.02 {
        (day_k, sun_dir)
    } else {
        (night_k, moon_dir)
    };
    let (dl, tf) = &mut *light;
    // The city's look (`look::CityLook`) may colour the sky and the lights and scale their brightness; the
    // weather darkens them (`Weather::gloom`) and a storm's lightning flashes (`weather::Flash`).
    let look = &tuning.city;
    let gloom = tuning.weather.gloom();
    let flash = flash.0;
    // Low sun is warm, high sun white, the moon bluish.
    let warm = warmth(h);
    dl.illuminance = if h > -0.02 {
        SUN_LUX() * lit * look.light(Light::Sun)
    } else {
        MOON_LUX() * lit * look.light(Light::Moon)
    } * (1.0 - gloom);
    let tint = Vec3::new(1.0, 1.0 - 0.25 * warm, 1.0 - 0.5 * warm);
    dl.color = if h > -0.02 {
        let c = look.sky(SkyColor::Sun).map_or(Vec3::ONE, rgb) * tint;
        Color::srgb(c.x, c.y, c.z)
    } else {
        look.sky(SkyColor::Moon)
            .unwrap_or(Color::srgb(0.6, 0.7, 1.0))
    };
    let pos = dir * 60.0;
    **tf = Transform::from_translation(pos).looking_at(Vec3::ZERO, Vec3::Y);

    // Sky: night -> dusk around the horizon -> day.
    let dusk = smooth(-0.2, 0.0, h) * (1.0 - smooth(0.05, 0.3, h));
    let day_sky = look.sky(SkyColor::Day).map_or(DAY_SKY, rgb);
    let night_sky = look.sky(SkyColor::Night).map_or(NIGHT_SKY, rgb);
    let dusk_sky = look.sky(SkyColor::Dusk).map_or(DUSK_SKY, rgb);
    let daylight = smooth(-0.1, 0.25, h);
    let base = night_sky.lerp(day_sky, daylight);
    let sky = base.lerp(dusk_sky, dusk * 0.6);
    // Overcast: toward a grey as bright as the sky's light; a lightning flash lights it up.
    let grey = Vec3::splat(0.5 * daylight + 0.03);
    let sky = sky.lerp(grey, gloom * 0.8);
    // Smog and meteors tint it (darker at night).
    let sky = tuning.weather.tint().map_or(sky, |(c, share)| {
        sky.lerp(c * (0.08 + 0.92 * daylight), share)
    });
    let sky = sky.lerp(Vec3::new(0.85, 0.87, 1.0), flash * 0.7);
    let color = Color::srgb(sky.x, sky.y, sky.z);
    clear.0 = color;
    // A fog colour of its own darkens at night like the sky.
    fog.color = look.sky(SkyColor::Fog).map_or(color, |c| {
        let f = rgb(c) * (0.06 + 0.94 * daylight);
        Color::srgb(f.x, f.y, f.z)
    });
    let (day_amb, night_amb) = (
        DAY_AMBIENT() * look.light(Light::Day),
        NIGHT_AMBIENT() * look.light(Light::Night),
    );
    ambient.brightness = (night_amb + (day_amb - night_amb) * smooth(-0.15, 0.2, h))
        * (1.0 - gloom * 0.6)
        + flash * 2500.0;
    let natural = if h > -0.05 {
        Vec3::ONE
    } else {
        Vec3::new(0.7, 0.75, 1.0)
    };
    // A sky of its own colour tints the light it gives, a little.
    let own = if h > -0.05 {
        look.sky(SkyColor::Day)
    } else {
        look.sky(SkyColor::Night)
    };
    let a = own.map_or(natural, |c| {
        let v = rgb(c);
        natural.lerp(v / v.max_element().max(0.01), 0.35)
    });
    ambient.color = Color::srgb(a.x, a.y, a.z);

    let minutes = (day.hour * 60.0) as u32;
    clock.0 = format!("{:02}:{:02}", minutes / 60, minutes % 60);
}

/// The discs follow the camera, so they stay at one spot in the sky; hidden below the horizon (the moon also
/// by full day). The sun is orange near the horizon, pale yellow-white high up.
#[allow(clippy::type_complexity)]
fn place_discs(
    day: Res<DayTime>,
    tuning: Res<Tuning>,
    camera: Single<&Transform, With<Player>>,
    mut discs: Query<
        (
            &Disc,
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Without<Player>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (h, sun_dir, moon_dir) = directions(day.hour);
    let eye = camera.translation;
    for (disc, mut tf, mut vis, mat) in &mut discs {
        let (d, shown) = match disc {
            Disc::Sun => (sun_dir, sun_dir.y > -0.05),
            Disc::Moon => (moon_dir, moon_dir.y > -0.05 && h < 0.15),
        };
        tf.translation = eye + d * DISC_DISTANCE();
        let up = if d.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
        tf.look_to(-d, up);
        // A heavy overcast hides them.
        *vis = if shown && tuning.weather.gloom() < 0.4 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let Some(mut m) = materials.get_mut(&mat.0) else {
            continue;
        };
        let look = &tuning.city;
        m.base_color = match disc {
            Disc::Sun => {
                let warm = warmth(h);
                let natural = Vec3::new(1.0, 0.95 - 0.4 * warm, 0.8 - 0.55 * warm);
                let c = look
                    .sky(SkyColor::Sun)
                    .map_or(natural, |c| rgb(c) * (natural * 0.3 + 0.7));
                Color::srgb(c.x, c.y, c.z)
            }
            Disc::Moon => look
                .sky(SkyColor::Moon)
                .unwrap_or(Color::srgb(0.8, 0.84, 0.92)),
        };
    }
}
