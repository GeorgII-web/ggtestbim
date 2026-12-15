//! First-person walker: mouse look, WASD (on the ground W / S at once, A / D building up with the time held;
//! a released direction glides out, `ground_speed`), running by default, Shift to walk, Ctrl to
//! crouch (fits through windows), Space to jump (higher crouched: Ctrl before the jump, or while a jump of the
//! standing body still rises, which tucks the body in, `tucked`), gravity, box collision with step-up on stairs and ledges
//! (also in the air, to climb onto a window sill), snap-down on the way down and a landing dip. Props
//! (trees, benches) collide too.
//! On a rope (`Ride`, thrown by the ropes module) the player hangs `HANG` below it: W / S move
//! along it toward / away from where the view points, Space jumps off it (`leap`: a full jump, a little forward
//! along the view); at the rope's far end the player climbs
//! onto the surface it is tied to when there is room (over a parapet or a ledge too), else lets go.
//! Click grabs the mouse, Esc releases it.
//! The body follows the player's settings (`Knob::PlayerSize`: eye height, width, crouch, step-up and jump
//! scale with it; a size that does not fit where the player stands puts the player on the free place above,
//! `free_above`), full health (`Knob::MaxHealth`, the health keeps its share), jumps in a row
//! (`Knob::Jumps`: the extra ones in the air), fall damage (a switch) and the walk speed. Flying
//! (`Knob::Fly`): no gravity, W / S / A / D along the view, Space up, Ctrl down, at the run speed times
//! `Knob::FlySpeed`, collisions stay; ghost mode (`Knob::Ghost`) flies through every box and puts the player
//! on the free place above when it ends inside one.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::level::{Aabb, Level, PITCH, PropBoxes};
use crate::optic::Optic;
use crate::tuning::{Knob, Tuning};

#[allow(non_snake_case)]
#[inline]
fn RADIUS() -> f32 {
    crate::params::get(crate::params::PLAYER_RADIUS)
}
#[allow(non_snake_case)]
#[inline]
fn STAND() -> f32 {
    crate::params::get(crate::params::PLAYER_STAND)
}
/// Crouched body height; a window opening is 1.3 m high.
#[allow(non_snake_case)]
#[inline]
fn CROUCH() -> f32 {
    crate::params::get(crate::params::PLAYER_CROUCH)
}
/// Eye below the top of the body.
#[allow(non_snake_case)]
#[inline]
fn EYE_DROP() -> f32 {
    crate::params::get(crate::params::PLAYER_EYE_DROP)
}
#[allow(non_snake_case)]
#[inline]
fn RUN() -> f32 {
    crate::params::get(crate::params::PLAYER_RUN)
}
#[allow(non_snake_case)]
#[inline]
fn WALK() -> f32 {
    crate::params::get(crate::params::PLAYER_WALK)
}
#[allow(non_snake_case)]
#[inline]
fn CRAWL() -> f32 {
    crate::params::get(crate::params::PLAYER_CRAWL)
}
/// On the ground a key held along the view sets that speed at once; a released direction (also left / right
/// while running forward) glides to a stop at this braking (full run: about 0.25 s and 1.5 m).
#[allow(non_snake_case)]
#[inline]
fn BRAKE() -> f32 {
    crate::params::get(crate::params::PLAYER_BRAKE)
}
/// Seconds a held left / right key takes to reach the full sideways speed from standing still: a short tap
/// moves and glides a little, a longer press more (0: at once).
#[allow(non_snake_case)]
#[inline]
fn SIDE_RAMP() -> f32 {
    crate::params::get(crate::params::PLAYER_SIDE_RAMP)
}
/// Little air control: a jump keeps the speed it took off with.
#[allow(non_snake_case)]
#[inline]
fn AIR_ACCEL() -> f32 {
    crate::params::get(crate::params::PLAYER_AIR_ACCEL)
}
/// Short, heavy jump: apex 0.94 m, 0.5 s in the air. Enough for a crouched body to reach a 1.0 m
/// window sill with the air step-up (feet above sill - STEP).
#[allow(non_snake_case)]
#[inline]
fn JUMP() -> f32 {
    crate::params::get(crate::params::PLAYER_JUMP)
}
/// Crouched (Ctrl held) the jump is higher: apex 1.12 m, so with the air step-up the feet reach a 1.5 m
/// terrace ledge (1.5 - STEP = 0.95 m), and the crouched body still fits a window (sill 1.0 + 1.12 + 0.9 < 2.3).
#[allow(non_snake_case)]
#[inline]
fn CROUCH_JUMP() -> f32 {
    crate::params::get(crate::params::PLAYER_CROUCH_JUMP)
}
#[allow(non_snake_case)]
#[inline]
fn GRAVITY() -> f32 {
    crate::params::get(crate::params::PLAYER_GRAVITY)
}
/// A jump still works this long after leaving the ground (coyote time), and a press this long before
/// landing is kept until the landing (jump buffer); jumping while running at full speed stays reliable.
#[allow(non_snake_case)]
#[inline]
fn JUMP_GRACE() -> f32 {
    crate::params::get(crate::params::PLAYER_JUMP_GRACE)
}
#[allow(non_snake_case)]
#[inline]
fn MAX_FALL() -> f32 {
    crate::params::get(crate::params::PLAYER_MAX_FALL)
}
/// Highest ledge stepped onto without jumping (a stair step is 0.25).
#[allow(non_snake_case)]
#[inline]
fn STEP() -> f32 {
    crate::params::get(crate::params::PLAYER_STEP)
}
#[allow(non_snake_case)]
#[inline]
fn SENSITIVITY() -> f32 {
    crate::params::get(crate::params::PLAYER_SENSITIVITY)
}
/// Vertical field of view without the optic (it narrows it by its zoom).
pub(crate) const FOV: f32 = 75.0 * std::f32::consts::PI / 180.0;
/// Longest move per collision substep, below the thinnest slab (0.2) to avoid tunneling.
#[allow(non_snake_case)]
#[inline]
fn MAX_SUBSTEP() -> f32 {
    crate::params::get(crate::params::PLAYER_MAX_SUBSTEP)
}
/// Where the player starts and respawns (a teleport "home" too).
pub(crate) const SPAWN: Vec3 = Vec3::new(0.0, 0.5, 0.0);
/// The deepest a ghost may fly (below the streets, the pits' floors are far above it).
const GHOST_FLOOR: f32 = -100.0;
/// Hands above the feet while hanging on a rope; speed along a rope.
#[allow(non_snake_case)]
#[inline]
pub(crate) fn HANG() -> f32 {
    crate::params::get(crate::params::PLAYER_HANG)
}
#[allow(non_snake_case)]
#[inline]
fn ROPE_SPEED() -> f32 {
    crate::params::get(crate::params::PLAYER_ROPE_SPEED)
}
/// Hanging on the rope from `a` to `b` at `t` (0 at `a`, 1 at `b`); `nb` is the normal of the surface the
/// rope is tied to at `b` (the end at `a` hangs in the air where it was thrown from).
#[derive(Clone, Copy)]
pub(crate) struct Ride {
    pub(crate) a: Vec3,
    pub(crate) b: Vec3,
    pub(crate) t: f32,
    pub(crate) nb: Vec3,
}

