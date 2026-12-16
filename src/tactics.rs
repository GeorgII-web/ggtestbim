//! Tactics of the other players (`rivals`), as pure rules: how much fighting power a body has (`power`,
//! `player_power`), whether a fight is worth it (`stance`: fight, duck into cover when hit in the open, or
//! avoid a fight it would lose or that brings nothing), whom to shoot first (`priority`), where band mates
//! go round the target one of them fights (`flank`: one shoots, the others surround it), and when a gang that
//! cannot get the player out of a building brings the building down on it (`demolish`, `clear_of`,
//! `wait_out`). Whether the player aims at a rival (`aimed_at`: it gets off the line of fire, `dodge`), and
//! when and where a band falls back to regroup (`regroup`, `rally_point`, `huddle`); a rival's role in its
//! team (`Role`: soldier, tank, medic, sniper, scout) and what it changes. In a fight a rival never stands in
//! the open: it holds a post of two places (`around` finds them), one hidden from its target and one next to
//! it that sees it; it waits hidden (`PEEK_HIDE`), steps out to fire a few shots (`PEEK_SHOTS`, at most
//! `PEEK_OUT` s after it took aim) and hides again; it holds the post `POST_MEMORY` s after it lost sight of
//! the target. Band mates keep `MATE_GAP` apart. A sniper fights from far (`SNIPER_FAR`, high places first:
//! `sniper_score`), backs away from a foe within `SNIPER_CLOSE` and fires its sidearm within `SNIPER_PISTOL`.

use bevy::prelude::*;

/// Bodies this near a rival count for its side or against it (m).
pub(crate) const NEAR: f32 = 35.0;
/// Seconds a rival stays angry at the player after the player hurt it or a band mate.
pub(crate) const ANGER: f32 = 60.0;
/// Seconds a rival remembers who hit it (it shoots that one first).
pub(crate) const PAYBACK: f32 = 12.0;
/// Seconds a rival hit in the open keeps running to cover before it looks for a spot to fire from again.
pub(crate) const DUCK_TIME: f32 = 2.5;
/// Seconds a rival that avoided a fight lies low where it hid once the foe is out of sight.
pub(crate) const LIE_LOW: f32 = 10.0;
/// Band mates surround the target from this far (m).
pub(crate) const FLANK: f32 = 14.0;
/// A squad that brings a building down waits this far (m) outside its walls, and counts a member clear of it
/// at half of that.
pub(crate) const DEMOLISH_CLEAR: f32 = 14.0;
/// Seconds the squad takes at most to clear out; then the charge goes off whoever is still inside.
pub(crate) const DEMOLISH_CLEAR_TIME: f32 = 10.0;
/// The charge's fuse (s) once the squad is out, and how long the squad keeps away after it went off.
pub(crate) const DEMOLISH_FUSE: f32 = 3.0;
pub(crate) const DEMOLISH_AWAY: f32 = 8.0;

/// The power ratio (own side to the other) a rival needs to take a fight: angry at the foe (only a hopeless
/// fight is avoided: it fights from cover and ducks when hit), for a prize (the foe carries artifacts), for
/// nothing.
const NEED_ANGRY: f32 = 0.15;
const NEED_PRIZE: f32 = 0.9;
const NEED_NOTHING: f32 = 1.3;

/// What a rival does about the foe it sees.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Stance {
    /// Fight it from cover (or moving, when there is none).
    Fight,
    /// Hit in the open: run into cover (else back), then fight again.
    Duck,
    /// Too weak, or nothing to gain: hide (a building, behind walls) and do not shoot unless it comes close.
    Avoid,
}

/// The fighting power of one body: its health share times its weapon's power (1 for the pistol), more with
/// artifacts to fire.
pub(crate) fn power(health: f32, weapon: f32, artifacts: u32) -> f32 {
    health.clamp(0.1, 1.0) * weapon.max(0.1) * (1.0 + 0.5 * artifacts.min(2) as f32)
}

/// The player's power: a strong one (2 pistols' worth), more with each weapon carried beyond the first, by
/// its health share; in god mode no fight with it is worth it.
pub(crate) fn player_power(health: f32, weapons: usize, god: bool) -> f32 {
    if god {
        return 100.0;
    }
    (2.0 + 0.5 * weapons.saturating_sub(1).min(4) as f32) * health.clamp(0.1, 1.0)
}

