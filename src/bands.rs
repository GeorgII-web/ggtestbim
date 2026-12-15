//! Bands: the other players of one side team up, and creature packs of that side join them. Every second
//! (`plan_bands`, pure `plan`) neutral and enemy players within `RANGE` m of a leader form a band of up to
//! `MAX` (a member stays while within `KEEP` m of its leader); creature packs of the same side within
//! `PACK_JOIN` m of a leader join its band (up to `PACKS`). Members walk in a column behind the leader
//! (`slot`), share what they know of the player, their anger at it and their grudges, and go round what one
//! of them fights (`rivals::share_in_bands`); a pack keeps
//! near its leader when it wanders, and an enemy pack goes where its band saw the player (`dogs`). Friendly
//! players and creatures team up with the player instead (`escort`, `dogs`).

use std::collections::HashMap;

use bevy::prelude::*;

use crate::dogs::Dog;
use crate::rivals::Rival;
use crate::targets::{Killed, Side, Sided};

pub struct BandsPlugin;

impl Plugin for BandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bands>()
            .add_systems(Update, plan_bands.after(crate::player::PlayerSet));
    }
}

/// A band takes players this near its leader (m), keeps them this near, and has at most `MAX` of them.
pub(crate) const RANGE: f32 = 40.0;
pub(crate) const KEEP: f32 = 55.0;
pub(crate) const MAX: usize = 8;
/// A creature pack this near a leader of its side joins the band (m); at most `PACKS` packs a band.
pub(crate) const PACK_JOIN: f32 = 30.0;
pub(crate) const PACKS: usize = 2;
/// Seconds between plans.
const EVERY: f32 = 1.0;
/// The column behind the leader: rows this far apart, the two of a row this far to each side (m).
const ROW: f32 = 3.0;
const SIDE: f32 = 1.8;

/// One band: its side, its leader (first of `members`) and where it is, its packs, and the newest place
/// and time any member saw the player.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Band {
    pub(crate) side: Side,
    pub(crate) at: Vec3,
    pub(crate) members: Vec<Entity>,
    pub(crate) packs: Vec<u32>,
    pub(crate) knows: Option<(Vec3, f32)>,
}

/// The bands of the moment and each member's place behind its leader.
#[derive(Resource, Default)]
pub(crate) struct Bands {
    pub(crate) bands: Vec<Band>,
    pub(crate) slots: HashMap<Entity, Vec3>,
    pub(crate) of_pack: HashMap<u32, usize>,
    leader_of: HashMap<Entity, Entity>,
    /// Each leader's place and heading at the last plan.
    leaders: HashMap<Entity, (Vec3, Vec3)>,
    next_in: f32,
}

impl Bands {
    /// The band of creature pack `pack`.
    pub(crate) fn of_pack(&self, pack: u32) -> Option<&Band> {
        self.of_pack.get(&pack).map(|&i| &self.bands[i])
    }
}

/// The place of member `i` (the leader is 0) behind a leader at `at` heading `heading`: two to a row.
pub(crate) fn slot(at: Vec3, heading: Vec3, i: usize) -> Vec3 {
    if i == 0 {
        return at;
    }
    let row = ((i - 1) / 2 + 1) as f32;
    let right = Vec3::new(-heading.z, 0.0, heading.x);
    let sign = if (i - 1).is_multiple_of(2) { 1.0 } else { -1.0 };
    at - heading * ROW * row + right * SIDE * sign
}

/// The bands of `players` (entity, place, side) and creature `packs` (id, centre, side); `was` is each
/// player's leader of the last plan. Friends team up with the player, not here. Former leaders lead
/// first, and a member stays with its former leader while within `KEEP` m; a lone player is a band only
/// with a pack.
pub(crate) fn plan(
    players: &[(Entity, Vec3, Side)],
    packs: &[(u32, Vec3, Side)],
    was: &HashMap<Entity, Entity>,
) -> Vec<Band> {
    let mut order: Vec<&(Entity, Vec3, Side)> =
        players.iter().filter(|p| p.2 != Side::Friend).collect();
    order.sort_by_key(|p| (was.get(&p.0) != Some(&p.0), p.0.index_u32()));
    let place = |e: Entity| order.iter().find(|p| p.0 == e).map(|p| (p.1, p.2));
    // Kept by its former leader: that leader is still here, of its side and near.
    let kept_by = |p: &(Entity, Vec3, Side)| {
        was.get(&p.0)
            .filter(|l| **l != p.0)
            .and_then(|l| place(*l).map(|(at, side)| (*l, at, side)))
            .filter(|(_, at, side)| *side == p.2 && at.distance(p.1) < KEEP)
            .map(|(l, _, _)| l)
    };
    let mut taken: Vec<Entity> = Vec::new();
    let mut bands: Vec<Band> = Vec::new();
    for lead in &order {
        if taken.contains(&lead.0) || kept_by(lead).is_some_and(|l| !taken.contains(&l)) {
            continue;
        }
        taken.push(lead.0);
        let mut near: Vec<&&(Entity, Vec3, Side)> = order
            .iter()
            .filter(|p| p.2 == lead.2 && !taken.contains(&p.0))
            .filter(|p| match kept_by(p) {
                Some(l) => l == lead.0,
                None => p.1.distance(lead.1) < RANGE,
            })
            .collect();
        near.sort_by_key(|p| {
            (
                kept_by(p) != Some(lead.0),
                (p.1.distance(lead.1) * 100.0) as u32,
            )
        });
        let mut members = vec![lead.0];
        for p in near.into_iter().take(MAX - 1) {
            members.push(p.0);
            taken.push(p.0);
        }
        bands.push(Band {
            side: lead.2,
            at: lead.1,
            members,
            packs: Vec::new(),
            knows: None,
        });
    }
    let mut packs: Vec<&(u32, Vec3, Side)> = packs.iter().filter(|p| p.2 != Side::Friend).collect();
    packs.sort_by_key(|p| p.0);
    for pack in packs {
        if let Some(b) = bands
            .iter_mut()
            .filter(|b| {
                b.side == pack.2 && b.packs.len() < PACKS && b.at.distance(pack.1) < PACK_JOIN
            })
            .min_by(|a, b| a.at.distance(pack.1).total_cmp(&b.at.distance(pack.1)))
        {
            b.packs.push(pack.0);
        }
    }
    bands.retain(|b| b.members.len() > 1 || !b.packs.is_empty());
    bands
}

