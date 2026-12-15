//! The player's escort: the pets and the friendly other players. They keep posts at a distance round the
//! player (pets on a ring `dogs_pet_ring` to 1.7 times that, players `PLAYER_RING`), not at its heels: round
//! a point `LEAD` m ahead of a moving player, in a fan ahead and to the sides with a rear guard from four on,
//! evenly round a standing one; the posts sweep to and fro (`dogs_pet_patrol` rad/s), so the escort searches
//! the streets as the player moves. Every enemy within `HUNT` m of the player, or `SPOT` m of an escort, is
//! known to all of them (`Escort::known`, the most dangerous first: hunting the player, then the nearest to
//! it); the nearest free escorts go for each in pairs (`PAIR`, `Escort::prey`: search and destroy), the one
//! nearest the player staying at its post unless the enemy is close to the player (`GUARD`). Planned every
//! `EVERY` s; `dogs` (pets) and `rivals` (friendly players) go where it says.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::dogs::Pet;
use crate::player::{Player, PlayerSet};
use crate::targets::{Group, Killed, Side, Sided};

pub struct EscortPlugin;

impl Plugin for EscortPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Escort>()
            .add_systems(Update, plan_escort.after(PlayerSet));
    }
}

/// Seconds between two plans.
const EVERY: f32 = 0.25;
/// How far ahead of a moving player the posts are centred (m).
const LEAD: f32 = 7.0;
/// Enemies this near the player, or this near an escort, are hunted (m).
pub(crate) const HUNT: f32 = 45.0;
const SPOT: f32 = 25.0;
/// Escorts sent at one enemy.
const PAIR: usize = 2;
/// An enemy this near the player is hunted by the guard too (m).
const GUARD: f32 = 12.0;
/// How far a post sweeps to either side (radians).
const SWEEP: f32 = 0.45;
/// The ring of the friendly players' posts (m).
pub(crate) const PLAYER_RING: (f32, f32) = (16.0, 28.0);
/// The player counts as moving above this ground speed (m/s).
const MOVING: f32 = 1.2;

/// The escort's plan: the player's heading and whether it moves, each escort's post, the enemy each hunter
/// is sent at, and the enemies they know of.
#[derive(Resource, Default)]
pub(crate) struct Escort {
    pub(crate) heading: Vec3,
    pub(crate) moving: bool,
    pub(crate) posts: HashMap<Entity, Vec3>,
    pub(crate) prey: HashMap<Entity, Entity>,
    pub(crate) known: Vec<(Entity, Vec3)>,
    speed: f32,
    last: Option<Vec3>,
    sweep: f32,
    next_in: f32,
}

#[allow(non_snake_case)]
fn PET_RING() -> f32 {
    crate::params::get(crate::params::DOGS_PET_RING)
}
#[allow(non_snake_case)]
fn PET_PATROL() -> f32 {
    crate::params::get(crate::params::DOGS_PET_PATROL)
}

/// The angle of post `i` of `n` from the heading: a fan ahead (±110°) of a moving player, the last of four
/// or more behind it as the rear guard; evenly all round a standing one.
pub(crate) fn slot_angle(i: usize, n: usize, moving: bool) -> f32 {
    if n == 0 {
        return 0.0;
    }
    if !moving {
        return TAU * (i as f32 + 0.5) / n as f32;
    }
    let rear = n >= 4;
    if rear && i == n - 1 {
        return PI;
    }
    let m = if rear { n - 1 } else { n };
    if m == 1 {
        return 0.0;
    }
    let spread = 110f32.to_radians();
    -spread + 2.0 * spread * i as f32 / (m - 1) as f32
}

/// One being for the plan: what it is, where, whether it is an escort (a pet or a friendly player) and
/// whether a pet.
pub(crate) struct Being {
    pub(crate) e: Entity,
    pub(crate) at: Vec3,
    pub(crate) sided: Sided,
    pub(crate) pet: bool,
}

