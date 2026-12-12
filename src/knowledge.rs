//! The watch's game knowledge ("skills"): short cards on how the game really works (dogs, strangers, night,
//! artifacts, weapons, tools, the director, saving games), with the numbers the code uses. A question gets the cards whose
//! keywords it mentions (at most `MAX_CARDS`, the prompt stays short: the model reads ~40 tokens a second);
//! a tip gets a card picked at random from the ones that fit the moment, a random tone, and an instruction to
//! say something new.

use crate::level::Rng;

/// Cards added to one prompt at most.
pub(crate) const MAX_CARDS: usize = 2;

pub(crate) struct Card {
    pub(crate) topic: &'static str,
    keywords: &'static [&'static str],
    pub(crate) text: &'static str,
}

pub(crate) const CARDS: [Card; 15] = [
    Card {
        topic: "other players",
        keywords: &[
            "player", "players", "rival", "rivals", "enemy", "enemies", "friend", "friends",
            "squad", "team", "surround", "shoot", "shooting", "gunmen", "people", "others",
        ],
        text: "Other players carry pistols and ropes. Red jackets with a red armband are enemies (violet on the \
radar), blue with a cyan band are friends (cyan on the radar; your bullets pass them). They shoot dogs, \
strangers and each other, collect artifacts (kill one and walk to its body to take them) and many hide in \
buildings at night. Enemies that see you tell their squad; a squad spreads round you from cover and closes \
the ring, and when you are indoors one comes in while the rest hold outside. Running, jumping and crouching \
make you harder to hit; they reload after 15 shots.",
    },
    Card {
        topic: "how dogs find you",
        keywords: &[
            "find", "found", "track", "smell", "trail", "see", "sight", "hear", "noise", "sound",
            "know", "hide", "hiding", "follow",
        ],
        text: "Dogs see you at least 40 m away in the open, hear running at 22 m, walking only at 4 m, crouching \
at 1.5 m and a shot at 90 m. They follow your footprints for 60 s; jumps and ropes leave none. When any dog or \
stranger sees you, every dog learns your exact place and goes to your last-seen spot for 30 s.",
    },
    Card {
        topic: "how dogs move",
        keywords: &[
            "path", "reach", "roof", "climb", "jump", "window", "stairs", "safe", "stuck",
            "corridor", "high", "building", "pit",
        ],
        text: "Dogs search real paths: through doors, up stairs and down pit steps, and they jump through \
windows, over parapets and onto lower roofs up to 4.5 m down, across up to 3.4 m. A stuck dog runs somewhere \
else and tries a new way. Only a spot more than 1.2 m above every ledge nearby is out of their reach.",
    },
    Card {
        topic: "how packs attack",
        keywords: &[
            "attack", "pack", "kill", "bite", "surround", "rush", "decoy", "siege", "leap",
            "strategy", "fight", "many", "group",
        ],
        text: "Each pack picks a plan every second: surround from several sides, rush when you are hurt, \
decoy (one barks in front while the others circle behind you), siege a building you hide in (one comes in, \
the rest wait outside), gather before an attack, hunt along your trail, or retreat when beaten. Close up many \
leap at your face for a heavy bite. A lone dog only stalks and barks.",
    },
    Card {
        topic: "dogs and ropes",
        keywords: &["rope", "hang", "hanging", "chew", "gnaw", "fall"],
        text: "While you hang on a rope, dogs run to both rope ends and wait. A dog that reaches an end \
gnaws the rope through in 1.5 s and you fall. Dogs jump to bite feet hanging low near the ends.",
    },
    Card {
        topic: "night and day",
        keywords: &[
            "night", "day", "dark", "dawn", "dusk", "time", "morning", "evening", "sun", "moon",
            "wait",
        ],
        text: "A full day lasts 20 minutes; night runs from about 18:00 to 06:00. At night up to three packs \
of four to six dogs hunt, bite harder, run faster, leap more and chase twice as long; by day there is at most \
one small, weaker pack. Daylight is the time for long trips and pits.",
    },
    Card {
        topic: "strangers",
        keywords: &[
            "stranger",
            "strangers",
            "watcher",
            "people",
            "pink",
            "radar",
            "window",
            "spy",
            "eyes",
        ],
        text: "Strangers are tall dark watchers at windows, corners and roofs. They notice you within 25 m by \
day and 12 m at night, half that crouched, 60 m on a rope, 70 m with the flashlight, or when they hear you. \
Pink on the radar means one noticed you, and then every dog knows where you are. They never fight; 3 pistol \
hits kill one.",
    },
    Card {
        topic: "artifacts and pits",
        keywords: &[
            "artifact",
            "artifacts",
            "pit",
            "pits",
            "gun",
            "ammo",
            "collect",
            "crystal",
            "deep",
            "glow",
        ],
        text: "Glowing artifacts float at the bottom of deep pits, up to 30 m down by stairs along the walls. \
Walk into one to take it. Each is one shot of the artifact gun (key 2) that kills any creature at once. Packs \
retreat more readily when you carry several. Pits have one way down, so dogs can trap you there.",
    },
    Card {
        topic: "weapons and health",
        keywords: &[
            "pistol", "shoot", "shot", "weapon", "damage", "health", "heal", "hurt", "ammo",
            "reload",
        ],
        text: "The pistol (key 1) does 25 damage: a stranger takes 3 hits, a dog 1 to 7 (night dogs and \
big ones are tougher). Each shot is heard 90 m away. Health regrows slowly after 8 s without damage. A fall \
of more than about one storey hurts.",
    },
    Card {
        topic: "tools",
        keywords: &[
            "rope",
            "light",
            "stick",
            "flashlight",
            "crouch",
            "sneak",
            "tool",
            "throw",
            "cross",
            "street",
        ],
        text: "E throws a rope at a roof or wall to cross the street above the dogs; it vanishes when you let \
go. Key 4 throws a light stick that lights 18 m for 5 minutes. F is the flashlight: you see farther, but \
strangers notice you from 70 m. Crouching (Ctrl) quiets your steps and fits you through windows.",
    },
    Card {
        topic: "voice commands",
        keywords: &[
            "command", "commands", "change", "voice", "tree", "trees", "color", "colour",
            "control", "power", "say", "cheat", "settings", "gravity", "god", "setting",
        ],
        text: "By voice (hold Tab) or text the player can change any setting: the creatures' number, pack \
size, speed, bite, health, sight, leaps, smartness, barking, size, species, fur and eye colour, tame creatures \
and pets; strangers; run speed, jump, gravity, god mode, health regrowth; infinite ammo, pistol damage; the \
speed and time of day, fog, light sticks, flashlight; the city (building height, number of buildings, \
towers, pits and their depth, bridges, wings, hills); heal, give artifacts, tree colours and \"reset \
everything\". Kinds of creatures by name: \"add giant spiders\" brings a kind next to the others, \"give the \
spiders ten legs\", \"make the dogs metal\", \"make the spiders faster\" and \"more spiders than dogs\" change \
one kind, \"turn the spiders into wolves\" makes it another, \"reset the spiders\" makes it as designed \
again, \"remove the spiders\" takes it away, \"only spiders\" all the others; \"spawn five spiders\" or \
\"give me five spiders\" puts them in front of the player now, \"kill all creatures\" drops the living ones, \
\"give me a pet dragon\" makes the pets dragons. Several wishes fit in one line: \"make the dogs purple and \
the spiders green\". A line that asks how or why is answered and never carried out. Games are kept \
the same way: \"save game as lava world\", \"load game lava world\", \"list \
games\", \"delete game lava world\" and \"new game\". Simple wishes act at once; the AI agent handles any \
other wish, even several at once.",
    },
    Card {
        topic: "the city",
        keywords: &[
            "city",
            "building",
            "buildings",
            "tower",
            "towers",
            "house",
            "houses",
            "tall",
            "taller",
            "bridge",
            "bridges",
            "corridor",
            "hill",
            "hills",
            "flat",
            "skyscraper",
        ],
        text: "The city can be reshaped by voice: building height (up to 3 times), how many blocks hold \
buildings instead of plazas and parks, how many towers of 10-18 floors, how many pits and how deep, bridges \
and corridors between buildings, wings (L, T, U and cross shapes), terraced hills or a flat city. A change \
rebuilds the city around the player at once and puts the player on the nearest street; strangers and \
artifacts start over. Dogs reach roofs up to about 70 m high.",
    },
    Card {
        topic: "creatures and pets",
        keywords: &[
            "pet",
            "pets",
            "friend",
            "friends",
            "friendly",
            "tame",
            "companion",
            "creature",
            "creatures",
            "spider",
            "spiders",
            "wolf",
            "bear",
            "cat",
            "rat",
            "lizard",
            "robot",
            "bird",
            "snake",
            "dragon",
            "dinosaur",
            "elephant",
            "ghost",
            "kind",
            "kinds",
            "body",
            "legs",
            "heads",
            "wings",
            "species",
            "spawn",
            "summon",
            "help",
        ],
        text: "The hunters need not be dogs, and several kinds of creatures live at once: each pack is one \
kind, each kind has its name, its share among the packs and its own speed, bite, health, sight, smartness and \
pack size. A kind's body starts from a preset (dog, wolf, cat, rat, spider, bear, lizard, robot, bird, snake, \
centipede, ant, crab, scorpion, dragon, dinosaur, horse, giraffe, elephant, humanoid, ghost, worm, frog) and \
every part of it is a number: up to 16 legs or none, up to 5 heads, a longer neck or tail, more body \
segments, horns, spikes, arms, wings, an upright stance, a glow, a hover height, its colours. Sizes go from \
0.05 (nano) to 30 (colossal): a big creature reaches farther, bites a player on a rope higher up and sounds \
deep, a small one squeaks. A change shows on the living creatures at once, and a removed kind's creatures \
become one of the kinds left. The watch takes it in plain words: a kind is named by its name, its plural or \
a near word (\"hounds\", \"kittens\"), \"them\" or \"the creatures\" means all kinds; sizes are nano, tiny, \
small, big, giant, huge, enormous, colossal, \"godzilla sized\", \"twice as big\" or \"size 5\"; parts are \
asked for as \"ten legs\", \"two heads\", \"long necks\", \"no tails\", \"wings\", \"horns\", \"spikes\", \
\"more eyes\", \"upright\", \"metal\", \"glowing\", \"flying\"; a colour before the name paints the kind, \
\"with black legs\" its legs; \"mostly spiders\" or \"only a few bears\" changes the mix. \"Spawn five \
spiders\" calls up to 30 at once: they appear about 6 m in front of the player (big ones farther, nano ones \
at the feet), stand a moment and then behave as their kind does; a kind that was not there comes only when \
called; at most 100 creatures live at once. A kind that is not there is not changed or removed: the watch \
says there are none, and \"add\" brings it in. \"Kill all creatures\" drops the living ones, pets stay. Pets (\"give me a pet\") patrol in a ring around the player \
at the player's pace, silent unless the player runs; when the player stops they stand guard and look around. \
They attack creatures hunting the player within 20 m (any within 8 m) and bark only at a close hunter; they have green eyes and green radar dots, bullets pass them, and a \
killed pet comes back after 15 s. Pets can be of any kind. Tame creatures (amber eyes and dots) never hunt \
the player.",
    },
    Card {
        topic: "how the dogs adapt to you",
        keywords: &[
            "adapt", "style", "learn", "hunters", "stalkers", "lull", "balanced", "change", "smart",
        ],
        text: "The game watches how you play. Open fighting brings Hunters: more and bigger packs that rush. \
Hiding brings Stalkers: silent dogs that sneak in and besiege. Struggling brings a Lull with fewer dogs. \
Mixing your style keeps them guessing.",
    },
    Card {
        topic: "saving games",
        keywords: &[
            "save", "saved", "saving", "load", "loading", "open", "game", "games", "delete",
            "list", "name", "keep", "store", "star", "title",
        ],
        text: "The game as the player changed it (settings, creatures, trees, city) is saved by voice or text: \
\"save game as lava world\" stores every change under that name, \"save the game\" saves again under the same \
name. \"load game lava world\" or \"open lava world\" brings a saved game back (the name may be said loosely), \
\"list games\" or \"which games do I have\" names them, \"delete game lava world\" removes one, and \"new game\" \
puts everything back to the design. The game saved or loaded last comes back at the next start. The watch's \
title shows the game's name, with a star while changes are unsaved.",
    },
];

