//! What the creatures are, as data. A creature `Kind` (name, `Body`, size from nano 0.05 to colossal 30, share
//! in the spawn mix, its own factors for speed, bite, health, sight, smartness and pack size, the pitch of its
//! voice, its sides: enemy, neutral, friend or a mix, `targets::Sides`) is one entry of `Tuning::kinds`;
//! several kinds live in the world at once (`dogs`).
//! A `Body` is parametric: it starts from a base preset (`Species`: the nine old ones and snake, centipede,
//! ant, crab, scorpion, dragon, dinosaur, horse, giraffe, elephant, humanoid, ghost, worm, frog) and every
//! number of it (`BodyField`: legs 0-16, their length, thickness and splay, the body's length, width and
//! height, segments, heads, head size, neck, snout, ears, horns, tail, wings, eyes, spikes, arms, upright,
//! metal, glow, hover) and its three colours can be changed afterwards. What the fields do not say (the
//! proportions of a head, where it sits, how thick a tail is) comes from the preset's private `Shape`, so a
//! body with its preset's numbers looks exactly as that preset was designed.
//! `Body::parts` lays the body out as boxes (facing local -z, the lowest foot or body corner at 0, in meters
//! at size 1): a chain of segments that rest on the belly line, legs in pairs along it (an odd count adds a
//! middle leg at the rear; none: a crawler on its belly), heads fanned side by side on their necks, tail,
//! spikes, arms held forward, two wings. Upright leans the chain up about the hip: the hind legs stand, the
//! others hang, the head stays level. `Body::extent` measures the boxes for the hit box and the bite reach;
//! `build` spawns them as children of a creature (lifted by the hover height), legs with `Leg` for the gait,
//! wings with `Wing` (they flap) and the tail with `Tail` (it sways).
//! `pick` chooses the kind of a new pack by share, `kind_for` the kind of a creature whose kind was removed,
//! `find` the kind a spoken name means.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use crate::game::Form;
use crate::level::Rng;
use crate::targets::{Side, Sides};

/// A base preset of a body.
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
    Snake,
    Centipede,
    Ant,
    Crab,
    Scorpion,
    Dragon,
    Dinosaur,
    Horse,
    Giraffe,
    Elephant,
    Humanoid,
    Ghost,
    Worm,
    Frog,
}

/// A leg: its gait phase (pairs and sides alternate) and its resting rotation (splayed legs).
#[derive(Component)]
pub(crate) struct Leg {
    pub(crate) phase: f32,
    pub(crate) base: Quat,
}

/// A wing: its side (-1 left, 1 right), where it is hinged, half its length and the lean of the body it
/// sits on; `hovers`: it keeps flapping while the creature stands; `flap`: how fast it beats (1 as
/// designed, 0 held still).
#[derive(Component)]
pub(crate) struct Wing {
    side: f32,
    root: Vec3,
    half: f32,
    tilt: Quat,
    pub(crate) hovers: bool,
    pub(crate) flap: f32,
}

impl Wing {
    /// Where the wing is at this phase of its flap: place and rotation.
    pub(crate) fn pose(&self, phase: f32) -> (Vec3, Quat) {
        let rot =
            self.tilt * Quat::from_rotation_z(self.side * (WING_REST + WING_SWING * phase.sin()));
        (self.root + rot * (Vec3::X * (self.side * self.half)), rot)
    }
}

/// A tail: where it is hinged, the way from there to its center, and its resting rotation.
#[derive(Component)]
pub(crate) struct Tail {
    root: Vec3,
    arm: Vec3,
    base: Quat,
}

impl Tail {
    /// Where the tail is at this phase of its sway: place and rotation.
    pub(crate) fn pose(&self, phase: f32) -> (Vec3, Quat) {
        let sway = Quat::from_rotation_y(phase.sin() * TAIL_SWAY);
        (self.root + sway * self.arm, sway * self.base)
    }
}

/// How far a resting wing is raised and how far it swings (radians).
const WING_REST: f32 = 0.25;
const WING_SWING: f32 = 0.6;
/// How far a tail sways to each side (radians).
const TAIL_SWAY: f32 = 0.25;
/// Each further head turns this much outward (radians).
const HEAD_FAN: f32 = 0.3;
/// How far arms point down from straight forward (radians).
const ARM_DROP: f32 = 0.35;
/// The distance between two segments of a chain, as a share of a segment's length (they overlap a little).
const SEGMENT_PITCH: f32 = 0.92;
/// Where the eye pairs sit on the face, as shares of the head's width and height from its center.
const EYE_SPOTS: [Vec2; 4] = [
    Vec2::new(0.28, 0.2),
    Vec2::new(0.16, -0.05),
    Vec2::new(0.1, 0.38),
    Vec2::new(0.4, 0.36),
];
/// The second eye pair of a head with a snout sits beside it.
const EYE_BY_SNOUT: Vec2 = Vec2::new(0.4, 0.0);
/// The designed dog's reach in front of its feet (its snout's tip) and its height, at size 1: what the bite
/// range and the bite height of `dogs` were measured for.
pub(crate) const DOG_REACH: f32 = 0.7;
pub(crate) const DOG_TALL: f32 = 0.9;
/// At most this many kinds at once.
pub(crate) const MAX_KINDS: usize = 12;
/// The sizes a kind can have: nano to colossal.
pub(crate) const SIZE: (f32, f32) = (0.05, 30.0);

/// The proportions of a preset, in meters before `unit`: how much bigger than its numbers it is (the old
/// species scale); body size and height of its center; head size and center; snout and ears (zero: none);
/// leg pairs, leg size, sideways offset, splay (radians, outward); tail size and pitch (negative: raised);
/// metal (shiny); eye pairs; how much a chain of segments thins toward the rear (negative: thickens); how
/// steeply a neck rises (radians).
#[derive(Clone, Copy)]
struct Shape {
    unit: f32,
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
    taper: f32,
    neck_up: f32,
}