/// A weapon's power against the pistol: damage per shot over the gap between shots.
pub(crate) fn weapon_power(damage: f32, gap: f32) -> f32 {
    (damage / gap.max(0.05)).clamp(0.3, 6.0)
}

/// What to do about a foe in sight: `mine` is the power of its side near it (itself included), `theirs` the
/// power of the foes near it; angry (at the player, or the foe hit it) it takes worse odds, for a prize
/// somewhat worse, for nothing only good ones. A smart one weighs the odds fully, a dumb one less (it fights
/// more often). Hit in the open it ducks.
pub(crate) fn stance(
    mine: f32,
    theirs: f32,
    angry: bool,
    prize: bool,
    smart: f32,
    hit: bool,
    in_cover: bool,
) -> Stance {
    let need = if angry {
        NEED_ANGRY
    } else if prize {
        NEED_PRIZE
    } else {
        NEED_NOTHING
    } * (0.4 + 0.6 * smart.clamp(0.0, 1.0));
    if mine < theirs * need {
        Stance::Avoid
    } else if hit && !in_cover {
        Stance::Duck
    } else {
        Stance::Fight
    }
}

/// What a target in sight is worth (lower first, m): its distance less bonuses: what hit it last, the
/// player when angry at it (a plain enemy minds its own business and takes others first), one carrying
/// artifacts (a prize), one close by.
pub(crate) fn priority(
    distance: f32,
    player: bool,
    angry: bool,
    payback: bool,
    prize: bool,
) -> f32 {
    let mut v = distance;
    if payback {
        v -= 15.0;
    }
    if player {
        v -= if angry { 12.0 } else { -6.0 };
    }
    if prize {
        v -= 5.0;
    }
    if distance < 15.0 {
        v -= 15.0;
    }
    v
}

/// Where band member `index` of `count` goes round `target` that a band mate fights: the first one (the
/// leader) fights from where it is, the others spread to both sides of the band's line to the target,
/// `FLANK` m from it, so it is caught from several sides.
pub(crate) fn flank(target: Vec3, band_at: Vec3, index: usize, count: usize) -> Option<Vec3> {
    if index == 0 || count < 2 {
        return None;
    }
    let to_band = Vec3::new(band_at.x - target.x, 0.0, band_at.z - target.z).normalize_or(Vec3::X);
    let base = to_band.z.atan2(to_band.x);
    // 1: +55°, 2: -55°, 3: +110°, 4: -110°, 5: +165° ...
    let step = index.div_ceil(2) as f32 * 55f32.to_radians();
    let a = base + if index % 2 == 1 { step } else { -step };
    Some(target + Vec3::new(a.cos(), 0.0, a.sin()) * FLANK)
}

/// Whether a squad gives up storming the building the player holds out in and brings it down: it laid
/// siege for `after` s at least, is a gang of `least` members or more, and its last demolition is over
/// (`gap_left` s to wait).
pub(crate) fn demolish(
    siege_for: f32,
    after: f32,
    members: usize,
    least: usize,
    gap_left: f32,
) -> bool {
    siege_for >= after && members >= least.max(2) && gap_left <= 0.0
}

/// Whether `p` is at least `margin` m outside the ground plan from `min` to `max`.
pub(crate) fn clear_of(min: Vec3, max: Vec3, p: Vec3, margin: f32) -> bool {
    p.x < min.x - margin || p.x > max.x + margin || p.z < min.z - margin || p.z > max.z + margin
}

/// Where a member waits while the building from `min` to `max` comes down: straight out from its middle
/// through the member's place `from`, `margin` m beyond its walls (at the member's height).
pub(crate) fn wait_out(min: Vec3, max: Vec3, from: Vec3, margin: f32) -> Vec3 {
    let mid = (min + max) / 2.0;
    let half = (max - min) / 2.0;
    let dir = Vec3::new(from.x - mid.x, 0.0, from.z - mid.z).normalize_or(Vec3::X);
    // How far the ray from the middle runs inside the plan.
    let inside = (half.x / dir.x.abs().max(1e-4)).min(half.z / dir.z.abs().max(1e-4));
    let p = mid + dir * (inside + margin);
    Vec3::new(p.x, from.y, p.z)
}

