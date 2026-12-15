//! Districts: the endless city is split into areas of several chunks (`area_at`: the nearest of jittered
//! sites, one per cell of `CELL` chunks times the setting, `Knob::Districts`; 0 makes one plain city, as does
//! a scripted run while the setting is the design's), each of a kind (`Area`): the plain city, downtown,
//! a forest, suburbs, a desert, a winter quarter, craters, an autumn quarter or hills. A kind changes what is
//! built there (`Mods`, factors on the player's building settings and the form: buildings, floors, towers,
//! holes, hills, trees and their size, plazas, ruins; `level::City::in_area`) and how its outdoors looks
//! (`Climate`: snow, sand, autumn leaves, ash or lush green, mixed into the ground, paving, stairs, stone, roofs
//! and crowns, `Climate::tint`; indoors stays as it is). The areas follow the world (`Level::area_seed`, new
//! on N). The watch tells the player entering one (`tell_area`: "You enter the desert: sand, low houses and
//! wide craters."), once a minute at most per kind.

use bevy::prelude::*;

use crate::level::{Level, Rng};
use crate::player::Player;
use crate::watch::News;

pub struct DistrictsPlugin;

impl Plugin for DistrictsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, tell_area.after(crate::player::PlayerSet));
    }
}

/// The side of a district's cell in chunks as designed (4 chunks: 240 m).
const CELL: f32 = 4.0;

/// The look of an area's outdoors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Climate {
    #[default]
    Normal,
    Snow,
    Sand,
    Autumn,
    Ash,
    Lush,
}

/// What an area's outdoor surfaces are mixed with: the colour, and the share of it per material kind.
pub(crate) struct Tint {
    pub(crate) color: [f32; 3],
    pub(crate) streets: f32,
    pub(crate) paving: f32,
    pub(crate) grass: f32,
    pub(crate) stairs: f32,
    pub(crate) stone: f32,
    /// Roofs, terraces and slabs seen from outside.
    pub(crate) floors: f32,
    /// The crowns' own colour and its share.
    pub(crate) leaves: ([f32; 3], f32),
}

impl Climate {
    /// Every climate that is not the normal one, in order (`index`).
    pub(crate) const OTHERS: [Climate; 5] = [
        Climate::Snow,
        Climate::Sand,
        Climate::Autumn,
        Climate::Ash,
        Climate::Lush,
    ];

    /// Its place in `OTHERS` (None: the normal one).
    pub(crate) fn index(self) -> Option<usize> {
        Climate::OTHERS.iter().position(|c| *c == self)
    }

    /// How it tints the outdoors.
    pub(crate) fn tint(self) -> Tint {
        let t = |color, streets, paving, grass, stairs, stone, floors, leaves| Tint {
            color,
            streets,
            paving,
            grass,
            stairs,
            stone,
            floors,
            leaves,
        };
        match self {
            Climate::Normal => t([1.0; 3], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, ([1.0; 3], 0.0)),
            Climate::Snow => t(
                [0.93, 0.95, 0.98],
                0.55,
                0.7,
                0.92,
                0.55,
                0.55,
                0.8,
                ([0.88, 0.93, 0.95], 0.65),
            ),
            Climate::Sand => t(
                [0.86, 0.74, 0.5],
                0.45,
                0.55,
                0.9,
                0.4,
                0.45,
                0.35,
                ([0.6, 0.58, 0.3], 0.7),
            ),
            Climate::Autumn => t(
                [0.62, 0.5, 0.24],
                0.0,
                0.15,
                0.6,
                0.0,
                0.1,
                0.0,
                ([0.92, 0.42, 0.1], 0.85),
            ),
            Climate::Ash => t(
                [0.33, 0.31, 0.29],
                0.35,
                0.5,
                0.85,
                0.3,
                0.4,
                0.3,
                ([0.27, 0.24, 0.2], 0.85),
            ),
            Climate::Lush => t(
                [0.16, 0.4, 0.12],
                0.0,
                0.0,
                0.5,
                0.0,
                0.15,
                0.0,
                ([0.08, 0.36, 0.1], 0.5),
            ),
        }
    }
}

/// The kind of a district.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(crate) enum Area {
    #[default]
    City,
    Downtown,
    Forest,
    Suburbs,
    Desert,
    Winter,
    Craters,
    Autumn,
    Hills,
}

/// What a district changes of the building settings and the form: factors on the share of buildings, the
/// floors, the towers, the holes (pits), the hills, the trees per park and their size, the plazas' weight,
/// the weight of ruins among the styles (a share of all the weights) and the most holes a chunk has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mods {
    pub(crate) density: f32,
    pub(crate) height: f32,
    pub(crate) towers: f32,
    pub(crate) pits: f32,
    pub(crate) hills: f32,
    pub(crate) trees: f32,
    pub(crate) tree_size: f32,
    pub(crate) plazas: f32,
    pub(crate) ruins: f32,
    /// The most holes (pits) a chunk has.
    pub(crate) most_pits: usize,
    /// The chunk theme it always builds (`level::generate`: 0 downtown, 1 hills, 2 parkland; None: any).
    pub(crate) theme: Option<u32>,
}