impl Shape {
    /// Puts the body on its legs (their tops `sink` of their height inside it) and the head at its front:
    /// `up` head heights above the body's center line, `out` head lengths of it before the body's front
    /// (0.5: its center on the front face). The legs sit just inside the body's sides.
    fn standing(mut self, sink: f32, up: f32, out: f32) -> Shape {
        let top = self.splay.cos() * self.leg.y;
        self.body_y = top * (1.0 - sink) + self.body.y / 2.0;
        self.head_at = Vec3::new(
            0.0,
            self.body_y + self.head.y * up,
            -(self.body.z / 2.0 + self.head.z * (out - 0.5)),
        );
        self.leg_x = (self.body.x / 2.0 - self.leg.x / 2.0 - 0.01).max(0.0);
        self
    }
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
    pub(crate) const ALL: [Species; 23] = [
        Species::Dog,
        Species::Wolf,
        Species::Cat,
        Species::Rat,
        Species::Spider,
        Species::Bear,
        Species::Lizard,
        Species::Robot,
        Species::Bird,
        Species::Snake,
        Species::Centipede,
        Species::Ant,
        Species::Crab,
        Species::Scorpion,
        Species::Dragon,
        Species::Dinosaur,
        Species::Horse,
        Species::Giraffe,
        Species::Elephant,
        Species::Humanoid,
        Species::Ghost,
        Species::Worm,
        Species::Frog,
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
            Species::Snake => "snake",
            Species::Centipede => "centipede",
            Species::Ant => "ant",
            Species::Crab => "crab",
            Species::Scorpion => "scorpion",
            Species::Dragon => "dragon",
            Species::Dinosaur => "dinosaur",
            Species::Horse => "horse",
            Species::Giraffe => "giraffe",
            Species::Elephant => "elephant",
            Species::Humanoid => "humanoid",
            Species::Ghost => "ghost",
            Species::Worm => "worm",
            Species::Frog => "frog",
        }
    }

    /// Crawls up and down walls (`dogs::climb_up`): spiders, ants, centipedes and lizards.
    pub(crate) fn climbs(self) -> bool {
        matches!(
            self,
            Species::Spider | Species::Ant | Species::Centipede | Species::Lizard
        )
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
            Species::Snake => "snakes",
            Species::Centipede => "centipedes",
            Species::Ant => "ants",
            Species::Crab => "crabs",
            Species::Scorpion => "scorpions",
            Species::Dragon => "dragons",
            Species::Dinosaur => "dinosaurs",
            Species::Horse => "horses",
            Species::Giraffe => "giraffes",
            Species::Elephant => "elephants",
            Species::Humanoid => "humanoids",
            Species::Ghost => "ghosts",
            Species::Worm => "worms",
            Species::Frog => "frogs",
        }
    }

    /// The preset a word names (singular, plural or a near word).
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
            "crocodile" | "crocodiles" | "gecko" | "geckos" => Species::Lizard,
            "robo" | "machine" | "machines" | "drone" | "drones" | "android" => Species::Robot,
            "chicken" | "chickens" | "crow" | "crows" | "raven" | "ravens" => Species::Bird,
            "serpent" | "serpents" | "python" | "pythons" | "cobra" | "cobras" | "viper"
            | "vipers" | "anaconda" | "anacondas" => Species::Snake,
            "millipede" | "millipedes" => Species::Centipede,
            "bug" | "bugs" | "insect" | "insects" | "beetle" | "beetles" | "cockroach"
            | "cockroaches" => Species::Ant,
            "lobster" | "lobsters" => Species::Crab,
            "wyvern" | "wyverns" | "drake" | "drakes" => Species::Dragon,
            "dino" | "dinos" | "raptor" | "raptors" | "trex" | "tyrannosaurus" => Species::Dinosaur,
            "pony" | "ponies" | "stallion" | "stallions" | "donkey" | "donkeys" | "zebra"
            | "zebras" | "deer" => Species::Horse,
            "mammoth" | "mammoths" => Species::Elephant,
            "zombie" | "zombies" | "troll" | "trolls" | "ogre" | "ogres" | "golem" | "golems"
            | "alien" | "aliens" | "goblin" | "goblins" | "orc" | "orcs" | "skeleton"
            | "skeletons" => Species::Humanoid,
            "spirit" | "spirits" | "phantom" | "phantoms" | "wraith" | "wraiths" | "specter"
            | "specters" | "spectre" | "spectres" => Species::Ghost,
            "maggot" | "maggots" | "larva" | "larvae" | "caterpillar" | "caterpillars" | "slug"
            | "slugs" => Species::Worm,
            "toad" | "toads" => Species::Frog,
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
            Species::Snake => &[(0.22, 0.4, 0.14), (0.45, 0.36, 0.16), (0.14, 0.14, 0.1)],
            Species::Centipede => &[(0.45, 0.16, 0.06), (0.2, 0.1, 0.06), (0.55, 0.3, 0.1)],
            Species::Ant => &[(0.07, 0.06, 0.06), (0.4, 0.12, 0.06), (0.2, 0.12, 0.08)],
            Species::Crab => &[(0.8, 0.3, 0.14), (0.6, 0.18, 0.12), (0.75, 0.5, 0.3)],
            Species::Scorpion => &[(0.5, 0.38, 0.2), (0.1, 0.09, 0.08), (0.4, 0.24, 0.1)],
            Species::Dragon => &[(0.6, 0.12, 0.08), (0.14, 0.4, 0.16), (0.12, 0.12, 0.14)],
            Species::Dinosaur => &[(0.3, 0.42, 0.2), (0.45, 0.36, 0.22), (0.26, 0.3, 0.26)],
            Species::Horse => &[
                (0.36, 0.2, 0.1),
                (0.1, 0.08, 0.07),
                (0.8, 0.78, 0.74),
                (0.5, 0.48, 0.46),
            ],
            Species::Giraffe => &[(0.78, 0.6, 0.28), (0.7, 0.5, 0.22)],
            Species::Elephant => &[(0.45, 0.44, 0.44), (0.36, 0.34, 0.33), (0.52, 0.48, 0.44)],
            Species::Humanoid => &[
                (0.62, 0.48, 0.38),
                (0.36, 0.44, 0.3),
                (0.4, 0.4, 0.44),
                (0.3, 0.2, 0.14),
            ],
            Species::Ghost => &[(0.85, 0.9, 0.95), (0.7, 0.85, 0.95), (0.9, 0.9, 0.82)],
            Species::Worm => &[(0.75, 0.5, 0.45), (0.5, 0.36, 0.26), (0.7, 0.62, 0.5)],
            Species::Frog => &[(0.2, 0.5, 0.14), (0.4, 0.48, 0.16), (0.3, 0.34, 0.14)],
        }
    }

    fn shape(self) -> Shape {
        let base = Shape {
            unit: 1.0,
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
            taper: 0.25,
            neck_up: 0.9,
        };
        // A plan without a snout, ears or a tail, for the new presets to start from.
        let bare = Shape {
            snout: Vec3::ZERO,
            ears: Vec3::ZERO,
            tail: Vec3::ZERO,
            tail_pitch: 0.0,
            ..base
        };
        match self {
            Species::Dog => base,
            Species::Wolf => Shape {
                unit: 1.15,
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
                unit: 0.8,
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
                unit: 1.2,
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
                unit: 0.9,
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
            Species::Snake => Shape {
                body: Vec3::new(0.14, 0.12, 0.3),
                head: Vec3::new(0.16, 0.1, 0.2),
                leg: Vec3::new(0.03, 0.12, 0.03),
                splay: 0.9,
                tail: Vec3::new(0.05, 0.05, 0.3),
                taper: 0.5,
                ..bare
            }
            .standing(0.0, 0.1, 0.9),
            Species::Centipede => Shape {
                body: Vec3::new(0.2, 0.1, 0.22),
                head: Vec3::new(0.2, 0.1, 0.14),
                pairs: 8,
                leg: Vec3::new(0.025, 0.2, 0.025),
                splay: 0.95,
                taper: 0.15,
                ..bare
            }
            .standing(0.2, 0.0, 0.9),
            Species::Ant => Shape {
                body: Vec3::new(0.2, 0.18, 0.24),
                head: Vec3::new(0.17, 0.15, 0.15),
                pairs: 3,
                leg: Vec3::new(0.025, 0.34, 0.025),
                splay: 0.75,
                taper: -0.35,
                ..bare
            }
            .standing(0.15, 0.1, 0.9),
            Species::Crab => Shape {
                body: Vec3::new(0.6, 0.2, 0.4),
                head: Vec3::new(0.24, 0.1, 0.1),
                pairs: 4,
                leg: Vec3::new(0.04, 0.42, 0.04),
                splay: 1.05,
                ..bare
            }
            .standing(0.1, 0.3, 0.8),
            Species::Scorpion => Shape {
                body: Vec3::new(0.3, 0.14, 0.28),
                head: Vec3::new(0.22, 0.1, 0.14),
                pairs: 4,
                leg: Vec3::new(0.03, 0.3, 0.03),
                splay: 1.0,
                tail: Vec3::new(0.07, 0.07, 0.7),
                tail_pitch: -1.2,
                taper: 0.3,
                ..bare
            }
            .standing(0.1, 0.0, 0.9),
            Species::Dragon => Shape {
                body: Vec3::new(0.55, 0.5, 1.5),
                head: Vec3::new(0.3, 0.26, 0.42),
                snout: Vec3::new(0.2, 0.14, 0.3),
                leg: Vec3::new(0.16, 0.6, 0.16),
                splay: 0.25,
                tail: Vec3::new(0.16, 0.14, 1.5),
                tail_pitch: -0.05,
                neck_up: 0.75,
                ..bare
            }
            .standing(0.0, 0.9, 0.6),
            Species::Dinosaur => Shape {
                body: Vec3::new(0.45, 0.55, 1.5),
                head: Vec3::new(0.32, 0.34, 0.5),
                snout: Vec3::new(0.26, 0.2, 0.25),
                pairs: 1,
                leg: Vec3::new(0.2, 0.95, 0.2),
                tail: Vec3::new(0.22, 0.24, 1.4),
                tail_pitch: -0.15,
                neck_up: 0.6,
                ..bare
            }
            .standing(0.0, 0.7, 0.6),
            Species::Horse => Shape {
                body: Vec3::new(0.42, 0.48, 1.3),
                head: Vec3::new(0.2, 0.24, 0.42),
                snout: Vec3::new(0.15, 0.14, 0.16),
                ears: Vec3::new(0.05, 0.12, 0.03),
                leg: Vec3::new(0.1, 0.95, 0.1),
                tail: Vec3::new(0.08, 0.08, 0.7),
                tail_pitch: 1.1,
                neck_up: 1.0,
                ..bare
            }
            .standing(0.0, 0.8, 0.5),
            Species::Giraffe => Shape {
                body: Vec3::new(0.45, 0.55, 1.2),
                head: Vec3::new(0.2, 0.22, 0.4),
                snout: Vec3::new(0.14, 0.12, 0.12),
                ears: Vec3::new(0.05, 0.1, 0.03),
                leg: Vec3::new(0.1, 1.7, 0.1),
                tail: Vec3::new(0.05, 0.05, 0.7),
                tail_pitch: 1.2,
                neck_up: 1.3,
                ..bare
            }
            .standing(0.0, 0.8, 0.5),
            Species::Elephant => Shape {
                body: Vec3::new(1.0, 1.0, 1.7),
                head: Vec3::new(0.7, 0.75, 0.6),
                snout: Vec3::new(0.2, 0.2, 0.9),
                ears: Vec3::new(0.3, 0.5, 0.06),
                leg: Vec3::new(0.3, 0.95, 0.3),
                tail: Vec3::new(0.06, 0.06, 0.6),
                tail_pitch: 1.3,
                ..bare
            }
            .standing(0.0, 0.5, 0.7),
            Species::Humanoid => Shape {
                body: Vec3::new(0.44, 0.24, 0.7),
                head: Vec3::new(0.24, 0.26, 0.24),
                pairs: 1,
                leg: Vec3::new(0.15, 0.9, 0.15),
                ..bare
            }
            .standing(0.0, 0.9, 0.6),
            Species::Ghost => Shape {
                body: Vec3::new(0.45, 0.3, 0.4),
                head: Vec3::new(0.3, 0.3, 0.28),
                pairs: 1,
                taper: 0.55,
                ..bare
            }
            .standing(0.0, 0.9, 0.6),
            Species::Worm => Shape {
                body: Vec3::new(0.18, 0.16, 0.22),
                head: Vec3::new(0.17, 0.15, 0.14),
                leg: Vec3::new(0.03, 0.12, 0.03),
                splay: 0.9,
                ..bare
            }
            .standing(0.0, 0.0, 0.9),
            Species::Frog => Shape {
                body: Vec3::new(0.36, 0.22, 0.4),
                head: Vec3::new(0.36, 0.18, 0.22),
                leg: Vec3::new(0.07, 0.3, 0.07),
                splay: 0.8,
                ..bare
            }
            .standing(0.25, 0.3, 0.8),
        }
    }

    /// What the preset has beyond its `Shape`: body fields that differ from a plain four-legged plan.
    fn extras(self) -> &'static [(BodyField, f32)] {
        use BodyField as F;
        match self {
            // Cold-blooded: the crawlers, the reptiles and the frog, the robot and the ghost.
            Species::Spider | Species::Lizard | Species::Robot => &[(F::Cold, 1.0)],
            Species::Snake => &[(F::Legs, 0.0), (F::Segments, 6.0), (F::Cold, 1.0)],
            Species::Centipede => &[
                (F::Segments, 8.0),
                (F::Horns, 2.0),
                (F::HornLength, 0.16),
                (F::Cold, 1.0),
            ],
            Species::Ant => &[
                (F::Segments, 3.0),
                (F::Horns, 2.0),
                (F::HornLength, 0.18),
                (F::Cold, 1.0),
            ],
            Species::Crab => &[(F::Arms, 1.0), (F::EyeSize, 1.6), (F::Cold, 1.0)],
            Species::Scorpion => &[(F::Segments, 3.0), (F::Arms, 1.0), (F::Cold, 1.0)],
            Species::Dragon => &[
                (F::NeckLength, 0.7),
                (F::Horns, 2.0),
                (F::HornLength, 0.3),
                (F::Wings, 3.4),
                (F::Spikes, 6.0),
            ],
            Species::Dinosaur => &[(F::Upright, 0.45), (F::NeckLength, 0.25), (F::Arms, 1.0)],
            Species::Horse => &[(F::NeckLength, 0.55)],
            Species::Giraffe => &[(F::NeckLength, 2.0), (F::Horns, 2.0), (F::HornLength, 0.12)],
            Species::Humanoid => &[(F::Upright, 1.0), (F::Arms, 1.0)],
            Species::Ghost => &[
                (F::Legs, 0.0),
                (F::Segments, 3.0),
                (F::Upright, 1.0),
                (F::Arms, 1.0),
                (F::EyeSize, 1.8),
                (F::Glow, 0.8),
                (F::Hover, 1.0),
                (F::Cold, 1.0),
            ],
            Species::Worm => &[
                (F::Legs, 0.0),
                (F::Segments, 7.0),
                (F::EyePairs, 0.0),
                (F::Cold, 1.0),
            ],
            Species::Frog => &[(F::EyeSize, 2.2), (F::Cold, 1.0)],
            // Birds have wings now: they fly (`dogs::fly`).
            Species::Bird => &[(F::Wings, 0.9)],
            _ => &[],
        }
    }
}

/// What a number of a body or a kind is: its name in the game document, words for the watch, what it does
/// (for the AI agent), how it reads, its range, and the value as designed (a body's own design comes from
/// its preset instead).
pub(crate) struct FieldDef {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
    pub(crate) meaning: &'static str,
    pub(crate) form: Form,
    pub(crate) lo: f32,
    pub(crate) hi: f32,
    pub(crate) default: f32,
}

const fn def(
    id: &'static str,
    label: &'static str,
    meaning: &'static str,
    form: Form,
    range: (f32, f32),
    default: f32,
) -> FieldDef {
    FieldDef {
        id,
        label,
        meaning,
        form,
        lo: range.0,
        hi: range.1,
        default,
    }
}

/// A number of a `Body` (declared in the order of `BODY_FIELDS`, which is its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyField {
    Legs,
    LegLength,
    LegThickness,
    Splay,
    BodyLength,
    BodyWidth,
    BodyHeight,
    Segments,
    Heads,
    HeadSize,
    NeckLength,
    Snout,
    Ears,
    Horns,
    HornLength,
    TailLength,
    TailPitch,
    Wings,
    WingFlap,
    EyePairs,
    EyeSize,
    Spikes,
    Arms,
    Upright,
    Metal,
    Glow,
    Hover,
    Cold,
}

