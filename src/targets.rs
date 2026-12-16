//! What the weapon can hit and the radar shows: creatures and other players carry a `Shootable` body box and a
//! `Blip` (a pet shows as `Kind::Pet`; the flag: a creature or other player that is no enemy); a hit inserts `Killed`, and the owning module plays the death.
//! Sides: everything alive is an enemy (hunts the player and the player's friends), neutral (minds its own
//! business) or a friend (never harms the player, fights the player's enemies). A group's `Sides` are weights
//! (`pick` rolls one side, so a group can be mixed); each living thing carries its side now in `Sided` (kept by
//! its own module, provoked ones as enemies), and `foe` says who fights whom, the same for creatures and other
//! players. A hit remembers who dealt it (`Shootable::hurt_by`), so the hit one can turn against its
//! attacker. Friendly fire: the player's hits on a friend are noted too (`Shootable::harm`: how many, the hit
//! points taken; a stray blast's a tenth), and a friend keeps its `Temper` with them: it cools with time, warns
//! the player, and at `FED_UP` the friend turns on the player. Damage dealt across modules (a creature biting another player) is queued in `Hits`
//! and applied after all have acted (`apply_hits`). A weapon's effect on what it hits (`Struck`: befriend,
//! enrage, resize, heal) is a message each owning module reads for its own things.

use bevy::prelude::*;
use serde_json::{Map, Value};

use crate::level::Aabb;
use crate::sound::{Sfx, SoundQueue};

pub struct TargetsPlugin;

impl Plugin for TargetsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Hits::default())
            .insert_resource(Rally::default())
            .add_message::<Struck>()
            .add_systems(PostUpdate, apply_hits);
    }
}

/// What a weapon's effect does to a body (`arsenal::Effect`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Strike {
    /// A friend of the player from now on (a creature's whole pack with it).
    Befriend,
    /// An enemy of the player from now on.
    Enrage,
    /// A creature's own size times this.
    Resize(f32),
    /// This much health back, up to the full health.
    Heal(f32),
}

/// A weapon's effect hit this body: read by the module that owns it (creatures, other players).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Struck {
    pub(crate) target: Entity,
    pub(crate) what: Strike,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dog,
    /// A pet creature of the player.
    Pet,
    /// Another player (`rivals`).
    Rival,
}

/// Who dealt a hit: the player, or a creature or other player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attacker {
    Player,
    Ent(Entity),
}

/// A body bullets can hit: a box `half` wide (x and z) from `base` to `height` above the feet position (the
/// base is 0 unless the body hovers), the hit points left (at 0 it is `Killed`), who hit it last and what the
/// player's hits did to it (both taken by its own module, which may turn against the attacker).
#[derive(Component)]
pub struct Shootable {
    pub kind: Kind,
    pub half: f32,
    pub base: f32,
    pub height: f32,
    pub hp: f32,
    pub hurt_by: Option<Attacker>,
    pub harm: Harm,
}

impl Shootable {
    /// A body of this kind and box with these hit points, not hit yet.
    pub fn new(kind: Kind, half: f32, height: f32, hp: f32) -> Shootable {
        Shootable {
            kind,
            half,
            base: 0.0,
            height,
            hp,
            hurt_by: None,
            harm: Harm::default(),
        }
    }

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
    /// The player's shot or blast killed it (the rules of a game count it).
    pub by_player: bool,
    /// A stray of the player's: a blast that hurt enemies too, or its debris (no murder).
    pub stray: bool,
}

impl Killed {
    /// Killed by the player.
    pub fn by_player() -> Self {
        Killed {
            by_player: true,
            ..default()
        }
    }
}

/// Shown on the radar as this kind; `true` when it is no enemy (a creature or another player that is neutral
/// or a friend). The colour follows `Sided`.
#[derive(Component)]
pub struct Blip(pub Kind, pub bool);

