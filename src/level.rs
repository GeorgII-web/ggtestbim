//! Procedural city on several levels: a street grid of blocks raised on terraces (stairs up from the street),
//! each block a building (rooms, doors, windows, stairs up to a walkable roof; a rectangular core, often
//! with wings that make an L, T, U or cross shape, sometimes a tower of 10-18 floors), an open plaza, a park
//! or a deep pit (stairs down along its walls, anomaly artifacts at the bottom).
//! Neighbouring buildings are joined over the street by covered corridors between upper floors or open
//! bridges between roofs, with stairs where the heights differ.
//! Everything is an axis-aligned box: the list is the collision world of the player, and the boxes of each
//! material are merged into one mesh with world-space UVs, so textures tile at a fixed size in meters.
//! The player's building settings (`City`, from `Tuning`: height, density, towers, pits and their depth,
//! passages, wings, hills) scale every chunk's theme; a change rebuilds the loaded world in place
//! (`rebuild_city`) and counts up `Level::epoch`, so the player, other players and artifacts start over there.
//! The city's form (`form::CityForm`, in `City`) gives each building a style (blocks, stepped, pyramid,
//! slender, stilts, bunker, ruin) and a roof (flat, tiers, spire, gable, open) by weight, and sizes its windows,
//! doors, footprint, floors and the parks' trees; a change rebuilds like the settings. The designed form rolls
//! nothing extra, so a seed still makes the old city. A park's trees differ (`TreeForm`: bushes, round crowns,
//! columns, layered pines, umbrellas, now and then a mega tree; sizes and kinds of leaves of their own, from
//! their own numbers, so the rest of the city stays as it was).
//! `paint_city` paints the shared materials (and their indoor copies) with the city's look (`look`) when it
//! changes, without rebuilding a chunk.
//! Faces inside a building or covered corridor get an indoor copy of their material that lets in only
//! `INDOOR_AMBIENT` of the sky's ambient light: rooms are lit by the sun through windows and doors.
//! The world is destructible: a chunk keeps its parts (box, material, terrain or not) and rooms, and collider
//! and meshes always come from them. `Level::carve` / `carve_ball` cut a region out (`carve`), the touched
//! materials' meshes are rebuilt (`REMESH_PER_FRAME` chunks a frame), and the support check (`settle`) lets
//! what lost its hold fall as bodies that land as rubble (a hard landing lays walls flat, so a tower
//! pancakes), and a building left on too little of its walls, or leaning past them, tips over the edge it
//! stands on (`Tip`) and lies on its side or breaks up where it meets the ground (a tall one grinds its foot
//! away and tips on); leaning on a building it crushes it and cracks in two there, the part above flying free
//! (`Free`) and folding over it, and a very tall one snaps in the middle by itself. A carve cuts the falling
//! bodies too: they break into pieces that fly apart, turning, and smash what they land on. `WorldCut` and
//! `Crumbled` tell the other modules.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

use crate::carve;
use crate::districts::Climate;
use crate::form::{Choice, CityForm, Roof, Style};
use crate::look::{self, Group, Natural};
use crate::player::Player;
use crate::textures::{self, Tex};
use crate::tuning::{Knob, Tuning};

pub struct LevelPlugin;

impl Plugin for LevelPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Level::new(world_seed()))
            .insert_resource(PropBoxes(Vec::new()))
            .insert_resource(TreeTrunks::default())
            .insert_resource(TreeLook::default())
            .add_message::<WorldCut>()
            .add_message::<Crumbled>()
            .add_systems(Startup, (setup_palette, initial_load).chain())
            .add_systems(
                Update,
                (
                    (rebuild_city, regenerate, stream_chunks, settle).chain(),
                    prop_boxes,
                    tree_trunks,
                    (haunt, tree_look).chain(),
                    paint_city,
                ),
            );
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

/// The loaded chunks: their parts, collision boxes and render entities; the bodies falling now. A chunk that
/// is unloaded and later needed again is generated anew with a fresh random seed (its damage is gone).
#[derive(Resource)]
pub struct Level {
    chunks: HashMap<IVec2, Chunk>,
    /// Rolls of what happens on a clock (clouds, haunted props); never a chunk's seed.
    pub(crate) rng: Rng,
    /// Rolls what a landing destroys (apart from `rng`, so damage does not change the chunks' seeds).
    bits: Rng,
    /// Groups of parts falling now (at most `BODY_CAP`).
    bodies: Vec<Body>,
    /// The boxes of the falling bodies where they are now (colliders, `near`), and each body's range of them
    /// with its speed.
    moving: Vec<Aabb>,
    falls: Vec<(std::ops::Range<usize>, Motion)>,
    /// Chunks whose support is checked in the next `settle`, with the regions cut there (collapse 2 looks
    /// only near them).
    unsettled: Vec<(IVec2, Vec<Aabb>)>,
    /// Chunks whose meshes are rebuilt, with a bit per material index.
    remesh: Vec<(IVec2, u32)>,
    /// Regions changed since `settle` last told the other modules (`WorldCut`).
    cuts: Vec<Aabb>,
    /// Landings since `settle` last told the other modules (`Crumbled`).
    crumbled: Vec<Crumbled>,
    /// Entities to despawn (props cut away, meshes of landed bodies).
    despawn: Vec<Entity>,
    /// How many carves were asked for (a scripted run's `carves`).
    pub(crate) carves: usize,
    /// How often a tipping body cracked in two, crushed a building it leaned on, and a blast broke a falling
    /// body (a scripted run's `cracks`, `crushes`, `blasted-bodies`).
    pub(crate) cracks: usize,
    pub(crate) crushes: usize,
    pub(crate) broken: usize,
    /// The chunks that were at `PART_CAP` when the carve began (all of a blast's cuts treat them alike).
    full: Vec<IVec2>,
    /// Counts up with every change of the parts, so falling bodies look again where they land.
    version: u64,
    /// Gravity of falling parts (m/s²) and the collapse setting, taken from the settings every frame.
    gravity: f32,
    collapse: u8,
    /// Cover spots of the chunks generated since the rivals last took them (cover, hiding places, roofs).
    pub(crate) rival_spots: Vec<Vec<Spot>>,
    /// Artifact places (pit bottoms) of the chunks generated since the artifacts module last took them.
    pub(crate) new_artifacts: Vec<Vec3>,
    /// The chunks generated since the loot module last took them, with their seeds.
    pub(crate) new_chunks: Vec<(IVec2, u64)>,
    /// The same chunks for the supplies module: chunk, seed, its spots (in buildings, at corners, on roofs)
    /// and its pit bottoms.
    pub(crate) new_supplies: Vec<(IVec2, u64, Vec<Spot>, Vec<Vec3>)>,
    /// The building settings chunks are generated with.
    city: City,
    /// Counts the in-place rebuilds after a building setting changed.
    pub(crate) epoch: u32,
    /// Counts the worlds: N and every rebuild (of the settings or "rebuild the city") make a new one, and what
    /// still waits to happen to the old one (blasts, bombs, debris) is dropped.
    pub(crate) world: u32,
    /// The player asked for the city rebuilt as it is set ("rebuild the city"): the next `rebuild_city`
    /// generates the loaded world anew, the damage gone.
    pub(crate) repair: bool,
    /// The world seed: with the chunk, the epoch and the chunk's visits it makes each chunk's seed
    /// (`chunk_seed`), so the world does not depend on what else drew from `rng` and when.
    seed: u64,
    /// How often each chunk was generated in this world so far (a revisited area is new).
    visits: HashMap<IVec2, u32>,
    /// Where the player starts in this world and comes back to (`home`): a random street crossing, new on N;
    /// `player::SPAWN` in a scripted run.
    pub(crate) home: Vec3,
    /// The seed of the districts' map (`districts::area_at`), new on N.
    area_seed: u64,
}

/// The seed of a chunk: a pure function of the world seed, the chunk, the city's epoch and how often the chunk
/// was generated before.
pub(crate) fn chunk_seed(world: u64, c: IVec2, epoch: u32, visits: u32) -> u64 {
    let mut r = Rng(world);
    for v in [
        c.x as u32 as u64,
        c.y as u32 as u64,
        epoch as u64,
        visits as u64,
    ] {
        r.0 ^= v.wrapping_mul(0xD6E8_FEB8_6659_FD93);
        r.next();
    }
    r.next()
}

/// A building of the loaded chunks as it stands now: its block's low corner (x, terrace height, z) and the
/// bound of its standing parts in the block (no terrain, no rubble), and the share of its walls that still
/// holds it: of its sections (`sections`) the one that lost most, now against as built (1 whole, 0.5 half
/// its walls gone there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Standing {
    pub(crate) block: Vec3,
    pub(crate) bound: Aabb,
    pub(crate) support: f32,
}

/// How high over each storey's floor a building's lower wall section is measured: below the window sills
/// (the walls, pillars and stilts); the upper one is half a storey up, through the windows.
const BASE_AT: f32 = 0.6;

/// The height of a building's section `j` (`BASE_AT` and half a storey over each storey's floor in turn).
fn neck_height(block: Vec3, j: usize) -> f32 {
    block.y
        + (j / 2) as f32 * FH
        + if j.is_multiple_of(2) {
            BASE_AT
        } else {
            FH / 2.0
        }
}

/// A standing part of the building on this block (no terrain, no rubble; its middle in the block).
fn in_block(p: &Part, block: Vec3) -> bool {
    let m = (p.b.min + p.b.max) / 2.0;
    !p.ground
        && !p.rubble
        && (block.x..=block.x + BLOCK).contains(&m.x)
        && (block.z..=block.z + BLOCK).contains(&m.z)
}

/// The summed ground plan of the boxes that cross height `y`.
fn section<'a>(boxes: impl Iterator<Item = &'a Aabb>, y: f32) -> f32 {
    boxes
        .filter(|b| b.min.y <= y && b.max.y > y)
        .map(|b| (b.max.x - b.min.x) * (b.max.z - b.min.z))
        .sum()
}

/// A building's sections at the heights `neck_height` 0 to `count - 1`.
fn sections(parts: &[Part], block: Vec3, count: usize) -> Vec<f32> {
    let inside: Vec<&Aabb> = parts
        .iter()
        .filter(|p| in_block(p, block))
        .map(|p| &p.b)
        .collect();
    (0..count)
        .map(|j| section(inside.iter().copied(), neck_height(block, j)))
        .collect()
}

/// Of a building's sections now against as built (`base`), the one that lost most and the share it
/// keeps (sections under `LEAST_SECTION` as built are not counted; none: 1).
fn neck(now: &[f32], base: &[f32]) -> (usize, f32) {
    now.iter()
        .zip(base)
        .enumerate()
        .filter(|(_, (_, b))| **b >= LEAST_SECTION)
        .map(|(j, (n, b))| (j, (n / b).min(1.0)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 1.0))
}

/// The player's building settings, factors on each chunk's theme (1 = as designed): floors, share of
/// buildings among the blocks, towers, pits, pit depth, passages between buildings, wings, hill height; and
/// the city's form (`form`: building styles, roofs, windows, doors, footprint, most floors, trees, benches,
/// parks and plazas).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct City {
    height: f32,
    density: f32,
    towers: f32,
    pits: f32,
    pit_depth: f32,
    passages: f32,
    wings: f32,
    hills: f32,
    form: CityForm,
    /// The size of the districts (`Knob::Districts`, `districts::area_at`; 0: one plain city).
    pub(crate) districts: f32,
    /// The most pits a chunk has (1; more in a district of holes).
    most_pits: usize,
    /// The chunk theme every chunk builds (`generate`; None as designed: each rolls its own).
    theme: Option<u32>,
}

impl Default for City {
    fn default() -> Self {
        City {
            height: 1.0,
            density: 1.0,
            towers: 1.0,
            pits: 1.0,
            pit_depth: 1.0,
            passages: 1.0,
            wings: 1.0,
            hills: 1.0,
            form: CityForm::default(),
            districts: designed_districts(),
            most_pits: 1,
            theme: None,
        }
    }
}

/// The districts' size as designed: none in a scripted run (its city stays the one its checks know).
fn designed_districts() -> f32 {
    if crate::script::on() {
        0.0
    } else {
        Knob::Districts.default_value()
    }
}

impl City {
    /// The building settings and the form the game has now.
    pub(crate) fn of(t: &Tuning) -> Self {
        City {
            height: t.get(Knob::BuildingHeight),
            density: t.get(Knob::BuildingDensity),
            towers: t.get(Knob::Towers),
            pits: t.get(Knob::Pits),
            pit_depth: t.get(Knob::PitDepth),
            passages: t.get(Knob::Passages),
            wings: t.get(Knob::Wings),
            hills: t.get(Knob::Hills),
            form: t.form,
            districts: match t.get(Knob::Districts) {
                v if v == Knob::Districts.default_value() => designed_districts(),
                v => v,
            },
            most_pits: 1,
            theme: None,
        }
    }

    /// The settings a district of this kind builds with: its factors on the player's (`districts::Mods`).
    pub(crate) fn in_area(&self, area: crate::districts::Area) -> City {
        let m = area.mods();
        City {
            height: self.height * m.height,
            density: self.density * m.density,
            towers: self.towers * m.towers,
            pits: self.pits * m.pits,
            hills: self.hills * m.hills,
            form: self.form.in_area(&m),
            most_pits: m.most_pits,
            theme: m.theme,
            ..*self
        }
    }

    /// The theme with these settings applied. The form's most floors scale the towers (the design's tallest
    /// are `TOWER.1` floors) and cap the other buildings; the height factor multiplies on top, and no building
    /// has more than `MOST_FLOORS`. Parks and plazas share the blocks without a building by their factors.
    fn apply(&self, t: Theme) -> Theme {
        let form = &self.form;
        // No parks and no plazas: every block without a pit has a building.
        let open = form.parks() > 0.0 || form.plazas() > 0.0;
        let building = if open {
            (t.building * self.density).min(0.97)
        } else {
            1.0
        };
        let rest = 1.0 - t.building;
        let floors = |f: u32| ((f as f32 * self.height).round() as u32).clamp(1, MOST_FLOORS);
        let most = form.max_floors();
        let cap = |f: u32| if most == TOWER.1 { f } else { f.min(most) };
        let tower = |f: u32| {
            if most == TOWER.1 {
                f
            } else {
                ((f as f32 * most as f32 / TOWER.1 as f32).round() as u32).max(1)
            }
        };
        let mut plaza = if rest > 0.0 { t.plaza / rest } else { 0.0 };
        if form.plazas() != 1.0 || form.parks() != 1.0 {
            let (a, b) = (plaza * form.plazas(), (1.0 - plaza) * form.parks());
            if a + b > 0.0 {
                plaza = a / (a + b);
            }
        }
        Theme {
            building,
            plaza: plaza * (1.0 - building),
            floors: (
                floors(cap(t.floors.0)),
                floors(cap(t.floors.1)).max(floors(cap(t.floors.0))),
            ),
            tower_floors: (
                floors(tower(t.tower_floors.0)),
                floors(tower(t.tower_floors.1)),
            ),
            most: floors(most),
            peak: t.peak * self.hills,
            hills: t.hills,
            connect: (t.connect * self.passages).min(1.0),
            tower: (t.tower * self.towers).min(1.0),
            pit: (t.pit * self.pits).min(1.0),
        }
    }
}

/// One box of a chunk's world: its place, material, whether it is terrain that never falls (streets,
/// terraces, pit walls and floors, the earth under the streets) and whether it is rubble (landed).
#[derive(Clone, Copy)]
struct Part {
    b: Aabb,
    mat: Mat,
    ground: bool,
    rubble: bool,
}

/// A prop of a chunk: its root entity, its boxes' bounds and its parts in the world (material index).
struct ChunkProp {
    root: Entity,
    bound: Aabb,
    parts: Vec<(Aabb, usize)>,
}

struct Chunk {
    /// What the chunk is made of; `boxes` are their boxes in the same order (the collider).
    parts: Vec<Part>,
    boxes: Vec<Aabb>,
    /// The boxes by place, for the queries (`Index`); None while the boxes changed this frame (the queries then
    /// test every box, `Level::reindex` builds it once a frame).
    index: Option<Index>,
    /// The indoor volumes and how much of each was carved away (a room mostly carved is dropped).
    rooms: Vec<Aabb>,
    room_cut: Vec<f32>,
    /// The pits' holes down to their floors (the earth under the streets is never made there) and the earth
    /// made so far.
    voids: Vec<Aabb>,
    dug: Vec<Aabb>,
    /// The mesh entities of each material index: outdoor and indoor faces.
    meshes: Vec<[Option<Entity>; 2]>,
    /// The parts no longer overlap each other (`untangle`, done once at the first change).
    untangled: bool,
    props: Vec<ChunkProp>,
    /// The style and roof of each building of the chunk, its block's low corner (x, terrace height, z) and
    /// the building's far corner on the ground plan (its largest x and z).
    buildings: Vec<(Style, Roof, Vec3, Vec2)>,
    /// Each building's sections as built (`sections`, by `buildings` index).
    bases: Vec<Vec<f32>>,
    /// How its outdoors looks (its district's, `districts::Climate`).
    climate: Climate,
}

impl Chunk {
    /// A chunk of these parts and rooms with no entities yet.
    fn of(parts: Vec<Part>, rooms: Vec<Aabb>, voids: Vec<Aabb>) -> Chunk {
        let mut c = Chunk {
            boxes: Vec::new(),
            index: None,
            parts,
            room_cut: vec![0.0; rooms.len()],
            rooms,
            voids,
            dug: Vec::new(),
            meshes: vec![[None, None]; MATS],
            untangled: false,
            props: Vec::new(),
            buildings: Vec::new(),
            bases: Vec::new(),
            climate: Climate::Normal,
        };
        c.sync();
        c
    }

    /// The buildings near a cut (`rims`) that tip over (see `LEG_SHARE`), leaving out the parts that fall
    /// anyway (`gone`): the parts above each one's neck (by index; the legs through it stay) and how it tips
    /// (over the edge of the legs' top toward where its mass leans out).
    fn tips(&self, gone: &[bool], rims: &[Aabb]) -> Vec<(Vec<usize>, Tip)> {
        let mut out = Vec::new();
        for (bi, &(_, _, block, _)) in self.buildings.iter().enumerate() {
            let Some(base) = self.bases.get(bi) else {
                continue;
            };
            let near = rims.iter().any(|r| {
                r.max.x >= block.x - 1.0
                    && r.min.x <= block.x + BLOCK + 1.0
                    && r.max.z >= block.z - 1.0
                    && r.min.z <= block.z + BLOCK + 1.0
            });
            if !near {
                continue;
            }
            let inside: Vec<usize> = (0..self.parts.len())
                .filter(|&i| !gone[i] && in_block(&self.parts[i], block))
                .collect();
            let boxes = || inside.iter().map(|&i| &self.parts[i].b);
            let now: Vec<f32> = (0..base.len())
                .map(|j| section(boxes(), neck_height(block, j)))
                .collect();
            let (j, share) = neck(&now, base);
            if share >= 1.0 {
                continue;
            }
            let h = neck_height(block, j);
            let Some(legs) = bound(boxes().filter(|b| b.min.y <= h && b.max.y > h).copied()) else {
                continue;
            };
            let above: Vec<usize> = inside
                .iter()
                .copied()
                .filter(|&i| self.parts[i].b.min.y > h)
                .collect();
            let (mut mass, mut center, mut top) = (0.0, Vec3::ZERO, h);
            for &i in &above {
                let b = &self.parts[i].b;
                let v = carve::volume(b);
                mass += v;
                center += (b.min + b.max) / 2.0 * v;
                top = top.max(b.max.y);
            }
            if mass <= 0.0 || top - h < TIP_TALL {
                continue;
            }
            center /= mass;
            // How far the mass center lies past the legs' outline (each side `EDGE` m in, at most to its
            // middle).
            let flat = |v: Vec3| Vec2::new(v.x, v.z);
            let (lo, hi) = (flat(legs.min), flat(legs.max));
            let edge = Vec2::splat(EDGE).min((hi - lo) / 2.0);
            let c = flat(center);
            let past = c - c.clamp(lo + edge, hi - edge);
            if past == Vec2::ZERO && share >= LEG_SHARE {
                continue;
            }
            let d = if past != Vec2::ZERO {
                past
            } else {
                (c - (lo + hi) / 2.0).try_normalize().unwrap_or(Vec2::X)
            };
            let (axis, sign) = if d.x.abs() >= d.y.abs() {
                (0, d.x.signum())
            } else {
                (2, d.y.signum())
            };
            let mut pivot = center;
            pivot[axis] = if sign > 0.0 {
                legs.max[axis]
            } else {
                legs.min[axis]
            };
            pivot.y = legs.max.y;
            let (u, v) = ((center[axis] - pivot[axis]) * sign, center.y - pivot.y);
            out.push((
                above,
                Tip {
                    pivot,
                    axis,
                    sign,
                    angle: 0.0,
                    spin: 0.0,
                    lean: u.atan2(v).max(LEAN),
                    arm: u.hypot(v).max(1.0),
                },
            ));
        }
        out
    }

    /// The chunk's buildings, each with its sections as built, a storey's two up to its top.
    fn set_buildings(&mut self, buildings: Vec<(Style, Roof, Vec3, Vec2)>) {
        self.bases = buildings
            .iter()
            .map(|&(_, _, block, _)| {
                let top = self
                    .parts
                    .iter()
                    .filter(|p| in_block(p, block))
                    .map(|p| p.b.max.y)
                    .fold(block.y, f32::max);
                let storeys = ((top - block.y) / FH).ceil().max(1.0) as usize;
                sections(&self.parts, block, storeys * 2)
            })
            .collect();
        self.buildings = buildings;
    }

    /// Before its first change the chunk's parts are made to touch instead of overlap (`untangle`), so a cut
    /// never opens twin faces; the bits of the materials changed.
    fn untangle_once(&mut self) -> u32 {
        if self.untangled {
            return 0;
        }
        self.untangled = true;
        let all = Aabb {
            min: Vec3::splat(-1.0e5),
            max: Vec3::splat(1.0e5),
        };
        untangle(&mut self.parts, &all)
    }

    /// The collider follows the parts.
    fn sync(&mut self) {
        self.boxes.clear();
        self.boxes.extend(self.parts.iter().map(|p| p.b));
        self.index = None;
    }

    /// Calls `f` once with each box that may reach `region` (by the index, or every box while it is being
    /// rebuilt) until it returns true; true then.
    fn query(&self, region: &Aabb, mut f: impl FnMut(&Aabb) -> bool) -> bool {
        match &self.index {
            Some(index) => index.any(&self.boxes, region, f),
            None => self.boxes.iter().any(&mut f),
        }
    }

    /// Makes the earth under the streets where `region` digs below them (the region widened by 1 m, inside
    /// the chunk, down to `EARTH`), leaving out what is there already, the pits and the earth made before.
    /// True when earth was made.
    fn dig(&mut self, c: IVec2, region: &Aabb) -> bool {
        let o = c.as_vec2() * CHUNK_SIZE;
        let e = Aabb {
            min: Vec3::new(
                (region.min.x - 1.0).max(o.x),
                EARTH,
                (region.min.z - 1.0).max(o.y),
            ),
            max: Vec3::new(
                (region.max.x + 1.0).min(o.x + CHUNK_SIZE),
                STREET_BOTTOM,
                (region.max.z + 1.0).min(o.y + CHUNK_SIZE),
            ),
        };
        if (e.max - e.min).min_element() <= 0.01 {
            return false;
        }
        let mut pieces = vec![e];
        let taken = self.boxes.iter().chain(&self.voids).chain(&self.dug);
        for t in taken.filter(|t| carve::overlap(t, &e)) {
            pieces = pieces
                .iter()
                .flat_map(|p| carve::subtract(p, t))
                .filter(|p| (p.max - p.min).min_element() > 0.01)
                .collect();
        }
        self.dug.push(e);
        for b in &pieces {
            self.parts.push(Part {
                b: *b,
                mat: Mat::Stone,
                ground: true,
                rubble: false,
            });
        }
        self.sync();
        !pieces.is_empty()
    }
}

/// A group of parts falling as one body: the parts where they were, how far it fell, its speed, the height of
/// what is under each part (worked out again when the world changed), its mesh entity. A body that tips
/// over (`tip`) first turns about the edge it stood on until it lies on its side, then falls as any; `turn`
/// is how its mesh lies then.
struct Body {
    parts: Vec<(Aabb, Mat)>,
    drop: f32,
    speed: f32,
    rests: Vec<f32>,
    seen: u64,
    entity: Option<Entity>,
    tip: Option<Tip>,
    turn: Transform,
    /// It tipped over and lies on its side.
    laid: bool,
    /// Flying free (broken off a tipping building or blasted apart in the air): it moves and turns on its own.
    free: Option<Free>,
    /// Seconds until a tipping body crushes what it leans on again (`CRUSH_COOL`).
    crush: f32,
    /// It cracked in two already (a body cracks once; what broke off cracks no more).
    folded: bool,
}

/// How a falling body moves: every point `p` of it at `lin + ang × (p - center)` m/s.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Motion {
    lin: Vec3,
    center: Vec3,
    ang: Vec3,
}

impl Motion {
    /// The speed of a world point moving with the body (m/s).
    pub(crate) fn at(&self, p: Vec3) -> Vec3 {
        self.lin + self.ang.cross(p - self.center)
    }
}

/// A body flying free: its mass center `pos` (m) moving at `vel` (m/s) under gravity, turned `angle` rad about
/// a level world `axis` (±x or ±z, so it lands axis-aligned at the nearest right angle) at `spin` rad/s; its
/// parts turn about their own mass center `center` (in the parts' frame). `age` counts its flight (s).
#[derive(Clone, Copy, Debug)]
struct Free {
    center: Vec3,
    pos: Vec3,
    vel: Vec3,
    axis: Vec3,
    angle: f32,
    spin: f32,
    age: f32,
}

impl Free {
    /// Where its parts lie now.
    fn transform(&self) -> Transform {
        let rotation = Quat::from_axis_angle(self.axis, self.angle);
        Transform {
            translation: self.pos - rotation * self.center,
            rotation,
            scale: Vec3::ONE,
        }
    }
}

/// The bound of a box moved by `tf` (its eight corners).
fn moved(b: &Aabb, tf: impl Fn(Vec3) -> Vec3) -> Aabb {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for k in 0..8 {
        let pick = |bit: usize, a: f32, z: f32| if k & bit == 0 { a } else { z };
        let p = tf(Vec3::new(
            pick(1, b.min.x, b.max.x),
            pick(2, b.min.y, b.max.y),
            pick(4, b.min.z, b.max.z),
        ));
        lo = lo.min(p);
        hi = hi.max(p);
    }
    Aabb { min: lo, max: hi }
}

/// The volume-weighted center of boxes and their volume.
fn mass_center<'a>(boxes: impl Iterator<Item = &'a Aabb>) -> (Vec3, f32) {
    let (mut c, mut m) = (Vec3::ZERO, 0.0);
    for b in boxes {
        let v = carve::volume(b);
        c += (b.min + b.max) / 2.0 * v;
        m += v;
    }
    (if m > 0.0 { c / m } else { Vec3::ZERO }, m)
}

/// The top of a body's parts in its own frame.
fn top_of(b: &Body) -> f32 {
    b.parts.iter().map(|p| p.0.max.y).fold(f32::MIN, f32::max)
}

/// A tipping body's lean and arm worked out again for the parts it has now (it lost some).
fn retip(t: &mut Tip, parts: &[(Aabb, Mat)]) {
    let (c, m) = mass_center(parts.iter().map(|p| &p.0));
    if m <= 0.0 {
        return;
    }
    let (u, v) = ((c[t.axis] - t.pivot[t.axis]) * t.sign, c.y - t.pivot.y);
    t.lean = u.atan2(v).max(LEAN);
    t.arm = u.hypot(v).max(1.0);
}

/// A body tipping over: it turns about a level edge through `pivot` toward `+sign` along `axis` (0 x, 2 z),
/// `angle` turned so far (rad) at `spin` rad/s; its mass center leaned `lean` rad past the edge at first,
/// `arm` m from it.
#[derive(Clone, Copy, Debug)]
struct Tip {
    pivot: Vec3,
    axis: usize,
    sign: f32,
    angle: f32,
    spin: f32,
    lean: f32,
    arm: f32,
}

impl Tip {
    /// The world axis it turns about (a positive angle tips it toward `+sign` along `axis`).
    fn world_axis(&self) -> Vec3 {
        if self.axis == 0 {
            Vec3::NEG_Z * self.sign
        } else {
            Vec3::X * self.sign
        }
    }

    /// The speed of a world point turning with it now.
    fn velocity(&self, p: Vec3) -> Vec3 {
        (self.world_axis() * self.spin).cross(p - self.pivot)
    }

    /// The turn of its boxes now as a transform (about the pivot).
    fn transform(&self, angle: f32) -> Transform {
        let axis = self.world_axis();
        let rotation = Quat::from_axis_angle(axis, angle);
        Transform {
            translation: self.pivot - rotation * self.pivot,
            rotation,
            scale: Vec3::ONE,
        }
    }
}

/// What a tipping body runs into (`Level::tip_contact`): the ground, and the point of a building nearest its
/// pivot with its height over the pivot in the body's own frame.
#[derive(Default)]
struct Meets {
    ground: bool,
    building: Option<(Vec3, f32)>,
    /// Its parts that run into the ground (indices).
    grind: Vec<usize>,
}

/// A box turned toward `+sign` along `axis` about a level edge through `pivot` (cosine and sine of the
/// angle): the bound of the turned box (exact at a right angle).
fn turned(b: &Aabb, pivot: Vec3, axis: usize, sign: f32, (cos, sin): (f32, f32)) -> Aabb {
    let c = (b.min + b.max) / 2.0 - pivot;
    let h = (b.max - b.min) / 2.0;
    let (u, v) = (c[axis], c.y);
    let mut center = c;
    center[axis] = u * cos + sign * v * sin;
    center.y = -sign * u * sin + v * cos;
    let mut half = h;
    half[axis] = cos.abs() * h[axis] + sin.abs() * h.y;
    half.y = sin.abs() * h[axis] + cos.abs() * h.y;
    Aabb {
        min: pivot + center - half,
        max: pivot + center + half,
    }
}

impl Body {
    /// Its boxes where they are now (tipping or flying free: the bounds of its turned boxes).
    fn now(&self) -> Vec<Aabb> {
        if let Some(f) = &self.free {
            let tf = f.transform();
            return self
                .parts
                .iter()
                .map(|(b, _)| moved(b, |p| tf.transform_point(p)))
                .collect();
        }
        if let Some(t) = &self.tip {
            let cs = (t.angle.cos(), t.angle.sin());
            return self
                .parts
                .iter()
                .map(|(b, _)| turned(b, t.pivot, t.axis, t.sign, cs))
                .collect();
        }
        let d = Vec3::Y * self.drop;
        self.parts
            .iter()
            .map(|(b, _)| Aabb {
                min: b.min - d,
                max: b.max - d,
            })
            .collect()
    }

    /// How its mesh (built from its parts as they were when it began to move) lies now.
    fn place(&self) -> Transform {
        if let Some(f) = &self.free {
            return f.transform();
        }
        let turn = self.tip.map_or(self.turn, |t| t.transform(t.angle));
        Transform::from_xyz(0.0, -self.drop, 0.0) * turn
    }

    /// How its parts as they are now lie in the world as seen (a body that lies on its side after tipping
    /// keeps its parts laid down, its mesh's `turn` is of the parts before).
    fn pose(&self) -> Transform {
        if self.laid && self.free.is_none() {
            return Transform::from_xyz(0.0, -self.drop, 0.0);
        }
        self.place()
    }

    /// Its mesh is built again from its parts as they are now (after they changed).
    fn remesh(&mut self, despawn: &mut Vec<Entity>) {
        despawn.extend(self.entity.take());
        if self.laid {
            self.turn = Transform::IDENTITY;
        }
    }

    /// The speed of a world point of it now (m/s).
    fn velocity(&self, p: Vec3) -> Vec3 {
        self.motion().at(p)
    }

    /// How it moves now: flying free (its mass center's speed and its spin), tipping (turning about the edge
    /// it stood on) or falling straight down.
    fn motion(&self) -> Motion {
        if let Some(f) = &self.free {
            Motion {
                lin: f.vel,
                center: f.pos,
                ang: f.axis * f.spin,
            }
        } else if let Some(t) = &self.tip {
            Motion {
                lin: Vec3::ZERO,
                center: t.pivot,
                ang: t.world_axis() * t.spin,
            }
        } else {
            Motion {
                lin: Vec3::NEG_Y * self.speed,
                center: Vec3::ZERO,
                ang: Vec3::ZERO,
            }
        }
    }

    /// Its spin about a world axis now (rad/s; 0 falling straight).
    fn spin(&self) -> (Vec3, f32) {
        if let Some(f) = &self.free {
            return (f.axis, f.spin);
        }
        if let Some(t) = &self.tip {
            return (t.world_axis(), t.spin);
        }
        (Vec3::ZERO, 0.0)
    }

    /// A body of these parts flying free from where `pose` puts them, its mass center at `vel`, turning at
    /// `spin` about `axis` (a level world axis; a body already turned keeps its own turn's axis).
    fn flying(parts: Vec<(Aabb, Mat)>, pose: Transform, vel: Vec3, axis: Vec3, spin: f32) -> Body {
        let (center, _) = mass_center(parts.iter().map(|p| &p.0));
        let (turn_axis, turn) = pose.rotation.to_axis_angle();
        let (axis, angle, spin) = if turn.abs() > 1e-4 {
            // Its own turn's axis, the nearest of ±x and ±z; the spin given about it as far as it agrees.
            let a = if turn_axis.x.abs() >= turn_axis.z.abs() {
                Vec3::X * turn_axis.x.signum()
            } else {
                Vec3::Z * turn_axis.z.signum()
            };
            (a, turn, spin * axis.dot(a))
        } else {
            (axis, 0.0, spin)
        };
        Body {
            parts,
            drop: 0.0,
            speed: vel.length(),
            rests: Vec::new(),
            seen: u64::MAX,
            entity: None,
            tip: None,
            turn: Transform::IDENTITY,
            laid: false,
            free: Some(Free {
                center,
                pos: pose.transform_point(center),
                vel,
                axis,
                angle,
                spin,
                age: 0.0,
            }),
            crush: 0.0,
            folded: true,
        }
    }

    /// A tipping body lies on its side: its boxes turned a right angle about the edge, lifted (`lift`)
    /// out of what they ran into; it lands no faster than `TIP_LAND`, so most of it lies as rubble.
    fn lay_down(&mut self, lift: impl FnOnce(&[(Aabb, Mat)]) -> f32) {
        let Some(t) = self.tip.take() else {
            return;
        };
        let mut parts: Vec<(Aabb, Mat)> = self
            .parts
            .iter()
            .map(|(b, m)| (turned(b, t.pivot, t.axis, t.sign, (0.0, 1.0)), *m))
            .collect();
        let lift = Vec3::Y * lift(&parts);
        for (b, _) in &mut parts {
            b.min += lift;
            b.max += lift;
        }
        self.parts = parts;
        // A mesh built from the parts before: turned and lifted as they were; none yet: built from them now.
        self.turn = if self.entity.is_some() {
            Transform::from_translation(lift) * t.transform(std::f32::consts::FRAC_PI_2)
        } else {
            Transform::IDENTITY
        };
        self.drop = 0.0;
        self.laid = true;
        self.speed = self.speed.min(TIP_LAND);
        self.seen = u64::MAX;
    }
}

/// What a carve cut away: the pieces (box and material index, for debris) and the props it took (their parts
/// in the world).
#[derive(Default)]
pub(crate) struct Carved {
    pub(crate) pieces: Vec<(Aabb, usize)>,
    pub(crate) props: Vec<Vec<(Aabb, usize)>>,
}

impl Carved {
    /// The volume cut away, m³.
    pub(crate) fn volume(&self) -> f32 {
        self.pieces.iter().map(|(b, _)| carve::volume(b)).sum()
    }
}

/// A region of the world changed (carved, or parts fell away or landed there): bullet marks on it go, cover
/// spots there are checked again, ropes tied there let go, light sticks resting there fall.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct WorldCut(pub(crate) Aabb);

impl WorldCut {
    /// Whether `p` lies within `margin` of the changed region.
    pub(crate) fn near(&self, p: Vec3, margin: f32) -> bool {
        p.cmpgt(self.0.min - margin).all() && p.cmplt(self.0.max + margin).all()
    }
}

/// A falling body landed: the boxes destroyed into debris (the landing's share and what its impact punched
/// out, with material index) and how fast it hit. The debris module throws them.
#[derive(Message, Clone, Debug)]
pub(crate) struct Crumbled {
    pub(crate) pieces: Vec<(Aabb, usize)>,
    pub(crate) speed: f32,
}

/// Most parts a chunk keeps: at the cap a carve removes whole parts instead of splitting them.
const PART_CAP: usize = 4000;
/// Terrain is never cut below this height (bedrock), so a hole never opens to the void; blast after blast
/// digs a crater this deep.
pub(crate) const BEDROCK: f32 = -200.0;
/// The earth under the streets is made down to this where a cut reaches below the street slab (one box a
/// dig, however deep).
const EARTH: f32 = -201.0;
/// The street slab's underside.
const STREET_BOTTOM: f32 = -1.0;
/// Most bodies falling at once; beyond it a group drops to its landing place at once.
const BODY_CAP: usize = 12;
/// Tipping over: a building whose narrowest section (`necks`) keeps less than `LEG_SHARE` of what it was
/// built with, or whose mass center above it lies past that section's outline (`EDGE` m in from its
/// edge), turns over the edge; it leans at least `LEAN` rad at first and lands no faster than `TIP_LAND`
/// m/s; the part above the neck must be `TIP_TALL` m or more.
const LEG_SHARE: f32 = 0.15;
const EDGE: f32 = 0.3;
const LEAN: f32 = 0.1;
const TIP_LAND: f32 = 6.0;
const TIP_TALL: f32 = 2.0;
/// A tipping building that meets the ground before it lies on its side breaks up as if it landed this fast
/// (m/s).
const TIP_BREAK: f32 = 9.0;
/// While it tips, points this far apart (m) along a body's boxes are checked for what they run into.
const TIP_SAMPLE: f32 = 2.0;
/// A tipping body that leans onto a building crushes it where they meet: a blocky ball of `CRUSH_SIZE` m and
/// `CRUSH_GROW` m more per m/s of the contact's speed (at most `CRUSH_MOST`), again every `CRUSH_COOL` s while
/// it leans on it; each crush takes `CRUSH_BRAKE` of its spin, and below `STUCK` rad/s it breaks up where it
/// is.
const CRUSH_SIZE: f32 = 1.5;
const CRUSH_GROW: f32 = 0.2;
const CRUSH_MOST: f32 = 5.0;
const CRUSH_COOL: f32 = 0.12;
const CRUSH_BRAKE: f32 = 0.3;
const STUCK: f32 = 0.08;
/// A tipping body cracks in two where it first meets a building `CRACK_REST` m or more up from its pivot,
/// when as much of it (and a quarter of its height) stands above; one `CRACK_TALL` m tall or more cracks at
/// its middle by itself once it leans `CRACK_LEAN` rad. What broke off flies free (`Free`), the rest tips on.
const CRACK_REST: f32 = 4.0;
const CRACK_TALL: f32 = 40.0;
const CRACK_LEAN: f32 = 0.6;
/// A blast snaps a tipping body leaning this far (rad) or more.
const BEND_LEAN: f32 = 0.1;
/// The part above a crack on what the body leans on turns about the crack at most this many times as fast.
const FOLD_MOST: f32 = 3.0;
/// A tipping body `GRIND_TALL` m or more tall whose foot runs into the ground grinds it away (`Level::grind`),
/// losing `GRIND_BRAKE` of its spin each time.
const GRIND_TALL: f32 = 12.0;
const GRIND_BRAKE: f32 = 0.1;
/// A blast that cuts a falling body breaks it into its connected groups, which fly apart at `KICK` m/s (less
/// the bigger they are) and turn up to `KICK_SPIN` rad/s more; a group under `LEAST_FLYING` m³ is debris.
const KICK: f32 = 4.0;
const KICK_SPIN: f32 = 0.8;
const LEAST_FLYING: f32 = 1.5;
/// A free body lands where it reaches what is under it, or, after `FREE_GRACE` s of flight, where it runs
/// `FREE_DEEP` m into the standing world.
const FREE_GRACE: f32 = 0.3;
const FREE_DEEP: f32 = 0.5;
/// What a free body ran into fast is cut (`Level::smash`): at once up to `SMASH_MOST` m³, else the
/// `SMASH_CUTS` biggest overlaps.
const SMASH_MOST: f32 = 2500.0;
const SMASH_CUTS: usize = 48;
/// A wall or pillar higher than this (m) of a body that lands hard falls flat (`flat`).
const FLAT_TALL: f32 = 1.2;
/// A section of a building smaller than this as built (m²) is not checked.
const LEAST_SECTION: f32 = 0.5;
/// Chunk mesh rebuilds per frame.
const REMESH_PER_FRAME: usize = 2;
/// A body landing faster than this (m/s) punches into what it lands on (not the terrain): 0.1 m per m/s,
/// times the root of 1 + its volume over `HEAVY` m³, 0.3 m to `PUNCH_MOST` m deep.
const PUNCH: f32 = 7.0;
const HEAVY: f32 = 100.0;
const PUNCH_MOST: f32 = 6.0;
/// A body landing this fast or faster is destroyed whole; slower at least 30 % of it.
const SHATTER: f32 = 15.0;
/// A body landing slower than this (m/s, a drop under half a metre) only settles: nothing of it breaks.
const SETTLE: f32 = 3.0;
/// Gravity of falling parts at the gravity setting 1, m/s².
const FALL_G: f32 = 9.81;
/// A body that fell this far without landing (off the loaded world) is gone.
const FALL_MOST: f32 = 300.0;
/// Every material index's bit.
const ALL_MATS: u32 = (1 << MATS) - 1;

