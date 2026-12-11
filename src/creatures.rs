//! What the hunting creatures are: a `Species` (dog by default; the player can turn them into wolves, cats,
//! rats, spiders, bears, lizards, robots or birds by voice) gives the body built from boxes (`Shape`: body,
//! head, snout, ears, legs in pairs, splayed for spiders and lizards, tail), the natural colours, and the hit
//! box. `build` spawns the parts as children of a creature (facing local -z, feet at 0, about a dog's size);
//! the legs carry `Leg` for the gait.

use bevy::prelude::*;

/// A kind of creature.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Species {
    #[default]
    Dog,
    Wolf,
    Cat,
    Rat,
    Spider,
    Bear,
    Lizard,
    Robot,
    Bird,
}

/// A leg: its gait phase (pairs and sides alternate) and its resting rotation (splayed legs).
#[derive(Component)]
pub(crate) struct Leg {
    pub(crate) phase: f32,
    pub(crate) base: Quat,
}

/// The body plan: overall scale; body size and height of its center; head size and center; snout and ears
/// (zero: none); leg pairs, leg size, sideways offset, splay (radians, outward); tail size and pitch (negative:
/// raised); metal (shiny); extra eye pairs.
struct Shape {
    scale: f32,
    body: Vec3,
    body_y: f32,
    head: Vec3,
    head_at: Vec3,
    snout: Vec3,
    ears: Vec3,
    pairs: u32,
    leg: Vec3,
    leg_x: f32,
    splay: f32,
    tail: Vec3,
    tail_pitch: f32,
    metal: bool,
    eye_rows: u32,
}

const DOG_FURS: [(f32, f32, f32); 7] = [
    (0.22, 0.16, 0.11),
    (0.06, 0.06, 0.06),
    (0.42, 0.42, 0.42),
    (0.62, 0.5, 0.32),
    (0.8, 0.78, 0.72),
    (0.45, 0.22, 0.1),
    (0.3, 0.27, 0.24),
];