/// The plan for these beings round a player at `feet`: (posts, prey, known enemies).
#[allow(clippy::type_complexity)]
pub(crate) fn plan(
    beings: &[Being],
    feet: Vec3,
    heading: Vec3,
    moving: bool,
    sweep: f32,
) -> (
    HashMap<Entity, Vec3>,
    HashMap<Entity, Entity>,
    Vec<(Entity, Vec3)>,
) {
    let escorts: Vec<&Being> = beings
        .iter()
        .filter(|b| b.pet || (b.sided.side == Side::Friend && b.sided.group == Group::Player))
        .collect();
    let mut known: Vec<(&Being, f32)> = beings
        .iter()
        .filter(|b| b.sided.side == Side::Enemy)
        .filter(|b| {
            b.at.distance(feet) < HUNT || escorts.iter().any(|x| x.at.distance(b.at) < SPOT)
        })
        .map(|b| {
            let d = b.at.distance(feet);
            let threat = if b.sided.hunts { 2.0 } else { 0.0 } + (1.0 - d / HUNT).max(0.0);
            (b, threat)
        })
        .collect();
    known.sort_by(|a, b| b.1.total_cmp(&a.1));
    let guard = (escorts.len() >= 3)
        .then(|| {
            escorts
                .iter()
                .min_by(|a, b| a.at.distance(feet).total_cmp(&b.at.distance(feet)))
                .map(|x| x.e)
        })
        .flatten();
    let mut prey: HashMap<Entity, Entity> = HashMap::new();
    for (enemy, _) in &known {
        let close = enemy.at.distance(feet) < GUARD;
        let mut free: Vec<&&Being> = escorts
            .iter()
            .filter(|x| !prey.contains_key(&x.e) && (close || Some(x.e) != guard))
            .filter(|x| x.at.distance(enemy.at) < HUNT)
            .collect();
        free.sort_by(|a, b| a.at.distance(enemy.at).total_cmp(&b.at.distance(enemy.at)));
        for x in free.into_iter().take(PAIR) {
            prey.insert(x.e, enemy.e);
        }
    }
    let anchor = feet + if moving { heading * LEAD } else { Vec3::ZERO };
    let base = heading.z.atan2(heading.x);
    let mut free: Vec<&&Being> = escorts
        .iter()
        .filter(|x| !prey.contains_key(&x.e))
        .collect();
    free.sort_by_key(|x| x.e.to_bits());
    let n = free.len();
    let mut posts = HashMap::new();
    for (i, x) in free.iter().enumerate() {
        let way = if i % 2 == 0 { 1.0 } else { -1.0 };
        let a = base + slot_angle(i, n, moving) + sweep.sin() * SWEEP * way;
        let (near, far) = if x.pet {
            (PET_RING(), PET_RING() * 1.7)
        } else {
            PLAYER_RING
        };
        let r = near + (far - near) * (0.5 + 0.5 * (sweep * 0.7 + i as f32).sin());
        posts.insert(x.e, anchor + Vec3::new(a.cos(), 0.0, a.sin()) * r);
    }
    let known = known.iter().map(|(b, _)| (b.e, b.at)).collect();
    (posts, prey, known)
}

