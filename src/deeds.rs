//! Deeds: what the player does changes who is on its side. Every kill by the player is noted where it
//! happened (`note_deeds`, `Deeds`): an enemy killed is a save for the neutrals near it; a neutral or friend
//! killed, or one the player provoked first, is a murder that the friends near it saw (not when the player's
//! blast that hurt enemies too killed it: `Killed::stray`). `dogs` and `rivals` answer the deeds (`answer_deeds` there): a
//! neutral pack or player gains trust by a save (`gratitude`: 1 within `SAVE_NEAR` m, a half within
//! `SAVE_SEEN` m) and joins the player at `TRUST` (healing it does at once); a friendly one loses a half by
//! each murder within `WITNESS` m (`disgust`) and turns neutral at −`TRUST`. A beaten enemy gives up and
//! turns neutral: a pack of three or more down to a third with less than 60 % of its health
//! (`gives_up`), a player below 20 % health with no enemy player within 30 m. Each change is told on the
//! watch (`watch::News`).

use bevy::prelude::*;

use crate::player::PlayerSet;
use crate::targets::{Killed, Side, Sided};

pub struct DeedsPlugin;

impl Plugin for DeedsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Deeds>()
            .add_systems(Update, note_deeds.after(PlayerSet));
    }
}

/// A save this near a neutral one is a whole save, this near half a one (m).
pub(crate) const SAVE_NEAR: f32 = 8.0;
pub(crate) const SAVE_SEEN: f32 = 20.0;
/// A murder this near a friend counts against the player (m).
pub(crate) const WITNESS: f32 = 40.0;
/// Trust that turns a neutral one into a friend (and its negative a friend into a neutral one).
pub(crate) const TRUST: f32 = 1.0;

/// The player's kills of the last frame: where it killed enemies (saves) and neutrals (murders).
#[derive(Resource, Default)]
pub(crate) struct Deeds {
    pub(crate) saves: Vec<Vec3>,
    pub(crate) murders: Vec<Vec3>,
}

/// The trust a save at distance `d` gives a neutral one.
pub(crate) fn gratitude(d: f32) -> f32 {
    if d < SAVE_NEAR {
        1.0
    } else if d < SAVE_SEEN {
        0.5
    } else {
        0.0
    }
}

/// The trust a murder at distance `d` takes from a friend.
pub(crate) fn disgust(d: f32) -> f32 {
    if d < WITNESS { 0.5 } else { 0.0 }
}

/// Whether a beaten enemy pack gives up: it came with `came` (three or more), `left` are alive (a third or
/// less), and they have less than 60 % of their health.
pub(crate) fn gives_up(came: u32, left: u32, health: f32) -> bool {
    came >= 3 && left * 3 <= came && left > 0 && health < 0.6
}

/// Whether the player's kill of one of `side` (`provoked` by the player first) was a save.
fn is_save(side: Side, provoked: bool) -> bool {
    side == Side::Enemy && !provoked
}

/// Notes the player's kills of the last frame.
#[allow(clippy::type_complexity)]
pub(crate) fn note_deeds(
    mut deeds: ResMut<Deeds>,
    killed: Query<
        (
            &Killed,
            &GlobalTransform,
            &Sided,
            Option<&crate::dogs::Dog>,
            Option<&crate::rivals::Rival>,
        ),
        Added<Killed>,
    >,
) {
    deeds.saves.clear();
    deeds.murders.clear();
    for (k, tf, s, dog, rival) in &killed {
        if !k.by_player {
            continue;
        }
        let provoked = dog.is_some_and(|d| d.provoked()) || rival.is_some_and(|r| r.provoked());
        if is_save(s.side, provoked) {
            deeds.saves.push(tf.translation());
        } else if !k.stray {
            deeds.murders.push(tf.translation());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves near count whole, farther half, far nothing; murders only near; a pack gives up when beaten.
    #[test]
    fn deeds_weigh() {
        assert_eq!(gratitude(3.0), 1.0);
        assert_eq!(gratitude(15.0), 0.5);
        assert_eq!(gratitude(30.0), 0.0);
        assert_eq!(disgust(20.0), 0.5);
        assert_eq!(disgust(60.0), 0.0);
        assert!(gives_up(6, 2, 0.5));
        assert!(!gives_up(6, 3, 0.5), "half of them left");
        assert!(!gives_up(6, 2, 0.8), "still healthy");
        assert!(
            !gives_up(2, 0, 0.1) && !gives_up(1, 1, 0.1),
            "no pack, or all dead"
        );
        assert!(is_save(Side::Enemy, false));
        assert!(
            !is_save(Side::Enemy, true),
            "provoked by the player: it was innocent"
        );
        assert!(!is_save(Side::Neutral, false) && !is_save(Side::Friend, false));
    }
}
