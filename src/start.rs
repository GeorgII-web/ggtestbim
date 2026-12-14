//! A new game's random start (`StartPlugin`, `Knob::RandomStart`, on as designed): at launch (when no saved
//! game came back, so the settings are the design's) and on every N the game rolls what it is (`roll`): the
//! weather (`weather::next_weather`); the creatures: 1–3 kinds nobody designed (`creatures::random_kind`:
//! made-up names, random bodies, sizes and colours), the first hostile and the most common, the others
//! hostile, neutral or friendly, and how many packs roam; the pets (0–3, of a neutral or friendly kind, or of a
//! friendly kind of their own when none is); the other players (1–6, their enemy and neutral shares); the
//! strangers (how many, mostly hostile); the weapons carried (the pistol and the artifact gun as designed and
//! 1–3 of the weapon generator's, the best in hand). The hour is `daylight`'s (random at launch and on N). A
//! kind the rules name for their goal stays. Everything else the player set stays too. The watch tells the
//! new game (`news`, `watch::News`). On N the rolled game is a new one: the saved game's name is forgotten;
//! it is settled, so nothing shows as unsaved. Never in a scripted run, nor on the rules' own N of a new
//! round; "new random game" (`GameOp::Random`) presses N and rolls, also in a scripted run.

use bevy::prelude::*;

use crate::arsenal::{self, Arsenal, Found};
use crate::creatures::{self, Kind};
use crate::game::GameState;
use crate::level::Rng;
use crate::targets::{Side, Sides};
use crate::tuning::{Knob, Tuning};
use crate::watch::News;

pub struct StartPlugin;

impl Plugin for StartPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Start>()
            .add_systems(Update, start_game.after(crate::daylight::advance));
    }
}

/// The dice of new games, and whether a random new game was asked for (it rolls at its N).
#[derive(Resource)]
pub(crate) struct Start {
    asked: bool,
    rng: Rng,
}

impl Default for Start {
    fn default() -> Self {
        let clock = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(13, |d| d.as_nanos() as u64);
        Start {
            asked: false,
            // A scripted run rolls the same game every time, so its screenshots compare.
            rng: Rng(crate::script::seed().unwrap_or(clock) ^ 0x57A2),
        }
    }
}

impl Start {
    /// A random new game is asked for: rolled with the next N.
    pub(crate) fn ask(&mut self) {
        self.asked = true;
    }
}

/// Rolls a new game into the settings (see the module): the weather, the creatures, the pets, the other
/// players, the strangers and the weapons. The generated weapons, in the order taken.
pub(crate) fn roll(t: &mut Tuning, rng: &mut Rng) -> Vec<Found> {
    t.weather = crate::weather::next_weather(crate::weather::Kind::Clear, rng);
    // The creatures: a kind the rules' goal names stays, as the first.
    let mut kinds: Vec<Kind> = t
        .rules
        .kind
        .as_deref()
        .and_then(|name| t.find_kind(name))
        .map(|i| t.kinds()[i].clone())
        .into_iter()
        .collect();
    let count = match rng.unit() {
        u if u < 0.3 => 1,
        u if u < 0.75 => 2,
        _ => 3,
    };
    while kinds.len() < count {
        let first = kinds.is_empty();
        let mut kind = creatures::random_kind(rng, &kinds);
        kind.share = if first {
            rng.range(1.0, 1.5)
        } else {
            rng.range(0.4, 1.0)
        };
        kind.sides = Sides::pure(if first {
            Side::Enemy
        } else {
            side(rng, 0.5, 0.25)
        });
        kinds.push(kind);
    }
    let pets = match rng.unit() {
        u if u < 0.3 => 0,
        u if u < 0.6 => 1,
        u if u < 0.85 => 2,
        _ => 3,
    };
    let mut pet = None;
    if pets > 0 {
        let tame: Vec<usize> = (1..kinds.len())
            .filter(|i| kinds[*i].sides != Sides::ENEMY)
            .collect();
        let i = if tame.is_empty() {
            let mut kind = creatures::random_kind(rng, &kinds);
            kind.share = rng.range(0.2, 0.5);
            kind.sides = Sides::pure(Side::Friend);
            kinds.push(kind);
            kinds.len() - 1
        } else {
            tame[rng.below(tame.len() as u32) as usize]
        };
        pet = Some(kinds[i].name.clone());
    }
    t.set_kinds(kinds);
    t.set_pet_kind(pet);
    t.set(Knob::Pets, pets as f32);
    t.set(Knob::Dogs, rng.range(0.7, 1.4));
    // The other players (4 as designed: a factor of a quarter per player) and the strangers.
    t.set(Knob::Rivals, (1 + rng.below(6)) as f32 / 4.0);
    t.set(Knob::RivalEnemy, rng.range(0.3, 0.9));
    t.set(Knob::RivalNeutral, rng.range(0.0, 0.4));
    t.set(Knob::Strangers, rng.range(0.5, 1.5));
    t.set_strangers(Sides::pure(side(rng, 0.75, 0.2)));
    // The weapons: the designed ones and some of the generator's, the best in hand.
    let mut weapons = Arsenal::default();
    let mut found: Vec<Found> = Vec::new();
    for _ in 0..1 + rng.below(3) {
        let f = {
            let taken: Vec<&str> = weapons.weapons().iter().map(|w| w.name.as_str()).collect();
            arsenal::random_weapon(rng, &taken)
        };
        weapons.take_found(f.weapon.clone());
        found.push(f);
    }
    if let Some(best) = found
        .iter()
        .reduce(|best, f| if f.rarity > best.rarity { f } else { best })
    {
        weapons.equip(&best.weapon.name);
    }
    t.arsenal = weapons;
    found
}

