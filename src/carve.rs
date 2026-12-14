//! The geometry of the destructible box world, without the ECS: cutting a region out of a box (axis-aligned
//! subtraction into at most 6 pieces, slivers under `MIN_PIECE` dropped), a blasted hole as a blocky ball of
//! stacked boxes (`ball`), contacts between boxes (`contact`: faces that touch over at least `CONTACT` on
//! both axes, or boxes that overlap), a spatial hash of a chunk's boxes (`Grid`, counting sort into cells) and
//! the support check (`falling`): a flood fill from the anchored boxes (terrain, and what touches a
//! neighbouring chunk) over the contacts; every connected group it does not reach falls. With collapse 2 a
//! group near the cut that does not rest on the terrain and hangs on the standing world by less contact area
//! than `WEAK_SHARE` of its footprint breaks off too. `level` keeps the parts and does the rest (meshes,
//! falling bodies, rubble).

use bevy::prelude::Vec3;

use crate::level::Aabb;

/// A piece of a cut box thinner than this (on an axis the original was thicker on) is dropped with the cut:
/// slivers flicker and snag the collider.
pub(crate) const MIN_PIECE: f32 = 0.12;
/// Two boxes are connected when their faces touch over at least this on both face axes (m).
pub(crate) const CONTACT: f32 = 0.05;
/// How far apart two faces may be and still touch (m).
const TOUCH: f32 = 0.002;
/// With collapse 2 a group hanging on by less contact area than this share of its footprint breaks off.
pub(crate) const WEAK_SHARE: f32 = 0.05;
/// How near a cut a box is still part of its rim (collapse 2 checks only groups there), m.
const RIM: f32 = 0.3;

/// Whether two boxes overlap with volume (by more than a tenth of a millimetre on every axis).
pub(crate) fn overlap(a: &Aabb, b: &Aabb) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] - 1e-4 && b.min[i] < a.max[i] - 1e-4)
}

/// The common part of two boxes, if they overlap.
pub(crate) fn intersect(a: &Aabb, b: &Aabb) -> Option<Aabb> {
    overlap(a, b).then(|| Aabb {
        min: a.min.max(b.min),
        max: a.max.min(b.max),
    })
}

/// A box's volume, m³.
pub(crate) fn volume(a: &Aabb) -> f32 {
    let s = (a.max - a.min).max(Vec3::ZERO);
    s.x * s.y * s.z
}

/// What remains of `a` when `r` is cut out of it: up to 6 boxes that touch but never overlap (below and
/// above the cut first, full width, then the sides). `a` itself when they do not overlap.
pub(crate) fn subtract(a: &Aabb, r: &Aabb) -> Vec<Aabb> {
    if !overlap(a, r) {
        return vec![*a];
    }
    let mut out = Vec::with_capacity(6);
    let mut rest = *a;
    for ax in [1, 0, 2] {
        if rest.min[ax] < r.min[ax] {
            let mut piece = rest;
            piece.max[ax] = r.min[ax];
            out.push(piece);
            rest.min[ax] = r.min[ax];
        }
        if rest.max[ax] > r.max[ax] {
            let mut piece = rest;
            piece.min[ax] = r.max[ax];
            out.push(piece);
            rest.max[ax] = r.max[ax];
        }
    }
    out
}

/// A piece of `whole` too thin to keep: under `MIN_PIECE` on an axis where `whole` was thicker.
pub(crate) fn sliver(piece: &Aabb, whole: &Aabb) -> bool {
    (0..3).any(|i| {
        let s = piece.max[i] - piece.min[i];
        s < MIN_PIECE.min(whole.max[i] - whole.min[i] - 1e-4)
    })
}

/// A blasted hole of `radius` around `center` as a cubic ball: 3 stacked square slabs, each as wide as the
/// sphere's slice at its middle height (a square of the circle's area), so the volume is near the sphere's.
/// Few slabs keep a blast cheap: every slab cuts each box it meets into up to six.
pub(crate) fn ball(center: Vec3, radius: f32) -> Vec<Aabb> {
    let r = radius.max(0.05);
    let n = 3;
    let h = 2.0 * r / n as f32;
    (0..n)
        .filter_map(|j| {
            let y0 = center.y - r + j as f32 * h;
            let mid = y0 + h / 2.0 - center.y;
            let w2 = r * r - mid * mid;
            (w2 > 0.0).then(|| {
                let s = w2.sqrt() * std::f32::consts::PI.sqrt() / 2.0;
                Aabb {
                    min: Vec3::new(center.x - s, y0, center.z - s),
                    max: Vec3::new(center.x + s, y0 + h, center.z + s),
                }
            })
        })
        .collect()
}

