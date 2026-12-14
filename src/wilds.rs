//! Wild kinds: creatures nobody designed (`creatures::random_kind`) arrive in the city by themselves. The
//! first one `FIRST` s into the game, then one every `EVERY` s; at most `Knob::Wilds` (2 as designed) live
//! at once: when a new one comes, the oldest stops coming (its share 0) and is gone at the next arrival. A
//! kind of them the player removed, or a new or loaded game without them, is forgotten. Each arrival is told
//! on the watch (`watch::News`: "New creatures in the city: vorraks, giant and hostile."). Never in a
//! scripted run (its creatures stay as the script makes them). "Add a random creature" is the rules' own
//! (`commands::wild_wish`).

use bevy::prelude::*;

use crate::creatures::{self, Kind};
use crate::level::Rng;
use crate::targets::Side;
use crate::tuning::{Knob, Tuning};
use crate::watch::News;

pub struct WildsPlugin;

impl Plugin for WildsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wilds>().add_systems(Update, arrive);
    }
}

/// Seconds until the first wild kind comes, and between two.
const FIRST: (f32, f32) = (90.0, 150.0);
const EVERY: (f32, f32) = (240.0, 420.0);

/// The wild kinds by name, oldest first; those that stopped coming and go at the next arrival; the time
/// until the next.
#[derive(Resource)]
pub(crate) struct Wilds {
    names: Vec<String>,
    leaving: Vec<String>,
    next_in: Option<f32>,
    rng: Rng,
}

impl Default for Wilds {
    fn default() -> Self {
        Wilds {
            names: Vec::new(),
            leaving: Vec::new(),
            next_in: None,
            rng: Rng(std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(11, |d| d.as_nanos() as u64)),
        }
    }
}

/// A size in words ("" for about a dog's).
pub(crate) fn size_word(size: f32) -> &'static str {
    match size {
        s if s < 0.15 => "nano",
        s if s < 0.4 => "tiny",
        s if s < 0.75 => "small",
        s if s < 1.35 => "",
        s if s < 1.8 => "big",
        s if s < 2.6 => "giant",
        s if s < 3.8 => "huge",
        s if s < 6.0 => "enormous",
        _ => "colossal",
    }
}

/// The watch's news of a wild kind that arrived: its name, size, side and what it looks like.
pub(crate) fn arrival(kind: &Kind) -> String {
    let side = match kind.sides.pick(0.0) {
        Side::Enemy => "hostile",
        Side::Neutral => "neutral",
        Side::Friend => "friendly",
    };
    let size = size_word(kind.size);
    let what = if size.is_empty() {
        side.to_string()
    } else {
        format!("{size} and {side}")
    };
    format!(
        "New creatures in the city: {}, {what}, built like a {}.",
        creatures::plural(&kind.name),
        kind.body.base.name()
    )
}

/// Brings a new wild kind now and then, retires the oldest and forgets those that are gone.
fn arrive(
    time: Res<Time>,
    mut tuning: ResMut<Tuning>,
    mut wilds: ResMut<Wilds>,
    mut news: ResMut<News>,
) {
    if crate::script::on() {
        return;
    }
    let wilds = &mut *wilds;
    let kinds = tuning.kinds();
    let there = |n: &String| kinds.iter().any(|k| &k.name == n);
    wilds.names.retain(there);
    wilds.leaving.retain(there);
    let want = tuning.get(Knob::Wilds).max(0.0) as usize;
    let next_in = wilds
        .next_in
        .get_or_insert_with(|| wilds.rng.range(FIRST.0, FIRST.1));
    *next_in -= time.delta_secs();
    if *next_in > 0.0 {
        return;
    }
    *next_in = wilds.rng.range(EVERY.0, EVERY.1);
    // Those that stopped coming go; the oldest of the rest stops coming to make room.
    let mut kinds = tuning.kinds().to_vec();
    kinds.retain(|k| !wilds.leaving.contains(&k.name));
    wilds.leaving.clear();
    while wilds.names.len() >= want.max(1) || (want > 0 && kinds.len() >= creatures::MAX_KINDS) {
        if wilds.names.is_empty() {
            break;
        }
        let old = wilds.names.remove(0);
        if let Some(k) = kinds.iter_mut().find(|k| k.name == old) {
            k.share = 0.0;
        }
        wilds.leaving.push(old);
    }
    if want > 0 && kinds.len() < creatures::MAX_KINDS {
        let kind = creatures::random_kind(&mut wilds.rng, &kinds);
        news.0.push(arrival(&kind));
        wilds.names.push(kind.name.clone());
        kinds.push(kind);
    }
    if kinds != tuning.kinds() {
        tuning.set_kinds(kinds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The news says the name, the size in a word, the side and the build.
    #[test]
    fn arrival_news() {
        let mut kind = Kind::named("vorrak", creatures::Species::Spider);
        kind.size = 2.2;
        assert_eq!(
            arrival(&kind),
            "New creatures in the city: vorraks, giant and hostile, built like a spider."
        );
        kind.size = 1.0;
        kind.sides = crate::targets::Sides::pure(Side::Friend);
        assert!(arrival(&kind).contains("vorraks, friendly, built"));
        assert_eq!(size_word(0.1), "nano");
        assert_eq!(size_word(9.0), "colossal");
    }
}
