//! Teleports (`commands::Action::Teleport`, carried out by the watch on the player through `Player::place`):
//! where a `Place` puts the player, found in the loaded world on the moment of the wish (never per frame). The
//! point in view ("there"), the roof of the building in view or the one the player is in, the highest standing
//! place within `HIGHEST_RANGE`, the nearest street, the nearest pit's rim or floor, the nearest artifact, a
//! distance in a compass direction or up / down, home (the spawn point). The player always lands on a free
//! standing place where the body (by its size) overlaps no box (`stand_from`, `top_in`); in the air only with
//! flying on. The answer says where the player is ("You are on the roof, 42 m up.") or that nothing of the kind
//! is near ("There is no pit near you.").

use bevy::prelude::*;

use crate::level::{Aabb, Level, PITCH};
use crate::player::{SPAWN, hits};

/// Where a teleport goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// The point the player looks at.
    There,
    /// The roof of the building the player is in, else of the one in view.
    Roof,
    /// The highest standing place within `HIGHEST_RANGE`.
    Highest,
    /// Down to the nearest street.
    Street,
    /// The nearest pit: at its rim (false) or on its floor (true).
    Pit(bool),
    /// Next to the nearest artifact.
    Artifact,
    /// This far from where the player is (x east, y up, z south).
    Move(Vec3),
    /// Back to the spawn point.
    Home,
}

impl Place {
    /// The place by its word in an agent's answer ("roof", "highest", "street", "pit", "pit floor",
    /// "artifact", "home", "there").
    pub(crate) fn from_word(word: &str) -> Option<Place> {
        let w = word.trim().to_lowercase().replace(['_', '-'], " ");
        Some(match w.as_str() {
            "there" | "view" | "look" | "point" | "here" | "in view" => Place::There,
            "roof" | "rooftop" | "top" | "building" => Place::Roof,
            "highest" | "tower" | "highest tower" | "highest place" | "summit" | "peak" => {
                Place::Highest
            }
            "street" | "ground" | "road" | "down" => Place::Street,
            "pit" | "pit rim" | "rim" => Place::Pit(false),
            "pit floor" | "pit bottom" | "floor" | "bottom" => Place::Pit(true),
            "artifact" | "artifacts" => Place::Artifact,
            "home" | "start" | "spawn" | "back" => Place::Home,
            _ => return None,
        })
    }
}

/// How far the highest place is looked for, m.
pub(crate) const HIGHEST_RANGE: f32 = 300.0;
/// How far a point in view may be, m.
const VIEW_RANGE: f32 = 300.0;
/// How far a pit or an artifact is looked for, m.
const NEAR_RANGE: f32 = 300.0;

/// Where the player is when the wish is carried out: feet, eye, view direction, body (half width, height),
/// flying.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Here {
    pub(crate) feet: Vec3,
    pub(crate) eye: Vec3,
    pub(crate) view: Vec3,
    pub(crate) body: (f32, f32),
    pub(crate) fly: bool,
}

/// How far along the ray `o + t * dir` (0 < t < max) its ground plan first enters the rectangle `low`..`far`
/// (x, z), or None when it does not cross it.
fn plan_cross(o: Vec3, dir: Vec3, max: f32, low: Vec2, far: Vec2) -> Option<f32> {
    let rect = Aabb {
        min: Vec3::new(low.x, o.y - 1.0, low.y),
        max: Vec3::new(far.x, o.y + 1.0, far.y),
    };
    let flat = dir.with_y(0.0);
    let scale = flat.length();
    if scale < 1e-4 {
        return None;
    }
    crate::level::ray_box(o, flat / scale, max * scale, &rect).map(|(t, _)| t / scale)
}