/// Puts a chunk's mesh rebuild in the queue (once per chunk, the materials joined).
fn queue_remesh(queue: &mut Vec<(IVec2, u32)>, c: IVec2, mask: u32) {
    match queue.iter_mut().find(|q| q.0 == c) {
        Some(q) => q.1 |= mask,
        None => queue.push((c, mask)),
    }
}

/// Puts a chunk's support check in the queue (once per chunk, the regions joined).
fn queue_settle(queue: &mut Vec<(IVec2, Vec<Aabb>)>, c: IVec2, region: Aabb) {
    match queue.iter_mut().find(|q| q.0 == c) {
        Some(q) => q.1.push(region),
        None => queue.push((c, vec![region])),
    }
}

/// The cell size of a chunk's `Index`, m.
const CELL: f32 = 4.0;
/// A box that reaches more cells than this is one of an `Index`'s big ones (a street, a slab).
const SMALL_CELLS: i32 = 16;

/// A chunk's boxes by place, so a sight line, a ray or a region tests the boxes near it instead of all of the
/// chunk's (up to `PART_CAP` after carving; dozens of creatures ask every frame): a box that reaches at most
/// `SMALL_CELLS` cells of `CELL` m is listed in each of them, a bigger one in `big`, which every query tests.
/// Built again once a frame after the chunk's boxes changed (`Level::reindex`).
#[derive(Default)]
struct Index {
    lo: Vec3,
    dims: IVec3,
    /// Where each cell's list starts in `items` (one more entry than cells).
    start: Vec<u32>,
    items: Vec<u32>,
    big: Vec<u32>,
}

impl Index {
    /// The index of these boxes.
    fn new(boxes: &[Aabb]) -> Index {
        let Some(all) = bound(boxes.iter().copied()) else {
            return Index::default();
        };
        let d = ((all.max - all.min) / CELL).ceil().max(Vec3::ONE);
        let mut index = Index {
            lo: all.min,
            dims: d.as_ivec3(),
            ..Index::default()
        };
        let cells = (index.dims.x * index.dims.y * index.dims.z) as usize;
        let mut count = vec![0u32; cells + 1];
        let mut small = vec![None; boxes.len()];
        for (i, b) in boxes.iter().enumerate() {
            let Some((a, z)) = index.cells(b) else {
                continue;
            };
            let n = z - a + 1;
            if n.x * n.y * n.z > SMALL_CELLS {
                index.big.push(i as u32);
                continue;
            }
            small[i] = Some((a, z));
            index.each(a, z, |c| count[c] += 1);
        }
        let mut sum = 0;
        for c in count.iter_mut() {
            let n = *c;
            *c = sum;
            sum += n;
        }
        let mut fill = count.clone();
        let mut items = vec![0u32; sum as usize];
        for (i, range) in small.iter().enumerate() {
            if let Some((a, z)) = range {
                index.each(*a, *z, |c| {
                    items[fill[c] as usize] = i as u32;
                    fill[c] += 1;
                });
            }
        }
        index.start = count;
        index.items = items;
        index
    }

    /// The cells a box reaches, clamped to the grid (None: it reaches none).
    fn cells(&self, b: &Aabb) -> Option<(IVec3, IVec3)> {
        let a = ((b.min - self.lo) / CELL)
            .floor()
            .as_ivec3()
            .max(IVec3::ZERO);
        let z = ((b.max - self.lo) / CELL)
            .floor()
            .as_ivec3()
            .min(self.dims - 1);
        a.cmple(z).all().then_some((a, z))
    }

    /// Calls `f` with the number of every cell from `a` to `z`.
    fn each(&self, a: IVec3, z: IVec3, mut f: impl FnMut(usize)) {
        for y in a.y..=z.y {
            for zz in a.z..=z.z {
                for x in a.x..=z.x {
                    f(self.cell(IVec3::new(x, y, zz)));
                }
            }
        }
    }

    /// The number of a cell.
    fn cell(&self, c: IVec3) -> usize {
        ((c.y * self.dims.z + c.z) * self.dims.x + c.x) as usize
    }