/// Seconds the player's aim rests on a rival before it notices (a dumb one takes up to 1.6 × as long), and
/// before it minds being aimed at again after it got off the line of fire.
pub(crate) const AIM_NOTICE: (f32, f32) = (0.2, 0.5);
pub(crate) const DODGE_COOL: f32 = 1.8;
/// Seconds a rival aimed at in cover stays down behind it before it comes up to fire again.
pub(crate) const HUNKER: f32 = 1.4;
/// A band regroups when a mate falls this near (m) or its mean health share falls below `REGROUP_HP`: it falls
/// back `REGROUP_BACK` m away from the threat for `REGROUP_TIME` s, at most once in `REGROUP_COOL` s.
pub(crate) const FALL_NEAR: f32 = 35.0;
pub(crate) const REGROUP_HP: f32 = 0.45;
pub(crate) const REGROUP_BACK: f32 = 14.0;
pub(crate) const REGROUP_TIME: f32 = 8.0;
pub(crate) const REGROUP_COOL: f32 = 25.0;

/// Whether the player's aim from `eye` along `forward` (a unit vector) points at a body centred at `body`:
/// within a body's width of the line of aim (wider far off, where a hand's sway moves the aim more), in front.
pub(crate) fn aimed_at(eye: Vec3, forward: Vec3, body: Vec3, size: f32) -> bool {
    let to = body - eye;
    let along = to.dot(forward);
    if along < 1.0 {
        return false;
    }
    let off = (to - forward * along).length();
    off < (0.8 + along * 0.025) * size.clamp(0.5, 3.0)
}

/// A rival's part in its team, rolled at birth (`Role::roll`): its health, speed, aim and fighting power
/// against a soldier's, the weapons it is born with (`Role::weapons`) and how it fights (`rivals::think`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    /// The plain fighter: a rifle, a shotgun, a burst rifle, an smg or a pistol.
    Soldier,
    /// Takes the hits: twice the health, slow, a heavy weapon; never ducks when hit in the open, does not
    /// run from the player's aim (it gets down only behind cover), counts more in the odds.
    Tank,
    /// Heals the hurt of its side near it (`MEDIC_RATE`, within `MEDIC_REACH`), goes to the hurt within
    /// `MEDIC_CALL` when no foe is close, heals itself sooner; light weapons, a white cross.
    Medic,
    /// Long weapons and a good aim; fights from cover far off (`SNIPER_FAR`, high up first), backs away out of
    /// sight from a foe within `SNIPER_CLOSE`, and fires its sidearm at one within `SNIPER_PISTOL`.
    Sniper,
    /// Fast and light: an smg or a revolver, notices the aim sooner and side-steps farther.
    Scout,
}

/// Medics heal this much health a second, the hurt within this reach (m); go to the hurt below
/// `MEDIC_HURT` of their health within `MEDIC_CALL` m; a sniper backs away from foes within `SNIPER_CLOSE` m,
/// fires its sidearm at those within `SNIPER_PISTOL` m, looks for cover up to `SNIPER_REACH` m away and at
/// least `SNIPER_FAR` m from its target, a metre higher worth `SNIPER_HIGH` m nearer.
pub(crate) const MEDIC_RATE: f32 = 9.0;
pub(crate) const MEDIC_REACH: f32 = 10.0;
pub(crate) const MEDIC_HURT: f32 = 0.7;
pub(crate) const MEDIC_CALL: f32 = 35.0;
pub(crate) const SNIPER_CLOSE: f32 = 20.0;
pub(crate) const SNIPER_PISTOL: f32 = 15.0;
pub(crate) const SNIPER_REACH: f32 = 45.0;
pub(crate) const SNIPER_FAR: f32 = 35.0;
pub(crate) const SNIPER_HIGH: f32 = 1.5;