/// Which side something alive is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Side {
    /// Hunts the player and the player's friends.
    Enemy,
    /// Minds its own business; fights only what hurt it.
    Neutral,
    /// Never harms the player; fights the player's enemies.
    Friend,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Enemy, Side::Neutral, Side::Friend];

    /// Its word in the game document.
    pub fn word(self) -> &'static str {
        match self {
            Side::Enemy => "enemy",
            Side::Neutral => "neutral",
            Side::Friend => "friend",
        }
    }

    /// The word for many of that side ("enemies", "neutrals", "friends"): the script's counters.
    pub fn plural(self) -> &'static str {
        match self {
            Side::Enemy => "enemies",
            Side::Neutral => "neutrals",
            Side::Friend => "friends",
        }
    }

    /// The side a word names: the document's words, their plurals and the words one says of a side.
    pub fn from_word(word: &str) -> Option<Side> {
        match word.trim().to_lowercase().as_str() {
            "enemy" | "enemies" | "hostile" | "foe" | "foes" | "wild" | "aggressive" => {
                Some(Side::Enemy)
            }
            "neutral" | "neutrals" | "tame" | "peaceful" | "calm" | "harmless" | "passive" => {
                Some(Side::Neutral)
            }
            "friend" | "friends" | "friendly" | "ally" | "allies" | "allied" => Some(Side::Friend),
            _ => None,
        }
    }
}

/// How a group is shared out between the sides: weights of enemy, neutral and friend, kept so they add up to
/// 1 (never all zero). One side alone is a pure group.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sides {
    pub enemy: f32,
    pub neutral: f32,
    pub friend: f32,
}

impl Default for Sides {
    /// As designed: enemies.
    fn default() -> Self {
        Sides::ENEMY
    }
}

impl Sides {
    pub const ENEMY: Sides = Sides::pure(Side::Enemy);

    /// Everyone of one side.
    pub const fn pure(side: Side) -> Sides {
        match side {
            Side::Enemy => Sides {
                enemy: 1.0,
                neutral: 0.0,
                friend: 0.0,
            },
            Side::Neutral => Sides {
                enemy: 0.0,
                neutral: 1.0,
                friend: 0.0,
            },
            Side::Friend => Sides {
                enemy: 0.0,
                neutral: 0.0,
                friend: 1.0,
            },
        }
    }