impl Mods {
    pub(crate) const NONE: Mods = Mods {
        density: 1.0,
        height: 1.0,
        towers: 1.0,
        pits: 1.0,
        hills: 1.0,
        trees: 1.0,
        tree_size: 1.0,
        plazas: 1.0,
        ruins: 0.0,
        most_pits: 1,
        theme: None,
    };
}

impl Area {
    pub(crate) const ALL: [Area; 9] = [
        Area::City,
        Area::Downtown,
        Area::Forest,
        Area::Suburbs,
        Area::Desert,
        Area::Winter,
        Area::Craters,
        Area::Autumn,
        Area::Hills,
    ];

    /// How often a district is of this kind (a weight).
    fn weight(self) -> f32 {
        match self {
            Area::City => 3.0,
            Area::Craters | Area::Autumn | Area::Hills => 1.5,
            _ => 2.0,
        }
    }

    /// Its id (a script's `area:desert`).
    pub(crate) fn id(self) -> &'static str {
        match self {
            Area::City => "city",
            Area::Downtown => "downtown",
            Area::Forest => "forest",
            Area::Suburbs => "suburbs",
            Area::Desert => "desert",
            Area::Winter => "winter",
            Area::Craters => "craters",
            Area::Autumn => "autumn",
            Area::Hills => "hills",
        }
    }

    /// Its name for the watch ("the desert").
    pub(crate) fn name(self) -> &'static str {
        match self {
            Area::City => "the city",
            Area::Downtown => "downtown",
            Area::Forest => "a forest",
            Area::Suburbs => "the suburbs",
            Area::Desert => "the desert",
            Area::Winter => "a winter quarter",
            Area::Craters => "the craters",
            Area::Autumn => "an autumn quarter",
            Area::Hills => "the hills",
        }
    }

    /// What it is like, in a few words.
    pub(crate) fn about(self) -> &'static str {
        match self {
            Area::City => "streets, houses and parks",
            Area::Downtown => "towers close together",
            Area::Forest => "big trees and few houses",
            Area::Suburbs => "low houses among small trees",
            Area::Desert => "sand, low houses and wide craters",
            Area::Winter => "snow on the ground, the roofs and the trees",
            Area::Craters => "holes in the ground and ruins under ash",
            Area::Autumn => "orange trees and fallen leaves",
            Area::Hills => "high terraces and stairs",
        }
    }

    /// How its outdoors looks.
    pub(crate) fn climate(self) -> Climate {
        match self {
            Area::Desert => Climate::Sand,
            Area::Winter => Climate::Snow,
            Area::Craters => Climate::Ash,
            Area::Autumn => Climate::Autumn,
            Area::Forest => Climate::Lush,
            _ => Climate::Normal,
        }
    }

    /// What it changes of what is built.
    pub(crate) fn mods(self) -> Mods {
        let m = Mods::NONE;
        match self {
            Area::City => m,
            Area::Downtown => Mods {
                density: 1.4,
                height: 1.4,
                towers: 2.0,
                pits: 0.5,
                trees: 0.6,
                plazas: 1.5,
                theme: Some(0),
                ..m
            },
            Area::Forest => Mods {
                density: 0.3,
                height: 0.7,
                towers: 0.0,
                pits: 0.6,
                trees: 3.0,
                tree_size: 1.7,
                plazas: 0.15,
                theme: Some(2),
                ..m
            },
            Area::Suburbs => Mods {
                density: 1.8,
                height: 0.45,
                towers: 0.0,
                pits: 0.6,
                trees: 2.0,
                tree_size: 0.65,
                plazas: 0.5,
                theme: Some(2),
                ..m
            },
            Area::Desert => Mods {
                density: 0.6,
                height: 0.6,
                towers: 0.2,
                pits: 1.6,
                hills: 1.6,
                trees: 0.15,
                tree_size: 0.8,
                plazas: 3.0,
                most_pits: 2,
                ..m
            },
            Area::Winter => Mods {
                trees: 1.3,
                tree_size: 1.1,
                ..m
            },
            Area::Craters => Mods {
                density: 0.6,
                height: 0.8,
                towers: 0.3,
                pits: 5.0,
                hills: 0.5,
                trees: 0.3,
                tree_size: 0.8,
                ruins: 2.0,
                most_pits: 3,
                ..m
            },
            Area::Autumn => Mods {
                density: 0.7,
                height: 0.7,
                trees: 1.8,
                tree_size: 1.2,
                plazas: 0.7,
                ..m
            },
            Area::Hills => Mods {
                density: 0.7,
                hills: 1.6,
                trees: 1.2,
                theme: Some(1),
                ..m
            },
        }
    }
}

