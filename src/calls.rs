//! Things on call (`commands::Action::Call` and `Action::Clear`, carried out by the watch): other players of a
//! side, strangers, cars, artifacts and light sticks brought in front of the player now, and all cars,
//! strangers or other players taken away. `Calls` is the queue between the watch and the modules that own
//! the things: an order says at once how many come (at most `CALL_MOST` a call, as many as `Thing::most` less
//! the living ones and those ordered before leave room for), the owning module makes them in its own system
//! the next frame (`take`) and notes every frame how many of its things live (`note`). Cleared things are gone
//! until the game brings new ones by its settings (with their number at 0 they stay away). The places in
//! front of the player are rows across the view (`row_place`) on the ground the player sees
//! (`dogs::called_spot`). The artifacts lying in the world are noted here too (`lying`) for a teleport to the
//! nearest one.

use bevy::prelude::*;

use crate::targets::Side;

pub struct CallsPlugin;

impl Plugin for CallsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Calls::default());
    }
}

/// The most things one call brings.
pub(crate) const CALL_MOST: u32 = 30;

/// What can be called and cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    Players,
    Strangers,
    Cars,
    Artifacts,
    Sticks,
}

impl Thing {
    fn index(self) -> usize {
        self as usize
    }

    /// How many of it may live at once (light sticks: as many as may lie, `Knob::StickCount` × 4 at most).
    pub(crate) fn most(self) -> u32 {
        match self {
            Thing::Players => 24,
            Thing::Strangers => 12,
            Thing::Cars => 60,
            Thing::Artifacts => 100,
            Thing::Sticks => 40,
        }
    }

    /// The thing by a word of the agent's ("players", "soldiers", "stranger", "car", "trucks", "artifact",
    /// "light sticks").
    pub(crate) fn from_word(word: &str) -> Option<Thing> {
        let w = word.trim().to_lowercase().replace(['_', '-'], " ");
        let w = w.trim_end_matches('s');
        Some(match w {
            "player" | "rival" | "soldier" | "other player" | "people" | "person"
            | "enemy player" | "friendly player" => Thing::Players,
            "stranger" | "watcher" => Thing::Strangers,
            "car" | "truck" | "vehicle" | "traffic" => Thing::Cars,
            "artifact" | "artefact" => Thing::Artifacts,
            "light stick" | "stick" | "lightstick" | "glow stick" | "glowstick" => Thing::Sticks,
            _ => return None,
        })
    }

    /// Its name for one or many: ("other player", "other players").
    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Thing::Players => ("other player", "other players"),
            Thing::Strangers => ("stranger", "strangers"),
            Thing::Cars => ("car", "cars"),
            Thing::Artifacts => ("artifact", "artifacts"),
            Thing::Sticks => ("light stick", "light sticks"),
        }
    }

    /// It takes a side when called.
    pub(crate) fn sided(self) -> bool {
        matches!(self, Thing::Players | Thing::Strangers)
    }
}

/// The orders between the watch and the modules, and how many of each thing live.
#[derive(Resource, Default)]
pub(crate) struct Calls {
    /// Orders not made yet: how many, of which side (None: as the settings roll), per thing.
    orders: [Vec<(u32, Option<Side>)>; 5],
    /// Clearing asked for, per thing.
    clear: [bool; 5],
    /// How many live, as the owning module noted it last.
    living: [u32; 5],
    /// Where the artifacts lie now (noted every frame by `artifacts`).
    pub(crate) lying: Vec<Vec3>,
}

impl Calls {
    /// Orders `count` of a thing (of a side) in front of the player; how many come: at most `CALL_MOST`, as
    /// many as there is room for.
    pub(crate) fn order(&mut self, thing: Thing, count: u32, side: Option<Side>) -> u32 {
        let i = thing.index();
        let pending: u32 = self.orders[i].iter().map(|o| o.0).sum();
        // New light sticks push the oldest away: only those ordered count.
        let living = if thing == Thing::Sticks {
            0
        } else {
            self.living[i]
        };
        let room = thing.most().saturating_sub(living + pending);
        let n = count.min(CALL_MOST).min(room);
        if n > 0 {
            self.orders[i].push((n, side));
        }
        n
    }