/// Plans the bands every `EVERY` s: who leads, who follows where, which packs join, what they know.
#[allow(clippy::type_complexity)]
pub(crate) fn plan_bands(
    time: Res<Time>,
    mut bands: ResMut<Bands>,
    rivals: Query<(Entity, &Transform, &Sided, &Rival), Without<Killed>>,
    dogs: Query<(&Transform, &Sided, &Dog), Without<Killed>>,
) {
    bands.next_in -= time.delta_secs();
    if bands.next_in > 0.0 {
        return;
    }
    bands.next_in = EVERY;
    let players: Vec<(Entity, Vec3, Side)> = rivals
        .iter()
        .map(|(e, tf, s, _)| (e, tf.translation, s.side))
        .collect();
    let mut sums: HashMap<u32, (Vec3, u32, Side)> = HashMap::new();
    for (tf, s, dog) in &dogs {
        if let Some(pack) = dog.pack() {
            let e = sums.entry(pack).or_insert((Vec3::ZERO, 0, s.side));
            e.0 += tf.translation;
            e.1 += 1;
        }
    }
    let packs: Vec<(u32, Vec3, Side)> = sums
        .into_iter()
        .map(|(id, (sum, n, side))| (id, sum / n as f32, side))
        .collect();
    let mut planned = plan(&players, &packs, &bands.leader_of);
    let bands = &mut *bands;
    bands.slots.clear();
    bands.of_pack.clear();
    bands.leader_of.clear();
    let mut leaders = HashMap::new();
    for (i, band) in planned.iter_mut().enumerate() {
        let lead = band.members[0];
        // The leader's heading: where it went since the last plan, else as before.
        let (last, was) = bands
            .leaders
            .get(&lead)
            .copied()
            .unwrap_or((band.at, Vec3::X));
        let moved = (band.at - last).with_y(0.0);
        let h = if moved.length() > 0.3 {
            moved.normalize()
        } else {
            was
        };
        leaders.insert(lead, (band.at, h));
        for (k, &m) in band.members.iter().enumerate() {
            bands.leader_of.insert(m, lead);
            if k > 0 {
                bands.slots.insert(m, slot(band.at, h, k));
            }
            if let Ok((_, _, _, r)) = rivals.get(m)
                && let Some(seen) = r.knows()
                && band.knows.is_none_or(|k| seen.1 > k.1)
            {
                band.knows = Some(seen);
            }
        }
        for &p in &band.packs {
            bands.of_pack.insert(p, i);
        }
    }
    bands.leaders = leaders;
    bands.bands = planned;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(i: u32) -> Entity {
        Entity::from_raw_u32(i).unwrap()
    }

    /// Players of a side near each other band up (five at most), friends and lone ones without a pack do
    /// not; packs join the nearest leader of their side; a member stays with its former leader.
    #[test]
    fn bands_form() {
        let at = |x: f32| Vec3::new(x, 0.0, 0.0);
        let mut players: Vec<(Entity, Vec3, Side)> = (1..=10)
            .map(|i| (e(i), at(i as f32 * 3.0), Side::Neutral))
            .collect();
        players.push((e(20), at(200.0), Side::Enemy));
        players.push((e(21), at(210.0), Side::Enemy));
        players.push((e(30), at(-100.0), Side::Friend));
        players.push((e(31), at(-102.0), Side::Friend));
        players.push((e(40), at(500.0), Side::Neutral));
        let packs = [
            (1, at(10.0), Side::Neutral),
            (2, at(205.0), Side::Enemy),
            (3, at(-101.0), Side::Friend),
            (4, at(900.0), Side::Enemy),
        ];
        let bands = plan(&players, &packs, &HashMap::new());
        assert_eq!(bands.len(), 3, "{bands:?}");
        assert_eq!(bands[0].members, (1..=8).map(e).collect::<Vec<_>>());
        assert_eq!(bands[0].packs, vec![1]);
        assert_eq!(bands[1].members, vec![e(9), e(10)]);
        assert_eq!(bands[2].members, vec![e(20), e(21)]);
        assert_eq!(bands[2].packs, vec![2]);
        assert!(bands.iter().all(|b| b.side != Side::Friend));

        // Player 8 followed player 9 before: it stays with it although player 1 leads a band in reach.
        let mut was = HashMap::new();
        was.insert(e(9), e(9));
        was.insert(e(8), e(9));
        let bands = plan(&players, &packs, &was);
        let nine = bands.iter().find(|b| b.members[0] == e(9)).unwrap();
        assert!(nine.members.contains(&e(8)), "{bands:?}");

        // The column: behind the leader, two to a row.
        let h = Vec3::X;
        assert_eq!(slot(Vec3::ZERO, h, 0), Vec3::ZERO);
        let (a, b, c) = (
            slot(Vec3::ZERO, h, 1),
            slot(Vec3::ZERO, h, 2),
            slot(Vec3::ZERO, h, 3),
        );
        assert!(a.x < 0.0 && (a.x - b.x).abs() < 1e-4 && a.z * b.z < 0.0);
        assert!(c.x < a.x);
    }
}