    /// Calls `f` once with each of `boxes` (the boxes the index was made of) that may reach `region`, until
    /// it returns true; true then.
    fn any(&self, boxes: &[Aabb], region: &Aabb, mut f: impl FnMut(&Aabb) -> bool) -> bool {
        if self.big.iter().any(|&i| f(&boxes[i as usize])) {
            return true;
        }
        let Some((a, z)) = self.cells(region) else {
            return false;
        };
        for y in a.y..=z.y {
            for zz in a.z..=z.z {
                for x in a.x..=z.x {
                    let here = IVec3::new(x, y, zz);
                    let c = self.cell(here);
                    for &i in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
                        let b = &boxes[i as usize];
                        // Each box once: in the first cell it shares with the region.
                        if self.cells(b).is_some_and(|(ba, _)| ba.max(a) == here) && f(b) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// Whether box `o` under box `b` holds it: their ground plans overlap over a contact (`carve::CONTACT`) on
/// both axes, as the support check counts a contact.
fn holds(o: &Aabb, b: &Aabb) -> bool {
    o.max.x.min(b.max.x) - o.min.x.max(b.min.x) >= carve::CONTACT
        && o.max.z.min(b.max.z) - o.min.z.max(b.min.z) >= carve::CONTACT
}

/// A wall or pillar of a body that lands hard falls flat: a box over `FLAT_TALL` m high and over twice as
/// high as its narrow side lies across that side, its height laid out about its middle (None: it stays).
fn flat(b: &Aabb) -> Option<Aabb> {
    let size = b.max - b.min;
    let narrow = if size.x <= size.z { 0 } else { 2 };
    if size.y <= FLAT_TALL || size.y <= 2.0 * size[narrow] {
        return None;
    }
    let mid = (b.min + b.max) / 2.0;
    let mut out = *b;
    out.max.y = b.min.y + size[narrow];
    out.min[narrow] = mid[narrow] - size.y / 2.0;
    out.max[narrow] = mid[narrow] + size.y / 2.0;
    Some(out)
}

/// The rubble of a landed body as a heap: each box (given lowest first, with the top of what stands under
/// it) drops onto the highest of what stands under it and of the boxes laid before it, so no piece floats
/// where the box under it broke away and the rest of a tower piles up where it fell. None for a box with
/// nothing under it (`rests` far below) and for one that would lie on the edge of a laid box alone (less
/// than a contact: it would fall again on the spot); boxes never overlap.
fn heap(boxes: &[(Aabb, f32)]) -> Vec<Option<Aabb>> {
    /// Cell size of the ground plan grid of laid boxes, m.
    const PLAN: f32 = 2.0;
    let cells = |b: &Aabb| {
        let a = (Vec2::new(b.min.x, b.min.z) / PLAN).floor().as_ivec2();
        let z = (Vec2::new(b.max.x, b.max.z) / PLAN).floor().as_ivec2();
        (a, z)
    };
    let mut grid: HashMap<IVec2, Vec<usize>> = HashMap::new();
    let mut laid: Vec<Aabb> = Vec::new();
    let mut out = Vec::with_capacity(boxes.len());
    for (b, rest) in boxes {
        let (a, z) = cells(b);
        // The highest laid box under it at all, and the highest that holds it.
        let (mut any, mut held) = (*rest, *rest);
        for x in a.x..=z.x {
            for y in a.y..=z.y {
                for &i in grid.get(&IVec2::new(x, y)).into_iter().flatten() {
                    let o = &laid[i];
                    let under = o.max.x > b.min.x + 1e-3
                        && o.min.x < b.max.x - 1e-3
                        && o.max.z > b.min.z + 1e-3
                        && o.min.z < b.max.z - 1e-3;
                    if under {
                        any = any.max(o.max.y);
                    }
                    if holds(o, b) {
                        held = held.max(o.max.y);
                    }
                }
            }
        }
        let floor = any;
        if floor < b.min.y - 1000.0 || any > held + 0.01 {
            out.push(None);
            continue;
        }
        let drop = (b.min.y - floor).max(0.0);
        let at = Aabb {
            min: b.min - Vec3::Y * drop,
            max: b.max - Vec3::Y * drop,
        };
        for x in a.x..=z.x {
            for y in a.y..=z.y {
                grid.entry(IVec2::new(x, y)).or_default().push(laid.len());
            }
        }
        laid.push(at);
        out.push(Some(at));
    }
    out
}

/// The smallest box holding all of these.
fn bound(boxes: impl Iterator<Item = Aabb>) -> Option<Aabb> {
    boxes.reduce(|a, b| Aabb {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    })
}

impl Level {
    /// An empty world of this seed.
    fn new(seed: u64) -> Level {
        Level {
            chunks: HashMap::new(),
            rng: Rng(seed),
            bits: Rng(seed ^ 0x5EED),
            bodies: Vec::new(),
            moving: Vec::new(),
            falls: Vec::new(),
            unsettled: Vec::new(),
            remesh: Vec::new(),
            cuts: Vec::new(),
            crumbled: Vec::new(),
            despawn: Vec::new(),
            carves: 0,
            cracks: 0,
            crushes: 0,
            broken: 0,
            full: Vec::new(),
            version: 0,
            gravity: FALL_G,
            collapse: 1,
            rival_spots: Vec::new(),
            new_artifacts: Vec::new(),
            new_chunks: Vec::new(),
            new_supplies: Vec::new(),
            city: City::default(),
            epoch: 0,
            world: 0,
            repair: false,
            seed,
            visits: HashMap::new(),
            home: home_of(&mut Rng(seed ^ 0x40E5)),
            area_seed: seed ^ 0xA7EA,
        }
    }

    /// The kind of district a point lies in.
    pub(crate) fn area_at(&self, p: Vec3) -> crate::districts::Area {
        crate::districts::area_at(self.area_seed, chunk_of(p), self.city.districts)
    }

    /// Collision boxes of the chunk under `p` and its eight neighbours, and of the falling bodies.
    pub fn near(&self, p: Vec3) -> Vec<&[Aabb]> {
        let c = chunk_of(p);
        let mut v = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(ch) = self.chunks.get(&(c + IVec2::new(dx, dz))) {
                    v.push(&ch.boxes[..]);
                }
            }
        }
        if !self.moving.is_empty() {
            v.push(&self.moving[..]);
        }
        v
    }

    /// The standing boxes (of the chunks the region reaches, one ring more for rubble over a chunk's edge)
    /// and the falling ones that overlap `region`, into `out` (cleared first): what debris in it may hit.
    pub(crate) fn boxes_touching(&self, region: &Aabb, out: &mut Vec<Aabb>) {
        self.standing_touching(region, out);
        let hit = |b: &&Aabb| b.max.cmpgt(region.min).all() && b.min.cmplt(region.max).all();
        out.extend(self.moving.iter().filter(hit));
    }

    /// The standing boxes that overlap `region` (see `boxes_touching`), into `out` (cleared first).
    fn standing_touching(&self, region: &Aabb, out: &mut Vec<Aabb>) {
        out.clear();
        let hit = |b: &&Aabb| b.max.cmpgt(region.min).all() && b.min.cmplt(region.max).all();
        let (a, z) = (chunk_of(region.min), chunk_of(region.max));
        for x in a.x - 1..=z.x + 1 {
            for y in a.y - 1..=z.y + 1 {
                if let Some(ch) = self.chunks.get(&IVec2::new(x, y)) {
                    ch.query(region, |b| {
                        if hit(&b) {
                            out.push(*b);
                        }
                        false
                    });
                }
            }
        }
    }

    /// Cuts a box region out of the world (every loaded chunk it touches) and returns what it cut away; see
    /// `cut`. (A sawn cut: a big blast's tiles, a big creature's body, the tests.)
    pub(crate) fn carve(&mut self, region: Aabb) -> Carved {
        let mut out = Carved::default();
        let size = region.max - region.min;
        if !(region.min.is_finite() && region.max.is_finite()) || size.min_element() <= 0.0 {
            return out;
        }
        self.carves += 1;
        self.note_full();
        self.cut(region, false, &mut out);
        self.cut_bodies(&[region], (region.min + region.max) / 2.0, &mut out);
        out
    }

    /// Notes the chunks at `PART_CAP` before a carve begins.
    fn note_full(&mut self) {
        self.full = self
            .chunks
            .iter()
            .filter(|(_, ch)| ch.parts.len() >= PART_CAP)
            .map(|(c, _)| *c)
            .collect();
    }

    /// A blasted hole: a blocky ball of `radius` around `center` (`carve::ball`) cut out of the world.
    pub(crate) fn carve_ball(&mut self, center: Vec3, radius: f32) -> Carved {
        let mut out = Carved::default();
        if !center.is_finite() || radius.is_nan() || radius <= 0.0 {
            return out;
        }
        self.carves += 1;
        self.note_full();
        let slabs = carve::ball(center, radius.min(50.0));
        for b in &slabs {
            self.cut(*b, false, &mut out);
        }
        self.cut_bodies(&slabs, center, &mut out);
        out
    }

    /// A cut reaches the falling bodies too: each part is cut where a region meets it (in the body's own
    /// frame: the region's bound there), the pieces cut away are debris; what is left breaks into its
    /// connected groups, which fly free (`Free`) apart from `center` (`KICK`), turning (`KICK_SPIN`); a
    /// tipping body's group at its pivot tips on, and it cracks at the blast's height (`crack`). A group under `LEAST_FLYING` m³ is debris, as is every one
    /// beyond twice `BODY_CAP` bodies.
    fn cut_bodies(&mut self, regions: &[Aabb], center: Vec3, out: &mut Carved) {
        let Some(reach) = bound(regions.iter().copied()) else {
            return;
        };
        let mut born: Vec<Body> = Vec::new();
        for bi in 0..self.bodies.len() {
            let body = &self.bodies[bi];
            if !body.now().iter().any(|b| carve::overlap(b, &reach)) {
                continue;
            }
            let pose = body.pose();
            let inverse = pose.compute_affine().inverse();
            let local: Vec<Aabb> = regions
                .iter()
                .map(|r| moved(r, |p| inverse.transform_point3(p)))
                .collect();
            // The world box of a piece of its frame: its size about where its center lies now.
            let world = |x: &Aabb| {
                let c = pose.transform_point((x.min + x.max) / 2.0);
                let h = (x.max - x.min) / 2.0;
                Aabb {
                    min: c - h,
                    max: c + h,
                }
            };
            let mut cut = false;
            let mut kept: Vec<(Aabb, Mat)> = Vec::new();
            for &(b, m) in &body.parts {
                let mut pieces = vec![b];
                for r in &local {
                    let mut next = Vec::new();
                    for p in pieces {
                        let Some(x) = carve::intersect(&p, r) else {
                            next.push(p);
                            continue;
                        };
                        cut = true;
                        out.pieces.push((world(&x), m.index()));
                        next.extend(
                            carve::subtract(&p, r)
                                .into_iter()
                                .filter(|rest| !carve::sliver(rest, &b)),
                        );
                    }
                    pieces = next;
                }
                kept.extend(pieces.into_iter().map(|p| (p, m)));
            }
            if !cut {
                continue;
            }
            self.broken += 1;
            let boxes: Vec<Aabb> = kept.iter().map(|k| k.0).collect();
            let anchor: Vec<bool> = match body.tip {
                Some(t) => boxes.iter().map(|b| b.min.y <= t.pivot.y + 0.5).collect(),
                None => vec![false; boxes.len()],
            };
            let groups = carve::falling(&boxes, &anchor, 1, &[]);
            let mut flies = vec![false; kept.len()];
            let (axis, spin) = body.spin();
            let mut fly = Vec::new();
            for g in &groups {
                let parts: Vec<(Aabb, Mat)> = g
                    .iter()
                    .map(|&k| {
                        flies[k] = true;
                        kept[k]
                    })
                    .collect();
                let (c, volume) = mass_center(parts.iter().map(|p| &p.0));
                let at = pose.transform_point(c);
                if volume < LEAST_FLYING
                    || self.bodies.len() + born.len() + fly.len() >= 2 * BODY_CAP
                {
                    out.pieces
                        .extend(parts.iter().map(|(b, m)| (world(b), m.index())));
                    continue;
                }
                let away = (at - center).normalize_or(Vec3::Y);
                let vel = body.velocity(at) + away * KICK / (1.0 + volume / 100.0).sqrt();
                // A level axis across the push, for a body that did not turn yet.
                let across = if away.x.abs() >= away.z.abs() {
                    Vec3::NEG_Z * away.x.signum()
                } else {
                    Vec3::X * away.z.signum()
                };
                let axis = if axis == Vec3::ZERO { across } else { axis };
                fly.push((parts, vel, axis));
            }
            let left: Vec<(Aabb, Mat)> = kept
                .iter()
                .zip(&flies)
                .filter(|(_, f)| !**f)
                .map(|(k, _)| *k)
                .collect();
            for (parts, vel, axis) in fly {
                let spin = spin + self.bits.range(-KICK_SPIN, KICK_SPIN);
                born.push(Body::flying(parts, pose, vel, axis, spin));
            }
            let body = &mut self.bodies[bi];
            body.parts = left;
            if let Some(t) = &mut body.tip {
                retip(t, &body.parts);
            }
            body.remesh(&mut self.despawn);
            // A tipping body bends: a blast that holes it snaps it there (once; leaning `BEND_LEAN` rad or
            // more, `CRACK_REST` m of it or more on both sides).
            if let Some(t) = body.tip
                && !body.folded
                && t.angle >= BEND_LEAN
            {
                let at = inverse.transform_point3(center).y;
                if at - t.pivot.y >= CRACK_REST && top_of(body) - at >= CRACK_REST {
                    self.crack(bi, at, None);
                }
            }
        }
        let mut gone = Vec::new();
        self.bodies.retain_mut(|b| {
            if b.parts.is_empty() {
                gone.extend(b.entity.take());
                return false;
            }
            true
        });
        self.despawn.extend(gone);
        self.bodies.extend(born);
    }

    /// A tipping body cracks at height `at` of its own frame: what lies above flies free, the rest tips on
    /// (its mass center and arm worked out again). Cracked by itself the part above moves and turns as it did
    /// (the rest, still pulled over, turns faster: it bends back); cracked on what it leans on at `hinge`, the
    /// part above keeps the speed of its mass center but turns about the hinge, at rest there, so faster the
    /// shorter it is (at most `FOLD_MOST` times): it folds over what stopped the rest. It cracks no more.
    fn crack(&mut self, i: usize, at: f32, hinge: Option<Vec3>) {
        let b = &mut self.bodies[i];
        let Some(mut t) = b.tip else {
            return;
        };
        let (upper, lower): (Vec<(Aabb, Mat)>, Vec<_>) = std::mem::take(&mut b.parts)
            .into_iter()
            .partition(|(p, _)| (p.min.y + p.max.y) / 2.0 > at);
        if upper.is_empty() || lower.is_empty() {
            b.parts = upper.into_iter().chain(lower).collect();
            return;
        }
        b.folded = true;
        self.cracks += 1;
        let pose = t.transform(t.angle);
        let (c, _) = mass_center(upper.iter().map(|p| &p.0));
        let c = pose.transform_point(c);
        let (axis, mut spin) = (t.world_axis(), t.spin);
        let mut vel = t.velocity(c);
        if let Some(q) = hinge {
            let (r, d) = ((c - t.pivot).length(), (c - q).length().max(1.0));
            spin *= (r / d).min(FOLD_MOST);
            vel = (axis * spin).cross(c - q);
        }
        b.parts = lower;
        retip(&mut t, &b.parts);
        b.tip = Some(t);
        b.remesh(&mut self.despawn);
        self.bodies.push(Body::flying(upper, pose, vel, axis, spin));
    }

    /// A tipping body leans on a building at `q` (`h` m up its own frame from the pivot): it crushes it
    /// there, cracks the first time when enough of it stands above (`CRACK_REST`) and loses some of its spin.
    /// True when it is stuck: it breaks up where it is.
    fn crush(&mut self, i: usize, q: Vec3, h: f32) -> bool {
        let b = &mut self.bodies[i];
        let Some(t) = b.tip else {
            return false;
        };
        b.crush = CRUSH_COOL;
        self.crushes += 1;
        let speed = t.velocity(q).length();
        let tall = b.parts.iter().map(|p| p.0.max.y).fold(f32::MIN, f32::max) - t.pivot.y;
        let folded = b.folded;
        let mut out = Carved::default();
        self.note_full();
        for piece in carve::ball(q, (CRUSH_SIZE + CRUSH_GROW * speed).min(CRUSH_MOST)) {
            self.cut(piece, true, &mut out);
        }
        let mut pieces = out.pieces;
        pieces.extend(out.props.into_iter().flatten());
        self.crumbled.push(Crumbled { pieces, speed });
        if !folded && h >= CRACK_REST && tall - h >= CRACK_REST.max(0.25 * tall) {
            self.crack(i, t.pivot.y + h, Some(q));
        }
        let Some(t) = &mut self.bodies[i].tip else {
            return false;
        };
        t.spin *= 1.0 - CRUSH_BRAKE;
        t.spin < STUCK
    }

    /// A tall tipping body whose foot runs into the ground grinds it away: those parts break into debris
    /// (every `CRUSH_COOL` s; in between it sinks into the ground unhindered) and it loses `GRIND_BRAKE` of its
    /// spin. True when it is stuck or nothing is left above its foot: it breaks up where it is.
    fn grind(&mut self, i: usize, hit: &[usize]) -> bool {
        let b = &mut self.bodies[i];
        let Some(t) = &mut b.tip else {
            return true;
        };
        if b.crush > 0.0 {
            return false;
        }
        b.crush = CRUSH_COOL;
        t.spin *= 1.0 - GRIND_BRAKE;
        let (speed, stuck) = (t.spin * t.arm, t.spin < STUCK);
        let pose = t.transform(t.angle);
        let mut pieces = Vec::new();
        let mut k = 0;
        b.parts.retain(|(p, m)| {
            k += 1;
            if !hit.contains(&(k - 1)) {
                return true;
            }
            let c = pose.transform_point((p.min + p.max) / 2.0);
            let h = (p.max - p.min) / 2.0;
            pieces.push((
                Aabb {
                    min: c - h,
                    max: c + h,
                },
                m.index(),
            ));
            false
        });
        let empty = b.parts.is_empty();
        if let Some(t) = &mut b.tip {
            retip(t, &b.parts);
        }
        b.remesh(&mut self.despawn);
        self.crumbled.push(Crumbled { pieces, speed });
        stuck || empty
    }

    /// A free body that ran fast into the standing world smashes what it ran into: the overlaps of its boxes
    /// with it are cut (not the terrain) and thrown as debris; their bound at once when it is at most
    /// `SMASH_MOST` m³, else the `SMASH_CUTS` biggest overlaps.
    fn smash(&mut self, boxes: &[Aabb], speed: f32) {
        let Some(bb) = bound(boxes.iter().copied()) else {
            return;
        };
        let mut world = Vec::new();
        self.standing_touching(&bb, &mut world);
        let mut hits: Vec<Aabb> = boxes
            .iter()
            .flat_map(|b| world.iter().filter_map(|w| carve::intersect(b, w)))
            .collect();
        let Some(all) = bound(hits.iter().copied()) else {
            return;
        };
        if carve::volume(&all) <= SMASH_MOST {
            hits = vec![all];
        } else {
            hits.sort_by(|a, b| carve::volume(b).total_cmp(&carve::volume(a)));
            hits.truncate(SMASH_CUTS);
        }
        let mut out = Carved::default();
        self.note_full();
        for r in hits {
            self.cut(r, true, &mut out);
        }
        let mut pieces = out.pieces;
        pieces.extend(out.props.into_iter().flatten());
        self.crumbled.push(Crumbled { pieces, speed });
    }

    /// A body landing faster than `PUNCH` cuts into what it lands on (not the terrain) under its boxes `now`
    /// that are within `reach` m of what is under them (`rests`): 0.1 m deep per m/s, deeper the heavier it is
    /// (`HEAVY`), at most `PUNCH_MOST` m; one cut for the boxes over the same height. The pieces cut away.
    fn punch(&mut self, body: &Body, now: &[Aabb], reach: f32) -> Vec<(Aabb, usize)> {
        let speed = body.speed;
        if speed <= PUNCH {
            return Vec::new();
        }
        let (_, mass) = mass_center(body.parts.iter().map(|p| &p.0));
        let depth = (0.1 * speed * (1.0 + mass / HEAVY).sqrt()).clamp(0.3, PUNCH_MOST);
        let mut by_height: Vec<(f32, Aabb)> = Vec::new();
        for (b, &rest) in now.iter().zip(&body.rests) {
            if b.min.y - rest >= reach || rest < BEDROCK {
                continue;
            }
            let hit = Aabb {
                min: Vec3::new(b.min.x, rest - depth, b.min.z),
                max: Vec3::new(b.max.x, rest, b.max.z),
            };
            match by_height.iter_mut().find(|(h, _)| (h - rest).abs() < 0.5) {
                Some((_, r)) => *r = bound([*r, hit].into_iter()).unwrap_or(hit),
                None => by_height.push((rest, hit)),
            }
        }
        let mut out = Carved::default();
        if by_height.is_empty() {
            return Vec::new();
        }
        self.note_full();
        for (_, r) in by_height {
            self.cut(r, true, &mut out);
        }
        let mut pieces = out.pieces;
        pieces.extend(out.props.into_iter().flatten());
        pieces
    }

    /// A free body flies `dt`: gravity, its own turn. It lands where a box of it reaches what is under it
    /// or, after `FREE_GRACE` s, where it runs `FREE_DEEP` m into the standing world: turned to the nearest
    /// right angle (axis-aligned again) and lifted out of what it ran into. True when it is gone (landed, or
    /// fell below the bedrock).
    fn fly(&mut self, i: usize, dt: f32) -> bool {
        let g = self.gravity;
        let b = &mut self.bodies[i];
        let Some(f) = &mut b.free else {
            return false;
        };
        f.vel.y -= g * dt;
        f.pos += f.vel * dt;
        f.angle += f.spin * dt;
        f.age += dt;
        b.speed = f.vel.length();
        let (age, low) = (f.age, f.pos.y);
        if low < BEDROCK {
            let body = self.bodies.remove(i);
            self.despawn.extend(body.entity);
            return true;
        }
        let rests = self.rests(&self.bodies[i]);
        let b = &self.bodies[i];
        let now = b.now();
        let gap = now
            .iter()
            .zip(&rests)
            .map(|(b, r)| b.min.y - r)
            .fold(f32::MAX, f32::min);
        let with_mats = |now: Vec<Aabb>, b: &Body| -> Vec<(Aabb, Mat)> {
            now.into_iter()
                .zip(&b.parts)
                .map(|(x, (_, m))| (x, *m))
                .collect()
        };
        let deep = age > FREE_GRACE && self.lift(&with_mats(now, b)) > FREE_DEEP;
        if gap > 0.0 && !deep {
            self.bodies[i].rests = rests;
            return false;
        }
        let mut body = self.bodies.remove(i);
        // Where and how it hit, before it lies down axis-aligned: what it ran into is smashed, what it came
        // down on is punched under every box near it.
        let now = body.now();
        if deep && body.speed > PUNCH {
            self.smash(&now, body.speed);
        }
        body.rests = rests;
        let (_, mass) = mass_center(body.parts.iter().map(|p| &p.0));
        let reach = (0.1 * body.speed * (1.0 + mass / HEAVY).sqrt()).clamp(0.3, PUNCH_MOST);
        let pieces = self.punch(&body, &now, reach);
        if !pieces.is_empty() {
            let speed = body.speed;
            self.crumbled.push(Crumbled { pieces, speed });
        }
        let q = std::f32::consts::FRAC_PI_2;
        let mut turns = 0;
        if let Some(f) = &mut body.free {
            turns = (f.angle / q).round() as i32;
            f.angle = turns as f32 * q;
        }
        let lift = self.lift(&with_mats(body.now(), &body));
        if let Some(f) = &mut body.free {
            f.pos.y += lift;
        }
        body.laid = turns % 2 != 0;
        body.rests = self.rests(&body);
        self.land(body);
        true
    }

    /// Cuts `region` out of every part it overlaps: the part is replaced by what remains of it (`carve::
    /// subtract`; slivers go with the cut). Terrain is cut only down to `BEDROCK` (none when `keep_ground`,
    /// an impact), and where the cut reaches below the street slab the earth under it is made first. A chunk
    /// at `PART_CAP` loses whole parts instead (never its terrain). Props in the region are taken, rooms
    /// mostly carved are dropped; the chunks are queued for a mesh rebuild and a support check.
    fn cut(&mut self, region: Aabb, keep_ground: bool, out: &mut Carved) {
        self.version += 1;
        self.cuts.push(region);
        let (a, b) = (chunk_of(region.min), chunk_of(region.max));
        // One ring more: rubble may lie over its chunk's edge.
        for x in a.x - 1..=b.x + 1 {
            for z in a.y - 1..=b.y + 1 {
                self.cut_chunk(IVec2::new(x, z), &region, keep_ground, out);
            }
        }
    }

    /// `cut` in one chunk.
    fn cut_chunk(&mut self, c: IVec2, region: &Aabb, keep_ground: bool, out: &mut Carved) {
        let Some(ch) = self.chunks.get_mut(&c) else {
            return;
        };
        let mut mask = 0u32;
        let o = c.as_vec2() * CHUNK_SIZE;
        let inside = region.max.x > o.x
            && region.min.x < o.x + CHUNK_SIZE
            && region.max.z > o.y
            && region.min.z < o.y + CHUNK_SIZE;
        // A cut that leaves less than a piece's least thickness of the street slab digs too (a ball's lowest
        // layer may end right at or just above its underside), or the slab's last sliver goes and leaves a
        // hole to the void.
        if inside
            && !keep_ground
            && region.min.y < STREET_BOTTOM + carve::MIN_PIECE
            && ch.dig(c, region)
        {
            mask |= 1 << Mat::Stone.index();
        }
        let cap = ch.parts.len() >= PART_CAP || self.full.contains(&c);
        if !cap && ch.parts.iter().any(|p| carve::overlap(&p.b, region)) {
            mask |= ch.untangle_once();
        }
        let mut kept = Vec::with_capacity(ch.parts.len() + 8);
        for p in std::mem::take(&mut ch.parts) {
            let mut r = *region;
            if p.ground {
                r.min.y = r.min.y.max(BEDROCK);
            }
            if !carve::overlap(&p.b, &r) || (p.ground && (keep_ground || cap)) {
                kept.push(p);
                continue;
            }
            let i = p.mat.index();
            mask |= 1 << i;
            if cap {
                out.pieces.push((p.b, i));
                continue;
            }
            out.pieces
                .extend(carve::intersect(&p.b, &r).map(|x| (x, i)));
            for q in carve::subtract(&p.b, &r) {
                if carve::sliver(&q, &p.b) {
                    out.pieces.push((q, i));
                } else {
                    kept.push(Part { b: q, ..p });
                }
            }
        }
        ch.parts = kept;
        let despawn = &mut self.despawn;
        ch.props.retain(|p| {
            let hit = carve::overlap(&p.bound, region);
            if hit {
                despawn.push(p.root);
                out.props.push(p.parts.clone());
            }
            !hit
        });
        for (k, room) in ch.rooms.iter().enumerate() {
            if let Some(x) = carve::intersect(room, region) {
                ch.room_cut[k] += carve::volume(&x);
            }
        }
        if drop_rooms(ch) {
            mask = ALL_MATS;
        }
        if mask != 0 {
            ch.sync();
            queue_remesh(&mut self.remesh, c, mask);
            queue_settle(&mut self.unsettled, c, *region);
        }
    }

    /// The support check of the queued chunks (`carve::falling`; the parts of the neighbouring chunks that
    /// reach this one hold it like terrain), then the groups that lost their hold start to fall.
    fn settle_chunks(&mut self) {
        for (c, rims) in std::mem::take(&mut self.unsettled) {
            self.settle_chunk(c, &rims);
        }
    }

    /// The support check of one chunk.
    fn settle_chunk(&mut self, c: IVec2, rims: &[Aabb]) {
        let Some(ch) = self.chunks.get(&c) else {
            return;
        };
        let n = ch.parts.len();
        let mut boxes = ch.boxes.clone();
        let mut anchor: Vec<bool> = ch.parts.iter().map(|p| p.ground).collect();
        let o = c.as_vec2() * CHUNK_SIZE;
        let (lo, hi) = (o - 0.01, o + CHUNK_SIZE + 0.01);
        for dx in -1..=1 {
            for dz in -1..=1 {
                if (dx, dz) == (0, 0) {
                    continue;
                }
                let Some(nb) = self.chunks.get(&(c + IVec2::new(dx, dz))) else {
                    continue;
                };
                for b in &nb.boxes {
                    if b.max.x >= lo.x && b.min.x <= hi.x && b.max.z >= lo.y && b.min.z <= hi.y {
                        boxes.push(*b);
                        anchor.push(true);
                    }
                }
            }
        }
        let groups = carve::falling(&boxes, &anchor, self.collapse, rims);
        // Buildings standing on too little tip over (not with collapse 0).
        let mut gone = vec![false; n];
        for &i in groups.iter().flatten() {
            if i < n {
                gone[i] = true;
            }
        }
        let tips = if self.collapse > 0 {
            ch.tips(&gone, rims)
        } else {
            Vec::new()
        };
        if groups.is_empty() && tips.is_empty() {
            return;
        }
        let Some(ch) = self.chunks.get_mut(&c) else {
            return;
        };
        let mut mask = 0u32;
        let mut falling = Vec::new();
        let all = groups
            .iter()
            .map(|g| (g, None))
            .chain(tips.iter().map(|(g, t)| (g, Some(*t))));
        for (g, tip) in all {
            let parts: Vec<(Aabb, Mat)> = g
                .iter()
                .filter(|&&i| i < n)
                .map(|&i| {
                    gone[i] = true;
                    mask |= 1 << ch.parts[i].mat.index();
                    (ch.parts[i].b, ch.parts[i].mat)
                })
                .collect();
            let Some(bb) = bound(parts.iter().map(|p| p.0)) else {
                continue;
            };
            // The rooms of a building that falls go with it.
            for (k, room) in ch.rooms.iter().enumerate() {
                if let Some(x) = carve::intersect(room, &bb) {
                    ch.room_cut[k] += carve::volume(&x);
                }
            }
            falling.push((parts, bb, tip));
        }
        let mut k = 0;
        ch.parts.retain(|_| {
            k += 1;
            !gone[k - 1]
        });
        mask |= ch.untangle_once();
        for (parts, bb, _) in &mut falling {
            let mut own: Vec<Part> = parts
                .iter()
                .map(|&(b, mat)| Part {
                    b,
                    mat,
                    ground: false,
                    rubble: false,
                })
                .collect();
            untangle(&mut own, bb);
            *parts = own.into_iter().map(|p| (p.b, p.mat)).collect();
        }
        if drop_rooms(ch) {
            mask = ALL_MATS;
        }
        ch.sync();
        queue_remesh(&mut self.remesh, c, mask);
        for (parts, bb, tip) in falling {
            self.cuts.push(bb);
            // What leaned on the group in a neighbouring chunk is checked too.
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let nc = c + IVec2::new(dx, dz);
                    let no = nc.as_vec2() * CHUNK_SIZE;
                    let touches = bb.max.x >= no.x - 0.01
                        && bb.min.x <= no.x + CHUNK_SIZE + 0.01
                        && bb.max.z >= no.y - 0.01
                        && bb.min.z <= no.y + CHUNK_SIZE + 0.01;
                    if nc != c && touches && self.chunks.contains_key(&nc) {
                        queue_settle(&mut self.unsettled, nc, bb);
                    }
                }
            }
            self.start_fall(parts, tip);
        }
        self.version += 1;
    }

    /// A group starts to fall (or to tip over); at the cap of bodies it drops to its landing place at once
    /// (one that tips lying on its side).
    fn start_fall(&mut self, parts: Vec<(Aabb, Mat)>, tip: Option<Tip>) {
        let mut body = Body {
            parts,
            drop: 0.0,
            speed: 0.0,
            rests: Vec::new(),
            seen: u64::MAX,
            entity: None,
            tip,
            turn: Transform::IDENTITY,
            laid: false,
            free: None,
            crush: 0.0,
            folded: false,
        };
        if self.bodies.len() < BODY_CAP {
            self.bodies.push(body);
            return;
        }
        body.lay_down(|parts| self.lift(parts));
        body.rests = self.rests(&body);
        let gap = gap(&body);
        if gap > FALL_MOST {
            return;
        }
        body.drop = gap.max(0.0);
        body.speed = (2.0 * self.gravity * body.drop).sqrt();
        self.land(body);
    }

    /// The height of the highest standing top under each box of a body (none: far below).
    fn rests(&self, body: &Body) -> Vec<f32> {
        let now = body.now();
        let Some(bb) = bound(now.iter().copied()) else {
            return Vec::new();
        };
        let (a, b) = (chunk_of(bb.min), chunk_of(bb.max));
        let mut under = Vec::new();
        for x in a.x - 1..=b.x + 1 {
            for z in a.y - 1..=b.y + 1 {
                if let Some(ch) = self.chunks.get(&IVec2::new(x, z)) {
                    under.extend(ch.boxes.iter().filter(|o| {
                        o.min.y < bb.max.y
                            && o.max.x > bb.min.x
                            && o.min.x < bb.max.x
                            && o.max.z > bb.min.z
                            && o.min.z < bb.max.z
                    }));
                }
            }
        }
        let far = -10_000.0;
        if under.is_empty() {
            return vec![far; now.len()];
        }
        let mut grid = carve::Grid::new(&under);
        let mut near = Vec::new();
        now.iter()
            .map(|b| {
                let column = Aabb {
                    min: Vec3::new(b.min.x, far, b.min.z),
                    max: Vec3::new(b.max.x, b.min.y + 0.01, b.max.z),
                };
                grid.near(&column, &mut near);
                near.iter()
                    .map(|&j| &under[j as usize])
                    .filter(|o| {
                        o.max.y <= b.min.y + 0.01
                            && o.max.x > b.min.x + 1e-3
                            && o.min.x < b.max.x - 1e-3
                            && o.max.z > b.min.z + 1e-3
                            && o.min.z < b.max.z - 1e-3
                    })
                    .map(|o| o.max.y)
                    .fold(far, f32::max)
            })
            .collect()
    }

    /// How far boxes must rise to clear what of the standing world they run into (each 5 cm in; at most
    /// `TIP_TALL` m over the highest).
    fn lift(&self, parts: &[(Aabb, Mat)]) -> f32 {
        let Some(bb) = bound(parts.iter().map(|p| p.0)) else {
            return 0.0;
        };
        let mut world = Vec::new();
        self.standing_touching(&bb, &mut world);
        if world.is_empty() {
            return 0.0;
        }
        let mut grid = carve::Grid::new(&world);
        let mut near = Vec::new();
        let inset = Vec3::splat(0.05);
        let mut lift = 0.0f32;
        for (b, _) in parts {
            let b = Aabb {
                min: b.min + inset,
                max: b.max - inset,
            };
            grid.near(&b, &mut near);
            for &j in &near {
                let w = &world[j as usize];
                if carve::overlap(&b, w) {
                    lift = lift.max(w.max.y - b.min.y);
                }
            }
        }
        lift.min(bb.max.y - bb.min.y + TIP_TALL)
    }

    /// What a tipping body runs into: the ground (a terrain box, 5 cm in), and of the buildings (standing
    /// parts, not rubble) the point nearest its pivot along it (the world point and its height over the pivot
    /// in its own frame). Points of its boxes past the edge are checked (their corners and every `TIP_SAMPLE`
    /// m along their sides, turned exactly); points behind the edge only rise.
    fn tip_contact(&self, i: usize) -> Meets {
        let mut meets = Meets::default();
        let body = &self.bodies[i];
        let Some(t) = body.tip else {
            return meets;
        };
        let Some(bb) = bound(body.now().into_iter()) else {
            return meets;
        };
        let (a, z) = (chunk_of(bb.min), chunk_of(bb.max));
        let mut world = Vec::new();
        let mut ground = Vec::new();
        for x in a.x..=z.x {
            for y in a.y..=z.y {
                if let Some(ch) = self.chunks.get(&IVec2::new(x, y)) {
                    for p in &ch.parts {
                        if !p.rubble && carve::overlap(&p.b, &bb) {
                            world.push(p.b);
                            ground.push(p.ground);
                        }
                    }
                }
            }
        }
        if world.is_empty() {
            return meets;
        }
        let mut grid = carve::Grid::new(&world);
        let mut near = Vec::new();
        let tf = t.transform(t.angle);
        let other = 2 - t.axis;
        let steps = |lo: f32, hi: f32| {
            let n = ((hi - lo) / TIP_SAMPLE).ceil().max(1.0) as usize;
            (0..=n).map(move |k| lo + (hi - lo) * k as f32 / n as f32)
        };
        let inset = Vec3::splat(0.05);
        for (k, (b, _)) in body.parts.iter().enumerate() {
            if (b.max[t.axis] - t.pivot[t.axis]) * t.sign <= 0.0 {
                continue;
            }
            for a in steps(b.min[t.axis], b.max[t.axis]) {
                if (a - t.pivot[t.axis]) * t.sign <= 0.0 {
                    continue;
                }
                for o in steps(b.min[other], b.max[other]) {
                    for y in [b.min.y, b.max.y] {
                        let mut p = Vec3::ZERO;
                        p[t.axis] = a;
                        p[other] = o;
                        p.y = y;
                        let q = tf.transform_point(p);
                        grid.near(&Aabb { min: q, max: q }, &mut near);
                        for &j in &near {
                            let w = &world[j as usize];
                            if !(q.cmpgt(w.min + inset).all() && q.cmplt(w.max - inset).all()) {
                                continue;
                            }
                            let h = p.y - t.pivot.y;
                            if ground[j as usize] {
                                meets.ground = true;
                                if meets.grind.last() != Some(&k) {
                                    meets.grind.push(k);
                                }
                            } else if meets.building.is_none_or(|(_, best)| h < best) {
                                meets.building = Some((q, h));
                            }
                        }
                    }
                }
            }
        }
        meets
    }

    /// The falling bodies move `dt` under gravity; one that reaches what is under it lands.
    fn fall(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.bodies.len() {
            if self.bodies[i].parts.is_empty() {
                let body = self.bodies.remove(i);
                self.despawn.extend(body.entity);
                continue;
            }
            if self.bodies[i].free.is_some() {
                if !self.fly(i, dt) {
                    i += 1;
                }
                continue;
            }
            // Tipping: gravity on the mass center turns it faster as it leans further; on its side it falls
            // as any.
            let g = self.gravity;
            let b = &mut self.bodies[i];
            if let Some(t) = &mut b.tip {
                let lean = (t.lean + t.angle).sin().max(0.05);
                t.spin += 0.75 * g * lean / t.arm * dt;
                t.angle += t.spin * dt;
                b.speed = t.spin * t.arm;
                b.crush -= dt;
                let (angle, pivot) = (t.angle, t.pivot);
                // A very tall one cracks at its middle as it leans.
                if !b.folded && angle >= CRACK_LEAN {
                    let top = b.parts.iter().map(|p| p.0.max.y).fold(f32::MIN, f32::max);
                    if top - pivot.y >= CRACK_TALL {
                        self.crack(i, (pivot.y + top) / 2.0, None);
                    }
                }
                let meets = if angle < std::f32::consts::FRAC_PI_2 {
                    self.tip_contact(i)
                } else {
                    Meets::default()
                };
                // Leaning onto the ground early: a tall one grinds its foot away and tips on, another breaks
                // up; stuck in a building it crushes it breaks up too.
                let mut broke = angle < std::f32::consts::FRAC_PI_4 && meets.ground;
                if broke && top_of(&self.bodies[i]) - pivot.y >= GRIND_TALL {
                    broke = self.grind(i, &meets.grind);
                }
                if !broke
                    && let Some((q, h)) = meets.building
                    && self.bodies[i].crush <= 0.0
                {
                    broke = self.crush(i, q, h);
                }
                if broke {
                    // It breaks up where it is (a hard landing, at least `TIP_BREAK` m/s), leaning as it is.
                    let b = &mut self.bodies[i];
                    if let Some(t) = b.tip.take() {
                        b.turn = t.transform(angle);
                        b.speed = (t.spin * t.arm).max(TIP_BREAK);
                        b.seen = u64::MAX;
                    }
                } else if angle < std::f32::consts::FRAC_PI_2 {
                    i += 1;
                    continue;
                } else {
                    let mut body = self.bodies.swap_remove(i);
                    body.lay_down(|parts| self.lift(parts));
                    self.bodies.push(body);
                    let last = self.bodies.len() - 1;
                    self.bodies.swap(i, last);
                }
            }
            if self.bodies[i].seen != self.version {
                let rests = self.rests(&self.bodies[i]);
                let b = &mut self.bodies[i];
                b.rests = rests;
                b.seen = self.version;
            }
            let g = self.gravity;
            let b = &mut self.bodies[i];
            b.speed += g * dt;
            let step = b.speed * dt;
            let gap = gap(b);
            if step >= gap {
                b.drop += gap.max(0.0);
                let body = self.bodies.remove(i);
                self.land(body);
                continue;
            }
            b.drop += step;
            if b.drop > FALL_MOST {
                let body = self.bodies.remove(i);
                self.despawn.extend(body.entity);
                continue;
            }
            i += 1;
        }
        self.moving.clear();
        self.falls.clear();
        for b in &self.bodies {
            let start = self.moving.len();
            self.moving.extend(b.now());
            self.falls.push((start..self.moving.len(), b.motion()));
        }
    }

    /// A body lands: a share of its boxes (30 % slow, more the faster it hit, all from `SHATTER`, none when it
    /// only settles) becomes debris; landing faster than `PUNCH` first cuts into what it landed on (not the
    /// terrain), so a falling floor punches through the floor below; the rest lies as a heap of rubble
    /// (`heap`) in the chunk under each box.
    fn land(&mut self, mut body: Body) {
        self.despawn.extend(body.entity.take());
        let speed = body.speed;
        let share = if speed >= SHATTER {
            1.0
        } else if speed < SETTLE {
            0.0
        } else {
            (0.3 + 0.7 * (speed / SHATTER).powi(2)).clamp(0.3, 1.0)
        };
        let mut debris = Vec::new();
        let now = body.now();
        // The impact before the rubble lies down: it cuts what was hit, never the rubble, which then lies on
        // what is left.
        let hit = self.punch(&body, &now, 0.02);
        if !hit.is_empty() {
            debris.extend(hit);
            body.rests = self.rests(&body);
        }
        let mut kept = Vec::new();
        for ((b, (_, mat)), rest) in now.iter().zip(&body.parts).zip(&body.rests) {
            if self.bits.unit() < share {
                debris.push((*b, mat.index()));
            } else {
                kept.push((*b, *mat, *rest));
            }
        }
        // Landing hard, its walls and pillars fall flat (not a body that lies on its side after tipping).
        if speed >= SETTLE && !body.laid && kept.iter().any(|k| flat(&k.0).is_some()) {
            let lying = Body {
                parts: kept
                    .iter()
                    .map(|k| (flat(&k.0).unwrap_or(k.0), k.1))
                    .collect(),
                drop: 0.0,
                speed,
                rests: Vec::new(),
                seen: 0,
                entity: None,
                tip: None,
                turn: Transform::IDENTITY,
                laid: false,
                free: None,
                crush: 0.0,
                folded: false,
            };
            let rests = self.rests(&lying);
            kept = lying
                .parts
                .into_iter()
                .zip(rests)
                .map(|((b, m), r)| (b, m, r))
                .collect();
        }
        kept.sort_by(|a, b| a.0.min.y.total_cmp(&b.0.min.y));
        let placed = heap(&kept.iter().map(|k| (k.0, k.2)).collect::<Vec<_>>());
        let mut touched: Vec<(IVec2, u32)> = Vec::new();
        for ((b, mat, _), at) in kept.iter().zip(placed) {
            let Some(b) = at else {
                debris.push((*b, mat.index()));
                continue;
            };
            let c = chunk_of((b.min + b.max) / 2.0);
            let Some(ch) = self.chunks.get_mut(&c) else {
                debris.push((b, mat.index()));
                continue;
            };
            ch.parts.push(Part {
                b,
                mat: *mat,
                ground: false,
                rubble: true,
            });
            match touched.iter_mut().find(|t| t.0 == c) {
                Some(t) => t.1 |= 1 << mat.index(),
                None => touched.push((c, 1 << mat.index())),
            }
        }
        let bb = bound(now.iter().copied());
        for (c, mask) in touched {
            if let Some(ch) = self.chunks.get_mut(&c) {
                ch.sync();
            }
            queue_remesh(&mut self.remesh, c, mask);
            if let Some(bb) = bb {
                queue_settle(&mut self.unsettled, c, bb);
            }
        }
        if let Some(bb) = bb {
            self.cuts.push(bb);
        }
        self.version += 1;
        self.crumbled.push(Crumbled {
            pieces: debris,
            speed,
        });
    }

    /// The falling bodies now: their boxes and how they move, for what they hit (the blasts' module).
    pub(crate) fn falling(&self) -> impl Iterator<Item = (&[Aabb], Motion)> {
        self.falls
            .iter()
            .map(|(r, m)| (&self.moving[r.clone()], *m))
    }

    /// How many bodies fall now.
    pub(crate) fn falling_count(&self) -> usize {
        self.bodies.len()
    }

    /// How many of them fly free (broken off or blasted apart).
    pub(crate) fn flying_count(&self) -> usize {
        self.bodies.iter().filter(|b| b.free.is_some()).count()
    }

    /// How many parts the loaded chunks have.
    pub(crate) fn part_count(&self) -> usize {
        self.chunks.values().map(|c| c.parts.len()).sum()
    }

    /// How many parts of the loaded chunks are rubble (landed).
    pub(crate) fn rubble_count(&self) -> usize {
        self.chunks
            .values()
            .map(|c| c.parts.iter().filter(|p| p.rubble).count())
            .sum()
    }

    /// The height of the highest standing part over (x, z), in its chunk.
    pub(crate) fn top(&self, x: f32, z: f32) -> Option<f32> {
        self.chunks
            .get(&chunk_of(Vec3::new(x, 0.0, z)))?
            .boxes
            .iter()
            .filter(|b| b.min.x <= x && x <= b.max.x && b.min.z <= z && z <= b.max.z)
            .map(|b| b.max.y)
            .reduce(f32::max)
    }

    /// A cover spot after a change near it: the escapes that a box now blocks are dropped; it stays when it
    /// still has a floor under it and an escape.
    pub(crate) fn keep_spot(&self, spot: &mut Spot) -> bool {
        let floor = self
            .raycast(spot.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 0.8)
            .is_some_and(|(_, n)| n.y > 0.5);
        // A spot without a floor goes at once: its escapes are not tested (a falling tower moves a hundred
        // spots in one frame).
        if !floor {
            return false;
        }
        let chest = spot.pos + Vec3::Y * 1.2;
        let mut inside = false;
        let at = Aabb {
            min: chest,
            max: chest,
        };
        for ch in self.around(chest) {
            inside |= ch.query(&at, |b| {
                chest.cmpgt(b.min).all() && chest.cmplt(b.max).all()
            });
        }
        if inside {
            return false;
        }
        // The boxes about the spot and its escapes, gathered once for all their sight tests.
        let mut reach = at;
        for p in spot.escapes.iter().flatten() {
            reach.min = reach.min.min(*p);
            reach.max = reach.max.max(*p + Vec3::Y * 2.4);
        }
        reach.min = reach.min.min(spot.pos) - 0.1;
        reach.max += 0.1;
        let mut boxes = Vec::new();
        for ch in self.around(spot.pos) {
            ch.query(&reach, |b| {
                if b.max.cmpgt(reach.min).all() && b.min.cmplt(reach.max).all() {
                    boxes.push(*b);
                }
                false
            });
        }
        spot.escapes.retain(|e| {
            let mut from = spot.pos;
            e.iter().all(|&to| {
                let clear = [0.5, 1.2, 2.3]
                    .iter()
                    .all(|&h| !segment_blocked(&boxes, from + Vec3::Y * h, to + Vec3::Y * h));
                from = to;
                clear
            })
        });
        !spot.escapes.is_empty()
    }

    /// The index of every chunk whose boxes changed is built again: once a frame, however often a chunk was
    /// carved in it (a big blast cuts four tiles a frame, each touching a few chunks).
    fn reindex(&mut self) {
        for ch in self.chunks.values_mut() {
            if ch.index.is_none() {
                ch.index = Some(Index::new(&ch.boxes));
            }
        }
    }

    /// The world is dropped (a new world, a rebuilt city): chunks, bodies and what was queued for them.
    fn clear(&mut self) {
        self.world += 1;
        self.chunks.clear();
        self.bodies.clear();
        self.moving.clear();
        self.falls.clear();
        self.unsettled.clear();
        self.remesh.clear();
        self.despawn.clear();
    }
}

/// Parts that overlap with volume in `zone` (the generator lets thin floors run under walls and stairs, which
/// hides their twin faces until a cut opens them) are made to touch instead: of each pair, the one that falls
/// into fewer pieces is cut by the other (terrain is cut only by terrain; slivers dropped). Returns the bits
/// of the materials changed.
fn untangle(parts: &mut Vec<Part>, zone: &Aabb) -> u32 {
    let mut mask = 0;
    // Only the parts that overlap another take part (found with a grid; a chunk has few such pairs).
    let cand: Vec<usize> = (0..parts.len())
        .filter(|&i| carve::overlap(&parts[i].b, zone))
        .collect();
    let boxes: Vec<Aabb> = cand.iter().map(|&i| parts[i].b).collect();
    let mut grid = carve::Grid::new(&boxes);
    let mut near = Vec::new();
    let mut idx = Vec::new();
    for (k, b) in boxes.iter().enumerate() {
        grid.near(b, &mut near);
        if near
            .iter()
            .any(|&j| j as usize != k && carve::overlap(b, &boxes[j as usize]))
        {
            idx.push(cand[k]);
        }
    }
    let mut gone = vec![false; parts.len()];
    for _ in 0..4 {
        let mut changed = false;
        let mut a = 0;
        while a < idx.len() {
            let i = idx[a];
            a += 1;
            if gone[i] {
                continue;
            }
            for b in a..idx.len() {
                let j = idx[b];
                if gone[j] || !carve::overlap(&parts[i].b, &parts[j].b) {
                    continue;
                }
                let (pi, pj) = (parts[i], parts[j]);
                let (cut_i, cut_j) = (carve::subtract(&pi.b, &pj.b), carve::subtract(&pj.b, &pi.b));
                let victim_i = match (pi.ground, pj.ground) {
                    (true, false) => false,
                    (false, true) => true,
                    _ => cut_i.len() <= cut_j.len(),
                };
                let (v, pieces) = if victim_i { (i, cut_i) } else { (j, cut_j) };
                gone[v] = true;
                mask |= 1 << parts[v].mat.index();
                for q in pieces {
                    if !carve::sliver(&q, &parts[v].b) {
                        idx.push(parts.len());
                        gone.push(false);
                        parts.push(Part { b: q, ..parts[v] });
                    }
                }
                changed = true;
                if victim_i {
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    if gone.iter().any(|&g| g) {
        let mut k = 0;
        parts.retain(|_| {
            k += 1;
            !gone[k - 1]
        });
    }
    mask
}

/// How far a body can still fall before a box of it lands.
fn gap(body: &Body) -> f32 {
    body.parts
        .iter()
        .zip(&body.rests)
        .map(|((b, _), r)| b.min.y - body.drop - r)
        .fold(f32::MAX, f32::min)
}

/// Drops the rooms of a chunk that are mostly carved away or fell (so rubble there is lit as outdoors); true
/// when one was dropped.
fn drop_rooms(ch: &mut Chunk) -> bool {
    let before = ch.rooms.len();
    let (rooms, cut): (Vec<Aabb>, Vec<f32>) = ch
        .rooms
        .iter()
        .zip(&ch.room_cut)
        .filter(|(r, c)| **c < 0.5 * carve::volume(r))
        .map(|(r, c)| (*r, *c))
        .unzip();
    ch.rooms = rooms;
    ch.room_cut = cut;
    ch.rooms.len() != before
}

impl Level {
    /// Whether a level box cuts the segment from `a` to `b` (line of sight). Only the chunks around `b` are
    /// tested, enough for sight lines up to about 60 m beyond their edge.
    pub fn blocked(&self, a: Vec3, b: Vec3) -> bool {
        let (lo, hi, d) = (a.min(b), a.max(b), b - a);
        let hit = |bx: &Aabb| {
            !(bx.max.cmplt(lo).any() || bx.min.cmpgt(hi).any()) && segment_hits(a, d, bx)
        };
        let region = Aabb { min: lo, max: hi };
        self.around(b).any(|ch| ch.query(&region, hit)) || self.moving.iter().any(hit)
    }

    /// Nearest level box the ray `o + t * dir` hits within `max` (the chunks around `o`): distance and face normal.
    pub fn raycast(&self, o: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        self.ray(o, dir, max, true)
    }

    /// As `raycast`, but only what stands: the falling bodies are no ground to rest on.
    pub(crate) fn raycast_still(&self, o: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        self.ray(o, dir, max, false)
    }

    /// The bounds of the falling bodies now (grown by `margin`): what stands or lies there may lose its ground.
    pub(crate) fn falling_zones(&self, margin: f32) -> Vec<Aabb> {
        self.falling()
            .filter_map(|(parts, _)| bound(parts.iter().copied()))
            .map(|b| Aabb {
                min: b.min - margin,
                max: b.max + margin,
            })
            .collect()
    }

    fn ray(&self, o: Vec3, dir: Vec3, max: f32, moving: bool) -> Option<(f32, Vec3)> {
        let end = o + dir * max;
        let region = Aabb {
            min: o.min(end),
            max: o.max(end),
        };
        let mut best: Option<(f32, Vec3)> = None;
        let mut take = |bx: &Aabb| {
            if let Some(h) = ray_box(o, dir, max, bx)
                && best.is_none_or(|b| h.0 < b.0)
            {
                best = Some(h);
            }
            false
        };
        for ch in self.around(o) {
            ch.query(&region, &mut take);
        }
        if moving {
            self.moving.iter().for_each(|bx| {
                take(bx);
            });
        }
        best
    }

    /// The chunks around `p`: its own and the eight next to it, those that are loaded.
    fn around(&self, p: Vec3) -> impl Iterator<Item = &Chunk> {
        let c = chunk_of(p);
        (-1..=1)
            .flat_map(move |dx| (-1..=1).map(move |dz| c + IVec2::new(dx, dz)))
            .filter_map(|k| self.chunks.get(&k))
    }

    /// Copies of the level boxes overlapping the region from `min` to `max` (the chunks around its center),
    /// for searches that test many short segments.
    pub fn boxes_in(&self, min: Vec3, max: Vec3) -> Vec<Aabb> {
        let region = Aabb { min, max };
        let mut out = Vec::new();
        let mut keep = |b: &Aabb| {
            if b.max.cmpgt(min).all() && b.min.cmplt(max).all() {
                out.push(*b);
            }
            false
        };
        for ch in self.around((min + max) / 2.0) {
            ch.query(&region, &mut keep);
        }
        self.moving.iter().for_each(|b| {
            keep(b);
        });
        out
    }

    /// Whether the ground under `p` exists yet (the player waits for it).
    pub fn loaded(&self, p: Vec3) -> bool {
        self.chunks.contains_key(&chunk_of(p))
    }

    /// How many chunks are loaded.
    pub(crate) fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// How many collision boxes the loaded chunks have.
    pub(crate) fn box_count(&self) -> usize {
        self.chunks.values().map(|c| c.boxes.len()).sum()
    }

    /// How many buildings of the loaded chunks pass `keep` (by their style and roof).
    pub(crate) fn building_count(&self, keep: impl Fn(Style, Roof) -> bool) -> usize {
        self.chunks
            .values()
            .flat_map(|c| &c.buildings)
            .filter(|(s, r, ..)| keep(*s, *r))
            .count()
    }

    /// The bounds of the standing parts on a block that reach above `above` m over it (a scripted run's
    /// `dump buildings`: the tall core of a building without its terraces and stairs).
    pub(crate) fn bound_above(&self, block: Vec3, above: f32) -> Option<Aabb> {
        let parts = self.chunks.values().flat_map(|c| &c.parts).filter(|p| {
            let m = (p.b.min + p.b.max) / 2.0;
            !p.ground
                && !p.rubble
                && p.b.max.y > block.y + above
                && (block.x..=block.x + BLOCK).contains(&m.x)
                && (block.z..=block.z + BLOCK).contains(&m.z)
        });
        bound(parts.map(|p| p.b))
    }

    /// The buildings of the loaded chunks that still stand: some part of them above 2 m over their block (a
    /// building blown down to its stubs is none).
    pub(crate) fn standing(&self) -> Vec<Standing> {
        let mut out = Vec::new();
        for ch in self.chunks.values() {
            for (i, &(_, _, block, _)) in ch.buildings.iter().enumerate() {
                if let Some(bound) =
                    bound(ch.parts.iter().filter(|p| in_block(p, block)).map(|p| p.b))
                    && bound.max.y > block.y + 2.0
                {
                    let base = ch.bases.get(i).map_or(&[][..], |b| &b[..]);
                    let now = sections(&ch.parts, block, base.len());
                    let support = neck(&now, base).1;
                    out.push(Standing {
                        block,
                        bound,
                        support,
                    });
                }
            }
        }
        out
    }

    /// The share of its walls the building on whose block `p` lies still stands on (`Standing::support`;
    /// None: no building there).
    pub(crate) fn support_at(&self, p: Vec3) -> Option<f32> {
        let ch = self.chunks.get(&chunk_of(p))?;
        let (i, block) = ch.buildings.iter().enumerate().find_map(|(i, b)| {
            let block = b.2;
            ((block.x..=block.x + BLOCK).contains(&p.x)
                && (block.z..=block.z + BLOCK).contains(&p.z))
            .then_some((i, block))
        })?;
        let base = ch.bases.get(i)?;
        Some(neck(&sections(&ch.parts, block, base.len()), base).1)
    }

    /// Every loaded building: its block's low corner (x, terrace height, z) and its far corner on the ground
    /// plan (a teleport's roof).
    pub(crate) fn buildings(&self) -> Vec<(Vec3, Vec2)> {
        self.chunks
            .values()
            .flat_map(|c| &c.buildings)
            .map(|b| (b.2, b.3))
            .collect()
    }

    /// The pits' holes of the loaded chunks, from the street down to their floors (a teleport's pit).
    pub(crate) fn pits(&self) -> Vec<Aabb> {
        self.chunks
            .values()
            .flat_map(|c| c.voids.iter().copied())
            .collect()
    }

    /// The block (low corner: x, terrace height, z) of the loaded building nearest to `p` that passes `keep`
    /// and the building's far corner on the ground plan (a scripted run's `tp-to`).
    pub(crate) fn building_near(
        &self,
        p: Vec3,
        keep: impl Fn(Style, Roof) -> bool,
    ) -> Option<(Vec3, Vec2)> {
        let middle = |c: Vec3| c + Vec3::new(BLOCK / 2.0, 0.0, BLOCK / 2.0);
        self.chunks
            .values()
            .flat_map(|c| &c.buildings)
            .filter(|(s, r, ..)| keep(*s, *r))
            .map(|b| (b.2, b.3))
            .min_by(|a, b| {
                let d = |c: Vec3| (middle(c) - p).with_y(0.0).length();
                d(a.0).total_cmp(&d(b.0))
            })
    }
}

/// First hit of the ray `o + t * dir` (dir normalized, 0 < t < max) on the box: distance and the outward
/// normal of the face it enters through. A ray starting inside the box doesn't hit it.
pub(crate) fn ray_box(o: Vec3, dir: Vec3, max: f32, bx: &Aabb) -> Option<(f32, Vec3)> {
    let (mut t0, mut t1) = (0.0f32, max);
    let mut normal = Vec3::ZERO;
    for i in 0..3 {
        if dir[i].abs() < 1e-6 {
            if o[i] <= bx.min[i] || o[i] >= bx.max[i] {
                return None;
            }
            continue;
        }
        let (u, v) = ((bx.min[i] - o[i]) / dir[i], (bx.max[i] - o[i]) / dir[i]);
        let (near, far) = (u.min(v), u.max(v));
        if near > t0 {
            t0 = near;
            normal = Vec3::ZERO;
            normal[i] = -dir[i].signum();
        }
        t1 = t1.min(far);
        if t0 > t1 {
            return None;
        }
    }
    (normal != Vec3::ZERO).then_some((t0, normal))
}

/// Whether one of `boxes` cuts the segment from `a` to `b`.
pub(crate) fn segment_blocked(boxes: &[Aabb], a: Vec3, b: Vec3) -> bool {
    let (lo, hi, d) = (a.min(b), a.max(b), b - a);
    boxes
        .iter()
        .any(|bx| !(bx.max.cmplt(lo).any() || bx.min.cmpgt(hi).any()) && segment_hits(a, d, bx))
}

/// Slab test: does `a + t * d` for t in 0..1 pass through the box?
fn segment_hits(a: Vec3, d: Vec3, bx: &Aabb) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for i in 0..3 {
        if d[i].abs() < 1e-6 {
            if a[i] <= bx.min[i] || a[i] >= bx.max[i] {
                return false;
            }
        } else {
            let (u, v) = ((bx.min[i] - a[i]) / d[i], (bx.max[i] - a[i]) / d[i]);
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
            if t0 >= t1 {
                return false;
            }
        }
    }
    true
}

/// A cover spot (feet), and its escapes: each a list of waypoints to a place out of sight from some side; a
/// rival there picks the one that ends hidden from its threat.
#[derive(Clone)]
pub(crate) struct Spot {
    pub(crate) pos: Vec3,
    pub(crate) escapes: Vec<Vec<Vec3>>,
    pub(crate) kind: SpotKind,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SpotKind {
    /// Behind a window; escapes: a step aside behind the wall next to the window, or deeper into the room.
    Window,
    /// Outside, pressed to a wall right at a building corner; escapes: around the corner, or back along
    /// its wall (hidden from the other side).
    Corner,
    /// On the roof at a parapet corner; escapes back from the edge.
    Roof,
}

/// Blocks per chunk side, chunk size in meters, chunks kept loaded around the player (square radius),
/// chunks generated per frame while walking (the first load at startup has no limit).
pub(crate) const CHUNK: i32 = 2;
pub(crate) const CHUNK_SIZE: f32 = CHUNK as f32 * PITCH;
const LOAD_RADIUS: i32 = 2;
const LOADS_PER_FRAME: usize = 1;

/// Random seed from the clock: every start is a different world. A scripted run (or `--seed`) has a fixed one.
fn world_seed() -> u64 {
    if let Some(seed) = crate::script::seed() {
        return seed;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

fn chunk_of(p: Vec3) -> IVec2 {
    IVec2::new(
        (p.x / CHUNK_SIZE).floor() as i32,
        (p.z / CHUNK_SIZE).floor() as i32,
    )
}

#[derive(Component)]
pub(crate) struct LevelPart;

/// Block size and pitch (block + street); streets run along x, z = k * PITCH, so (0, 0) is a crossing.
pub(crate) const BLOCK: f32 = 22.0;
pub(crate) const PITCH: f32 = 30.0;
const STREET: f32 = PITCH - BLOCK;
/// Story height, outer wall thickness, stair step rise and run.
pub(crate) const FH: f32 = 3.5;
pub(crate) const T: f32 = 0.3;
const RISE: f32 = 0.25;
const RUN: f32 = 0.3;
const TERRACE: f32 = 1.5;
/// Width of one stair lane (a stairwell has two).
pub(crate) const LANE: f32 = 1.4;
/// Largest height difference a passage can bridge with stairs over one street (steps of at least 0.28 m).
const MAX_PASSAGE_RISE: f32 = 7.0;

#[derive(Clone, Copy)]
enum Mat {
    Asphalt,
    Paving,
    Grass,
    Stair,
    Trunk,
    Leaves,
    Water,
    Stone,
    Interior,
    Metal,
    /// Random per world: floor and outer wall styles (texture kind, pattern seed, color, tile size).
    Floor(u8),
    Wall(u8),
}

const FIXED: usize = 10;
const FLOORS: u8 = 4;
const WALLS: u8 = 16;
const MATS: usize = FIXED + FLOORS as usize + WALLS as usize;

impl Mat {
    fn index(self) -> usize {
        match self {
            Mat::Asphalt => 0,
            Mat::Paving => 1,
            Mat::Grass => 2,
            Mat::Stair => 3,
            Mat::Trunk => 4,
            Mat::Leaves => 5,
            Mat::Water => 6,
            Mat::Stone => 7,
            Mat::Interior => 8,
            Mat::Metal => 9,
            Mat::Floor(i) => FIXED + i as usize,
            Mat::Wall(i) => FIXED + FLOORS as usize + i as usize,
        }
    }
}

/// Fixed materials by index: color tint, texture, texture tile size in meters, roughness.
fn fixed_look(i: usize) -> ([f32; 3], Tex, f32, f32) {
    [
        ([0.34, 0.34, 0.36], Tex::Asphalt, 4.0, 0.95),
        ([0.78, 0.74, 0.68], Tex::Tiles, 4.0, 0.85),
        ([0.38, 0.62, 0.3], Tex::Grass, 3.0, 0.95),
        ([0.72, 0.72, 0.72], Tex::Concrete, 2.0, 0.9),
        ([0.45, 0.3, 0.18], Tex::Bark, 1.0, 0.95),
        ([0.32, 0.56, 0.26], Tex::Leaves, 2.0, 0.9),
        ([0.3, 0.52, 0.82], Tex::Water, 3.0, 0.08),
        ([0.78, 0.75, 0.7], Tex::Stone, 4.0, 0.9),
        ([0.93, 0.9, 0.84], Tex::Plaster, 4.0, 0.9),
        ([0.3, 0.3, 0.33], Tex::Concrete, 2.0, 0.4),
    ][i]
}

#[derive(Resource)]
pub(crate) struct Palette {
    mats: Vec<Handle<StandardMaterial>>,
    /// The same materials for faces inside buildings: ambient light cut to `INDOOR_AMBIENT`.
    indoor: Vec<Handle<StandardMaterial>>,
    /// Each material as the world's seed made it, for the city's look (`paint_city`).
    natural: Vec<Natural>,
    /// The texture images made so far, by kind and pattern seed.
    textures: HashMap<(Tex, u32), Handle<Image>>,
    /// Texture tile size in meters per material index.
    scales: Vec<f32>,
    /// Unit cube for props, scaled per part.
    cube: Handle<Mesh>,
    /// Odd colors a prop can turn into behind the player's back.
    crazy: Vec<Handle<StandardMaterial>>,
    /// The outdoor materials of each other climate (`Climate::OTHERS` order): a tinted copy where the climate
    /// tints the material (`climate_color`), else the shared one.
    climates: Vec<Vec<Handle<StandardMaterial>>>,
    /// The kinds of leaves (`LEAF_KINDS`) of the normal climate, then of each other climate (tinted like its
    /// own leaves); the first kind is the climate's own leaves material.
    leaves: Vec<Vec<Handle<StandardMaterial>>>,
}

impl Palette {
    /// The outdoor materials of a climate, by material index.
    fn outdoor(&self, climate: Climate) -> &[Handle<StandardMaterial>] {
        match climate.index() {
            Some(i) => &self.climates[i],
            None => &self.mats,
        }
    }

    /// A kind of leaves (`LEAF_KINDS`) in a climate.
    fn leaves(&self, climate: Climate, kind: usize) -> Handle<StandardMaterial> {
        let kinds = &self.leaves[climate.index().map_or(0, |i| i + 1)];
        kinds[kind.min(kinds.len() - 1)].clone()
    }

    /// The shared material of a material index (a carved piece's, for its debris); out of range: stone.
    pub(crate) fn material(&self, i: usize) -> Handle<StandardMaterial> {
        self.mats
            .get(i)
            .unwrap_or(&self.mats[Mat::Stone.index()])
            .clone()
    }

    /// The shared unit cube (props and debris are scaled copies of it).
    pub(crate) fn cube(&self) -> Handle<Mesh> {
        self.cube.clone()
    }
}

fn setup_palette(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut textures: HashMap<(Tex, u32), Handle<Image>> = HashMap::new();
    let mut texture = |tex: Tex, seed: u32| {
        textures
            .entry((tex, seed))
            .or_insert_with(|| images.add(textures::image(tex, seed)))
            .clone()
    };
    let mut rng = Rng(world_seed() ^ 0xA5A5);
    let mut mats = Vec::with_capacity(MATS);
    let mut scales = Vec::with_capacity(MATS);
    let mut natural = Vec::with_capacity(MATS);
    for i in 0..MATS {
        let (color, tex, seed, scale, roughness) = if i < FIXED {
            let (c, tex, scale, roughness) = fixed_look(i);
            (Color::srgb(c[0], c[1], c[2]), tex, 0, scale, roughness)
        } else {
            let floor = i < FIXED + FLOORS as usize;
            let kinds: &[Tex] = if floor {
                &textures::FLOOR_KINDS
            } else {
                &textures::WALL_KINDS
            };
            let tex = kinds[rng.below(kinds.len() as u32) as usize];
            let color = Color::hsl(
                rng.range(0.0, 360.0),
                rng.range(0.1, 0.6),
                rng.range(0.45, 0.8),
            );
            let scale = if floor {
                rng.range(2.0, 4.0)
            } else {
                rng.range(2.0, 6.0)
            };
            (
                color,
                tex,
                1 + rng.below(1 << 20),
                scale,
                rng.range(0.5, 0.95),
            )
        };
        mats.push(materials.add(StandardMaterial {
            base_color: color,
            base_color_texture: Some(texture(tex, seed)),
            perceptual_roughness: roughness,
            ..default()
        }));
        scales.push(scale);
        natural.push(Natural {
            color,
            tex,
            seed,
            roughness,
        });
    }
    let leaves = texture(Tex::Leaves, 0);
    // A 1x1 occlusion map: the shader multiplies only ambient (indirect) light by it, so the sun through a
    // window still lights a room fully while the rest of it stays in shade.
    let shade = images.add(Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[(INDOOR_AMBIENT * 255.0) as u8],
        TextureFormat::R8Unorm,
        RenderAssetUsages::default(),
    ));
    let indoor = mats
        .iter()
        .map(|m| {
            let mut mat = materials.get(m).expect("material just added").clone();
            mat.occlusion_texture = Some(shade.clone());
            // A faint glow of its own (textured like the surface), so rooms are never fully dark. Scaled by
            // the camera exposure like the lights (Bevy's default weight 0 shows it as raw HDR, far too bright).
            mat.emissive = mat.base_color.to_linear() * INDOOR_GLOW;
            mat.emissive_texture = mat.base_color_texture.clone();
            mat.emissive_exposure_weight = 1.0;
            materials.add(mat)
        })
        .collect();
    // Each other climate's outdoor materials: tinted copies of those it tints.
    let climates: Vec<Vec<Handle<StandardMaterial>>> = Climate::OTHERS
        .iter()
        .map(|&climate| {
            mats.iter()
                .enumerate()
                .map(|(i, m)| {
                    let mut mat = materials.get(m).expect("material just added").clone();
                    match climate_color(i, mat.base_color, climate) {
                        Some(c) => {
                            mat.base_color = c;
                            materials.add(mat)
                        }
                        None => m.clone(),
                    }
                })
                .collect()
        })
        .collect();
    // The kinds of leaves of every climate: copies of its leaves in each kind's colour, tinted like them.
    let leaves_of = |own: &Handle<StandardMaterial>,
                     climate: Option<Climate>,
                     materials: &mut Assets<StandardMaterial>| {
        let mut kinds = vec![own.clone()];
        for c in &LEAF_KINDS[1..] {
            let mut mat = materials.get(own).expect("material just added").clone();
            let color = Color::srgb(c[0], c[1], c[2]);
            mat.base_color = climate
                .and_then(|climate| climate_color(Mat::Leaves.index(), color, climate))
                .unwrap_or(color);
            kinds.push(materials.add(mat));
        }
        kinds
    };
    let mut leaf_kinds = vec![leaves_of(&mats[Mat::Leaves.index()], None, &mut materials)];
    for (i, &climate) in Climate::OTHERS.iter().enumerate() {
        let own: &Vec<Handle<StandardMaterial>> = &climates[i];
        leaf_kinds.push(leaves_of(
            &own[Mat::Leaves.index()],
            Some(climate),
            &mut materials,
        ));
    }
    let crazy = [
        (0.85, 0.2, 0.15),
        (0.55, 0.25, 0.75),
        (0.95, 0.75, 0.15),
        (0.2, 0.8, 0.85),
        (0.95, 0.45, 0.7),
        (0.95, 0.95, 0.95),
    ]
    .iter()
    .map(|&(r, g, b)| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            base_color_texture: Some(leaves.clone()),
            perceptual_roughness: 0.9,
            ..default()
        })
    })
    .collect();
    commands.insert_resource(Palette {
        mats,
        indoor,
        natural,
        textures,
        scales,
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        crazy,
        climates,
        leaves: leaf_kinds,
    });
}

/// A material's colour in a climate (None: the climate leaves it as it is): mixed toward the climate's colour
/// by its share for the material's kind (`districts::Tint`); the crowns toward their own.
fn climate_color(i: usize, color: Color, climate: Climate) -> Option<Color> {
    let t = climate.tint();
    let (to, share) = match i {
        0 => (t.color, t.streets),
        1 => (t.color, t.paving),
        2 => (t.color, t.grass),
        3 => (t.color, t.stairs),
        5 => t.leaves,
        7 => (t.color, t.stone),
        i if (FIXED..FIXED + FLOORS as usize).contains(&i) => (t.color, t.floors),
        _ => return None,
    };
    if share <= 0.0 {
        return None;
    }
    let c = color.to_srgba();
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Some(Color::srgba(
        mix(c.red, to[0]),
        mix(c.green, to[1]),
        mix(c.blue, to[2]),
        c.alpha,
    ))
}

/// A random street crossing within 2.4 km of the origin, to start a world at (`player::SPAWN` in a scripted
/// run).
fn home_of(rng: &mut Rng) -> Vec3 {
    if crate::script::on() {
        return crate::player::SPAWN;
    }
    let mut at = || (rng.below(161) as f32 - 80.0) * PITCH;
    Vec3::new(at(), crate::player::SPAWN.y, at())
}

fn initial_load(
    mut commands: Commands,
    palette: Res<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut level: ResMut<Level>,
) {
    let home = level.home;
    stream(
        &mut level,
        &mut commands,
        &mut meshes,
        &palette,
        home,
        usize::MAX,
    );
}

fn stream_chunks(
    mut commands: Commands,
    palette: Res<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut level: ResMut<Level>,
    player: Single<&Transform, With<Player>>,
) {
    stream(
        &mut level,
        &mut commands,
        &mut meshes,
        &palette,
        player.translation,
        LOADS_PER_FRAME,
    );
}

/// Unloads chunks more than one ring beyond the radius (the margin stops flicker on a chunk border), then
/// generates up to `max_loads` missing chunks inside the radius, nearest first.
fn stream(
    level: &mut Level,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    palette: &Palette,
    pos: Vec3,
    max_loads: usize,
) {
    let center = chunk_of(pos);
    let far: Vec<IVec2> = level
        .chunks
        .keys()
        .filter(|&&c| (c - center).abs().max_element() > LOAD_RADIUS + 1)
        .copied()
        .collect();
    for c in far {
        if let Some(chunk) = level.chunks.remove(&c) {
            let meshes = chunk.meshes.iter().flatten().flatten().copied();
            for e in meshes.chain(chunk.props.iter().map(|p| p.root)) {
                commands.entity(e).despawn();
            }
        }
    }
    let mut missing: Vec<IVec2> = (-LOAD_RADIUS..=LOAD_RADIUS)
        .flat_map(|dx| (-LOAD_RADIUS..=LOAD_RADIUS).map(move |dz| center + IVec2::new(dx, dz)))
        .filter(|c| !level.chunks.contains_key(c))
        .collect();
    missing.sort_by_key(|&c| (c - center).length_squared());
    for c in missing.into_iter().take(max_loads) {
        let visit = level.visits.entry(c).or_default();
        let seed = chunk_seed(level.seed, c, level.epoch, *visit);
        *visit += 1;
        // The district's settings and look (`districts`).
        let area = crate::districts::area_at(level.area_seed, c, level.city.districts);
        let city = level.city.in_area(area);
        let Made {
            parts,
            ground,
            voids,
            props,
            spots,
            rooms,
            artifacts,
            buildings,
        } = generate(seed, c, &city);
        let parts = parts
            .into_iter()
            .zip(ground)
            .map(|((b, mat), ground)| Part {
                b,
                mat,
                ground,
                rubble: false,
            })
            .collect();
        let mut chunk = Chunk::of(parts, rooms, voids);
        chunk.climate = area.climate();
        chunk.set_buildings(buildings);
        mesh_chunk(&mut chunk, ALL_MATS, commands, meshes, palette);
        let mats = palette.outdoor(chunk.climate);
        for prop in props {
            let leaves = palette.leaves(chunk.climate, prop.leaf);
            let mut crowns = Vec::new();
            let children: Vec<Entity> = prop
                .parts
                .iter()
                .map(|(b, mat)| {
                    let leafy = matches!(mat, Mat::Leaves);
                    let material = if leafy {
                        leaves.clone()
                    } else {
                        mats[mat.index()].clone()
                    };
                    let e = commands
                        .spawn((
                            Mesh3d(palette.cube.clone()),
                            MeshMaterial3d(material),
                            Transform::from_translation((b.min + b.max) / 2.0)
                                .with_scale(b.max - b.min),
                        ))
                        .id();
                    if leafy {
                        crowns.push(e);
                    }
                    e
                })
                .collect();
            let boxes: Vec<Aabb> = prop.parts.iter().map(|(b, _)| *b).collect();
            let reach = reach_of(&prop.parts);
            let world: Vec<(Aabb, usize)> = prop
                .parts
                .iter()
                .map(|(b, m)| {
                    let b = Aabb {
                        min: b.min + prop.base,
                        max: b.max + prop.base,
                    };
                    (b, m.index())
                })
                .collect();
            let root = commands
                .spawn((
                    Transform::from_translation(prop.base),
                    Visibility::default(),
                    PropState {
                        boxes,
                        children: children.clone(),
                        reach,
                        crowns,
                        leaves,
                    },
                    LevelPart,
                ))
                .add_children(&children)
                .id();
            let bound = bound(world.iter().map(|p| p.0)).unwrap_or(Aabb {
                min: prop.base,
                max: prop.base,
            });
            chunk.props.push(ChunkProp {
                root,
                bound,
                parts: world,
            });
        }
        level.chunks.insert(c, chunk);
        level.rival_spots.push(spots.clone());
        level.new_supplies.push((c, seed, spots, artifacts.clone()));
        level.new_artifacts.extend(artifacts);
        level.new_chunks.push((c, seed));
    }
}

/// A changed building setting, or the player's wish to rebuild the city (`Level::repair`): the loaded world is
/// generated anew around the player with it (the epoch counts up so the player, other players and artifacts start
/// over), the nearest chunks at once, the others streamed.
fn rebuild_city(
    tuning: Res<Tuning>,
    mut commands: Commands,
    parts: Query<Entity, With<LevelPart>>,
    palette: Res<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut level: ResMut<Level>,
    player: Single<&Transform, With<Player>>,
) {
    let city = City::of(&tuning);
    if city == level.city && !level.repair {
        return;
    }
    level.repair = false;
    level.city = city;
    for e in &parts {
        commands.entity(e).despawn();
    }
    level.clear();
    level.epoch += 1;
    // The player's chunk and its neighbours at once (the ground under the player); the rest streams in at
    // `LOADS_PER_FRAME`, so a heavy form (60-floor towers) does not stall one frame with all 25 chunks.
    stream(
        &mut level,
        &mut commands,
        &mut meshes,
        &palette,
        player.translation,
        REBUILD_AT_ONCE,
    );
}

/// Chunks a rebuild generates in its own frame: the player's chunk and the 8 around it.
const REBUILD_AT_ONCE: usize = 9;

/// N drops the whole world; it is generated anew around a new random start place (`Level::home`, with a new
/// districts' map; not in a scripted run), where the player module puts the player.
pub(crate) fn regenerate(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    parts: Query<Entity, With<LevelPart>>,
    palette: Res<Palette>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut level: ResMut<Level>,
) {
    if !keys.just_pressed(KeyCode::KeyN) {
        return;
    }
    for e in &parts {
        commands.entity(e).despawn();
    }
    level.clear();
    if !crate::script::on() {
        level.home = home_of(&mut level.rng);
        level.area_seed = level.rng.next();
    }
    let home = level.home;
    stream(
        &mut level,
        &mut commands,
        &mut meshes,
        &palette,
        home,
        usize::MAX,
    );
}

/// The boxes of the parts of these materials by material, each with its faces that other parts cover
/// (`carve::hidden_faces`: never seen, left out of the mesh).
fn mesh_groups(parts: &[Part], mask: u32) -> Vec<Vec<(Aabb, u8)>> {
    let all: Vec<Aabb> = parts.iter().map(|p| p.b).collect();
    let hidden = carve::hidden_faces(&all, |i| mask & (1 << parts[i].mat.index()) != 0);
    let mut groups: Vec<Vec<(Aabb, u8)>> = vec![Vec::new(); MATS];
    for (p, h) in parts.iter().zip(hidden) {
        if mask & (1 << p.mat.index()) != 0 {
            groups[p.mat.index()].push((p.b, h));
        }
    }
    groups
}

/// The mesh entities of these materials of a chunk are made anew from its parts (outdoor and indoor faces,
/// covered faces left out; a material with no faces left has none).
fn mesh_chunk(
    chunk: &mut Chunk,
    mask: u32,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    palette: &Palette,
) {
    let groups = mesh_groups(&chunk.parts, mask);
    for (i, boxes) in groups.iter().enumerate() {
        if mask & (1 << i) == 0 {
            continue;
        }
        let scale = palette.scales[i];
        for (k, (inside, mats)) in [
            (false, palette.outdoor(chunk.climate)),
            (true, &palette.indoor[..]),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(old) = chunk.meshes[i][k].take() {
                commands.entity(old).despawn();
            }
            let rooms = &chunk.rooms;
            let Some(mesh) = box_mesh(boxes, scale, |face| indoor(rooms, face) == inside) else {
                continue;
            };
            chunk.meshes[i][k] = Some(
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(mats[i].clone()),
                        LevelPart,
                    ))
                    .id(),
            );
        }
    }
}

/// The root of a falling body's meshes (moved down as it falls).
#[derive(Component)]
struct BodyMesh;

/// The destructible world's frame: the settings it needs, the support checks of the chunks changed, the
/// falling bodies (moved, landed), the news for the other modules (`WorldCut`, `Crumbled`), the bodies'
/// meshes, and at most `REMESH_PER_FRAME` chunk mesh rebuilds.
#[allow(clippy::too_many_arguments)]
fn settle(
    time: Res<Time>,
    tuning: Res<Tuning>,
    mut level: ResMut<Level>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    palette: Res<Palette>,
    mut news: (MessageWriter<WorldCut>, MessageWriter<Crumbled>),
    mut roots: Query<&mut Transform, With<BodyMesh>>,
) {
    level.gravity = FALL_G * tuning.get(Knob::Gravity);
    level.collapse = tuning.get(Knob::Collapse).round().clamp(0.0, 2.0) as u8;
    level.settle_chunks();
    level.fall(time.delta_secs().min(1.0 / 20.0));
    level.reindex();
    let level = &mut *level;
    for e in level.despawn.drain(..) {
        if let Ok(mut ec) = commands.get_entity(e) {
            ec.despawn();
        }
    }
    for r in level.cuts.drain(..) {
        news.0.write(WorldCut(r));
    }
    for c in level.crumbled.drain(..) {
        news.1.write(c);
    }
    for body in &mut level.bodies {
        let place = body.place();
        if let Some(e) = body.entity {
            if let Ok(mut tf) = roots.get_mut(e) {
                *tf = place;
            }
            continue;
        }
        let all: Vec<Aabb> = body.parts.iter().map(|(b, _)| *b).collect();
        let hidden = carve::hidden_faces(&all, |_| true);
        let mut groups: Vec<Vec<(Aabb, u8)>> = vec![Vec::new(); MATS];
        for ((b, m), h) in body.parts.iter().zip(hidden) {
            groups[m.index()].push((*b, h));
        }
        let children: Vec<Entity> = groups
            .iter()
            .enumerate()
            .filter_map(|(i, boxes)| {
                let mesh = box_mesh(boxes, palette.scales[i], |_| true)?;
                Some(
                    commands
                        .spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(palette.mats[i].clone()),
                        ))
                        .id(),
                )
            })
            .collect();
        let root = commands
            .spawn((place, Visibility::default(), BodyMesh, LevelPart))
            .add_children(&children)
            .id();
        body.entity = Some(root);
    }
    for _ in 0..REMESH_PER_FRAME {
        if level.remesh.is_empty() {
            break;
        }
        let (c, mask) = level.remesh.remove(0);
        if let Some(ch) = level.chunks.get_mut(&c) {
            mesh_chunk(ch, mask, &mut commands, &mut meshes, &palette);
        }
    }
}