/// The body's numbers; lengths in meters at size 1.
const BODY_FIELDS: [FieldDef; BodyField::COUNT] = [
    def(
        "legs",
        "the number of legs",
        "legs, in pairs along the body (odd: one more at the rear; 0: crawls on its belly)",
        Form::Whole,
        (0.0, 16.0),
        0.0,
    ),
    def(
        "leg_length",
        "the leg length",
        "length of a leg, m",
        Form::Number,
        (0.02, 4.0),
        0.0,
    ),
    def(
        "leg_thickness",
        "the leg thickness",
        "thickness of a leg, m",
        Form::Number,
        (0.01, 1.5),
        0.0,
    ),
    def(
        "splay",
        "the leg splay",
        "how far the legs lean outward, radians (0 straight down, 1 like a spider)",
        Form::Number,
        (0.0, 1.4),
        0.0,
    ),
    def(
        "body_length",
        "the body length",
        "length of one body segment, m",
        Form::Number,
        (0.05, 4.0),
        0.0,
    ),
    def(
        "body_width",
        "the body width",
        "width of the body, m (fat or thin)",
        Form::Number,
        (0.03, 3.0),
        0.0,
    ),
    def(
        "body_height",
        "the body height",
        "height of the body itself, m",
        Form::Number,
        (0.03, 3.0),
        0.0,
    ),
    def(
        "segments",
        "the number of body segments",
        "body segments in a chain, like an ant (3) or a centipede (8); legs spread over them",
        Form::Whole,
        (1.0, 8.0),
        0.0,
    ),
    def(
        "heads",
        "the number of heads",
        "heads, fanned side by side",
        Form::Whole,
        (1.0, 5.0),
        0.0,
    ),
    def(
        "head_size",
        "the head size",
        "size of the head against the preset's",
        Form::Factor,
        (0.2, 4.0),
        0.0,
    ),
    def(
        "neck_length",
        "the neck length",
        "length of the neck, m (0 = none)",
        Form::Number,
        (0.0, 4.0),
        0.0,
    ),
    def(
        "snout",
        "the snout length",
        "length of the snout, beak or trunk, m (0 = none)",
        Form::Number,
        (0.0, 2.0),
        0.0,
    ),
    def(
        "ears",
        "the ear height",
        "height of the ears, m (0 = none)",
        Form::Number,
        (0.0, 1.5),
        0.0,
    ),
    def(
        "horns",
        "the number of horns",
        "horns or antennae on each head",
        Form::Whole,
        (0.0, 6.0),
        0.0,
    ),
    def(
        "horn_length",
        "the horn length",
        "length of a horn, m",
        Form::Number,
        (0.02, 2.0),
        0.0,
    ),
    def(
        "tail_length",
        "the tail length",
        "length of the tail, m (0 = none)",
        Form::Number,
        (0.0, 4.0),
        0.0,
    ),
    def(
        "tail_pitch",
        "the tail pitch",
        "how the tail is held, radians (1 raised, 0 level, -1 hanging)",
        Form::Number,
        (-1.5, 1.5),
        0.0,
    ),
    def(
        "wings",
        "the wing span",
        "span of the two wings, m (0 = none); they flap while it moves",
        Form::Number,
        (0.0, 10.0),
        0.0,
    ),
    def(
        "wing_flap",
        "the wing beat",
        "how fast the wings flap (0 = held still, 3 = a blur)",
        Form::Factor,
        (0.0, 3.0),
        1.0,
    ),
    def(
        "eye_pairs",
        "the number of eye pairs",
        "pairs of eyes on each head (0 = blind looking)",
        Form::Whole,
        (0.0, 4.0),
        0.0,
    ),
    def(
        "eye_size",
        "the eye size",
        "size of the eyes",
        Form::Factor,
        (0.2, 5.0),
        0.0,
    ),
    def(
        "spikes",
        "the number of spikes",
        "spikes along the back",
        Form::Whole,
        (0.0, 12.0),
        0.0,
    ),
    def(
        "arms",
        "the number of arm pairs",
        "pairs of arms or claws held forward",
        Form::Whole,
        (0.0, 3.0),
        0.0,
    ),
    def(
        "upright",
        "the upright stance",
        "how upright it walks (0 on all legs, 0.5 like a dinosaur, 1 like a person)",
        Form::Number,
        (0.0, 1.0),
        0.0,
    ),
    def(
        "metal",
        "the metal skin",
        "shiny metal instead of fur",
        Form::Switch,
        (0.0, 1.0),
        0.0,
    ),
    def(
        "glow",
        "the glow",
        "how much the body shines in its colour in the dark",
        Form::Number,
        (0.0, 1.0),
        0.0,
    ),
    def(
        "hover",
        "the hover height",
        "how high the body floats above the ground it walks, m (0 = walks)",
        Form::Number,
        (0.0, 12.0),
        0.0,
    ),
    def(
        "cold",
        "the cold blood",
        "cold-blooded: gives off no heat, so the optic's heat vision does not show it",
        Form::Switch,
        (0.0, 1.0),
        0.0,
    ),
];

impl BodyField {
    pub(crate) const COUNT: usize = 28;
    pub(crate) const ALL: [BodyField; BodyField::COUNT] = [
        BodyField::Legs,
        BodyField::LegLength,
        BodyField::LegThickness,
        BodyField::Splay,
        BodyField::BodyLength,
        BodyField::BodyWidth,
        BodyField::BodyHeight,
        BodyField::Segments,
        BodyField::Heads,
        BodyField::HeadSize,
        BodyField::NeckLength,
        BodyField::Snout,
        BodyField::Ears,
        BodyField::Horns,
        BodyField::HornLength,
        BodyField::TailLength,
        BodyField::TailPitch,
        BodyField::Wings,
        BodyField::WingFlap,
        BodyField::EyePairs,
        BodyField::EyeSize,
        BodyField::Spikes,
        BodyField::Arms,
        BodyField::Upright,
        BodyField::Metal,
        BodyField::Glow,
        BodyField::Hover,
        BodyField::Cold,
    ];

    /// Its name, words, meaning, form and range.
    pub(crate) fn def(self) -> &'static FieldDef {
        &BODY_FIELDS[self as usize]
    }
}

/// A value kept in a field's range: whole for a count, 0 or 1 for a switch; None when it is no number.
fn kept(d: &FieldDef, v: f32) -> Option<f32> {
    if !v.is_finite() {
        return None;
    }
    let v = v.clamp(d.lo, d.hi);
    Some(match d.form {
        Form::Whole => v.round(),
        Form::Switch => f32::from(u8::from(v > 0.5)),
        _ => v,
    })
}

/// A parametric body: the preset it started from, one value per `BodyField`, and its colours (None: the
/// preset's natural palette; legs, snout and horns dark; the eye colour of its side: green, yellow, red).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Body {
    pub(crate) base: Species,
    values: [f32; BodyField::COUNT],
    /// The body's colour.
    pub(crate) color: Option<Color>,
    /// The colour of legs, arms, snout, horns, spikes and wings.
    pub(crate) second: Option<Color>,
    /// The eyes' colour (of a hostile creature).
    pub(crate) eyes: Option<Color>,
}

/// What a part of a body is painted with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Paint {
    Body,
    Second,
    Eyes,
}

/// What a part of a body is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Piece {
    Segment,
    Head,
    Neck,
    Snout,
    Eye,
    Ear,
    Horn,
    Spike,
    Arm,
    /// A leg with its gait phase.
    Leg(f32),
    /// A wing of this side (-1 left, 1 right).
    Wing(f32),
    Tail,
}

/// One box of a body: center, size, rotation, paint, and what it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub(crate) at: Vec3,
    pub(crate) size: Vec3,
    pub(crate) rot: Quat,
    pub(crate) paint: Paint,
    pub(crate) piece: Piece,
}

impl Part {
    /// How far the box reaches along an axis: lowest and highest.
    pub(crate) fn span(&self, axis: Vec3) -> (f32, f32) {
        let c = self.at.dot(axis);
        let r: f32 = [Vec3::X, Vec3::Y, Vec3::Z]
            .iter()
            .zip(self.size.to_array())
            .map(|(e, s)| (self.rot * *e).dot(axis).abs() * s / 2.0)
            .sum();
        (c - r, c + r)
    }
}

/// What the boxes of a body measure at size 1: the hit box's half width, the top of body and heads, how
/// far its head, snout or arms reach in front of its feet, and how far any part (legs, wings, tail too) is
/// from its middle on the ground plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Extent {
    pub(crate) half: f32,
    pub(crate) top: f32,
    pub(crate) reach: f32,
    pub(crate) span: f32,
}

impl Extent {
    /// How big the body is at a size against a designed dog of size 1 (1): the mean of how tall and how long
    /// it is, so a rat of size 1 is a fraction, a bear more than one.
    pub(crate) fn bulk(&self, scale: f32) -> f32 {
        (self.top.max(0.0) / DOG_TALL * self.reach.max(0.0) / DOG_REACH).sqrt() * scale
    }
}

impl Body {
    /// The body of a preset as designed.
    pub(crate) fn preset(base: Species) -> Body {
        use BodyField as F;
        let s = base.shape();
        let u = s.unit;
        let mut body = Body {
            base,
            values: [0.0; BodyField::COUNT],
            color: None,
            second: None,
            eyes: None,
        };
        for (f, v) in [
            (F::Legs, (s.pairs * 2) as f32),
            (F::LegLength, s.leg.y * u),
            (F::LegThickness, s.leg.x * u),
            (F::Splay, s.splay),
            (F::BodyLength, s.body.z * u),
            (F::BodyWidth, s.body.x * u),
            (F::BodyHeight, s.body.y * u),
            (F::Segments, 1.0),
            (F::Heads, 1.0),
            (F::HeadSize, 1.0),
            (F::Snout, s.snout.z * u),
            (F::Ears, s.ears.y * u),
            (F::HornLength, s.head.x * u * 0.8),
            (F::TailLength, s.tail.z * u),
            (F::TailPitch, -s.tail_pitch),
            (F::WingFlap, 1.0),
            (F::EyePairs, s.eye_rows as f32),
            (F::EyeSize, 1.0),
            (F::Metal, f32::from(u8::from(s.metal))),
        ] {
            body.set(f, v);
        }
        for (f, v) in base.extras() {
            body.set(*f, *v);
        }
        body
    }

    /// A number of the body (a switch as 0 or 1).
    pub(crate) fn get(&self, f: BodyField) -> f32 {
        self.values[f as usize]
    }

    /// Sets a number of the body, kept in its range.
    pub(crate) fn set(&mut self, f: BodyField, v: f32) {
        if let Some(v) = kept(f.def(), v) {
            self.values[f as usize] = v;
        }
    }

    /// Shiny metal instead of fur.
    pub(crate) fn metal(&self) -> bool {
        self.get(BodyField::Metal) > 0.5
    }

    /// Cold blood: no heat to see (`scope`).
    pub(crate) fn cold(&self) -> bool {
        self.get(BodyField::Cold) > 0.5
    }

