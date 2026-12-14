//! Cars on the streets: rare, one in about every third newly generated chunk, driving straight along a street lane through the
//! world, braking for the player in front of them, removed when they reach an unloaded chunk. Their boxes
//! are colliders for the player (bump into them, jump on the roof).
//! A blast makes a car a wreck (`Car::wreck`): it stops, turns dark and stays a collider; on a cut street it
//! drops to the ground under it. A car hit hard explodes itself once after a short fuse (a blast of its own,
//! `destruction::Blasts`), so cars near it go up in a chain, when the chain reaction setting is on.
//! The settings (`tuning`, read live): how many (`Knob::Cars`, a factor on the cars per new chunk, 0 none, up
//! to 5; at 0 the living cars go too), their speed, their size (0.5-3, 3 a truck: the model and the collider scale), reckless drivers (no
//! braking for the player; a car that hits the player hurts by its speed and pushes), parked cars (all stand
//! still); the colours are `world::WorldLook::car_colors` (none: the random paints, else the colours in turn).
//! A change of size or colours rescales or repaints the living cars at once (`restyle`, only on a change).

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

use crate::destruction::{Blast, Blasts};
use crate::level::{Aabb, CHUNK, CHUNK_SIZE, Level, PITCH, WorldCut};
use crate::player::Player;
use crate::tuning::{Knob, Tuning};

pub struct CarsPlugin;

impl Plugin for CarsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CarBoxes(Vec::new()))
            .insert_resource(Parked(Vec::new()))
            .add_systems(Startup, setup_cars)
            .add_systems(Update, (restyle, spawn_cars, drive).chain());
    }
}

/// Share of new chunks that get a car: cars are rare.
#[allow(non_snake_case)]
#[inline]
fn CHANCE() -> f32 {
    crate::params::get(crate::params::CARS_CHANCE)
}
/// Lane center distance from the street center line; a car is 1.8 m wide, so it stays clear of the
/// terrace stairs that reach 1.6 m into the street from the block edge.
#[allow(non_snake_case)]
#[inline]
fn LANE() -> f32 {
    crate::params::get(crate::params::CARS_LANE)
}
#[allow(non_snake_case)]
#[inline]
fn LENGTH() -> f32 {
    crate::params::get(crate::params::CARS_LENGTH)
}
#[allow(non_snake_case)]
#[inline]
fn WIDTH() -> f32 {
    crate::params::get(crate::params::CARS_WIDTH)
}
#[allow(non_snake_case)]
#[inline]
fn HEIGHT() -> f32 {
    crate::params::get(crate::params::CARS_HEIGHT)
}
#[allow(non_snake_case)]
#[inline]
fn ACCEL() -> f32 {
    crate::params::get(crate::params::CARS_ACCEL)
}
#[allow(non_snake_case)]
#[inline]
fn BRAKE() -> f32 {
    crate::params::get(crate::params::CARS_BRAKE)
}
/// Distance ahead in which the player makes a car stop.
#[allow(non_snake_case)]
#[inline]
fn LOOK_AHEAD() -> f32 {
    crate::params::get(crate::params::CARS_LOOK_AHEAD)
}
#[derive(Component)]
pub(crate) struct Car {
    along_x: bool,
    dir: f32,
    pub(crate) speed: f32,
    cruise: f32,
    /// The world it was made in (`Level::world`): a new world (N) or a rebuilt city has cars of its own, so a
    /// wreck of the old one never blows up in the new one.
    world: u32,
    /// A wreck (blasted): it stands, dark; painted dark already; seconds until it explodes itself (hit hard);
    /// it exploded (only once); its own blast is the player's (the chain began with one of the player's).
    wreck: bool,
    dark: bool,
    fuse: Option<f32>,
    blown: bool,
    by_player: bool,
    /// Seconds until a reckless car can hurt the player again.
    hit_in: f32,
    /// Called by the player: it stays when the setting has no cars.
    called: bool,
}

/// The car body (the painted part) of a car's model.
#[derive(Component)]
struct CarBody;

/// Seconds from a hard hit to the car's own explosion.
const FUSE: f32 = 0.6;
/// A car's own explosion: radius (m, before the blast size setting) and power.
const CAR_BLAST: (f32, f32) = (3.5, 1.2);
/// A reckless car's hit: damage per m/s of its speed, the least speed that hurts, seconds between hits.
const HIT_DAMAGE: f32 = 2.5;
const HIT_SPEED: f32 = 2.0;
const HIT_EVERY: f32 = 1.0;