pub struct PlayerPlugin;

/// The player's input, look and movement; systems that use the camera's pose for this frame run after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerSet;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (spawn_player, grab)).add_systems(
            Update,
            (cursor_toggle, look, walk)
                .chain()
                .in_set(PlayerSet)
                .after(crate::level::prop_boxes)
                .after(crate::level::regenerate),
        );
    }
}

#[derive(Component)]
pub struct Player {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    grounded: bool,
    height: f32,
    /// Smoothed eye height above the feet.
    eye: f32,
    /// Camera dip after a landing, decays back to 0.
    dip: f32,
    /// Seconds since the feet last touched the ground, and since Space was last pressed.
    air_time: f32,
    jump_pressed: f32,
    /// 0..=MAX_HEALTH; 0 is death (the health module respawns the player).
    pub(crate) health: f32,
    /// Seconds since the last damage (health regenerates after a while).
    pub(crate) since_hurt: f32,
    /// Dead: no movement, look or shooting until the health module respawns the player.
    pub(crate) dead: bool,
    /// Seconds since the last (re)spawn or new world (dogs keep away for a while).
    pub(crate) since_spawn: f32,
    /// God mode (from `Tuning`, or a god mode supply's time): no damage.
    pub(crate) god: bool,
    /// Seconds left of a god mode supply and of a jetpack (flying) supply (`supplies`).
    pub(crate) god_for: f32,
    pub(crate) fly_for: f32,
    /// On a rope.
    pub(crate) rope: Option<Ride>,
    /// The body's size (`Knob::PlayerSize`, 1 as designed) and full health (`Knob::MaxHealth` × 100).
    size: f32,
    max_health: f32,
    /// Jumps made in the air since the feet left the ground.
    air_jumps: u32,
    /// A jump of the standing body still may tuck in (Ctrl while it rises: as high as a crouched jump).
    tuck: bool,
    /// Flying (fly or ghost mode on), and passing through boxes (ghost mode).
    flying: bool,
    ghost: bool,
    /// A hard landing hurts (`Knob::FallDamage`).
    fall_damage: bool,
}

/// How the player moves right now, for the gun's spread.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Motion {
    Still,
    Walk,
    Run,
    Air,
}

pub(crate) const MAX_HEALTH: f32 = 100.0;
/// Landing faster than this hurts, `FALL_DAMAGE` per m/s above it (a 1-story drop is ~14.5 m/s).
#[allow(non_snake_case)]
#[inline]
fn SAFE_FALL() -> f32 {
    crate::params::get(crate::params::PLAYER_SAFE_FALL)
}
#[allow(non_snake_case)]
#[inline]
fn FALL_DAMAGE() -> f32 {
    crate::params::get(crate::params::PLAYER_FALL_DAMAGE)
}
impl Player {
    /// Takes `amount` of health. No damage (none, or god mode) is no hurt: health regeneration goes on (a
    /// blast behind cover or the player's own blast with self damage off).
    pub(crate) fn hurt(&mut self, amount: f32) {
        if self.god || amount.is_nan() || amount <= 0.0 {
            return;
        }
        self.health = (self.health - amount).max(0.0);
        self.since_hurt = 0.0;
    }

    /// Back to the world's start place (`Level::home`) with full health.
    pub(crate) fn respawn(&mut self, home: Vec3) {
        self.pos = home;
        self.vel = Vec3::ZERO;
        self.health = self.max_health;
        self.since_hurt = f32::MAX;
        self.dead = false;
        self.since_spawn = 0.0;
        self.god_for = 0.0;
        self.fly_for = 0.0;
        self.rope = None;
    }

    /// Feet position.
    pub(crate) fn feet(&self) -> Vec3 {
        self.pos
    }

    /// Puts the feet at `pos`, standing still and off any rope (a scripted run's `tp`).
    pub(crate) fn place(&mut self, pos: Vec3) {
        self.pos = pos;
        self.vel = Vec3::ZERO;
        self.rope = None;
        self.air_jumps = 0;
        self.tuck = false;
    }

    /// The body's half width.
    pub(crate) fn radius(&self) -> f32 {
        RADIUS() * self.size
    }

    /// The standing body's height, and the eye's height above the feet when standing.
    pub(crate) fn stand(&self) -> f32 {
        STAND() * self.size
    }
    pub(crate) fn eye_height(&self) -> f32 {
        (STAND() - EYE_DROP()) * self.size
    }

    /// Full health (100 × `Knob::MaxHealth`).
    pub(crate) fn max_health(&self) -> f32 {
        self.max_health
    }

    /// Flying (fly or ghost mode).
    pub(crate) fn flying(&self) -> bool {
        self.flying
    }

    /// The feet stand on something (not falling, not flying above the ground).
    pub(crate) fn standing(&self) -> bool {
        self.grounded && self.rope.is_none()
    }

    /// Where the view points (a unit vector).
    pub(crate) fn view(&self) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) * Vec3::NEG_Z
    }

    /// A blast's push: the speed is added and the player leaves the ground (a hard one, above 4 m/s, also
    /// the rope).
    pub(crate) fn push(&mut self, dv: Vec3) {
        if !dv.is_finite() || self.dead {
            return;
        }
        self.vel += dv;
        if dv.y > 0.0 {
            self.grounded = false;
            self.air_time = JUMP_GRACE() + 1.0;
        }
        if dv.length() > 4.0 {
            self.rope = None;
        }
    }

    /// The body's box now (standing or crouched).
    pub(crate) fn body(&self) -> Aabb {
        body(self.pos, self.radius(), self.height)
    }

    /// Pushed out on top of what crushes it (god mode under a falling floor): the feet at `y`, not falling.
    pub(crate) fn lift_to(&mut self, y: f32) {
        self.pos.y = y;
        self.vel.y = self.vel.y.max(0.0);
        self.rope = None;
    }

    /// Turns the view (a scripted run's `look`): `heading` in degrees as the compass shows it (0 north = -z,
    /// 90 east = +x), `pitch` in degrees, up positive.
    pub(crate) fn face(&mut self, heading: f32, pitch: f32) {
        self.yaw = -heading.to_radians();
        self.pitch = pitch.to_radians().clamp(-1.54, 1.54);
    }

    /// Kicks the view up by an angle in radians (a weapon's recoil).
    pub(crate) fn kick(&mut self, rad: f32) {
        self.pitch = (self.pitch + rad).clamp(-1.54, 1.54);
    }

    /// Horizontal speed in m/s.
    pub(crate) fn ground_speed(&self) -> f32 {
        Vec2::new(self.vel.x, self.vel.z).length()
    }

    pub(crate) fn crouched(&self) -> bool {
        self.height < self.stand() - 1e-4
    }

    pub(crate) fn motion(&self) -> Motion {
        let speed = Vec2::new(self.vel.x, self.vel.z).length();
        if !self.grounded {
            Motion::Air
        } else if speed < 0.5 {
            Motion::Still
        } else if speed <= WALK() + 0.5 {
            Motion::Walk
        } else {
            Motion::Run
        }
    }
}