/// How two boxes touch: the area of their contact and whether it is vertical (one on top of the other).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Contact {
    pub(crate) area: f32,
    pub(crate) vertical: bool,
}

/// The contact of two boxes: faces that touch (within `TOUCH`) over at least `CONTACT` on both face axes,
/// or boxes that overlap (then the two largest overlaps make the area).
pub(crate) fn contact(a: &Aabb, b: &Aabb) -> Option<Contact> {
    let o = a.max.min(b.max) - a.min.max(b.min);
    if o.min_element() < -TOUCH {
        return None;
    }
    // The thinnest overlap is the axis they touch across.
    let k = (0..3).min_by(|&x, &y| o[x].total_cmp(&o[y])).unwrap_or(1);
    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
    if o[u] < CONTACT || o[v] < CONTACT {
        return None;
    }
    Some(Contact {
        area: o[u] * o[v],
        vertical: k == 1,
    })
}

/// The area a box covers on the ground plan.
fn footprint(b: &Aabb) -> f32 {
    (b.max.x - b.min.x).max(0.0) * (b.max.z - b.min.z).max(0.0)
}

/// A spatial hash of boxes: each box is listed in every cell it reaches (cells of 2.5 m or more, stored as
/// one counting-sorted list), so the boxes near another are found without testing all of them.
pub(crate) struct Grid {
    at: Cells,
    /// Where each cell's list starts in `items` (one more entry than cells).
    start: Vec<u32>,
    items: Vec<u32>,
    /// Counts up for every query; a box seen in this query has it in `seen`.
    query: u32,
    seen: Vec<u32>,
}

impl Grid {
    /// The grid of `boxes`.
    pub(crate) fn new(boxes: &[Aabb]) -> Grid {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for b in boxes {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
        if boxes.is_empty() {
            (lo, hi) = (Vec3::ZERO, Vec3::ONE);
        }
        let mut cell = 2.5f32;
        let dims = loop {
            let d = ((hi - lo) / cell).ceil().max(Vec3::ONE);
            let dims = [d.x as usize, d.y as usize, d.z as usize];
            if dims.iter().product::<usize>() <= 300_000 {
                break dims;
            }
            cell *= 1.5;
        };
        let mut grid = Grid {
            at: Cells { lo, cell, dims },
            start: Vec::new(),
            items: Vec::new(),
            query: 0,
            seen: vec![0; boxes.len()],
        };
        let cells = dims.iter().product::<usize>();
        let mut count = vec![0u32; cells + 1];
        for b in boxes {
            grid.at.each(b, |c| count[c] += 1);
        }
        let mut sum = 0;
        for c in count.iter_mut() {
            let n = *c;
            *c = sum;
            sum += n;
        }
        let mut fill = count.clone();
        let mut items = vec![0u32; sum as usize];
        for (i, b) in boxes.iter().enumerate() {
            grid.at.each(b, |c| {
                items[fill[c] as usize] = i as u32;
                fill[c] += 1;
            });
        }
        grid.start = count;
        grid.items = items;
        grid
    }

    /// The boxes listed in the cells `b` reaches, each once, into `out`.
    pub(crate) fn near(&mut self, b: &Aabb, out: &mut Vec<u32>) {
        out.clear();
        self.query += 1;
        let q = self.query;
        let (start, items, seen) = (&self.start, &self.items, &mut self.seen);
        self.at.each(b, |c| {
            for &i in &items[start[c] as usize..start[c + 1] as usize] {
                if seen[i as usize] != q {
                    seen[i as usize] = q;
                    out.push(i);
                }
            }
        });
    }
}

/// A face's bit in a mask of hidden faces: axis `a` (0 x, 1 y, 2 z), its `positive` side or the other.
pub(crate) fn face_bit(a: usize, positive: bool) -> u8 {
    1 << (a * 2 + usize::from(positive))
}

/// How far a box must reach past a face's plane to cover it (m); a box that only touches the plane from the
/// face's own side covers nothing.
const COVER_DEPTH: f32 = 0.01;
/// What is left of a face thinner than this (m) shows nothing.
const COVER_LEFT: f32 = 0.001;
/// Most pieces a face is cut into while its cover is taken off it; a face cut finer is kept.
const COVER_PIECES: usize = 48;

/// For each box the faces other boxes cover wholly (touching it or overlapping it, alone or together), as a
/// mask of `face_bit`s: a covered face never shows (the world is opaque), so a mesh leaves it out. Only the
/// boxes `want` says yes to are looked at (the others get 0).
pub(crate) fn hidden_faces(boxes: &[Aabb], want: impl Fn(usize) -> bool) -> Vec<u8> {
    let mut out = vec![0u8; boxes.len()];
    if boxes.len() < 2 {
        return out;
    }
    let mut grid = Grid::new(boxes);
    let mut near = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        if !want(i) {
            continue;
        }
        for a in 0..3 {
            let (u, v) = ((a + 1) % 3, (a + 2) % 3);
            for positive in [false, true] {
                let c = if positive { b.max[a] } else { b.min[a] };
                let mut probe = *b;
                probe.min[a] = c - TOUCH;
                probe.max[a] = c + TOUCH;
                grid.near(&probe, &mut near);
                let mut left = vec![[b.min[u], b.max[u], b.min[v], b.max[v]]];
                for &j in &near {
                    let o = &boxes[j as usize];
                    let beyond = if positive {
                        o.min[a] <= c + TOUCH && o.max[a] >= c + COVER_DEPTH
                    } else {
                        o.max[a] >= c - TOUCH && o.min[a] <= c - COVER_DEPTH
                    };
                    if j as usize == i || !beyond {
                        continue;
                    }
                    left = take_rect(left, [o.min[u], o.max[u], o.min[v], o.max[v]]);
                    if left.is_empty() || left.len() > COVER_PIECES {
                        break;
                    }
                }
                if left.is_empty() {
                    out[i] |= face_bit(a, positive);
                }
            }
        }
    }
    out
}