    /// The boxes of the body: facing -z, the lowest foot or body corner at height 0, in meters at size 1
    /// (the hover height is not in them).
    pub(crate) fn parts(&self) -> Vec<Part> {
        use BodyField as F;
        let s = self.base.shape();
        let u = s.unit;
        let g = |f: F| self.get(f);
        let n = (g(F::Segments) as usize).max(1);
        let (len, width, height) = (g(F::BodyLength), g(F::BodyWidth), g(F::BodyHeight));
        let legs = g(F::Legs) as usize;
        let (leg_len, leg_t, splay) = (g(F::LegLength), g(F::LegThickness), g(F::Splay));
        let hs = g(F::HeadSize);
        let up = g(F::Upright);
        // The preset's small overlaps grow with the head.
        let e = u * hs;
        let level = Quat::IDENTITY;

        // The chain of segments along z, the front one first; all rest on the belly line.
        let pitch = if n > 1 { len * SEGMENT_PITCH } else { len };
        let total = len + pitch * (n - 1) as f32;
        let (front, rear) = (-total / 2.0, total / 2.0);
        let girth = |i: usize| {
            if n == 1 {
                1.0
            } else {
                let joint = if i % 2 == 1 { 0.84 } else { 1.0 };
                joint * (1.0 - s.taper * i as f32 / (n - 1) as f32)
            }
        };
        let segment_at = |z: f32| (((z - front) / pitch).max(0.0) as usize).min(n - 1);
        // The belly sits on the legs as the preset's does (a spider's hangs between them); none: on the ground.
        let leg_top = if legs > 0 { splay.cos() * leg_len } else { 0.0 };
        let belly = leg_top * (s.body_y - s.body.y / 2.0) / (s.splay.cos() * s.leg.y);
        let body_y = belly + height / 2.0;

        // Upright: the chain leans up about the hip, the place of the hind legs, which slides to the rear end:
        // with the lean, and as far as it takes to keep the rear end off the ground while the hind feet stand.
        let slots = legs / 2 + legs % 2;
        let pairs = legs / 2;
        let angle = up * FRAC_PI_2;
        let spread = total * (0.75 + 0.25 * up);
        let hip = match slots {
            0 => total * (0.375 + 0.125 * up),
            1 => total * 0.5 * up,
            _ => spread / 2.0,
        };
        let hip = if up > 0.0 && slots > 0 {
            let behind = (leg_top * (1.0 - angle.cos()) + belly * angle.cos()) / angle.sin();
            hip.max(rear - behind)
        } else {
            hip
        };
        let slot_z = |i: usize| {
            if slots > 1 {
                (hip + spread / 2.0) * (i as f32 / (slots - 1) as f32) - spread / 2.0
            } else {
                hip
            }
        };
        let pivot = Vec3::new(0.0, body_y, hip);
        let tilt = Quat::from_rotation_x(angle);
        let lean = |p: Vec3| {
            if up > 0.0 {
                pivot + tilt * (p - pivot)
            } else {
                p
            }
        };

        let mut out: Vec<Part> = Vec::new();
        for i in 0..n {
            let f = girth(i);
            let z = front + len / 2.0 + pitch * i as f32;
            out.push(Part {
                at: lean(Vec3::new(0.0, belly + height * f / 2.0, z)),
                size: Vec3::new(width * f, height * f, len),
                rot: tilt,
                paint: Paint::Body,
                piece: Piece::Segment,
            });
        }

        // Heads: where the preset's head sits against the body's front top, level whatever the lean; an
        // upright body carries them on top.
        let hd = s.head * e;
        let sunk = Vec2::new(
            (s.head_at.y - s.head.y / 2.0) - (s.body_y + s.body.y / 2.0),
            s.head_at.z + s.head.z / 2.0 + s.body.z / 2.0,
        ) * e;
        let anchor = lean(Vec3::new(0.0, body_y + height / 2.0 * (1.0 - up), front));
        let neck = g(F::NeckLength);
        let slope = s.neck_up + (FRAC_PI_2 - s.neck_up) * up;
        let heads = (g(F::Heads) as usize).max(1);
        let (snout, ears) = (g(F::Snout), g(F::Ears));
        let (horns, horn_len) = (g(F::Horns) as usize, g(F::HornLength));
        let eye = Vec3::new(0.045, 0.03, 0.01) * (hd.x / 0.22) * g(F::EyeSize);
        let face = -hd.z / 2.0;
        for j in 0..heads {
            let k = j as f32 - (heads - 1) as f32 / 2.0;
            let yaw = Quat::from_rotation_y(-k * HEAD_FAN);
            let dir = yaw * Vec3::new(0.0, slope.sin(), -slope.cos());
            let apart = if neck > 0.0 { 0.5 } else { 1.08 };
            let seat = anchor
                + Vec3::new(
                    k * hd.x * apart,
                    sunk.x * (1.0 - up) + hd.y / 2.0,
                    (sunk.y - hd.z / 2.0) * (1.0 - up),
                );
            let center = seat + dir * neck;
            if neck > 0.0 {
                let thick = hd.x.min(hd.y) * 0.55;
                out.push(Part {
                    at: seat + dir * (neck / 2.0),
                    size: Vec3::new(thick, thick, neck + thick),
                    rot: yaw * Quat::from_rotation_x(slope),
                    paint: Paint::Body,
                    piece: Piece::Neck,
                });
            }
            let mut add = |local: Vec3, size: Vec3, rot: Quat, paint: Paint, piece: Piece| {
                out.push(Part {
                    at: center + yaw * local,
                    size,
                    rot: yaw * rot,
                    paint,
                    piece,
                });
            };
            add(Vec3::ZERO, hd, level, Paint::Body, Piece::Head);
            if snout > 0.0 {
                let cross = if s.snout.z > 0.0 {
                    Vec2::new(s.snout.x, s.snout.y) * e
                } else {
                    Vec2::new(hd.x * 0.5, hd.y * 0.4)
                };
                add(
                    Vec3::new(0.0, -hd.y * 0.25, face - snout / 2.0 + 0.01 * e),
                    cross.extend(snout),
                    level,
                    Paint::Second,
                    Piece::Snout,
                );
            }
            for (row, spot) in EYE_SPOTS.iter().enumerate().take(g(F::EyePairs) as usize) {
                let spot = if row == 1 && snout > 0.0 {
                    EYE_BY_SNOUT
                } else {
                    *spot
                };
                for side in [-1.0, 1.0] {
                    add(
                        Vec3::new(side * hd.x * spot.x, hd.y * spot.y, face - 0.006 * e),
                        eye,
                        level,
                        Paint::Eyes,
                        Piece::Eye,
                    );
                }
            }
            if ears > 0.0 {
                let cross = if s.ears.y > 0.0 {
                    Vec2::new(s.ears.x, s.ears.z) * e
                } else {
                    Vec2::new(hd.x * 0.22, hd.z * 0.14)
                };
                for side in [-1.0, 1.0] {
                    add(
                        Vec3::new(
                            side * hd.x * 0.32,
                            hd.y / 2.0 + ears / 2.0 - 0.01 * e,
                            hd.z * 0.1,
                        ),
                        Vec3::new(cross.x, ears, cross.y),
                        level,
                        Paint::Body,
                        Piece::Ear,
                    );
                }
            }
            // Horns across the top of the head, leaning forward and outward.
            for h in 0..horns {
                let x = if horns > 1 {
                    (h as f32 / (horns - 1) as f32 - 0.5) * 2.0
                } else {
                    0.0
                };
                let thick = hd.x * 0.13;
                let rot = Quat::from_rotation_z(-x * 0.55) * Quat::from_rotation_x(-0.3);
                let root = Vec3::new(x * hd.x * 0.36, hd.y / 2.0 - thick * 0.3, -hd.z * 0.22);
                add(
                    root + rot * (Vec3::Y * (horn_len / 2.0)),
                    Vec3::new(thick, horn_len, thick),
                    rot,
                    Paint::Second,
                    Piece::Horn,
                );
            }
        }

        // Spikes along the back.
        let spikes = g(F::Spikes) as usize;
        for j in 0..spikes {
            let z = front + total * (0.08 + 0.84 * (j as f32 + 0.5) / spikes as f32);
            let f = girth(segment_at(z));
            let tall = height * 0.45 + 0.03;
            let thick = (width * 0.14).max(0.015);
            let long = (total * 0.5 / spikes as f32).clamp(thick, thick * 3.0);
            out.push(Part {
                at: lean(Vec3::new(0.0, belly + height * f + tall * 0.4, z)),
                size: Vec3::new(thick, tall, long),
                rot: tilt,
                paint: Paint::Second,
                piece: Piece::Spike,
            });
        }

        // The tail at the rear, held at its pitch whatever the lean.
        let tail = g(F::TailLength);
        if tail > 0.0 {
            let f = girth(n - 1);
            let cross = if s.tail.z > 0.0 {
                Vec2::new(s.tail.x, s.tail.y) * u
            } else {
                Vec2::new(width, height) * 0.18
            };
            let cross = cross.min(Vec2::new(width, height) * (f * 0.9));
            let root = lean(Vec3::new(0.0, belly + height * f * 0.8, rear));
            out.push(Part {
                at: root + Vec3::Z * (tail * 0.4),
                size: cross.extend(tail),
                rot: Quat::from_rotation_x(-g(F::TailPitch)),
                paint: Paint::Body,
                piece: Piece::Tail,
            });
        }

        // Legs in pairs along the chain, hanging from the body's center line: splayed ones lean outward; an
        // odd count has a middle leg at the rear. Level, their feet are on the ground; upright, the hind
        // ones are.
        let half = leg_len / 2.0;
        let leg_x = s.leg_x * u * (width / (s.body.x * u));
        let mut feet = f32::MAX;
        for i in 0..slots {
            let z = slot_z(i);
            let f = girth(segment_at(z));
            let middle = i >= pairs;
            for (side, left) in [(-1.0f32, true), (1.0, false)] {
                if middle && !left {
                    continue;
                }
                let (side, out_by) = if middle { (0.0, 0.0) } else { (side, splay) };
                let hang = lean(Vec3::new(side * leg_x * f, body_y, z));
                let top = if up > 0.0 {
                    hang.y - (body_y - leg_top) * angle.cos()
                } else {
                    leg_top
                };
                // A middle leg stands straight, as high as the splayed ones reach.
                let (long, drop) = if middle {
                    (leg_top, leg_top / 2.0)
                } else {
                    (leg_len, out_by.cos() * half)
                };
                feet = feet.min(top - drop * 2.0);
                let phase = if (i % 2 == 0) == left { 0.0 } else { PI };
                out.push(Part {
                    at: Vec3::new(hang.x + side * out_by.sin() * half, top - drop, hang.z),
                    size: Vec3::new(leg_t, long, leg_t),
                    rot: Quat::from_rotation_z(-side * out_by),
                    paint: Paint::Second,
                    piece: Piece::Leg(phase),
                });
            }
        }

        // Arms at the sides of the front, held forward and a little down whatever the lean.
        let arms = g(F::Arms) as usize;
        let arm_len = (leg_len * 0.75).max(len * 0.45);
        let arm_t = leg_t * 0.85;
        let hold = Quat::from_rotation_x(-ARM_DROP);
        for j in 0..arms {
            let z = front + len * (0.18 + 0.26 * j as f32);
            for side in [-1.0, 1.0] {
                let shoulder = lean(Vec3::new(
                    side * (width / 2.0 + arm_t * 0.4),
                    belly + height * 0.62,
                    z,
                ));
                out.push(Part {
                    at: shoulder + hold * (Vec3::NEG_Z * (arm_len / 2.0 - arm_t / 2.0)),
                    size: Vec3::new(arm_t, arm_t, arm_len),
                    rot: hold,
                    paint: Paint::Second,
                    piece: Piece::Arm,
                });
            }
        }

        // Two flat wings on the back, a little raised.
        let span = g(F::Wings);
        if span > 0.0 {
            let long = span / 2.0;
            let chord = (len * 0.7).min(span * 0.5).max(0.04);
            let thick = (height * 0.08).max(0.012);
            for side in [-1.0, 1.0] {
                let root = lean(Vec3::new(
                    side * width * 0.3,
                    belly + height * 0.95,
                    front + len * 0.45,
                ));
                let rot = tilt * Quat::from_rotation_z(side * WING_REST);
                out.push(Part {
                    at: root + rot * (Vec3::X * (side * long / 2.0)),
                    size: Vec3::new(long, thick, chord),
                    rot,
                    paint: Paint::Second,
                    piece: Piece::Wing(side),
                });
            }
        }

        // On the ground: the lowest foot or body corner is at 0. An upright body stands over the creature's
        // place (its hip there), not behind it.
        let low = out
            .iter()
            .filter(|p| p.piece == Piece::Segment)
            .map(|p| p.span(Vec3::Y).0)
            .fold(feet, f32::min);
        let low = if low.is_finite() { low } else { 0.0 };
        let back = hip * up;
        for p in &mut out {
            p.at.y -= low;
            p.at.z -= back;
        }
        out
    }