impl Species {
    pub(crate) const ALL: [Species; 9] = [
        Species::Dog,
        Species::Wolf,
        Species::Cat,
        Species::Rat,
        Species::Spider,
        Species::Bear,
        Species::Lizard,
        Species::Robot,
        Species::Bird,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Species::Dog => "dog",
            Species::Wolf => "wolf",
            Species::Cat => "cat",
            Species::Rat => "rat",
            Species::Spider => "spider",
            Species::Bear => "bear",
            Species::Lizard => "lizard",
            Species::Robot => "robot",
            Species::Bird => "bird",
        }
    }

    pub(crate) fn plural(self) -> &'static str {
        match self {
            Species::Dog => "dogs",
            Species::Wolf => "wolves",
            Species::Cat => "cats",
            Species::Rat => "rats",
            Species::Spider => "spiders",
            Species::Bear => "bears",
            Species::Lizard => "lizards",
            Species::Robot => "robots",
            Species::Bird => "birds",
        }
    }

    /// The species a word names (singular, plural or a near word).
    pub(crate) fn from_word(w: &str) -> Option<Species> {
        let w = w.to_lowercase();
        if let Some(s) = Species::ALL
            .iter()
            .find(|s| s.name() == w || s.plural() == w)
        {
            return Some(*s);
        }
        Some(match w.as_str() {
            "puppy" | "puppies" | "hound" | "hounds" | "doggy" | "doggies" => Species::Dog,
            "kitten" | "kittens" | "kitty" | "tiger" | "tigers" | "lion" | "lions" => Species::Cat,
            "mouse" | "mice" => Species::Rat,
            "tarantula" | "tarantulas" => Species::Spider,
            "dinosaur" | "dinosaurs" | "dragon" | "dragons" | "crocodile" | "crocodiles" => {
                Species::Lizard
            }
            "robo" | "machine" | "machines" | "drone" | "drones" | "android" => Species::Robot,
            "chicken" | "chickens" | "crow" | "crows" | "raven" | "ravens" => Species::Bird,
            _ => return None,
        })
    }

    /// Natural colours (each creature picks one and varies it a little).
    pub(crate) fn palette(self) -> &'static [(f32, f32, f32)] {
        match self {
            Species::Dog | Species::Cat => &DOG_FURS,
            Species::Wolf => &[(0.42, 0.42, 0.42), (0.3, 0.28, 0.26), (0.55, 0.5, 0.45)],
            Species::Rat => &[(0.3, 0.27, 0.24), (0.42, 0.42, 0.42), (0.2, 0.16, 0.12)],
            Species::Spider => &[(0.06, 0.05, 0.05), (0.25, 0.12, 0.05), (0.12, 0.1, 0.08)],
            Species::Bear => &[(0.28, 0.17, 0.08), (0.12, 0.09, 0.07), (0.45, 0.3, 0.15)],
            Species::Lizard => &[(0.25, 0.45, 0.15), (0.4, 0.42, 0.2), (0.2, 0.3, 0.18)],
            Species::Robot => &[(0.55, 0.58, 0.62), (0.3, 0.32, 0.35), (0.6, 0.5, 0.3)],
            Species::Bird => &[(0.08, 0.08, 0.1), (0.85, 0.82, 0.75), (0.5, 0.35, 0.2)],
        }
    }

    fn shape(self) -> Shape {
        let base = Shape {
            scale: 1.0,
            body: Vec3::new(0.3, 0.3, 0.8),
            body_y: 0.55,
            head: Vec3::new(0.22, 0.24, 0.26),
            head_at: Vec3::new(0.0, 0.78, -0.42),
            snout: Vec3::new(0.12, 0.1, 0.16),
            ears: Vec3::new(0.05, 0.1, 0.04),
            pairs: 2,
            leg: Vec3::new(0.08, 0.4, 0.08),
            leg_x: 0.1,
            splay: 0.0,
            tail: Vec3::new(0.05, 0.05, 0.3),
            tail_pitch: -0.6,
            metal: false,
            eye_rows: 1,
        };
        match self {
            Species::Dog => base,
            Species::Wolf => Shape {
                scale: 1.15,
                body: Vec3::new(0.34, 0.34, 0.95),
                body_y: 0.66,
                head: Vec3::new(0.25, 0.26, 0.3),
                head_at: Vec3::new(0.0, 0.9, -0.52),
                snout: Vec3::new(0.13, 0.11, 0.2),
                ears: Vec3::new(0.06, 0.14, 0.04),
                leg: Vec3::new(0.09, 0.5, 0.09),
                leg_x: 0.11,
                tail: Vec3::new(0.09, 0.09, 0.42),
                tail_pitch: 0.4,
                ..base
            },
            Species::Cat => Shape {
                scale: 0.8,
                body: Vec3::new(0.22, 0.24, 0.6),
                body_y: 0.45,
                head: Vec3::new(0.2, 0.18, 0.18),
                head_at: Vec3::new(0.0, 0.62, -0.36),
                snout: Vec3::new(0.07, 0.05, 0.04),
                ears: Vec3::new(0.06, 0.09, 0.03),
                leg: Vec3::new(0.06, 0.34, 0.06),
                leg_x: 0.07,
                tail: Vec3::new(0.04, 0.04, 0.5),
                tail_pitch: -1.1,
                ..base
            },
            Species::Rat => Shape {
                body: Vec3::new(0.16, 0.14, 0.42),
                body_y: 0.17,
                head: Vec3::new(0.12, 0.11, 0.14),
                head_at: Vec3::new(0.0, 0.2, -0.26),
                snout: Vec3::new(0.06, 0.05, 0.08),
                ears: Vec3::new(0.07, 0.07, 0.02),
                leg: Vec3::new(0.04, 0.12, 0.04),
                leg_x: 0.06,
                tail: Vec3::new(0.02, 0.02, 0.55),
                tail_pitch: 0.15,
                ..base
            },
            Species::Spider => Shape {
                body: Vec3::new(0.5, 0.32, 0.6),
                body_y: 0.48,
                head: Vec3::new(0.3, 0.22, 0.26),
                head_at: Vec3::new(0.0, 0.45, -0.4),
                snout: Vec3::ZERO,
                ears: Vec3::ZERO,
                pairs: 4,
                leg: Vec3::new(0.05, 0.75, 0.05),
                leg_x: 0.22,
                splay: 1.0,
                tail: Vec3::ZERO,
                eye_rows: 2,
                ..base
            },
            Species::Bear => Shape {
                scale: 1.2,
                body: Vec3::new(0.6, 0.6, 1.1),
                body_y: 0.82,
                head: Vec3::new(0.38, 0.36, 0.36),
                head_at: Vec3::new(0.0, 1.08, -0.64),
                snout: Vec3::new(0.18, 0.14, 0.16),
                ears: Vec3::new(0.1, 0.1, 0.06),
                leg: Vec3::new(0.18, 0.56, 0.18),
                leg_x: 0.2,
                tail: Vec3::new(0.1, 0.1, 0.1),
                tail_pitch: 0.0,
                ..base
            },
            Species::Lizard => Shape {
                body: Vec3::new(0.28, 0.16, 0.9),
                body_y: 0.24,
                head: Vec3::new(0.2, 0.12, 0.28),
                head_at: Vec3::new(0.0, 0.26, -0.58),
                snout: Vec3::ZERO,
                ears: Vec3::ZERO,
                leg: Vec3::new(0.06, 0.22, 0.06),
                leg_x: 0.18,
                splay: 0.9,
                tail: Vec3::new(0.1, 0.08, 0.8),
                tail_pitch: 0.1,
                ..base
            },
            Species::Robot => Shape {
                body: Vec3::new(0.4, 0.36, 0.7),
                body_y: 0.64,
                head: Vec3::new(0.28, 0.24, 0.28),
                head_at: Vec3::new(0.0, 0.96, -0.3),
                snout: Vec3::ZERO,
                ears: Vec3::new(0.03, 0.25, 0.03),
                leg: Vec3::new(0.1, 0.46, 0.1),
                leg_x: 0.14,
                tail: Vec3::ZERO,
                metal: true,
                ..base
            },
            Species::Bird => Shape {
                scale: 0.9,
                body: Vec3::new(0.3, 0.32, 0.45),
                body_y: 0.55,
                head: Vec3::new(0.18, 0.18, 0.18),
                head_at: Vec3::new(0.0, 0.84, -0.25),
                snout: Vec3::new(0.06, 0.05, 0.12),
                ears: Vec3::ZERO,
                pairs: 1,
                leg: Vec3::new(0.04, 0.38, 0.04),
                leg_x: 0.08,
                tail: Vec3::new(0.22, 0.04, 0.25),
                tail_pitch: -0.3,
                ..base
            },
        }
    }

    /// How much bigger than a dog this species is.
    pub(crate) fn scale(self) -> f32 {
        self.shape().scale
    }

    /// The hit box at scale 1: half width and height.
    pub(crate) fn hitbox(self) -> (f32, f32) {
        let s = self.shape();
        let top = (s.head_at.y + s.head.y / 2.0).max(s.body_y + s.body.y / 2.0);
        ((s.body.x.max(s.body.z * 0.5) * 0.8).max(0.15), top)
    }

    /// Shiny metal instead of fur.
    pub(crate) fn metal(self) -> bool {
        self.shape().metal
    }
}