#[derive(Component)]
pub(crate) struct PropState {
    /// Part boxes relative to the prop origin, before its transform.
    boxes: Vec<Aabb>,
    children: Vec<Entity>,
    /// How far its boxes reach from its origin on the ground plan, before its transform.
    reach: f32,
    /// Its leafy parts (a tree's crowns, a bush; none for a bench).
    crowns: Vec<Entity>,
    /// Its leaves' own material (its kind of leaves in its district), which a crown goes back to.
    leaves: Handle<StandardMaterial>,
}

impl PropState {
    /// Whether it is a tree (it has leaves; a bench has none).
    pub(crate) fn is_tree(&self) -> bool {
        !self.crowns.is_empty()
    }
}

/// World boxes of the props near the player (within 15 m of their reach), rebuilt every frame (props move
/// and change size).
#[derive(Resource)]
pub struct PropBoxes(pub Vec<Aabb>);

/// The trunks of the loaded trees (world boxes), cover for the other players (`rivals`); gathered every
/// `TRUNKS_EVERY` s.
#[derive(Resource, Default)]
pub(crate) struct TreeTrunks {
    pub(crate) boxes: Vec<Aabb>,
    wait: f32,
}

const TRUNKS_EVERY: f32 = 0.5;

impl TreeTrunks {
    /// Whether a trunk is in the way from `a` to `b`.
    pub(crate) fn blocked(&self, a: Vec3, b: Vec3) -> bool {
        let d = b - a;
        self.boxes.iter().any(|t| segment_hits(a, d, t))
    }
}

fn tree_trunks(
    time: Res<Time>,
    props: Query<(&PropState, &Transform)>,
    mut out: ResMut<TreeTrunks>,
) {
    out.wait -= time.delta_secs();
    if out.wait > 0.0 {
        return;
    }
    out.wait = TRUNKS_EVERY;
    out.boxes = props
        .iter()
        .filter(|(prop, _)| prop.is_tree())
        .filter_map(|(prop, tf)| {
            let b = prop.boxes.first()?;
            let (min, max) = (0..8)
                .map(|i| {
                    tf.transform_point(Vec3::new(
                        if i & 1 == 0 { b.min.x } else { b.max.x },
                        if i & 2 == 0 { b.min.y } else { b.max.y },
                        if i & 4 == 0 { b.min.z } else { b.max.z },
                    ))
                })
                .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), c| (lo.min(c), hi.max(c)));
            Some(Aabb { min, max })
        })
        .collect();
}

pub(crate) fn prop_boxes(
    props: Query<(&PropState, &Transform)>,
    player: Single<&Transform, With<Player>>,
    mut out: ResMut<PropBoxes>,
) {
    out.0.clear();
    for (prop, tf) in &props {
        let near = 15.0 + prop.reach * tf.scale.max_element();
        if tf.translation.distance_squared(player.translation) > near * near {
            continue;
        }
        for b in &prop.boxes {
            let corners = (0..8).map(|i| {
                let c = Vec3::new(
                    if i & 1 == 0 { b.min.x } else { b.max.x },
                    if i & 2 == 0 { b.min.y } else { b.max.y },
                    if i & 4 == 0 { b.min.z } else { b.max.z },
                );
                tf.transform_point(c)
            });
            let (min, max) =
                corners.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), c| (lo.min(c), hi.max(c)));
            out.0.push(Aabb { min, max });
        }
    }
}

/// How the tree crowns look, set by voice or text commands: one colour for all (None: normal, changing at
/// random) and whether props change at all. `tree_look` applies a change to every crown, and to the crowns of
/// chunks generated later.
#[derive(Resource)]
pub(crate) struct TreeLook {
    pub(crate) color: Option<Color>,
    pub(crate) haunted: bool,
    /// The colour was changed and is not applied yet.
    pub(crate) dirty: bool,
}

impl Default for TreeLook {
    fn default() -> Self {
        TreeLook {
            color: None,
            haunted: true,
            dirty: false,
        }
    }
}

/// Paints every crown in the commanded colour (or back to the leaves material) when it changed, and new
/// crowns (fresh chunks) whenever a colour is set.
fn tree_look(
    mut look: ResMut<TreeLook>,
    all: Query<&PropState>,
    added: Query<&PropState, Added<PropState>>,
    mut materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    palette: Res<Palette>,
    mut painted: Local<Option<(Color, Handle<StandardMaterial>)>>,
) {
    let leaves = palette.mats[Mat::Leaves.index()].clone();
    let handle = match look.color {
        Some(c) => {
            if painted.as_ref().is_none_or(|p| p.0 != c) {
                let mut m = assets.get(&leaves).cloned().unwrap_or_default();
                m.base_color = c;
                *painted = Some((c, assets.add(m)));
            }
            painted.as_ref().map(|p| p.1.clone())
        }
        None => None,
    };
    let targets: Vec<&PropState> = if look.dirty {
        all.iter().collect()
    } else if handle.is_some() {
        added.iter().collect()
    } else {
        return;
    };
    for prop in targets {
        for &c in &prop.crowns {
            if let Ok(mut m) = materials.get_mut(c) {
                // Back to its own leaves when no colour is set.
                m.0 = handle.clone().unwrap_or_else(|| prop.leaves.clone());
            }
        }
    }
    look.dirty = false;
}

/// Every 1.5 s each prop behind the player (more than 100 degrees from the view direction, 5 to 70 m away) has
/// a 4 % chance to change: grow or shrink, stretch, turn, or take an odd color (not while the trees are told to
/// hold still; no odd colour on a crown painted by command).
#[allow(clippy::too_many_arguments)]
fn haunt(
    time: Res<Time>,
    look: Res<TreeLook>,
    mut clock: Local<f32>,
    camera: Single<&Transform, With<Player>>,
    mut props: Query<(&mut Transform, &PropState), Without<Player>>,
    mut materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
    palette: Res<Palette>,
    mut level: ResMut<Level>,
) {
    *clock += time.delta_secs();
    if *clock < 1.5 {
        return;
    }
    *clock = 0.0;
    if !look.haunted {
        return;
    }
    let forward = camera.forward().as_vec3();
    for (mut tf, prop) in &mut props {
        let to = tf.translation - camera.translation;
        let dist = to.length();
        if !(5.0..70.0).contains(&dist)
            || to.normalize().dot(forward) > -0.17
            || !level.rng.chance(0.04)
        {
            continue;
        }
        let rng = &mut level.rng;
        match rng.below(4) {
            0 => {
                tf.scale =
                    (tf.scale * rng.range(0.5, 1.6)).clamp(Vec3::splat(0.3), Vec3::splat(3.0))
            }
            1 => tf.scale.y = (tf.scale.y * rng.range(0.5, 1.8)).clamp(0.3, 3.0),
            2 => tf.rotate_y(rng.range(0.5, 2.5)),
            _ => {
                let child = prop.children[rng.below(prop.children.len() as u32) as usize];
                let painted = look.color.is_some() && prop.crowns.contains(&child);
                if !painted && let Ok(mut m) = materials.get_mut(child) {
                    m.0 = palette.crazy[rng.below(palette.crazy.len() as u32) as usize].clone();
                }
            }
        }
    }
}

/// The look group and style of a material index (None: the leaves, which are the trees' own).
fn group_of(i: usize) -> Option<(Group, usize)> {
    Some(match i {
        0 => (Group::Streets, 0),
        1 => (Group::Paving, 0),
        2 => (Group::Grass, 0),
        3 => (Group::Stairs, 0),
        4 => (Group::Trunks, 0),
        5 => return None,
        6 => (Group::Water, 0),
        7 => (Group::Stone, 0),
        8 => (Group::Interior, 0),
        9 => (Group::Metal, 0),
        i if i < FIXED + FLOORS as usize => (Group::Floors, i - FIXED),
        i => (Group::Walls, i - FIXED - FLOORS as usize),
    })
}

/// The city's look changed (`Tuning::city`): every material of the palette, and its indoor copy, takes its
/// colour, texture, roughness, metal and glow from it (`look::surface`). The meshes share these materials, so
/// the loaded city changes at once and nothing is rebuilt. A texture image not made yet is made on first use,
/// one per frame (the material keeps its old texture until then), so a switch never stalls a frame for long.
fn paint_city(
    tuning: Res<Tuning>,
    mut palette: ResMut<Palette>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut shown: Local<Option<look::CityLook>>,
    mut waiting: Local<bool>,
) {
    let now = &tuning.city;
    let same = match shown.as_ref() {
        Some(s) => s.same_surfaces(now),
        None => now.same_surfaces(&look::CityLook::default()),
    };
    if same && !*waiting {
        *shown = Some(now.clone());
        return;
    }
    let mut budget = 1;
    *waiting = false;
    for i in 0..MATS {
        let Some((group, style)) = group_of(i) else {
            continue;
        };
        let s = look::surface(now.group(group), &palette.natural[i], style, group.styles());
        let texture = match palette.textures.get(&(s.tex, s.seed)) {
            Some(h) => Some(h.clone()),
            None if budget > 0 => {
                budget -= 1;
                let h = images.add(textures::image(s.tex, s.seed));
                palette.textures.insert((s.tex, s.seed), h.clone());
                Some(h)
            }
            None => {
                *waiting = true;
                None
            }
        };
        // The shared outdoor and indoor materials, and the climates' tinted copies.
        let mut targets = vec![
            (false, palette.mats[i].clone(), s.color),
            (true, palette.indoor[i].clone(), s.color),
        ];
        for (k, climate) in Climate::OTHERS.iter().enumerate() {
            if let Some(c) = climate_color(i, s.color, *climate) {
                targets.push((false, palette.climates[k][i].clone(), c));
            }
        }
        for (inside, handle, color) in &targets {
            let (inside, color) = (*inside, *color);
            let Some(mut m) = materials.get_mut(handle) else {
                continue;
            };
            m.base_color = color;
            if let Some(t) = &texture {
                m.base_color_texture = Some(t.clone());
            }
            m.perceptual_roughness = s.roughness;
            m.metallic = s.metallic;
            // Indoors the faint glow of every room, and the look's glow on top.
            let faint = if inside {
                color.to_linear() * INDOOR_GLOW
            } else {
                LinearRgba::BLACK
            };
            let lit = inside || s.glow != LinearRgba::BLACK;
            m.emissive = LinearRgba::rgb(
                faint.red + s.glow.red,
                faint.green + s.glow.green,
                faint.blue + s.glow.blue,
            );
            m.emissive_texture = lit.then(|| m.base_color_texture.clone()).flatten();
            m.emissive_exposure_weight = 1.0;
        }
    }
    *shown = Some(now.clone());
}

/// Share of the sky's ambient light that reaches faces inside buildings.
const INDOOR_AMBIENT: f32 = 0.15;
/// Indoor faces also glow by themselves at this many nits times their color (about the light a room gets
/// from an ambient of 15): at night a very dark room with the walls barely visible, never black.
const INDOOR_GLOW: f32 = 15.0;

/// True when a face (a point just in front of its center) lies in one of the indoor volumes.
fn indoor(rooms: &[Aabb], p: Vec3) -> bool {
    rooms
        .iter()
        .any(|r| p.cmpgt(r.min).all() && p.cmplt(r.max).all())
}

/// The faces of all boxes of one material that `keep` accepts (it gets a point 5 cm in front of the face
/// center) as a single mesh, or None when no face is kept; UVs are world coordinates divided by the texture
/// tile size.
fn box_mesh(boxes: &[(Aabb, u8)], scale: f32, keep: impl Fn(Vec3) -> bool) -> Option<Mesh> {
    let mut positions = Vec::with_capacity(boxes.len() * 24);
    let mut normals = Vec::with_capacity(boxes.len() * 24);
    let mut uvs = Vec::with_capacity(boxes.len() * 24);
    let mut indices: Vec<u32> = Vec::with_capacity(boxes.len() * 36);
    for (b, hidden) in boxes {
        for a in 0..3 {
            // (b, c) are the face axes with b x c = a, so the corner order below is counter-clockwise from +a.
            let (ab, ac) = ((a + 1) % 3, (a + 2) % 3);
            for positive in [false, true] {
                if hidden & carve::face_bit(a, positive) != 0 {
                    continue;
                }
                let mut n = [0.0; 3];
                n[a] = if positive { 1.0 } else { -1.0 };
                if !keep(
                    (b.min + b.max) / 2.0
                        + Vec3::from_array(n) * ((b.max[a] - b.min[a]) / 2.0 + 0.05),
                ) {
                    continue;
                }
                let base = positions.len() as u32;
                for (hb, hc) in [(false, false), (true, false), (true, true), (false, true)] {
                    let mut p = Vec3::ZERO;
                    p[a] = if positive { b.max[a] } else { b.min[a] };
                    p[ab] = if hb { b.max[ab] } else { b.min[ab] };
                    p[ac] = if hc { b.max[ac] } else { b.min[ac] };
                    positions.push(p.to_array());
                    normals.push(n);
                    let t = match a {
                        0 => [p.z, -p.y],
                        1 => [p.x, p.z],
                        _ => [p.x, -p.y],
                    };
                    uvs.push([t[0] / scale, t[1] / scale]);
                }
                let quad = if positive {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 2, 1, 0, 3, 2]
                };
                indices.extend(quad.map(|q| base + q));
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// SplitMix64: small, seedable, no dependency.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub(crate) fn range(&mut self, a: f32, b: f32) -> f32 {
        if b <= a { a } else { a + (b - a) * self.unit() }
    }
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }
    pub(crate) fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

/// A gap in a wall: center and width along the wall, bottom and top above the wall base.
#[derive(Clone, Copy)]
struct Opening {
    c: f32,
    w: f32,
    bottom: f32,
    top: f32,
}

/// A gap a passage needs in a building wall. `floor == floors` is the roof parapet.
/// Sides: 0 south (z0), 1 north (z1), 2 west (x0), 3 east (x1).
struct Gap {
    floor: u32,
    side: u32,
    opening: Opening,
}

struct Building {
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    floors: u32,
    wall: Mat,
    floor: Mat,
    /// Interior walls: along z at `xm`, along x at `zm`.
    xm: f32,
    zm: f32,
    gaps: Vec<Gap>,
    /// Lower annexes on the sides without passages.
    wings: Vec<Wing>,
    style: Style,
    roof: Roof,
    /// Interior walls at `xm` / `zm` (a slender or small building has one room per floor).
    inner: bool,
    /// The north-east corner (x1, z1) of each floor: setbacks shrink toward the south-west corner, where the
    /// stairwell is.
    tiers: Vec<(f32, f32)>,
    /// A ruin's first broken floor (walls only, no slab, no flight above it); `floors` for any other.
    broken: u32,
    /// The highest floor the wall of each side reaches on a ruin.
    tops: [u32; 4],
    /// A ruin's top floor has lost its south-east / north-east quarter (east of `xm`, south / north of `zm`).
    holes: [bool; 2],
}

/// Smallest core of any building on the ground plan: the stairwell, its landings and a room beside it.
const MIN_CORE: (f32, f32) = (8.0, 7.0);
/// Where interior walls are left out (`xm` / `zm` far away).
const FAR: f32 = 1.0e6;
/// How much thicker a bunker's outer walls are (outward).
const BUNKER: f32 = 0.5;
/// The shortest side of the roof part a roof form needs (a pyramid's top leaves 1.4 m north of the exit).
const ROOF_FORM_SIDE: f32 = 1.2;

/// An annex built against one side of a building's core (`side` as in `Gap`): one open room per floor,
/// windows, a street door on its far wall, a door into the core on every floor and one from the core out
/// onto its roof when the core is higher.
/// A building's balconies: which window columns have one (`has`), how deep they are and their railing.
#[derive(Clone, Copy, Default)]
struct Balconies {
    seed: u64,
    /// The share of the window columns with a balcony.
    columns: f32,
    depth: f32,
    /// A parapet in the wall's material, else a thin metal railing.
    solid: bool,
}

impl Balconies {
    /// Whether this window column of a side has balconies (the same on every floor: they stack).
    fn has(&self, side: u32, column: i32) -> bool {
        let key = u64::from(side) << 32 | u64::from(column as u32);
        Rng(self.seed ^ key.wrapping_mul(0xD6E8_FEB8_6659_FD93)).unit() < self.columns
    }
}

/// How far a balcony reaches out from its wall, the least and the most (m).
const BALCONY_DEPTH: (f32, f32) = (1.0, 1.5);

struct Wing {
    side: u32,
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    floors: u32,
}

enum Kind {
    Building(Building),
    Plaza,
    Park,
    /// A pit dug from the street.
    Pit(PitPlan),
}

/// A pit's hole (world x / z), depth, and how its stair layout is turned: built in a local frame with the
/// stairs starting at the local south-west corner, then `swap` exchanges the axes and `flip_x` / `flip_z`
/// mirror them, so the stairs start in any corner and turn either way.
#[derive(Clone, Copy)]
struct PitPlan {
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    depth: f32,
    swap: bool,
    flip_x: bool,
    flip_z: bool,
}

impl PitPlan {
    /// A point of the pit's local frame in the world.
    fn world(self, l: Vec3) -> Vec3 {
        let (a, c) = if self.swap { (l.z, l.x) } else { (l.x, l.z) };
        let x = if self.flip_x {
            self.x1 - a
        } else {
            self.x0 + a
        };
        let z = if self.flip_z {
            self.z1 - c
        } else {
            self.z0 + c
        };
        Vec3::new(x, l.y, z)
    }
}

/// What stands in one quarter of a pit floor.
#[derive(Clone, Copy)]
enum Feature {
    Empty,
    Pillars,
    Ruin,
    Platform,
    Mound,
    Pool,
    Boulder,
}

struct Block {
    x0: f32,
    z0: f32,
    /// Terrace height of the block.
    e: f32,
    kind: Kind,
}

/// A walkway over a street between two buildings, along x or z: flat over the block margins at each
/// building's height, stairs across the street. `covered` is a corridor with walls and a roof, else a bridge.
struct Passage {
    along_x: bool,
    /// Building A face, A block edge, B block edge, building B face.
    u: [f32; 4],
    v: f32,
    ya: f32,
    yb: f32,
    covered: bool,
}

struct Builder {
    /// The player's building settings and the city's form.
    city: City,
    rng: Rng,
    parts: Vec<(Aabb, Mat)>,
    /// For each part: whether it is terrain that never falls (`terrain` was on when it was added).
    ground: Vec<bool>,
    /// Parts added now are terrain.
    terrain: bool,
    props: Vec<Prop>,
    /// Cover spots, with their escapes.
    spots: Vec<Spot>,
    /// Indoor air volumes (inside the outer walls of buildings and covered corridors): faces in them get
    /// the indoor materials.
    rooms: Vec<Aabb>,
    /// Where anomaly artifacts float (pit bottoms).
    artifacts: Vec<Vec3>,
}

/// Whether passages (corridors, bridges) may join a building of this style: those with straight walls all the
/// way up and plain outer walls. Setbacks, ruins and bunkers' thick walls have no face to join.
fn joins(style: Style) -> bool {
    matches!(style, Style::Blocks | Style::Slender | Style::Stilts)
}

/// Whether a roof is walkable to its edge, so a bridge can land on it.
fn walkable(roof: Roof) -> bool {
    matches!(roof, Roof::Flat | Roof::Open)
}

/// A movable object (tree, bench): its own entity, so it can change while the player looks away.
/// Part boxes are relative to `base`; a tree's leaves take its kind of leaves (`leaf`, `LEAF_KINDS`).
struct Prop {
    base: Vec3,
    parts: Vec<(Aabb, Mat)>,
    leaf: usize,
}

impl Prop {
    /// Whether it is a tree (it has leaves; a bench has none).
    #[cfg(test)]
    fn is_tree(&self) -> bool {
        self.parts.iter().any(|(_, m)| matches!(m, Mat::Leaves))
    }

    /// The top of its highest part over its foot.
    #[cfg(test)]
    fn top(&self) -> f32 {
        self.parts.iter().map(|(b, _)| b.max.y).fold(0.0, f32::max)
    }
}

/// The forms a park's tree takes (`tree`), by share (`roll`): a bush, a round crown (some with a smaller one on
/// top), a column (a poplar), a pine of stacked layers that narrow upwards, an umbrella (a wide flat crown on a
/// tall trunk) and, rarely, a mega tree of two crowns three times as big.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TreeForm {
    Bush,
    Round,
    Column,
    Pine,
    Umbrella,
    Mega,
}

impl TreeForm {
    const ALL: [TreeForm; 6] = [
        TreeForm::Bush,
        TreeForm::Round,
        TreeForm::Column,
        TreeForm::Pine,
        TreeForm::Umbrella,
        TreeForm::Mega,
    ];

    /// The form of a roll in 0..1: a bush 22 %, round 30 %, a column 12 %, a pine 17 %, an umbrella 13 %, a
    /// mega tree 6 %.
    fn roll(u: f32) -> TreeForm {
        const UPTO: [f32; 5] = [0.22, 0.52, 0.64, 0.81, 0.94];
        let i = UPTO.iter().position(|&t| u < t).unwrap_or(5);
        TreeForm::ALL[i]
    }
}

/// The parts of a tree of a form at its foot, `size` times as big as designed and each tree a little bigger or
/// smaller (0.75-1.3, a mega tree only bigger): its trunk first (none for a bush), then its leaves. As
/// designed a bush is 0.4-2.3 m high, a round tree, a column, a pine or an umbrella 2-11 m, a mega tree
/// 10-25 m.
fn tree(form: TreeForm, rng: &mut Rng, size: f32) -> Vec<(Aabb, Mat)> {
    let s = size * rng.range(if form == TreeForm::Mega { 1.0 } else { 0.75 }, 1.3);
    let bx = |hx: f32, hz: f32, y0: f32, y1: f32, off: Vec2| Aabb {
        min: Vec3::new(off.x - hx, y0, off.y - hz) * s,
        max: Vec3::new(off.x + hx, y1, off.y + hz) * s,
    };
    let trunk = |t: f32, h: f32| (bx(t, t, 0.0, h, Vec2::ZERO), Mat::Trunk);
    let mut parts = Vec::new();
    match form {
        TreeForm::Bush => {
            let (hx, hz, h) = (
                rng.range(0.5, 1.2),
                rng.range(0.5, 1.2),
                rng.range(0.5, 1.3),
            );
            parts.push((bx(hx, hz, 0.0, h, Vec2::ZERO), Mat::Leaves));
            if rng.chance(0.45) {
                let off = Vec2::new(rng.range(-0.5, 0.5), rng.range(-0.5, 0.5));
                let top = h + rng.range(0.2, 0.5);
                parts.push((bx(hx * 0.6, hz * 0.6, 0.0, top, off), Mat::Leaves));
            }
        }
        TreeForm::Round => {
            let h = rng.range(1.6, 3.0);
            parts.push(trunk(rng.range(0.15, 0.25), h));
            let rx = rng.range(1.0, 1.9);
            let rz = rx * rng.range(0.8, 1.2);
            let ch = rx * rng.range(1.2, 1.9);
            parts.push((bx(rx, rz, h, h + ch, Vec2::ZERO), Mat::Leaves));
            if rng.chance(0.35) {
                let top = (h + ch * 0.8, h + ch * 1.3);
                parts.push((
                    bx(rx * 0.6, rz * 0.6, top.0, top.1, Vec2::ZERO),
                    Mat::Leaves,
                ));
            }
        }
        TreeForm::Column => {
            let h = rng.range(0.6, 1.4);
            parts.push(trunk(rng.range(0.12, 0.18), h));
            let r = rng.range(0.45, 0.8);
            let top = h + rng.range(3.5, 7.0);
            parts.push((bx(r, r, h, top, Vec2::ZERO), Mat::Leaves));
        }
        TreeForm::Pine => {
            let h = rng.range(0.8, 1.8);
            parts.push(trunk(rng.range(0.15, 0.25), h));
            let layers = if rng.chance(0.3) { 4 } else { 3 };
            let lh = rng.range(1.0, 1.6);
            let (mut r, mut y) = (rng.range(1.4, 2.2), h);
            for _ in 0..layers {
                parts.push((bx(r, r, y, y + lh, Vec2::ZERO), Mat::Leaves));
                y += lh * 0.85;
                r = (r * 0.68).max(0.3);
            }
        }
        TreeForm::Umbrella => {
            let h = rng.range(3.0, 4.5);
            parts.push(trunk(rng.range(0.18, 0.28), h));
            let rx = rng.range(2.0, 3.0);
            let rz = rx * rng.range(0.8, 1.2);
            let top = h + rng.range(0.7, 1.2);
            parts.push((bx(rx, rz, h, top, Vec2::ZERO), Mat::Leaves));
        }
        TreeForm::Mega => {
            let k = rng.range(2.8, 3.6);
            let h = rng.range(1.8, 2.4) * k;
            parts.push(trunk(rng.range(0.18, 0.25) * k, h));
            let rx = rng.range(1.3, 1.6) * k;
            let rz = rx * rng.range(0.85, 1.15);
            let ch = rx * rng.range(0.9, 1.2);
            parts.push((bx(rx, rz, h, h + ch, Vec2::ZERO), Mat::Leaves));
            let top = (h + ch * 0.85, h + ch * 1.5);
            parts.push((
                bx(rx * 0.6, rz * 0.6, top.0, top.1, Vec2::ZERO),
                Mat::Leaves,
            ));
        }
    }
    parts
}

/// How far a prop's parts reach from its foot on the ground plan.
fn reach_of(parts: &[(Aabb, Mat)]) -> f32 {
    parts
        .iter()
        .map(|(b, _)| b.min.xz().abs().max(b.max.xz().abs()).max_element())
        .fold(0.0, f32::max)
}

/// The kinds of leaves (`Palette::leaves`): the district's own, dark, light, blue-green, olive, golden,
/// autumn orange, crimson, pink and white blossom, copper purple (sRGB; the district's climate tints them like
/// its own leaves).
const LEAF_KINDS: [[f32; 3]; 11] = [
    [0.32, 0.56, 0.26],
    [0.18, 0.4, 0.17],
    [0.48, 0.7, 0.28],
    [0.2, 0.5, 0.4],
    [0.45, 0.5, 0.2],
    [0.8, 0.68, 0.2],
    [0.82, 0.38, 0.14],
    [0.66, 0.16, 0.16],
    [0.93, 0.62, 0.74],
    [0.96, 0.86, 0.9],
    [0.46, 0.24, 0.5],
];