    /// What the body measures at size 1 (without the hover height).
    pub(crate) fn extent(&self) -> Extent {
        let (mut wide, mut long, mut top, mut reach) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut span = 0.0f32;
        for p in self.parts() {
            for axis in [Vec3::X, Vec3::Z] {
                let (lo, hi) = p.span(axis);
                span = span.max(hi).max(-lo);
            }
            if p.piece == Piece::Segment {
                let (x, z) = (p.span(Vec3::X), p.span(Vec3::Z));
                wide = wide.max(x.1 - x.0);
                long = long.max(z.1.max(-z.0));
            }
            if matches!(p.piece, Piece::Segment | Piece::Head) {
                top = top.max(p.span(Vec3::Y).1);
            }
            if matches!(
                p.piece,
                Piece::Segment | Piece::Head | Piece::Snout | Piece::Arm
            ) {
                reach = reach.max(-p.span(Vec3::Z).0);
            }
        }
        Extent {
            half: (wide.max(long) * 0.8).max(0.15),
            top,
            reach,
            span,
        }
    }

    /// The hit box of the body at a scale: half width, and its bottom and top above the ground it walks.
    pub(crate) fn hitbox(&self, scale: f32) -> (f32, f32, f32) {
        let e = self.extent();
        let hover = self.get(BodyField::Hover);
        (e.half * scale, hover, hover + e.top * scale)
    }
}

/// The materials of a body's parts.
pub(crate) struct Paints<'a> {
    pub(crate) body: &'a Handle<StandardMaterial>,
    pub(crate) second: &'a Handle<StandardMaterial>,
    pub(crate) eyes: &'a Handle<StandardMaterial>,
}

/// Spawns the boxes of a body as children, `lift` above the creature's feet (its hover height in the
/// creature's own scale); legs, wings and the tail carry what moves them.
pub(crate) fn build(
    c: &mut ChildSpawnerCommands,
    cube: &Handle<Mesh>,
    body: &Body,
    lift: f32,
    paints: &Paints,
) {
    let hovers = body.get(BodyField::Hover) > 0.0;
    for p in body.parts() {
        if p.size.min_element() <= 0.0 {
            continue;
        }
        let at = p.at + Vec3::Y * lift;
        let material = match p.paint {
            Paint::Body => paints.body,
            Paint::Second => paints.second,
            Paint::Eyes => paints.eyes,
        };
        let mut part = c.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at)
                .with_rotation(p.rot)
                .with_scale(p.size),
        ));
        match p.piece {
            Piece::Leg(phase) => {
                part.insert(Leg { phase, base: p.rot });
            }
            Piece::Wing(side) => {
                let half = p.size.x / 2.0;
                part.insert(Wing {
                    side,
                    root: at - p.rot * (Vec3::X * (side * half)),
                    half,
                    tilt: p.rot * Quat::from_rotation_z(-side * WING_REST),
                    hovers,
                    flap: body.get(BodyField::WingFlap),
                });
            }
            Piece::Tail => {
                let arm = Vec3::Z * (p.size.z * 0.4);
                part.insert(Tail {
                    root: at - arm,
                    arm,
                    base: p.rot,
                });
            }
            _ => {}
        }
    }
}

/// A number of a `Kind` (declared in the order of `KIND_FIELDS`, which is its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KindField {
    Size,
    Share,
    Speed,
    Bite,
    Health,
    Sight,
    Smart,
    Pack,
    Voice,
}

/// A kind's own numbers; the factors multiply the settings of all creatures.
const KIND_FIELDS: [FieldDef; KindField::COUNT] = [
    def(
        "size",
        "the size",
        "size of this kind (0.05 nano, 0.3 tiny, 2 giant, 8 colossal, 30 the largest)",
        Form::Factor,
        SIZE,
        1.0,
    ),
    def(
        "share",
        "the share",
        "weight of this kind among the packs that come (0 = never comes by itself)",
        Form::Number,
        (0.0, 10.0),
        1.0,
    ),
    def(
        "speed",
        "the speed",
        "how fast this kind runs",
        Form::Factor,
        (0.1, 5.0),
        1.0,
    ),
    def(
        "bite",
        "the bite strength",
        "damage of this kind's bite (0 = harmless)",
        Form::Factor,
        (0.0, 10.0),
        1.0,
    ),
    def(
        "health",
        "the health",
        "how many hits this kind takes",
        Form::Factor,
        (0.1, 20.0),
        1.0,
    ),
    def(
        "sight",
        "the sight",
        "how far this kind sees",
        Form::Factor,
        (0.2, 4.0),
        1.0,
    ),
    def(
        "smartness",
        "the smartness",
        "how well this kind finds paths",
        Form::Factor,
        (0.0, 3.0),
        1.0,
    ),
    def(
        "pack_size",
        "the pack size",
        "creatures per pack of this kind",
        Form::Factor,
        (0.2, 4.0),
        1.0,
    ),
    def(
        "voice",
        "the voice pitch",
        "pitch of its sounds (0 = by its size; else 0.3 deep to 3 high)",
        Form::Number,
        (0.0, 3.0),
        0.0,
    ),
];

impl KindField {
    pub(crate) const COUNT: usize = 9;
    pub(crate) const ALL: [KindField; KindField::COUNT] = [
        KindField::Size,
        KindField::Share,
        KindField::Speed,
        KindField::Bite,
        KindField::Health,
        KindField::Sight,
        KindField::Smart,
        KindField::Pack,
        KindField::Voice,
    ];

    /// Its name, words, meaning, form, range and designed value.
    pub(crate) fn def(self) -> &'static FieldDef {
        &KIND_FIELDS[self as usize]
    }
}

/// A kind of creature: its name as spoken (unique, lower case: "dog", "giant spider", "shredder"), its body,
/// its size (times each creature's own size and the size setting), its share in the spawn mix (0: never
/// comes by itself, still there for pets), its factors on top of the settings (speed, bite, health, sight,
/// smartness, pack size), the pitch of its voice (0: by its size) and its sides (as designed enemies; each pack
/// rolls one side, read live).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kind {
    pub(crate) name: String,
    pub(crate) body: Body,
    pub(crate) size: f32,
    pub(crate) share: f32,
    pub(crate) speed: f32,
    pub(crate) bite: f32,
    pub(crate) health: f32,
    pub(crate) sight: f32,
    pub(crate) smart: f32,
    pub(crate) pack: f32,
    pub(crate) voice: f32,
    pub(crate) sides: Sides,
}

impl Kind {
    /// A kind of this name with a preset's body, as designed.
    pub(crate) fn named(name: &str, base: Species) -> Kind {
        Kind {
            name: name.to_string(),
            body: Body::preset(base),
            size: 1.0,
            share: 1.0,
            speed: 1.0,
            bite: 1.0,
            health: 1.0,
            sight: 1.0,
            smart: 1.0,
            pack: 1.0,
            voice: 0.0,
            sides: Sides::ENEMY,
        }
    }

    /// The kind a preset is by itself, under the preset's name.
    pub(crate) fn preset(base: Species) -> Kind {
        Kind::named(base.name(), base)
    }

    /// A number of the kind.
    pub(crate) fn get(&self, f: KindField) -> f32 {
        match f {
            KindField::Size => self.size,
            KindField::Share => self.share,
            KindField::Speed => self.speed,
            KindField::Bite => self.bite,
            KindField::Health => self.health,
            KindField::Sight => self.sight,
            KindField::Smart => self.smart,
            KindField::Pack => self.pack,
            KindField::Voice => self.voice,
        }
    }

    /// Sets a number of the kind, kept in its range.
    pub(crate) fn set(&mut self, f: KindField, v: f32) {
        let Some(v) = kept(f.def(), v) else {
            return;
        };
        *match f {
            KindField::Size => &mut self.size,
            KindField::Share => &mut self.share,
            KindField::Speed => &mut self.speed,
            KindField::Bite => &mut self.bite,
            KindField::Health => &mut self.health,
            KindField::Sight => &mut self.sight,
            KindField::Smart => &mut self.smart,
            KindField::Pack => &mut self.pack,
            KindField::Voice => &mut self.voice,
        } = v;
    }

    /// The name for several of them ("giant spiders", "wolves").
    pub(crate) fn plural(&self) -> String {
        plural(&self.name)
    }

    /// The pitch of its voice: the chosen one, else by how tall it stands (m): a dog's is 1, a giant's deep,
    /// a small one's high.
    pub(crate) fn pitch(&self, tall: f32) -> f32 {
        if self.voice > 0.0 {
            self.voice
        } else {
            (tall.max(0.01) / DOG_TALL).powf(-0.4).clamp(0.35, 2.5)
        }
    }
}

/// A name as a kind carries it: lower case letters, digits and single spaces, at most 40 characters; None
/// when nothing is left.
pub(crate) fn clean_name(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let name: String = words.join(" ").chars().take(40).collect();
    let name = name.trim_end().to_string();
    (!name.is_empty()).then_some(name)
}

/// Syllables of a made-up creature name: starts, vowels, ends.
const NAME_START: [&str; 18] = [
    "kr", "v", "z", "th", "sk", "gr", "m", "b", "dr", "sh", "x", "l", "n", "gl", "sn", "qu", "br",
    "fl",
];
const NAME_VOWEL: [&str; 8] = ["a", "o", "u", "i", "e", "ai", "oo", "y"];
const NAME_END: [&str; 10] = ["k", "x", "th", "rr", "n", "sh", "g", "l", "m", "z"];