/// The cards a question is about (most keyword hits first, at most `MAX_CARDS`).
pub(crate) fn cards_for(question: &str) -> Vec<&'static Card> {
    let q = question.to_lowercase();
    let words: Vec<&str> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut scored: Vec<(usize, usize)> = CARDS
        .iter()
        .enumerate()
        .map(|(i, c)| (c.keywords.iter().filter(|k| words.contains(k)).count(), i))
        .filter(|s| s.0 > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_CARDS)
        .map(|(_, i)| &CARDS[i])
        .collect()
}

/// The moment, as far as the choice of a tip goes.
pub(crate) struct Moment {
    pub(crate) night: bool,
    pub(crate) dogs_near: usize,
    pub(crate) seen_lately: bool,
    pub(crate) artifacts: u32,
    pub(crate) hurt: bool,
    pub(crate) on_rope: bool,
    pub(crate) noticed: bool,
}

/// A card for a tip: one that fits the moment, at random (several can fit; any card can come up now and then).
pub(crate) fn tip_card(m: &Moment, rng: &mut Rng) -> &'static Card {
    let by = |topic: &str| {
        CARDS
            .iter()
            .position(|c| c.topic == topic)
            .expect("known topic")
    };
    let mut fits = Vec::new();
    if m.on_rope {
        fits.push(by("dogs and ropes"));
    }
    if m.noticed {
        fits.push(by("strangers"));
    }
    if m.dogs_near > 0 || m.seen_lately {
        fits.extend([
            by("how packs attack"),
            by("how dogs move"),
            by("how dogs find you"),
        ]);
    }
    if m.hurt {
        fits.push(by("weapons and health"));
    }
    if m.artifacts == 0 && !m.night {
        fits.push(by("artifacts and pits"));
    }
    fits.push(by("night and day"));
    if rng.chance(0.25) || fits.is_empty() {
        return &CARDS[rng.below(CARDS.len() as u32) as usize];
    }
    &CARDS[fits[rng.below(fits.len() as u32) as usize]]
}