    /// Weights made to add up to 1; None when one is negative or no number, or all are zero.
    pub fn new(enemy: f32, neutral: f32, friend: f32) -> Option<Sides> {
        let w = [enemy, neutral, friend];
        if w.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return None;
        }
        let sum: f32 = w.iter().sum();
        (sum > 0.0).then(|| Sides {
            enemy: enemy / sum,
            neutral: neutral / sum,
            friend: friend / sum,
        })
    }

    /// The share of one side (0..1).
    pub fn share(self, side: Side) -> f32 {
        match side {
            Side::Enemy => self.enemy,
            Side::Neutral => self.neutral,
            Side::Friend => self.friend,
        }
    }

    /// The side a roll (0..1) gives: enemies first, then neutrals, then friends.
    pub fn pick(self, roll: f32) -> Side {
        if roll < self.enemy {
            Side::Enemy
        } else if roll < self.enemy + self.neutral || self.friend <= 0.0 {
            if self.neutral > 0.0 || self.friend > 0.0 {
                Side::Neutral
            } else {
                Side::Enemy
            }
        } else {
            Side::Friend
        }
    }

    /// The one side of a pure group.
    pub fn only(self) -> Option<Side> {
        Side::ALL.into_iter().find(|s| self.share(*s) >= 1.0)
    }

    /// As JSON: the word of a pure group, else an object of the weights that are not zero.
    pub fn to_json(self) -> Value {
        if let Some(side) = self.only() {
            return side.word().into();
        }
        let map: Map<String, Value> = Side::ALL
            .iter()
            .filter(|s| self.share(**s) > 0.0)
            .map(|s| (s.word().to_string(), weight(self.share(*s))))
            .collect();
        Value::Object(map)
    }

    /// Read from JSON: a side's word, or an object of weights by side words ({"enemy": 1, "friend": 1});
    /// None when it is neither.
    pub fn from_json(v: &Value) -> Option<Sides> {
        match v {
            Value::String(s) => Side::from_word(s).map(Sides::pure),
            Value::Object(map) => {
                let mut w = [0.0f32; 3];
                for (key, value) in map {
                    let side = Side::from_word(key)?;
                    let n = match value {
                        Value::Number(n) => n.as_f64()? as f32,
                        Value::String(s) => s.trim().trim_end_matches('%').trim().parse().ok()?,
                        _ => return None,
                    };
                    w[side as usize] += n;
                }
                Sides::new(w[0], w[1], w[2])
            }
            _ => None,
        }
    }

    /// In words: "enemies", "neutral", "friends", or "60 % enemies, 40 % friends".
    pub fn words(self) -> String {
        match self.only() {
            Some(Side::Neutral) => "neutral".into(),
            Some(side) => side.plural().into(),
            None => Side::ALL
                .iter()
                .filter(|s| self.share(**s) > 0.0)
                .map(|s| format!("{:.0} % {}", self.share(*s) * 100.0, s.plural()))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

/// A weight as JSON: whole without a fraction, else rounded to a thousandth.
fn weight(v: f32) -> Value {
    let v = (f64::from(v) * 1000.0).round() / 1000.0;
    if v.fract() == 0.0 {
        Value::from(v as i64)
    } else {
        serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
    }
}

/// The groups of living things that take sides (the player itself is a friend of the player's group).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Group {
    Creature,
    Player,
}

/// The side something is on now: a provoked one is an enemy for good.
pub fn effective(side: Side, provoked: bool) -> Side {
    if provoked { Side::Enemy } else { side }
}

/// Whether one living thing (its group and side now) fights another. Neutrals fight nobody by themselves
/// (what hurt them is their owner's business); enemies fight friends and friends enemies; enemies of
/// different groups fight each other too (creatures bite other players, players shoot creatures).
pub fn foe(me: (Group, Side), it: (Group, Side)) -> bool {
    match (me.1, it.1) {
        (Side::Neutral, _) | (_, Side::Neutral) | (Side::Friend, Side::Friend) => false,
        (Side::Enemy, Side::Friend) | (Side::Friend, Side::Enemy) => true,
        (Side::Enemy, Side::Enemy) => me.0 != it.0,
    }
}

/// Whether the player's bullet hits something of this side (else it passes): friends only with friendly fire.
pub fn player_hits(side: Side, friendly_fire: bool) -> bool {
    side != Side::Friend || friendly_fire
}

/// What a hit by the player makes of something of a side that survives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reaction {
    /// Nothing changes (an enemy stays one; a friend minds its `Temper`).
    None,
    /// It (and its pack or the neutrals near it) turns enemy for good.
    Provoked,
    /// It runs away (provoking is switched off).
    Flee,
}

/// The reaction to the player's hit: a neutral one is provoked (or flees when `provoke` is off); an enemy
/// stays one, and a friend's `Temper` decides.
pub fn hit_by_player(side: Side, provoke: bool) -> Reaction {
    match side {
        Side::Enemy | Side::Friend => Reaction::None,
        Side::Neutral if provoke => Reaction::Provoked,
        Side::Neutral => Reaction::Flee,
    }
}

/// What a friend minds of the player's hits (`Temper`): each hit adds `HIT_HEAT`, and the hit points it took as
/// a share of all it has; a stray hit (a blast that hurt enemies too, its debris) counts `STRAY` of that. The
/// heat cools by `COOL` a second; at `WARN` the friend warns the player, at `FED_UP` it turns on the player.
pub const HIT_HEAT: f32 = 0.3;
pub const STRAY: f32 = 0.1;
pub const COOL: f32 = 0.05;
pub const WARN: f32 = 0.5;
pub const FED_UP: f32 = 1.0;

/// The player's hits on a body since its owner last looked: hits (a shot 1, a pellet its share, a beam the
/// seconds on it, a stray hit `STRAY`) and the hit points they took (a stray hit's `STRAY` of them).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Harm {
    pub hits: f32,
    pub damage: f32,
}

impl Harm {
    /// A hit aimed at it (`hits`: 1 for a shot) that took `damage` hit points.
    pub fn aimed(&mut self, hits: f32, damage: f32) {
        self.hits += hits;
        self.damage += damage;
    }