/// Sizes of a kind nobody designed, with their weights: mostly about a dog's, sometimes nano or colossal.
const WILD_SIZES: [(f32, f32, f32); 9] = [
    (0.08, 0.12, 0.07),
    (0.25, 0.32, 0.13),
    (0.5, 0.7, 0.15),
    (0.8, 1.3, 0.27),
    (1.4, 1.7, 0.12),
    (1.8, 2.4, 0.11),
    (2.8, 3.5, 0.08),
    (4.0, 5.5, 0.04),
    (7.0, 10.0, 0.03),
];

/// A made-up creature name of two or three syllables ("vorrak", "skith"), never a preset's word or a
/// name in `taken`.
pub(crate) fn wild_name(rng: &mut Rng, taken: &[Kind]) -> String {
    loop {
        let mut name = String::new();
        let syllables = 1 + rng.below(2);
        for _ in 0..syllables {
            name.push_str(NAME_START[rng.below(NAME_START.len() as u32) as usize]);
            name.push_str(NAME_VOWEL[rng.below(NAME_VOWEL.len() as u32) as usize]);
        }
        name.push_str(NAME_END[rng.below(NAME_END.len() as u32) as usize]);
        if name.len() >= 4
            && Species::from_word(&name).is_none()
            && taken.iter().all(|k| k.name != name && k.plural() != name)
        {
            return name;
        }
    }
}

/// A kind nobody designed (`wild`): a random preset with its body numbers varied and now and then more legs,
/// heads, horns, wings, eyes, spikes, arms, an upright stance, metal, a glow or hovering; its own colours or
/// the preset's; a size from nano to colossal (mostly near a dog's, `WILD_SIZES`); a made-up name; an enemy
/// most of the time, else neutral or a friend; its own speed, bite, health, sight, smartness and pack size.
pub(crate) fn random_kind(rng: &mut Rng, taken: &[Kind]) -> Kind {
    use BodyField as F;
    let base = Species::ALL[rng.below(Species::ALL.len() as u32) as usize];
    let mut kind = Kind::named(&wild_name(rng, taken), base);
    let body = &mut kind.body;
    // Every length and proportion varied.
    for f in [
        F::LegLength,
        F::LegThickness,
        F::BodyLength,
        F::BodyWidth,
        F::BodyHeight,
        F::HeadSize,
        F::NeckLength,
        F::Snout,
        F::Ears,
        F::TailLength,
        F::EyeSize,
    ] {
        body.set(f, body.get(f) * rng.range(0.6, 1.6));
    }
    if rng.chance(0.25) {
        body.set(F::Legs, (rng.below(9) * 2) as f32);
    }
    if rng.chance(0.2) {
        body.set(F::Segments, (1 + rng.below(5)) as f32);
    }
    if rng.chance(0.12) {
        body.set(F::Heads, (2 + rng.below(2)) as f32);
    }
    if rng.chance(0.25) {
        body.set(F::Horns, (1 + rng.below(4)) as f32);
        body.set(F::HornLength, rng.range(0.1, 0.5));
    }
    if rng.chance(0.15) {
        body.set(F::Wings, rng.range(1.0, 3.5));
    }
    if rng.chance(0.2) {
        body.set(F::EyePairs, (1 + rng.below(4)) as f32);
    }
    if rng.chance(0.2) {
        body.set(F::Spikes, (2 + rng.below(9)) as f32);
    }
    if rng.chance(0.1) {
        body.set(F::Arms, (1 + rng.below(2)) as f32);
    }
    if rng.chance(0.1) {
        body.set(F::Upright, 1.0);
    }
    if rng.chance(0.1) {
        body.set(F::Metal, 1.0);
    }
    if rng.chance(0.15) {
        body.set(F::Glow, rng.range(0.3, 1.0));
    }
    if rng.chance(0.07) {
        body.set(F::Hover, rng.range(0.5, 3.0));
    }
    let hue = rng.range(0.0, 360.0);
    if rng.chance(0.6) {
        body.color = Some(Color::hsl(hue, rng.range(0.3, 0.9), rng.range(0.25, 0.6)));
    }
    if rng.chance(0.4) {
        body.second = Some(Color::hsl(
            (hue + rng.range(90.0, 270.0)) % 360.0,
            rng.range(0.3, 0.9),
            rng.range(0.15, 0.5),
        ));
    }
    // Eyes show the side (green, yellow, red); the roll for a colour of their own stays, so the draws
    // after it make the same kinds as before.
    if rng.chance(0.5) {
        let _ = rng.range(0.0, 360.0);
    }
    let total: f32 = WILD_SIZES.iter().map(|s| s.2).sum();
    let mut roll = rng.unit() * total;
    for &(lo, hi, w) in &WILD_SIZES {
        kind.size = rng.range(lo, hi);
        if roll < w {
            break;
        }
        roll -= w;
    }
    kind.speed = rng.range(0.7, 1.4);
    kind.bite = rng.range(0.6, 1.6);
    kind.health = rng.range(0.6, 1.6);
    kind.sight = rng.range(0.7, 1.3);
    kind.smart = rng.range(0.4, 1.2);
    kind.pack = rng.range(0.6, 1.5);
    let side = rng.unit();
    kind.sides = Sides::pure(if side < 0.65 {
        Side::Enemy
    } else if side < 0.88 {
        Side::Neutral
    } else {
        Side::Friend
    });
    kind
}

/// A kind's name for several of them: the last word in the plural.
pub(crate) fn plural(name: &str) -> String {
    let (head, last) = match name.rsplit_once(' ') {
        Some((head, last)) => (format!("{head} "), last),
        None => (String::new(), name),
    };
    let many = match Species::from_word(last) {
        Some(s) if s.name() == last => s.plural().to_string(),
        // A near word said for several already ("tigers", "mice").
        Some(_) if one(last) != last || last == "deer" => last.to_string(),
        _ => match last {
            "mouse" => "mice".to_string(),
            "larva" => "larvae".to_string(),
            _ if last.ends_with('s') => last.to_string(),
            _ if last.ends_with('x') || last.ends_with("ch") || last.ends_with("sh") => {
                format!("{last}es")
            }
            _ if last.len() > 2
                && last.ends_with('y')
                && !last[..last.len() - 1].ends_with(['a', 'e', 'i', 'o', 'u']) =>
            {
                format!("{}ies", &last[..last.len() - 1])
            }
            _ => format!("{last}s"),
        },
    };
    format!("{head}{many}")
}

/// A name without its plural ending ("giant spiders": "giant spider", "wolves": "wolf", "mice": "mouse"), to
/// compare names and to name a kind by a word said for several.
pub(crate) fn singular(name: &str) -> String {
    let (head, last) = match name.rsplit_once(' ') {
        Some((head, last)) => (format!("{head} "), last),
        None => (String::new(), name),
    };
    let one = match Species::ALL.iter().find(|s| s.plural() == last) {
        Some(s) => s.name().to_string(),
        None => one(last),
    };
    format!("{head}{one}")
}

/// The word for one of them: a near word of a preset loses its ending when the shorter word names the same
/// preset ("ponies": "pony", "zombies": "zombie"), any other word a plain "s".
fn one(last: &str) -> String {
    match last {
        "mice" => return "mouse".to_string(),
        "larvae" => return "larva".to_string(),
        _ => {}
    }
    let base = Species::from_word(last);
    if base.is_some() {
        let tries = [
            last.strip_suffix("ies").map(|stem| format!("{stem}y")),
            last.strip_suffix("es").map(str::to_string),
            last.strip_suffix('s').map(str::to_string),
        ];
        return tries
            .into_iter()
            .flatten()
            .find(|t| Species::from_word(t) == base)
            .unwrap_or_else(|| last.to_string());
    }
    if last.len() > 2 && last.ends_with('s') && !last.ends_with("ss") {
        last[..last.len() - 1].to_string()
    } else {
        last.to_string()
    }
}

/// The preset a kind's name names by its last such word ("giant spider": the spider).
pub(crate) fn base_of(name: &str) -> Option<Species> {
    name.split(' ').rev().find_map(Species::from_word)
}

/// The kind of this name, also said in the plural.
pub(crate) fn named(kinds: &[Kind], name: &str) -> Option<usize> {
    kinds.iter().position(|k| k.name == name).or_else(|| {
        let one = singular(name);
        kinds.iter().position(|k| singular(&k.name) == one)
    })
}

/// Little words around a kind's name as spoken.
const LITTLE: [&str; 10] = [
    "the", "a", "an", "my", "all", "some", "those", "these", "of", "kind",
];

/// The kind spoken words mean: its name (also in the plural), else the one kind whose preset the words name
/// ("the spiders" for the only kind built on a spider).
pub(crate) fn find(kinds: &[Kind], words: &str) -> Option<usize> {
    let name = clean_name(words)?;
    if let Some(i) = named(kinds, &name) {
        return Some(i);
    }
    // Without the little words around a name ("the shredders", "all my bears").
    let bare: Vec<&str> = name.split(' ').filter(|w| !LITTLE.contains(w)).collect();
    if let Some(i) = named(kinds, &bare.join(" ")) {
        return Some(i);
    }
    let base = base_of(&name)?;
    let mut of_base = (0..kinds.len()).filter(|i| kinds[*i].body.base == base);
    let first = of_base.next()?;
    of_base.next().is_none().then_some(first)
}

/// The kind of a new pack: by share (`roll` 0..1), first among the kinds that have no living pack (not in
/// `living`), so every kind shows up; None when no kind has a share.
pub(crate) fn pick(kinds: &[Kind], living: &[&str], roll: f32) -> Option<usize> {
    let missing = |k: &Kind| !living.contains(&k.name.as_str());
    let weight = |k: &Kind, new: bool| {
        if k.share > 0.0 && (!new || missing(k)) {
            k.share
        } else {
            0.0
        }
    };
    let new = kinds.iter().any(|k| weight(k, true) > 0.0);
    let sum: f32 = kinds.iter().map(|k| weight(k, new)).sum();
    if sum <= 0.0 {
        return None;
    }
    let mut left = roll.clamp(0.0, 1.0) * sum;
    let mut last = None;
    for (i, k) in kinds.iter().enumerate() {
        let w = weight(k, new);
        if w <= 0.0 {
            continue;
        }
        if left < w {
            return Some(i);
        }
        left -= w;
        last = Some(i);
    }
    last
}