fn spawn_player(mut commands: Commands, level: Res<crate::level::Level>) {
    let home = level.home;
    commands.spawn((
        Camera3d::default(),
        // No MSAA and the cheapest shadow filter: the target is an integrated laptop GPU (Iris Xe).
        Msaa::Off,
        bevy::light::ShadowFilteringMethod::Hardware2x2,
        Projection::Perspective(PerspectiveProjection {
            fov: FOV,
            ..default()
        }),
        DistanceFog {
            color: Color::srgb(0.62, 0.77, 0.93),
            falloff: FogFalloff::Linear {
                start: 45.0,
                end: 115.0,
            },
            ..default()
        },
        Transform::from_translation(home + Vec3::Y * (STAND() - EYE_DROP())),
        Player {
            pos: home,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            grounded: false,
            height: STAND(),
            eye: STAND() - EYE_DROP(),
            dip: 0.0,
            air_time: 0.0,
            jump_pressed: f32::MAX,
            health: MAX_HEALTH,
            since_hurt: f32::MAX,
            dead: false,
            since_spawn: 0.0,
            god: false,
            god_for: 0.0,
            fly_for: 0.0,
            rope: None,
            size: 1.0,
            max_health: MAX_HEALTH,
            air_jumps: 0,
            tuck: false,
            flying: false,
            ghost: false,
            fall_damage: true,
        },
    ));
}

fn set_grab(cursor: &mut CursorOptions, on: bool) {
    cursor.grab_mode = if on {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    cursor.visible = !on;
}

fn grab(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    // A scripted run never takes the mouse: somebody may be working on the same desktop.
    if crate::script::on() {
        return;
    }
    set_grab(&mut cursor, true);
}

fn cursor_toggle(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if mouse.just_pressed(MouseButton::Left) && !crate::script::on() {
        set_grab(&mut cursor, true);
    }
    if keys.just_pressed(KeyCode::Escape) {
        set_grab(&mut cursor, false);
    }
}

fn look(
    motion: Res<AccumulatedMouseMotion>,
    cursor: Single<&CursorOptions, With<PrimaryWindow>>,
    optic: Res<Optic>,
    mut player: Single<&mut Player>,
) {
    if cursor.grab_mode == CursorGrabMode::None || player.dead {
        return;
    }
    // Through the optic the view turns slower by its zoom, so aiming stays steady.
    let s = SENSITIVITY() / optic.zoom;
    player.yaw -= motion.delta.x * s;
    player.pitch = (player.pitch - motion.delta.y * s).clamp(-1.54, 1.54);
}

#[allow(clippy::too_many_arguments)]
fn walk(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    level: Res<Level>,
    props: Res<PropBoxes>,
    tuning: Res<Tuning>,
    player: Single<(&mut Player, &mut Transform)>,
    mut epoch: Local<u32>,
) {
    let (mut p, mut tf) = player.into_inner();
    // The city was rebuilt around the player (a building setting changed): onto the nearest street, on the
    // ground there, so no new wall holds the player.
    if level.epoch != *epoch {
        *epoch = level.epoch;
        let (sx, sz) = (
            (p.pos.x / PITCH).round() * PITCH,
            (p.pos.z / PITCH).round() * PITCH,
        );
        let (x, z) = if (p.pos.x - sx).abs() < (p.pos.z - sz).abs() {
            (sx, p.pos.z)
        } else {
            (p.pos.x, sz)
        };
        let top = Vec3::new(x, 40.0, z);
        let y = level
            .raycast(top, Vec3::NEG_Y, 80.0)
            .map_or(SPAWN.y, |(t, _)| top.y - t + 0.05);
        p.pos = Vec3::new(x, y, z);
        p.vel = Vec3::ZERO;
        p.rope = None;
    }
    let dt = time.delta_secs().min(1.0 / 30.0);
    if !p.dead {
        p.god_for = (p.god_for - dt).max(0.0);
        p.fly_for = (p.fly_for - dt).max(0.0);
    }
    p.god = tuning.on(Knob::God) || p.god_for > 0.0;
    // The body as the settings have it: full health keeps the share of health there is.
    let max = MAX_HEALTH * tuning.get(Knob::MaxHealth);
    if max != p.max_health {
        p.health = (p.health * max / p.max_health.max(1.0)).clamp(0.0, max);
        if p.health <= 0.0 && !p.dead {
            p.health = 1.0;
        }
        p.max_health = max;
    }
    p.fall_damage = tuning.on(Knob::FallDamage);
    let was_ghost = p.ghost;
    p.ghost = tuning.on(Knob::Ghost);
    p.flying = p.ghost || tuning.on(Knob::Fly) || p.fly_for > 0.0;
    let resized = tuning.get(Knob::PlayerSize) != p.size;
    if resized {
        let k = tuning.get(Knob::PlayerSize) / p.size;
        p.size = tuning.get(Knob::PlayerSize);
        p.height = p.stand();
        p.eye *= k;
    }
    if p.flying {
        p.rope = None;
    }
    // Dead: the body stays where it fell until the respawn.
    if p.dead {
        return;
    }
    p.since_spawn += dt;
    if keys.just_pressed(KeyCode::KeyN) || (!p.flying && p.pos.y < crate::level::BEDROCK - 30.0) {
        // The world's start place (a new random one after N, `level::regenerate`).
        p.pos = level.home;
        p.vel = Vec3::ZERO;
        p.since_spawn = 0.0;
        p.rope = None;
    }
    // Wait until the chunk under the player is generated. The camera moves there anyway: chunks stream around
    // it, so after a respawn far from where the player died it must stand at the spawn point to load it.
    if !level.loaded(p.pos) {
        tf.translation = p.pos + Vec3::Y * (p.eye - p.dip);
        return;
    }
    // A new size, or the end of ghost mode, inside a box: onto the free place above.
    if (resized || (was_ghost && !p.ghost)) && !p.ghost {
        let mut all = level.near(p.pos);
        all.push(&props.0);
        let (r, h) = (p.radius(), p.height);
        let free = free_above(&all, p.pos, r, h);
        if free != p.pos {
            p.pos = free;
            p.vel = Vec3::ZERO;
        }
    }
    // One pass over the nearby chunks and props keeps only the boxes this frame's move can touch;
    // the substeps then test a few dozen boxes instead of tens of thousands.
    let reach = {
        let span = p.vel.abs() * dt + Vec3::splat(2.0);
        Aabb {
            min: p.pos - Vec3::new(p.radius(), 0.0, p.radius()) - span,
            max: p.pos + Vec3::new(p.radius(), p.stand(), p.radius()) + span,
        }
    };
    let mut sources = level.near(p.pos);
    sources.push(&props.0);
    let local: Vec<Aabb> = boxes(&sources)
        .filter(|b| overlap(&reach, b))
        .copied()
        .collect();
    let near = [&local[..]];

    if p.flying {
        fly(&mut p, &keys, &tuning, &near, dt);
        let target_eye = p.height - EYE_DROP() * p.size;
        p.eye += (target_eye - p.eye) * (1.0 - (-12.0 * dt).exp());
        p.dip *= (-6.0 * dt).exp();
        tf.translation = p.pos + Vec3::Y * (p.eye - p.dip);
        tf.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0);
        return;
    }

    if let Some(ride) = p.rope.take() {
        let jump = (tuning.get(Knob::Jump) * tuning.get(Knob::Gravity) * p.size).sqrt() * JUMP();
        ride_rope(&mut p, ride, &keys, &level, &near, dt, jump);
        tf.translation = p.pos + Vec3::Y * (p.eye - p.dip);
        tf.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0);
        return;
    }

    let (stand, crouch) = (p.stand(), CROUCH() * p.size);
    let crouch_key = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    // Jump height times `Knob::Jump` and the body's size under gravity times `Knob::Gravity`: speed ~
    // sqrt(height * gravity).
    let scale = (tuning.get(Knob::Jump) * tuning.get(Knob::Gravity) * p.size).sqrt();
    // Crouching starts on the ground, or in the air while a jump of the standing body still rises: the body
    // tucks in and the jump goes as high as a crouched one. Else Ctrl in the air does nothing. A crouch
    // holds through the jump, for climbing into windows.
    let tuck = crouch_key && p.tuck && !p.grounded && p.vel.y > 0.0;
    if tuck {
        p.vel.y = tucked(p.vel.y, scale);
        p.tuck = false;
    }
    if crouch_key && (p.grounded || p.height < stand || tuck) {
        p.height = crouch;
    } else if p.height < stand && !hits(&near, p.pos, p.radius(), stand) {
        p.height = stand;
    }
    let crouched = p.height < stand;

    let forward = Vec3::new(-p.yaw.sin(), 0.0, -p.yaw.cos());
    let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
    let mut wish = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        wish += forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        wish -= forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        wish += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        wish -= right;
    }
    let speed = if crouched {
        CRAWL() * tuning.get(Knob::RunSpeed)
    } else if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        WALK() * tuning.get(Knob::WalkSpeed)
    } else {
        RUN() * tuning.get(Knob::RunSpeed)
    };
    let wish = wish.normalize_or_zero() * speed;
    let horizontal = Vec2::new(p.vel.x, p.vel.z);
    let target = Vec2::new(wish.x, wish.z);
    let horizontal = if p.grounded {
        let axes = (Vec2::new(forward.x, forward.z), Vec2::new(right.x, right.z));
        ground_speed(horizontal, target, axes, dt)
    } else {
        horizontal + (target - horizontal).clamp_length_max(AIR_ACCEL() * dt)
    };
    p.vel.x = horizontal.x;
    p.vel.z = horizontal.y;

    p.air_time = if p.grounded { 0.0 } else { p.air_time + dt };
    if p.grounded {
        p.air_jumps = 0;
        p.tuck = false;
    }
    p.jump_pressed = if keys.just_pressed(KeyCode::Space) {
        0.0
    } else {
        p.jump_pressed + dt
    };
    let jump_speed = scale * if crouched { CROUCH_JUMP() } else { JUMP() };
    let held = keys.pressed(KeyCode::Space) && p.grounded;
    let extra = (tuning.get(Knob::Jumps) as u32).saturating_sub(1);
    if (p.jump_pressed <= JUMP_GRACE() || held) && p.air_time <= JUMP_GRACE() && p.vel.y <= 0.0 {
        p.vel.y = jump_speed;
        p.grounded = false;
        p.air_time = JUMP_GRACE() + 1.0;
        p.jump_pressed = f32::MAX;
        p.tuck = !crouched;
    } else if keys.just_pressed(KeyCode::Space) && !p.grounded && p.air_jumps < extra {
        // A jump in the air (a double or triple jump).
        p.vel.y = jump_speed;
        p.air_jumps += 1;
        p.jump_pressed = f32::MAX;
        p.tuck = !crouched;
    }
    p.vel.y = (p.vel.y - GRAVITY() * tuning.get(Knob::Gravity) * dt).max(-MAX_FALL());
    let fall_speed = -p.vel.y;
    let was_grounded = p.grounded;
    let n = ((p.vel * dt).abs().max_element() / MAX_SUBSTEP())
        .ceil()
        .max(1.0) as usize;
    for _ in 0..n {
        substep(&mut p, &near, dt / n as f32);
    }
    if p.grounded && !was_grounded && fall_speed > 4.0 {
        p.dip = (fall_speed * 0.02).min(0.3) * p.size;
        if fall_speed > SAFE_FALL() && p.fall_damage {
            p.hurt((fall_speed - SAFE_FALL()) * FALL_DAMAGE());
        }
    }

    // Eye height (crouching) and the landing dip ease toward their targets.
    let target_eye = p.height - EYE_DROP() * p.size;
    p.eye += (target_eye - p.eye) * (1.0 - (-12.0 * dt).exp());
    p.dip *= (-6.0 * dt).exp();

    tf.translation = p.pos + Vec3::Y * (p.eye - p.dip);
    tf.rotation = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0);
}