impl Car {
    /// A wreck now.
    pub(crate) fn wrecked(&self) -> bool {
        self.wreck
    }

    /// A blast makes it a wreck; hit hard (and with chain reactions on) it explodes itself once after
    /// `FUSE` s. True when it was no wreck before.
    pub(crate) fn wreck(&mut self, hard: bool, chain: bool, by_player: bool) -> bool {
        let new = !self.wreck;
        self.wreck = true;
        self.speed = 0.0;
        self.cruise = 0.0;
        if hard && chain && !self.blown && self.fuse.is_none() {
            self.fuse = Some(FUSE);
            self.by_player = by_player;
        }
        new
    }
}

/// How many cars a new chunk gets: the expected number is the chance times the cars setting; its whole part
/// always, its fraction by a roll (`roll` takes the chance and says yes or no). The designed setting rolls
/// exactly once, as before; a whole number rolls nothing.
pub(crate) fn cars_in_chunk(chance: f32, factor: f32, roll: impl FnOnce(f32) -> bool) -> u32 {
    let e = (chance * factor).max(0.0);
    let part = e.fract();
    e.floor() as u32 + u32::from(part > 0.0 && roll(part))
}

/// The speed a car drives toward: its cruise speed times the speed setting; none when parked, blocked by
/// the player or a wreck.
pub(crate) fn target_speed(cruise: f32, factor: f32, stop: bool) -> f32 {
    if stop { 0.0 } else { cruise * factor }
}

/// A car's collision box at its place (feet on the street), along x or z, at a size.
pub(crate) fn car_box(pos: Vec3, along_x: bool, size: f32) -> Aabb {
    let axis = if along_x { 0 } else { 2 };
    let mut half = Vec3::new(WIDTH() / 2.0, 0.0, WIDTH() / 2.0) * size;
    half[axis] = LENGTH() / 2.0 * size;
    Aabb {
        min: pos - Vec3::new(half.x, 0.0, half.z),
        max: pos + Vec3::new(half.x, HEIGHT() * size, half.z),
    }
}

/// The paint of the next car when colours are set: the colours in turn (`next` counts the cars painted).
pub(crate) fn in_turn(count: usize, next: usize) -> Option<usize> {
    (count > 0).then(|| next % count)
}

/// Cars to put on the street standing (a scripted run's `car` line): where, and along x or z.
#[derive(Resource)]
pub(crate) struct Parked(pub(crate) Vec<(Vec3, bool)>);

/// World boxes of all cars, rebuilt every frame.
#[derive(Resource)]
pub struct CarBoxes(pub Vec<Aabb>);

#[derive(Resource)]
pub(crate) struct CarAssets {
    cube: Handle<Mesh>,
    /// A wreck's burnt paint, glass and tires.
    burnt: Handle<StandardMaterial>,
    paints: Vec<Handle<StandardMaterial>>,
    glass: Handle<StandardMaterial>,
    tire: Handle<StandardMaterial>,
    /// The paints of the colours set (`world::WorldLook::car_colors`), the colours they were made for, how
    /// many cars took one, and the size the living cars have.
    custom: Vec<Handle<StandardMaterial>>,
    colors: Vec<Color>,
    next: usize,
    size: f32,
}

impl CarAssets {
    /// The paint of a new car: the next colour set in turn, else the random one drawn.
    fn paint(&mut self, random: usize) -> Handle<StandardMaterial> {
        match in_turn(self.custom.len(), self.next) {
            Some(i) => {
                self.next += 1;
                self.custom[i].clone()
            }
            None => self.paints[random].clone(),
        }
    }
}

/// A car paint of a colour.
fn paint_of(
    materials: &mut Assets<StandardMaterial>,
    c: Color,
    rough: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: c,
        perceptual_roughness: rough,
        metallic: 0.3,
        ..default()
    })
}