/// How often each kind of leaves grows (by `LEAF_KINDS`): three in four green, the rest autumn colours,
/// blossom or copper.
const LEAF_SHARES: [f32; 11] = [
    0.22, 0.18, 0.14, 0.1, 0.09, 0.06, 0.06, 0.04, 0.05, 0.03, 0.03,
];

/// The kind of leaves of a roll in 0..1 for a tree of a form: a pine or a column mostly dark or blue-green,
/// else one of the greens or golden (a larch), never blossom.
fn leaf_kind(form: TreeForm, u: f32, v: f32) -> usize {
    if matches!(form, TreeForm::Pine | TreeForm::Column) {
        return match v {
            v if v < 0.4 => 1,
            v if v < 0.6 => 3,
            _ => ((u * 6.0) as usize).min(5),
        };
    }
    let mut sum = 0.0;
    for (i, share) in LEAF_SHARES.iter().enumerate() {
        sum += share;
        if u < sum {
            return i;
        }
    }
    0
}

/// Random character of a chunk: share of buildings and plazas (the rest are parks), floor count range,
/// highest hill in terrace levels, number of hills, share of building pairs joined by a passage, chance of
/// a building being a tower, chance of one block being a pit.
struct Theme {
    building: f32,
    plaza: f32,
    floors: (u32, u32),
    tower_floors: (u32, u32),
    peak: f32,
    hills: u32,
    connect: f32,
    tower: f32,
    pit: f32,
    /// The most floors a building of the chunk has (styles that add floors keep under it).
    most: u32,
}

/// The most floors any building has, whatever the settings.
const MOST_FLOORS: u32 = 60;

/// Tower floor range; pit margin to the block edge, depth range and stair width; wing depth range.
const TOWER: (u32, u32) = (10, 18);
const PIT_MARGIN: f32 = 1.0;
const PIT_STAIR: f32 = 1.4;
/// Pit kinds: (chance, side range, depth range): a narrow deep shaft, a wide shallow crater, a pit between.
type Range = (f32, f32);
const PIT_KINDS: [(f32, Range, Range); 3] = [
    (0.35, (9.0, 13.0), (16.0, 32.0)),
    (0.3, (16.0, 20.0), (4.0, 8.0)),
    (0.35, (12.0, 20.0), (8.0, 22.0)),
];
const WING: (f32, f32) = (3.5, 7.0);

/// What `generate` makes of a chunk: the boxes with their materials, the props, the cover spots, the
/// indoor volumes, the artifact places, and the style and roof of each building.
struct Made {
    parts: Vec<(Aabb, Mat)>,
    /// For each part: whether it is terrain.
    ground: Vec<bool>,
    /// The pits' holes (from the street down to the floor).
    voids: Vec<Aabb>,
    props: Vec<Prop>,
    spots: Vec<Spot>,
    rooms: Vec<Aabb>,
    artifacts: Vec<Vec3>,
    buildings: Vec<(Style, Roof, Vec3, Vec2)>,
}

/// One chunk: ground, road marks, then blocks and passages from a theme picked at random.
fn generate(seed: u64, chunk: IVec2, city: &City) -> Made {
    let mut b = Builder::new(*city, seed);
    let origin = chunk.as_vec2() * CHUNK_SIZE;
    b.road_marks(origin);
    let rolled = b.rng.below(4);
    let theme = match city.theme.unwrap_or(rolled) {
        // Downtown: towers close together, many passages.
        0 => Theme {
            building: 0.85,
            plaza: 0.1,
            floors: (3, 6),
            tower_floors: TOWER,
            peak: 1.0,
            hills: 1,
            connect: 0.9,
            tower: 0.3,
            pit: 0.15,
            most: TOWER.1,
        },
        // Hills: high terraces with plazas.
        1 => Theme {
            building: 0.45,
            plaza: 0.3,
            floors: (1, 3),
            tower_floors: TOWER,
            peak: 5.0,
            hills: 2,
            connect: 0.6,
            tower: 0.05,
            pit: 0.3,
            most: TOWER.1,
        },
        // Parkland: low houses among parks.
        2 => Theme {
            building: 0.3,
            plaza: 0.2,
            floors: (1, 2),
            tower_floors: TOWER,
            peak: 2.0,
            hills: 2,
            connect: 0.5,
            tower: 0.03,
            pit: 0.4,
            most: TOWER.1,
        },
        _ => Theme {
            building: 0.55,
            plaza: 0.25,
            floors: (1, 4),
            tower_floors: TOWER,
            peak: 3.0,
            hills: 2,
            connect: 0.7,
            tower: 0.1,
            pit: 0.25,
            most: TOWER.1,
        },
    };
    let theme = city.apply(theme);
    let mut blocks = b.plan(chunk, &theme);
    b.ground(origin, &blocks);
    let passages = b.connect(&mut blocks, &theme);
    b.wings(&mut blocks);
    let mut buildings = Vec::new();
    for block in &blocks {
        b.terrace(block);
        let (x0, z0, e) = (block.x0, block.z0, block.e);
        match &block.kind {
            Kind::Building(bl) => {
                let far = Vec2::new(bl.x1, bl.z1);
                let roof = b.building(bl, e);
                buildings.push((bl.style, roof, Vec3::new(x0, e, z0), far));
            }
            Kind::Plaza => b.plaza(x0, z0, x0 + BLOCK, z0 + BLOCK, e),
            Kind::Park => b.park(x0, z0, x0 + BLOCK, z0 + BLOCK, e),
            Kind::Pit(plan) => b.pit(plan),
        }
    }
    for p in &passages {
        b.passage(p);
    }
    // Spots inside a box (a corner covered by a wing) are dropped; escapes that run into a box (a window next
    // to an interior wall) too, and spots left without one. Only the boxes near a spot are tested.
    let spots = b
        .spots
        .into_iter()
        .filter_map(|mut spot| {
            let pos = spot.pos;
            let reach = Vec3::new(4.0, 3.0, 4.0);
            let (lo, hi) = (pos - reach + Vec3::Y * 3.0, pos + reach + Vec3::Y * 3.0);
            let near: Vec<(Aabb, Mat)> = b
                .parts
                .iter()
                .filter(|(bx, _)| bx.max.cmpgt(lo).all() && bx.min.cmplt(hi).all())
                .copied()
                .collect();
            let chest = pos + Vec3::Y * 1.2;
            if near
                .iter()
                .any(|(bx, _)| chest.cmpgt(bx.min).all() && chest.cmplt(bx.max).all())
            {
                return None;
            }
            spot.escapes.retain(|e| escape_clear(&near, pos, e));
            (!spot.escapes.is_empty()).then_some(spot)
        })
        .collect();
    let voids = blocks
        .iter()
        .filter_map(|bl| match &bl.kind {
            // The hole down to the pit's floor: under the floor the earth is made like under a street, so
            // a blast on a shallow pit's floor opens no hole to the void.
            Kind::Pit(p) => Some(Aabb {
                min: Vec3::new(p.x0, -p.depth, p.z0),
                max: Vec3::new(p.x1, 0.0, p.z1),
            }),
            _ => None,
        })
        .collect();
    Made {
        parts: b.parts,
        ground: b.ground,
        voids,
        props: b.props,
        spots,
        rooms: b.rooms,
        artifacts: b.artifacts,
        buildings,
    }
}

/// From `pos` through the waypoints, at knee, waist and head height, no box is in the way.
fn escape_clear(parts: &[(Aabb, Mat)], pos: Vec3, escape: &[Vec3]) -> bool {
    let mut from = pos;
    escape.iter().all(|&to| {
        let clear = [0.5, 1.2, 2.3].iter().all(|&h| {
            let (a, b) = (from + Vec3::Y * h, to + Vec3::Y * h);
            !parts.iter().any(|(bx, _)| segment_hits(a, b - a, bx))
        });
        from = to;
        clear
    })
}

/// Index of a block inside its chunk.
fn block_index(i: i32, j: i32) -> Option<usize> {
    let r = 0..CHUNK;
    (r.contains(&i) && r.contains(&j)).then(|| (i * CHUNK + j) as usize)
}

impl Builder {
    fn new(city: City, seed: u64) -> Builder {
        Builder {
            city,
            rng: Rng(seed),
            parts: Vec::new(),
            ground: Vec::new(),
            terrain: false,
            props: Vec::new(),
            spots: Vec::new(),
            rooms: Vec::new(),
            artifacts: Vec::new(),
        }
    }

    /// A door at `c` along its wall, as wide as the form says.
    fn door(&self, c: f32) -> Opening {
        Opening {
            c,
            w: 1.4 * self.city.form.door_width(),
            bottom: 0.0,
            top: 2.4,
        }
    }

    /// One of a weight table by its weights (`Style`, `Roof`). With a single weight above 0 nothing is rolled,
    /// so the designed city keeps its random numbers.
    fn pick<C: Choice>(&mut self, weights: &[f32]) -> C {
        let used: Vec<usize> = (0..weights.len()).filter(|&i| weights[i] > 0.0).collect();
        if used.len() <= 1 {
            return C::ALL[used.first().copied().unwrap_or(0)];
        }
        let mut roll = self.rng.unit() * used.iter().map(|&i| weights[i]).sum::<f32>();
        for &i in &used {
            if roll < weights[i] {
                return C::ALL[i];
            }
            roll -= weights[i];
        }
        C::ALL[used[used.len() - 1]]
    }

    /// A building of a style on the core (`x0`, `z0`)-(`x1`, `z1`) with `floors` as rolled (styles change
    /// them, kept under `most`): interior walls where they fit, the floors' setbacks, a ruin's broken part.
    #[allow(clippy::too_many_arguments)]
    fn shape(
        &mut self,
        style: Style,
        roof: Roof,
        (x0, z0, x1, z1): (f32, f32, f32, f32),
        floors: u32,
        wall: Mat,
        floor: Mat,
        most: u32,
    ) -> Building {
        let (w, d) = (x1 - x0, z1 - z0);
        let inner = style != Style::Slender && w >= 11.0 && d >= 9.6;
        let (xm, zm) = if inner {
            (
                self.rng.range(stair_x1(x0) + 2.0, x1 - 3.5),
                self.rng.range(stair_z1(z0) + 3.0, z1 - 3.5),
            )
        } else {
            (FAR, FAR)
        };
        let floors = match style {
            Style::Blocks => floors,
            Style::Stepped => floors.max(4).min(most),
            Style::Ruin => floors.max(3).min(most),
            Style::Pyramid => {
                // Shrinks at least 1 m a floor in x down to the smallest core.
                let fit = (w - MIN_CORE.0) as u32 + 1;
                floors.max(4).min(most).min(fit).max(1)
            }
            Style::Slender => (floors * 2).max(5).min(most),
            Style::Stilts => floors.max(2).min(most),
            Style::Bunker => (1 + self.rng.below(2)).min(most),
        };
        let mut tiers = vec![(x1, z1); floors as usize];
        match style {
            Style::Stepped => {
                let (mut tx, mut tz) = (x1, z1);
                let mut next = 1 + self.rng.below(2);
                for (k, tier) in tiers.iter_mut().enumerate() {
                    if k as u32 == next {
                        let dx = self.rng.range(3.0, 5.0);
                        let dz = self.rng.range(2.0, 3.5);
                        if tx - dx - x0 >= MIN_CORE.0 {
                            tx -= dx;
                        }
                        if tz - dz - z0 >= MIN_CORE.1 {
                            tz -= dz;
                        }
                        next += 1 + self.rng.below(2);
                    }
                    *tier = (tx, tz);
                }
            }
            Style::Pyramid if floors > 1 => {
                let n = (floors - 1) as f32;
                let (dx, dz) = ((w - MIN_CORE.0) / n, ((d - MIN_CORE.1) / n).max(0.0));
                for (k, tier) in tiers.iter_mut().enumerate() {
                    *tier = (x1 - dx * k as f32, z1 - dz * k as f32);
                }
            }
            _ => {}
        }
        let (broken, tops, holes) = if style == Style::Ruin && floors >= 2 {
            let broken = 1 + self.rng.below(floors - 1);
            let tops = [0; 4].map(|_| broken - 1 + self.rng.below(floors - broken + 1));
            let holes = [inner && self.rng.chance(0.5), inner && self.rng.chance(0.5)];
            (broken, tops, holes)
        } else {
            (floors, [floors; 4], [false; 2])
        };
        Building {
            x0,
            z0,
            x1,
            z1,
            floors,
            wall,
            floor,
            xm,
            zm,
            gaps: Vec::new(),
            wings: Vec::new(),
            style,
            roof,
            inner,
            tiers,
            broken,
            tops,
            holes,
        }
    }

    fn add(&mut self, min: Vec3, max: Vec3, mat: Mat) {
        let s = max - min;
        if s.x > 0.01 && s.y > 0.01 && s.z > 0.01 {
            self.parts.push((Aabb { min, max }, mat));
            self.ground.push(self.terrain);
        }
    }

    /// Box given along/across a direction: `u` along x when `along_x`, else along z; `v` the other one.
    #[allow(clippy::too_many_arguments)]
    fn add_uv(
        &mut self,
        along_x: bool,
        u0: f32,
        u1: f32,
        v0: f32,
        v1: f32,
        y0: f32,
        y1: f32,
        mat: Mat,
    ) {
        if along_x {
            self.add(Vec3::new(u0, y0, v0), Vec3::new(u1, y1, v1), mat);
        } else {
            self.add(Vec3::new(v0, y0, u0), Vec3::new(v1, y1, u1), mat);
        }
    }

    /// Dashed center lines on the streets at the low x and z edge of every cell of the chunk (the high edges
    /// belong to the neighbour chunk).
    fn road_marks(&mut self, origin: Vec2) {
        for k in 0..CHUNK {
            for along_x in [true, false] {
                let (u0, v) = if along_x {
                    (origin.x, origin.y + k as f32 * PITCH)
                } else {
                    (origin.y, origin.x + k as f32 * PITCH)
                };
                let mut u = u0 + 1.0;
                while u < u0 + CHUNK_SIZE - 2.0 {
                    self.add_uv(
                        along_x,
                        u,
                        u + 2.0,
                        v - 0.08,
                        v + 0.08,
                        0.0,
                        0.02,
                        Mat::Paving,
                    );
                    u += 5.0;
                }
            }
        }
    }

    /// Terrace heights from a few random hills, then what stands on each block.
    fn plan(&mut self, chunk: IVec2, theme: &Theme) -> Vec<Block> {
        let c = CHUNK as f32;
        let hills: Vec<(f32, f32, f32, f32)> = (0..theme.hills)
            .map(|_| {
                (
                    self.rng.range(0.0, c),
                    self.rng.range(0.0, c),
                    self.rng.range(0.0, theme.peak + 0.99).floor(),
                    self.rng.range(1.0, 3.0),
                )
            })
            .collect();
        let mut blocks = Vec::new();
        for i in 0..CHUNK {
            for j in 0..CHUNK {
                let x0 = (chunk.x * CHUNK + i) as f32 * PITCH + STREET / 2.0;
                let z0 = (chunk.y * CHUNK + j) as f32 * PITCH + STREET / 2.0;
                let (ci, cj) = (i as f32 + 0.5, j as f32 + 0.5);
                let level = hills
                    .iter()
                    .map(|&(hx, hz, peak, r)| {
                        peak * (1.0 - ((ci - hx).powi(2) + (cj - hz).powi(2)).sqrt() / r)
                    })
                    .fold(0.0, f32::max)
                    .round();
                let roll = self.rng.unit();
                let pit = blocks
                    .iter()
                    .filter(|b: &&Block| matches!(b.kind, Kind::Pit(_)))
                    .count()
                    < self.city.most_pits
                    && self.rng.chance(theme.pit);
                let kind = if pit {
                    Kind::Pit(self.pit_plan(x0, z0))
                } else if roll < theme.building {
                    let form = self.city.form;
                    let style: Style = self.pick(&form.styles);
                    let roof: Roof = self.pick(&form.roofs);
                    // A core with room for wings, or one filling most of the block; a slender tower stands on
                    // a small one. The footprint factor shrinks it, never below the smallest core.
                    let (w, d) = if self.rng.chance(0.65) {
                        (self.rng.range(12.0, 14.0), self.rng.range(10.5, 13.0))
                    } else {
                        (
                            self.rng.range(12.0, BLOCK - 3.0),
                            self.rng.range(12.0, BLOCK - 3.0),
                        )
                    };
                    let (w, d) = if style == Style::Slender {
                        (self.rng.range(8.0, 9.5), self.rng.range(7.0, 9.0))
                    } else {
                        (
                            (w * form.footprint()).max(MIN_CORE.0),
                            (d * form.footprint()).max(MIN_CORE.1),
                        )
                    };
                    let bx = x0 + self.rng.range(1.5, BLOCK - w - 1.5);
                    let bz = z0 + self.rng.range(1.5, BLOCK - d - 1.5);
                    let floors = if self.rng.chance(theme.tower) {
                        let (lo, hi) = theme.tower_floors;
                        lo + self.rng.below(hi.saturating_sub(lo) + 1)
                    } else {
                        theme.floors.0 + self.rng.below(theme.floors.1 - theme.floors.0 + 1)
                    };
                    let wall = Mat::Wall(self.rng.below(WALLS as u32) as u8);
                    let floor = Mat::Floor(self.rng.below(FLOORS as u32) as u8);
                    Kind::Building(self.shape(
                        style,
                        roof,
                        (bx, bz, bx + w, bz + d),
                        floors,
                        wall,
                        floor,
                        theme.most,
                    ))
                } else if roll < theme.building + theme.plaza {
                    Kind::Plaza
                } else {
                    Kind::Park
                };
                // A pit is dug from the street level.
                let e = if matches!(kind, Kind::Pit(_)) {
                    0.0
                } else {
                    level * TERRACE
                };
                blocks.push(Block { x0, z0, e, kind });
            }
        }
        blocks
    }

    /// Joins neighbouring buildings of the chunk: half of `theme.connect` a corridor between upper floors,
    /// the other half a bridge between roofs.
    /// Records the wall gaps on both buildings.
    fn connect(&mut self, blocks: &mut [Block], theme: &Theme) -> Vec<Passage> {
        let mut passages = Vec::new();
        for i in 0..CHUNK {
            for j in 0..CHUNK {
                for along_x in [true, false] {
                    let (ia, ib) = match (
                        block_index(i, j),
                        if along_x {
                            block_index(i + 1, j)
                        } else {
                            block_index(i, j + 1)
                        },
                    ) {
                        (Some(a), Some(b)) => (a, b),
                        _ => continue,
                    };
                    let (Kind::Building(a), Kind::Building(b)) =
                        (&blocks[ia].kind, &blocks[ib].kind)
                    else {
                        continue;
                    };
                    if !joins(a.style) || !joins(b.style) {
                        continue;
                    }
                    let roll = self.rng.unit();
                    if roll >= theme.connect {
                        continue;
                    }
                    let (ea, eb) = (blocks[ia].e, blocks[ib].e);
                    // Across range on both faces, clear of B's stairwell (south-west corner) and both
                    // interior walls, which meet the outer walls at xm / zm.
                    let (lo, hi, ma, mb) = if along_x {
                        (
                            a.z0.max(stair_z1(b.z0)) + 1.5,
                            a.z1.min(b.z1) - 1.5,
                            a.zm,
                            b.zm,
                        )
                    } else {
                        (
                            a.x0.max(stair_x1(b.x0) + 1.5) + 0.5,
                            a.x1.min(b.x1) - 1.5,
                            a.xm,
                            b.xm,
                        )
                    };
                    let Some(v) = (0..8)
                        .map(|_| self.rng.range(lo, hi))
                        .find(|&v| hi > lo && (v - ma).abs() > 1.6 && (v - mb).abs() > 1.6)
                    else {
                        continue;
                    };
                    // Corridor: the pair of upper floors (not ground, not roof) closest in height.
                    let corridor = (roll < theme.connect / 2.0 && a.floors >= 2 && b.floors >= 2)
                        .then(|| {
                            (1..a.floors)
                                .flat_map(|ka| (1..b.floors).map(move |kb| (ka, kb)))
                                .min_by(|x, y| {
                                    let d = |(ka, kb): (u32, u32)| {
                                        (ea + ka as f32 * FH - eb - kb as f32 * FH).abs()
                                    };
                                    d(*x).total_cmp(&d(*y))
                                })
                        })
                        .flatten();
                    let (ka, kb, covered) = match corridor {
                        Some((ka, kb)) => (ka, kb, true),
                        None => (a.floors, b.floors, false),
                    };
                    // A bridge lands only on roofs walkable to their edge.
                    if !covered && !(walkable(a.roof) && walkable(b.roof)) {
                        continue;
                    }
                    let (ya, yb) = (ea + ka as f32 * FH, eb + kb as f32 * FH);
                    if (ya - yb).abs() > MAX_PASSAGE_RISE {
                        continue;
                    }
                    let u = if along_x {
                        [a.x1, blocks[ia].x0 + BLOCK, blocks[ib].x0, b.x0]
                    } else {
                        [a.z1, blocks[ia].z0 + BLOCK, blocks[ib].z0, b.z0]
                    };
                    let opening = if covered {
                        Opening {
                            c: v,
                            w: 1.6,
                            bottom: 0.0,
                            top: 2.4,
                        }
                    } else {
                        Opening {
                            c: v,
                            w: 2.0,
                            bottom: 0.0,
                            top: 1.0,
                        }
                    };
                    let (side_a, side_b) = if along_x { (3, 2) } else { (1, 0) };
                    if let Kind::Building(a) = &mut blocks[ia].kind {
                        a.gaps.push(Gap {
                            floor: ka,
                            side: side_a,
                            opening,
                        });
                    }
                    if let Kind::Building(b) = &mut blocks[ib].kind {
                        b.gaps.push(Gap {
                            floor: kb,
                            side: side_b,
                            opening,
                        });
                    }
                    passages.push(Passage {
                        along_x,
                        u,
                        v,
                        ya,
                        yb,
                        covered,
                    });
                }
            }
        }
        passages
    }

    /// The street-level ground of the chunk (1 m of asphalt), with holes over the pits: strips between the
    /// x edges of the holes, each split along z around the holes it crosses.
    fn ground(&mut self, origin: Vec2, blocks: &[Block]) {
        self.terrain = true;
        let holes: Vec<(f32, f32, f32, f32)> = blocks
            .iter()
            .filter_map(|b| match &b.kind {
                Kind::Pit(p) => Some((p.x0, p.z0, p.x1, p.z1)),
                _ => None,
            })
            .collect();
        let (ox, oz, s) = (origin.x, origin.y, CHUNK_SIZE);
        let mut xs = vec![ox, ox + s];
        for h in &holes {
            xs.extend([h.0, h.2]);
        }
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        for pair in xs.windows(2) {
            let (xa, xb) = (pair[0], pair[1]);
            let mut cuts: Vec<(f32, f32)> = holes
                .iter()
                .filter(|h| h.0 <= xa && h.2 >= xb)
                .map(|h| (h.1, h.3))
                .collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut z = oz;
            for (c0, c1) in cuts.into_iter().chain([(oz + s, oz + s)]) {
                self.add(Vec3::new(xa, -1.0, z), Vec3::new(xb, 0.0, c0), Mat::Asphalt);
                z = c1;
            }
        }
        self.terrain = false;
    }

    /// Wings for the buildings: up to two, on sides without passage gaps where the block leaves room (at
    /// least `WING.0` deep plus a 1 m margin), each over part of the side, with a door into the core on each
    /// of its floors (clear of the stairwell and the interior walls).
    fn wings(&mut self, blocks: &mut [Block]) {
        for block in blocks.iter_mut() {
            let (bx0, bz0) = (block.x0, block.z0);
            let Kind::Building(bl) = &mut block.kind else {
                continue;
            };
            // Only plain blocks get wings: the other styles change their walls floor by floor.
            if bl.style != Style::Blocks {
                continue;
            }
            let mut sides: Vec<u32> = (0..4)
                .filter(|&s| !bl.gaps.iter().any(|g| g.side == s))
                .collect();
            // Shuffle.
            for i in (1..sides.len()).rev() {
                let j = self.rng.below(i as u32 + 1) as usize;
                sides.swap(i, j);
            }
            let want = ((self.rng.below(3) as f32 * self.city.wings).round() as usize).min(4);
            let mut made = 0;
            for side in sides {
                if made >= want {
                    break;
                }
                let room = match side {
                    0 => bl.z0 - bz0,
                    1 => bz0 + BLOCK - bl.z1,
                    2 => bl.x0 - bx0,
                    _ => bx0 + BLOCK - bl.x1,
                } - 1.0;
                if room < WING.0 {
                    continue;
                }
                let depth = self.rng.range(WING.0, room.min(WING.1));
                let along_x = side < 2;
                let (c0, c1) = if along_x {
                    (bl.x0, bl.x1)
                } else {
                    (bl.z0, bl.z1)
                };
                let span = self.rng.range(5.0, c1 - c0);
                let u0 = self.rng.range(c0, c1 - span);
                let u1 = u0 + span;
                // Door into the core: inside the wing, clear of the stairwell (south-west corner) and of the
                // interior wall that meets this side.
                let (stair_end, m) = if along_x {
                    (stair_x1(bl.x0) + 1.0, bl.xm)
                } else {
                    (stair_z1(bl.z0) + 1.0, bl.zm)
                };
                let lo = (u0 + T + 0.9).max(if side == 0 || side == 2 {
                    stair_end
                } else {
                    f32::MIN
                });
                let hi = u1 - T - 0.9;
                let Some(c) = (0..8)
                    .map(|_| self.rng.range(lo, hi))
                    .find(|&c| hi > lo && (c - m).abs() > 1.6)
                else {
                    continue;
                };
                let floors = 1 + self.rng.below(bl.floors.min(6));
                let (x0, z0, x1, z1) = match side {
                    0 => (u0, bl.z0 - depth, u1, bl.z0),
                    1 => (u0, bl.z1, u1, bl.z1 + depth),
                    2 => (bl.x0 - depth, u0, bl.x0, u1),
                    _ => (bl.x1, u0, bl.x1 + depth, u1),
                };
                for k in 0..floors {
                    bl.gaps.push(Gap {
                        floor: k,
                        side,
                        opening: self.door(c),
                    });
                }
                if bl.floors > floors {
                    bl.gaps.push(Gap {
                        floor: floors,
                        side,
                        opening: self.door(c),
                    });
                }
                bl.wings.push(Wing {
                    side,
                    x0,
                    z0,
                    x1,
                    z1,
                    floors,
                });
                made += 1;
            }
        }
    }

    /// A wing: outer walls with windows on the three free edges (the x walls run full length, the z walls
    /// between them or up to the core), a street door in the far wall, a slab per floor (the last one is its
    /// roof, with a parapet).
    fn wing(&mut self, w: &Wing, e: f32, wall: Mat, floor: Mat) {
        // The edge against the core: 0 south, 1 north, 2 west, 3 east of the wing.
        let attached = w.side ^ 1;
        let far = w.side;
        let (x0, z0, x1, z1) = (w.x0, w.z0, w.x1, w.z1);
        let inset = |edge: u32| if edge == attached { 0.0 } else { T };
        let (ix0, ix1) = (x0 + inset(2), x1 - inset(3));
        let (iz0, iz1) = (z0 + inset(0), z1 - inset(1));
        self.rooms.push(Aabb {
            min: Vec3::new(ix0, e, iz0),
            max: Vec3::new(ix1, e + w.floors as f32 * FH, iz1),
        });
        self.add(Vec3::new(ix0, e, iz0), Vec3::new(ix1, e + 0.05, iz1), floor);
        let door_side = far;
        for k in 0..=w.floors {
            let y = e + k as f32 * FH;
            let roof = k == w.floors;
            let h = if roof { 1.0 } else { FH };
            for edge in (0..4).filter(|&s| s != attached) {
                let along_x = edge < 2;
                let (u0, u1) = if along_x { (x0, x1) } else { (iz0, iz1) };
                let v = [z0 + T / 2.0, z1 - T / 2.0, x0 + T / 2.0, x1 - T / 2.0][edge as usize];
                let mut doors = Vec::new();
                if k == 0 && edge == door_side && u1 - u0 > 4.0 {
                    let c = self.rng.range(u0 + 1.5, u1 - 1.5);
                    doors.push(self.door(c));
                }
                let ops = if roof {
                    Vec::new()
                } else {
                    self.openings(u0, u1, doors, false)
                };
                self.wall(along_x, u0, u1, v, y, h, T, &ops, wall);
            }
            if !roof {
                let top = y + FH;
                self.add(
                    Vec3::new(ix0, top - 0.2, iz0),
                    Vec3::new(ix1, top, iz1),
                    floor,
                );
            }
        }
    }

    /// A random pit for the block at (`bx`, `bz`): a kind (shaft, crater or pit) for its size and depth, a
    /// place in the block, a stair layout; the depth is cut to what the stairs along the walls can reach.
    fn pit_plan(&mut self, bx: f32, bz: f32) -> PitPlan {
        let roll = self.rng.unit();
        let mut acc = 0.0;
        let &(_, size, depth) = PIT_KINDS
            .iter()
            .find(|k| {
                acc += k.0;
                roll < acc
            })
            .unwrap_or(&PIT_KINDS[2]);
        let max = BLOCK - 2.0 * PIT_MARGIN;
        let (sx, sz) = (
            self.rng.range(size.0, size.1).min(max),
            self.rng.range(size.0, size.1).min(max),
        );
        let x0 = bx + self.rng.range(PIT_MARGIN, BLOCK - PIT_MARGIN - sx);
        let z0 = bz + self.rng.range(PIT_MARGIN, BLOCK - PIT_MARGIN - sz);
        let swap = self.rng.chance(0.5);
        // Steps that fit along the walls: the first side from its corner, the others between landings.
        let (lx, lz) = if swap { (sz, sx) } else { (sx, sz) };
        let w = PIT_STAIR;
        let fit = ((lx - w) / RUN).floor()
            + ((lz - 2.0 * w) / RUN).floor()
            + ((lx - 2.0 * w) / RUN).floor()
            + ((lz - 2.0 * w) / RUN).floor()
            - 2.0;
        let d = (self.rng.range(depth.0, depth.1) * self.city.pit_depth / RISE)
            .round()
            .max(4.0)
            .min(fit)
            * RISE;
        PitPlan {
            x0,
            z0,
            x1: x0 + sx,
            z1: z0 + sz,
            depth: d,
            swap,
            flip_x: self.rng.chance(0.5),
            flip_z: self.rng.chance(0.5),
        }
    }

    /// A pit dug into the block from the street, built in its local frame (see `PitPlan`): retaining walls
    /// under the asphalt, a floor `depth` down, a flight of steps along the walls (from the local south-west
    /// corner along the south wall, a landing in each corner, on along the next wall) with a railing on the
    /// open side, a railing round the rim (open at the stairs' top), and on the floor a feature in each
    /// quarter (pillars, a ruined corner, a platform, a two-tier mound, a pool, a boulder or nothing) and one
    /// to four artifacts over the middle of some quarters (on top of a platform or mound).
    fn pit(&mut self, p: &PitPlan) {
        let (lx, lz) = if p.swap {
            (p.z1 - p.z0, p.x1 - p.x0)
        } else {
            (p.x1 - p.x0, p.z1 - p.z0)
        };
        let to_world = |a: f32, b: f32, lo: f32, hi: f32, flip: bool| {
            if flip {
                (hi - b, hi - a)
            } else {
                (lo + a, lo + b)
            }
        };
        // A local box to the world.
        let put = |b: &mut Builder, min: Vec3, max: Vec3, mat: Mat| {
            let (ax0, ax1, az0, az1) = if p.swap {
                (min.z, max.z, min.x, max.x)
            } else {
                (min.x, max.x, min.z, max.z)
            };
            let (x0, x1) = to_world(ax0, ax1, p.x0, p.x1, p.flip_x);
            let (z0, z1) = to_world(az0, az1, p.z0, p.z1, p.flip_z);
            b.add(Vec3::new(x0, min.y, z0), Vec3::new(x1, max.y, z1), mat);
        };
        let (w, bottom) = (PIT_STAIR, -p.depth);
        let v = Vec3::new;
        // Walls under the 1 m asphalt (the south and north ones over the corners) and the floor.
        let (wy0, wy1) = (bottom - 0.5, -1.0);
        self.terrain = true;
        put(self, v(-1.0, wy0, -1.0), v(lx + 1.0, wy1, 0.0), Mat::Stone);
        put(
            self,
            v(-1.0, wy0, lz),
            v(lx + 1.0, wy1, lz + 1.0),
            Mat::Stone,
        );
        put(self, v(-1.0, wy0, 0.0), v(0.0, wy1, lz), Mat::Stone);
        put(self, v(lx, wy0, 0.0), v(lx + 1.0, wy1, lz), Mat::Stone);
        put(
            self,
            v(0.0, bottom - 0.5, 0.0),
            v(lx, bottom, lz),
            Mat::Grass,
        );
        self.terrain = false;
        // Rim railing, open where the stairs start.
        let (r, rh) = (0.08, 1.0);
        put(self, v(w, 0.0, -r), v(lx + r, rh, 0.0), Mat::Metal);
        put(self, v(-r, 0.0, lz), v(lx + r, rh, lz + r), Mat::Metal);
        put(self, v(-r, 0.0, w), v(0.0, rh, lz), Mat::Metal);
        put(self, v(lx, 0.0, 0.0), v(lx + r, rh, lz), Mat::Metal);

        // A piece of the stair strip along side `s` (0 south, 1 east, 2 north, 3 west, counterclockwise
        // from the south-west corner), from `ta` to `tb` m from the side's start corner, `a` to `c` m from
        // the wall.
        let piece = |b: &mut Builder,
                     s: u32,
                     (ta, tb): (f32, f32),
                     (a, c): (f32, f32),
                     (y0, y1): (f32, f32),
                     mat: Mat| {
            let (min, max) = match s {
                0 => (v(ta, y0, a), v(tb, y1, c)),
                1 => (v(lx - c, y0, ta), v(lx - a, y1, tb)),
                2 => (v(lx - tb, y0, lz - c), v(lx - ta, y1, lz - a)),
                _ => (v(a, y0, lz - tb), v(c, y1, lz - ta)),
            };
            put(b, min, max, mat);
        };
        let steps = (p.depth / RISE).round() as i32;
        let (mut i, mut s, mut t) = (0, 0u32, 0.0f32);
        while i < steps && s < 4 {
            let len = if s % 2 == 0 { lx } else { lz };
            let end = len - w;
            while i < steps && t + RUN <= end + 1e-3 {
                let top = -((i + 1) as f32) * RISE;
                piece(self, s, (t, t + RUN), (0.0, w), (bottom, top), Mat::Stair);
                // No railing on the last steps (under 0.75 m): the way off the stairs onto the floor.
                if steps - i > 3 {
                    piece(
                        self,
                        s,
                        (t, t + RUN),
                        (w - r, w),
                        (top, top + rh),
                        Mat::Metal,
                    );
                }
                t += RUN;
                i += 1;
            }
            if i >= steps {
                break;
            }
            // Landing in the next corner, railed on the part beside the pit.
            let top = -(i as f32) * RISE;
            piece(self, s, (t, len), (0.0, w), (bottom, top), Mat::Stair);
            piece(self, s, (t, end), (w - r, w), (top, top + rh), Mat::Metal);
            s += 1;
            t = w;
        }

        // The floor inside the stair strips in four quarters, each with a feature that keeps its middle free
        // (a platform or mound fills it, the artifact floats on top).
        let (fx0, fx1, fz0, fz1) = (w + 0.6, lx - w - 0.6, w + 0.6, lz - w - 0.6);
        let (mx, mz) = ((fx0 + fx1) / 2.0, (fz0 + fz1) / 2.0);
        let quarters = [
            (fx0, mx, fz0, mz),
            (mx, fx1, fz0, mz),
            (fx0, mx, mz, fz1),
            (mx, fx1, mz, fz1),
        ];
        let mut tops = [bottom; 4];
        for (q, &(qx0, qx1, qz0, qz1)) in quarters.iter().enumerate() {
            // 0.6 m clear on each side: walkways of 1.2 m between quarters and along the stairs.
            let (qx0, qx1, qz0, qz1) = (qx0 + 0.6, qx1 - 0.6, qz0 + 0.6, qz1 - 0.6);
            let (cx, cz) = ((qx0 + qx1) / 2.0, (qz0 + qz1) / 2.0);
            let room = (qx1 - qx0).min(qz1 - qz0);
            let feature = [
                Feature::Empty,
                Feature::Pillars,
                Feature::Ruin,
                Feature::Platform,
                Feature::Mound,
                Feature::Pool,
                Feature::Boulder,
            ][self.rng.below(7) as usize];
            match feature {
                Feature::Empty => {}
                Feature::Pillars => {
                    // In a narrow quarter two pillars would overlap (and their faces flicker): the later
                    // one is left out.
                    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
                    for (px, pz) in [(qx0, qz0), (qx1, qz0), (qx0, qz1), (qx1, qz1)] {
                        if !self.rng.chance(0.6) {
                            continue;
                        }
                        let half = self.rng.range(0.3, 0.45);
                        let h = self.rng.range(2.0, 7.0);
                        let (x, z) = (
                            px + (cx - px).signum() * half,
                            pz + (cz - pz).signum() * half,
                        );
                        if placed.iter().any(|&(ox, oz, oh)| {
                            (x - ox).abs() < half + oh && (z - oz).abs() < half + oh
                        }) {
                            continue;
                        }
                        placed.push((x, z, half));
                        put(
                            self,
                            v(x - half, bottom, z - half),
                            v(x + half, bottom + h, z + half),
                            Mat::Stone,
                        );
                    }
                }
                Feature::Ruin => {
                    let (ha, hb) = (self.rng.range(1.2, 1.8), self.rng.range(2.0, 3.0));
                    put(
                        self,
                        v(qx0, bottom, qz0),
                        v(qx1, bottom + ha, qz0 + 0.4),
                        Mat::Stone,
                    );
                    put(
                        self,
                        v(qx0, bottom, qz0 + 0.4),
                        v(qx0 + 0.4, bottom + hb, qz1),
                        Mat::Stone,
                    );
                }
                Feature::Platform | Feature::Mound => {
                    let half = (room / 2.0 - 0.2).min(1.6);
                    put(
                        self,
                        v(cx - half, bottom, cz - half),
                        v(cx + half, bottom + 0.5, cz + half),
                        Mat::Stair,
                    );
                    tops[q] = bottom + 0.5;
                    if matches!(feature, Feature::Mound) && half > 1.0 {
                        let h2 = half * 0.55;
                        put(
                            self,
                            v(cx - h2, bottom + 0.5, cz - h2),
                            v(cx + h2, bottom + 1.0, cz + h2),
                            Mat::Stone,
                        );
                        tops[q] = bottom + 1.0;
                    }
                }
                Feature::Pool => {
                    let half = (room / 2.0 - 0.2).min(1.8);
                    put(
                        self,
                        v(cx - half, bottom, cz - half),
                        v(cx + half, bottom + 0.06, cz + half),
                        Mat::Water,
                    );
                    tops[q] = bottom + 0.06;
                }
                Feature::Boulder => {
                    let size = self.rng.range(0.8, 1.4).min(room / 2.0);
                    let h = self.rng.range(0.6, 1.5);
                    let (x, z) = if self.rng.chance(0.5) {
                        (qx0, qz1 - size)
                    } else {
                        (qx1 - size, qz0)
                    };
                    put(
                        self,
                        v(x, bottom, z),
                        v(x + size, bottom + h, z + size),
                        Mat::Stone,
                    );
                }
            }
        }
        // One to four artifacts, each over the middle of its own quarter.
        let mut order = [0usize, 1, 2, 3];
        for k in (1..4).rev() {
            let j = self.rng.below(k as u32 + 1) as usize;
            order.swap(k, j);
        }
        let n = 1 + self.rng.below(4) as usize;
        for &q in &order[..n] {
            let (qx0, qx1, qz0, qz1) = quarters[q];
            let c = v((qx0 + qx1) / 2.0, tops[q] + 1.1, (qz0 + qz1) / 2.0);
            self.artifacts.push(p.world(c));
        }
    }