/// The speed on the ground after `dt` s, by the view's `(forward, right)` axes: with no key held it glides to a
/// stop at `BRAKE`; else along the view (`ground_axis`, at once) and across it (left / right, built up over
/// `SIDE_RAMP`) apart, so a side step glides out while the player runs forward too.
fn ground_speed(now: Vec2, target: Vec2, (forward, right): (Vec2, Vec2), dt: f32) -> Vec2 {
    if target == Vec2::ZERO {
        return now + (target - now).clamp_length_max(BRAKE() * dt);
    }
    forward * ground_axis(now.dot(forward), target.dot(forward), 0.0, dt)
        + right * ground_axis(now.dot(right), target.dot(right), SIDE_RAMP(), dt)
}

/// One axis of the speed on the ground after `dt` s. Nothing held on it: it glides to a stop at `BRAKE`. A
/// held direction cancels motion the other way at once (quick taps react instantly) and reaches its speed
/// at once (`ramp` 0) or from standing still over `ramp` s, so the speed, and the glide after the key is let
/// go, grow with the time it is held; faster than asked (after a run) it brakes down to it.
fn ground_axis(now: f32, target: f32, ramp: f32, dt: f32) -> f32 {
    let toward = |from: f32, to: f32, rate: f32| from + (to - from).clamp(-rate * dt, rate * dt);
    if target.abs() < 1e-4 {
        return toward(now, 0.0, BRAKE());
    }
    if ramp <= 0.0 {
        return target;
    }
    let now = if now * target < 0.0 { 0.0 } else { now };
    if now.abs() > target.abs() {
        return toward(now, target, BRAKE());
    }
    toward(now, target, target.abs() / ramp)
}

/// The rising speed after the body tucks in during a jump: as high an apex as a crouched jump from the same
/// take-off. In free flight speed² + 2 g × height stays the same, so the difference of the two jumps' squared
/// speeds (`scale` the jump's factor of the settings and the size) is added to the square.
fn tucked(vy: f32, scale: f32) -> f32 {
    (vy * vy + scale * scale * (CROUCH_JUMP().powi(2) - JUMP().powi(2)).max(0.0)).sqrt()
}