/// Plans the escort: the player's heading from its moves, then posts and prey every `EVERY` s.
fn plan_escort(
    time: Res<Time>,
    player: Single<&Player>,
    beings: Query<(Entity, &GlobalTransform, &Sided, Has<Pet>), Without<Killed>>,
    mut escort: ResMut<Escort>,
) {
    let dt = time.delta_secs().max(1e-4);
    let e = &mut *escort;
    let feet = player.feet();
    if let Some(last) = e.last {
        let v = Vec3::new(feet.x - last.x, 0.0, feet.z - last.z) / dt;
        let speed = v.length();
        e.speed += (speed - e.speed) * (dt * 3.0).min(1.0);
        if speed > MOVING && speed < 40.0 {
            let k = (dt * 2.0).min(1.0);
            e.heading = (e.heading * (1.0 - k) + v / speed * k).normalize_or(v / speed);
        }
    }
    e.last = Some(feet);
    e.moving = e.speed > MOVING;
    e.sweep += dt * PET_PATROL();
    e.next_in -= dt;
    if e.next_in > 0.0 {
        return;
    }
    e.next_in = EVERY;
    if player.dead {
        e.posts.clear();
        e.prey.clear();
        e.known.clear();
        return;
    }
    let list: Vec<Being> = beings
        .iter()
        .map(|(ent, tf, sided, pet)| Being {
            e: ent,
            at: tf.translation(),
            sided: *sided,
            pet,
        })
        .collect();
    (e.posts, e.prey, e.known) = plan(&list, feet, e.heading, e.moving, e.sweep);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn being(i: u32, at: Vec3, group: Group, side: Side, pet: bool, hunts: bool) -> Being {
        Being {
            e: Entity::from_raw_u32(i).unwrap(),
            at,
            sided: Sided { group, side, hunts },
            pet,
        }
    }

    /// Posts lie at a distance round a point ahead of a moving player, in a fan ahead with a rear guard,
    /// all round a standing one; the nearest escorts hunt each known enemy in pairs, the most dangerous
    /// first, the guard staying unless the enemy is close; neutrals and far enemies are left alone.
    #[test]
    fn escort_spreads_and_hunts() {
        assert_eq!(slot_angle(0, 1, true), 0.0);
        assert_eq!(slot_angle(3, 4, true), PI);
        assert!((slot_angle(0, 3, true) + 110f32.to_radians()).abs() < 1e-5);
        let all: Vec<f32> = (0..4).map(|i| slot_angle(i, 4, false)).collect();
        assert!((all[1] - all[0] - TAU / 4.0).abs() < 1e-5);
        let feet = Vec3::ZERO;
        let heading = Vec3::X;
        let mut list = vec![
            being(
                1,
                Vec3::new(2.0, 0.0, 0.0),
                Group::Creature,
                Side::Friend,
                true,
                false,
            ),
            being(
                2,
                Vec3::new(-2.0, 0.0, 0.0),
                Group::Creature,
                Side::Friend,
                true,
                false,
            ),
            being(
                3,
                Vec3::new(0.0, 0.0, 3.0),
                Group::Player,
                Side::Friend,
                false,
                false,
            ),
            being(
                4,
                Vec3::new(0.0, 0.0, -3.0),
                Group::Player,
                Side::Friend,
                false,
                false,
            ),
        ];
        let (posts, prey, known) = plan(&list, feet, heading, true, 0.0);
        assert!(prey.is_empty() && known.is_empty());
        assert_eq!(posts.len(), 4);
        for (e, p) in &posts {
            let d = p.distance(feet + heading * LEAD);
            let pet = e.index_u32() <= 2;
            let ring = if pet {
                (PET_RING(), PET_RING() * 1.7)
            } else {
                PLAYER_RING
            };
            assert!(d >= ring.0 - 0.01 && d <= ring.1 + 0.01, "{e}: {d}");
            assert!(p.distance(feet) > 8.0, "not at the heels");
        }
        // An enemy hunting the player and one far away; a neutral; an enemy out of reach.
        list.push(being(
            10,
            Vec3::new(20.0, 0.0, 5.0),
            Group::Creature,
            Side::Enemy,
            false,
            true,
        ));
        list.push(being(
            11,
            Vec3::new(30.0, 0.0, -20.0),
            Group::Player,
            Side::Enemy,
            false,
            false,
        ));
        list.push(being(
            12,
            Vec3::new(5.0, 0.0, 5.0),
            Group::Creature,
            Side::Neutral,
            false,
            false,
        ));
        list.push(being(
            13,
            Vec3::new(300.0, 0.0, 0.0),
            Group::Creature,
            Side::Enemy,
            false,
            true,
        ));
        let (posts, prey, known) = plan(&list, feet, heading, true, 0.0);
        let ids: Vec<u32> = known.iter().map(|k| k.0.index_u32()).collect();
        assert_eq!(
            ids,
            vec![10, 11],
            "the hunting one first, no neutral, none far away"
        );
        let on = |enemy: u32| prey.values().filter(|e| e.index_u32() == enemy).count();
        assert_eq!(on(10), 2);
        assert_eq!(on(11), 1, "the guard stays at its post");
        assert_eq!(posts.len() + prey.len(), 4);
        // An enemy at the player: the guard goes too.
        list.push(being(
            14,
            Vec3::new(1.0, 0.0, 1.0),
            Group::Creature,
            Side::Enemy,
            false,
            true,
        ));
        let (_, prey, known) = plan(&list, feet, heading, false, 0.0);
        assert_eq!(known[0].0.index_u32(), 14);
        assert_eq!(prey.len(), 4);
    }
}