/// Seconds hidden between two peeks (times `1.3 - 0.5 × smartness`), the shots of one peek, and how long a
/// peek lasts at most after it took aim (s).
pub(crate) const PEEK_HIDE: (f32, f32) = (1.2, 3.0);
pub(crate) const PEEK_SHOTS: (u32, u32) = (1, 3);
pub(crate) const PEEK_OUT: f32 = 1.6;
/// Seconds a rival holds its post after it lost sight of its target.
pub(crate) const POST_MEMORY: f32 = 10.0;
/// Band mates stay this far apart (m): no two take cover places closer than this.
pub(crate) const MATE_GAP: f32 = 4.0;
/// The rings round a place where `around` looks (m), and the ways on each.
const PEEK_RINGS: [f32; 3] = [0.9, 1.7, 2.6];
const PEEK_WAYS: usize = 12;

/// The nearest place round `center` that `place` takes (it gets a ring point and gives the place there, or
/// None): ring by ring outward, so a post's two places stay a step or two apart.
pub(crate) fn around(center: Vec3, mut place: impl FnMut(Vec3) -> Option<Vec3>) -> Option<Vec3> {
    PEEK_RINGS.iter().find_map(|&r| {
        (0..PEEK_WAYS).find_map(|k| {
            let a = k as f32 * std::f32::consts::TAU / PEEK_WAYS as f32;
            place(center + Vec3::new(a.cos(), 0.0, a.sin()) * r)
        })
    })
}

/// How good a place is for a sniper to fight from (lower is better): None nearer than `SNIPER_FAR` to its
/// target; else how far it has to go, less `SNIPER_HIGH` per metre it stands above the target.
pub(crate) fn sniper_score(to_place: f32, to_target: f32, above: f32) -> Option<f32> {
    (to_target >= SNIPER_FAR).then(|| to_place - SNIPER_HIGH * above.max(0.0))
}

/// Whether a sniper fires its sidearm at a foe this far (m) instead of its long weapon.
pub(crate) fn sniper_pistol(distance: f32) -> bool {
    distance < SNIPER_PISTOL
}

impl Role {
    pub(crate) const ALL: [Role; 5] = [
        Role::Soldier,
        Role::Tank,
        Role::Medic,
        Role::Sniper,
        Role::Scout,
    ];

    /// The role by a roll 0..1: soldier 35 %, scout 20 %, tank, medic and sniper 15 % each.
    pub(crate) fn roll(u: f32) -> Role {
        match u {
            u if u < 0.35 => Role::Soldier,
            u if u < 0.55 => Role::Scout,
            u if u < 0.70 => Role::Tank,
            u if u < 0.85 => Role::Medic,
            _ => Role::Sniper,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Role::Soldier => "soldier",
            Role::Tank => "tank",
            Role::Medic => "medic",
            Role::Sniper => "sniper",
            Role::Scout => "scout",
        }
    }

    /// Factors on health, speed and aim (on top of its own rolls), and on its power in the odds.
    pub(crate) fn health(self) -> f32 {
        match self {
            Role::Tank => 2.0,
            Role::Medic => 0.9,
            Role::Sniper => 0.8,
            Role::Scout => 0.85,
            Role::Soldier => 1.0,
        }
    }
    pub(crate) fn speed(self) -> f32 {
        match self {
            Role::Tank => 0.8,
            Role::Scout => 1.25,
            _ => 1.0,
        }
    }
    pub(crate) fn aim(self) -> f32 {
        match self {
            Role::Sniper => 1.5,
            Role::Tank => 0.9,
            Role::Medic => 0.85,
            _ => 1.0,
        }
    }
    pub(crate) fn power(self) -> f32 {
        match self {
            Role::Tank => 1.6,
            Role::Medic => 0.8,
            _ => 1.0,
        }
    }

    /// The weapons (preset names) it may be born with; the pistol means the other players' own weapon.
    pub(crate) fn weapons(self) -> &'static [&'static str] {
        match self {
            Role::Soldier => &["rifle", "shotgun", "burst rifle", "smg", "pistol"],
            Role::Tank => &["minigun", "shotgun", "flamethrower", "grenade launcher"],
            Role::Medic => &["smg", "pistol", "revolver"],
            Role::Sniper => &["sniper", "rifle", "railgun", "crossbow"],
            Role::Scout => &["smg", "revolver", "burst rifle", "nailgun"],
        }
    }

    /// What it does about the foe instead of the stance the odds give: a tank fights on when hit in the open.
    pub(crate) fn stance(self, s: Stance) -> Stance {
        match (self, s) {
            (Role::Tank, Stance::Duck) => Stance::Fight,
            _ => s,
        }
    }
}