/// Flying: no gravity, W / S / A / D along the view, Space up, Ctrl down, at the run speed times the fly
/// speed (Shift: the walk speed); a ghost passes through every box (never below `GHOST_FLOOR`), else the
/// boxes stop the body as when walking.
fn fly(p: &mut Player, keys: &ButtonInput<KeyCode>, tuning: &Tuning, near: &[&[Aabb]], dt: f32) {
    p.height = p.stand();
    p.air_jumps = 0;
    p.air_time = 0.0;
    p.jump_pressed = f32::MAX;
    let view = p.view();
    let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
    let mut wish = Vec3::ZERO;
    for (key, dir) in [
        (KeyCode::KeyW, view),
        (KeyCode::KeyS, -view),
        (KeyCode::KeyD, right),
        (KeyCode::KeyA, -right),
        (KeyCode::Space, Vec3::Y),
        (KeyCode::ControlLeft, Vec3::NEG_Y),
        (KeyCode::ControlRight, Vec3::NEG_Y),
    ] {
        if keys.pressed(key) {
            wish += dir;
        }
    }
    let base = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        WALK() * tuning.get(Knob::WalkSpeed)
    } else {
        RUN() * tuning.get(Knob::RunSpeed)
    };
    p.vel = wish.normalize_or_zero() * base * tuning.get(Knob::FlySpeed);
    if p.ghost {
        p.pos += p.vel * dt;
        p.pos.y = p.pos.y.max(GHOST_FLOOR);
        p.grounded = false;
        return;
    }
    let n = ((p.vel * dt).abs().max_element() / MAX_SUBSTEP())
        .ceil()
        .max(1.0) as usize;
    for _ in 0..n {
        substep(p, near, dt / n as f32);
    }
}

/// Along the rope by W / S (the direction the view points along it), stopped by anything in the way; Space
/// jumps off it (`leap`, at the jump speed `jump`); at the far end climbs onto the surface (or lets go when
/// there is no room), at the thrown-from end lets go.
fn ride_rope(
    p: &mut Player,
    mut ride: Ride,
    keys: &ButtonInput<KeyCode>,
    level: &Level,
    near: &[&[Aabb]],
    dt: f32,
    jump: f32,
) {
    p.vel = Vec3::ZERO;
    p.grounded = false;
    p.height = p.stand();
    if keys.just_pressed(KeyCode::Space) {
        leap(p, jump);
        return;
    }
    let ab = ride.b - ride.a;
    let len = ab.length().max(0.1);
    let view = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0) * Vec3::NEG_Z;
    let toward_b = if view.dot(ab) >= 0.0 { 1.0 } else { -1.0 };
    let mut go = 0.0;
    if keys.pressed(KeyCode::KeyW) {
        go += toward_b;
    }
    if keys.pressed(KeyCode::KeyS) {
        go -= toward_b;
    }
    let t = (ride.t + go * ROPE_SPEED() * dt / len).clamp(0.0, 1.0);
    let feet = ride.a.lerp(ride.b, t) - Vec3::Y * HANG();
    let free = !hits(near, feet, p.radius(), p.stand());
    if free {
        ride.t = t;
        p.pos = feet;
    }
    let left = (1.0 - ride.t) * len;
    if go > 0.0 && (left < 0.4 || (!free && left < 3.0)) {
        if let Some(f) = climb_spot(level, ride.b, ride.nb, p.radius(), p.stand()) {
            p.pos = f;
            p.grounded = true;
        }
        return;
    }
    if go < 0.0 && ride.t * len < 0.2 {
        return;
    }
    p.rope = Some(ride);
}

/// The forward speed of a jump off a rope, m/s (times the player's size).
const LEAP_FORWARD: f32 = 3.0;

/// A jump off a rope: up at the jump speed and a little forward along the view, as a jump from the ground (the
/// same Space press jumps no more; a tuck still raises it).
fn leap(p: &mut Player, jump: f32) {
    let flat = Vec3::new(-p.yaw.sin(), 0.0, -p.yaw.cos());
    p.vel = flat * LEAP_FORWARD * p.size + Vec3::Y * jump;
    p.air_time = JUMP_GRACE() + 1.0;
    p.jump_pressed = f32::MAX;
    p.tuck = true;
}

/// Where to stand at a rope's end `b` on a surface with normal `n`: on it (a floor or roof), over the edge
/// behind it (a parapet or ledge up to 2.5 m above), or on a floor in front of it; the body must fit.
fn climb_spot(level: &Level, b: Vec3, n: Vec3, radius: f32, stand: f32) -> Option<Vec3> {
    let near = level.near(b);
    let fits = |f: Vec3| (!hits(&near, f, radius, stand)).then_some(f);
    let floor_under = |p: Vec3, drop: f32| {
        level
            .raycast(p, Vec3::NEG_Y, drop)
            .filter(|h| h.1.y > 0.5)
            .map(|h| p - Vec3::Y * h.0)
    };
    if n.y > 0.5 {
        return fits(b + Vec3::Y * 0.01);
    }
    if n.y < -0.5 {
        return None;
    }
    let flat = Vec3::new(n.x, 0.0, n.z).normalize_or_zero();
    [0.6, 1.0, 1.5]
        .iter()
        .filter_map(|&d| floor_under(b - flat * d + Vec3::Y * 2.5, 3.5))
        .chain(floor_under(b + flat * 0.5, 3.0))
        .find_map(fits)
}

/// Moves along x, then z (each blocked or stepped up on its own, so the player slides along walls), then y.
fn substep(p: &mut Player, near: &[&[Aabb]], h: f32) {
    let was_grounded = p.grounded;
    let (radius, step) = (p.radius(), STEP() * p.size);
    for axis in [0, 2] {
        let d = p.vel[axis] * h;
        if d == 0.0 {
            continue;
        }
        let mut next = p.pos;
        next[axis] += d;
        if !hits(near, next, radius, p.height) {
            p.pos = next;
        } else if let Some(y) = step_up(near, next, p.pos.y, (radius, p.height), step) {
            p.pos = Vec3::new(next.x, y, next.z);
            p.vel.y = p.vel.y.max(0.0);
        } else {
            p.vel[axis] = 0.0;
        }
    }

    let mut next = p.pos;
    next.y += p.vel.y * h;
    let body = body(next, radius, p.height);
    let touched: Vec<&Aabb> = boxes(near).filter(|b| overlap(&body, b)).collect();
    if touched.is_empty() {
        // Walking down stairs or off a low ledge: stay on the ground instead of a small fall.
        match (was_grounded && p.vel.y <= 0.0)
            .then(|| ground_below(near, p.pos, radius, step))
            .flatten()
        {
            Some(y) => {
                p.pos.y = y;
                p.vel.y = 0.0;
            }
            None => {
                p.pos = next;
                p.grounded = false;
            }
        }
    } else if p.vel.y < 0.0 {
        p.pos.y = touched.iter().map(|b| b.max.y).fold(f32::MIN, f32::max);
        p.vel.y = 0.0;
        p.grounded = true;
    } else {
        p.pos.y = touched.iter().map(|b| b.min.y).fold(f32::MAX, f32::min) - p.height;
        p.vel.y = 0.0;
    }
}