fn setup_cars(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut paint =
        |r: f32, g: f32, b: f32, rough: f32| paint_of(&mut materials, Color::srgb(r, g, b), rough);
    let paints = [
        (0.75, 0.1, 0.1),
        (0.1, 0.25, 0.7),
        (0.9, 0.9, 0.9),
        (0.1, 0.1, 0.1),
        (0.95, 0.75, 0.1),
        (0.2, 0.55, 0.3),
    ]
    .iter()
    .map(|&(r, g, b)| paint(r, g, b, 0.35))
    .collect();
    let glass = paint(0.1, 0.15, 0.2, 0.1);
    let tire = paint(0.05, 0.05, 0.05, 0.9);
    let burnt = paint(0.06, 0.05, 0.05, 0.95);
    commands.insert_resource(CarAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        burnt,
        paints,
        glass,
        tire,
        custom: Vec::new(),
        colors: Vec::new(),
        next: 0,
        size: 1.0,
    });
}

/// On a change of the settings: new paints for new car colours (the living cars repainted in turn, or back
/// to random paints), the living cars rescaled to a new size. Nothing happens while nothing changed.
fn restyle(
    tuning: Res<Tuning>,
    mut assets: ResMut<CarAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cars: Query<(&Car, &mut Transform, &Children)>,
    mut bodies: Query<&mut MeshMaterial3d<StandardMaterial>, With<CarBody>>,
) {
    if !tuning.is_changed() {
        return;
    }
    let a = &mut *assets;
    let colors = &tuning.world.car_colors;
    let repaint = *colors != a.colors;
    if repaint {
        a.colors = colors.clone();
        a.custom = colors
            .iter()
            .map(|c| paint_of(&mut materials, *c, 0.35))
            .collect();
        a.next = 0;
    }
    let size = tuning.get(Knob::CarSize);
    let rescale = size != a.size;
    a.size = size;
    if !repaint && !rescale {
        return;
    }
    for (i, (car, mut tf, children)) in cars.iter_mut().enumerate() {
        if rescale {
            tf.scale = Vec3::splat(size);
        }
        if repaint && !car.wreck {
            let paint = a.paint(i % a.paints.len());
            for c in children.iter() {
                if let Ok(mut m) = bodies.get_mut(c) {
                    m.0 = paint.clone();
                }
            }
        }
    }
}

/// Puts cars on the streets of every newly generated chunk: a random street line of the chunk, a random
/// direction (the lane on that side), a random spot and cruise speed; as many as the cars setting asks
/// (`cars_in_chunk`). A new world or a rebuilt city (`Level::world`) drops the cars of the old one
/// (`drive`), so they never pile up.
#[allow(clippy::too_many_arguments)]
fn spawn_cars(
    mut commands: Commands,
    mut assets: ResMut<CarAssets>,
    mut level: ResMut<Level>,
    mut parked: ResMut<Parked>,
    tuning: Res<Tuning>,
    mut calls: ResMut<crate::calls::Calls>,
    camera: Single<(&Transform, &crate::player::Player)>,
    living: Query<Entity, With<Car>>,
) {
    let size = assets.size;
    // Called cars on the street lane nearest to the point in front of the player; all of them cleared.
    let (clear, orders) = calls.take(crate::calls::Thing::Cars);
    if clear {
        for e in &living {
            commands.entity(e).despawn();
        }
    }
    let mut called = 0;
    let (camera, player) = *camera;
    for (count, _) in orders {
        for (pos, along_x, dir) in
            lane_places(player.feet(), camera.forward().as_vec3(), count, size)
        {
            if !level.loaded(pos) {
                continue;
            }
            let y = crate::dogs::ground(&level, pos, 1.5).unwrap_or(0.0);
            let cruise = level.rng.range(6.0, 16.0);
            let pick = level.rng.below(assets.paints.len() as u32) as usize;
            let paint = assets.paint(pick);
            let car = Car {
                along_x,
                dir,
                speed: 0.0,
                cruise,
                world: level.world,
                wreck: false,
                dark: false,
                fuse: None,
                blown: false,
                by_player: false,
                hit_in: 0.0,
                called: true,
            };
            spawn_car(&mut commands, &assets, paint, pos.with_y(y), car, size);
            called += 1;
        }
    }
    let alive = if clear { 0 } else { living.iter().count() };
    calls.note(crate::calls::Thing::Cars, alive + called);
    for (pos, along_x) in parked.0.drain(..) {
        let car = Car {
            along_x,
            dir: 1.0,
            speed: 0.0,
            cruise: 0.0,
            world: level.world,
            wreck: false,
            dark: false,
            fuse: None,
            blown: false,
            by_player: false,
            hit_in: 0.0,
            called: false,
        };
        let paint = assets.paint(0);
        spawn_car(&mut commands, &assets, paint, pos, car, size);
    }
    let chunks = std::mem::take(&mut level.new_chunks);
    let factor = tuning.get(Knob::Cars);
    for c in chunks {
        let origin = c.as_vec2() * CHUNK_SIZE;
        let n = cars_in_chunk(CHANCE(), factor, |p| level.rng.chance(p));
        for _ in 0..n {
            let rng = &mut level.rng;
            let along_x = rng.chance(0.5);
            let dir = if rng.chance(0.5) { 1.0 } else { -1.0 };
            let line = rng.below(CHUNK as u32) as f32 * PITCH;
            let along = rng.range(0.0, CHUNK_SIZE);
            let pos = if along_x {
                Vec3::new(origin.x + along, 0.0, origin.y + line + dir * LANE())
            } else {
                Vec3::new(origin.x + line - dir * LANE(), 0.0, origin.y + along)
            };
            let cruise = rng.range(6.0, 16.0);
            let random = rng.below(assets.paints.len() as u32) as usize;
            let paint = assets.paint(random);
            let car = Car {
                along_x,
                dir,
                speed: cruise,
                cruise,
                world: level.world,
                wreck: false,
                dark: false,
                fuse: None,
                blown: false,
                by_player: false,
                hit_in: 0.0,
                called: false,
            };
            spawn_car(&mut commands, &assets, paint, pos, car, size);
        }
    }
}