/// A rival's own health factor (its role's times a roll 0..1 from 0.75 to 1.3).
pub(crate) fn health_roll(role: Role, u: f32) -> f32 {
    role.health() * (0.75 + 0.55 * u.clamp(0.0, 1.0))
}

/// Whether a rival wants an ammo box: its own weapon has less than a magazine left in reserve, or none.
pub(crate) fn wants_ammo(armed: bool, reserve: u32, magazine: u32) -> bool {
    armed && reserve < magazine
}

/// Where a rival aimed at in the open runs when no cover is near: off the line of aim to one side, `dist` m,
/// a little back from the shooter at `eye`.
pub(crate) fn dodge(pos: Vec3, eye: Vec3, left: bool, dist: f32) -> Vec3 {
    let away = Vec3::new(pos.x - eye.x, 0.0, pos.z - eye.z).normalize_or(Vec3::X);
    let aside = Vec3::new(-away.z, 0.0, away.x) * if left { 1.0 } else { -1.0 };
    pos + aside * dist + away * dist * 0.3
}

/// Whether a band falls back to regroup: a mate fell near it, or its members' mean health share is low.
pub(crate) fn regroup(mean_health: f32, mate_fell: bool) -> bool {
    mate_fell || mean_health < REGROUP_HP
}

/// Where a band at `band_at` regroups: `back` m further away from the threat.
pub(crate) fn rally_point(band_at: Vec3, threat: Vec3, back: f32) -> Vec3 {
    let away = Vec3::new(band_at.x - threat.x, 0.0, band_at.z - threat.z).normalize_or(Vec3::X);
    band_at + away * back
}