    /// Raised block: a stone terrace with a flight of steps from the street on its south and north sides.
    fn terrace(&mut self, block: &Block) {
        let (x0, z0, e) = (block.x0, block.z0, block.e);
        if e <= 0.0 {
            return;
        }
        self.terrain = true;
        self.add(
            Vec3::new(x0, 0.0, z0),
            Vec3::new(x0 + BLOCK, e, z0 + BLOCK),
            Mat::Stone,
        );
        self.terrain = false;
        let n = (e / RISE).round() as i32;
        let len = n as f32 * RUN;
        for (za, zb) in [(z0 - 1.6, z0), (z0 + BLOCK, z0 + BLOCK + 1.6)] {
            let start = self.rng.range(x0 + 0.5, x0 + BLOCK - len - 0.5);
            let up_x = self.rng.chance(0.5);
            for i in 0..n {
                let x = if up_x {
                    start + i as f32 * RUN
                } else {
                    start + len - (i + 1) as f32 * RUN
                };
                self.add(
                    Vec3::new(x, 0.0, za),
                    Vec3::new(x + RUN, (i + 1) as f32 * RISE, zb),
                    Mat::Stair,
                );
            }
        }
    }

    /// A wall of thickness `t` centered on `v`, running from `u0` to `u1` along x (or z), with sorted openings.
    #[allow(clippy::too_many_arguments)]
    fn wall(
        &mut self,
        along_x: bool,
        u0: f32,
        u1: f32,
        v: f32,
        y0: f32,
        h: f32,
        t: f32,
        openings: &[Opening],
        mat: Mat,
    ) {
        let (v0, v1) = (v - t / 2.0, v + t / 2.0);
        let mut cursor = u0;
        for o in openings {
            let a = (o.c - o.w / 2.0).max(cursor);
            let c = (o.c + o.w / 2.0).min(u1);
            if c <= a {
                continue;
            }
            self.add_uv(along_x, cursor, a, v0, v1, y0, y0 + h, mat);
            self.add_uv(along_x, a, c, v0, v1, y0, y0 + o.bottom, mat);
            self.add_uv(along_x, a, c, v0, v1, y0 + o.top, y0 + h, mat);
            cursor = c;
        }
        self.add_uv(along_x, cursor, u1, v0, v1, y0, y0 + h, mat);
    }

    /// The given doors plus windows every 3 m (70 % chance each, times the form's share) clear of them;
    /// sorted by position. Windows are 1.2 m wide from 1 m to 2.3 m above the floor, scaled by the form about
    /// their middle; `slit` makes them a bunker's: 0.9 m wide, 0.3 m high, a 30 % chance.
    fn openings(&mut self, u0: f32, u1: f32, doors: Vec<Opening>, slit: bool) -> Vec<Opening> {
        let form = self.city.form;
        let (ww, wh, share) = (
            form.window_width(),
            form.window_height(),
            form.window_share(),
        );
        let (w, bottom, top, chance) = if slit {
            (0.9 * ww, 1.65 - 0.15 * wh, 1.65 + 0.15 * wh, 0.3 * share)
        } else if wh == 1.0 {
            (1.2 * ww, 1.0, 2.3, 0.7 * share)
        } else {
            (1.2 * ww, 1.65 - 0.65 * wh, 1.65 + 0.65 * wh, 0.7 * share)
        };
        let mut v = doors.clone();
        let mut u = u0 + 2.0;
        while u < u1 - 1.5 {
            let clear = doors
                .iter()
                .all(|d| (u - d.c).abs() > d.w / 2.0 + 1.0 + (w - 1.2) / 2.0);
            if clear && self.rng.chance(chance) {
                v.push(Opening {
                    c: u,
                    w,
                    bottom,
                    top,
                });
            }
            u += 3.0;
        }
        v.sort_by(|a, b| a.c.total_cmp(&b.c));
        v
    }

    /// Building on a terrace at height `e`: outer walls with windows, a street door and the passage gaps,
    /// four rooms per floor joined by doors, a switchback stairwell in the south-west corner (the top flight
    /// leads to the roof), railings at each stair hole and a parapet on the roof.
    /// Stairwell: two lanes side by side along x with a landing at each end. Flight k climbs in lane k % 2
    /// (+x in lane 0, -x in lane 1), so the next flight starts where the last one ends, and the slab above
    /// flight k has its hole over that lane only; flights never stack inside one another's head room.
    /// Floor slabs stop at the inner face of the outer walls, so no faces overlap.
    /// The style changes it floor by floor: each floor has its own north-east corner (`tiers`; where a floor
    /// steps back, the slab below it is a terrace with a parapet, `setback`), a building on stilts has an open
    /// ground floor (`stilts_ground`), a bunker thick walls, slit windows and a heavy parapet, a ruin has no
    /// slab, flight or roof from its broken floor up and the wall of each side breaks at its own height
    /// (`broken_wall`). The roof form stands on the top floor's roof (`roof_form`).
    fn building(&mut self, bl: &Building, e: f32) -> Roof {
        for w in &bl.wings {
            self.wing(w, e, bl.wall, bl.floor);
        }
        let (x0, z0, x1, z1) = (bl.x0, bl.z0, bl.x1, bl.z1);
        let steps = (FH / RISE) as i32;
        let (sx0, sx1) = (stair_x0(x0), stair_x1(x0));
        let sz0 = z0 + T;
        let sz1 = stair_z1(z0);
        let (ix0, iz0) = (x0 + T, z0 + T);
        let door_side = self.rng.below(4);
        let stilts = bl.style == Style::Stilts;
        let ruin = bl.style == Style::Ruin;
        let bunker = bl.style == Style::Bunker;
        // The north-east corner of floor k (the roof level has the top floor's).
        let tier = |k: u32| bl.tiers[k.min(bl.floors - 1) as usize];
        let (tx1, tz1) = tier(bl.floors);
        let balconies = self.balcony_plan(bl);
        self.building_rooms(bl, e);
        // Cover spots outside: at each corner on the terrace, pressed to one of the two walls right at the
        // edge (peeking around it; escapes: around the corner 1.5 m along the other wall, or 1.8 m back along
        // its own), and on one random roof corner inside the parapet (not the stairwell's; escape: 3 m back
        // from the edge).
        let top = e + bl.floors as f32 * FH;
        for (cx, cz, sx, sz) in [
            (x0, z0, 1.0, 1.0),
            (x1, z0, -1.0, 1.0),
            (x0, z1, 1.0, -1.0),
            (x1, z1, -1.0, -1.0),
        ] {
            let out = Vec3::new(cx - sx * 0.35, e, cz - sz * 0.35);
            let (pos, around, back) = if self.rng.chance(0.5) {
                (
                    Vec3::new(cx - sx * 0.35, e, cz + sz * 0.25),
                    Vec3::new(cx + sx * 1.5, e, cz - sz * 0.35),
                    Vec3::new(cx - sx * 0.35, e, cz + sz * 1.8),
                )
            } else {
                (
                    Vec3::new(cx + sx * 0.25, e, cz - sz * 0.35),
                    Vec3::new(cx - sx * 0.35, e, cz + sz * 1.5),
                    Vec3::new(cx + sx * 1.8, e, cz - sz * 0.35),
                )
            };
            self.spots.push(Spot {
                pos,
                escapes: vec![vec![out, around], vec![back]],
                kind: SpotKind::Corner,
            });
        }
        let corner = 1 + self.rng.below(3) as usize;
        let (cx, cz, sx, sz) = [
            (x0, z0, 1.0, 1.0),
            (tx1, z0, -1.0, 1.0),
            (x0, tz1, 1.0, -1.0),
            (tx1, tz1, -1.0, -1.0),
        ][corner];
        let pos = Vec3::new(cx + sx * (T + 0.5), top, cz + sz * (T + 0.5));
        if !ruin {
            self.spots.push(Spot {
                pos,
                escapes: vec![vec![pos + Vec3::new(sx, 0.0, sz) * 3.0]],
                kind: SpotKind::Roof,
            });
        }

        self.add(
            Vec3::new(ix0, e, iz0),
            Vec3::new(x1 - T, e + 0.05, z1 - T),
            bl.floor,
        );
        for k in 0..=bl.floors {
            let y = e + k as f32 * FH;
            let roof = k == bl.floors;
            let (cx1, cz1) = tier(k);
            let (cix1, ciz1) = (cx1 - T, cz1 - T);
            if k > 0 && !roof && tier(k - 1) != (cx1, cz1) {
                self.setback(bl, tier(k - 1), (cx1, cz1), y);
            }
            if stilts && k == 0 {
                self.stilts_ground(bl, e);
            } else if !(roof && (ruin || bl.roof == Roof::Open)) {
                let h = if !roof {
                    FH
                } else if bunker {
                    0.8
                } else {
                    1.0
                };
                for side in 0..4 {
                    if ruin && k >= bl.broken && k > bl.tops[side as usize] {
                        continue;
                    }
                    let along_x = side < 2;
                    let (u0, u1) = if along_x { (x0, cx1) } else { (iz0, ciz1) };
                    let v =
                        [z0 + T / 2.0, cz1 - T / 2.0, x0 + T / 2.0, cx1 - T / 2.0][side as usize];
                    let mut doors: Vec<Opening> = bl
                        .gaps
                        .iter()
                        .filter(|g| g.floor == k && g.side == side)
                        .map(|g| g.opening)
                        .collect();
                    if k == 0 && side == door_side {
                        // Clear of the stairwell on the south side and of the interior wall.
                        let lo = if side == 0 { sx1 + 1.5 } else { u0 + 1.5 };
                        let m = if along_x { bl.xm } else { bl.zm };
                        let c = (0..8)
                            .map(|_| self.rng.range(lo, u1 - 1.5))
                            .find(|c| (c - m).abs() > 1.5);
                        doors.extend(c.map(|c| self.door(c)));
                    }
                    let mut ops = if roof {
                        doors.sort_by(|a, b| a.c.total_cmp(&b.c));
                        doors
                    } else {
                        self.openings(u0, u1, doors, bunker)
                    };
                    // Balconies: in the window columns the building rolled, from the first floor up, on a
                    // side with no wing or passage and no terrace under it; the window becomes a door.
                    let out_face = [z0, cz1, x0, cx1][side as usize];
                    let under_same = match side {
                        1 => tier(k.saturating_sub(1)).1 == cz1,
                        3 => tier(k.saturating_sub(1)).0 == cx1,
                        _ => true,
                    };
                    let mut balconies_here = Vec::new();
                    if let Some(plan) = balconies
                        && !roof
                        && k > 0
                        && k < bl.broken
                        && under_same
                        && !bl.wings.iter().any(|w| w.side == side)
                        && !bl.gaps.iter().any(|g| g.side == side)
                    {
                        for o in ops.iter_mut().filter(|o| o.bottom > 0.0) {
                            let stairwell = match side {
                                0 => o.c < sx1 + 1.0,
                                2 => o.c < sz1 + 1.0,
                                _ => false,
                            };
                            let column = ((o.c - u0 - 2.0) / 3.0).round() as i32;
                            if stairwell || !plan.has(side, column) {
                                continue;
                            }
                            o.bottom = 0.0;
                            o.top = o.top.max(2.2);
                            balconies_here.push((o.c, o.w));
                        }
                    }
                    // Cover spots: 0.35 m inside the windows of every floor (close to the glass, in the
                    // light from the window), away from the stairwell; escapes: a step to either side behind
                    // the wall, or 1.8 m deeper into the room.
                    if !roof && k < bl.broken {
                        for o in ops.iter().filter(|o| o.bottom > 0.0) {
                            let inside = T + 0.35;
                            let (spot, inward) = match side {
                                0 => (Vec3::new(o.c, y, z0 + inside), Vec3::Z),
                                1 => (Vec3::new(o.c, y, cz1 - inside), -Vec3::Z),
                                2 => (Vec3::new(x0 + inside, y, o.c), Vec3::X),
                                _ => (Vec3::new(cx1 - inside, y, o.c), -Vec3::X),
                            };
                            let along = if along_x { Vec3::X } else { Vec3::Z };
                            let aside = along * (o.w / 2.0 + 0.45);
                            let in_stairwell = spot.x < sx1 + 1.0 && spot.z < sz1 + 1.0;
                            if !in_stairwell {
                                self.spots.push(Spot {
                                    pos: spot,
                                    escapes: vec![
                                        vec![spot + aside],
                                        vec![spot - aside],
                                        vec![spot + inward * 1.8],
                                    ],
                                    kind: SpotKind::Window,
                                });
                            }
                        }
                    }
                    if ruin && k >= bl.broken {
                        if k == bl.tops[side as usize] {
                            self.broken_wall(along_x, u0, u1, v, y, h, &ops, bl.wall);
                        } else {
                            self.wall(along_x, u0, u1, v, y, h, T, &ops, bl.wall);
                        }
                    } else if bunker {
                        // Thicker outward; the walls along x take the corners.
                        let out = [-1.0, 1.0, -1.0, 1.0][side as usize] * BUNKER;
                        let (a, b) = if along_x {
                            (u0 - BUNKER, u1 + BUNKER)
                        } else {
                            (u0, u1)
                        };
                        self.wall(
                            along_x,
                            a,
                            b,
                            v + out / 2.0,
                            y,
                            h,
                            T + BUNKER,
                            &ops,
                            bl.wall,
                        );
                    } else {
                        self.wall(along_x, u0, u1, v, y, h, T, &ops, bl.wall);
                    }
                    for (c, w) in balconies_here {
                        self.balcony(
                            side,
                            out_face,
                            c,
                            w,
                            y,
                            balconies.unwrap_or_default(),
                            bl.wall,
                        );
                    }
                }
            }
            if roof {
                break;
            }
            // A ruin's broken floors are walls only.
            if k >= bl.broken {
                continue;
            }
            // Interior walls, two doors each, kept away from the crossing; they stop under the slab above, so
            // their tops don't share the floor plane of the next story. Left out where the floor is too small
            // for them and on an open ground floor.
            let (xm, zm) = (bl.xm, bl.zm);
            if bl.inner && xm <= cx1 - 3.0 && zm <= cz1 - 3.0 && !(stilts && k == 0) {
                let d1 = self.rng.range(ix0 + 1.2, xm - 1.5);
                let d2 = self.rng.range(xm + 1.5, cix1 - 1.2);
                let doors = [self.door(d1), self.door(d2)];
                self.wall(true, ix0, cix1, zm, y, FH - 0.2, 0.2, &doors, Mat::Interior);
                let d1 = self.rng.range(sz1 + 0.8, zm - 1.5);
                let d2 = self.rng.range(zm + 1.5, ciz1 - 1.2);
                let doors = [self.door(d1), self.door(d2)];
                // Under a ruin's lost quarters the crossing shows: one wall a little lower.
                let open = ruin && k + 1 == bl.broken && bl.holes.contains(&true);
                let h = if open { FH - 0.25 } else { FH - 0.2 };
                self.wall(false, iz0, ciz1, xm, y, h, 0.2, &doors, Mat::Interior);
            }

            let lane = k % 2;
            let lz0 = sz0 + lane as f32 * LANE;
            let lz1 = lz0 + LANE;
            for i in 0..steps {
                let a = if lane == 0 {
                    sx0 + i as f32 * RUN
                } else {
                    sx1 - (i + 1) as f32 * RUN
                };
                self.add(
                    Vec3::new(a, y, lz0),
                    Vec3::new(a + RUN, y + (i + 1) as f32 * RISE, lz1),
                    Mat::Stair,
                );
            }
            // Slab above with the hole over this flight's lane, as boxes around it; railings on the open
            // sides of the hole (lane 0 lies against the south wall), inside the hole's lane: the next flight
            // starts in the other lane at the slab's height, and a railing there would cut into its steps.
            // A ruin's top slab may have lost the quarters east of the interior wall.
            let top = y + FH;
            let (y0, y1) = (top - 0.2, top);
            // Where the floor above steps back, the slab is cut at its outer walls, so the terrace and the
            // floor of the room above are faces of their own (outdoor and indoor light).
            let cut = tier(k + 1);
            self.slab((ix0, iz0, sx0, ciz1), y0, y1, cut, bl.floor);
            if k + 1 == bl.broken && ruin && bl.holes.contains(&true) {
                self.add(Vec3::new(sx1, y0, iz0), Vec3::new(xm, y1, ciz1), bl.floor);
                if !bl.holes[0] {
                    self.add(Vec3::new(xm, y0, iz0), Vec3::new(cix1, y1, zm), bl.floor);
                }
                if !bl.holes[1] {
                    self.add(Vec3::new(xm, y0, zm), Vec3::new(cix1, y1, ciz1), bl.floor);
                }
            } else {
                self.slab((sx1, iz0, cix1, ciz1), y0, y1, cut, bl.floor);
            }
            self.add(Vec3::new(sx0, y0, iz0), Vec3::new(sx1, y1, lz0), bl.floor);
            self.slab((sx0, lz1, sx1, ciz1), y0, y1, cut, bl.floor);
            self.add(
                Vec3::new(sx0, top, lz1 - 0.08),
                Vec3::new(sx1, top + 1.0, lz1),
                Mat::Metal,
            );
            if lane == 1 {
                self.add(
                    Vec3::new(sx0, top, lz0),
                    Vec3::new(sx1, top + 1.0, lz0 + 0.08),
                    Mat::Metal,
                );
            }
        }
        // The roof that stands: a ruin has none (open to the sky), a form with no room on the top is flat.
        match bl.roof {
            r if walkable(r) => r,
            _ if ruin => Roof::Open,
            r if self.roof_form(bl, top, (tx1, tz1)) => r,
            _ => Roof::Flat,
        }
    }

    /// Whether and how a building has balconies (`Balconies`): none on bunkers and ruins or with the form's
    /// share at 0 (then nothing is rolled, so the classic city keeps its numbers). Some buildings have none
    /// (fewer the higher the share), the others about the share of their window columns, give or take 40 %.
    fn balcony_plan(&mut self, bl: &Building) -> Option<Balconies> {
        let share = self.city.form.balconies();
        if share <= 0.0 || matches!(bl.style, Style::Bunker | Style::Ruin) {
            return None;
        }
        let none = (1.0 - share) * 0.45;
        let seed = self.rng.next();
        let skip = self.rng.chance(none);
        let columns = (share * self.rng.range(0.6, 1.4) / (1.0 - none)).min(1.0);
        let depth = self.rng.range(BALCONY_DEPTH.0, BALCONY_DEPTH.1);
        let solid = self.rng.chance(0.5);
        (!skip).then_some(Balconies {
            seed,
            columns,
            depth,
            solid,
        })
    }

    /// A balcony in front of the door at `c` (`w` wide) on `side` (outer face at `face`) of the floor at `y`:
    /// a slab out from the wall and a railing 1 m high round it, a wall-coloured parapet or a thin metal one.
    #[allow(clippy::too_many_arguments)]
    fn balcony(
        &mut self,
        side: u32,
        face: f32,
        c: f32,
        w: f32,
        y: f32,
        plan: Balconies,
        wall: Mat,
    ) {
        let out = if side.is_multiple_of(2) { -1.0 } else { 1.0 };
        let half = ((w + 0.6) / 2.0).min(1.45);
        let (rail, mat) = if plan.solid {
            (0.12, wall)
        } else {
            // As thick as the stair railings: thinner ones would not hold on to the wall (`carve::CONTACT`).
            (0.08, Mat::Metal)
        };
        let d = plan.depth;
        // (along the wall, out from it, up) -> a box.
        let mut put = |(a0, a1): (f32, f32), (n0, n1): (f32, f32), (y0, y1): (f32, f32), m: Mat| {
            let (n0, n1) = (face + out * n0, face + out * n1);
            let (n0, n1) = (n0.min(n1), n0.max(n1));
            if side < 2 {
                self.add(Vec3::new(a0, y0, n0), Vec3::new(a1, y1, n1), m);
            } else {
                self.add(Vec3::new(n0, y0, a0), Vec3::new(n1, y1, a1), m);
            }
        };
        let (a0, a1) = (c - half, c + half);
        put((a0, a1), (0.0, d), (y - 0.2, y), wall);
        put((a0, a1), (d - rail, d), (y, y + 1.0), mat);
        put((a0, a0 + rail), (0.0, d - rail), (y, y + 1.0), mat);
        put((a1 - rail, a1), (0.0, d - rail), (y, y + 1.0), mat);
    }

    /// A slab piece (`x0, z0, x1, z1`) from `y0` to `y1`, cut where the floor above it ends (`cut`: its
    /// north-east corner): the part under the floor above, the terrace east of it (the whole depth), the
    /// terrace north of it. One box when the floor above covers it all.
    fn slab(
        &mut self,
        (x0, z0, x1, z1): (f32, f32, f32, f32),
        y0: f32,
        y1: f32,
        (hx, hz): (f32, f32),
        mat: Mat,
    ) {
        let xc = if x0 < hx && hx < x1 { hx } else { x1 };
        if xc < x1 {
            self.add(Vec3::new(xc, y0, z0), Vec3::new(x1, y1, z1), mat);
        }
        let zc = if z0 < hz && hz < z1 { hz } else { z1 };
        if zc < z1 {
            self.add(Vec3::new(x0, y0, zc), Vec3::new(xc, y1, z1), mat);
        }
        self.add(Vec3::new(x0, y0, z0), Vec3::new(xc, y1, zc), mat);
    }

    /// The building's indoor volumes: inside the outer walls of each floor up to its slab's top (floors with
    /// the same corner share one); under stilts only the stairwell's core on the ground; on a ruin nothing
    /// from its broken floor up, nor under the lost quarters of its top slab.
    fn building_rooms(&mut self, bl: &Building, e: f32) {
        let (ix0, iz0) = (bl.x0 + T, bl.z0 + T);
        let room = |k0: u32, k1: u32, (x1, z1): (f32, f32)| Aabb {
            min: Vec3::new(ix0, e + k0 as f32 * FH, iz0),
            max: Vec3::new(x1 - T, e + k1 as f32 * FH, z1 - T),
        };
        let floors = bl.broken.min(bl.floors);
        let holes = bl.holes.contains(&true);
        let whole = if holes { floors - 1 } else { floors };
        let mut k = u32::from(bl.style == Style::Stilts);
        while k < whole {
            let corner = bl.tiers[k as usize];
            let mut end = k + 1;
            while end < whole && bl.tiers[end as usize] == corner {
                end += 1;
            }
            self.rooms.push(room(k, end, corner));
            k = end;
        }
        if holes {
            let (xm, zm, x1, z1) = (bl.xm, bl.zm, bl.x1 - T, bl.z1 - T);
            let (y0, y1) = (e + (floors - 1) as f32 * FH, e + floors as f32 * FH);
            self.rooms.push(Aabb {
                min: Vec3::new(ix0, y0, iz0),
                max: Vec3::new(xm, y1, z1),
            });
            for (lost, z0, z1) in [(bl.holes[0], iz0, zm), (bl.holes[1], zm, z1)] {
                if !lost {
                    self.rooms.push(Aabb {
                        min: Vec3::new(xm, y0, z0),
                        max: Vec3::new(x1, y1, z1),
                    });
                }
            }
        }
        if bl.style == Style::Stilts {
            self.rooms.push(Aabb {
                min: Vec3::new(ix0, e, iz0),
                max: Vec3::new(stilts_core(bl.x0) - 0.2, e + FH, stair_z1(bl.z0)),
            });
        }
    }

    /// Where a floor steps back from the one below (`below` and `here` their north-east corners), the slab
    /// below is a terrace: a 1 m parapet on the lower floor's walls wherever the upper floor's walls do not
    /// stand on them.
    fn setback(&mut self, bl: &Building, below: (f32, f32), here: (f32, f32), y: f32) {
        let (x0, z0) = (bl.x0, bl.z0);
        let ((bx1, bz1), (hx1, hz1)) = (below, here);
        let (m, h) = (bl.wall, 1.0);
        self.wall(true, hx1, bx1, z0 + T / 2.0, y, h, T, &[], m);
        let north = if hz1 < bz1 { x0 } else { hx1 };
        self.wall(true, north, bx1, bz1 - T / 2.0, y, h, T, &[], m);
        if hz1 < bz1 {
            self.wall(false, hz1, bz1 - T, x0 + T / 2.0, y, h, T, &[], m);
        }
        let east = if hx1 < bx1 { z0 + T } else { hz1 };
        self.wall(false, east, bz1 - T, bx1 - T / 2.0, y, h, T, &[], m);
    }

    /// The open ground floor of a building on stilts: a ring beam under the first floor's walls, pillars on
    /// the line of the walls at most 4.5 m apart, and the stairwell's core down to the street (walls round the
    /// west landing and both lanes, a door on its east side into the free lane, which leads to the landing
    /// where the first flight starts).
    fn stilts_ground(&mut self, bl: &Building, e: f32) {
        let (x0, z0, x1, z1) = (bl.x0, bl.z0, bl.x1, bl.z1);
        let (xc, zc) = (stilts_core(x0), stair_z1(z0) + 0.2);
        let (beam, top) = (e + FH - 0.6, e + FH);
        for (min, max) in [
            (Vec3::new(x0, beam, z0), Vec3::new(x1, top, z0 + T)),
            (Vec3::new(x0, beam, z1 - T), Vec3::new(x1, top, z1)),
            (Vec3::new(x0, beam, z0 + T), Vec3::new(x0 + T, top, z1 - T)),
            (Vec3::new(x1 - T, beam, z0 + T), Vec3::new(x1, top, z1 - T)),
        ] {
            self.add(min, max, bl.wall);
        }
        let mut posts = Vec::new();
        let n = ((x1 - x0 - T) / 4.5).ceil().max(1.0) as i32;
        for i in 0..=n {
            let x = x0 + T / 2.0 + i as f32 * (x1 - x0 - T) / n as f32;
            posts.extend([Vec2::new(x, z0 + T / 2.0), Vec2::new(x, z1 - T / 2.0)]);
        }
        let m = ((z1 - z0 - T) / 4.5).ceil().max(1.0) as i32;
        for j in 1..m {
            let z = z0 + T / 2.0 + j as f32 * (z1 - z0 - T) / m as f32;
            posts.extend([Vec2::new(x0 + T / 2.0, z), Vec2::new(x1 - T / 2.0, z)]);
        }
        for p in posts {
            if p.x < xc + 0.5 && p.y < zc + 0.5 {
                continue;
            }
            self.add(
                Vec3::new(p.x - 0.3, e, p.y - 0.3),
                Vec3::new(p.x + 0.3, beam, p.y + 0.3),
                bl.wall,
            );
        }
        self.add(Vec3::new(x0, e, z0), Vec3::new(xc, beam, z0 + T), bl.wall);
        self.add(
            Vec3::new(x0, e, z0 + T),
            Vec3::new(x0 + T, beam, zc),
            bl.wall,
        );
        self.add(
            Vec3::new(x0 + T, e, zc - 0.2),
            Vec3::new(xc, top - 0.2, zc),
            bl.wall,
        );
        let door = self.door(stair_z1(z0) - LANE / 2.0);
        self.wall(
            false,
            z0 + T,
            zc - 0.2,
            xc - 0.1,
            e,
            FH - 0.2,
            0.2,
            &[door],
            bl.wall,
        );
    }

    /// A ruin's wall at the top of its side: the pieces between the openings each stand with a 55 % chance,
    /// the sills always (they stand on the wall below), a lintel only when the pieces on both sides of it
    /// stand, so nothing hangs in the air.
    #[allow(clippy::too_many_arguments)]
    fn broken_wall(
        &mut self,
        along_x: bool,
        u0: f32,
        u1: f32,
        v: f32,
        y0: f32,
        h: f32,
        openings: &[Opening],
        mat: Mat,
    ) {
        let (v0, v1) = (v - T / 2.0, v + T / 2.0);
        let mut cursor = u0;
        let mut left = self.rng.chance(0.55);
        for o in openings {
            let a = (o.c - o.w / 2.0).max(cursor);
            let c = (o.c + o.w / 2.0).min(u1);
            if c <= a {
                continue;
            }
            if left {
                self.add_uv(along_x, cursor, a, v0, v1, y0, y0 + h, mat);
            }
            self.add_uv(along_x, a, c, v0, v1, y0, y0 + o.bottom, mat);
            let right = self.rng.chance(0.55);
            if left && right {
                self.add_uv(along_x, a, c, v0, v1, y0 + o.top, y0 + h, mat);
            }
            left = right;
            cursor = c;
        }
        if left {
            self.add_uv(along_x, cursor, u1, v0, v1, y0, y0 + h, mat);
        }
    }

    /// A roof form on the roof at `top` of the top floor (north-east corner `corner`), on the part of the roof
    /// away from the stairwell's exit (north of it or east of it, whichever is larger; none when neither
    /// leaves 1.2 m: the small top of a pyramid or a slender tower takes a small form) and 0.6 m inside the
    /// parapet: tiers (2-3 shrinking boxes), a spire (shrinking boxes and a needle) or a gable (long boxes
    /// stepping up from two sides to a ridge). False when there was no room for it.
    fn roof_form(&mut self, bl: &Building, top: f32, (cx1, cz1): (f32, f32)) -> bool {
        let (x0, z0) = (bl.x0, bl.z0);
        let m = T + 0.6;
        let north = (x0 + m, stair_z1(z0) + 1.6, cx1 - m, cz1 - m);
        let east = (stair_x1(x0) + 2.2, z0 + m, cx1 - m, cz1 - m);
        let short = |r: (f32, f32, f32, f32)| (r.2 - r.0).min(r.3 - r.1);
        let (a0, b0, a1, b1) = if short(north) >= short(east) {
            north
        } else {
            east
        };
        let side = short((a0, b0, a1, b1));
        if side < ROOF_FORM_SIDE {
            return false;
        }
        let (cx, cz) = ((a0 + a1) / 2.0, (b0 + b1) / 2.0);
        match bl.roof {
            Roof::Tiers => {
                let n = 2 + self.rng.below(2);
                let inset = side / (2 * n + 1) as f32;
                let mut y = top;
                for i in 0..n {
                    let s = i as f32 * inset;
                    let h = self.rng.range(1.5, 3.0);
                    self.add(
                        Vec3::new(a0 + s, y, b0 + s),
                        Vec3::new(a1 - s, y + h, b1 - s),
                        bl.wall,
                    );
                    y += h;
                }
            }
            Roof::Spire => {
                let mut half = (side / 2.0 * 0.8).min(2.0);
                let mut y = top;
                for _ in 0..(4 + self.rng.below(3)) {
                    let h = self.rng.range(2.0, 4.0);
                    self.add(
                        Vec3::new(cx - half, y, cz - half),
                        Vec3::new(cx + half, y + h, cz + half),
                        bl.wall,
                    );
                    y += h;
                    half *= 0.7;
                }
                self.add(
                    Vec3::new(cx - 0.08, y, cz - 0.08),
                    Vec3::new(cx + 0.08, y + 3.0, cz + 0.08),
                    Mat::Metal,
                );
            }
            Roof::Gable => {
                let along_x = a1 - a0 >= b1 - b0;
                let (u0, u1, v0, v1) = if along_x {
                    (a0, a1, b0, b1)
                } else {
                    (b0, b1, a0, a1)
                };
                let half = (v1 - v0) / 2.0;
                // At least 3 steps, so a small top's ridge rises above the parapet.
                let n = ((half / 0.5) as u32).clamp(3, 8);
                let inset = half / (n as f32 + 1.0);
                for i in 0..n {
                    let s = i as f32 * inset;
                    let y = top + i as f32 * 0.45;
                    self.add_uv(along_x, u0, u1, v0 + s, v1 - s, y, y + 0.45, bl.floor);
                }
            }
            Roof::Flat | Roof::Open => {}
        }
        true
    }

    /// Flat over the block margins, stairs across the street; covered: side walls with a window band and a
    /// roof, else railings.
    fn passage(&mut self, p: &Passage) {
        let [ua, ua_blk, ub_blk, ub] = p.u;
        let d = p.yb - p.ya;
        let n = (d.abs() / RISE).ceil() as i32;
        let mut segs = vec![(ua, ua_blk, p.ya)];
        if n == 0 {
            segs.push((ua_blk, ub_blk, p.ya));
        } else {
            let run = (ub_blk - ua_blk) / n as f32;
            for i in 0..n {
                let u = ua_blk + i as f32 * run;
                segs.push((u, u + run, p.ya + d * (i + 1) as f32 / n as f32));
            }
        }
        segs.push((ub_blk, ub, p.yb));
        let half = if p.covered { 1.2 } else { 1.0 };
        let (v0, v1) = (p.v - half, p.v + half);
        for (u0, u1, y) in segs {
            self.add_uv(p.along_x, u0, u1, v0, v1, y - 0.3, y, Mat::Stair);
            if p.covered {
                for (w0, w1) in [(v0, v0 + 0.2), (v1 - 0.2, v1)] {
                    self.add_uv(p.along_x, u0, u1, w0, w1, y, y + 0.9, Mat::Stone);
                    self.add_uv(p.along_x, u0, u1, w0, w1, y + 2.1, y + 2.8, Mat::Stone);
                }
                self.add_uv(p.along_x, u0, u1, v0, v1, y + 2.8, y + 3.0, Mat::Metal);
                let (a, b) = (v0 + 0.2, v1 - 0.2);
                self.rooms.push(if p.along_x {
                    Aabb {
                        min: Vec3::new(u0, y - 0.3, a),
                        max: Vec3::new(u1, y + 2.8, b),
                    }
                } else {
                    Aabb {
                        min: Vec3::new(a, y - 0.3, u0),
                        max: Vec3::new(b, y + 2.8, u1),
                    }
                });
            } else {
                for (w0, w1) in [(v0, v0 + 0.08), (v1 - 0.08, v1)] {
                    self.add_uv(p.along_x, u0, u1, w0, w1, y, y + 1.0, Mat::Metal);
                }
            }
        }
    }

    /// Paved open place: a fountain, a stepped pyramid or a pillar hall, plus low walls and benches.
    fn plaza(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, e: f32) {
        let p = e + 0.12;
        self.add(
            Vec3::new(x0 + 0.02, e, z0 + 0.02),
            Vec3::new(x1 - 0.02, p, z1 - 0.02),
            Mat::Paving,
        );
        let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
        let look = self.rng.below(3);
        match look {
            0 => {
                let r = 3.0;
                for v in [cz - r, cz + r] {
                    self.wall(true, cx - r, cx + r, v, p, 0.6, 0.4, &[], Mat::Stone);
                }
                for v in [cx - r, cx + r] {
                    self.wall(
                        false,
                        cz - r + 0.2,
                        cz + r - 0.2,
                        v,
                        p,
                        0.6,
                        0.4,
                        &[],
                        Mat::Stone,
                    );
                }
                self.add(
                    Vec3::new(cx - r + 0.2, p, cz - r + 0.2),
                    Vec3::new(cx + r - 0.2, p + 0.3, cz + r - 0.2),
                    Mat::Water,
                );
                self.add(
                    Vec3::new(cx - 0.4, p, cz - 0.4),
                    Vec3::new(cx + 0.4, p + 2.1, cz + 0.4),
                    Mat::Stone,
                );
            }
            1 => {
                for tier in 0..5 {
                    let s = 7.0 - tier as f32 * 1.4;
                    let y = p + tier as f32 * 0.45;
                    self.add(
                        Vec3::new(cx - s, y, cz - s),
                        Vec3::new(cx + s, y + 0.45, cz + s),
                        Mat::Stone,
                    );
                }
            }
            _ => {
                // Pillar hall: pillars on a grid under a roof with an open middle.
                let s = 8.0;
                for gx in 0..5 {
                    for gz in 0..5 {
                        let (x, z) = (cx - s + gx as f32 * 4.0, cz - s + gz as f32 * 4.0);
                        self.add(
                            Vec3::new(x - 0.35, p, z - 0.35),
                            Vec3::new(x + 0.35, p + 3.9, z + 0.35),
                            Mat::Stone,
                        );
                    }
                }
                let (y0, y1) = (p + 3.9, p + 4.3);
                let (a, b) = (s + 1.0, 3.0);
                self.add(
                    Vec3::new(cx - a, y0, cz - a),
                    Vec3::new(cx + a, y1, cz - b),
                    Mat::Stone,
                );
                self.add(
                    Vec3::new(cx - a, y0, cz + b),
                    Vec3::new(cx + a, y1, cz + a),
                    Mat::Stone,
                );
                self.add(
                    Vec3::new(cx - a, y0, cz - b),
                    Vec3::new(cx - b, y1, cz + b),
                    Mat::Stone,
                );
                self.add(
                    Vec3::new(cx + b, y0, cz - b),
                    Vec3::new(cx + a, y1, cz + b),
                    Mat::Stone,
                );
            }
        }
        // Low walls of different heights: two that cross never share a top face. In a pillar hall a wall
        // whose side would lie on a pillar's side moves 3 cm off it.
        for h in [0.75, 0.9, 1.05] {
            let len = self.rng.range(3.0, 6.0);
            let along_x = self.rng.chance(0.5);
            let u = if along_x {
                self.rng.range(x0, x1 - len)
            } else {
                self.rng.range(z0, z1 - len)
            };
            let mut v = if along_x {
                self.rng.range(z0 + 0.5, z0 + 3.0)
            } else {
                self.rng.range(x1 - 3.0, x1 - 0.5)
            };
            if look >= 2 {
                let c = if along_x { cz } else { cx };
                let on_pillar = (0..5).any(|k| {
                    let row = c - 8.0 + k as f32 * 4.0;
                    [-0.55, -0.15, 0.15, 0.55]
                        .iter()
                        .any(|d| (v - row - d).abs() < 0.01)
                });
                if on_pillar {
                    v += 0.03;
                }
            }
            self.wall(along_x, u, u + len, v, p, h, 0.4, &[], Mat::Stone);
        }
    }