/// A seed for one cell of the districts' grid.
fn cell_seed(seed: u64, cell: IVec2) -> Rng {
    let mut r = Rng(seed ^ 0xD157_81C7);
    for v in [cell.x as u32 as u64, cell.y as u32 as u64] {
        r.0 ^= v.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        r.next();
    }
    r
}

/// The kind of district a chunk lies in: the nearest site of the cells around it (each cell of `CELL` chunks
/// times `size` has one at a random place and of a kind rolled by weight). A size of 0: the plain city.
pub(crate) fn area_at(seed: u64, chunk: IVec2, size: f32) -> Area {
    if size <= 0.0 {
        return Area::City;
    }
    let cell = (CELL * size).max(1.0);
    let p = chunk.as_vec2() + Vec2::splat(0.5);
    let home = (p / cell).floor().as_ivec2();
    let total: f32 = Area::ALL.iter().map(|a| a.weight()).sum();
    let mut best = (f32::MAX, Area::City);
    for dx in -1..=1 {
        for dz in -1..=1 {
            let c = home + IVec2::new(dx, dz);
            let mut r = cell_seed(seed, c);
            let site = (c.as_vec2() + Vec2::new(r.range(0.15, 0.85), r.range(0.15, 0.85))) * cell;
            let d = site.distance_squared(p);
            if d < best.0 {
                let mut roll = r.unit() * total;
                let mut kind = Area::City;
                for a in Area::ALL {
                    kind = a;
                    if roll < a.weight() {
                        break;
                    }
                    roll -= a.weight();
                }
                best = (d, kind);
            }
        }
    }
    best.1
}

/// Tells the player entering a district of another kind (not the one told last; a kind again only after a
/// minute).
fn tell_area(
    time: Res<Time>,
    level: Res<Level>,
    player: Single<&Player>,
    mut news: ResMut<News>,
    mut last: Local<Option<Area>>,
    mut told: Local<Vec<(Area, f32)>>,
) {
    let now = time.elapsed_secs();
    let area = level.area_at(player.feet());
    let Some(was) = *last else {
        *last = Some(area);
        return;
    };
    if area == was {
        return;
    }
    *last = Some(area);
    told.retain(|(_, at)| now - *at < 60.0);
    if told.iter().any(|(a, _)| *a == area) {
        return;
    }
    told.push((area, now));
    news.0.push(entering(area));
}

/// The watch's words on entering a district.
pub(crate) fn entering(area: Area) -> String {
    format!("You enter {}: {}.", area.name(), area.about())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Districts are regions of whole chunks: neighbours mostly share one, every kind turns up, the same
    /// seed gives the same map and another seed another; size 0 is the plain city.
    #[test]
    fn districts_are_regions() {
        let mut seen = std::collections::HashSet::new();
        let (mut same, mut pairs) = (0, 0);
        for x in -40..40 {
            for z in -40..40 {
                let a = area_at(5, IVec2::new(x, z), 1.0);
                seen.insert(a);
                pairs += 1;
                if a == area_at(5, IVec2::new(x + 1, z), 1.0) {
                    same += 1;
                }
                assert_eq!(area_at(5, IVec2::new(x, z), 0.0), Area::City);
            }
        }
        assert_eq!(seen.len(), Area::ALL.len(), "{seen:?}");
        assert!(same * 10 > pairs * 6, "{same} of {pairs} neighbours alike");
        let map = |seed: u64| -> Vec<Area> {
            (0..20)
                .map(|i| area_at(seed, IVec2::new(i * 3, -i), 1.0))
                .collect()
        };
        assert_eq!(map(9), map(9));
        assert_ne!(map(9), map(10));
        // Bigger districts: more neighbours alike.
        let alike = |size: f32| {
            (0..60)
                .filter(|x| {
                    area_at(3, IVec2::new(*x, 7), size) == area_at(3, IVec2::new(x + 1, 7), size)
                })
                .count()
        };
        assert!(alike(3.0) > alike(0.5), "{} {}", alike(3.0), alike(0.5));
    }

    /// Every climate but the normal one has a place among the others and tints something; the normal one
    /// tints nothing.
    #[test]
    fn climates_tint() {
        for c in Climate::OTHERS {
            let t = c.tint();
            assert!(c.index().is_some());
            assert!(t.grass > 0.0 && t.leaves.1 > 0.0, "{c:?}");
        }
        let n = Climate::Normal.tint();
        assert_eq!(Climate::Normal.index(), None);
        assert_eq!(n.grass + n.streets + n.floors + n.leaves.1, 0.0);
        assert_eq!(
            entering(Area::Desert),
            "You enter the desert: sand, low houses and wide craters."
        );
        for a in Area::ALL {
            assert!(!a.name().is_empty() && !a.about().is_empty());
        }
    }
}