/// The kind a creature is: the one of its name, else (its kind was removed) one of those left, by share
/// with its roll; the first when none has a share.
pub(crate) fn kind_for(kinds: &[Kind], name: &str, roll: f32) -> usize {
    kinds
        .iter()
        .position(|k| k.name == name)
        .or_else(|| pick(kinds, &[], roll))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use BodyField as F;

    /// The nine species the game had before bodies became data.
    const OLD: [Species; 9] = [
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

    /// The boxes the old `build` drew for a species, at its old scale: center, size, rotation.
    fn old_parts(s: &Shape) -> Vec<(Vec3, Vec3, Quat)> {
        let none = Quat::IDENTITY;
        let mut out = vec![
            (Vec3::Y * s.body_y, s.body, none),
            (s.head_at, s.head, none),
        ];
        let front = s.head_at.z - s.head.z / 2.0;
        if s.snout != Vec3::ZERO {
            out.push((
                Vec3::new(
                    0.0,
                    s.head_at.y - s.head.y * 0.25,
                    front - s.snout.z / 2.0 + 0.01,
                ),
                s.snout,
                none,
            ));
        }
        let eye = Vec3::new(0.045, 0.03, 0.01) * (s.head.x / 0.22);
        for row in 0..s.eye_rows {
            for side in [-1.0, 1.0] {
                let x = side * s.head.x * (0.28 - 0.12 * row as f32);
                let y = s.head_at.y + s.head.y * (0.2 - 0.25 * row as f32);
                out.push((Vec3::new(x, y, front - 0.006), eye, none));
            }
        }
        if s.ears != Vec3::ZERO {
            for side in [-1.0, 1.0] {
                out.push((
                    Vec3::new(
                        side * s.head.x * 0.32,
                        s.head_at.y + s.head.y / 2.0 + s.ears.y / 2.0 - 0.01,
                        s.head_at.z + s.head.z * 0.1,
                    ),
                    s.ears,
                    none,
                ));
            }
        }
        if s.tail != Vec3::ZERO {
            out.push((
                Vec3::new(
                    0.0,
                    s.body_y + s.body.y * 0.3,
                    s.body.z / 2.0 + s.tail.z * 0.4,
                ),
                s.tail,
                Quat::from_rotation_x(s.tail_pitch),
            ));
        }
        for i in 0..s.pairs {
            let z = if s.pairs == 1 {
                0.0
            } else {
                s.body.z * 0.75 * (i as f32 / (s.pairs - 1) as f32 - 0.5)
            };
            for side in [-1.0f32, 1.0] {
                let half = s.leg.y / 2.0;
                out.push((
                    Vec3::new(
                        side * (s.leg_x + s.splay.sin() * half),
                        s.splay.cos() * half,
                        z,
                    ),
                    s.leg,
                    Quat::from_rotation_z(-side * s.splay),
                ));
            }
        }
        out.iter()
            .map(|(at, size, rot)| (*at * s.unit, *size * s.unit, *rot))
            .collect()
    }

    /// The lowest foot of a body and the lowest corner of its segments.
    fn lows(parts: &[Part]) -> (f32, f32) {
        let low = |want: fn(&Piece) -> bool| {
            parts
                .iter()
                .filter(|p| want(&p.piece))
                .map(|p| match p.piece {
                    // A leg's foot is the end of its axis, as the old plans put it on the ground.
                    Piece::Leg(_) => p.at.y - (p.rot * Vec3::Y).y.abs() * p.size.y / 2.0,
                    _ => p.span(Vec3::Y).0,
                })
                .fold(f32::MAX, f32::min)
        };
        (
            low(|p| matches!(p, Piece::Leg(_))),
            low(|p| *p == Piece::Segment),
        )
    }

    /// A body stands: every box is a real one, the belly is not under the ground, the lowest foot is on it
    /// however upright the body is (without legs the lowest body corner is).
    fn assert_stands(body: &Body, what: &str) {
        let parts = body.parts();
        let segments = body.get(F::Segments) as usize;
        assert_eq!(
            parts.iter().filter(|p| p.piece == Piece::Segment).count(),
            segments,
            "{what}"
        );
        let legs = parts
            .iter()
            .filter(|p| matches!(p.piece, Piece::Leg(_)))
            .count();
        assert_eq!(legs, body.get(F::Legs) as usize, "{what}: legs");
        for p in &parts {
            assert!(
                p.at.is_finite() && p.size.is_finite() && p.rot.is_finite(),
                "{what}: {p:?}"
            );
            assert!(p.size.min_element() > 0.0, "{what}: {p:?}");
            assert!(p.rot.is_normalized(), "{what}: {p:?}");
        }
        let (feet, belly) = lows(&parts);
        assert!(belly > -1e-4, "{what}: belly {belly}");
        assert!(feet.min(belly).abs() < 1e-4, "{what}: {feet} {belly}");
        if legs > 0 {
            assert!(feet.abs() < 1e-3, "{what}: feet {feet}");
        }
        // The hit box covers the body at every size: nano, normal, colossal.
        let top = parts
            .iter()
            .filter(|p| matches!(p.piece, Piece::Segment | Piece::Head))
            .map(|p| p.span(Vec3::Y).1)
            .fold(0.0, f32::max);
        let (wide, long) =
            parts
                .iter()
                .filter(|p| p.piece == Piece::Segment)
                .fold((0.0f32, 0.0f32), |m, p| {
                    let (x, z) = (p.span(Vec3::X), p.span(Vec3::Z));
                    (m.0.max(x.1 - x.0), m.1.max(z.1.max(-z.0)))
                });
        let hover = body.get(F::Hover);
        for scale in [SIZE.0, 1.0, SIZE.1] {
            let (half, base, height) = body.hitbox(scale);
            assert!(half.is_finite() && height.is_finite(), "{what}");
            assert_eq!(base, hover, "{what}");
            assert!(height >= hover + top * scale - 1e-4, "{what}: top");
            assert!(height > base, "{what}");
            assert!(
                half >= 0.8 * wide.max(long) * scale - 1e-4 && half >= 0.15 * scale - 1e-6,
                "{what}: half {half}"
            );
            assert!(
                half <= (wide.max(long) + 0.2) * scale,
                "{what}: half {half}"
            );
        }
        let e = body.extent();
        assert!(
            e.reach > 0.0 && e.reach.is_finite() && e.top > 0.0,
            "{what}"
        );
    }

    /// Every preset is named by its words, has its numbers in their ranges, natural colours, and stands on
    /// the ground with a hit box that covers it.
    #[test]
    fn species_are_named_and_built() {
        assert!(Species::ALL.len() >= 20);
        for (i, s) in Species::ALL.iter().enumerate() {
            assert!(!Species::ALL[..i].contains(s), "{s:?} twice");
            assert_eq!(Species::from_word(s.name()), Some(*s));
            assert_eq!(Species::from_word(s.plural()), Some(*s));
            assert_eq!(Species::from_word(&s.name().to_uppercase()), Some(*s));
            assert!(!s.palette().is_empty());
            let body = Body::preset(*s);
            let sh = s.shape();
            // The preset's own numbers are in the fields' ranges (nothing was cut).
            assert_eq!(body.get(F::LegLength), sh.leg.y * sh.unit, "{s:?}");
            assert_eq!(body.get(F::BodyLength), sh.body.z * sh.unit, "{s:?}");
            assert_eq!(body.get(F::TailLength), sh.tail.z * sh.unit, "{s:?}");
            assert_eq!(body.get(F::TailPitch), -sh.tail_pitch, "{s:?}");
            for (f, v) in s.extras() {
                assert_eq!(body.get(*f), *v, "{s:?} {f:?}");
            }
            assert_stands(&body, s.name());
            // The kind of a preset is named after it.
            let kind = Kind::preset(*s);
            assert_eq!(kind.name, s.name());
            assert_eq!(kind.plural(), s.plural());
            assert_eq!(base_of(&kind.name), Some(*s));
        }
        // Near words, old and new.
        for (word, s) in [
            ("Hounds", Species::Dog),
            ("tigers", Species::Cat),
            ("mice", Species::Rat),
            ("tarantula", Species::Spider),
            ("crocodiles", Species::Lizard),
            ("drones", Species::Robot),
            ("crows", Species::Bird),
            ("Dragons", Species::Dragon),
            ("dinosaurs", Species::Dinosaur),
            ("cobra", Species::Snake),
            ("zombies", Species::Humanoid),
            ("ponies", Species::Horse),
            ("mammoth", Species::Elephant),
            ("toads", Species::Frog),
            ("bugs", Species::Ant),
            ("phantom", Species::Ghost),
            ("caterpillars", Species::Worm),
        ] {
            assert_eq!(Species::from_word(word), Some(s), "{word}");
        }
        // Words the commands keep for other things are no creatures.
        for word in ["table", "humans", "people", "players", "giant", "bots"] {
            assert_eq!(Species::from_word(word), None, "{word}");
        }
    }

    /// The nine old species look exactly as before: the same boxes at the same places, sizes and
    /// rotations, the same hit box.
    #[test]
    fn old_presets_keep_their_look() {
        for s in OLD {
            let sh = s.shape();
            let old = old_parts(&sh);
            // The bird got wings later (it flies); the rest of it is as it was.
            let mut body = Body::preset(s);
            body.set(BodyField::Wings, 0.0);
            let new = body.parts();
            assert_eq!(new.len(), old.len(), "{s:?}");
            for (at, size, rot) in &old {
                assert!(
                    new.iter().any(|p| p.at.distance(*at) < 1e-5
                        && p.size.distance(*size) < 1e-5
                        && p.rot.angle_between(*rot) < 1e-3),
                    "{s:?}: no box at {at} of {size}"
                );
            }
            // Legs alternate as before, and body, head, ears and tail are fur, snout and legs dark.
            let legs: Vec<f32> = new
                .iter()
                .filter_map(|p| match p.piece {
                    Piece::Leg(phase) => Some(phase),
                    _ => None,
                })
                .collect();
            assert_eq!(legs.len() as u32, sh.pairs * 2);
            assert!(legs.chunks(2).all(|pair| pair[0] != pair[1]), "{s:?}");
            for p in &new {
                let paint = match p.piece {
                    Piece::Leg(_) | Piece::Snout => Paint::Second,
                    Piece::Eye => Paint::Eyes,
                    _ => Paint::Body,
                };
                assert_eq!(p.paint, paint, "{s:?} {:?}", p.piece);
            }
            // The old hit box: 0.8 of the body's width or half length, up to the top of body and head.
            let e = body.extent();
            let half = (sh.body.x.max(sh.body.z * 0.5) * 0.8).max(0.15) * sh.unit;
            let top = (sh.head_at.y + sh.head.y / 2.0).max(sh.body_y + sh.body.y / 2.0) * sh.unit;
            assert!(
                (e.half - half).abs() < 1e-5 && (e.top - top).abs() < 1e-5,
                "{s:?}"
            );
            assert_eq!(Body::preset(s).metal(), s == Species::Robot);
            let cold = [
                Species::Spider,
                Species::Lizard,
                Species::Robot,
                Species::Snake,
                Species::Centipede,
                Species::Ant,
                Species::Crab,
                Species::Scorpion,
                Species::Ghost,
                Species::Worm,
                Species::Frog,
            ];
            assert_eq!(Body::preset(s).cold(), cold.contains(&s), "{s:?}");
        }
        // What the dogs' bite range and height were measured for.
        let dog = Body::preset(Species::Dog).extent();
        assert!((dog.reach - DOG_REACH).abs() < 1e-4 && (dog.top - DOG_TALL).abs() < 1e-4);
    }

    /// A body's bulk (how hard it fights) follows its real size: a dog of size 1 is 1, a rat far less, a bear
    /// more, and the size multiplies it.
    #[test]
    fn bulk_follows_the_body() {
        let bulk = |s: Species, scale: f32| Body::preset(s).extent().bulk(scale);
        assert!((bulk(Species::Dog, 1.0) - 1.0).abs() < 1e-3);
        let (rat, bear) = (bulk(Species::Rat, 1.0), bulk(Species::Bear, 1.0));
        assert!(rat < 0.6, "rat {rat}");
        assert!(bear > 1.2, "bear {bear}");
        assert!((bulk(Species::Bear, 2.0) - 2.0 * bulk(Species::Bear, 1.0)).abs() < 1e-4);
    }

    /// Every preset still stands with any field at its extremes: no legs, 16 legs, an odd count, 8
    /// segments, upright, half upright, hovering, five heads on long necks, everything at its lowest and
    /// at its highest.
    #[test]
    fn bodies_stand_at_extremes() {
        let cases: [(&str, &[(F, f32)]); 13] = [
            ("no legs", &[(F::Legs, 0.0)]),
            ("16 legs", &[(F::Legs, 16.0)]),
            ("3 legs", &[(F::Legs, 3.0)]),
            ("1 leg", &[(F::Legs, 1.0)]),
            ("8 segments", &[(F::Segments, 8.0)]),
            ("upright", &[(F::Upright, 1.0)]),
            ("half upright", &[(F::Upright, 0.5)]),
            ("hover", &[(F::Hover, 5.0)]),
            (
                "hydra",
                &[(F::Heads, 5.0), (F::NeckLength, 4.0), (F::HeadSize, 4.0)],
            ),
            (
                "centipede dragon",
                &[
                    (F::Legs, 16.0),
                    (F::Segments, 8.0),
                    (F::Heads, 5.0),
                    (F::Wings, 10.0),
                    (F::Spikes, 12.0),
                    (F::Arms, 3.0),
                    (F::Horns, 6.0),
                    (F::EyePairs, 4.0),
                    (F::Hover, 12.0),
                ],
            ),
            (
                "upright worm",
                &[(F::Legs, 0.0), (F::Segments, 8.0), (F::Upright, 1.0)],
            ),
            (
                "upright crawler",
                &[
                    (F::Legs, 16.0),
                    (F::Segments, 8.0),
                    (F::Upright, 0.6),
                    (F::LegLength, 0.02),
                ],
            ),
            ("plain", &[]),
        ];
        for s in Species::ALL {
            for (what, fields) in cases {
                let mut body = Body::preset(s);
                for (f, v) in fields {
                    body.set(*f, *v);
                    assert_eq!(body.get(*f), *v);
                }
                assert_stands(&body, &format!("{} {what}", s.name()));
            }
            // Everything at its lowest and at its highest, and out of range: kept in.
            for high in [false, true] {
                let mut body = Body::preset(s);
                for f in F::ALL {
                    let d = f.def();
                    body.set(f, if high { d.hi + 100.0 } else { d.lo - 100.0 });
                    assert_eq!(body.get(f), if high { d.hi } else { d.lo }, "{f:?}");
                    body.set(f, f32::NAN);
                    body.set(f, f32::INFINITY);
                    assert_eq!(body.get(f), if high { d.hi } else { d.lo }, "{f:?}");
                }
                assert_stands(&body, &format!("{} all {high}", s.name()));
            }
        }
        // A body of 16 legs, 8 segments and 5 heads stays a few dozen boxes.
        let mut big = Body::preset(Species::Dog);
        for (f, v) in [(F::Legs, 16.0), (F::Segments, 8.0), (F::Heads, 5.0)] {
            big.set(f, v);
        }
        assert!(big.parts().len() <= 60, "{}", big.parts().len());
        // No legs: on its belly. Hover lifts the hit box, not the boxes.
        let mut body = Body::preset(Species::Dog);
        body.set(F::Legs, 0.0);
        assert!(lows(&body.parts()).1.abs() < 1e-6);
        body.set(F::Hover, 5.0);
        assert_eq!(body.hitbox(2.0).1, 5.0);
        assert!(lows(&body.parts()).1.abs() < 1e-6);
        // Upright raises the head, a neck too, segments lengthen the body, size scales the hit box.
        let dog = Body::preset(Species::Dog);
        let grown = |f: F, v: f32| {
            let mut b = dog;
            b.set(f, v);
            b.extent()
        };
        assert!(grown(F::Upright, 1.0).top > dog.extent().top + 0.3);
        assert!(grown(F::NeckLength, 2.0).top > dog.extent().top + 1.0);
        assert!(grown(F::Segments, 6.0).half > dog.extent().half * 3.0);
        assert!(grown(F::Snout, 2.0).reach > dog.extent().reach + 1.5);
        let (nano, giant) = (dog.hitbox(SIZE.0), dog.hitbox(SIZE.1));
        assert!(nano.0 < 0.02 && nano.2 < 0.05, "{nano:?}");
        assert!(giant.0 > 9.0 && giant.2 > 26.0, "{giant:?}");
    }

    /// The field tables: ids unique, in the enums' order, the designs in range; a kind's numbers are kept
    /// in their ranges and its voice follows its size unless chosen.
    #[test]
    fn fields_keep_their_ranges() {
        for (i, f) in F::ALL.iter().enumerate() {
            assert_eq!(*f as usize, i, "{f:?} out of order");
        }
        for (i, f) in KindField::ALL.iter().enumerate() {
            assert_eq!(*f as usize, i, "{f:?} out of order");
            let d = f.def();
            assert!(d.lo <= d.default && d.default <= d.hi, "{f:?}");
        }
        let mut ids: Vec<&str> = BODY_FIELDS
            .iter()
            .chain(KIND_FIELDS.iter())
            .map(|d| d.id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), F::COUNT + KindField::COUNT);
        let mut kind = Kind::preset(Species::Dog);
        for f in KindField::ALL {
            assert_eq!(kind.get(f), f.def().default, "{f:?}");
            kind.set(f, 1000.0);
            assert_eq!(kind.get(f), f.def().hi, "{f:?}");
            kind.set(f, -1000.0);
            assert_eq!(kind.get(f), f.def().lo, "{f:?}");
            kind.set(f, f32::NAN);
            assert_eq!(kind.get(f), f.def().lo, "{f:?}");
        }
        assert_eq!((kind.size, SIZE), (0.05, (0.05, 30.0)));
        let mut kind = Kind::preset(Species::Dog);
        assert!((kind.pitch(DOG_TALL) - 1.0).abs() < 1e-6);
        assert!(kind.pitch(20.0) < 0.4 && kind.pitch(0.05) > 2.0);
        assert!(kind.pitch(0.0).is_finite());
        kind.voice = 1.7;
        assert_eq!(kind.pitch(20.0), 1.7);
    }

    /// A new pack's kind follows the shares and first brings the kinds that are not there yet; a creature
    /// whose kind was removed becomes one of those left; names are found as spoken.
    #[test]
    fn kinds_by_share_and_name() {
        let mut kinds = vec![
            Kind::preset(Species::Dog),
            Kind::named("giant spider", Species::Spider),
            Kind::preset(Species::Dragon),
        ];
        kinds[1].share = 3.0;
        kinds[2].share = 0.0;
        // By share: a quarter dogs, three quarters spiders, never the dragon.
        let count = |living: &[&str]| {
            let mut n = [0; 3];
            for i in 0..1000 {
                n[pick(&kinds, living, (i as f32 + 0.5) / 1000.0).unwrap()] += 1;
            }
            n
        };
        assert_eq!(count(&["dog", "giant spider"]), [250, 750, 0]);
        // The kind that has no pack yet comes first.
        assert_eq!(count(&["dog"]), [0, 1000, 0]);
        assert_eq!(count(&["giant spider"]), [1000, 0, 0]);
        assert_eq!(count(&[]), [250, 750, 0]);
        assert_eq!(pick(&kinds, &[], 1.0), Some(1));
        assert_eq!(pick(&kinds, &[], -3.0), Some(0));
        // No share at all: nothing comes by itself.
        assert_eq!(pick(&kinds[2..], &[], 0.5), None);
        assert_eq!(pick(&[], &[], 0.5), None);

        // A living kind stays what it is; a removed one is rolled anew among those left.
        assert_eq!(kind_for(&kinds, "giant spider", 0.0), 1);
        assert_eq!(kind_for(&kinds, "dragon", 0.9), 2);
        assert_eq!(kind_for(&kinds, "bear", 0.1), 0);
        assert_eq!(kind_for(&kinds, "bear", 0.6), 1);
        // The same roll gives the same kind: a pack stays together.
        assert_eq!(kind_for(&kinds, "bear", 0.6), kind_for(&kinds, "wolf", 0.6));
        assert_eq!(kind_for(&kinds[2..], "bear", 0.6), 0);

        // Names: as said, in the plural, or by the preset when only one kind is built on it.
        assert_eq!(find(&kinds, "Giant Spiders"), Some(1));
        assert_eq!(find(&kinds, "the spiders"), Some(1));
        assert_eq!(find(&kinds, "dogs"), Some(0));
        assert_eq!(find(&kinds, "hounds"), Some(0));
        assert_eq!(find(&kinds, "dragon!"), Some(2));
        assert_eq!(find(&kinds, "bears"), None);
        assert_eq!(find(&kinds, ""), None);
        assert_eq!(named(&kinds, "spider"), None);
        assert_eq!(named(&kinds, "giant spiders"), Some(1));
        kinds.push(Kind::named("tiny spider", Species::Spider));
        assert_eq!(find(&kinds, "spiders"), None);
        assert_eq!(find(&kinds, "tiny spiders"), Some(3));

        assert_eq!(
            clean_name("  Giant   SPIDER!! "),
            Some("giant spider".into())
        );
        assert_eq!(clean_name("?!"), None);
        assert_eq!(clean_name(&"x".repeat(90)).unwrap().len(), 40);
        for (one, many) in [
            ("wolf", "wolves"),
            ("giant spider", "giant spiders"),
            ("shredder", "shredders"),
            ("fox", "foxes"),
            ("spiders", "spiders"),
            ("glass", "glass"),
        ] {
            assert_eq!(plural(one), many);
        }
        assert_eq!(singular("giant wolves"), "giant wolf");
        assert_eq!(singular("shredders"), "shredder");
        assert_eq!(base_of("giant purple spider"), Some(Species::Spider));
        assert_eq!(base_of("shredder"), None);
    }

    /// Kinds nobody designed: made-up names (no preset's word, none twice), every body standing with its
    /// hit box round it, sizes from nano to colossal (mostly near a dog's), one side each, mostly enemies.
    #[test]
    fn random_kinds() {
        let mut rng = Rng(42);
        let mut kinds: Vec<Kind> = Vec::new();
        let (mut mini, mut huge, mut enemies) = (0, 0, 0);
        for i in 0..400 {
            let kind = random_kind(&mut rng, &kinds);
            assert!(kind.name.len() >= 4 && Species::from_word(&kind.name).is_none());
            assert!(
                kinds.iter().all(|k| k.name != kind.name),
                "{} twice",
                kind.name
            );
            assert!((SIZE.0..=SIZE.1).contains(&kind.size), "{}", kind.size);
            let e = kind.body.extent();
            assert!(e.top > 0.0 && e.reach > 0.0 && e.half > 0.0, "{e:?}");
            let side = kind.sides.pick(0.5);
            assert_eq!(kind.sides, Sides::pure(side));
            mini += usize::from(kind.size <= 0.3);
            huge += usize::from(kind.size >= 3.0);
            enemies += usize::from(side == Side::Enemy);
            if i < 30 {
                kinds.push(kind);
            }
        }
        assert!(mini > 20 && huge > 10, "{mini} mini, {huge} huge");
        assert!((200..330).contains(&enemies), "{enemies} enemies");
    }
}
