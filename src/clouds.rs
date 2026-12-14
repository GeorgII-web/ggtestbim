//! Clouds: flat boxes high above the city (a slab and up to two smaller ones on or beside it), drifting with
//! the wind and casting moving shadows. A cloud that drifts or is left too far from the player comes back on the opposite
//! side with a new random shape. Their color follows the time of day: white by day, orange at dawn and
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

/// A cloud and the height it floats at as designed (the height setting multiplies it).
#[derive(Component)]
pub(crate) struct Cloud {
    height: f32,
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
        let root = commands
            .spawn((
                Transform::from_translation(at),
                Visibility::default(),
                Cloud { height },
            ))
            .id();
        shape(&mut commands, &assets, root, rng);
    }
    commands.insert_resource(assets);
}

/// A flat slab round the cloud center and up to two smaller boxes on it or beside it.
fn shape(commands: &mut Commands, a: &CloudAssets, root: Entity, rng: &mut Rng) {
    commands.entity(root).despawn_related::<Children>();
    let size = rng.range(0.6, 1.6);
    let slab = Vec3::new(
        rng.range(24.0, 44.0),
        rng.range(4.0, 7.0),
        rng.range(16.0, 30.0),
    ) * size;
    let mut boxes = vec![(Vec3::ZERO, slab)];
    for _ in 0..rng.below(3) {
        let s = slab
            * Vec3::new(
                rng.range(0.3, 0.6),
                rng.range(0.6, 1.0),
                rng.range(0.3, 0.6),
            );
        let offset = slab
            * Vec3::new(
                rng.range(-0.5, 0.5),
                rng.range(-0.2, 0.6),
                rng.range(-0.5, 0.5),
            );
        boxes.push((offset, s));
    }
    for (offset, s) in boxes {
        let part = commands
            .spawn((
                Mesh3d(a.cube.clone()),
                MeshMaterial3d(a.white.clone()),
                Transform::from_translation(offset).with_scale(s),
            ))
            .id();
        commands.entity(root).add_child(part);
    }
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
        let scale = Vec3::splat(size);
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
        let root = commands
            .spawn((
                Transform::from_translation(at).with_scale(Vec3::splat(size)),
                Visibility::default(),
                Cloud { height },
            ))
            .id();
        shape(&mut commands, a, root, &mut rng);
    }
}

fn drift(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<CloudAssets>,
    tuning: Res<Tuning>,
    player: Single<&Transform, (With<Player>, Without<Cloud>)>,
    mut clouds: Query<(Entity, &mut Cloud, &mut Transform)>,
    mut level: ResMut<Level>,
) {
    let center = Vec3::new(player.translation.x, 0.0, player.translation.z);
    let wind = crate::weather::wind(&tuning);
    let high = tuning.get(Knob::CloudHeight);
    for (e, mut cloud, mut tf) in &mut clouds {
        tf.translation += wind * time.delta_secs();
        let rel = Vec3::new(tf.translation.x, 0.0, tf.translation.z) - center;
        if rel.length() > RANGE() + 40.0 {
            let back = -rel.normalize() * RANGE() * 0.95;
            let rng = &mut level.rng;
            let side =
                Vec3::new(-back.z, 0.0, back.x).normalize() * rng.range(-RANGE(), RANGE()) * 0.5;
            cloud.height = rng.range(90.0, 140.0);
            tf.translation = Vec3::new(
                center.x + back.x + side.x,
                cloud.height * high,
                center.z + back.z + side.z,
            );
            shape(&mut commands, &assets, e, rng);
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