/// Spawns the body of `species` as children: `fur` for body, head, ears and tail, `dark` for snout and legs,
/// `eyes` for the glowing eyes.
pub(crate) fn build(
    c: &mut ChildSpawnerCommands,
    cube: &Handle<Mesh>,
    species: Species,
    fur: &Handle<StandardMaterial>,
    dark: &Handle<StandardMaterial>,
    eyes: &Handle<StandardMaterial>,
) {
    let s = species.shape();
    let part = |at: Vec3, size: Vec3, rot: Quat, mat: &Handle<StandardMaterial>| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at)
                .with_rotation(rot)
                .with_scale(size),
        )
    };
    let none = Quat::IDENTITY;
    c.spawn(part(Vec3::Y * s.body_y, s.body, none, fur));
    c.spawn(part(s.head_at, s.head, none, fur));
    let front = s.head_at.z - s.head.z / 2.0;
    if s.snout != Vec3::ZERO {
        c.spawn(part(
            Vec3::new(
                0.0,
                s.head_at.y - s.head.y * 0.25,
                front - s.snout.z / 2.0 + 0.01,
            ),
            s.snout,
            none,
            dark,
        ));
    }
    let eye = Vec3::new(0.045, 0.03, 0.01) * (s.head.x / 0.22);
    for row in 0..s.eye_rows {
        for side in [-1.0, 1.0] {
            let x = side * s.head.x * (0.28 - 0.12 * row as f32);
            let y = s.head_at.y + s.head.y * (0.2 - 0.25 * row as f32);
            c.spawn(part(Vec3::new(x, y, front - 0.006), eye, none, eyes));
        }
    }
    if s.ears != Vec3::ZERO {
        for side in [-1.0, 1.0] {
            c.spawn(part(
                Vec3::new(
                    side * s.head.x * 0.32,
                    s.head_at.y + s.head.y / 2.0 + s.ears.y / 2.0 - 0.01,
                    s.head_at.z + s.head.z * 0.1,
                ),
                s.ears,
                none,
                fur,
            ));
        }
    }
    if s.tail != Vec3::ZERO {
        c.spawn(part(
            Vec3::new(
                0.0,
                s.body_y + s.body.y * 0.3,
                s.body.z / 2.0 + s.tail.z * 0.4,
            ),
            s.tail,
            Quat::from_rotation_x(s.tail_pitch),
            fur,
        ));
    }
    // Legs in pairs along the body, feet on the ground; splayed legs lean outward.
    for i in 0..s.pairs {
        let z = if s.pairs == 1 {
            0.0
        } else {
            s.body.z * 0.75 * (i as f32 / (s.pairs - 1) as f32 - 0.5)
        };
        for (side, left) in [(-1.0f32, true), (1.0, false)] {
            let base = Quat::from_rotation_z(-side * s.splay);
            let half = s.leg.y / 2.0;
            let at = Vec3::new(
                side * (s.leg_x + s.splay.sin() * half),
                s.splay.cos() * half,
                z,
            );
            let phase = if (i % 2 == 0) == left {
                0.0
            } else {
                std::f32::consts::PI
            };
            c.spawn((part(at, s.leg, base, dark), Leg { phase, base }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every species is named by its words and stands on the ground with a hit box that covers it.
    #[test]
    fn species_are_named_and_built() {
        for s in Species::ALL {
            assert_eq!(Species::from_word(s.name()), Some(s));
            assert_eq!(Species::from_word(s.plural()), Some(s));
            let sh = s.shape();
            // The body sits on the legs (no floating, no sinking far into the ground).
            let leg_top = sh.splay.cos() * sh.leg.y;
            let belly = sh.body_y - sh.body.y / 2.0;
            assert!(
                belly > -0.01 && belly < leg_top + 0.05,
                "{s:?} belly {belly} legs {leg_top}"
            );
            let (half, height) = s.hitbox();
            assert!(half > 0.1 && height >= sh.body_y, "{s:?}");
            assert!(!s.palette().is_empty());
        }
        assert_eq!(Species::from_word("Dragons"), Some(Species::Lizard));
        assert_eq!(Species::from_word("table"), None);
    }
}