/// The feet's place for a teleport and the words of where it is, or the answer why there is none.
pub(crate) fn target(
    level: &Level,
    place: Place,
    here: Here,
    artifacts: &[Vec3],
) -> Result<(Vec3, String), String> {
    let (r, h) = here.body;
    let fits = |p: Vec3| !hits(&level.near(p), p, r, h);
    match place {
        Place::There => {
            // A little off the eye: a ray right along the seam of two boxes (a street on a chunk's edge) sees
            // through.
            let eye = here.eye + Vec3::new(0.0123, 0.0, 0.0171);
            let hit = far_raycast(level, eye, here.view, VIEW_RANGE);
            let (point, up) = match hit {
                Some((t, n)) => (eye + here.view * t + n * (r + 0.3), n.y > 0.5),
                None => (eye + here.view * 100.0, false),
            };
            if !level.loaded(point) {
                return Err(TOO_FAR.into());
            }
            let air = point - Vec3::Y * (h * 0.5);
            let feet = if here.fly && !up && fits(air) {
                air
            } else {
                // Where the body does not fit (a narrow ledge, a low room), a little back toward the player.
                let back = Vec3::new(-here.view.x, 0.0, -here.view.z).normalize_or_zero();
                (0..12)
                    .find_map(|i| {
                        let p = point + back * i as f32;
                        stand_from(level, p.x, p.z, point.y + 0.5, r, h)
                    })
                    .ok_or_else(|| "There is no room to stand there.".to_string())?
            };
            Ok((feet, format!("You are there, {}.", height_words(feet.y))))
        }
        Place::Roof => {
            let all = level.buildings();
            let on = |p: Vec3, margin: f32| {
                all.iter().copied().find(|(c, far)| {
                    p.x >= c.x - margin
                        && p.x <= far.x + margin
                        && p.z >= c.z - margin
                        && p.z <= far.y + margin
                })
            };
            let hit = far_raycast(level, here.eye, here.view, VIEW_RANGE);
            let building = on(here.feet, 0.0)
                .or_else(|| hit.and_then(|(t, n)| on(here.eye + here.view * t - n * 0.2, 1.0)))
                .or_else(|| {
                    // The view passes over a low building or hits the terrace wall in front of it: the
                    // first building whose ground plan the line of sight crosses, up to what it hits.
                    let reach = hit.map_or(VIEW_RANGE, |(t, _)| t + 1.0);
                    all.iter()
                        .copied()
                        .filter_map(|(c, far)| {
                            plan_cross(here.eye, here.view, reach, c.xz(), far)
                                .map(|d| (d, (c, far)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, b)| b)
                });
            let Some((low, far)) = building else {
                return Err("There is no building in view.".into());
            };
            let rect = Aabb {
                min: Vec3::new(low.x, -200.0, low.z),
                max: Vec3::new(far.x, 2000.0, far.y),
            };
            let feet = top_in(level, &rect, r, h)
                .ok_or_else(|| "There is no room to stand on that roof.".to_string())?;
            Ok((
                feet,
                format!("You are on the roof, {}.", height_words(feet.y)),
            ))
        }
        Place::Highest => {
            let rect = Aabb {
                min: here.feet - Vec3::new(HIGHEST_RANGE, 1000.0, HIGHEST_RANGE),
                max: here.feet + Vec3::new(HIGHEST_RANGE, 2000.0, HIGHEST_RANGE),
            };
            let feet = top_in(level, &rect, r, h)
                .ok_or_else(|| "There is no place to stand near you.".to_string())?;
            Ok((
                feet,
                format!(
                    "You are on the highest place near you, {}.",
                    height_words(feet.y)
                ),
            ))
        }
        Place::Street => {
            let feet = street(level, here.feet, r, h)
                .ok_or_else(|| "There is no street near you.".to_string())?;
            Ok((
                feet,
                format!("You are on the street, {}.", height_words(feet.y)),
            ))
        }
        Place::Pit(floor) => {
            let flat = |b: &Aabb| ((b.min + b.max) / 2.0 - here.feet).with_y(0.0).length();
            let Some(pit) = level
                .pits()
                .into_iter()
                .filter(|b| flat(b) < NEAR_RANGE)
                .min_by(|a, b| flat(a).total_cmp(&flat(b)))
            else {
                return Err("There is no pit near you.".into());
            };
            let mid = (pit.min + pit.max) / 2.0;
            let depth = pit.max.y - pit.min.y;
            if floor {
                // The free place on the floor nearest to the middle (a pillar or a pool may stand there):
                // points a metre apart over the hole, nearest first.
                let mut points: Vec<Vec2> = Vec::new();
                let mut x = pit.min.x + r;
                while x <= pit.max.x - r {
                    let mut z = pit.min.z + r;
                    while z <= pit.max.z - r {
                        points.push(Vec2::new(x, z));
                        z += 1.0;
                    }
                    x += 1.0;
                }
                points.sort_by(|a, b| a.distance(mid.xz()).total_cmp(&b.distance(mid.xz())));
                let feet = points
                    .iter()
                    .find_map(|p| {
                        stand_from(level, p.x, p.y, pit.max.y, r, h)
                            .filter(|f| f.y < pit.max.y - 1.0)
                    })
                    .ok_or_else(|| "There is no room to stand on the pit's floor.".to_string())?;
                return Ok((
                    feet,
                    format!("You are on the floor of a pit, {}.", height_words(feet.y)),
                ));
            }
            // Outside one of its sides, the nearest first, on the street there.
            let off = r + 1.5;
            let mut sides = [
                Vec3::new(pit.min.x - off, 0.0, mid.z),
                Vec3::new(pit.max.x + off, 0.0, mid.z),
                Vec3::new(mid.x, 0.0, pit.min.z - off),
                Vec3::new(mid.x, 0.0, pit.max.z + off),
            ];
            sides.sort_by(|a, b| {
                (*a - here.feet)
                    .with_y(0.0)
                    .length()
                    .total_cmp(&(*b - here.feet).with_y(0.0).length())
            });
            let feet = sides
                .iter()
                .find_map(|s| {
                    stand_from(level, s.x, s.z, pit.max.y + 3.0, r, h)
                        .filter(|f| (f.y - pit.max.y).abs() < 3.0)
                })
                .ok_or_else(|| "There is no room at that pit's rim.".to_string())?;
            Ok((
                feet,
                format!("You are at the rim of a pit {} m deep.", depth.round()),
            ))
        }
        Place::Artifact => {
            let Some(a) = artifacts
                .iter()
                .copied()
                .filter(|a| a.distance(here.feet) < NEAR_RANGE)
                .min_by(|a, b| a.distance(here.feet).total_cmp(&b.distance(here.feet)))
            else {
                return Err("There is no artifact near you.".into());
            };
            // Two metres off it, on the side the player comes from, else round it.
            let from = (here.feet - a).with_y(0.0).normalize_or(Vec3::X);
            let feet = (0..8)
                .map(|i| Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * from)
                .find_map(|d| {
                    let p = a + d * (2.0 + r);
                    stand_from(level, p.x, p.z, a.y + 1.5, r, h).filter(|f| (f.y - a.y).abs() < 3.0)
                })
                .ok_or_else(|| "There is no room next to the nearest artifact.".to_string())?;
            Ok((
                feet,
                format!("You are next to an artifact, {}.", height_words(feet.y)),
            ))
        }
        Place::Move(off) => {
            let want = here.feet + off;
            if !level.loaded(want) {
                return Err(TOO_FAR.into());
            }
            if here.fly {
                let feet = free_above_in(level, want, r, h);
                return Ok((feet, format!("You are {}.", height_words(feet.y))));
            }
            // Walking: on the first place to stand from the wished height down (down: below the feet too).
            let top = if off.y < 0.0 {
                want.y
            } else {
                want.y.max(here.feet.y)
            };
            let lower = "There is nothing lower to stand on here.";
            let feet = match stand_from(level, want.x, want.z, top + 0.5, r, h) {
                Some(feet) => feet,
                // Nothing below the wished height: never into the void under the ground.
                None if off.y < -0.5 => return Err(lower.into()),
                None => free_above_in(level, want, r, h),
            };
            if off.y > 0.5 && feet.y < here.feet.y + 0.5 {
                return Err(
                    "There is nothing to stand on up there: say \"let me fly\" first, or \"take me to the roof\"."
                        .into(),
                );
            }
            if off.y < -0.5 && feet.y > here.feet.y - 0.5 {
                return Err(lower.into());
            }
            Ok((feet, format!("You are {}.", height_words(feet.y))))
        }
        Place::Home => {
            let feet = stand_from(level, SPAWN.x, SPAWN.z, SPAWN.y + 3.0, r, h)
                .or_else(|| street(level, SPAWN, r, h))
                .unwrap_or(SPAWN);
            Ok((feet, "You are back at the start.".into()))
        }
    }
}

/// The first box along a ray up to `max` m in the whole loaded world: `Level::raycast` looks only at the chunks
/// around its start, so a long ray is cast in steps of `RAY_STEP` m.
fn far_raycast(level: &Level, o: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
    let mut from = 0.0;
    while from < max {
        let len = RAY_STEP.min(max - from);
        if let Some((t, n)) = level.raycast(o + dir * from, dir, len) {
            return Some((from + t, n));
        }
        from += len;
    }
    None
}

/// The step of `far_raycast`, m: within the chunks `Level::raycast` looks at from any start.
const RAY_STEP: f32 = 50.0;

/// The answer for a place outside the loaded world.
const TOO_FAR: &str = "That is too far: the world is there only about 150 m around you.";

/// A height in words: "42 m up", "18 m down", "on the ground".
pub(crate) fn height_words(y: f32) -> String {
    let m = y.round();
    if m >= 1.0 {
        format!("{m:.0} m up")
    } else if m <= -1.0 {
        format!("{:.0} m down", -m)
    } else {
        "on the ground".into()
    }
}

/// The first place to stand going down from `top` over (x, z): the top of a box hit by a ray down where the
/// body fits; a top where it does not fit is passed through to the next one below.
pub(crate) fn stand_from(level: &Level, x: f32, z: f32, top: f32, r: f32, h: f32) -> Option<Vec3> {
    // A little off the place: a ray right along the seam of two boxes (a chunk's edge) sees through.
    let mut from = Vec3::new(x + 0.0123, top, z + 0.0171);
    for _ in 0..40 {
        let (t, n) = level.raycast(from, Vec3::NEG_Y, 3000.0)?;
        let p = from - Vec3::Y * t;
        if n.y > 0.5 {
            let feet = p + Vec3::Y * 0.01;
            if !hits(&level.near(feet), feet, r, h) {
                return Some(feet);
            }
        }
        from = p - Vec3::Y * 0.02;
    }
    None
}

/// The free place at or above `feet` in the loaded world (`player::free_above`).
fn free_above_in(level: &Level, feet: Vec3, r: f32, h: f32) -> Vec3 {
    crate::player::free_above(&level.near(feet), feet, r, h)
}

/// The nearest street's middle (streets run along x and z at multiples of `PITCH`), along it until the body
/// fits (a car may stand there).
fn street(level: &Level, at: Vec3, r: f32, h: f32) -> Option<Vec3> {
    let (sx, sz) = (
        (at.x / PITCH).round() * PITCH,
        (at.z / PITCH).round() * PITCH,
    );
    let (x, z, along) = if (at.x - sx).abs() < (at.z - sz).abs() {
        (sx, at.z, Vec3::Z)
    } else {
        (at.x, sz, Vec3::X)
    };
    [0.0, 3.0, -3.0, 6.0, -6.0, 9.0, -9.0, 12.0, -12.0]
        .iter()
        .find_map(|d| {
            let p = Vec3::new(x, 0.0, z) + along * *d;
            stand_from(level, p.x, p.z, 3.0, r, h).filter(|f| f.y.abs() < 2.5)
        })
}

/// The highest place in a region where the body stands: the top of a box at least the body wide, where the
/// body fits over its middle (or over a point of it nearest the region's middle); the highest such top.
fn top_in(level: &Level, region: &Aabb, r: f32, h: f32) -> Option<Vec3> {
    let mut boxes = Vec::new();
    level.boxes_touching(region, &mut boxes);
    boxes.retain(|b| {
        b.max.x - b.min.x >= 2.0 * r
            && b.max.z - b.min.z >= 2.0 * r
            && b.max.x > region.min.x
            && b.min.x < region.max.x
            && b.max.z > region.min.z
            && b.min.z < region.max.z
    });
    boxes.sort_by(|a, b| b.max.y.total_cmp(&a.max.y));
    boxes.iter().take(400).find_map(|b| {
        // Points of the top inside the region: its middle, then its corners pulled in by the body.
        let lo = Vec2::new(b.min.x.max(region.min.x) + r, b.min.z.max(region.min.z) + r);
        let hi = Vec2::new(b.max.x.min(region.max.x) - r, b.max.z.min(region.max.z) - r);
        if lo.x > hi.x || lo.y > hi.y {
            return None;
        }
        [
            (lo + hi) / 2.0,
            lo,
            hi,
            Vec2::new(lo.x, hi.y),
            Vec2::new(hi.x, lo.y),
        ]
        .iter()
        .map(|p| Vec3::new(p.x, b.max.y + 0.01, p.y))
        .find(|f| !hits(&level.near(*f), *f, r, h))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{City, test_world};
    use crate::tuning::{Knob, Tuning};

    /// A world of 5 × 5 chunks with many towers and pits.
    fn world(seed: u64) -> Level {
        let mut t = Tuning::default();
        t.set(Knob::Towers, 5.0);
        t.set(Knob::Pits, 5.0);
        test_world(seed, 2, &City::of(&t))
    }

    fn here(feet: Vec3, view: Vec3, size: f32) -> Here {
        let body = crate::player::body_of(size);
        Here {
            feet,
            eye: feet + Vec3::Y * body.1 * 0.9,
            view: view.normalize(),
            body,
            fly: false,
        }
    }

    /// The feet stand: the body overlaps no box and something is under the feet.
    fn stands(level: &Level, feet: Vec3, size: f32) -> bool {
        let (r, h) = crate::player::body_of(size);
        !hits(&level.near(feet), feet, r, h)
            && level
                .raycast(feet + Vec3::Y * 0.05, Vec3::NEG_Y, 0.2)
                .is_some()
    }

    /// Every teleport of a generated world lands on a free standing place, at every size: the highest place
    /// is higher than any roof the player can stand on, the street is about at 0, the pit's floor deep and its
    /// rim at the street, the roof of the building the player stands in is that building's top.
    #[test]
    fn teleports_land_on_free_places() {
        for seed in [3, 11, 29] {
            let level = world(seed);
            for size in [0.3, 1.0, 4.0] {
                let from = here(Vec3::new(1.0, 0.05, 1.0), Vec3::new(1.0, -0.2, 0.3), size);
                let what = format!("seed {seed}, size {size}");
                let (top, said) = target(&level, Place::Highest, from, &[]).expect(&what);
                assert!(stands(&level, top, size), "{what}: highest {top:?}");
                assert!(top.y > 20.0 && said.contains("m up"), "{what}: {said}");
                let (st, _) =
                    target(&level, Place::Street, here(top, Vec3::X, size), &[]).expect(&what);
                assert!(
                    stands(&level, st, size) && st.y.abs() < 1.0,
                    "{what}: street {st:?}"
                );
                let (floor, said) = target(&level, Place::Pit(true), from, &[]).expect(&what);
                assert!(
                    stands(&level, floor, size) && floor.y < -3.0,
                    "{what}: {said}"
                );
                let (rim, said) = target(&level, Place::Pit(false), from, &[]).expect(&what);
                assert!(
                    stands(&level, rim, size) && rim.y.abs() < 3.0,
                    "{what}: {said}"
                );
                // Every roof of the world: from inside the building, the top of its own block.
                for (low, far) in level.buildings().into_iter().take(6) {
                    let inside =
                        Vec3::new((low.x + far.x) / 2.0, low.y + 0.05, (low.z + far.y) / 2.0);
                    let (roof, said) =
                        target(&level, Place::Roof, here(inside, Vec3::NEG_Z, size), &[])
                            .expect(&what);
                    assert!(stands(&level, roof, size), "{what}: roof {roof:?}");
                    assert!(
                        roof.x >= low.x && roof.x <= far.x && roof.z >= low.z && roof.z <= far.y,
                        "{what}: {said}"
                    );
                    assert!(roof.y > low.y + 2.0 && roof.y <= top.y, "{what}: {said}");
                }
            }
        }
    }

    /// The roof of a building in view also when the line of sight passes over its top (looking a little up
    /// from beside a low building, the step6c smoke run's `tp-to ... view`): the first building it crosses.
    #[test]
    fn roof_of_a_building_seen_over_its_top() {
        let level = world(3);
        for (low, far) in level.buildings().into_iter().take(6) {
            let from = here(
                Vec3::new(low.x - 4.0, 200.0, low.z - 4.0),
                Vec3::new(1.0, 0.14, 1.0),
                1.0,
            );
            let (roof, said) = target(&level, Place::Roof, from, &[]).expect("a roof");
            assert!(stands(&level, roof, 1.0), "{said} {roof:?}");
            assert!(
                roof.x >= low.x && roof.x <= far.x && roof.z >= low.z && roof.z <= far.y,
                "{said} {roof:?} not on {low:?} {far:?}"
            );
        }
    }

    /// The point in view, a distance in a direction, an artifact and home stand free too; up without flying
    /// lands on what is below, with flying stays in the air; nothing of the kind is said so.
    #[test]
    fn teleports_by_view_distance_and_artifacts() {
        let level = world(5);
        let from = here(Vec3::new(1.0, 0.05, 1.0), Vec3::new(0.3, -0.3, -1.0), 1.0);
        let (there, said) = target(&level, Place::There, from, &[]).expect("there");
        assert!(stands(&level, there, 1.0), "{said} {there:?}");
        for off in [Vec3::new(0.0, 0.0, -100.0), Vec3::new(37.0, 0.0, 0.0)] {
            let (feet, said) = target(&level, Place::Move(off), from, &[]).expect("move");
            assert!(stands(&level, feet, 1.0), "{off}: {said} {feet:?}");
        }
        // Up without flying where nothing stands up there: said so, never "done" in place.
        let up = target(&level, Place::Move(Vec3::Y * 50.0), from, &[]);
        assert!(
            up.as_ref().is_err_and(|e| e.contains("let me fly")),
            "{up:?}"
        );
        // Down from a roof goes down.
        let (top, _) = target(&level, Place::Highest, from, &[]).expect("highest");
        let roof = here(top, Vec3::X, 1.0);
        let (down, said) =
            target(&level, Place::Move(Vec3::NEG_Y * 20.0), roof, &[]).expect("down");
        assert!(
            down.y < top.y - 5.0 && stands(&level, down, 1.0),
            "{said} {down:?} from {top:?}"
        );
        assert_eq!(
            target(&level, Place::Move(Vec3::NEG_Y * 20.0), from, &[]),
            Err("There is nothing lower to stand on here.".into())
        );
        // A building far off in view is hit (`Level::raycast` alone sees the chunks round its start).
        let eye = Vec3::new(-130.0, 150.0, -130.0);
        let far = level.buildings().into_iter().find_map(|(low, far)| {
            let mid = Vec3::new((low.x + far.x) / 2.0, 0.0, (low.z + far.y) / 2.0);
            (mid.distance(eye) > 200.0 && mid.distance(eye) < 290.0).then_some(mid)
        });
        let mid = far.expect("a far building");
        let hit = far_raycast(&level, eye, (mid - eye).normalize(), VIEW_RANGE);
        assert!(hit.is_some_and(|(t, _)| t > 150.0), "{hit:?}");
        let flying = Here { fly: true, ..from };
        let (up, said) = target(&level, Place::Move(Vec3::Y * 50.0), flying, &[]).expect("up");
        assert!(
            (up.y - 50.05).abs() < 0.1 && said == "You are 50 m up.",
            "{said} {up:?}"
        );
        assert_eq!(
            target(&level, Place::Move(Vec3::X * 900.0), from, &[]),
            Err(TOO_FAR.into())
        );
        assert_eq!(
            target(&level, Place::Artifact, from, &[]),
            Err("There is no artifact near you.".into())
        );
        let a = Vec3::new(1.0, 1.0, -40.0);
        let (next, _) = target(&level, Place::Artifact, from, &[a]).expect("artifact");
        assert!(
            stands(&level, next, 1.0) && next.distance(a) < 5.0,
            "{next:?}"
        );
        let (home, said) = target(&level, Place::Home, here(up, Vec3::X, 1.0), &[]).expect("home");
        assert!(
            stands(&level, home, 1.0) && home.xz().length() < 13.0,
            "{said} {home:?}"
        );
        let empty = crate::level::test_level(&[]);
        assert_eq!(
            target(&empty, Place::Pit(false), from, &[]),
            Err("There is no pit near you.".into())
        );
        assert_eq!(
            target(&empty, Place::Roof, from, &[]),
            Err("There is no building in view.".into())
        );
        assert_eq!(Place::from_word("Pit floor"), Some(Place::Pit(true)));
        assert_eq!(Place::from_word("highest_tower"), Some(Place::Highest));
        assert_eq!(height_words(-17.6), "18 m down");
    }
}