/// Member `index`'s place at the rally point `at`: the first right there, the others on rings round it
/// (six to a ring, 1.8 m apart), so they gather close without standing in each other.
pub(crate) fn huddle(at: Vec3, index: usize) -> Vec3 {
    if index == 0 {
        return at;
    }
    let ring = (index - 1) / 6 + 1;
    let a = ((index - 1) % 6) as f32 * std::f32::consts::TAU / 6.0 + ring as f32 * 0.5;
    at + Vec3::new(a.cos(), 0.0, a.sin()) * 1.8 * ring as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A post's places: the nearest ring point that passes, inner rings first; none when nothing passes.
    #[test]
    fn posts_are_found_round_a_place() {
        let c = Vec3::new(10.0, 0.0, 5.0);
        // Behind a wall along x = 11.5: only places east of it pass.
        let east = around(c, |p| (p.x > 11.5).then_some(p)).unwrap();
        assert!(east.x > 11.5 && east.distance(c) < 2.0, "{east}");
        let far = around(c, |p| (p.distance(c) > 2.0 && p.z > 6.0).then_some(p)).unwrap();
        assert!((far.distance(c) - 2.6).abs() < 1e-4, "{far}");
        assert!(around(c, |_| None).is_none());
    }

    /// A sniper fights only from far, high places first; up close it draws the sidearm.
    #[test]
    fn snipers_keep_far_and_go_high() {
        assert!(sniper_score(5.0, 20.0, 0.0).is_none());
        let low = sniper_score(10.0, 50.0, 0.0).unwrap();
        let high = sniper_score(14.0, 50.0, 12.0).unwrap();
        assert!(high < low, "{high} {low}");
        assert!(sniper_pistol(8.0) && !sniper_pistol(30.0));
        const { assert!(SNIPER_PISTOL < SNIPER_CLOSE && SNIPER_CLOSE < SNIPER_FAR) };
    }

    /// The crosshair on a body or just beside it counts, wider far off; behind the player or a few metres
    /// beside the line does not.
    #[test]
    fn aim_is_noticed() {
        let eye = Vec3::new(0.0, 1.6, 0.0);
        let fwd = Vec3::NEG_Z;
        assert!(aimed_at(eye, fwd, Vec3::new(0.0, 1.0, -20.0), 1.0));
        assert!(aimed_at(eye, fwd, Vec3::new(0.9, 1.2, -20.0), 1.0));
        assert!(!aimed_at(eye, fwd, Vec3::new(3.0, 1.2, -20.0), 1.0));
        assert!(aimed_at(eye, fwd, Vec3::new(1.8, 1.2, -50.0), 1.0));
        assert!(!aimed_at(eye, fwd, Vec3::new(0.0, 1.2, 20.0), 1.0));
        // A giant is easier to aim at.
        assert!(aimed_at(eye, fwd, Vec3::new(2.5, 1.2, -20.0), 2.5));
    }

    /// A dodge leaves the line of aim sideways and a bit back; the two sides mirror.
    #[test]
    fn dodges_leave_the_line() {
        let eye = Vec3::ZERO;
        let pos = Vec3::new(0.0, 0.0, -20.0);
        let l = dodge(pos, eye, true, 5.0);
        let r = dodge(pos, eye, false, 5.0);
        assert!((l.x.abs() - 5.0).abs() < 0.01 && (r.x + l.x).abs() < 0.01);
        assert!(l.z < pos.z && r.z < pos.z);
    }

    /// Every role comes up by its share; a tank has the most health and is slow, a scout is fast, a sniper
    /// aims best; rolled health stays within its role's range; a tank does not duck; ammo is wanted only for
    /// an own weapon running low.
    #[test]
    fn roles_differ() {
        let mut n = [0usize; 5];
        for i in 0..1000 {
            let r = Role::roll(i as f32 / 1000.0);
            n[Role::ALL.iter().position(|x| *x == r).unwrap()] += 1;
        }
        assert_eq!(n, [350, 150, 150, 150, 200]);
        assert!(Role::ALL.iter().all(|r| r.health() <= Role::Tank.health()));
        assert!(Role::Tank.speed() < 1.0 && Role::Scout.speed() > 1.0);
        assert!(Role::ALL.iter().all(|r| r.aim() <= Role::Sniper.aim()));
        assert!(Role::ALL.iter().all(|r| !r.weapons().is_empty()));
        assert!((health_roll(Role::Tank, 0.0) - 1.5).abs() < 1e-4);
        assert!((health_roll(Role::Soldier, 1.0) - 1.3).abs() < 1e-4);
        assert_eq!(Role::Tank.stance(Stance::Duck), Stance::Fight);
        assert_eq!(Role::Scout.stance(Stance::Duck), Stance::Duck);
        assert!(wants_ammo(true, 5, 30) && !wants_ammo(true, 60, 30) && !wants_ammo(false, 0, 15));
    }

    /// A band regroups after a loss or when worn down, behind itself as the threat sees it, gathered close.
    #[test]
    fn bands_regroup() {
        assert!(regroup(1.0, true));
        assert!(regroup(0.3, false));
        assert!(!regroup(0.8, false));
        let p = rally_point(Vec3::new(0.0, 0.0, -20.0), Vec3::ZERO, 14.0);
        assert!((p.z + 34.0).abs() < 0.01);
        let at = Vec3::new(5.0, 0.0, 5.0);
        assert_eq!(huddle(at, 0), at);
        let places: Vec<Vec3> = (0..10).map(|i| huddle(at, i)).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(a.distance(at) < 4.0);
            for b in &places[i + 1..] {
                assert!(a.distance(*b) > 1.0);
            }
        }
    }

    /// Three enemies with pistols are no match for a well armed player: they avoid it; angry they fight;
    /// against one pistol they fight; a dumb one fights worse odds than a smart one.
    #[test]
    fn weak_teams_avoid_fights() {
        let three = 3.0 * power(1.0, 1.0, 0);
        let armed = player_power(1.0, 5, false);
        assert_eq!(
            stance(three, armed, false, false, 1.0, false, false),
            Stance::Avoid
        );
        assert_eq!(
            stance(three, armed, true, false, 1.0, false, false),
            Stance::Fight
        );
        assert_eq!(
            stance(three, power(1.0, 1.0, 0), false, false, 1.0, false, false),
            Stance::Fight
        );
        let even = power(1.0, 1.0, 0);
        assert_eq!(
            stance(even, even, false, false, 1.0, false, false),
            Stance::Avoid
        );
        assert_eq!(
            stance(even, even, false, false, 0.2, false, false),
            Stance::Fight
        );
        assert_eq!(
            stance(even, even, false, true, 1.0, false, false),
            Stance::Fight,
            "a prize is worth an even fight"
        );
        assert_eq!(
            stance(
                even,
                player_power(1.0, 1, true),
                true,
                true,
                0.0,
                false,
                false
            ),
            Stance::Avoid,
            "god mode"
        );
    }

    /// Hit in the open it ducks; hit in cover it keeps fighting.
    #[test]
    fn hit_in_the_open_ducks() {
        assert_eq!(
            stance(5.0, 1.0, false, false, 1.0, true, false),
            Stance::Duck
        );
        assert_eq!(
            stance(5.0, 1.0, false, false, 1.0, true, true),
            Stance::Fight
        );
    }

    /// A plain enemy takes a creature at the same distance before the player, an angry one the player
    /// first; payback and close ones come first.
    #[test]
    fn priorities() {
        let creature = priority(30.0, false, false, false, false);
        assert!(priority(30.0, true, false, false, false) > creature);
        assert!(priority(30.0, true, true, false, false) < creature);
        assert!(priority(40.0, false, false, true, false) < creature);
        assert!(priority(10.0, true, false, false, false) < creature);
        assert!(priority(30.0, false, false, false, true) < creature);
    }

    /// The leader fights where it is; the others spread to both sides, at `FLANK` m.
    #[test]
    fn band_surrounds() {
        let t = Vec3::ZERO;
        let band = Vec3::new(30.0, 0.0, 0.0);
        assert_eq!(flank(t, band, 0, 3), None);
        assert_eq!(flank(t, band, 1, 1), None);
        let a = flank(t, band, 1, 3).unwrap();
        let b = flank(t, band, 2, 3).unwrap();
        assert!((a.length() - FLANK).abs() < 1e-3);
        assert!(a.z > 5.0 && b.z < -5.0, "{a} {b}");
        let c = flank(t, band, 3, 4).unwrap();
        assert!(c.x < a.x, "farther round: {c}");
    }

    /// A big enough gang that laid siege long enough brings the building down, not more often than its gap
    /// allows; its members wait outside the walls.
    #[test]
    fn gangs_bring_buildings_down() {
        assert!(demolish(16.0, 15.0, 3, 3, 0.0));
        assert!(!demolish(10.0, 15.0, 3, 3, 0.0), "not yet");
        assert!(!demolish(16.0, 15.0, 2, 3, 0.0), "too few");
        assert!(!demolish(16.0, 15.0, 1, 0, 0.0), "never alone");
        assert!(!demolish(16.0, 15.0, 4, 3, 30.0), "too soon after the last");
        let (min, max) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(20.0, 30.0, 10.0));
        assert!(!clear_of(min, max, Vec3::new(10.0, 0.0, 5.0), 7.0));
        assert!(!clear_of(min, max, Vec3::new(24.0, 0.0, 5.0), 7.0));
        assert!(clear_of(min, max, Vec3::new(28.0, 0.0, 5.0), 7.0));
        let p = wait_out(min, max, Vec3::new(15.0, 4.0, 5.0), DEMOLISH_CLEAR);
        assert!(
            (p - Vec3::new(20.0 + DEMOLISH_CLEAR, 4.0, 5.0)).length() < 1e-3,
            "{p}"
        );
        let q = wait_out(min, max, Vec3::new(10.0, 0.0, -3.0), DEMOLISH_CLEAR);
        assert!(
            (q - Vec3::new(10.0, 0.0, -DEMOLISH_CLEAR)).length() < 1e-3,
            "{q}"
        );
        assert!(clear_of(min, max, q, DEMOLISH_CLEAR / 2.0));
    }

    /// Weapon power against the pistol, players stronger with more weapons.
    #[test]
    fn powers() {
        assert!((weapon_power(1.0, 1.0) - 1.0).abs() < 1e-5);
        assert!(weapon_power(3.0, 0.5) > 5.0);
        assert!(player_power(1.0, 3, false) > player_power(1.0, 1, false));
        assert!(player_power(0.3, 3, false) < player_power(1.0, 3, false));
        assert!(power(1.0, 1.0, 2) > power(1.0, 1.0, 0));
    }
}