    /// Asks for every living one of a thing to go (and the orders not made yet); how many there were.
    pub(crate) fn clear(&mut self, thing: Thing) -> u32 {
        let i = thing.index();
        self.orders[i].clear();
        self.clear[i] = true;
        self.living[i]
    }

    /// The owning module takes its orders and whether its things are to be cleared first.
    pub(crate) fn take(&mut self, thing: Thing) -> (bool, Vec<(u32, Option<Side>)>) {
        let i = thing.index();
        (
            std::mem::take(&mut self.clear[i]),
            std::mem::take(&mut self.orders[i]),
        )
    }

    /// The owning module notes how many of its things live.
    pub(crate) fn note(&mut self, thing: Thing, living: usize) {
        self.living[thing.index()] = living as u32;
    }
}

/// The place of number `i` of a call: (metres ahead, metres to the right), rows of up to five across the view,
/// each filled from the middle out (straight ahead, right, left, ...), the first `first` m ahead, `gap` m apart.
pub(crate) fn row_place(i: u32, first: f32, gap: f32) -> (f32, f32) {
    const OUT: [f32; 5] = [0.0, 1.0, -1.0, 2.0, -2.0];
    let (row, col) = (i / OUT.len() as u32, i as usize % OUT.len());
    (first + row as f32 * gap, OUT[col] * gap)
}

/// The ground places of the things called in front of the player (feet, eye, a flat forward) in the places
/// `rows` of the rows (one order after another goes on where the one before ended), each one the player sees
/// on about the player's level (`dogs::called_spot`), `room` m free round it.
pub(crate) fn places(
    level: &crate::level::Level,
    feet: Vec3,
    eye: Vec3,
    forward: Vec3,
    (rows, first, gap, room): (std::ops::Range<u32>, f32, f32, f32),
) -> Vec<Vec3> {
    let fwd = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::NEG_Z);
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    rows.map(|i| {
        let (ahead, side) = row_place(i, first, gap);
        let want = feet + fwd * ahead + right * side;
        crate::dogs::called_spot(level, feet, eye, want, room)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An order brings at most a call's most and as many as there is room for; clearing takes the orders back
    /// and says how many lived; the owning module takes its orders once.
    #[test]
    fn orders_keep_to_the_room() {
        let mut c = Calls::default();
        assert_eq!(c.order(Thing::Cars, 100, None), CALL_MOST);
        c.note(Thing::Cars, 25);
        assert_eq!(c.order(Thing::Cars, 10, None), 5);
        assert_eq!(c.order(Thing::Cars, 1, None), 0);
        assert_eq!(
            c.take(Thing::Cars),
            (false, vec![(CALL_MOST, None), (5, None)])
        );
        assert_eq!(c.take(Thing::Cars), (false, Vec::new()));
        assert_eq!(c.order(Thing::Players, 3, Some(Side::Enemy)), 3);
        assert_eq!(c.clear(Thing::Players), 0);
        assert_eq!(c.take(Thing::Players), (true, Vec::new()));
        c.note(Thing::Strangers, 12);
        assert_eq!(c.order(Thing::Strangers, 2, None), 0);
        assert_eq!(c.clear(Thing::Strangers), 12);
        assert_eq!(Thing::from_word("Soldiers"), Some(Thing::Players));
        assert_eq!(Thing::from_word("light_sticks"), Some(Thing::Sticks));
        assert_eq!(Thing::from_word("trucks"), Some(Thing::Cars));
        assert_eq!(Thing::from_word("dragons"), None);
    }

    /// Rows of five across the view, filled from the middle out.
    #[test]
    fn rows_across_the_view() {
        assert_eq!(row_place(0, 6.0, 2.0), (6.0, 0.0));
        assert_eq!(row_place(2, 6.0, 2.0), (6.0, -2.0));
        assert_eq!(row_place(4, 6.0, 2.0), (6.0, -4.0));
        assert_eq!(row_place(7, 6.0, 2.0), (8.0, -2.0));
    }
}