    /// Grass with trees and benches: 6-12 trees and 3 benches as designed, times the form's factors; the
    /// form's tree size scales every tree (bigger trees keep further from the edge). Each tree takes a form,
    /// a size and a kind of leaves of its own (`tree`, `leaf_kind`) from its own stream of numbers, drawn from
    /// two of the city's as one tree always took, so the rest of the city stays as it was. A mega tree stands
    /// far enough in for its crown to overhang the park by at most 3 m, else it grows round.
    fn park(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, e: f32) {
        let g = e + 0.08;
        self.add(
            Vec3::new(x0 + 0.02, e, z0 + 0.02),
            Vec3::new(x1 - 0.02, g, z1 - 0.02),
            Mat::Grass,
        );
        let form = self.city.form;
        let size = form.tree_size();
        let margin = 1.5 * size.max(1.0);
        let trees = ((6 + self.rng.below(7)) as f32 * form.tree_count()).round() as u32;
        for _ in 0..trees {
            let mut x = self.rng.range(x0 + margin, x1 - margin);
            let mut z = self.rng.range(z0 + margin, z1 - margin);
            let mut own = Rng(self.rng.next() ^ self.rng.next().rotate_left(32));
            let mut form = TreeForm::roll(own.unit());
            let mut parts = tree(form, &mut own, size);
            if form == TreeForm::Mega {
                let room = reach_of(&parts) - 3.0;
                if x1 - x0 > 2.0 * room && z1 - z0 > 2.0 * room {
                    x = x.clamp(x0 + room, x1 - room);
                    z = z.clamp(z0 + room, z1 - room);
                } else {
                    form = TreeForm::Round;
                    parts = tree(form, &mut own, size);
                }
            }
            let leaf = leaf_kind(form, own.unit(), own.unit());
            self.props.push(Prop {
                base: Vec3::new(x, g, z),
                parts,
                leaf,
            });
        }
        // One bench per slice of the block along x (three as designed), so two never overlap.
        let benches = (3.0 * form.benches()).round() as u32;
        let w = (x1 - x0 - 4.0) / benches.max(1) as f32;
        for i in 0..benches {
            let a = x0 + 2.0 + i as f32 * w;
            let x = self.rng.range(a + 0.9, a + w - 0.9);
            let z = self.rng.range(z0 + 1.0, z1 - 1.0);
            let seat = Aabb {
                min: Vec3::new(-0.9, 0.0, -0.25),
                max: Vec3::new(0.9, 0.45, 0.25),
            };
            self.props.push(Prop {
                base: Vec3::new(x, g, z),
                parts: vec![(seat, Mat::Stone)],
                leaf: 0,
            });
        }
    }
}

/// Stairwell of a building with its west wall at `x0`: the flights run from `stair_x0` to `stair_x1`, with a
/// 1 m landing between the west wall and `stair_x0` and the open floor east of `stair_x1` as the other landing.
pub(crate) fn stair_x0(x0: f32) -> f32 {
    x0 + T + 1.0
}

pub(crate) fn stair_x1(x0: f32) -> f32 {
    stair_x0(x0) + (FH / RISE) * RUN
}

/// North edge of the two stair lanes of a building with its south wall at `z0`.
pub(crate) fn stair_z1(z0: f32) -> f32 {
    z0 + T + 2.0 * LANE
}

/// East face of the stairwell's core on the open ground floor of a building on stilts (west wall at `x0`).
fn stilts_core(x0: f32) -> f32 {
    stair_x1(x0) + 1.2
}

/// Boxes of a single building with `floors` stories at the origin, for movement tests.
#[cfg(test)]
pub(crate) fn test_building(floors: u32) -> Vec<Aabb> {
    let mut b = Builder::new(City::default(), 7);
    b.add(
        Vec3::new(-20.0, -1.0, -20.0),
        Vec3::new(40.0, 0.0, 40.0),
        Mat::Asphalt,
    );
    let bl = Building {
        x0: 0.0,
        z0: 0.0,
        x1: 18.0,
        z1: 16.0,
        floors,
        wall: Mat::Wall(0),
        floor: Mat::Floor(0),
        xm: stair_x1(0.0) + 2.5,
        zm: stair_z1(0.0) + 3.5,
        gaps: Vec::new(),
        wings: Vec::new(),
        style: Style::Blocks,
        roof: Roof::Flat,
        inner: true,
        tiers: vec![(18.0, 16.0); floors as usize],
        broken: floors,
        tops: [floors; 4],
        holes: [false; 2],
    };
    b.building(&bl, 0.0);
    b.parts.into_iter().map(|(a, _)| a).collect()
}

/// One building of a style and roof for movement and light tests (see `test_styled`).
#[cfg(test)]
pub(crate) struct TestBuilding {
    pub(crate) boxes: Vec<Aabb>,
    pub(crate) rooms: Vec<Aabb>,
    /// The flights from the ground floor up to the highest floor there is (a ruin's stop where it breaks).
    pub(crate) flights: u32,
    /// A point on the highest floor (or the roof), just north of the stairwell.
    pub(crate) top: Vec3,
    /// The north-east corner of each floor.
    pub(crate) tiers: Vec<(f32, f32)>,
    /// The roof that stands (a form with no room on the top is flat, a ruin's is open).
    pub(crate) roof: Roof,
}

/// A building of `style` with `roof` on the street at the origin (18 x 16 m, a slender one 9 x 8 m), its
/// interior walls where `test_building` has them: `floors` as rolled, which the style may change.
#[cfg(test)]
pub(crate) fn test_styled(style: Style, roof: Roof, floors: u32) -> TestBuilding {
    let mut b = Builder::new(City::default(), 7);
    b.add(
        Vec3::new(-20.0, -1.0, -20.0),
        Vec3::new(40.0, 0.0, 40.0),
        Mat::Asphalt,
    );
    let (w, d) = if style == Style::Slender {
        (9.0, 8.0)
    } else {
        (18.0, 16.0)
    };
    let (wall, floor) = (Mat::Wall(0), Mat::Floor(0));
    let mut bl = b.shape(
        style,
        roof,
        (0.0, 0.0, w, d),
        floors,
        wall,
        floor,
        MOST_FLOORS,
    );
    if bl.inner {
        bl.xm = stair_x1(0.0) + 2.5;
        bl.zm = stair_z1(0.0) + 3.5;
    }
    let built = b.building(&bl, 0.0);
    let flights = bl.broken.min(bl.floors);
    TestBuilding {
        roof: built,
        boxes: b.parts.into_iter().map(|(a, _)| a).collect(),
        rooms: b.rooms,
        flights,
        top: Vec3::new(
            stair_x0(0.0) + 1.0,
            flights as f32 * FH,
            stair_z1(0.0) + 0.8,
        ),
        tiers: bl.tiers,
    }
}

/// Boxes of a chunk ground with one pit of `depth` in the block at the origin, and the hole (x0, z0, x1, z1).
#[cfg(test)]
pub(crate) fn test_pit(depth: f32) -> (Vec<Aabb>, (f32, f32, f32, f32)) {
    let mut b = Builder::new(City::default(), 5);
    let w = BLOCK - PIT_MARGIN;
    let plan = PitPlan {
        x0: PIT_MARGIN,
        z0: PIT_MARGIN,
        x1: w,
        z1: w,
        depth,
        swap: false,
        flip_x: false,
        flip_z: false,
    };
    let block = Block {
        x0: 0.0,
        z0: 0.0,
        e: 0.0,
        kind: Kind::Pit(plan),
    };
    b.ground(Vec2::splat(-STREET / 2.0), std::slice::from_ref(&block));
    b.pit(&plan);
    (
        b.parts.into_iter().map(|(a, _)| a).collect(),
        (PIT_MARGIN, PIT_MARGIN, w, w),
    )
}

/// A random pit (seed) in the block at the origin: its boxes, a point on the street in front of its stairs'
/// top, and its artifacts.
#[cfg(test)]
pub(crate) fn test_random_pit(seed: u64) -> (Vec<Aabb>, Vec3, Vec<Vec3>) {
    let mut b = Builder::new(City::default(), seed);
    let plan = b.pit_plan(0.0, 0.0);
    let block = Block {
        x0: 0.0,
        z0: 0.0,
        e: 0.0,
        kind: Kind::Pit(plan),
    };
    b.ground(Vec2::splat(-STREET / 2.0), std::slice::from_ref(&block));
    b.pit(&plan);
    let start = plan.world(Vec3::new(PIT_STAIR / 2.0, 0.0, -0.6));
    (
        b.parts.into_iter().map(|(a, _)| a).collect(),
        start,
        b.artifacts,
    )
}

/// Boxes of one terrace block at height `e` (no content) and its south flight of steps, lowest step first.
#[cfg(test)]
pub(crate) fn test_terrace(e: f32) -> (Vec<Aabb>, Vec<Aabb>) {
    let mut b = Builder::new(City::default(), 3);
    b.add(
        Vec3::new(-20.0, -1.0, -20.0),
        Vec3::new(40.0, 0.0, 40.0),
        Mat::Asphalt,
    );
    b.terrace(&Block {
        x0: 0.0,
        z0: 0.0,
        e,
        kind: Kind::Park,
    });
    let mut south: Vec<Aabb> = b
        .parts
        .iter()
        .filter(|(a, m)| matches!(m, Mat::Stair) && a.max.z <= 0.0)
        .map(|(a, _)| *a)
        .collect();
    south.sort_by(|a, b| a.max.y.total_cmp(&b.max.y));
    (b.parts.into_iter().map(|(a, _)| a).collect(), south)
}

/// A world of one chunk at (0, 0) made of these boxes (none of them terrain), for other modules' tests.
#[cfg(test)]
pub(crate) fn test_level(boxes: &[Aabb]) -> Level {
    let mut level = Level::new(3);
    level.home = crate::player::SPAWN;
    let parts = boxes
        .iter()
        .map(|&b| Part {
            b,
            mat: Mat::Stone,
            ground: false,
            rubble: false,
        })
        .collect();
    level
        .chunks
        .insert(IVec2::ZERO, Chunk::of(parts, Vec::new(), Vec::new()));
    level
}

/// The boxes of the first generated chunk (at (0, 0), from this seed on) with a tower of 14 floors or more,
/// towers ×5 (the stage of the destruction scripts), for timing tests.
#[cfg(test)]
pub(crate) fn test_tower_chunk(seed: u64) -> Vec<Aabb> {
    let city = City {
        towers: 5.0,
        ..City::default()
    };
    (seed..seed + 200)
        .map(|s| generate(s, IVec2::ZERO, &city))
        .find(|m| m.parts.iter().any(|(b, _)| b.max.y > 14.0 * FH))
        .expect("a chunk with a tower")
        .parts
        .into_iter()
        .map(|(b, _)| b)
        .collect()
}

/// A world of the chunks from -n to n on both axes as the city settings make them from this seed, with
/// their buildings and pits (the teleports' tests).
#[cfg(test)]
pub(crate) fn test_world(seed: u64, n: i32, city: &City) -> Level {
    let mut level = Level::new(seed);
    // Test worlds start at the origin, as a scripted run does.
    level.home = crate::player::SPAWN;
    for x in -n..=n {
        for z in -n..=n {
            let c = IVec2::new(x, z);
            let made = generate(chunk_seed(seed, c, 0, 0), c, city);
            let parts = made
                .parts
                .into_iter()
                .zip(made.ground)
                .map(|((b, mat), ground)| Part {
                    b,
                    mat,
                    ground,
                    rubble: false,
                })
                .collect();
            let mut chunk = Chunk::of(parts, made.rooms, made.voids);
            chunk.set_buildings(made.buildings);
            level.chunks.insert(c, chunk);
        }
    }
    level.reindex();
    level
}