fn boxes<'a>(near: &'a [&'a [Aabb]]) -> impl Iterator<Item = &'a Aabb> {
    near.iter().flat_map(|s| s.iter())
}

/// Feet height on top of the boxes blocking `next`, when all are low enough to step on (`step` above `y`)
/// and the body (half width, height) fits there.
fn step_up(
    near: &[&[Aabb]],
    next: Vec3,
    y: f32,
    (radius, height): (f32, f32),
    step: f32,
) -> Option<f32> {
    let body = body(next, radius, height);
    let top = boxes(near)
        .filter(|b| overlap(&body, b))
        .map(|b| b.max.y)
        .fold(f32::MIN, f32::max);
    (top <= y + step && !hits(near, Vec3::new(next.x, top, next.z), radius, height)).then_some(top)
}

/// Highest floor within a step below the feet.
fn ground_below(near: &[&[Aabb]], feet: Vec3, radius: f32, step: f32) -> Option<f32> {
    let probe = Aabb {
        min: feet - Vec3::new(radius, step, radius),
        max: feet + Vec3::new(radius, 0.0, radius),
    };
    let top = boxes(near)
        .filter(|b| overlap(&probe, b))
        .map(|b| b.max.y)
        .fold(f32::MIN, f32::max);
    (top > f32::MIN && top <= feet.y).then_some(top)
}

/// The box of a body of this half width and height standing at `feet`.
pub(crate) fn body(feet: Vec3, radius: f32, height: f32) -> Aabb {
    Aabb {
        min: feet - Vec3::new(radius, 0.0, radius),
        max: feet + Vec3::new(radius, height, radius),
    }
}

/// A body of this half width and height at `feet` overlaps a box.
pub(crate) fn hits(near: &[&[Aabb]], feet: Vec3, radius: f32, height: f32) -> bool {
    let body = body(feet, radius, height);
    boxes(near).any(|b| overlap(&body, b))
}

/// The nearest place at or above `feet` (same x and z) where the body (half width, height) overlaps no box:
/// the feet go onto the top of what they overlap, again until it is free (at most 200 times).
pub(crate) fn free_above(near: &[&[Aabb]], feet: Vec3, radius: f32, height: f32) -> Vec3 {
    let mut at = feet;
    for _ in 0..200 {
        let b = body(at, radius, height);
        let top = boxes(near)
            .filter(|x| overlap(&b, x))
            .map(|x| x.max.y)
            .fold(f32::MIN, f32::max);
        if top == f32::MIN {
            return at;
        }
        at.y = top + 0.01;
    }
    at
}

/// The full health, the body's size, flying and ghost mode as the settings have them (for tests and the
/// teleports' checks), on a player standing at `pos`.
#[cfg(test)]
pub(crate) fn test_player(pos: Vec3, size: f32) -> Player {
    let mut p = tests::player_at(pos);
    p.size = size;
    p.height = STAND() * size;
    p
}

/// The body's half width and standing height at a size (the teleports find room for it).
pub(crate) fn body_of(size: f32) -> (f32, f32) {
    (RADIUS() * size, STAND() * size)
}

/// Strict overlap with a small margin, so touching faces (standing on a floor, leaning on a wall) don't count.
fn overlap(a: &Aabb, b: &Aabb) -> bool {
    const E: f32 = 1e-4;
    a.min.x < b.max.x - E
        && a.max.x > b.min.x + E
        && a.min.y < b.max.y - E
        && a.max.y > b.min.y + E
        && a.min.z < b.max.z - E
        && a.max.z > b.min.z + E
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::{Choice, Roof, Style};
    use crate::level::{
        FH, LANE, T, stair_x0, stair_x1, test_building, test_pit, test_styled, test_terrace,
    };

    /// No damage is no hurt: regeneration's wait is not started again; any damage starts it.
    #[test]
    fn no_damage_is_no_hurt() {
        let mut p = player_at(Vec3::ZERO);
        p.health = 50.0;
        p.since_hurt = 9.0;
        p.hurt(0.0);
        assert_eq!((p.health, p.since_hurt), (50.0, 9.0));
        p.hurt(f32::NAN);
        assert_eq!((p.health, p.since_hurt), (50.0, 9.0));
        p.hurt(5.0);
        assert_eq!((p.health, p.since_hurt), (45.0, 0.0));
    }

    pub(crate) fn player_at(pos: Vec3) -> Player {
        Player {
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            grounded: true,
            height: STAND(),
            eye: 0.0,
            dip: 0.0,
            air_time: 0.0,
            jump_pressed: f32::MAX,
            health: MAX_HEALTH,
            since_hurt: f32::MAX,
            dead: false,
            since_spawn: 0.0,
            god: false,
            god_for: 0.0,
            fly_for: 0.0,
            rope: None,
            size: 1.0,
            max_health: MAX_HEALTH,
            air_jumps: 0,
            tuck: false,
            flying: false,
            ghost: false,
            fall_damage: true,
        }
    }

    /// Walks straight toward `target` (x, z) at walking speed, with gravity, for at most `secs`.
    fn walk_to(p: &mut Player, near: &[&[Aabb]], target: Vec2, secs: f32) {
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while t < secs {
            let to = target - Vec2::new(p.pos.x, p.pos.z);
            if to.length() < 0.05 {
                return;
            }
            let v = to.normalize() * WALK().min(to.length() / dt);
            p.vel.x = v.x;
            p.vel.z = v.y;
            p.vel.y = (p.vel.y - GRAVITY() * dt).max(-MAX_FALL());
            let n = ((p.vel * dt).abs().max_element() / MAX_SUBSTEP())
                .ceil()
                .max(1.0) as usize;
            for _ in 0..n {
                substep(p, near, dt / n as f32);
            }
            t += dt;
        }
    }

    /// Up a 6-story building flight by flight: along each lane, turn on the landing, to the roof.
    #[test]
    fn climbs_switchback_stairs_to_the_roof() {
        let floors = 6;
        let boxes = test_building(floors);
        let near = [&boxes[..]];
        let (sx0, sx1) = (stair_x0(0.0), stair_x1(0.0));
        let lane_z = |lane: u32| T + (lane as f32 + 0.5) * LANE;
        let (west, east) = ((T + sx0) / 2.0, sx1 + 1.0);
        let mut p = player_at(Vec3::new(west, 0.05, lane_z(0)));
        for k in 0..floors {
            let lane = k % 2;
            let (from, to) = if lane == 0 {
                (west, east)
            } else {
                (east, west)
            };
            walk_to(&mut p, &near, Vec2::new(from, lane_z(lane)), 3.0);
            walk_to(&mut p, &near, Vec2::new(to, lane_z(lane)), 6.0);
            let expected = (k + 1) as f32 * FH;
            assert!(
                (p.pos.y - expected).abs() < 0.1,
                "flight {k}: expected y {expected}, at {:?}",
                p.pos
            );
        }
    }

    /// Every building style, with a flat roof and with a spire: from the ground floor east of the stairwell
    /// (under a building on stilts: outside its core, in through its door) along the free lane to the west
    /// landing, up every flight to the highest floor there is (a ruin's broken floor), and onto it.
    #[test]
    fn climbs_every_style_to_the_top() {
        let (sx0, sx1) = (stair_x0(0.0), stair_x1(0.0));
        let lane_z = |lane: u32| T + (lane as f32 + 0.5) * LANE;
        let (west, east) = ((T + sx0) / 2.0, sx1 + 1.0);
        for style in Style::ALL {
            for roof in [Roof::Flat, Roof::Spire] {
                let t = test_styled(*style, roof, 6);
                let near = [&t.boxes[..]];
                let what = format!("{} with {}", style.id(), roof.id());
                let mut p = player_at(Vec3::new(sx1 + 1.9, 0.05, lane_z(1)));
                walk_to(&mut p, &near, Vec2::new(west, lane_z(1)), 4.0);
                for k in 0..t.flights {
                    let lane = k % 2;
                    let (from, to) = if lane == 0 {
                        (west, east)
                    } else {
                        (east, west)
                    };
                    walk_to(&mut p, &near, Vec2::new(from, lane_z(lane)), 3.0);
                    walk_to(&mut p, &near, Vec2::new(to, lane_z(lane)), 6.0);
                    let expected = (k + 1) as f32 * FH;
                    assert!(
                        (p.pos.y - expected).abs() < 0.1,
                        "{what}, flight {k}: expected y {expected}, at {:?}",
                        p.pos
                    );
                }
                let x = p.pos.x;
                walk_to(&mut p, &near, Vec2::new(x, t.top.z), 3.0);
                walk_to(&mut p, &near, Vec2::new(t.top.x, t.top.z), 4.0);
                assert!(
                    (p.pos - t.top).length() < 0.1,
                    "{what}: expected the top at {:?}, at {:?}",
                    t.top,
                    p.pos
                );
            }
        }
    }

    /// Down a 20 m pit from the street: onto the stairs at the south-west corner, east along the south wall,
    /// across the corner landing and north along the east wall to the floor.
    #[test]
    fn walks_down_into_a_pit() {
        let depth = 20.0;
        let (boxes, (x0, z0, x1, z1)) = test_pit(depth);
        let near = [&boxes[..]];
        let mut p = player_at(Vec3::new(x0 + 0.7, 0.0, z0 - 1.5));
        walk_to(&mut p, &near, Vec2::new(x0 + 0.7, z0 + 0.7), 3.0);
        walk_to(&mut p, &near, Vec2::new(x1 - 0.7, z0 + 0.7), 12.0);
        walk_to(&mut p, &near, Vec2::new(x1 - 0.7, z1 - 2.0), 12.0);
        assert!(
            (p.pos.y + depth).abs() < 0.1,
            "expected the pit floor at {}, at {:?}",
            -depth,
            p.pos
        );
    }

    /// Up the flight beside a 6 m terrace from the street, then sideways onto the terrace.
    #[test]
    fn climbs_terrace_stairs() {
        let (boxes, steps) = test_terrace(6.0);
        let near = [&boxes[..]];
        let (low, high) = (steps[0], steps[steps.len() - 1]);
        let dir = (high.min.x - low.min.x).signum();
        let z = (low.min.z + low.max.z) / 2.0;
        let start = (low.min.x + low.max.x) / 2.0 - dir * 1.5;
        let end = (high.min.x + high.max.x) / 2.0;
        let mut p = player_at(Vec3::new(start, 0.0, z));
        walk_to(&mut p, &near, Vec2::new(end, z), 8.0);
        walk_to(&mut p, &near, Vec2::new(end, 2.0), 2.0);
        assert!(
            (p.pos.y - 6.0).abs() < 0.1 && p.pos.z > 1.5,
            "at {:?}",
            p.pos
        );
    }

    /// Crouched, jump at a window (sill 1.0 m, top 2.3 m, wall 0.3 m) and walk on: through it.
    #[test]
    fn crouch_jumps_through_a_window() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let boxes = [
            b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0)),
            b(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.3, 1.0, 5.0)),
            b(Vec3::new(0.0, 2.3, -5.0), Vec3::new(0.3, 3.5, 5.0)),
            b(Vec3::new(0.0, 1.0, -5.0), Vec3::new(0.3, 2.3, -0.6)),
            b(Vec3::new(0.0, 1.0, 0.6), Vec3::new(0.3, 2.3, 5.0)),
        ];
        let near = [&boxes[..]];
        let mut p = player_at(Vec3::new(-0.6, 0.0, 0.0));
        p.height = CROUCH();
        p.vel.y = CROUCH_JUMP();
        p.grounded = false;
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x > 1.5, "stuck at {:?}", p.pos);
    }

    /// A blasted hole (a blocky ball cut out of a wall, slivers dropped) lets the player walk through upright.
    #[test]
    fn walks_through_a_carved_hole() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let wall = b(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.3, 3.5, 5.0));
        let mut pieces = vec![wall];
        for cut in crate::carve::ball(Vec3::new(0.15, 1.25, 0.0), 1.3) {
            pieces = pieces
                .iter()
                .flat_map(|p| crate::carve::subtract(p, &cut))
                .filter(|p| !crate::carve::sliver(p, &wall))
                .collect();
        }
        let mut boxes = vec![b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0))];
        boxes.extend(pieces);
        let near = [&boxes[..]];
        let mut p = player_at(Vec3::new(-1.0, 0.0, 0.0));
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x > 1.5 && p.pos.y.abs() < 0.1, "stuck at {:?}", p.pos);
        // The same wall whole stops the player.
        let whole = [boxes[0], wall];
        let near = [&whole[..]];
        let mut p = player_at(Vec3::new(-1.0, 0.0, 0.0));
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x < 0.0, "through a wall at {:?}", p.pos);
    }

    /// A side step's way grows with the time the key is held: a tap of three frames moves and glides less
    /// than 0.2 m, half a second at full speed glides the full braking way (1.5 m) after it.
    #[test]
    fn side_steps_grow_with_the_press() {
        let dt = 1.0 / 60.0;
        let way = |frames: u32| {
            let (mut v, mut x, mut peak) = (0.0f32, 0.0f32, 0.0f32);
            for i in 0..frames + 120 {
                let target = if i < frames { RUN() } else { 0.0 };
                v = ground_axis(v, target, SIDE_RAMP(), dt);
                peak = peak.max(v);
                x += v * dt;
            }
            (x, peak)
        };
        let (tap, tap_peak) = way(3);
        let (short, _) = way(9);
        let (long, long_peak) = way(30);
        assert!(
            tap < 0.2 && tap_peak < RUN() * 0.3,
            "a tap went {tap} m at {tap_peak} m/s"
        );
        assert!(tap < short && short < long, "{tap} {short} {long}");
        assert!((long_peak - RUN()).abs() < 1e-3);
        let full = RUN() * RUN() / (2.0 * BRAKE());
        assert!(
            long > full + RUN() * 0.25,
            "a long press went only {long} m"
        );
        // The other way cancels the motion at once; along the view a key sets the speed at once.
        assert!(ground_axis(RUN(), -RUN(), SIDE_RAMP(), dt) < 0.0);
        assert_eq!(ground_axis(0.0, RUN(), 0.0, dt), RUN());
    }

    /// Running forward, a side step glides out (it does not stop dead) and the forward speed stays; with no key
    /// held the whole motion glides to a stop as before.
    #[test]
    fn side_step_glides_out_while_running() {
        let dt = 1.0 / 60.0;
        let axes = (Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0));
        let running = Vec2::new(0.0, -RUN());
        let v = ground_speed(running + Vec2::new(RUN(), 0.0), running, axes, dt);
        assert!((v.y + RUN()).abs() < 1e-4, "{v}");
        assert!((v.x - (RUN() - BRAKE() * dt)).abs() < 1e-4, "{v}");
        // Pressing right while running forward builds the side speed up.
        let v = ground_speed(running, Vec2::new(RUN(), -RUN()), axes, dt);
        assert!(v.x > 0.0 && v.x < RUN() * 0.2, "{v}");
        let stop = ground_speed(Vec2::new(RUN(), 0.0), Vec2::ZERO, axes, dt);
        assert!((stop.x - (RUN() - BRAKE() * dt)).abs() < 1e-4);
    }

    /// Space on a rope is a real jump: up at the jump speed, a little forward along the view, and the player
    /// rises above where they hung before falling.
    #[test]
    fn a_rope_jump_rises() {
        let boxes = [Aabb {
            min: Vec3::new(-50.0, -1.0, -50.0),
            max: Vec3::new(50.0, 0.0, 50.0),
        }];
        let near = [&boxes[..]];
        let mut p = player_at(Vec3::new(0.0, 10.0, 0.0));
        p.yaw = std::f32::consts::FRAC_PI_2;
        leap(&mut p, JUMP());
        assert_eq!(p.vel.y, JUMP());
        assert!(p.vel.x < -2.9 && p.vel.z.abs() < 1e-3, "{}", p.vel);
        let mut top: f32 = 0.0;
        for _ in 0..30 {
            p.vel.y -= GRAVITY() * 0.02;
            for _ in 0..2 {
                substep(&mut p, &near, 0.01);
            }
            top = top.max(p.pos.y);
        }
        assert!(top > 10.5, "top {top}");
    }

    /// Tucking in while a jump rises reaches the crouched jump's apex, early or late in the rise.
    #[test]
    fn a_tuck_reaches_the_crouched_apex() {
        let g = GRAVITY();
        let apex = CROUCH_JUMP().powi(2) / (2.0 * g);
        for t in [0.02, 0.1, 0.2] {
            let (v, y) = (JUMP() - g * t, JUMP() * t - g * t * t / 2.0);
            let tucked = tucked(v, 1.0);
            let reached = y + tucked * tucked / (2.0 * g);
            assert!((reached - apex).abs() < 1e-4, "{t}: {reached} vs {apex}");
        }
        // The settings' factor scales it as it scales the jumps.
        let v = tucked(2.0 * JUMP(), 2.0);
        assert!((v - 2.0 * CROUCH_JUMP()).abs() < 1e-4);
    }

    /// A standing jump at a 1.5 m terrace ledge falls short; tucked in a tenth of a second into it, the
    /// player gets up onto it as with a crouched jump.
    #[test]
    fn jump_then_crouch_onto_a_terrace_ledge() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let boxes = [
            b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0)),
            b(Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 1.5, 10.0)),
        ];
        let near = [&boxes[..]];
        let jump = |tuck: bool| {
            let mut p = player_at(Vec3::new(-0.4, 0.0, 0.0));
            p.vel.y = JUMP();
            p.grounded = false;
            walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 0.1);
            if tuck {
                p.height = CROUCH();
                p.vel.y = tucked(p.vel.y, 1.0);
            }
            walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 2.9);
            p.pos
        };
        let short = jump(false);
        assert!(
            short.x < 0.0 && short.y < 0.1,
            "a standing jump got up to {short:?}"
        );
        let up = jump(true);
        assert!(up.x > 1.5 && up.y > 1.4, "stuck at {up:?}");
    }

    /// Crouched, jump at a 1.5 m terrace ledge and walk on: up onto it.
    #[test]
    fn crouch_jumps_onto_a_terrace_ledge() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let boxes = [
            b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0)),
            b(Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 1.5, 10.0)),
        ];
        let near = [&boxes[..]];
        let mut p = player_at(Vec3::new(-0.4, 0.0, 0.0));
        p.height = CROUCH();
        p.vel.y = CROUCH_JUMP();
        p.grounded = false;
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x > 1.5 && p.pos.y > 1.4, "stuck at {:?}", p.pos);
    }

    /// A resized body: its box, step and jump scale with the size; a tiny player walks through a gap a
    /// normal one does not fit (under a bench-high bar), a giant steps onto a ledge a normal one cannot.
    #[test]
    fn resized_bodies_fit_and_step() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let floor = b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0));
        // A bar from 0.7 m up across the way.
        let bar = b(Vec3::new(0.0, 0.7, -10.0), Vec3::new(0.3, 1.5, 10.0));
        let boxes = [floor, bar];
        let near = [&boxes[..]];
        let tiny = test_player(Vec3::new(-1.0, 0.0, 0.0), 0.3);
        assert!(tiny.body().max.y < 0.7 && (tiny.radius() - RADIUS() * 0.3).abs() < 1e-5);
        let mut p = tiny;
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x > 1.5, "tiny stuck at {:?}", p.pos);
        let mut p = test_player(Vec3::new(-1.0, 0.0, 0.0), 1.0);
        walk_to(&mut p, &near, Vec2::new(2.0, 0.0), 3.0);
        assert!(p.pos.x < 0.0, "normal through at {:?}", p.pos);
        // A 1 m ledge: a giant (4×) steps onto it, a normal body does not.
        let ledge = b(Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 1.0, 10.0));
        let boxes = [floor, ledge];
        let near = [&boxes[..]];
        let mut p = test_player(Vec3::new(-2.0, 0.0, 0.0), 4.0);
        walk_to(&mut p, &near, Vec2::new(3.0, 0.0), 3.0);
        assert!(p.pos.y > 0.9 && p.pos.x > 2.0, "giant stuck at {:?}", p.pos);
        let mut p = test_player(Vec3::new(-1.0, 0.0, 0.0), 1.0);
        walk_to(&mut p, &near, Vec2::new(3.0, 0.0), 3.0);
        assert!(p.pos.y < 0.1, "normal on the ledge at {:?}", p.pos);
    }

    /// A size that does not fit where the player stands (under a low ceiling) puts the player on the nearest
    /// free place above; a free place stays where it is.
    #[test]
    fn grown_body_goes_to_the_free_place_above() {
        let b = |min: Vec3, max: Vec3| Aabb { min, max };
        let boxes = [
            b(Vec3::new(-10.0, -1.0, -10.0), Vec3::new(10.0, 0.0, 10.0)),
            b(Vec3::new(-10.0, 2.5, -10.0), Vec3::new(10.0, 2.8, 10.0)),
            b(Vec3::new(-10.0, 3.2, -10.0), Vec3::new(10.0, 3.5, 10.0)),
        ];
        let near = [&boxes[..]];
        let feet = Vec3::new(0.0, 0.0, 0.0);
        let (r, h) = body_of(1.0);
        assert_eq!(free_above(&near, feet, r, h), feet);
        let (r, h) = body_of(4.0);
        let up = free_above(&near, feet, r, h);
        assert!(
            !hits(&near, up, r, h) && (up.y - 3.51).abs() < 1e-3,
            "{up:?}"
        );
    }
}
