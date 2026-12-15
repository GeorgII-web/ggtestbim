//! Tactics of the other players (`rivals`), as pure rules: how much fighting power a body has (`power`,
//! `player_power`), whether a fight is worth it (`stance`: fight, duck into cover when hit in the open, or
//! avoid a fight it would lose or that brings nothing), whom to shoot first (`priority`), where band mates
//! go round the target one of them fights (`flank`: one shoots, the others surround it), and when a gang that
//! cannot get the player out of a building brings the building down on it (`demolish`, `clear_of`,
//! `wait_out`).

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

#[cfg(test)]
mod tests {
    use super::*;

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
