//! Clouds: flat square slabs high above the city (one box each, the side random, `THICK` thick), drifting with
//! the wind and casting moving square shadows. A cloud that drifts or is left too far from the player comes back on the
//! opposite side with a new random size. Their color follows the time of day: white by day, orange at dawn and
//! dusk, dark slate at night; or the colour the city's look gives them (`look`); the weather greys them.
//! The settings (`tuning`): how many (`Knob::Clouds`, 45 as designed, 0-200: clouds are added or taken away
//! at once), their size and height (factors on every cloud, applied on a change) and the wind
//! (`weather::wind`, stronger in a storm).

use bevy::prelude::*;

use crate::level::{Level, Rng};
use crate::player::Player;
use crate::tuning::{Knob, Tuning};

pub struct CloudsPlugin;

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_clouds)
            .add_systems(Update, (follow, drift, tint).chain());
    }
}

const COUNT: usize = 45;
/// Horizontal distance from the player within which clouds live.
#[allow(non_snake_case)]
#[inline]
fn RANGE() -> f32 {
    crate::params::get(crate::params::CLOUDS_RANGE)
}

/// A cloud slab's thickness as designed (m; the size setting multiplies it with the side).
const THICK: f32 = 2.0;

/// A cloud, the height it floats at and its side as designed (the height and size settings multiply them).
#[derive(Component)]
pub(crate) struct Cloud {
    height: f32,
    side: f32,
}

impl Cloud {
    /// A cloud at this height with a random side.
    fn new(height: f32, rng: &mut Rng) -> Cloud {
        Cloud {
            height,
            side: rng.range(18.0, 38.0) * rng.range(0.6, 1.6),
        }
    }

    /// The slab's scale for the size setting.
    fn scale(&self, size: f32) -> Vec3 {
        Vec3::new(self.side, THICK, self.side) * size
    }
}

#[derive(Resource)]
struct CloudAssets {
    cube: Handle<Mesh>,
    white: Handle<StandardMaterial>,
    /// Draws the clouds added by the setting (the level's own draws stay those of the design).
    rng: Rng,
}

fn setup_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut level: ResMut<Level>,
) {
    let assets = CloudAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        white: materials.add(StandardMaterial {
            base_color: Color::srgb(0.97, 0.97, 1.0),
            unlit: true,
            fog_enabled: false,
            ..default()
        }),
        rng: Rng(0xC10D_5EED),
    };
    for _ in 0..COUNT {
        let rng = &mut level.rng;
        let x = rng.range(-RANGE(), RANGE());
        let height = rng.range(90.0, 140.0);
        let at = Vec3::new(x, height, rng.range(-RANGE(), RANGE()));
        let cloud = Cloud::new(height, rng);
        commands.spawn(slab(&assets, at, cloud, 1.0));
    }
    commands.insert_resource(assets);
}

/// A cloud: one flat square box, axis-aligned like the city.
fn slab(a: &CloudAssets, at: Vec3, cloud: Cloud, size: f32) -> impl Bundle {
    (
        Mesh3d(a.cube.clone()),
        MeshMaterial3d(a.white.clone()),
        Transform::from_translation(at).with_scale(cloud.scale(size)),
        cloud,
    )
}

/// How many clouds there should be, their size and height factors: the settings, read on a change.
fn follow(
    mut commands: Commands,
    tuning: Res<Tuning>,
    mut assets: ResMut<CloudAssets>,
    player: Single<&Transform, (With<Player>, Without<Cloud>)>,
    mut clouds: Query<(Entity, &Cloud, &mut Transform)>,
) {
    if !tuning.is_changed() {
        return;
    }
    let want = tuning.get(Knob::Clouds).max(0.0) as usize;
    let (size, high) = (tuning.get(Knob::CloudSize), tuning.get(Knob::CloudHeight));
    let mut n = 0;
    for (e, cloud, mut tf) in &mut clouds {
        n += 1;
        if n > want {
            commands.entity(e).despawn();
            continue;
        }
        let scale = cloud.scale(size);
        if tf.scale != scale {
            tf.scale = scale;
        }
        let y = cloud.height * high;
        if tf.translation.y != y {
            tf.translation.y = y;
        }
    }
    let center = player.translation;
    let a = &mut *assets;
    for _ in n..want {
        let mut rng = Rng(a.rng.next());
        let height = rng.range(90.0, 140.0);
        let at = Vec3::new(
            center.x + rng.range(-RANGE(), RANGE()),
            height * high,
            center.z + rng.range(-RANGE(), RANGE()),
        );
        let cloud = Cloud::new(height, &mut rng);
        commands.spawn(slab(a, at, cloud, size));
    }
}

fn drift(
    time: Res<Time>,
    tuning: Res<Tuning>,
    player: Single<&Transform, (With<Player>, Without<Cloud>)>,
    mut clouds: Query<(&mut Cloud, &mut Transform)>,
    mut level: ResMut<Level>,
) {
    let center = Vec3::new(player.translation.x, 0.0, player.translation.z);
    let wind = crate::weather::wind(&tuning);
    let (size, high) = (tuning.get(Knob::CloudSize), tuning.get(Knob::CloudHeight));
    for (mut cloud, mut tf) in &mut clouds {
        tf.translation += wind * time.delta_secs();
        let rel = Vec3::new(tf.translation.x, 0.0, tf.translation.z) - center;
        if rel.length() > RANGE() + 40.0 {
            let back = -rel.normalize() * RANGE() * 0.95;
            let rng = &mut level.rng;
            let side =
                Vec3::new(-back.z, 0.0, back.x).normalize() * rng.range(-RANGE(), RANGE()) * 0.5;
            *cloud = Cloud::new(rng.range(90.0, 140.0), rng);
            tf.translation = Vec3::new(
                center.x + back.x + side.x,
                cloud.height * high,
                center.z + back.z + side.z,
            );
            tf.scale = cloud.scale(size);
        }
    }
}

fn tint(
    day: Res<crate::daylight::DayTime>,
    tuning: Res<Tuning>,
    assets: Res<CloudAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use crate::daylight::{smooth, sun_height};
    let h = sun_height(day.hour);
    let dusk = Vec3::new(1.0, 0.68, 0.52);
    // A colour of the city's look: that colour by day, darker at night, only a touch of the dusk's glow.
    let own = tuning.city.sky(crate::look::SkyColor::Clouds).map(|c| {
        let s = c.to_srgba();
        Vec3::new(s.red, s.green, s.blue)
    });
    let (white, night, dusk_share) = match own {
        Some(c) => (c, c * 0.18, 0.3),
        None => (Vec3::new(0.97, 0.97, 1.0), Vec3::new(0.13, 0.14, 0.2), 0.7),
    };
    let base = night.lerp(white, smooth(-0.12, 0.25, h));
    let glow = smooth(-0.2, 0.0, h) * (1.0 - smooth(0.05, 0.3, h));
    // Rain and storm clouds are grey.
    let c = base.lerp(dusk, glow * dusk_share) * (1.0 - tuning.weather.gloom() * 0.7);
    if let Some(mut m) = materials.get_mut(&assets.white) {
        m.base_color = Color::srgb(c.x, c.y, c.z);
    }
}