/// What is left of the rectangles (u from, u to, v from, v to) when `r` is taken off them: up to four pieces
/// round the overlap of each; pieces thinner than `COVER_LEFT` are dropped.
fn take_rect(rects: Vec<[f32; 4]>, r: [f32; 4]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(rects.len() + 3);
    for q in rects {
        let (u0, u1) = (q[0].max(r[0]), q[1].min(r[1]));
        let (v0, v1) = (q[2].max(r[2]), q[3].min(r[3]));
        if u1 - u0 <= COVER_LEFT || v1 - v0 <= COVER_LEFT {
            out.push(q);
            continue;
        }
        let pieces = [
            [q[0], u0, q[2], q[3]],
            [u1, q[1], q[2], q[3]],
            [u0, u1, q[2], v0],
            [u0, u1, v1, q[3]],
        ];
        out.extend(
            pieces
                .into_iter()
                .filter(|p| p[1] - p[0] > COVER_LEFT && p[3] - p[2] > COVER_LEFT),
        );
    }
    out
}

/// The cells of a `Grid`: its low corner, cell size and cells per axis.
#[derive(Clone, Copy)]
struct Cells {
    lo: Vec3,
    cell: f32,
    dims: [usize; 3],
}

impl Cells {
    /// Calls `f` with every cell the box (widened by `TOUCH`) reaches.
    fn each(&self, b: &Aabb, mut f: impl FnMut(usize)) {
        let cell = |p: Vec3| {
            let c = ((p - self.lo) / self.cell).floor();
            [
                (c.x.max(0.0) as usize).min(self.dims[0] - 1),
                (c.y.max(0.0) as usize).min(self.dims[1] - 1),
                (c.z.max(0.0) as usize).min(self.dims[2] - 1),
            ]
        };
        let (a, z) = (
            cell(b.min - Vec3::splat(TOUCH)),
            cell(b.max + Vec3::splat(TOUCH)),
        );
        for x in a[0]..=z[0] {
            for y in a[1]..=z[1] {
                for zz in a[2]..=z[2] {
                    f((x * self.dims[1] + y) * self.dims[2] + zz);
                }
            }
        }
    }
}