    /// A stray hit (a blast that hurt enemies too, its debris) that took `damage` hit points.
    pub fn stray(&mut self, damage: f32) {
        self.aimed(STRAY, STRAY * damage);
    }
}

/// How a friend takes the player's hits (`Temper::feel`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    /// Not hit, or it lets it pass.
    Calm,
    /// It warns the player (once, until it cooled down to half of `WARN`).
    Warns,
    /// It has had enough: it turns on the player.
    FedUp,
}

/// A friend's heat at the player's hits (or a pack's, which takes a frame's hits on it as one): it rises by
/// each `Harm` and cools by `COOL` a second.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Temper {
    pub heat: f32,
    warned: bool,
}

impl Temper {
    /// `dt` seconds cool it.
    pub fn cool(&mut self, dt: f32) {
        self.heat = (self.heat - COOL * dt).max(0.0);
        if self.heat < WARN * 0.5 {
            self.warned = false;
        }
    }

    /// Takes the player's hits on a body of `max_hp` hit points: how it takes them.
    pub fn feel(&mut self, harm: Harm, max_hp: f32) -> Mood {
        if harm.hits <= 0.0 && harm.damage <= 0.0 {
            return Mood::Calm;
        }
        self.heat += HIT_HEAT * harm.hits + harm.damage / max_hp.max(1.0e-3);
        if self.heat >= FED_UP {
            Mood::FedUp
        } else if self.heat >= WARN && !self.warned {
            self.warned = true;
            Mood::Warns
        } else {
            Mood::Calm
        }
    }
}

/// The side a living thing is on now (kept by its own module, every frame), its group, and whether it hunts
/// or hurts the player right now (friends come to help against those).
#[derive(Component, Clone, Copy, Debug)]
pub struct Sided {
    pub group: Group,
    pub side: Side,
    pub hunts: bool,
}

impl Sided {
    /// A new one of a group and side, not hunting.
    pub fn new(group: Group, side: Side) -> Sided {
        Sided {
            group,
            side,
            hunts: false,
        }
    }
}

/// The player's call for help (`commands::Action::Rally`): every friend creature pack and friendly player within
/// `RALLY_RANGE` m of the player comes and stays within about `RALLY_NEAR` m for `RALLY_TIME` s, then goes back
/// to its own life. `call` counts the calls (each module answers a new one once); `creatures` and `players`
/// are the friends within reach, counted every frame by `dogs` and `rivals` (pets do not count: they are
/// always near).
#[derive(Resource, Default)]
pub(crate) struct Rally {
    pub(crate) call: u32,
    pub(crate) creatures: u32,
    pub(crate) players: u32,
}

/// How far the call reaches, metres; how long the friends stay, seconds; how near they come, metres.
pub(crate) const RALLY_RANGE: f32 = 150.0;
pub(crate) const RALLY_TIME: f32 = 30.0;
pub(crate) const RALLY_NEAR: f32 = 6.0;

impl Rally {
    /// The friends within reach now.
    pub(crate) fn in_reach(&self) -> u32 {
        self.creatures + self.players
    }

    /// Calls them; how many are coming.
    pub(crate) fn call(&mut self) -> u32 {
        self.call = self.call.wrapping_add(1);
        self.in_reach()
    }
}

/// Damage dealt this frame to something another module owns: whom, how much, by whom.
#[derive(Resource, Default)]
pub struct Hits(pub Vec<(Entity, f32, Attacker)>);