/// N or a rebuild drops the world: `Level::world` counts up, so what waited for the old one goes.
#[cfg(test)]
pub(crate) fn test_new_world(level: &mut Level) {
    level.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shot hits the face it enters through, at the right distance, with that face's normal.
    #[test]
    fn ray_hits_box_face() {
        let bx = Aabb {
            min: Vec3::new(2.0, 0.0, -1.0),
            max: Vec3::new(3.0, 2.0, 1.0),
        };
        let (t, n) = ray_box(Vec3::new(0.0, 1.0, 0.0), Vec3::X, 10.0, &bx).unwrap();
        assert!((t - 2.0).abs() < 1e-4 && n == Vec3::NEG_X);
        let down = Vec3::new(0.0, -1.0, 0.0);
        let (t, n) = ray_box(Vec3::new(2.5, 5.0, 0.0), down, 10.0, &bx).unwrap();
        assert!((t - 3.0).abs() < 1e-4 && n == Vec3::Y);
        assert!(ray_box(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_X, 10.0, &bx).is_none());
        assert!(ray_box(Vec3::new(0.0, 1.0, 0.0), Vec3::X, 1.5, &bx).is_none());
    }

    /// Every cover escape runs through free space, and most spots survive the check.
    #[test]
    fn cover_escapes_are_clear() {
        for city in [
            City::default(),
            formed(CityForm::mixed()),
            formed(CityForm::varied()),
        ] {
            cover_escapes_in(&city);
        }
    }

    /// Every cover escape of 20 chunks of a city runs through free space, and most spots survive the check.
    fn cover_escapes_in(city: &City) {
        let mut kept = 0;
        for s in 0..20u64 {
            let Made { parts, spots, .. } =
                generate(s * 104_729 + 3, IVec2::new(s as i32, 1), city);
            assert!(spots.iter().all(|spot| {
                !spot.escapes.is_empty()
                    && spot
                        .escapes
                        .iter()
                        .all(|e| escape_clear(&parts, spot.pos, e))
            }));
            kept += spots.len();
        }
        assert!(kept > 20 * 10, "only {kept} spots in 20 chunks");
    }

    /// Over many chunks there are pits with artifacts and buildings with wings.
    #[test]
    fn pits_and_wings_appear() {
        let (mut artifacts, mut wings) = (0, 0);
        for s in 0..40u64 {
            let mut b = Builder::new(City::default(), s * 31 + 7);
            let theme = Theme {
                building: 0.6,
                plaza: 0.2,
                floors: (1, 4),
                tower_floors: TOWER,
                peak: 2.0,
                hills: 1,
                connect: 0.5,
                tower: 0.1,
                pit: 0.3,
                most: TOWER.1,
            };
            let mut blocks = b.plan(IVec2::new(s as i32, 0), &theme);
            b.connect(&mut blocks, &theme);
            b.wings(&mut blocks);
            wings += blocks
                .iter()
                .map(|bl| match &bl.kind {
                    Kind::Building(x) => x.wings.len(),
                    _ => 0,
                })
                .sum::<usize>();
            artifacts += generate(s * 13 + 1, IVec2::new(0, s as i32), &City::default())
                .artifacts
                .len();
        }
        assert!(artifacts > 5, "only {artifacts} artifacts in 40 chunks");
        assert!(wings > 10, "only {wings} wings in 40 chunks");
    }

    /// Parks grow trees of every form and many kinds of leaves: bushes under 2 m, mega trees over 10 m, a
    /// pine of layers that narrow upwards; a bush has no trunk, every other tree its trunk first; about three
    /// in four trees are green.
    #[test]
    fn trees_differ() {
        let mut rng = Rng(21);
        for form in TreeForm::ALL {
            for _ in 0..200 {
                let parts = tree(form, &mut rng, 1.0);
                let top = parts.iter().map(|(b, _)| b.max.y).fold(0.0, f32::max);
                assert!(
                    parts
                        .iter()
                        .all(|(b, _)| b.min.y >= 0.0 && b.min.cmplt(b.max).all())
                );
                assert!(
                    parts.iter().any(|(_, m)| matches!(m, Mat::Leaves)),
                    "{form:?}"
                );
                assert_eq!(
                    matches!(parts[0].1, Mat::Trunk),
                    form != TreeForm::Bush,
                    "{form:?}"
                );
                match form {
                    TreeForm::Bush => assert!((0.35..2.4).contains(&top), "bush {top}"),
                    TreeForm::Mega => assert!((9.9..26.0).contains(&top), "mega {top}"),
                    _ => assert!((2.0..12.0).contains(&top), "{form:?} {top}"),
                }
                if form == TreeForm::Pine {
                    let widths: Vec<f32> = parts[1..].iter().map(|(b, _)| b.max.x).collect();
                    assert!(widths.windows(2).all(|w| w[1] <= w[0]), "{widths:?}");
                }
            }
        }
        // Every form grows (a roll's shares), and the kinds of leaves spread, about three in four green.
        let forms: Vec<TreeForm> = (0..100).map(|i| TreeForm::roll(i as f32 / 100.0)).collect();
        assert!(TreeForm::ALL.iter().all(|f| forms.contains(f)));
        assert!((LEAF_SHARES.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        let kinds: Vec<usize> = (0..1000)
            .map(|_| leaf_kind(TreeForm::Round, rng.unit(), rng.unit()))
            .collect();
        assert!((0..LEAF_KINDS.len()).all(|k| kinds.contains(&k)));
        assert!(
            kinds.iter().filter(|&&k| k < 5).count() > 650,
            "about three in four green"
        );
        assert!((0..100).all(|i| leaf_kind(TreeForm::Column, i as f32 / 100.0, 0.9) <= 5));
        assert!((0..100).all(|i| [1, 3].contains(&leaf_kind(
            TreeForm::Pine,
            0.9,
            i as f32 / 170.0
        ))));
    }

    /// The building settings shape the city: taller buildings reach higher, no pits means no artifacts, more
    /// pits more of them, and a flat city has no terraces.
    #[test]
    fn districts_build_their_own_city() {
        use crate::districts::Area;
        // Over the same 40 chunk seeds: the trees, the holes (artifacts lie in pits), the highest top and the
        // ruins each kind of district makes.
        let count = |area: Area| {
            let city = City::default().in_area(area);
            let (mut trees, mut pits, mut top, mut ruins) = (0, 0, 0.0f32, 0);
            for s in 0..40u64 {
                let m = generate(s * 13 + 5, IVec2::new(s as i32, -3), &city);
                trees += m.props.iter().filter(|p| p.is_tree()).count();
                pits += m.voids.len();
                top = top.max(m.parts.iter().map(|(b, _)| b.max.y).fold(0.0, f32::max));
                ruins += m.buildings.iter().filter(|b| b.0 == Style::Ruin).count();
            }
            (trees, pits, top, ruins)
        };
        let city = count(Area::City);
        let forest = count(Area::Forest);
        let downtown = count(Area::Downtown);
        let suburbs = count(Area::Suburbs);
        let desert = count(Area::Desert);
        let craters = count(Area::Craters);
        assert!(
            forest.0 > city.0 * 2,
            "forest trees {} vs {}",
            forest.0,
            city.0
        );
        assert!(
            desert.0 * 3 < city.0,
            "desert trees {} vs {}",
            desert.0,
            city.0
        );
        assert!(
            downtown.2 > suburbs.2 * 2.0,
            "{} vs {}",
            downtown.2,
            suburbs.2
        );
        assert!(
            craters.1 > city.1 * 2,
            "craters {} vs {}",
            craters.1,
            city.1
        );
        assert!(
            craters.3 > 0 && city.3 == 0,
            "ruins {} {}",
            craters.3,
            city.3
        );
        // The plain city builds as the city does; every kind's chunks keep their faces apart and stand.
        assert_eq!(City::default().in_area(Area::City), City::default());
        for area in Area::ALL {
            let city = City::default().in_area(area);
            faces_apart(&city, 12, area.id());
            for s in 0..12u64 {
                let made = generate(s * 7919 + 1, IVec2::new(s as i32, 0), &city);
                let boxes: Vec<Aabb> = made.parts.iter().map(|(a, _)| *a).collect();
                let groups = carve::falling(&boxes, &made.ground, 1, &[]);
                assert!(
                    groups.is_empty(),
                    "{area:?} seed {s}: {} loose",
                    groups.len()
                );
            }
        }
    }

    #[test]
    fn city_settings_take_effect() {
        let top = |city: &City| {
            (0..12u64)
                .map(|s| {
                    generate(s * 31 + 7, IVec2::new(s as i32, 2), city)
                        .parts
                        .iter()
                        .map(|(b, _)| b.max.y)
                        .fold(0.0, f32::max)
                })
                .sum::<f32>()
        };
        let artifacts = |city: &City| {
            (0..30u64)
                .map(|s| {
                    generate(s * 17 + 3, IVec2::new(2, s as i32), city)
                        .artifacts
                        .len()
                })
                .sum::<usize>()
        };
        let normal = City::default();
        let tall = City {
            height: 2.5,
            ..normal
        };
        assert!(
            top(&tall) > top(&normal) * 1.8,
            "{} vs {}",
            top(&tall),
            top(&normal)
        );
        let no_pits = City {
            pits: 0.0,
            ..normal
        };
        assert_eq!(artifacts(&no_pits), 0);
        let many_pits = City {
            pits: 5.0,
            ..normal
        };
        assert!(artifacts(&many_pits) > artifacts(&normal));
        let flat = City {
            hills: 0.0,
            density: 0.0,
            ..normal
        };
        let theme = || Theme {
            building: 0.5,
            plaza: 0.3,
            floors: (1, 4),
            tower_floors: TOWER,
            peak: 3.0,
            hills: 2,
            connect: 0.7,
            tower: 0.1,
            pit: 0.25,
            most: TOWER.1,
        };
        let f = flat.apply(theme());
        assert_eq!((f.peak, f.building), (0.0, 0.0));
        assert!(
            (f.plaza - 0.6).abs() < 1e-5,
            "plaza keeps its share of the rest: {}",
            f.plaza
        );
        // No parks and no plazas: a building on every block.
        let mut form = CityForm::default();
        crate::form::patch(
            &mut form,
            &serde_json::json!({"parks": 0, "plazas": 0}),
            &mut crate::game::Report::default(),
        );
        let closed = City { form, ..normal };
        assert_eq!(closed.apply(theme()).building, 1.0);
    }

    /// A checksum of everything `generate` makes for a few chunks of the designed city: boxes and their
    /// materials, props, cover spots, indoor volumes and artifacts.
    fn city_checksum(city: &City) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        let vec = |eat: &mut dyn FnMut(u64), v: Vec3| {
            for c in [v.x, v.y, v.z] {
                eat(c.to_bits() as u64);
            }
        };
        for s in 0..8u64 {
            let Made {
                parts,
                props,
                spots,
                rooms,
                artifacts,
                ..
            } = generate(s * 7919 + 1, IVec2::new(s as i32 - 3, 2 - s as i32), city);
            for (b, m) in &parts {
                vec(&mut eat, b.min);
                vec(&mut eat, b.max);
                eat(m.index() as u64);
            }
            // Not the trees: they take forms and leaves of their own now.
            for p in props.iter().filter(|p| !p.is_tree()) {
                vec(&mut eat, p.base);
                for (b, m) in &p.parts {
                    vec(&mut eat, b.min);
                    vec(&mut eat, b.max);
                    eat(m.index() as u64);
                }
            }
            for spot in &spots {
                vec(&mut eat, spot.pos);
                for e in spot.escapes.iter().flatten() {
                    vec(&mut eat, *e);
                }
            }
            for r in &rooms {
                vec(&mut eat, r.min);
                vec(&mut eat, r.max);
            }
            for a in &artifacts {
                vec(&mut eat, *a);
            }
        }
        h
    }

    /// A falling body's parts move at their own speed: falling straight all alike, tipping the faster the
    /// farther they are from the edge it turns on (a tower's top hits hard, its foot barely).
    #[test]
    fn falling_parts_move_at_their_own_speed() {
        let down = Motion {
            lin: Vec3::NEG_Y * 5.0,
            center: Vec3::ZERO,
            ang: Vec3::ZERO,
        };
        assert_eq!(down.at(Vec3::new(3.0, 40.0, 1.0)), Vec3::NEG_Y * 5.0);
        let tip = Motion {
            lin: Vec3::ZERO,
            center: Vec3::ZERO,
            ang: Vec3::NEG_Z * 0.5,
        };
        let foot = tip.at(Vec3::new(0.0, 2.0, 0.0));
        let top = tip.at(Vec3::new(0.0, 80.0, 0.0));
        assert!(
            (top.x - 40.0).abs() < 1e-4 && (foot.x - 1.0).abs() < 1e-4,
            "{top} {foot}"
        );
    }

    /// The designed form makes exactly the city it made before building styles, roofs, windows, sizes and
    /// trees could be changed (the checksum was taken from the generator before that change), apart from the
    /// trees, which grow in forms of their own (taken before that, the same city without them).
    #[test]
    fn designed_form_keeps_the_old_city() {
        let sum = city_checksum(&City::default());
        assert_eq!(sum, 0x0d95_6d96_a104_0547, "checksum {sum:#x}");
    }

    /// A chunk's seed depends only on the world seed, the chunk, the epoch and its visits: the same inputs give
    /// the same seed whatever else drew random numbers, and each input changes it.
    #[test]
    fn chunk_seeds_are_pure() {
        let c = IVec2::new(2, -3);
        let a = chunk_seed(7, c, 0, 0);
        assert_eq!(a, chunk_seed(7, c, 0, 0));
        let others = [
            chunk_seed(8, c, 0, 0),
            chunk_seed(7, IVec2::new(-3, 2), 0, 0),
            chunk_seed(7, c, 1, 0),
            chunk_seed(7, c, 0, 1),
        ];
        assert!(others.iter().all(|&s| s != a), "{others:?}");
        // Streaming the same world twice, with other rolls drawn in between, gives the same chunks.
        let make = |noise: u32| {
            let mut level = Level::new(11);
            for _ in 0..noise {
                level.rng.next();
            }
            let seed = chunk_seed(level.seed, c, level.epoch, 0);
            generate(seed, c, &level.city).parts.len()
        };
        assert_eq!(make(0), make(37));
    }

    /// Two boxes of a chunk must not show faces in the same plane that overlap (they would flicker) unless
    /// another box covers the face; checked over `n` chunks of a city. Returns the mean box count per chunk.
    fn faces_apart(city: &City, n: u64, what: &str) -> usize {
        let mut total = 0;
        for s in 0..n {
            let parts = generate(s * 7919 + 1, IVec2::new(0, s as i32), city).parts;
            let boxes: Vec<Aabb> = parts.iter().map(|(a, _)| *a).collect();
            total += boxes.len();
            assert_apart(boxes, &format!("{what}, seed {s}"));
        }
        total / n as usize
    }

    /// No two of the boxes show overlapping faces in the same plane unless another box covers the face.
    fn assert_apart(mut boxes: Vec<Aabb>, what: &str) {
        boxes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        let covered = |c: Vec3| {
            boxes
                .iter()
                .any(|o| c.cmpgt(o.min).all() && c.cmplt(o.max).all())
        };
        for (i, a) in boxes.iter().enumerate() {
            // Sorted by their west face: boxes further east cannot share a plane with this one.
            for b in boxes[i + 1..]
                .iter()
                .take_while(|b| b.min.x <= a.max.x + 0.01)
            {
                for ax in 0..3 {
                    let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
                    let lo = a.min.max(b.min);
                    let hi = a.max.min(b.max);
                    if hi[u] - lo[u] <= 0.01 || hi[v] - lo[v] <= 0.01 {
                        continue;
                    }
                    for (fa, fb, d) in [(a.min[ax], b.min[ax], -0.01), (a.max[ax], b.max[ax], 0.01)]
                    {
                        let mut c = (lo + hi) / 2.0;
                        c[ax] = fa + d;
                        assert!(
                            (fa - fb).abs() >= 1e-3 || covered(c),
                            "{what}: faces fight at {c:?}: {:?}-{:?} vs {:?}-{:?}",
                            a.min,
                            a.max,
                            b.min,
                            b.max
                        );
                    }
                }
            }
        }
    }

    /// A city with this form and the designed settings.
    fn formed(form: CityForm) -> City {
        City {
            form,
            ..City::default()
        }
    }

    /// Chunk meshes leave out the faces other parts cover: city chunks show far fewer faces (printed), and
    /// building them stays quick.
    #[test]
    fn covered_faces_are_left_out() {
        let (mut faces, mut hidden) = (0usize, 0usize);
        let t = std::time::Instant::now();
        for s in 0..6u64 {
            let made = generate(s * 7919 + 1, IVec2::new(0, s as i32), &City::default());
            let boxes: Vec<Aabb> = made.parts.iter().map(|(b, _)| *b).collect();
            let h = carve::hidden_faces(&boxes, |_| true);
            faces += boxes.len() * 6;
            hidden += h.iter().map(|m| m.count_ones() as usize).sum::<usize>();
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0 / 6.0;
        println!(
            "hidden faces: {hidden} of {faces} ({:.0} %), {ms:.1} ms a chunk",
            100.0 * hidden as f32 / faces as f32
        );
        assert!(hidden * 5 > faces, "fewer than a fifth hidden");
    }

    #[test]
    fn no_coplanar_visible_faces() {
        faces_apart(&City::default(), 60, "designed");
    }

    /// Every style alone, every roof alone and all of them mixed keep their faces apart; their mean box
    /// count per chunk stays under 2500 (printed).
    #[test]
    fn every_style_and_roof_keeps_faces_apart() {
        for style in Style::ALL {
            let n = faces_apart(&formed(CityForm::only(*style, Roof::Flat)), 20, style.id());
            println!("style {}: {n} boxes per chunk", style.id());
            assert!(n < 2500, "{}: {n}", style.id());
        }
        for roof in Roof::ALL {
            let n = faces_apart(&formed(CityForm::only(Style::Blocks, *roof)), 20, roof.id());
            println!("roof {}: {n} boxes per chunk", roof.id());
            assert!(n < 2500, "{}: {n}", roof.id());
        }
        let mixed = CityForm::mixed();
        let n = faces_apart(&formed(mixed), 20, "mixed");
        println!("mixed: {n} boxes per chunk");
        let odd = mixed
            .with("windows.width", 2.0)
            .with("windows.height", 2.0)
            .with("doors.width", 1.6)
            .with("footprint", 0.4);
        faces_apart(&formed(odd), 20, "wide windows, small footprint");
        faces_apart(
            &formed(odd.with("balconies", 1.0)),
            20,
            "wide windows, balconies",
        );
    }

    /// The game's design mixes styles and roofs and has balconies: its chunks keep their faces apart and
    /// stand, they have more than one style and roof, and balconies add boxes to plain blocks.
    #[test]
    fn varied_city_stands_with_balconies() {
        let city = formed(CityForm::varied());
        let n = faces_apart(&city, 30, "varied");
        println!("varied: {n} boxes per chunk");
        let (mut styles, mut roofs) = (Vec::new(), Vec::new());
        for s in 0..30u64 {
            let made = generate(s * 7919 + 1, IVec2::new(s as i32, 2), &city);
            let boxes: Vec<Aabb> = made.parts.iter().map(|(a, _)| *a).collect();
            let groups = carve::falling(&boxes, &made.ground, 1, &[]);
            assert!(groups.is_empty(), "seed {s}: {} loose", groups.len());
            for (style, roof, ..) in &made.buildings {
                if !styles.contains(style) {
                    styles.push(*style);
                }
                if !roofs.contains(roof) {
                    roofs.push(*roof);
                }
            }
        }
        assert!(
            styles.len() >= 4 && roofs.len() >= 4,
            "{styles:?} {roofs:?}"
        );
        let boxes = |share: f32| {
            let city = formed(CityForm::classic().with("balconies", share));
            (0..20u64)
                .map(|s| {
                    generate(s * 31 + 5, IVec2::new(s as i32, -3), &city)
                        .parts
                        .len()
                })
                .sum::<usize>()
                / 20
        };
        let (none, all) = (boxes(0.0), boxes(1.0));
        assert!(
            all > none + 40,
            "balconies add too few boxes: {none} -> {all}"
        );
    }

    /// The box count per chunk: about 730 as designed; with 60-floor towers (printed) it grows with them.
    #[test]
    fn box_counts_per_chunk() {
        let count = |city: &City| {
            (0..40u64)
                .map(|s| {
                    generate(s * 31 + 5, IVec2::new(s as i32, -3), city)
                        .parts
                        .len()
                })
                .sum::<usize>()
                / 40
        };
        let designed = count(&City::default());
        println!("designed: {designed} boxes per chunk");
        assert!((500..1000).contains(&designed), "{designed}");
        let tall = count(&formed(CityForm::default().with("max_floors", 60.0)));
        println!("60-floor towers: {tall} boxes per chunk");
        assert!(tall > designed && tall < 5000, "{tall}");
    }

    /// The form shapes the city: no windows, more floors, no trees, giant trees, no parks, small footprints.
    #[test]
    fn form_settings_take_effect() {
        let made_in = |city: City| {
            (0..16u64)
                .map(|s| generate(s * 17 + 9, IVec2::new(-2, s as i32), &city))
                .collect::<Vec<Made>>()
        };
        let made = |form: CityForm| made_in(formed(form));
        let windows = |m: &[Made]| {
            m.iter()
                .flat_map(|c| &c.spots)
                .filter(|s| s.kind == SpotKind::Window)
                .count()
        };
        let trees = |m: &[Made]| {
            m.iter()
                .flat_map(|c| &c.props)
                .filter(|p| p.is_tree())
                .map(Prop::top)
                .collect::<Vec<f32>>()
        };
        let top = |m: &[Made]| {
            m.iter()
                .flat_map(|c| &c.parts)
                .map(|(b, _)| b.max.y)
                .fold(0.0, f32::max)
        };
        let grass = |m: &[Made]| {
            m.iter()
                .flat_map(|c| &c.parts)
                .filter(|(_, mat)| matches!(mat, Mat::Grass))
                .count()
        };
        let normal = made(CityForm::default());
        assert!(windows(&normal) > 50);
        assert_eq!(
            windows(&made(CityForm::default().with("windows.share", 0.0))),
            0
        );
        assert!(top(&made(CityForm::default().with("max_floors", 60.0))) > top(&normal) * 1.5);
        assert!(top(&made(CityForm::default().with("max_floors", 3.0))) < top(&normal));
        assert!(trees(&made(CityForm::default().with("trees.count", 0.0))).is_empty());
        let mean = |t: Vec<f32>| t.iter().sum::<f32>() / t.len() as f32;
        let giant = trees(&made(CityForm::default().with("trees.size", 6.0)));
        assert!(mean(giant) > mean(trees(&normal)) * 4.0);
        // Pit floors are grass too: no pits here.
        let parks = |f: f32| City {
            pits: 0.0,
            ..formed(CityForm::default().with("parks", f))
        };
        assert!(grass(&made_in(parks(1.0))) > 0);
        assert_eq!(grass(&made_in(parks(0.0))), 0);
        let only = |style| {
            made(CityForm::only(style, Roof::Flat))
                .iter()
                .flat_map(|c| c.buildings.clone())
                .collect::<Vec<_>>()
        };
        assert!(only(Style::Ruin).iter().all(|b| b.0 == Style::Ruin));
        assert!(!only(Style::Ruin).is_empty());
    }

    /// A change of the form rebuilds the city (the settings it is built with differ); a change of the look
    /// alone does not.
    #[test]
    fn the_form_rebuilds_and_the_look_does_not() {
        let mut t = Tuning::default();
        let built = City::of(&t);
        let mut report = crate::game::Report::default();
        crate::look::patch(
            &mut t.city,
            &serde_json::json!({"palette": "neon"}),
            &mut report,
        );
        assert_eq!(City::of(&t), built);
        crate::form::patch(
            &mut t.form,
            &serde_json::json!({"styles": "ruin"}),
            &mut report,
        );
        assert_ne!(City::of(&t), built);
    }

    /// Indoor light: the open ground under stilts and a ruin's broken floors are outdoors, the core and the
    /// floors above are indoors; a terrace where a stepped building steps back is outdoors.
    #[test]
    fn indoor_volumes_follow_the_form() {
        let t = test_styled(Style::Stilts, Roof::Flat, 3);
        let inside = |t: &TestBuilding, p: Vec3| indoor(&t.rooms, p);
        assert!(!inside(&t, Vec3::new(12.0, 1.0, 10.0)));
        assert!(inside(&t, Vec3::new(12.0, FH + 1.0, 10.0)));
        assert!(inside(&t, Vec3::new(0.8, 1.0, 2.4)));
        let t = test_styled(Style::Ruin, Roof::Flat, 5);
        assert!(t.flights < 5);
        assert!(inside(&t, Vec3::new(9.0, 1.0, 8.0)));
        assert!(!inside(
            &t,
            Vec3::new(2.0, t.flights as f32 * FH + 1.0, 8.0)
        ));
        let t = test_styled(Style::Stepped, Roof::Flat, 6);
        let mut terraces = 0;
        for k in 1..t.tiers.len() {
            let ((bx, bz), (hx, hz)) = (t.tiers[k - 1], t.tiers[k]);
            let y = k as f32 * FH + 1.0;
            assert!(inside(&t, Vec3::new(hx - 1.0, y, hz - 1.0)));
            if hx < bx {
                terraces += 1;
                assert!(!inside(&t, Vec3::new((hx + bx) / 2.0, y, 2.0)));
            }
            if hz < bz {
                terraces += 1;
                assert!(!inside(&t, Vec3::new(2.0, y, (hz + bz) / 2.0)));
            }
        }
        assert!(terraces > 0);
        // The slab faces themselves: a terrace's top is drawn outdoors, the floor of the room above it
        // indoors (the slab is cut at the upper floor's walls), for stepped buildings and pyramids.
        let face = |t: &TestBuilding, p: Vec3| -> bool {
            let b = t
                .boxes
                .iter()
                .find(|b| {
                    (b.max.y - p.y).abs() < 1e-3
                        && (b.min.x..=b.max.x).contains(&p.x)
                        && (b.min.z..=b.max.z).contains(&p.z)
                })
                .unwrap_or_else(|| panic!("no slab top at {p}"));
            let c = (b.min + b.max) / 2.0;
            indoor(&t.rooms, Vec3::new(c.x, b.max.y + 0.05, c.z))
        };
        for style in [Style::Stepped, Style::Pyramid] {
            let t = test_styled(style, Roof::Flat, 6);
            let mut terraces = 0;
            for k in 1..t.tiers.len() {
                let ((bx, bz), (hx, hz)) = (t.tiers[k - 1], t.tiers[k]);
                let y = k as f32 * FH;
                assert!(
                    face(&t, Vec3::new(hx - T - 1.0, y, hz - T - 1.0)),
                    "{style:?} floor {k}"
                );
                if bx - T - hx > 0.2 {
                    terraces += 1;
                    let p = Vec3::new((hx + bx - T) / 2.0, y, hz.min(bz) / 2.0);
                    assert!(!face(&t, p), "{style:?} east terrace {k}");
                }
                if bz - T - hz > 0.2 {
                    terraces += 1;
                    let p = Vec3::new(2.0, y, (hz + bz - T) / 2.0);
                    assert!(!face(&t, p), "{style:?} north terrace {k}");
                }
            }
            assert!(terraces > 0, "{style:?}");
        }
    }

    /// Every roof form stands on every style that has a roof, also on the small top of a pyramid and a slender
    /// tower; a ruin's roof is open, and what was built is what the building records.
    #[test]
    fn roof_forms_stand_on_small_tops() {
        for style in Style::ALL.iter().copied() {
            for roof in [Roof::Tiers, Roof::Spire, Roof::Gable] {
                let t = test_styled(style, roof, 5);
                if style == Style::Ruin {
                    assert_eq!(t.roof, Roof::Open);
                    continue;
                }
                assert_eq!(t.roof, roof, "{style:?}");
                let top = t.flights as f32 * FH;
                let form = t
                    .boxes
                    .iter()
                    .any(|b| b.min.y >= top - 0.01 && b.max.y > top + 1.2);
                assert!(form, "{style:?} {roof:?}: nothing on the roof");
            }
        }
    }

    fn bx(min: [f32; 3], max: [f32; 3]) -> Aabb {
        Aabb {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        }
    }

    /// A world with one chunk at (0, 0) of these parts (with whether they are terrain) and rooms.
    fn level_of(parts: Vec<(Aabb, Mat, bool)>, rooms: Vec<Aabb>) -> Level {
        let mut level = Level::new(3);
        let parts = parts
            .into_iter()
            .map(|(b, mat, ground)| Part {
                b,
                mat,
                ground,
                rubble: false,
            })
            .collect();
        level
            .chunks
            .insert(IVec2::ZERO, Chunk::of(parts, rooms, Vec::new()));
        level
    }

    /// The street slab of chunk (0, 0).
    fn street() -> (Aabb, Mat, bool) {
        (
            bx([0.0, -1.0, 0.0], [CHUNK_SIZE, 0.0, CHUNK_SIZE]),
            Mat::Asphalt,
            true,
        )
    }

    /// A world of one building of `style` with `floors` on the street of chunk (0, 0), at (10, 10)-(28, 26).
    fn building_level(style: Style, floors: u32) -> Level {
        let mut b = Builder::new(City::default(), 11);
        let (wall, floor) = (Mat::Wall(0), Mat::Floor(0));
        let bl = b.shape(
            style,
            Roof::Flat,
            (10.0, 10.0, 28.0, 26.0),
            floors,
            wall,
            floor,
            MOST_FLOORS,
        );
        b.building(&bl, 0.0);
        let mut parts = vec![street()];
        parts.extend(b.parts.into_iter().map(|(a, m)| (a, m, false)));
        level_of(parts, b.rooms)
    }

    /// Support checks and falls until nothing moves (at most `secs` of game time at 60 frames a second).
    fn settle_all(level: &mut Level, secs: f32) {
        let mut t = 0.0;
        while t < secs {
            level.settle_chunks();
            level.fall(1.0 / 60.0);
            if level.bodies.is_empty() && level.unsettled.is_empty() {
                return;
            }
            t += 1.0 / 60.0;
        }
        panic!("still moving after {secs} s");
    }

    /// Nothing of chunk (0, 0) lost its hold.
    fn all_stand(level: &Level) -> bool {
        let ch = &level.chunks[&IVec2::ZERO];
        let ground: Vec<bool> = ch.parts.iter().map(|p| p.ground).collect();
        carve::falling(&ch.boxes, &ground, 1, &[]).is_empty()
    }

    /// "Destroy that building": a 6-floor building stands; its lowest storeys cut (`destruction::demolition`)
    /// bring the rest down onto the street, and it stands no more; with collapse 0 every storey is cut from
    /// the top and nothing is left standing either. The street is never cut.
    #[test]
    fn demolition_brings_a_building_down() {
        for collapse in [true, false] {
            let mut level = building_level(Style::Blocks, 6);
            level
                .chunks
                .get_mut(&IVec2::ZERO)
                .unwrap()
                .set_buildings(vec![(
                    Style::Blocks,
                    Roof::Flat,
                    Vec3::new(8.0, 0.0, 8.0),
                    Vec2::new(28.0, 26.0),
                )]);
            let standing = level.standing();
            assert_eq!(standing.len(), 1);
            let s = standing[0];
            assert!(s.bound.max.y > 6.0 * FH, "{:?}", s.bound);
            let tiles = crate::destruction::demolition(&s, collapse);
            assert!(tiles.iter().all(|t| {
                let size = t.max - t.min;
                size.x <= 12.01 && size.z <= 12.01 && t.min.y >= 0.29
            }));
            if collapse {
                assert!(tiles.iter().all(|t| t.max.y <= 4.0 * FH));
            }
            for t in tiles {
                level.carve(t);
            }
            if !collapse {
                level.collapse = 0;
            }
            settle_all(&mut level, 30.0);
            assert!(level.standing().is_empty(), "collapse {collapse}");
            // What fell lies lower than the building stood (rubble, or debris gone).
            let top = level.top(19.0, 18.0).unwrap();
            println!("collapse {collapse}: top {top} of {}", s.bound.max.y);
            assert!(top < s.bound.max.y - FH, "collapse {collapse}: top {top}");
            let street = &level.chunks[&IVec2::ZERO].parts;
            assert!(street.iter().any(|p| p.ground && p.b.max.y == 0.0));
        }
    }

    /// A box turned about an edge lies where the mesh's turn puts it, toward each of the four sides, and at a
    /// right angle exactly (axis-aligned again).
    #[test]
    fn turns_match_the_mesh() {
        let b = Aabb {
            min: Vec3::new(1.0, 2.0, 3.0),
            max: Vec3::new(2.0, 6.0, 3.5),
        };
        let pivot = Vec3::new(4.0, 1.0, -2.0);
        for (axis, sign) in [(0, 1.0), (0, -1.0), (2, 1.0), (2, -1.0)] {
            let tip = Tip {
                pivot,
                axis,
                sign,
                angle: 0.0,
                spin: 0.0,
                lean: 0.0,
                arm: 1.0,
            };
            let tf = tip.transform(std::f32::consts::FRAC_PI_2);
            let corners = (0..8).map(|k| {
                let pick = |bit: usize, a: f32, z: f32| if k & bit == 0 { a } else { z };
                tf.transform_point(Vec3::new(
                    pick(1, b.min.x, b.max.x),
                    pick(2, b.min.y, b.max.y),
                    pick(4, b.min.z, b.max.z),
                ))
            });
            let moved = bound(corners.map(|p| Aabb { min: p, max: p })).unwrap();
            let t = turned(&b, pivot, axis, sign, (0.0, 1.0));
            assert!(
                (moved.min - t.min).abs().max_element() < 1e-4
                    && (moved.max - t.max).abs().max_element() < 1e-4,
                "{axis} {sign}: {moved:?} {t:?}"
            );
            // Upright it leans toward the side it tips to.
            let top = tip
                .transform(0.3)
                .transform_point(Vec3::new(4.0, 10.0, -2.0));
            assert!((top[axis] - pivot[axis]) * sign > 0.0 && top.y < 10.0);
        }
    }

    /// A building left on one leg at a corner (its ground floor's walls cut away but there) tips toward its
    /// mass, leans onto the ground and breaks up: nothing above the ground floor stands.
    #[test]
    fn one_leg_tips_over() {
        let mut level = building_level(Style::Blocks, 4);
        level
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set_buildings(vec![(
                Style::Blocks,
                Roof::Flat,
                Vec3::new(8.0, 0.0, 8.0),
                Vec2::new(28.0, 26.0),
            )]);
        settle_all(&mut level, 1.0);
        let cut = |level: &mut Level, min: [f32; 3], max: [f32; 3]| {
            level.carve(Aabb {
                min: Vec3::from_array(min),
                max: Vec3::from_array(max),
            });
        };
        cut(&mut level, [9.0, 0.1, 9.0], [29.0, 3.0, 24.5]);
        cut(&mut level, [9.0, 0.1, 24.5], [26.5, 3.0, 27.0]);
        let s = level.standing();
        assert_eq!(s.len(), 1);
        println!("support on one leg: {:.2}", s[0].support);
        assert!(s[0].support < LEG_SHARE);
        // The support check: it tips.
        level.settle_chunks();
        assert!(
            level.bodies.iter().any(|b| b.tip.is_some()),
            "no tipping body"
        );
        settle_all(&mut level, 30.0);
        // Nothing above the ground floor stands; it broke up as it came down.
        let left = level.standing();
        assert!(left.iter().all(|s| s.bound.max.y <= FH + 0.01), "{left:?}");
        assert!(level.chunks[&IVec2::ZERO].parts.iter().any(|p| p.rubble));
    }

    /// A tower whose ground on one side is blasted out to a deep crater (its ground floor's walls there
    /// too) tips into it and lies on its side across it: rubble lies on the street beyond the crater, far
    /// from where the tower stood.
    #[test]
    fn tower_falls_on_its_side() {
        let mut level = building_level(Style::Blocks, 9);
        level
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set_buildings(vec![(
                Style::Blocks,
                Roof::Flat,
                Vec3::new(8.0, 0.0, 8.0),
                Vec2::new(28.0, 26.0),
            )]);
        settle_all(&mut level, 1.0);
        level.carve(Aabb {
            min: Vec3::new(19.0, -30.0, 9.0),
            max: Vec3::new(29.5, 3.0, 27.0),
        });
        level.settle_chunks();
        assert!(
            level
                .bodies
                .iter()
                .any(|b| b.tip.is_some_and(|t| t.axis == 0 && t.sign > 0.0)),
            "no body tipping toward +x"
        );
        settle_all(&mut level, 30.0);
        let ch = &level.chunks[&IVec2::ZERO];
        let far = ch
            .parts
            .iter()
            .filter(|p| p.rubble)
            .map(|p| p.b.max.x)
            .fold(0.0, f32::max);
        println!("rubble reaches x {far}");
        assert!(far > 40.0, "rubble reaches x {far}");
        let left = level.standing();
        assert!(left.iter().all(|s| s.bound.max.y <= FH + 0.01), "{left:?}");
    }

    /// A building as built stands on all its walls (support 1); the ground floor of its south wall cut away
    /// takes part of that, and the north one too about half. An earthquake only cracks it whole, brings it
    /// down on half its walls.
    #[test]
    fn cut_walls_take_support() {
        let mut level = building_level(Style::Blocks, 3);
        level
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set_buildings(vec![(
                Style::Blocks,
                Roof::Flat,
                Vec3::new(8.0, 0.0, 8.0),
                Vec2::new(28.0, 26.0),
            )]);
        assert!((level.standing()[0].support - 1.0).abs() < 1e-3);
        let wall = |z: f32| Aabb {
            min: Vec3::new(9.0, 0.1, z - 1.0),
            max: Vec3::new(29.0, 2.0, z + 1.0),
        };
        let quake = |level: &Level| {
            let tuning = crate::tuning::Tuning::default();
            crate::destruction::Havoc::default().earthquake(level, &tuning, 0)
        };
        assert_eq!(quake(&level), (1, 0));
        level.carve(wall(10.0));
        let one = level.standing()[0].support;
        level.carve(wall(26.0));
        let two = level.standing()[0].support;
        println!("support: {one:.2}, then {two:.2}");
        assert!(one < 0.9 && one > 0.6, "{one}");
        assert!(two < one - 0.15, "{two}");
        assert_eq!(quake(&level), (1, 1));
    }

    /// Moon gravity slows a falling building: it takes far longer to come down and settle (measured 2.8 s
    /// against 4.5 s; the fall alone scales by 1/sqrt(0.17), the breaking on landing does not).
    #[test]
    fn low_gravity_slows_falls() {
        let fall_time = |g: f32| {
            let mut level = building_level(Style::Blocks, 6);
            level
                .chunks
                .get_mut(&IVec2::ZERO)
                .unwrap()
                .set_buildings(vec![(
                    Style::Blocks,
                    Roof::Flat,
                    Vec3::new(8.0, 0.0, 8.0),
                    Vec2::new(28.0, 26.0),
                )]);
            let s = level.standing()[0];
            for t in crate::destruction::demolition(&s, true) {
                level.carve(t);
            }
            level.gravity = g;
            let mut t = 0.0;
            loop {
                level.settle_chunks();
                level.fall(1.0 / 60.0);
                if level.bodies.is_empty() && level.unsettled.is_empty() {
                    return t;
                }
                t += 1.0 / 60.0;
                assert!(t < 60.0, "still falling");
            }
        };
        let (earth, moon) = (fall_time(FALL_G), fall_time(FALL_G * 0.17));
        assert!(moon > earth * 1.4, "earth {earth} s, moon {moon} s");
    }

    /// Buildings of chunk (0, 0) on a street: each `(x0, z0, x1, z1)` with its floors, all on the support
    /// rule (their blocks set).
    type Plan = ((f32, f32, f32, f32), u32);

    fn buildings_level(list: &[Plan]) -> Level {
        let mut b = Builder::new(City::default(), 11);
        let (wall, floor) = (Mat::Wall(0), Mat::Floor(0));
        let mut blocks = Vec::new();
        for &(at, floors) in list {
            let bl = b.shape(
                Style::Blocks,
                Roof::Flat,
                at,
                floors,
                wall,
                floor,
                MOST_FLOORS,
            );
            b.building(&bl, 0.0);
            blocks.push((
                Style::Blocks,
                Roof::Flat,
                Vec3::new(at.0 - 2.0, 0.0, at.1 - 2.0),
                Vec2::new(at.2 - at.0, at.3 - at.1),
            ));
        }
        let mut parts = vec![street()];
        parts.extend(b.parts.into_iter().map(|(a, m)| (a, m, false)));
        let mut level = level_of(parts, b.rooms);
        level
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set_buildings(blocks);
        level
    }

    /// The volume of chunk (0, 0)'s standing parts in a region (not rubble).
    fn standing_volume(level: &Level, region: Aabb) -> f32 {
        level.chunks[&IVec2::ZERO]
            .parts
            .iter()
            .filter(|p| !p.rubble)
            .filter_map(|p| carve::intersect(&p.b, &region))
            .map(|x| carve::volume(&x))
            .sum()
    }

    /// A rocket into a falling building breaks it: the blast cuts the body (debris from it), what is left
    /// flies apart in pieces that turn as they fly, and all of it comes down as rubble.
    #[test]
    fn blasts_break_falling_bodies() {
        let mut level = building_level(Style::Blocks, 6);
        level
            .chunks
            .get_mut(&IVec2::ZERO)
            .unwrap()
            .set_buildings(vec![(
                Style::Blocks,
                Roof::Flat,
                Vec3::new(8.0, 0.0, 8.0),
                Vec2::new(28.0, 26.0),
            )]);
        let s = level.standing()[0];
        for t in crate::destruction::demolition(&s, true) {
            level.carve(t);
        }
        for _ in 0..20 {
            level.settle_chunks();
            level.fall(1.0 / 60.0);
        }
        assert_eq!(level.bodies.len(), 1, "one body falls");
        let bb = bound(level.bodies[0].now().into_iter()).unwrap();
        let mid = (bb.min + bb.max) / 2.0;
        // A rocket: a hole, debris out of it, and the body flies free, turning.
        let carved = level.carve_ball(mid, 2.5);
        assert!(!carved.pieces.is_empty(), "nothing cut off the body");
        assert!(level.bodies.iter().all(|b| b.free.is_some()));
        // A big blast through its middle: it breaks apart.
        level.carve(Aabb {
            min: Vec3::new(bb.min.x - 1.0, mid.y - 2.0, bb.min.z - 1.0),
            max: Vec3::new(bb.max.x + 1.0, mid.y + 2.0, bb.max.z + 1.0),
        });
        println!("{} bodies after the blasts", level.bodies.len());
        assert!(level.bodies.len() >= 2, "it did not break apart");
        assert!(level.bodies.iter().all(|b| b.free.is_some()));
        assert!(
            level
                .bodies
                .iter()
                .any(|b| b.free.is_some_and(|f| f.vel.x.abs() + f.vel.z.abs() > 0.5)),
            "the pieces do not fly apart"
        );
        settle_all(&mut level, 30.0);
        let left = level.standing();
        assert!(
            left.iter().all(|s| s.bound.max.y <= 3.0 * FH + 0.01),
            "{left:?}"
        );
        assert!(level.chunks[&IVec2::ZERO].parts.iter().any(|p| p.rubble));
    }

    /// A tower that tips onto a lower neighbour crushes it where they meet and cracks in two there: the part
    /// above flies on over the neighbour, the rest tips into it.
    #[test]
    fn tower_cracks_on_a_neighbour() {
        let mut level = buildings_level(&[
            ((10.0, 10.0, 28.0, 26.0), 12),
            ((34.0, 10.0, 52.0, 26.0), 3),
        ]);
        settle_all(&mut level, 1.0);
        let next = Aabb {
            min: Vec3::new(33.0, 0.5, 9.0),
            max: Vec3::new(53.0, 20.0, 27.0),
        };
        let before = standing_volume(&level, next);
        // Its east legs cut away: it tips east, onto the neighbour.
        level.carve(Aabb {
            min: Vec3::new(17.0, 0.1, 9.0),
            max: Vec3::new(29.5, 3.0, 27.0),
        });
        let (mut cracked, mut t) = (false, 0.0);
        while t < 30.0 {
            level.settle_chunks();
            level.fall(1.0 / 60.0);
            cracked |= level
                .bodies
                .iter()
                .any(|b| b.free.is_some() && b.parts.len() > 10);
            if level.bodies.is_empty() && level.unsettled.is_empty() {
                break;
            }
            t += 1.0 / 60.0;
        }
        let after = standing_volume(&level, next);
        println!("neighbour {before:.0} m³ -> {after:.0} m³, cracked {cracked}");
        assert!(cracked, "the tower did not crack");
        assert!(
            after < before * 0.9,
            "the neighbour was not crushed: {before} -> {after}"
        );
    }

    /// A very tall tower tipping over in the open cracks at its middle by itself; both halves come down.
    #[test]
    fn tall_tower_cracks_by_itself() {
        let mut level = buildings_level(&[((10.0, 10.0, 28.0, 26.0), 16)]);
        settle_all(&mut level, 1.0);
        level.carve(Aabb {
            min: Vec3::new(17.0, -30.0, 9.0),
            max: Vec3::new(29.5, 3.0, 27.0),
        });
        let mut cracked = false;
        let mut t = 0.0;
        while t < 40.0 {
            level.settle_chunks();
            level.fall(1.0 / 60.0);
            cracked |= level.bodies.iter().any(|b| b.free.is_some());
            if level.bodies.is_empty() && level.unsettled.is_empty() {
                break;
            }
            t += 1.0 / 60.0;
        }
        assert!(cracked, "it did not crack");
        assert!(level.bodies.is_empty(), "still falling");
        let left = level.standing();
        assert!(left.iter().all(|s| s.bound.max.y <= FH + 0.01), "{left:?}");
    }

    /// A free body turns about its mass center: where it is drawn (`place`) is where its boxes are (`now`),
    /// and landing turned to the nearest right angle leaves its boxes axis-aligned.
    #[test]
    fn free_bodies_turn_about_their_center() {
        let parts = vec![(bx([0.0, 0.0, 0.0], [1.0, 4.0, 1.0]), Mat::Wall(0))];
        let pose = Transform::from_xyz(5.0, 10.0, 0.0);
        let mut b = Body::flying(parts, pose, Vec3::X, Vec3::NEG_Z, 1.0);
        let f = b.free.unwrap();
        assert!((f.pos - Vec3::new(5.5, 12.0, 0.5)).length() < 1e-4);
        b.free.as_mut().unwrap().angle = std::f32::consts::FRAC_PI_2;
        let now = b.now()[0];
        let tf = b.place();
        let drawn = moved(&b.parts[0].0, |p| tf.transform_point(p));
        assert!((now.min - drawn.min).length() < 1e-4 && (now.max - drawn.max).length() < 1e-4);
        // On its side about its center: 4 m wide along x, 1 m high.
        assert!(
            (now.max.x - now.min.x - 4.0).abs() < 1e-3
                && (now.max.y - now.min.y - 1.0).abs() < 1e-3
        );
        assert!(((now.min + now.max) / 2.0 - f.pos).length() < 1e-3);
    }

    /// Every generated chunk stands as made: no part is without a hold (designed and mixed forms).
    #[test]
    fn generated_chunks_stand() {
        for city in [City::default(), formed(CityForm::mixed())] {
            for s in 0..20u64 {
                let made = generate(s * 7919 + 1, IVec2::new(s as i32, 0), &city);
                let boxes: Vec<Aabb> = made.parts.iter().map(|(a, _)| *a).collect();
                let groups = carve::falling(&boxes, &made.ground, 1, &[]);
                let loose: Vec<Aabb> = groups.iter().flatten().map(|&i| boxes[i]).collect();
                assert!(
                    loose.is_empty(),
                    "seed {s}: {} loose: {loose:?}",
                    loose.len()
                );
            }
        }
    }

    /// A slab of 36 tiles on four pillars stands; with the pillars cut away it falls, lands on the street as
    /// rubble resting there; with collapse 0 it stays up.
    #[test]
    fn slab_on_pillars_falls_and_lands() {
        let make = || {
            let mut parts = vec![street()];
            for (x, z) in [(10.0, 10.0), (15.0, 10.0), (10.0, 15.0), (15.0, 15.0)] {
                parts.push((bx([x, 0.0, z], [x + 1.0, 3.0, z + 1.0]), Mat::Stone, false));
            }
            for i in 0..6 {
                for j in 0..6 {
                    let (x, z) = (10.0 + i as f32, 10.0 + j as f32);
                    let tile = bx([x, 3.0, z], [x + 1.0, 3.3, z + 1.0]);
                    parts.push((tile, Mat::Floor(1), false));
                }
            }
            level_of(parts, Vec::new())
        };
        let mut level = make();
        settle_all(&mut level, 1.0);
        assert_eq!(level.part_count(), 41);
        let pillars = bx([9.0, 0.0, 9.0], [17.0, 3.0, 17.0]);
        let cut = level.carve(pillars);
        assert!((cut.volume() - 12.0).abs() < 1e-3, "{}", cut.volume());
        level.settle_chunks();
        assert_eq!(level.falling_count(), 1);
        settle_all(&mut level, 5.0);
        assert!(level.rubble_count() > 0);
        let ch = &level.chunks[&IVec2::ZERO];
        assert!(
            ch.parts.iter().all(|p| p.b.max.y < 0.31),
            "something stayed up"
        );
        assert!(all_stand(&level));
        assert!(!level.crumbled.is_empty());

        let mut level = make();
        level.collapse = 0;
        level.carve(pillars);
        settle_all(&mut level, 1.0);
        assert_eq!(level.top(12.5, 12.5), Some(3.3));
    }

    /// A 14-floor tower whose ground floor is carved away comes down: its top ends lower than it was and what
    /// is left stands.
    #[test]
    fn tower_comes_down() {
        let mut level = building_level(Style::Blocks, 14);
        let before = level.top(20.0, 20.0).unwrap();
        assert!(before > 45.0, "{before}");
        level.carve(bx([9.5, 0.3, 9.5], [28.5, 3.2, 26.5]));
        let parts = level.part_count();
        level.settle_chunks();
        assert!(level.falling_count() > 0);
        settle_all(&mut level, 60.0);
        let after = level.top(20.0, 20.0).unwrap_or(0.0);
        let rubble = level.rubble_count();
        println!("tower top {before} m -> {after} m, rubble {rubble} of {parts} parts");
        assert!(after < before - 3.0, "{before} -> {after}");
        assert!(all_stand(&level));
        // It lies as a heap where it stood, not gone into debris.
        assert!(rubble * 5 >= parts, "rubble {rubble} of {parts}");
        assert!(after > 3.0, "nothing heaped: top {after}");
    }

    /// A building cut in half from top to bottom: both halves stand.
    #[test]
    fn halves_of_a_building_stand() {
        let mut level = building_level(Style::Blocks, 5);
        let (west, east) = (level.top(13.0, 20.0), level.top(25.0, 20.0));
        level.carve(bx([18.7, -0.5, 0.0], [19.4, 40.0, 60.0]));
        settle_all(&mut level, 10.0);
        assert_eq!(level.top(13.0, 20.0), west);
        assert_eq!(level.top(25.0, 20.0), east);
    }

    /// A bridge between two towers hangs on one when the other is cut away; with collapse 2 it breaks off.
    #[test]
    fn bridge_hangs_on_the_tower_left() {
        let make = |collapse: u8| {
            let mut level = level_of(
                vec![
                    street(),
                    (
                        bx([10.0, 0.0, 10.0], [18.0, 30.0, 18.0]),
                        Mat::Wall(1),
                        false,
                    ),
                    (
                        bx([26.0, 0.0, 10.0], [34.0, 30.0, 18.0]),
                        Mat::Wall(2),
                        false,
                    ),
                    (
                        bx([18.0, 20.0, 13.0], [26.0, 20.3, 15.0]),
                        Mat::Floor(0),
                        false,
                    ),
                    (
                        bx([18.0, 20.3, 14.9], [26.0, 21.3, 15.0]),
                        Mat::Metal,
                        false,
                    ),
                ],
                Vec::new(),
            );
            level.collapse = collapse;
            level.carve(bx([26.0, -0.5, 9.0], [35.0, 31.0, 19.0]));
            settle_all(&mut level, 10.0);
            level.top(22.0, 14.0).unwrap_or(0.0)
        };
        assert_eq!(make(1), 20.3);
        assert!(make(2) < 1.0);
    }

    /// A big blast at the street opens a crater as deep as the blast; the earth under the street is made where
    /// it digs. A blast deep down cuts to the bedrock and no deeper.
    #[test]
    fn craters_go_deep_down_to_the_bedrock() {
        let mut level = level_of(vec![street()], Vec::new());
        level.carve_ball(Vec3::new(30.0, 0.0, 30.0), 10.0);
        for (x, z) in [(30.0, 30.0), (33.0, 28.0), (36.5, 30.0), (24.0, 36.0)] {
            let hit = level.raycast(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 300.0);
            let (d, n) = hit.unwrap_or_else(|| panic!("a hole to the void at {x}, {z}"));
            assert!(
                n.y > 0.5 && 5.0 - d >= BEDROCK - 1e-3,
                "{x}, {z}: floor at {}",
                5.0 - d
            );
        }
        let deepest = level.raycast(Vec3::new(30.0, 5.0, 30.0), Vec3::NEG_Y, 300.0);
        assert!(5.0 - deepest.unwrap().0 < -9.0, "as deep as the blast");
        assert!(all_stand(&level));
        level.carve_ball(Vec3::new(30.0, BEDROCK, 30.0), 10.0);
        let floor = level.raycast(Vec3::new(30.0, BEDROCK + 5.0, 30.0), Vec3::NEG_Y, 300.0);
        let (d, _) = floor.expect("a hole to the void under the bedrock");
        assert!((BEDROCK + 5.0 - d - BEDROCK).abs() < 1e-3);
    }

    /// A ball whose lowest layer ends exactly at the street slab's underside (2 m up, radius 3) leaves no
    /// hole to the void: the earth is made under it.
    #[test]
    fn a_cut_to_the_slab_underside_leaves_no_void() {
        let mut level = level_of(vec![street()], Vec::new());
        level.carve_ball(Vec3::new(30.0, 2.0, 30.0), 3.0);
        for (x, z) in [(30.0, 30.0), (30.4, 29.7), (31.0, 30.0), (29.0, 31.0)] {
            let hit = level.raycast(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 100.0);
            assert!(hit.is_some(), "a hole to the void at {x}, {z}");
        }
    }

    /// A ball whose lowest layer ends just above the slab's underside (less than a piece's least thickness
    /// is left of the slab, which goes as a sliver) digs too: no hole to the void. The artifact gun's 2.5 m
    /// at eye height, a 3 m blast 2.1 m up and a 1 m bullet blast just above the street.
    #[test]
    fn a_cut_just_above_the_slab_underside_leaves_no_void() {
        for (y, r) in [(2.1, 3.0), (1.55, 2.5), (1.6, 2.5), (0.05, 1.0), (0.1, 1.0)] {
            let mut level = level_of(vec![street()], Vec::new());
            level.carve_ball(Vec3::new(30.0, y, 30.0), r);
            for (x, z) in [(30.0, 30.0), (30.4, 29.7), (30.0 + r * 0.4, 30.0)] {
                let hit = level.raycast(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 100.0);
                assert!(
                    hit.is_some(),
                    "{y} m, {r} m: a hole to the void at {x}, {z}"
                );
            }
        }
    }

    /// A blast on the floor of a shallow pit (4 m deep, its floor wholly above the bedrock) leaves the earth
    /// under it: no hole to the void; a crater down to the bedrock at most.
    #[test]
    fn a_blast_on_a_shallow_pit_floor_leaves_no_void() {
        let street = |min: [f32; 3], max: [f32; 3]| (bx(min, max), Mat::Asphalt, true);
        let depth = 4.0;
        let mut parts = vec![
            street([0.0, -1.0, 0.0], [60.0, 0.0, 19.0]),
            street([0.0, -1.0, 41.0], [60.0, 0.0, 60.0]),
            street([0.0, -1.0, 19.0], [19.0, 0.0, 41.0]),
            street([41.0, -1.0, 19.0], [60.0, 0.0, 41.0]),
        ];
        let wall = |min: [f32; 3], max: [f32; 3]| (bx(min, max), Mat::Stone, true);
        let (y0, y1) = (-depth - 0.5, -1.0);
        parts.extend([
            wall([19.0, y0, 19.0], [41.0, y1, 20.0]),
            wall([19.0, y0, 40.0], [41.0, y1, 41.0]),
            wall([19.0, y0, 20.0], [20.0, y1, 40.0]),
            wall([40.0, y0, 20.0], [41.0, y1, 40.0]),
            (bx([20.0, y0, 20.0], [40.0, -depth, 40.0]), Mat::Grass, true),
        ]);
        let parts: Vec<Part> = parts
            .into_iter()
            .map(|(b, mat, ground)| Part {
                b,
                mat,
                ground,
                rubble: false,
            })
            .collect();
        let void = bx([20.0, -depth, 20.0], [40.0, 0.0, 40.0]);
        for (at, r) in [
            (Vec3::new(30.0, -depth, 30.0), 3.0),
            (Vec3::new(25.0, -depth + 0.3, 33.0), 1.5),
        ] {
            let mut level = Level::new(3);
            level.chunks.insert(
                IVec2::ZERO,
                Chunk::of(parts.clone(), Vec::new(), vec![void]),
            );
            level.carve_ball(at, r);
            for (dx, dz) in [(0.0, 0.0), (0.4, -0.3), (r * 0.4, 0.0), (0.0, -r * 0.4)] {
                let (x, z) = (at.x + dx, at.z + dz);
                let hit = level.raycast(Vec3::new(x, 5.0, z), Vec3::NEG_Y, 100.0);
                let (d, _) = hit.unwrap_or_else(|| panic!("{r} m: a hole to the void at {x}, {z}"));
                assert!(5.0 - d >= BEDROCK - 1e-3, "{x}, {z}: floor at {}", 5.0 - d);
            }
        }
    }

    /// The index of a chunk's boxes finds what a test of every box finds: rays, sight lines and regions on
    /// a 14-floor building, before and after carves.
    #[test]
    fn the_index_finds_what_every_box_finds() {
        let mut level = building_level(Style::Blocks, 14);
        let mut rng = Rng(77);
        for round in 0..3 {
            level.reindex();
            assert!(level.chunks[&IVec2::ZERO].index.is_some());
            let boxes = level.chunks[&IVec2::ZERO].boxes.clone();
            for _ in 0..2000 {
                let a = Vec3::new(
                    rng.range(-5.0, 65.0),
                    rng.range(-2.0, 50.0),
                    rng.range(-5.0, 65.0),
                );
                let b = Vec3::new(
                    rng.range(-5.0, 65.0),
                    rng.range(-2.0, 50.0),
                    rng.range(-5.0, 65.0),
                );
                assert_eq!(
                    level.blocked(a, b),
                    segment_blocked(&boxes, a, b),
                    "{a} {b}"
                );
                let dir = (b - a).normalize();
                let max = a.distance(b);
                let all = boxes
                    .iter()
                    .filter_map(|bx| ray_box(a, dir, max, bx))
                    .map(|h| h.0)
                    .reduce(f32::min);
                assert_eq!(level.raycast(a, dir, max).map(|h| h.0), all, "{a} {b}");
                let (lo, hi) = (a.min(b), a.min(b) + (b - a).abs().min(Vec3::splat(6.0)));
                let mut got = level.boxes_in(lo, hi);
                let mut want: Vec<Aabb> = boxes
                    .iter()
                    .filter(|x| x.max.cmpgt(lo).all() && x.min.cmplt(hi).all())
                    .copied()
                    .collect();
                let key = |x: &Aabb| {
                    (
                        x.min.to_array().map(f32::to_bits),
                        x.max.to_array().map(f32::to_bits),
                    )
                };
                got.sort_by_key(key);
                want.sort_by_key(key);
                assert_eq!(got, want, "round {round}: {lo} {hi}");
            }
            for _ in 0..20 {
                let c = Vec3::new(
                    rng.range(10.0, 28.0),
                    rng.range(0.0, 45.0),
                    rng.range(10.0, 26.0),
                );
                level.carve_ball(c, rng.range(1.0, 4.0));
            }
        }
    }

    /// Rubble lies as a heap: of a stack of slabs with every other one broken away, each lies on the one
    /// under it or on the ground, none floats; a box on a laid box's edge alone goes.
    #[test]
    fn rubble_lies_as_a_heap() {
        let slab = |y: f32| bx([0.0, y, 0.0], [4.0, y + 0.3, 4.0]);
        let kept: Vec<(Aabb, f32)> = (0..10).map(|i| (slab(i as f32 * 6.0), 0.0)).collect();
        let laid = heap(&kept);
        for (i, at) in laid.iter().enumerate() {
            let at = at.unwrap();
            assert!((at.min.y - i as f32 * 0.3).abs() < 1e-4, "{i}: {at:?}");
        }
        let edge = [
            (slab(0.0), 0.0),
            (bx([3.98, 5.0, 0.0], [8.0, 5.3, 4.0]), 0.0),
        ];
        let laid = heap(&edge);
        assert!(laid[0].is_some() && laid[1].is_none(), "{laid:?}");
        assert!(heap(&[(slab(3.0), -10_000.0)])[0].is_none());
    }

    /// A chunk at its cap of parts loses whole parts to a carve instead of splitting them.
    #[test]
    fn a_full_chunk_loses_whole_parts() {
        let mut parts = vec![street()];
        'fill: for y in 0..20 {
            for x in 0..20 {
                for z in 0..20 {
                    if parts.len() >= PART_CAP {
                        break 'fill;
                    }
                    let min = Vec3::new(x as f32, y as f32, z as f32) * 0.6 + 5.0;
                    let b = Aabb {
                        min,
                        max: min + 0.5,
                    };
                    parts.push((b, Mat::Stone, false));
                }
            }
        }
        let mut level = level_of(parts, Vec::new());
        level.collapse = 0;
        let cut = level.carve_ball(Vec3::new(11.0, 8.0, 11.0), 2.0);
        assert!(!cut.pieces.is_empty());
        let ch = &level.chunks[&IVec2::ZERO];
        assert!(ch.parts.len() < PART_CAP);
        assert!(
            ch.parts[1..]
                .iter()
                .all(|p| (p.b.max - p.b.min - 0.5).abs().max_element() < 1e-4)
        );
    }

    /// The support check of a generated chunk with a 14-floor tower stays fast (printed; about 5 ms in an
    /// optimised build).
    #[test]
    fn support_check_is_fast() {
        let city = City {
            towers: 5.0,
            ..City::default()
        };
        let made = (0..200u64)
            .map(|s| generate(s * 31 + 9, IVec2::new(s as i32, 4), &city))
            .find(|m| m.parts.iter().any(|(b, _)| b.max.y > 14.0 * FH))
            .expect("a chunk with a tower");
        let boxes: Vec<Aabb> = made.parts.iter().map(|(a, _)| *a).collect();
        let start = std::time::Instant::now();
        let runs = 5;
        for _ in 0..runs {
            assert!(carve::falling(&boxes, &made.ground, 1, &[]).is_empty());
        }
        let ms = start.elapsed().as_secs_f32() * 1000.0 / runs as f32;
        println!("support check of {} parts: {ms:.2} ms", boxes.len());
        assert!(!crate::script::times_count() || ms < 40.0, "{ms} ms");
    }

    /// A 30 m blast in a 5 × 5 world of towers (×5), as `destruction::blast` cuts it: the tiles a frame,
    /// then the frame's support check, falls, index and mesh rebuilds. The world's share of a frame stays
    /// far under the 33 ms of 30 fps on average, a single frame under 60 ms (printed with the slowest frame
    /// and each step's share; about 3 ms a frame, the slowest 30-40 ms).
    #[test]
    fn big_blast_frames_are_cheap() {
        let city = City {
            towers: 5.0,
            ..City::default()
        };
        let mut level = Level::new(5);
        for x in -3..=1 {
            for z in -2..=2 {
                let c = IVec2::new(x, z);
                let made = generate((1000 + x * 31 + z) as u64, c, &city);
                let parts = made
                    .parts
                    .into_iter()
                    .zip(made.ground)
                    .map(|((b, mat), ground)| Part {
                        b,
                        mat,
                        ground,
                        rubble: false,
                    })
                    .collect();
                level
                    .chunks
                    .insert(c, Chunk::of(parts, made.rooms, made.voids));
            }
        }
        level.reindex();
        let tiles = crate::destruction::tiles(Vec3::new(-30.0, 0.0, 45.0), 30.0);
        let mut times = [0.0f32; 4];
        let mut worst = 0.0f32;
        let mut frames = 0;
        let mut queue = tiles.iter();
        loop {
            let t0 = std::time::Instant::now();
            let mut cut = false;
            for tile in queue.by_ref().take(crate::destruction::TILES_PER_FRAME) {
                level.carve(*tile);
                cut = true;
            }
            let t1 = std::time::Instant::now();
            level.settle_chunks();
            level.fall(1.0 / 60.0);
            let t2 = std::time::Instant::now();
            level.reindex();
            let t3 = std::time::Instant::now();
            for _ in 0..REMESH_PER_FRAME {
                if level.remesh.is_empty() {
                    break;
                }
                let (c, mask) = level.remesh.remove(0);
                let ch = &level.chunks[&c];
                let groups = mesh_groups(&ch.parts, mask);
                for (i, boxes) in groups.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        for inside in [false, true] {
                            std::hint::black_box(box_mesh(boxes, 1.0, |f| {
                                indoor(&ch.rooms, f) == inside
                            }));
                        }
                    }
                }
            }
            let t4 = std::time::Instant::now();
            let steps = [t1 - t0, t2 - t1, t3 - t2, t4 - t3].map(|d| d.as_secs_f32() * 1000.0);
            for (a, b) in times.iter_mut().zip(steps) {
                *a += b;
            }
            worst = worst.max(steps.iter().sum());
            frames += 1;
            let busy = cut || !level.bodies.is_empty() || !level.remesh.is_empty();
            if !busy || frames > 3000 {
                break;
            }
        }
        println!(
            "30 m blast: {} tiles, {frames} frames, slowest {worst:.1} ms; in all: carve {:.0} ms, settle and fall \
             {:.0} ms, index {:.0} ms, meshes {:.0} ms",
            tiles.len(),
            times[0],
            times[1],
            times[2],
            times[3]
        );
        let mean = times.iter().sum::<f32>() / frames as f32;
        // On a machine busy with another game the times are only printed.
        let timed = crate::script::times_count();
        assert!(!timed || mean < 10.0, "{mean} ms a frame");
        assert!(!timed || worst < 60.0, "slowest frame {worst} ms");
    }

    /// 200 random carves on generated chunks (balls and boxes, the falls they cause, the rubble) keep the
    /// faces apart.
    #[test]
    fn carved_chunks_keep_faces_apart() {
        let mut r = Rng(77);
        for s in 0..10u64 {
            let c = IVec2::new(s as i32, 1);
            let made = generate(s * 7919 + 1, c, &formed(CityForm::mixed()));
            let parts = made
                .parts
                .into_iter()
                .zip(made.ground)
                .map(|((b, mat), ground)| Part {
                    b,
                    mat,
                    ground,
                    rubble: false,
                })
                .collect();
            let mut level = Level::new(s);
            level
                .chunks
                .insert(c, Chunk::of(parts, made.rooms, made.voids));
            let o = c.as_vec2() * CHUNK_SIZE;
            for _ in 0..20 {
                let p = Vec3::new(
                    o.x + r.range(2.0, CHUNK_SIZE - 2.0),
                    r.range(-2.0, 20.0),
                    o.y + r.range(2.0, CHUNK_SIZE - 2.0),
                );
                if r.chance(0.7) {
                    level.carve_ball(p, r.range(0.4, 4.0));
                } else {
                    let size = Vec3::new(r.range(0.2, 6.0), r.range(0.2, 6.0), r.range(0.2, 6.0));
                    level.carve(Aabb {
                        min: p - size / 2.0,
                        max: p + size / 2.0,
                    });
                }
                settle_all(&mut level, 60.0);
                assert_apart(level.chunks[&c].boxes.clone(), &format!("carved chunk {s}"));
            }
        }
    }
}