/// The support check: which boxes fall. `anchor` marks the boxes that stand whatever happens (terrain, and
/// boxes of a neighbouring chunk); every box connected to one by contacts stands. The others fall in their
/// connected groups. `collapse` 0: nothing falls; 2: also a group near one of the `rims` (cut regions) that
/// does not rest on an anchor and hangs on to the standing world by less contact area than `WEAK_SHARE` of
/// its footprint (contacts on top of each other always hold; side contacts weaker than that share of the
/// larger box's footprint are where it breaks).
pub(crate) fn falling(
    boxes: &[Aabb],
    anchor: &[bool],
    collapse: u8,
    rims: &[Aabb],
) -> Vec<Vec<usize>> {
    if collapse == 0 || boxes.is_empty() {
        return Vec::new();
    }
    let n = boxes.len();
    let mut grid = Grid::new(boxes);
    let mut near = Vec::new();
    let mut standing = anchor.to_vec();
    let mut queue: Vec<usize> = (0..n).filter(|&i| anchor[i]).collect();
    while let Some(i) = queue.pop() {
        grid.near(&boxes[i], &mut near);
        for &j in &near {
            let j = j as usize;
            if !standing[j] && contact(&boxes[i], &boxes[j]).is_some() {
                standing[j] = true;
                queue.push(j);
            }
        }
    }
    // The groups that lost their support, each connected.
    let mut groups = Vec::new();
    let mut taken = standing.clone();
    for s in 0..n {
        if taken[s] {
            continue;
        }
        taken[s] = true;
        let (mut group, mut queue) = (Vec::new(), vec![s]);
        while let Some(i) = queue.pop() {
            group.push(i);
            grid.near(&boxes[i], &mut near);
            for &j in &near {
                let j = j as usize;
                if !taken[j] && contact(&boxes[i], &boxes[j]).is_some() {
                    taken[j] = true;
                    queue.push(j);
                }
            }
        }
        groups.push(group);
    }
    if collapse >= 2 && !rims.is_empty() {
        groups.extend(hanging(boxes, anchor, &standing, rims, &mut grid));
    }
    groups
}