/// The queued hits: hit points off, the attacker remembered, a cry, `Killed` at 0.
fn apply_hits(
    mut commands: Commands,
    mut hits: ResMut<Hits>,
    mut sound: ResMut<SoundQueue>,
    mut bodies: Query<(&Transform, &mut Shootable), Without<Killed>>,
) {
    if hits.0.is_empty() {
        return;
    }
    for (e, damage, by) in hits.0.drain(..) {
        let Ok((tf, mut body)) = bodies.get_mut(e) else {
            continue;
        };
        if body.hp <= 0.0 {
            continue;
        }
        body.hp -= damage;
        body.hurt_by = Some(by);
        let cry = match body.kind {
            Kind::Rival => Sfx::Kill,
            Kind::Dog | Kind::Pet => Sfx::Yelp,
        };
        if body.hp <= 0.0 {
            commands.entity(e).insert(Killed::default());
            sound.play(cry, Some(tf.translation), 0.9);
        } else if matches!(cry, Sfx::Yelp) {
            sound.play(Sfx::Yelp, Some(tf.translation), 0.6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A roll picks the sides by their weights: enemies first, then neutrals, then friends.
    #[test]
    fn sides_pick() {
        assert_eq!(Sides::ENEMY.pick(0.0), Side::Enemy);
        assert_eq!(Sides::ENEMY.pick(0.999), Side::Enemy);
        let friends = Sides::pure(Side::Friend);
        assert_eq!(friends.pick(0.0), Side::Friend);
        assert_eq!(friends.pick(0.999), Side::Friend);
        assert_eq!(Sides::pure(Side::Neutral).pick(0.5), Side::Neutral);
        let half = Sides::new(1.0, 0.0, 1.0).unwrap();
        assert_eq!(half.pick(0.2), Side::Enemy);
        assert_eq!(half.pick(0.7), Side::Friend);
        let three = Sides::new(1.0, 1.0, 2.0).unwrap();
        assert_eq!(three.pick(0.1), Side::Enemy);
        assert_eq!(three.pick(0.4), Side::Neutral);
        assert_eq!(three.pick(0.6), Side::Friend);
        // Over many rolls, the shares come out.
        let n = 1000;
        let friends = (0..n)
            .filter(|i| three.pick(*i as f32 / n as f32) == Side::Friend)
            .count();
        assert!((480..=520).contains(&friends), "{friends}");
        assert!(Sides::new(0.0, 0.0, 0.0).is_none());
        assert!(Sides::new(-1.0, 1.0, 0.0).is_none());
        assert!(Sides::new(f32::NAN, 1.0, 0.0).is_none());
        assert_eq!(half.only(), None);
        assert_eq!(Sides::ENEMY.only(), Some(Side::Enemy));
    }

    /// A side reads as a word (and the words one says of it) or as weights, and is written as the word
    /// when it is pure.
    #[test]
    fn sides_json() {
        for (word, side) in [
            ("enemy", Side::Enemy),
            ("hostile", Side::Enemy),
            ("foe", Side::Enemy),
            ("wild", Side::Enemy),
            ("neutral", Side::Neutral),
            ("tame", Side::Neutral),
            ("Peaceful", Side::Neutral),
            ("calm", Side::Neutral),
            ("harmless", Side::Neutral),
            ("aggressive", Side::Enemy),
            ("friend", Side::Friend),
            ("friendly", Side::Friend),
            ("ally", Side::Friend),
            ("allied", Side::Friend),
        ] {
            assert_eq!(
                Sides::from_json(&Value::from(word)),
                Some(Sides::pure(side)),
                "{word}"
            );
        }
        assert_eq!(Sides::from_json(&Value::from("purple")), None);
        assert_eq!(Sides::from_json(&Value::from(3)), None);
        let mix = Sides::from_json(&serde_json::json!({"enemy": 1, "friend": 1})).unwrap();
        assert_eq!(mix, Sides::new(1.0, 0.0, 1.0).unwrap());
        assert_eq!(
            mix.to_json(),
            serde_json::json!({"enemy": 0.5, "friend": 0.5})
        );
        assert_eq!(Sides::from_json(&mix.to_json()), Some(mix));
        assert_eq!(Sides::pure(Side::Friend).to_json(), Value::from("friend"));
        let odd = Sides::from_json(&serde_json::json!({"hostile": 3, "tame": "1"})).unwrap();
        assert_eq!(odd, Sides::new(3.0, 1.0, 0.0).unwrap());
        assert_eq!(Sides::from_json(&serde_json::json!({"enemy": 0})), None);
        assert_eq!(Sides::from_json(&serde_json::json!({"purple": 1})), None);
        assert_eq!(Sides::from_json(&serde_json::json!({"enemy": -1})), None);
        assert_eq!(odd.words(), "75 % enemies, 25 % neutrals");
        assert_eq!(Sides::pure(Side::Neutral).words(), "neutral");
        assert_eq!(Sides::pure(Side::Friend).words(), "friends");
    }

    /// Who fights whom: enemies and friends both ways, neutrals left alone, a provoked neutral an enemy,
    /// enemies of different groups, friendly fire off and on.
    #[test]
    fn foes() {
        use Group::*;
        use Side::*;
        let table = [
            ((Creature, Enemy), (Creature, Friend), true),
            ((Creature, Friend), (Creature, Enemy), true),
            ((Creature, Friend), (Player, Enemy), true),
            ((Player, Enemy), (Creature, Friend), true),
            ((Creature, Enemy), (Player, Friend), true),
            ((Creature, Enemy), (Creature, Enemy), false),
            ((Player, Enemy), (Player, Enemy), false),
            ((Creature, Enemy), (Player, Enemy), true),
            ((Player, Enemy), (Creature, Enemy), true),
            ((Creature, Friend), (Creature, Friend), false),
            ((Player, Friend), (Creature, Friend), false),
            ((Creature, Neutral), (Player, Friend), false),
            ((Creature, Enemy), (Creature, Neutral), false),
            ((Player, Enemy), (Player, Neutral), false),
            ((Player, Friend), (Creature, Neutral), false),
        ];
        for (me, it, want) in table {
            assert_eq!(foe(me, it), want, "{me:?} against {it:?}");
        }
        // A provoked neutral is an enemy: the player's friends fight it, it hunts the player.
        let provoked = effective(Neutral, true);
        assert!(foe((Creature, provoked), (Player, Friend)));
        assert!(foe((Creature, Friend), (Creature, provoked)));
        assert_eq!(effective(Neutral, false), Neutral);
        assert_eq!(effective(Friend, true), Enemy);
        // The player's bullets pass friends unless friendly fire is on.
        assert!(!player_hits(Friend, false));
        assert!(player_hits(Friend, true));
        assert!(player_hits(Neutral, false) && player_hits(Enemy, false));
        assert_eq!(hit_by_player(Neutral, true), Reaction::Provoked);
        assert_eq!(hit_by_player(Neutral, false), Reaction::Flee);
        assert_eq!(
            hit_by_player(Friend, true),
            Reaction::None,
            "its temper decides"
        );
        assert_eq!(hit_by_player(Enemy, true), Reaction::None);
    }

    /// Friendly fire: one shot is let pass, a few on purpose make a friend turn; a big hit counts more; a
    /// stray blast that hurt enemies too is forgiven, and the heat cools with time.
    #[test]
    fn temper_counts_hits_and_damage() {
        let shot = |damage: f32| {
            let mut h = Harm::default();
            h.aimed(1.0, damage);
            h
        };
        let mut t = Temper::default();
        assert_eq!(t.feel(Harm::default(), 100.0), Mood::Calm, "not hit");
        assert_eq!(t.feel(shot(10.0), 100.0), Mood::Calm, "one shot passes");
        assert_eq!(t.feel(shot(10.0), 100.0), Mood::Warns, "the second warns");
        assert_eq!(
            t.feel(shot(10.0), 100.0),
            Mood::FedUp,
            "the third is enough"
        );

        let mut big = Temper::default();
        assert_eq!(
            big.feel(shot(75.0), 100.0),
            Mood::FedUp,
            "most of its health at once"
        );

        let mut blasts = Temper::default();
        for _ in 0..5 {
            let mut h = Harm::default();
            h.stray(60.0);
            assert_ne!(
                blasts.feel(h, 100.0),
                Mood::FedUp,
                "a stray blast is forgiven"
            );
        }

        let mut cools = Temper::default();
        cools.feel(shot(10.0), 100.0);
        cools.feel(shot(10.0), 100.0);
        cools.cool(20.0);
        assert_eq!(cools.heat, 0.0, "twenty seconds cool two shots");
        assert_eq!(cools.feel(shot(10.0), 100.0), Mood::Calm, "it starts over");
        assert_eq!(
            cools.feel(shot(10.0), 100.0),
            Mood::Warns,
            "and warns again"
        );
    }
}