/// A side by a roll: enemy below `enemy`, neutral the next `neutral`, else friend.
fn side(rng: &mut Rng, enemy: f32, neutral: f32) -> Side {
    match rng.unit() {
        u if u < enemy => Side::Enemy,
        u if u < enemy + neutral => Side::Neutral,
        _ => Side::Friend,
    }
}

/// When in the day an hour is, after "a new game".
fn daytime(hour: f32) -> &'static str {
    match hour {
        h if (5.0..7.0).contains(&h) => "at dawn",
        h if (7.0..11.0).contains(&h) => "in the morning",
        h if (11.0..14.0).contains(&h) => "at midday",
        h if (14.0..18.0).contains(&h) => "in the afternoon",
        h if (18.0..21.0).contains(&h) => "in the evening",
        _ => "at night",
    }
}

fn side_word(side: Side) -> &'static str {
    match side {
        Side::Enemy => "hostile",
        Side::Neutral => "neutral",
        Side::Friend => "friendly",
    }
}

/// Words joined as a list: "a", "a and b", "a, b and c".
fn listed(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

/// What the watch says of a rolled game: "A new game in the evening: it is raining lightly. Creatures:
/// hostile vorraks built like spiders and giant friendly glimmers built like bears. 2 pet glimmers. 5 other
/// players, mostly hostile. You carry a rare keen shotgun (in hand) and a common rusty crossbow."
pub(crate) fn news(t: &Tuning, found: &[Found], hour: f32) -> String {
    let mut out = format!("A new game {}: {}.", daytime(hour), t.weather.words());
    let kinds: Vec<String> = t
        .kinds()
        .iter()
        .map(|k| {
            let size = crate::wilds::size_word(k.size);
            let size = if size.is_empty() {
                String::new()
            } else {
                format!("{size} ")
            };
            format!(
                "{size}{} {} built like {}",
                side_word(k.sides.pick(0.0)),
                k.plural(),
                k.body.base.plural()
            )
        })
        .collect();
    out += &format!(" Creatures: {}.", listed(&kinds));
    match t.get(Knob::Pets) as u32 {
        0 => {}
        1 => out += &format!(" A pet {}.", t.pet_kind().name),
        n => out += &format!(" {n} pet {}.", t.pet_kind().plural()),
    }
    let players = (4.0 * t.get(Knob::Rivals)).round() as u32;
    let sides = t.players();
    let most = [Side::Enemy, Side::Neutral, Side::Friend]
        .into_iter()
        .reduce(|a, b| {
            if sides.share(b) > sides.share(a) {
                b
            } else {
                a
            }
        })
        .unwrap_or(Side::Enemy);
    match players {
        0 => {}
        1 => out += &format!(" One other player, likely {}.", side_word(most)),
        n => out += &format!(" {n} other players, mostly {}.", side_word(most)),
    }
    if t.strangers() != Sides::ENEMY {
        out += &format!(" The strangers are {}.", side_word(t.strangers().pick(0.0)));
    }
    let hand = t.arsenal.equipped_name();
    let weapons: Vec<String> = found
        .iter()
        .map(|f| {
            let held = if f.weapon.name == hand {
                " (in hand)"
            } else {
                ""
            };
            format!(
                "{} {}{held}",
                arsenal::a_name(f.rarity.name()),
                f.weapon.name
            )
        })
        .collect();
    if !weapons.is_empty() {
        out += &format!(" You carry {}.", listed(&weapons));
    }
    out
}

/// Rolls a new game at launch (the settings as designed) and on N (`Knob::RandomStart`, never in a
/// scripted run or on the rules' own N), and whenever a random new game was asked for; the watch tells it.
fn start_game(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: GameState,
    mut news_out: ResMut<News>,
    mut begun: Local<bool>,
) {
    let first = !std::mem::replace(&mut *begun, true);
    let n = keys.just_pressed(KeyCode::KeyN);
    let asked = n && game.start.asked;
    let own = !crate::script::on() && game.tuning.on(Knob::RandomStart);
    let now = asked
        || (own && first && game.tuning.changes().is_empty())
        || (own && n && !game.round.pressing_n());
    if !now {
        return;
    }
    game.start.asked = false;
    let found = roll(&mut game.tuning, &mut game.start.rng);
    news_out.0.push(news(&game.tuning, &found, game.day.hour));
    let (parts, games) = game.split();
    if !first {
        games.forget();
    }
    games.settle(crate::game::document(&parts, false));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arsenal::Rarity;

    /// Every roll stays in its ranges, keeps the player's other settings, gives a hostile first kind, pets
    /// of a kind that is not hostile, the designed weapons and 1–3 more with the best in hand; rolls vary.
    #[test]
    fn rolls_vary_and_keep_their_ranges() {
        let mut weathers = std::collections::HashSet::new();
        let mut bases = std::collections::HashSet::new();
        let mut pets = std::collections::HashSet::new();
        let mut players = std::collections::HashSet::new();
        for seed in 0..300 {
            let mut t = Tuning::default();
            t.set(Knob::Gravity, 2.0);
            let found = roll(&mut t, &mut Rng(seed));
            assert_eq!(t.get(Knob::Gravity), 2.0);
            assert!((1..=4).contains(&t.kinds().len()), "{seed}");
            assert_eq!(t.kinds()[0].sides, Sides::ENEMY);
            assert!(t.kinds().iter().all(|k| k.share > 0.0));
            let n = t.get(Knob::Pets);
            assert!((0.0..=3.0).contains(&n));
            if n > 0.0 {
                assert_ne!(t.pet_kind().sides, Sides::ENEMY, "{seed}");
            }
            let rivals = (4.0 * t.get(Knob::Rivals)).round();
            assert!((1.0..=6.0).contains(&rivals));
            assert!((1..=3).contains(&found.len()));
            let names: Vec<&str> = t
                .arsenal
                .weapons()
                .iter()
                .map(|w| w.name.as_str())
                .collect();
            assert_eq!(names.len(), 2 + found.len(), "{names:?}");
            assert!(names.contains(&"pistol") && names.contains(&"artifact gun"));
            let best = found
                .iter()
                .map(|f| f.rarity)
                .max()
                .unwrap_or(Rarity::Common);
            let hand = found
                .iter()
                .find(|f| f.weapon.name == t.arsenal.equipped_name())
                .expect("a generated weapon in hand");
            assert_eq!(hand.rarity, best);
            weathers.insert(t.weather.kind.name());
            bases.extend(t.kinds().iter().map(|k| k.body.base.name()));
            pets.insert(n as u32);
            players.insert(rivals as u32);
        }
        assert!(weathers.len() >= 6, "{weathers:?}");
        assert!(bases.len() >= 15, "{bases:?}");
        assert_eq!(pets.len(), 4);
        assert_eq!(players.len(), 6);
    }

    /// A kind the rules' goal names stays among the rolled ones.
    #[test]
    fn the_rules_kind_stays() {
        let mut t = Tuning::default();
        t.rules.kind = Some("dog".into());
        for seed in 0..20 {
            roll(&mut t, &mut Rng(seed));
            assert_eq!(t.kinds()[0].name, "dog");
        }
    }

    /// The watch's words of a rolled game: the time of day, the weather, every kind, the pets, the players
    /// and the weapons, the one in hand marked.
    #[test]
    fn news_tells_the_new_game() {
        let mut t = Tuning::default();
        let found = roll(&mut t, &mut Rng(7));
        let text = news(&t, &found, 19.5);
        assert!(text.starts_with("A new game in the evening: "), "{text}");
        for k in t.kinds() {
            assert!(text.contains(&k.plural()), "{text}");
        }
        for f in &found {
            assert!(text.contains(&f.weapon.name), "{text}");
        }
        assert!(
            text.contains(" (in hand)") && text.contains("other player"),
            "{text}"
        );
        assert_eq!(daytime(2.0), "at night");
        assert_eq!(daytime(6.0), "at dawn");
        assert_eq!(daytime(12.0), "at midday");
        assert_eq!(daytime(23.0), "at night");
        assert_eq!(listed(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
}