/// Collapse 2: the standing groups near a rim that hang on too weakly (see `falling`).
fn hanging(
    boxes: &[Aabb],
    anchor: &[bool],
    standing: &[bool],
    rims: &[Aabb],
    grid: &mut Grid,
) -> Vec<Vec<usize>> {
    let n = boxes.len();
    let strong = |a: &Aabb, b: &Aabb, c: Contact| {
        c.vertical || c.area >= WEAK_SHARE * footprint(a).max(footprint(b))
    };
    let near_rim = |b: &Aabb| {
        let wide = Aabb {
            min: b.min - Vec3::splat(RIM),
            max: b.max + Vec3::splat(RIM),
        };
        rims.iter().any(|r| overlap(&wide, r))
    };
    let mut near = Vec::new();
    let mut seen = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n {
        if seen[s] || !standing[s] || anchor[s] || !near_rim(&boxes[s]) {
            continue;
        }
        seen[s] = true;
        let (mut group, mut queue) = (Vec::new(), vec![s]);
        let mut member = vec![false; n];
        member[s] = true;
        while let Some(i) = queue.pop() {
            group.push(i);
            grid.near(&boxes[i], &mut near);
            for &j in &near {
                let j = j as usize;
                if member[j] || !standing[j] || anchor[j] {
                    continue;
                }
                if let Some(c) = contact(&boxes[i], &boxes[j])
                    && strong(&boxes[i], &boxes[j], c)
                {
                    member[j] = true;
                    seen[j] = true;
                    queue.push(j);
                }
            }
        }
        let (mut held, mut rests) = (0.0, false);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for &i in &group {
            lo = lo.min(boxes[i].min);
            hi = hi.max(boxes[i].max);
            grid.near(&boxes[i], &mut near);
            for &j in &near {
                let j = j as usize;
                if member[j] || !standing[j] {
                    continue;
                }
                if let Some(c) = contact(&boxes[i], &boxes[j]) {
                    held += c.area;
                    if anchor[j] && c.vertical && boxes[i].min.y >= boxes[j].max.y - TOUCH {
                        rests = true;
                    }
                }
            }
        }
        let foot = (hi.x - lo.x) * (hi.z - lo.z);
        if !rests && held < WEAK_SHARE * foot {
            out.push(group);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(min: [f32; 3], max: [f32; 3]) -> Aabb {
        Aabb {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        }
    }

    /// Faces pressed against other boxes are hidden (alone or by several boxes together, also inside an
    /// overlap); faces only partly covered, or touching at an edge, show.
    #[test]
    fn covered_faces_are_hidden() {
        let x = |positive| face_bit(0, positive);
        let y = |positive| face_bit(1, positive);
        // Two cubes side by side: the faces between them.
        let h = hidden_faces(
            &[
                bx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
                bx([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            ],
            |_| true,
        );
        assert_eq!(h, vec![x(true), x(false)]);
        // A small box on a slab: its underside; the slab's top shows round it.
        let h = hidden_faces(
            &[
                bx([0.0, -1.0, 0.0], [10.0, 0.0, 10.0]),
                bx([4.0, 0.0, 4.0], [5.0, 1.0, 5.0]),
            ],
            |_| true,
        );
        assert_eq!(h, vec![0, y(false)]);
        // A slab under two halves that meet: its top is covered by both together.
        let h = hidden_faces(
            &[
                bx([0.0, -1.0, 0.0], [2.0, 0.0, 1.0]),
                bx([0.0, 0.0, 0.0], [1.0, 3.0, 1.0]),
                bx([1.0, 0.0, 0.0], [2.0, 3.0, 1.0]),
            ],
            |_| true,
        );
        assert_eq!(h[0], y(true));
        // A box inside another: all of it.
        let h = hidden_faces(
            &[
                bx([0.0, 0.0, 0.0], [4.0, 4.0, 4.0]),
                bx([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]),
            ],
            |_| true,
        );
        assert_eq!((h[0], h[1]), (0, 0b11_1111));
        // Touching only along an edge, or half covered: nothing.
        let h = hidden_faces(
            &[
                bx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
                bx([1.0, 1.0, 0.0], [2.0, 2.0, 1.0]),
                bx([-1.0, 0.5, 0.0], [0.0, 1.5, 1.0]),
            ],
            |_| true,
        );
        assert_eq!(h[0] & (x(true) | y(true) | x(false)), 0);
        // Only the boxes asked for.
        let h = hidden_faces(
            &[
                bx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
                bx([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            ],
            |i| i == 1,
        );
        assert_eq!(h, vec![0, x(false)]);
    }

    /// A small seeded random generator for the tests.
    struct R(u64);
    impl R {
        fn f(&mut self, a: f32, b: f32) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            a + (b - a) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
        }
        fn b(&mut self) -> Aabb {
            let min = Vec3::new(self.f(-5.0, 5.0), self.f(-5.0, 5.0), self.f(-5.0, 5.0));
            let s = Vec3::new(self.f(0.05, 6.0), self.f(0.05, 6.0), self.f(0.05, 6.0));
            Aabb { min, max: min + s }
        }
    }

    /// The pieces and the cut fill the original exactly, never overlap each other or the cut, and slivers are
    /// recognised: 1000 random cases.
    #[test]
    fn subtraction_fills_the_original() {
        let mut r = R(17);
        for case in 0..1000 {
            let (a, cut) = (r.b(), r.b());
            let pieces = subtract(&a, &cut);
            let inner = intersect(&a, &cut);
            let sum: f32 =
                pieces.iter().map(volume).sum::<f32>() + inner.map_or(0.0, |i| volume(&i));
            assert!(
                (sum - volume(&a)).abs() < 1e-3 * volume(&a).max(1.0),
                "case {case}: {sum} vs {}",
                volume(&a)
            );
            assert!(pieces.len() <= 6);
            for (i, p) in pieces.iter().enumerate() {
                assert!(!overlap(p, &cut), "case {case}: a piece in the cut");
                assert!(volume(p) > 0.0);
                for q in &pieces[i + 1..] {
                    assert!(!overlap(p, q), "case {case}: pieces overlap");
                }
            }
            for p in pieces.iter().filter(|p| !sliver(p, &a)) {
                for i in 0..3 {
                    let s = p.max[i] - p.min[i];
                    assert!(s >= MIN_PIECE || s >= a.max[i] - a.min[i] - 1e-3);
                }
            }
        }
    }

    /// The blocky ball's volume is near the sphere's, for small and big blasts.
    #[test]
    fn ball_volume_is_near_a_sphere() {
        for r in [0.4, 1.0, 2.5, 6.0] {
            let v: f32 = ball(Vec3::new(1.0, 2.0, 3.0), r).iter().map(volume).sum();
            let sphere = 4.0 / 3.0 * std::f32::consts::PI * r * r * r;
            assert!(
                (v / sphere - 1.0).abs() < 0.1,
                "radius {r}: {v} vs {sphere}"
            );
        }
    }

    /// Faces that touch connect; edges, corners and a gap do not.
    #[test]
    fn contacts() {
        let a = bx([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let c = contact(&a, &bx([0.0, 1.0, 0.0], [1.0, 2.0, 1.0])).unwrap();
        assert!(c.vertical && (c.area - 1.0).abs() < 1e-5);
        assert!(
            !contact(&a, &bx([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]))
                .unwrap()
                .vertical
        );
        assert!(contact(&a, &bx([1.0, 1.0, 0.0], [2.0, 2.0, 1.0])).is_none());
        assert!(contact(&a, &bx([0.98, 0.0, 0.0], [2.0, 1.0, 0.03])).is_none());
        assert!(contact(&a, &bx([1.01, 0.0, 0.0], [2.0, 1.0, 1.0])).is_none());
    }

    /// A slab on four pillars stands; without its pillars it is one falling group; with collapse 0 nothing
    /// falls.
    #[test]
    fn slab_on_pillars() {
        let mut boxes = vec![bx([-5.0, -1.0, -5.0], [5.0, 0.0, 5.0])];
        for (x, z) in [(-3.0, -3.0), (2.0, -3.0), (-3.0, 2.0), (2.0, 2.0)] {
            boxes.push(bx([x, 0.0, z], [x + 1.0, 3.0, z + 1.0]));
        }
        boxes.push(bx([-3.0, 3.0, -3.0], [3.0, 3.3, 3.0]));
        let anchor: Vec<bool> = (0..boxes.len()).map(|i| i == 0).collect();
        assert!(falling(&boxes, &anchor, 1, &[]).is_empty());
        let cut: Vec<Aabb> = boxes
            .iter()
            .enumerate()
            .filter(|(i, _)| !(1..=4).contains(i))
            .map(|(_, b)| *b)
            .collect();
        let groups = falling(&cut, &[true, false], 1, &[]);
        assert_eq!(groups, vec![vec![1]]);
        assert!(falling(&cut, &[true, false], 0, &[]).is_empty());
    }

    /// A bridge between two towers hangs on one when the other is gone; with collapse 2 it breaks off.
    #[test]
    fn bridge_hangs_on_one_tower() {
        let ground = bx([-30.0, -1.0, -10.0], [30.0, 0.0, 10.0]);
        let tower = |x: f32| bx([x, 0.0, -4.0], [x + 8.0, 30.0, 4.0]);
        let bridge = bx([-4.0, 20.0, -1.0], [4.0, 20.3, 1.0]);
        let rail = bx([-4.0, 20.3, 0.9], [4.0, 21.3, 1.0]);
        let both = [ground, tower(-12.0), tower(4.0), bridge, rail];
        let anchor = [true, false, false, false, false];
        let rim = [tower(4.0)];
        assert!(falling(&both, &anchor, 2, &rim).is_empty());
        let one = [ground, tower(-12.0), bridge, rail];
        let anchor = [true, false, false, false];
        assert!(falling(&one, &anchor, 1, &rim).is_empty());
        let mut broke = falling(&one, &anchor, 2, &rim);
        broke.iter_mut().for_each(|g| g.sort_unstable());
        assert_eq!(broke, vec![vec![2, 3]]);
    }

    /// The grid finds every box that touches another, each once.
    #[test]
    fn grid_finds_neighbours() {
        let mut r = R(5);
        let boxes: Vec<Aabb> = (0..300).map(|_| r.b()).collect();
        let mut grid = Grid::new(&boxes);
        let mut near = Vec::new();
        for (i, a) in boxes.iter().enumerate() {
            grid.near(a, &mut near);
            let mut sorted = near.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), near.len());
            for (j, b) in boxes.iter().enumerate() {
                if contact(a, b).is_some() {
                    assert!(near.contains(&(j as u32)), "{i} misses {j}");
                }
            }
        }
    }
}
