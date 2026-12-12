//! What the weapon can hit and the radar shows: strangers and creatures carry a `Shootable` body box and a
//! `Blip` (a pet shows as `Kind::Pet`; a creature's flag means tame); a hit inserts `Killed`, and the owning module plays the death.

use bevy::prelude::*;

use crate::level::Aabb;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Stranger,
    Dog,
    /// A pet creature of the player.
    Pet,
    /// Another player (`rivals`); its flag means a friend.
    Rival,
}

/// A body bullets can hit: a box `half` wide (x and z) from `base` to `height` above the feet position (the
/// base is 0 unless the body hovers), and the hit points left (at 0 it is `Killed`).
#[derive(Component)]
pub struct Shootable {
    pub kind: Kind,
    pub half: f32,
    pub base: f32,
    pub height: f32,
    pub hp: f32,
}

impl Shootable {
    pub fn aabb(&self, feet: Vec3) -> Aabb {
        Aabb {
            min: feet + Vec3::new(-self.half, self.base, -self.half),
            max: feet + Vec3::new(self.half, self.height, self.half),
        }
    }

    /// The middle of the body, to aim at.
    pub fn center(&self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * ((self.base + self.height) * 0.5)
    }
}

/// Shot: seconds since the hit and the rotation when hit; the owner's behavior stops and its death plays.
#[derive(Component, Default)]
pub struct Killed {
    pub t: f32,
    pub from: Option<Quat>,
}

/// Shown on the radar as this kind; `true` when it is alerted (a stranger that noticed the player) or tame (a
/// creature).
#[derive(Component)]
pub struct Blip(pub Kind, pub bool);