/// Voices for the watch, one picked at random per tip.
pub(crate) const TONES: [&str; 6] = [
    "like a terse army radio operator",
    "like a nervous friend whispering",
    "like a calm old hunter",
    "with dry dark humour",
    "like a sports coach",
    "like a cold machine voice",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A question finds the cards about its subject.
    #[test]
    fn questions_find_their_cards() {
        let topics = |q: &str| cards_for(q).iter().map(|c| c.topic).collect::<Vec<_>>();
        assert_eq!(
            topics("How do the dogs find me when I hide?")[0],
            "how dogs find you"
        );
        assert!(topics("can dogs jump onto the roof").contains(&"how dogs move"));
        assert_eq!(topics("where are the artifacts")[0], "artifacts and pits");
        assert_eq!(topics("how do I save a game?")[0], "saving games");
        assert_eq!(topics("which game is this")[0], "saving games");
        assert!(topics("hello").is_empty());
        assert!(cards_for("night dogs pack attack rope artifacts").len() <= MAX_CARDS);
    }

    /// What the card on voice commands quotes is a command the rules read whole (in a game with dogs and
    /// spiders): saving, loading, listing and deleting a game and a new game among them, and what it says
    /// about kinds of creatures.
    #[test]
    fn quoted_commands_are_commands() {
        use crate::commands::{Action, Command, GameOp, read};
        use crate::creatures::{Kind, Species};
        let mut tuning = crate::tuning::Tuning::default();
        tuning.set_kinds(vec![
            Kind::named("dog", Species::Dog),
            Kind::named("spider", Species::Spider),
        ]);
        let card = CARDS
            .iter()
            .find(|c| c.topic == "voice commands")
            .expect("the card on voice commands");
        let said: Vec<Command> = card
            .text
            .split('"')
            .skip(1)
            .step_by(2)
            .flat_map(|line| {
                let reading = read(line, &tuning);
                assert!(
                    reading.whole && !reading.commands.is_empty(),
                    "\"{line}\" is no command: {:?}",
                    reading.rest
                );
                reading.commands
            })
            .collect();
        let spawn = |c: &Command| matches!(c, Command::Act(Action::Spawn { count: 5, .. }));
        let clear = |c: &Command| matches!(c, Command::Act(Action::ClearCreatures(None)));
        assert!(said.iter().any(spawn) && said.iter().any(clear));
        let patches = said
            .iter()
            .filter(|c| matches!(c, Command::Patch(_)))
            .count();
        assert!(patches >= 6, "only {patches} lines about kinds");
        let ops: Vec<&GameOp> = said
            .iter()
            .filter_map(|c| match c {
                Command::Game(op) => Some(op),
                _ => None,
            })
            .collect();
        assert!(ops.iter().any(|op| matches!(op, GameOp::Save(Some(_)))));
        assert!(ops.iter().any(|op| matches!(op, GameOp::Load(_))));
        assert!(ops.iter().any(|op| matches!(op, GameOp::List)));
        assert!(ops.iter().any(|op| matches!(op, GameOp::Delete(_))));
        assert!(ops.iter().any(|op| matches!(op, GameOp::New)));
        assert!(said.len() > ops.len(), "the other commands are quoted too");
    }

    /// Tips stay on topics that fit the moment most of the time, and every topic name used exists.
    #[test]
    fn tips_fit_the_moment() {
        let mut rng = Rng(9);
        let m = Moment {
            night: false,
            dogs_near: 0,
            seen_lately: false,
            artifacts: 0,
            hurt: false,
            on_rope: true,
            noticed: false,
        };
        let fitting = (0..200)
            .filter(|_| {
                let t = tip_card(&m, &mut rng).topic;
                t == "dogs and ropes" || t == "artifacts and pits" || t == "night and day"
            })
            .count();
        assert!(fitting > 120, "only {fitting} of 200 tips fit");
    }
}