/// How far called cars stand from the middle of their row, m: the loaded world reaches at least this far
/// from a point 14 m in front of the player along any street.
const ROW_REACH: f32 = 100.0;

/// How many called cars of the cars' size (`Knob::CarSize`) fit in one row in the loaded world: the most one
/// call brings, so the answer of how many came is true.
pub(crate) fn row_most(t: &Tuning) -> u32 {
    let gap = LENGTH() * t.get(Knob::CarSize) + 3.0;
    (2.0 * ROW_REACH / gap).floor() as u32 + 1
}

/// Where `count` called cars stand: on the street nearest to the point 14 m in front of `feet` (streets run
/// along x and z at multiples of `PITCH`), in its right-hand lane for the way the view points along it, one
/// behind the other a car's length and 3 m apart, the middle one at that point: place, along x, direction.
pub(crate) fn lane_places(
    feet: Vec3,
    forward: Vec3,
    count: u32,
    size: f32,
) -> Vec<(Vec3, bool, f32)> {
    let p = feet + Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::NEG_Z) * 14.0;
    let (sx, sz) = ((p.x / PITCH).round() * PITCH, (p.z / PITCH).round() * PITCH);
    let along_x = (p.z - sz).abs() < (p.x - sx).abs();
    let gap = LENGTH() * size + 3.0;
    (0..count)
        .map(|i| {
            let d = (i as f32 - (count as f32 - 1.0) / 2.0) * gap;
            if along_x {
                let dir = if forward.x >= 0.0 { 1.0 } else { -1.0 };
                (Vec3::new(p.x + d, 0.0, sz + dir * LANE()), true, dir)
            } else {
                let dir = if forward.z >= 0.0 { 1.0 } else { -1.0 };
                (Vec3::new(sx - dir * LANE(), 0.0, p.z + d), false, dir)
            }
        })
        .collect()
}

/// A car is modeled along its local +x: body, cabin, four wheels; the whole model scaled by `size`.
fn spawn_car(
    commands: &mut Commands,
    a: &CarAssets,
    paint: Handle<StandardMaterial>,
    pos: Vec3,
    car: Car,
    size: f32,
) {
    let yaw = match (car.along_x, car.dir > 0.0) {
        (true, true) => 0.0,
        (true, false) => PI,
        (false, true) => -FRAC_PI_2,
        (false, false) => FRAC_PI_2,
    };
    let part = |center: Vec3, size: Vec3, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(a.cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(center).with_scale(size),
        )
    };
    commands
        .spawn((
            Transform::from_translation(pos)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(size)),
            Visibility::default(),
            car,
        ))
        .with_children(|c| {
            c.spawn((
                part(
                    Vec3::new(0.0, 0.7, 0.0),
                    Vec3::new(LENGTH(), 0.7, WIDTH()),
                    &paint,
                ),
                CarBody,
            ));
            c.spawn(part(
                Vec3::new(-0.3, 1.3, 0.0),
                Vec3::new(2.2, 0.6, WIDTH() - 0.2),
                &a.glass,
            ));
            for (x, z) in [(1.3, 0.8), (1.3, -0.8), (-1.3, 0.8), (-1.3, -0.8)] {
                c.spawn(part(
                    Vec3::new(x, 0.35, z),
                    Vec3::new(0.7, 0.7, 0.3),
                    &a.tire,
                ));
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive(
    time: Res<Time>,
    mut commands: Commands,
    mut cars: Query<(Entity, &mut Car, &mut Transform, Option<&Children>), Without<Player>>,
    mut parts: Query<&mut MeshMaterial3d<StandardMaterial>>,
    assets: Res<CarAssets>,
    mut player: Single<(&Transform, &mut Player)>,
    level: Res<Level>,
    mut boxes: ResMut<CarBoxes>,
    mut cuts: MessageReader<WorldCut>,
    (mut blasts, tuning): (ResMut<Blasts>, Res<Tuning>),
) {
    let dt = time.delta_secs().min(1.0 / 30.0);
    let (ptf, ref mut me) = *player;
    let eye = ptf.translation;
    // The settings, read live: every car follows them at once.
    let size = assets.size;
    let speed_k = tuning.get(Knob::CarSpeed);
    let (reckless, parked) = (tuning.on(Knob::Reckless), tuning.on(Knob::Parked));
    // A car on a street that was cut (a crater, rubble) is gone: it must not float or drive through. A wreck
    // drops to the ground under it instead (gone when there is none).
    let cuts: Vec<WorldCut> = cuts.read().copied().collect();
    boxes.0.clear();
    for (e, mut car, mut tf, children) in &mut cars {
        let cut = cuts
            .iter()
            .any(|c| c.near(tf.translation, LENGTH() * size / 2.0 + 0.5));
        // No cars (the setting at 0): the living ones go too, but those the player called.
        let none = tuning.get(Knob::Cars) == 0.0 && !car.called;
        if none || !level.loaded(tf.translation) || car.world != level.world || (cut && !car.wreck)
        {
            commands.entity(e).despawn();
            continue;
        }
        if car.wreck {
            if cut {
                // A little off the middle: a ray right along the seam of two street boxes sees through.
                let top = tf.translation + Vec3::new(0.0123, 1.0, 0.0171);
                match level.raycast(top, Vec3::NEG_Y, 12.0) {
                    Some((t, _)) => tf.translation.y = top.y - t,
                    None => {
                        commands.entity(e).despawn();
                        continue;
                    }
                }
            }
            if !car.dark {
                car.dark = true;
                for c in children.into_iter().flatten() {
                    if let Ok(mut m) = parts.get_mut(*c) {
                        m.0 = assets.burnt.clone();
                    }
                }
            }
            if let Some(f) = car.fuse.as_mut() {
                *f -= dt;
                if *f <= 0.0 {
                    car.fuse = None;
                    car.blown = true;
                    blasts.push(Blast {
                        center: tf.translation + Vec3::Y * 0.8,
                        radius: CAR_BLAST.0 * size * tuning.get(Knob::BlastSize),
                        power: CAR_BLAST.1,
                        by_player: car.by_player,
                    });
                }
            }
        }
        let (axis, side) = if car.along_x { (0, 2) } else { (2, 0) };
        let rel = eye - tf.translation;
        let ahead = rel[axis] * car.dir;
        let blocked = !reckless
            && (0.0..LOOK_AHEAD() + LENGTH() * size / 2.0).contains(&ahead)
            && rel[side].abs() < WIDTH() * size
            && rel.y < 3.5 * size;
        let target = target_speed(car.cruise, speed_k, blocked || car.wreck || parked);
        let rate = if target < car.speed { BRAKE() } else { ACCEL() } * speed_k.max(1.0);
        car.speed += (target - car.speed).clamp(-rate * dt, rate * dt);
        let step = car.speed * car.dir * dt;
        tf.translation[axis] += step;

        let bx = car_box(tf.translation, car.along_x, size);
        // A reckless car that runs into the player hurts by its speed and throws the player along.
        car.hit_in = (car.hit_in - dt).max(0.0);
        if reckless && car.speed > HIT_SPEED && car.hit_in <= 0.0 && !me.dead {
            let body = me.body();
            let reach = Vec3::splat(0.3);
            if (bx.min - reach).cmplt(body.max).all() && (bx.max + reach).cmpgt(body.min).all() {
                car.hit_in = HIT_EVERY;
                me.hurt(car.speed * HIT_DAMAGE);
                let mut push = Vec3::Y * 3.0;
                push[axis] = car.dir * car.speed * 0.8;
                me.push(push);
            }
        }
        boxes.0.push(bx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cars setting scales the cars per chunk: as designed one roll of the chance, none at 0, the whole
    /// part always and the fraction by the roll at 5 times; speed and size follow their settings.
    #[test]
    fn cars_follow_the_settings() {
        let mut rolls = Vec::new();
        assert_eq!(
            cars_in_chunk(0.35, 1.0, |p| {
                rolls.push(p);
                true
            }),
            1
        );
        assert_eq!(rolls, vec![0.35]);
        assert_eq!(cars_in_chunk(0.35, 1.0, |_| false), 0);
        assert_eq!(cars_in_chunk(0.35, 0.0, |_| true), 0);
        assert_eq!(cars_in_chunk(0.35, 5.0, |_| false), 1);
        assert_eq!(cars_in_chunk(0.35, 5.0, |_| true), 2);
        assert_eq!(target_speed(10.0, 1.0, false), 10.0);
        assert_eq!(target_speed(10.0, 2.5, false), 25.0);
        assert_eq!(target_speed(10.0, 2.5, true), 0.0);
        let _lock = crate::params::test_lock();
        let at = Vec3::new(10.0, 0.0, 20.0);
        let one = car_box(at, true, 1.0);
        let truck = car_box(at, true, 3.0);
        assert!(((truck.max - truck.min) - (one.max - one.min) * 3.0).length() < 1e-4);
        assert!((one.max.x - one.min.x - LENGTH()).abs() < 1e-4);
        let across = car_box(at, false, 1.0);
        assert!((across.max.z - across.min.z - LENGTH()).abs() < 1e-4);
    }

    /// Colours set are taken in turn; none set: the random paint.
    #[test]
    fn colours_in_turn() {
        assert_eq!(in_turn(0, 5), None);
        let turns: Vec<usize> = (0..7).filter_map(|n| in_turn(3, n)).collect();
        assert_eq!(turns, vec![0, 1, 2, 0, 1, 2, 0]);
    }

    /// Called cars stand in one lane of the street nearest to the point in front, a car's length and more
    /// apart, driving the way the view points along it.
    #[test]
    fn called_cars_line_up_in_a_lane() {
        // 14 m ahead is (19, 3): the street along x at z = 0 is the nearest.
        let at = lane_places(Vec3::new(5.0, 0.0, 3.0), Vec3::X, 3, 1.0);
        assert_eq!(at.len(), 3);
        assert!(
            at.iter()
                .all(|(p, along_x, dir)| *along_x && *dir > 0.0 && (p.z - LANE()).abs() < 1e-4)
        );
        assert!((at[1].0.x - 19.0).abs() < 1e-4);
        assert!((at[1].0.x - at[0].0.x - (LENGTH() + 3.0)).abs() < 1e-4);
        // 14 m ahead is (3, -9): the street along z at x = 0, driving north.
        let along = lane_places(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z, 1, 2.0);
        assert!(
            !along[0].1 && along[0].2 < 0.0 && (along[0].0.x - LANE()).abs() < 1e-4,
            "{along:?}"
        );
    }

    /// A call brings no more cars than fit in one row in the loaded world (the answer counts them), at any
    /// size: thirty big trucks are fewer.
    #[test]
    fn called_cars_fit_their_row() {
        let _lock = crate::params::test_lock();
        let mut t = Tuning::default();
        t.set(Knob::CarSize, 3.0);
        let n = row_most(&t);
        assert!((1..30).contains(&n), "{n}");
        let feet = Vec3::new(3.0, 0.0, 7.0);
        for (pos, _, _) in lane_places(feet, Vec3::NEG_Z, n, 3.0) {
            assert!(pos.distance(feet) < 120.0, "{pos}");
        }
        assert!(row_most(&Tuning::default()) >= 15);
    }
}
